use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::db::{BlueStandingRow, SsoAuthRecord};

const USER_AGENT: &str = "EVE-FC-Target-Priority-Overlay/0.4.0 (ESI Fleet & Standings Sync)";

#[derive(Debug, Deserialize)]
struct EsiContact {
    contact_id: i64,
    contact_type: String, // "character", "corporation", "alliance", "faction"
    standing: f64,
}

#[derive(Debug, Deserialize)]
struct EsiCharacterFleet {
    fleet_id: i64,
    role: String,
}

#[derive(Debug, Deserialize)]
struct EsiFleetMemberRaw {
    character_id: i64,
    ship_type_id: i64,
    solar_system_id: i64,
    role: String,
}

#[derive(Debug, Deserialize)]
struct EsiUniverseName {
    id: i64,
    name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EsiLiveFleetMember {
    pub character_id: i64,
    pub pilot_name: String,
    pub ship_type_id: i64,
    pub hull_name: String,
    pub solar_system_id: i64,
    pub role: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EsiFleetPollResult {
    pub in_fleet: bool,
    pub fleet_id: Option<i64>,
    pub fc_role: String,
    pub can_read_members: bool,
    pub status_message: String,
    pub members: Vec<EsiLiveFleetMember>,
}

fn build_client() -> Result<Client, String> {
    Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())
}

fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

async fn fetch_paginated_contacts(
    client: &Client,
    access_token: &str,
    base_url: &str,
    source_label: &str,
) -> Vec<BlueStandingRow> {
    let mut out = Vec::new();
    let mut page = 1u32;
    let mut max_pages = 1u32;

    while page <= max_pages && page <= 10 {
        let url = format!("{}?datasource=tranquility&page={}", base_url, page);
        let resp = match client.get(&url).bearer_auth(access_token).send().await {
            Ok(r) => r,
            Err(_) => break,
        };

        if !resp.status().is_success() {
            // 403/404 is normal if character has no alliance or lacks corp contact access
            break;
        }

        if page == 1 {
            if let Some(hp) = resp.headers().get("x-pages") {
                if let Ok(s) = hp.to_str() {
                    if let Ok(n) = s.parse::<u32>() {
                        max_pages = n.max(1);
                    }
                }
            }
        }

        if let Ok(contacts) = resp.json::<Vec<EsiContact>>().await {
            for c in contacts {
                if c.standing > 0.0 {
                    out.push(BlueStandingRow {
                        contact_id: c.contact_id,
                        contact_type: c.contact_type,
                        standing: c.standing,
                        source: source_label.to_string(),
                    });
                }
            }
        } else {
            break;
        }

        page += 1;
    }

    out
}

/// Syncs all positive (+0.1 to +10.0) Blue contacts across Character, Corporation, and Alliance,
/// plus the pilot's own Character, Corporation, and Alliance IDs.
pub async fn sync_all_blue_standings(
    auth: &SsoAuthRecord,
) -> Result<(Vec<BlueStandingRow>, i64), String> {
    let client = build_client()?;
    let mut combined: HashMap<(i64, String), BlueStandingRow> = HashMap::new();

    // 1. Always add self + own corp + own alliance as +10 Blue
    if auth.character_id > 0 {
        combined.insert(
            (auth.character_id, "character".to_string()),
            BlueStandingRow {
                contact_id: auth.character_id,
                contact_type: "character".to_string(),
                standing: 10.0,
                source: "self".to_string(),
            },
        );
    }
    if auth.corporation_id > 0 {
        combined.insert(
            (auth.corporation_id, "corporation".to_string()),
            BlueStandingRow {
                contact_id: auth.corporation_id,
                contact_type: "corporation".to_string(),
                standing: 10.0,
                source: "self".to_string(),
            },
        );
    }
    if auth.alliance_id > 0 {
        combined.insert(
            (auth.alliance_id, "alliance".to_string()),
            BlueStandingRow {
                contact_id: auth.alliance_id,
                contact_type: "alliance".to_string(),
                standing: 10.0,
                source: "self".to_string(),
            },
        );
    }

    // 2. Character contacts
    let char_url = format!(
        "https://esi.evetech.net/latest/characters/{}/contacts/",
        auth.character_id
    );
    for row in fetch_paginated_contacts(&client, &auth.access_token, &char_url, "character").await {
        combined
            .entry((row.contact_id, row.contact_type.clone()))
            .or_insert(row);
    }

    // 3. Corporation contacts
    if auth.corporation_id > 0 {
        let corp_url = format!(
            "https://esi.evetech.net/latest/corporations/{}/contacts/",
            auth.corporation_id
        );
        for row in
            fetch_paginated_contacts(&client, &auth.access_token, &corp_url, "corporation").await
        {
            combined
                .entry((row.contact_id, row.contact_type.clone()))
                .or_insert(row);
        }
    }

    // 4. Alliance contacts (Imperium / Coalition blue lists live here!)
    if auth.alliance_id > 0 {
        let ally_url = format!(
            "https://esi.evetech.net/latest/alliances/{}/contacts/",
            auth.alliance_id
        );
        for row in
            fetch_paginated_contacts(&client, &auth.access_token, &ally_url, "alliance").await
        {
            combined
                .entry((row.contact_id, row.contact_type.clone()))
                .or_insert(row);
        }
    }

    Ok((combined.into_values().collect(), now_epoch()))
}

/// Polls the authenticated FC's live EVE fleet & member hulls using ESI, resolving unknown IDs
/// via bulk `POST /universe/names/` with an in-memory name cache.
pub async fn poll_live_esi_fleet(
    auth: &SsoAuthRecord,
    name_cache: &mut HashMap<i64, String>,
) -> Result<EsiFleetPollResult, String> {
    let client = build_client()?;

    // Step 1: Check if character is currently in a fleet
    let fleet_info_url = format!(
        "https://esi.evetech.net/latest/characters/{}/fleet/?datasource=tranquility",
        auth.character_id
    );
    let resp = client
        .get(&fleet_info_url)
        .bearer_auth(&auth.access_token)
        .send()
        .await
        .map_err(|e| format!("ESI fleet check failed: {}", e))?;

    if resp.status().as_u16() == 404 {
        return Ok(EsiFleetPollResult {
            in_fleet: false,
            fleet_id: None,
            fc_role: String::new(),
            can_read_members: false,
            status_message: "Not in a fleet".to_string(),
            members: Vec::new(),
        });
    }

    if !resp.status().is_success() {
        return Err(format!("ESI /fleet/ returned {}", resp.status()));
    }

    let fleet_info: EsiCharacterFleet = resp
        .json()
        .await
        .map_err(|e| format!("ESI fleet JSON error: {}", e))?;

    // Step 2: Fetch fleet members (requires Fleet Boss / Wing Commander / Squad Commander)
    let members_url = format!(
        "https://esi.evetech.net/latest/fleets/{}/members/?datasource=tranquility",
        fleet_info.fleet_id
    );
    let m_resp = client
        .get(&members_url)
        .bearer_auth(&auth.access_token)
        .send()
        .await
        .map_err(|e| format!("ESI fleet members failed: {}", e))?;

    if m_resp.status().as_u16() == 404 || m_resp.status().as_u16() == 403 {
        return Ok(EsiFleetPollResult {
            in_fleet: true,
            fleet_id: Some(fleet_info.fleet_id),
            fc_role: fleet_info.role,
            can_read_members: false,
            status_message: "In Fleet (Need Fleet Boss/Commander for live hull sync)".to_string(),
            members: Vec::new(),
        });
    }

    if !m_resp.status().is_success() {
        return Err(format!("ESI /fleets/members/ returned {}", m_resp.status()));
    }

    let raw_members: Vec<EsiFleetMemberRaw> = m_resp
        .json()
        .await
        .map_err(|e| format!("ESI members JSON error: {}", e))?;

    // Step 3: Resolve any unknown character_id or ship_type_id in ONE bulk call
    let mut missing_ids: HashSet<i64> = HashSet::new();
    for m in &raw_members {
        if !name_cache.contains_key(&m.character_id) {
            missing_ids.insert(m.character_id);
        }
        if !name_cache.contains_key(&m.ship_type_id) {
            missing_ids.insert(m.ship_type_id);
        }
    }

    if !missing_ids.is_empty() {
        let ids_vec: Vec<i64> = missing_ids.into_iter().collect();
        for chunk in ids_vec.chunks(500) {
            if let Ok(nr) = client
                .post("https://esi.evetech.net/latest/universe/names/?datasource=tranquility")
                .json(chunk)
                .send()
                .await
            {
                if nr.status().is_success() {
                    if let Ok(resolved) = nr.json::<Vec<EsiUniverseName>>().await {
                        for item in resolved {
                            name_cache.insert(item.id, item.name);
                        }
                    }
                }
            }
        }
    }

    let members: Vec<EsiLiveFleetMember> = raw_members
        .into_iter()
        .map(|m| EsiLiveFleetMember {
            character_id: m.character_id,
            pilot_name: name_cache
                .get(&m.character_id)
                .cloned()
                .unwrap_or_else(|| format!("Pilot {}", m.character_id)),
            ship_type_id: m.ship_type_id,
            hull_name: name_cache
                .get(&m.ship_type_id)
                .cloned()
                .unwrap_or_else(|| format!("Hull {}", m.ship_type_id)),
            solar_system_id: m.solar_system_id,
            role: m.role,
        })
        .collect();

    let count = members.len();
    Ok(EsiFleetPollResult {
        in_fleet: true,
        fleet_id: Some(fleet_info.fleet_id),
        fc_role: fleet_info.role,
        can_read_members: true,
        status_message: format!("LIVE ESI Fleet: {} pilots synced", count),
        members,
    })
}
