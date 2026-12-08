use crate::auth;
use crate::db::{
    self, DashboardData, DbState, NewAssetRow, NewBlueprintRow, NewJobRow, NewJournalRow,
    NewTransactionRow,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::State;

const ESI_BASE: &str = "https://esi.evetech.net/latest";
const ESI_COMPAT_DATE: &str = "2026-11-19";
const USER_AGENT: &str = "BuildMyStuff/0.2.1 (https://github.com/ClemsGorthub/build-my-stuff)";

// Slot skill type IDs
const SKILL_MASS_PRODUCTION: i64 = 3387;
const SKILL_ADV_MASS_PRODUCTION: i64 = 24625;
const SKILL_LAB_OPERATION: i64 = 3406;
const SKILL_ADV_LAB_OPERATION: i64 = 24624;
const SKILL_MASS_REACTIONS: i64 = 45748;
const SKILL_ADV_MASS_REACTIONS: i64 = 45749;

#[derive(Deserialize)]
struct EsiSkillsResponse {
    skills: Vec<EsiSkill>,
}

#[derive(Deserialize)]
struct EsiSkill {
    skill_id: i64,
    active_skill_level: i64,
}

#[derive(Deserialize)]
struct EsiJob {
    job_id: i64,
    activity_id: i64,
    blueprint_type_id: i64,
    product_type_id: Option<i64>,
    runs: i64,
    status: String,
    start_date: String,
    end_date: String,
    facility_id: i64,
    cost: Option<f64>,
}

#[derive(Deserialize)]
struct EsiBlueprint {
    item_id: i64,
    type_id: i64,
    location_id: i64,
    location_flag: String,
    quantity: i64,
    time_efficiency: i64,
    material_efficiency: i64,
    runs: i64,
}

#[derive(Deserialize)]
struct EsiAsset {
    item_id: i64,
    type_id: i64,
    location_id: i64,
    location_flag: String,
    quantity: i64,
    is_singleton: bool,
}

#[derive(Deserialize)]
struct EsiJournalEntry {
    id: i64,
    date: String,
    ref_type: String,
    amount: Option<f64>,
    balance: Option<f64>,
    description: Option<String>,
}

#[derive(Deserialize)]
struct EsiTransaction {
    transaction_id: i64,
    date: String,
    type_id: i64,
    quantity: i64,
    unit_price: f64,
    is_buy: bool,
    location_id: i64,
}

#[derive(Deserialize)]
struct EsiNameEntry {
    id: i64,
    name: String,
}

#[derive(Deserialize)]
struct EsiStructureInfo {
    name: String,
}

#[derive(Serialize)]
pub struct SyncReport {
    pub synced_characters: usize,
    pub resolved_names: usize,
    pub resolved_locations: usize,
    pub warnings: Vec<String>,
}

async fn esi_get<T: for<'de> Deserialize<'de>>(
    client: &reqwest::Client,
    token: &str,
    path: &str,
) -> Result<T, String> {
    let url = format!("{ESI_BASE}{path}");
    let resp = client
        .get(&url)
        .header("X-Compatibility-Date", ESI_COMPAT_DATE)
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| format!("Network error on {path}: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("ESI {status} on {path}: {body}"));
    }

    resp.json::<T>()
        .await
        .map_err(|e| format!("JSON parse error on {path}: {e}"))
}

async fn esi_get_paginated<T: for<'de> Deserialize<'de>>(
    client: &reqwest::Client,
    token: &str,
    base_path: &str,
) -> Result<Vec<T>, String> {
    let first_url = format!("{ESI_BASE}{base_path}?page=1");
    let resp = client
        .get(&first_url)
        .header("X-Compatibility-Date", ESI_COMPAT_DATE)
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| format!("Network error on {base_path}: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("ESI {status} on {base_path}: {body}"));
    }

    let total_pages = resp
        .headers()
        .get("x-pages")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(1)
        .min(25);

    let mut all_items = resp
        .json::<Vec<T>>()
        .await
        .map_err(|e| format!("JSON parse error on {base_path} p1: {e}"))?;

    for page in 2..=total_pages {
        tokio::time::sleep(Duration::from_millis(60)).await;
        let page_url = format!("{ESI_BASE}{base_path}?page={page}");
        let p_resp = client
            .get(&page_url)
            .header("X-Compatibility-Date", ESI_COMPAT_DATE)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| format!("Network error on {base_path} p{page}: {e}"))?;

        if !p_resp.status().is_success() {
            break;
        }

        if let Ok(mut page_items) = p_resp.json::<Vec<T>>().await {
            all_items.append(&mut page_items);
        }
    }

    Ok(all_items)
}

