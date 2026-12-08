use crate::auth;
use crate::db::{
    self, DashboardData, DbState, NewJobRow, NewJournalRow, NewTransactionRow,
};
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::State;

const ESI_BASE: &str = "https://esi.evetech.net/latest";
const ESI_COMPAT_DATE: &str = "2026-11-19";
const USER_AGENT: &str = "BuildMyStuff/0.1.1 (https://github.com/ClemsGorthub/build-my-stuff)";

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

#[derive(Serialize)]
pub struct SyncReport {
    pub synced_characters: usize,
    pub resolved_names: usize,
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
            .map_err(|e| format!("Name resolution failed: {e}"))?;

        if !resp.status().is_success() {
            continue;
        }

        if let Ok(entries) = resp.json::<Vec<EsiNameEntry>>().await {
            let pairs: Vec<(i64, String)> = entries.into_iter().map(|e| (e.id, e.name)).collect();
            total_resolved += pairs.len();
            let conn = state.0.lock().map_err(|e| e.to_string())?;
            db::upsert_type_names(&conn, &pairs).map_err(|e| e.to_string())?;
        }
    }

    Ok(total_resolved)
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
            warnings: vec!["No linked characters to sync.".to_string()],
        });
    }

    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(20))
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

        // 4. Wallet journal (latest page, persisted incrementally in SQLite)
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

        // 5. Wallet transactions (persisted incrementally in SQLite)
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
            let conn = state.0.lock().map_err(|e| e.to_string())?;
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
                db::replace_character_jobs(&conn, ch.character_id, &jobs)
                    .map_err(|e| e.to_string())?;
            }
            if !journal_rows.is_empty() {
                db::insert_wallet_journal(&conn, &journal_rows).map_err(|e| e.to_string())?;
            }
            if !tx_rows.is_empty() {
                db::insert_wallet_transactions(&conn, &tx_rows).map_err(|e| e.to_string())?;
            }
        }

        synced_characters += 1;
    }

    let resolved_names = resolve_missing_type_names(&client, state.inner()).await?;

    Ok(SyncReport {
        synced_characters,
        resolved_names,
        warnings,
    })
}

#[tauri::command]
pub fn get_dashboard_data(state: State<'_, DbState>) -> Result<DashboardData, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    db::get_dashboard_data(&conn).map_err(|e| e.to_string())
}