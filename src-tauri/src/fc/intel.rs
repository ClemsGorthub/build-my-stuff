use reqwest::Client;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::db::{BlueStandingsPool, PilotIntel};

const USER_AGENT: &str = "EVE-FC-Target-Priority-Overlay/0.4.0 (Bulk ESI Affiliation + Public Intel)";

#[derive(Debug, Deserialize)]
struct EsiIdsResponse {
    characters: Option<Vec<EsiNamedId>>,
}

#[derive(Debug, Deserialize)]
struct EsiNamedId {
    id: i64,
    name: String,
}

#[derive(Debug, Deserialize)]
struct EsiAffiliation {
    character_id: i64,
    corporation_id: i64,
    alliance_id: Option<i64>,
    faction_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct EsiTicker {
    ticker: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ZkillStats {
    #[serde(rename = "dangerRatio")]
    danger_ratio: Option<i64>,
    #[serde(rename = "gangRatio")]
    gang_ratio: Option<i64>,
    #[serde(rename = "shipsDestroyed")]
    ships_destroyed: Option<i64>,
    #[serde(rename = "shipsLost")]
    ships_lost: Option<i64>,
    #[serde(rename = "iskLost")]
    isk_lost: Option<f64>,
    #[serde(rename = "topLists")]
    top_lists: Option<Vec<ZkillTopList>>,
}

#[derive(Debug, Deserialize)]
struct ZkillTopList {
    #[serde(rename = "type")]
    list_type: Option<String>,
    values: Option<Vec<ZkillTopValue>>,
}

#[derive(Debug, Deserialize)]
struct ZkillTopValue {
    #[serde(rename = "shipName")]
    ship_name: Option<String>,
}

/// 1. Bulk-resolves ALL Local pilot names via POST /universe/ids/ (up to 500 per call).
/// 2. Bulk-fetches corporation_id / alliance_id / faction_id via POST /characters/affiliation/ (up to 1,000 in 1 call!).
/// 3. Immediately skips all ESI Blue Standings (character/corp/alliance IDs) so zKillboard calls ONLY run on real hostiles!
pub async fn enrich_pilots_bulk(
    pilots_to_lookup: Vec<String>,
    blue_pool: &BlueStandingsPool,
    blue_tickers: &[String],
    filter_mode: &str,
    max_zkill_lookups: usize,
) -> Result<Vec<PilotIntel>, String> {
    if pilots_to_lookup.is_empty() {
        return Ok(Vec::new());
    }

    let client = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("HTTP client error: {}", e))?;

    let now_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    // Step 1: Bulk Name -> Character ID resolution (chunks of 400)
    let mut all_chars: Vec<EsiNamedId> = Vec::new();
    for chunk in pilots_to_lookup.chunks(400) {
        if let Ok(resp) = client
            .post("https://esi.evetech.net/latest/universe/ids/?datasource=tranquility")
            .json(chunk)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(parsed) = resp.json::<EsiIdsResponse>().await {
                    if let Some(chars) = parsed.characters {
                        all_chars.extend(chars);
                    }
                }
            }
        }
    }

    if all_chars.is_empty() {
        return Ok(Vec::new());
    }

    // Step 2: Bulk Character ID -> Corp/Alliance/Faction IDs in ONE fast call (chunks of 900)
    let char_ids: Vec<i64> = all_chars.iter().map(|c| c.id).collect();
    let mut affil_map: HashMap<i64, EsiAffiliation> = HashMap::new();
    for chunk in char_ids.chunks(900) {
        if let Ok(resp) = client
            .post("https://esi.evetech.net/latest/characters/affiliation/?datasource=tranquility")
            .json(chunk)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(affils) = resp.json::<Vec<EsiAffiliation>>().await {
                    for a in affils {
                        affil_map.insert(a.character_id, a);
                    }
                }
            }
        }
    }

    // Step 3: Resolve unique Corp & Alliance tickers for non-ESI-blue pilots (fast deduplicated lookup)
    let mut corp_ticker_cache: HashMap<i64, String> = HashMap::new();
    let mut alliance_ticker_cache: HashMap<i64, String> = HashMap::new();

    let mut unique_corps: HashSet<i64> = HashSet::new();
    let mut unique_alliances: HashSet<i64> = HashSet::new();
    for ch in &all_chars {
        if let Some(af) = affil_map.get(&ch.id) {
            let cid = af.corporation_id;
            let aid = af.alliance_id.unwrap_or(0);
            let is_esi_blue = filter_mode == "fleet_blues"
                && (blue_pool.character_ids.contains(&ch.id)
                    || blue_pool.corp_ids.contains(&cid)
                    || (aid > 0 && blue_pool.alliance_ids.contains(&aid)));
            if !is_esi_blue {
                if cid > 0 {
                    unique_corps.insert(cid);
                }
                if aid > 0 {
                    unique_alliances.insert(aid);
                }
            }
        }
    }

    // Resolve up to 40 unique alliances & 40 unique corps so ticker-based filtering works immediately too
    for aid in unique_alliances.into_iter().take(40) {
        if let Ok(ar) = client
            .get(format!(
                "https://esi.evetech.net/latest/alliances/{}/?datasource=tranquility",
                aid
            ))
            .send()
            .await
        {
            if ar.status().is_success() {
                if let Ok(at) = ar.json::<EsiTicker>().await {
                    alliance_ticker_cache.insert(aid, at.ticker.unwrap_or_default());
                }
            }
        }
    }

    for cid in unique_corps.into_iter().take(40) {
        if let Ok(cr) = client
            .get(format!(
                "https://esi.evetech.net/latest/corporations/{}/?datasource=tranquility",
                cid
            ))
            .send()
            .await
        {
            if cr.status().is_success() {
                if let Ok(ct) = cr.json::<EsiTicker>().await {
                    corp_ticker_cache.insert(cid, ct.ticker.unwrap_or_default());
                }
            }
        }
    }

    // Step 4: Save affiliation for ALL pilots, and run zKillboard stats ONLY on non-blue hostiles!
    let mut results: Vec<PilotIntel> = Vec::new();
    let mut zkill_done = 0usize;

    for ch in all_chars {
        let (corp_id, ally_id, fac_id) = match affil_map.get(&ch.id) {
            Some(af) => (
                af.corporation_id,
                af.alliance_id.unwrap_or(0),
                af.faction_id.unwrap_or(0),
            ),
            None => (0, 0, 0),
        };

        let corp_ticker = corp_ticker_cache.get(&corp_id).cloned().unwrap_or_default();
        let alliance_ticker = alliance_ticker_cache
            .get(&ally_id)
            .cloned()
            .unwrap_or_default();

        let is_blue_by_id = filter_mode == "fleet_blues"
            && (blue_pool.character_ids.contains(&ch.id)
                || (corp_id > 0 && blue_pool.corp_ids.contains(&corp_id))
                || (ally_id > 0 && blue_pool.alliance_ids.contains(&ally_id)));

        let is_blue_by_ticker = filter_mode == "fleet_blues"
            && blue_tickers.iter().any(|t| {
                let tu = t.trim().to_uppercase();
                !tu.is_empty()
                    && (corp_ticker.eq_ignore_ascii_case(&tu)
                        || alliance_ticker.eq_ignore_ascii_case(&tu))
            });

        let mut danger_ratio = 0;
        let mut gang_ratio = 0;
        let mut ships_destroyed = 0;
        let mut ships_lost = 0;
        let mut avg_loss_isk_m = 0.0;
        let mut tags: Vec<String> = Vec::new();

        if !is_blue_by_id && !is_blue_by_ticker && zkill_done < max_zkill_lookups {
            zkill_done += 1;
            let zkill_url = format!("https://zkillboard.com/api/stats/characterID/{}/", ch.id);
            if let Ok(zr) = client.get(&zkill_url).send().await {
                if zr.status().is_success() {
                    if let Ok(stats) = zr.json::<ZkillStats>().await {
                        danger_ratio = stats.danger_ratio.unwrap_or(0);
                        gang_ratio = stats.gang_ratio.unwrap_or(0);
                        ships_destroyed = stats.ships_destroyed.unwrap_or(0);
                        ships_lost = stats.ships_lost.unwrap_or(0);
                        let isk_lost = stats.isk_lost.unwrap_or(0.0);
                        if ships_lost > 0 {
                            avg_loss_isk_m =
                                ((isk_lost / ships_lost as f64) / 1_000_000.0 * 10.0).round()
                                    / 10.0;
                        }

                        if danger_ratio >= 75 && ships_destroyed >= 50 {
                            tags.push("DANGER".to_string());
                        }
                        if avg_loss_isk_m >= 350.0 && ships_lost >= 5 {
                            tags.push("BLING".to_string());
                        }

                        if let Some(lists) = stats.top_lists {
                            for list in lists {
                                if list.list_type.as_deref() == Some("shipType") {
                                    if let Some(vals) = list.values {
                                        for v in vals {
                                            if let Some(sn) = v.ship_name {
                                                let s = sn.to_lowercase();
                                                if (s == "monitor"
                                                    || s.contains("claymore")
                                                    || s.contains("damnation"))
                                                    && !tags.contains(&"FC".to_string())
                                                {
                                                    tags.push("FC".to_string());
                                                }
                                                if (s == "basilisk"
                                                    || s == "guardian"
                                                    || s == "scythe"
                                                    || s == "osprey"
                                                    || s == "scimitar"
                                                    || s == "oneiros"
                                                    || s == "zarmazd"
                                                    || s == "deacon"
                                                    || s == "kirin")
                                                    && !tags.contains(&"LOGI".to_string())
                                                {
                                                    tags.push("LOGI".to_string());
                                                }
                                                if (s == "maller"
                                                    || s == "procurer"
                                                    || s == "arazu"
                                                    || s == "rapier")
                                                    && ships_destroyed < ships_lost
                                                    && !tags.contains(&"BAIT".to_string())
                                                {
                                                    tags.push("BAIT".to_string());
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(160)).await;
        }

        results.push(PilotIntel {
            pilot_name: ch.name,
            character_id: ch.id,
            corporation_id: corp_id,
            alliance_id: ally_id,
            faction_id: fac_id,
            corp_ticker,
            alliance_ticker,
            danger_ratio,
            gang_ratio,
            ships_destroyed,
            ships_lost,
            avg_loss_isk_m,
            tags,
            updated_epoch: now_epoch,
        });
    }

    Ok(results)
}