fn resolve_root_location(mut loc_id: i64, parent_map: &HashMap<i64, i64>) -> i64 {
    for _ in 0..10 {
        if let Some(&parent) = parent_map.get(&loc_id) {
            if parent == loc_id {
                break;
            }
            loc_id = parent;
        } else {
            break;
        }
    }
    loc_id
}

async fn resolve_missing_type_names(
    client: &reqwest::Client,
    state: &DbState,
) -> Result<usize, String> {
    let unknown_ids = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        db::find_unknown_type_ids(&conn).map_err(|e| e.to_string())?
    };

    if unknown_ids.is_empty() {
        return Ok(0);
    }

    let mut total_resolved = 0;
    for chunk in unknown_ids.chunks(500) {
        let resp = client
            .post(format!("{ESI_BASE}/universe/names/"))
            .header("X-Compatibility-Date", ESI_COMPAT_DATE)
            .json(chunk)
            .send()
            .await
            .map_err(|e| format!("Type name resolution failed: {e}"))?;

        if !resp.status().is_success() {
            continue;
        }

        if let Ok(entries) = resp.json::<Vec<EsiNameEntry>>().await {
            let pairs: Vec<(i64, String)> = entries.into_iter().map(|e| (e.id, e.name)).collect();
            total_resolved += pairs.len();
            let mut conn = state.0.lock().map_err(|e| e.to_string())?;
            db::upsert_type_names(&mut conn, &pairs).map_err(|e| e.to_string())?;
        }
    }

    Ok(total_resolved)
}

async fn resolve_missing_locations(
    client: &reqwest::Client,
    state: &DbState,
    warnings: &mut Vec<String>,
) -> Result<usize, String> {
    let unknown = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        db::find_unknown_locations(&conn).map_err(|e| e.to_string())?
    };

    if unknown.is_empty() {
        return Ok(0);
    }

    let mut resolved_pairs: Vec<(i64, String)> = Vec::new();
    let mut npc_ids: Vec<i64> = Vec::new();
    let mut structure_pairs: Vec<(i64, i64)> = Vec::new();

    for (loc_id, char_id) in unknown {
        if loc_id == 2004 {
            resolved_pairs.push((loc_id, "Asset Safety".to_string()));
        } else if (30_000_000..=33_000_000).contains(&loc_id)
            || (60_000_000..=64_000_000).contains(&loc_id)
        {
            npc_ids.push(loc_id);
        } else if loc_id >= 1_000_000_000_000 {
            structure_pairs.push((loc_id, char_id));
        }
    }

    // 1. Batch-resolve NPC stations and solar systems via public /universe/names/
    for chunk in npc_ids.chunks(500) {
        let resp = client
            .post(format!("{ESI_BASE}/universe/names/"))
            .header("X-Compatibility-Date", ESI_COMPAT_DATE)
            .json(chunk)
            .send()
            .await;

        if let Ok(r) = resp {
            if r.status().is_success() {
                if let Ok(entries) = r.json::<Vec<EsiNameEntry>>().await {
                    for e in entries {
                        resolved_pairs.push((e.id, e.name));
                    }
                }
            }
        }
    }

    // 2. Resolve player Upwell structures (capped at 40 new lookups per sync)
    for (idx, (structure_id, char_id)) in structure_pairs.into_iter().take(40).enumerate() {
        if idx > 0 {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        let token = match auth::get_valid_access_token(state, client, char_id).await {
            Ok(t) => t,
            Err(_) => continue,
        };

        let url = format!("{ESI_BASE}/universe/structures/{structure_id}/");
        match client
            .get(&url)
            .header("X-Compatibility-Date", ESI_COMPAT_DATE)
            .bearer_auth(&token)
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => {
                if let Ok(info) = r.json::<EsiStructureInfo>().await {
                    resolved_pairs.push((structure_id, info.name));
                }
            }
            Ok(r) if r.status().as_u16() == 403 || r.status().as_u16() == 404 => {
                resolved_pairs.push((structure_id, format!("Private Structure #{structure_id}")));
            }
            Ok(r) => {
                warnings.push(format!("Structure #{structure_id} returned HTTP {}", r.status()));
            }
            Err(e) => {
                warnings.push(format!("Structure #{structure_id} lookup failed: {e}"));
            }
        }
    }

    let count = resolved_pairs.len();
    if !resolved_pairs.is_empty() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_secs() as i64;
        let mut conn = state.0.lock().map_err(|e| e.to_string())?;
        db::upsert_location_names(&mut conn, &resolved_pairs, now).map_err(|e| e.to_string())?;
    }

    Ok(count)
}

#[tauri::command]
pub async fn sync_all_characters(state: State<'_, DbState>) -> Result<SyncReport, String> {
    let characters = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        db::list_character_tokens(&conn).map_err(|e| e.to_string())?
    };

    if characters.is_empty() {
        return Ok(SyncReport {
            synced_characters: 0,
            resolved_names: 0,
            resolved_locations: 0,
            warnings: vec!["No linked characters to sync.".to_string()],
        });
    }

    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;

    let mut synced_characters = 0;
    let mut warnings = Vec::new();

    for (idx, ch) in characters.iter().enumerate() {
        if idx > 0 {
            tokio::time::sleep(Duration::from_millis(250)).await;
        }

        let token = match auth::get_valid_access_token(state.inner(), &client, ch.character_id).await
        {
            Ok(t) => t,
            Err(e) => {
                warnings.push(e);
                continue;
            }
        };

        // 1. Skills -> calculate exact Mfg, Science, and Reaction max slots
        let (mut mfg_max, mut sci_max, mut rxn_max) = (1_i64, 1_i64, 1_i64);
        match esi_get::<EsiSkillsResponse>(
            &client,
            &token,
            &format!("/characters/{}/skills/", ch.character_id),
        )
        .await
        {
            Ok(skill_data) => {
                for s in skill_data.skills {
                    match s.skill_id {
                        SKILL_MASS_PRODUCTION | SKILL_ADV_MASS_PRODUCTION => {
                            mfg_max += s.active_skill_level;
                        }
                        SKILL_LAB_OPERATION | SKILL_ADV_LAB_OPERATION => {
                            sci_max += s.active_skill_level;
                        }
                        SKILL_MASS_REACTIONS | SKILL_ADV_MASS_REACTIONS => {
                            rxn_max += s.active_skill_level;
                        }
                        _ => {}
                    }
                }
            }
            Err(e) => warnings.push(format!("{} skills: {e}", ch.character_name)),
        }

        // 2. Wallet liquid ISK balance
        let wallet_balance = match esi_get::<f64>(
            &client,
            &token,
            &format!("/characters/{}/wallet/", ch.character_id),
        )
        .await
        {
            Ok(bal) => bal,
            Err(e) => {
                warnings.push(format!("{} wallet: {e}", ch.character_name));
                0.0
            }
        };

        // 3. Active & ready industry jobs
        let job_rows = match esi_get::<Vec<EsiJob>>(
            &client,
            &token,
            &format!("/characters/{}/industry/jobs/?include_completed=false", ch.character_id),
        )
        .await
        {
            Ok(list) => Some(
                list.into_iter()
                    .map(|j| NewJobRow {
                        job_id: j.job_id,
                        character_id: ch.character_id,
                        activity_id: j.activity_id,
                        blueprint_type_id: j.blueprint_type_id,
                        product_type_id: j.product_type_id,
                        runs: j.runs,
                        status: j.status,
                        start_date: j.start_date,
                        end_date: j.end_date,
                        facility_id: j.facility_id,
                        cost: j.cost.unwrap_or(0.0),
                    })
                    .collect::<Vec<_>>(),
            ),
            Err(e) => {
                warnings.push(format!("{} jobs: {e}", ch.character_name));
                None
            }
        };

        // 4. Paginated assets + container parent map for root station/structure resolution
        let mut parent_map: HashMap<i64, i64> = HashMap::new();
        let asset_rows = match esi_get_paginated::<EsiAsset>(
            &client,
            &token,
            &format!("/characters/{}/assets/", ch.character_id),
        )
        .await
        {
            Ok(raw_assets) => {
                for a in &raw_assets {
                    parent_map.insert(a.item_id, a.location_id);
                }
                let mapped = raw_assets
                    .into_iter()
                    .map(|a| {
                        let root_loc = resolve_root_location(a.location_id, &parent_map);
                        NewAssetRow {
                            item_id: a.item_id,
                            character_id: ch.character_id,
                            type_id: a.type_id,
                            location_id: a.location_id,
                            root_location_id: root_loc,
                            location_flag: a.location_flag,
                            quantity: a.quantity,
                            is_singleton: a.is_singleton,
                        }
                    })
                    .collect::<Vec<_>>();
                Some(mapped)
            }
            Err(e) => {
                warnings.push(format!("{} assets: {e}", ch.character_name));
                None
            }
        };

        // 5. Paginated personal blueprints (using asset parent_map so BPOs in cans resolve to station/structure)
        let bp_rows = match esi_get_paginated::<EsiBlueprint>(
            &client,
            &token,
            &format!("/characters/{}/blueprints/", ch.character_id),
        )
        .await
        {
            Ok(raw_bps) => Some(
                raw_bps
                    .into_iter()
                    .map(|b| {
                        let root_loc = resolve_root_location(b.location_id, &parent_map);
                        NewBlueprintRow {
                            item_id: b.item_id,
                            character_id: ch.character_id,
                            type_id: b.type_id,
                            location_id: b.location_id,
                            root_location_id: root_loc,
                            location_flag: b.location_flag,
                            quantity: b.quantity,
                            time_efficiency: b.time_efficiency,
                            material_efficiency: b.material_efficiency,
                            runs: b.runs,
                        }
                    })
                    .collect::<Vec<_>>(),
            ),
            Err(e) => {
                warnings.push(format!("{} blueprints: {e}", ch.character_name));
                None
            }
        };

        // 6. Wallet journal
        let journal_rows = match esi_get::<Vec<EsiJournalEntry>>(
            &client,
            &token,
            &format!("/characters/{}/wallet/journal/?page=1", ch.character_id),
        )
        .await
        {
            Ok(list) => list
                .into_iter()
                .map(|r| NewJournalRow {
                    id: r.id,
                    character_id: ch.character_id,
                    date: r.date,
                    ref_type: r.ref_type,
                    amount: r.amount.unwrap_or(0.0),
                    balance: r.balance.unwrap_or(0.0),
                    description: r.description.unwrap_or_default(),
                })
                .collect::<Vec<_>>(),
            Err(e) => {
                warnings.push(format!("{} journal: {e}", ch.character_name));
                Vec::new()
            }
        };

        // 7. Wallet transactions
        let tx_rows = match esi_get::<Vec<EsiTransaction>>(
            &client,
            &token,
            &format!("/characters/{}/wallet/transactions/", ch.character_id),
        )
        .await
        {
            Ok(list) => list
                .into_iter()
                .map(|t| NewTransactionRow {
                    transaction_id: t.transaction_id,
                    character_id: ch.character_id,
                    date: t.date,
                    type_id: t.type_id,
                    quantity: t.quantity,
                    unit_price: t.unit_price,
                    is_buy: t.is_buy,
                    location_id: t.location_id,
                })
                .collect::<Vec<_>>(),
            Err(e) => {
                warnings.push(format!("{} transactions: {e}", ch.character_name));
                Vec::new()
            }
        };

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_secs() as i64;

        {
            let mut conn = state.0.lock().map_err(|e| e.to_string())?;
            db::upsert_character_stats(
                &conn,
                ch.character_id,
                wallet_balance,
                mfg_max,
                sci_max,
                rxn_max,
                now,
            )
            .map_err(|e| e.to_string())?;

            if let Some(jobs) = job_rows {
                db::replace_character_jobs(&mut conn, ch.character_id, &jobs)
                    .map_err(|e| e.to_string())?;
            }
            if let Some(assets) = asset_rows {
                db::replace_character_assets(&mut conn, ch.character_id, &assets)
                    .map_err(|e| e.to_string())?;
            }
            if let Some(bps) = bp_rows {
                db::replace_character_blueprints(&mut conn, ch.character_id, &bps)
                    .map_err(|e| e.to_string())?;
            }
            if !journal_rows.is_empty() {
                db::insert_wallet_journal(&mut conn, &journal_rows).map_err(|e| e.to_string())?;
            }
            if !tx_rows.is_empty() {
                db::insert_wallet_transactions(&mut conn, &tx_rows).map_err(|e| e.to_string())?;
            }
        }

        synced_characters += 1;
    }

    let resolved_names = resolve_missing_type_names(&client, state.inner()).await?;
    let resolved_locations =
        resolve_missing_locations(&client, state.inner(), &mut warnings).await?;

    Ok(SyncReport {
        synced_characters,
        resolved_names,
        resolved_locations,
        warnings,
    })
}

#[tauri::command]
pub fn get_dashboard_data(state: State<'_, DbState>) -> Result<DashboardData, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    db::get_dashboard_data(&conn).map_err(|e| e.to_string())
}