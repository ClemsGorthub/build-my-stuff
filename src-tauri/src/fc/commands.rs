use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{Emitter, Manager, PhysicalPosition, Position, State, WebviewUrl, WebviewWindowBuilder};

use super::{db, eft, esi_sync, integrations, intel, intel_chat, logs, parser, scoring, scouting, sso};

use super::db::{
    BlueStandingsPool, CachedRegion, CachedSystem, Doctrine, DoctrineSummary, PilotIntel,
    RecordedHub, SavedFit, ScoutObservation, SsoAuthRecord,
};
use super::eft::{AmmoRecommendation, ParsedFit};
use super::esi_sync::{EsiFleetPollResult, EsiLiveFleetMember};
use super::integrations::{
    EveMetroIdentity, EveMetroTestResult, IntegrationsConfig, NexumMapSummary, SheetExportResult,
    SheetHubRow, ShortcutEdge, ShortcutSyncSummary,
};
use super::intel_chat::{DiscoveredChatChannel, IntelChatReport};
use super::logs::{CombatLogEvent, LogWatcherStatus};
use super::parser::{ClipboardPayload, DScanEntry, FleetCompMember};
use super::scoring::TacticalSnapshot;
use super::scouting::{
    AllianceReconReport, DeepAuditReport, DeltaStatusView, EssQuadrantInfo, EveScoutWormhole,
    NameCount, RegionShipMetaReport, RouteAheadResult, RouteHopRow, ScoutSystemRow,
    SystemReconReport, UniverseActivityCache,
};

static CLICK_THROUGH: AtomicBool = AtomicBool::new(false);

pub struct LiveSession {
    pub scale_mode: String,
    pub filter_mode: String,
    pub active_doctrine_id: Option<i64>,
    pub use_live_esi_fleet: bool,
    pub esi_fleet_members: Vec<EsiLiveFleetMember>,
    pub esi_fleet_status: EsiFleetPollResult,
    pub pasted_fleet_members: Vec<FleetCompMember>,
    pub blue_pool: BlueStandingsPool,
    pub blue_tickers: Vec<String>,
    pub dscan_entries: Vec<DScanEntry>,
    pub local_pilots: Vec<String>,
    pub combat_events: Vec<CombatLogEvent>,
    // Slice 5 Scouting & Home Safety settings
    pub home_system: String,
    pub home_alert_jumps: i64,
}

impl Default for LiveSession {
    fn default() -> Self {
        Self {
            scale_mode: "small_gang".to_string(),
            filter_mode: "fleet_blues".to_string(),
            active_doctrine_id: None,
            use_live_esi_fleet: true,
            esi_fleet_members: Vec::new(),
            esi_fleet_status: EsiFleetPollResult {
                in_fleet: false,
                fleet_id: None,
                fc_role: String::new(),
                can_read_members: false,
                status_message: "Not logged in to EVE SSO".to_string(),
                members: Vec::new(),
            },
            pasted_fleet_members: Vec::new(),
            blue_pool: BlueStandingsPool::default(),
            blue_tickers: Vec::new(),
            dscan_entries: Vec::new(),
            local_pilots: Vec::new(),
            combat_events: Vec::new(),
            home_system: String::new(),
            home_alert_jumps: 5,
        }
    }
}

pub struct FcState {
    pub conn: Mutex<Connection>,
    pub db_path: String,
    pub session: Mutex<LiveSession>,
    pub sso_auth: Mutex<Option<SsoAuthRecord>>,
    pub esi_name_cache: Mutex<HashMap<i64, String>>,
    pub custom_logs_dir: Arc<Mutex<Option<String>>>,
    pub log_status: Arc<Mutex<LogWatcherStatus>>,
    // Slice 5 Shared Scouting & Intel State
    pub watched_intel_channels: Arc<Mutex<Vec<String>>>,
    pub known_system_names: Arc<Mutex<HashSet<String>>>,
    pub intel_feed: Arc<Mutex<Vec<IntelChatReport>>>,
    pub universe_activity: Mutex<UniverseActivityCache>,
    pub alliance_name_cache: Mutex<HashMap<i64, String>>,
    pub route_dist_cache: Mutex<HashMap<(i64, i64), i64>>,
    pub zkill_ship_cache: Mutex<HashMap<(String, i64), (i64, i64, Vec<NameCount>)>>,
    // Slice 7 Google Sheets + Nexum / EVE-Scout / EVE Metro Shortcut State
    pub integrations_cfg: Mutex<IntegrationsConfig>,
    pub shortcut_edges: Mutex<Vec<ShortcutEdge>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SsoStatusView {
    pub client_id: String,
    pub logged_in: bool,
    pub character_id: i64,
    pub character_name: String,
    pub corporation_id: i64,
    pub alliance_id: i64,
    pub blue_alliances: usize,
    pub blue_corps: usize,
    pub blue_chars: usize,
    pub last_standings_sync_epoch: i64,
    pub use_live_esi_fleet: bool,
    pub fleet_status: EsiFleetPollResult,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetSyncEventPayload {
    pub sso: SsoStatusView,
    pub snapshot: TacticalSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardIngestResult {
    pub detected_kind: String,
    pub message: String,
    pub snapshot: TacticalSnapshot,
    pub local_pilots_count: usize,
    pub fleet_count: usize,
    pub eft_raw: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalIntelView {
    pub total_local: usize,
    pub filtered_blue_count: usize,
    pub hostile_count: usize,
    pub pilots: Vec<PilotIntel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoutingConfigView {
    pub current_system: String,
    pub home_system: String,
    pub home_alert_jumps: i64,
    pub watched_channels: Vec<String>,
    pub watched_files: Vec<String>,
    pub logs_active: bool,
}

fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn build_snapshot_locked(conn: &Connection, sess: &LiveSession) -> TacticalSnapshot {
    scoring::compute_tactical_snapshot(
        conn,
        sess.active_doctrine_id,
        &sess.scale_mode,
        &sess.filter_mode,
        sess.use_live_esi_fleet,
        &sess.esi_fleet_members,
        &sess.pasted_fleet_members,
        &sess.blue_pool,
        &sess.blue_tickers,
        &sess.dscan_entries,
        &sess.combat_events,
    )
}

fn build_sso_view_from_state(state: &FcState) -> SsoStatusView {
    let client_id = state
        .conn
        .lock()
        .ok()
        .and_then(|c| db::get_setting(&c, "eve_client_id"))
        .unwrap_or_default();
    let auth = state.sso_auth.lock().ok().and_then(|a| a.clone());
    let (blue_alliances, blue_corps, blue_chars, last_sync, use_live, fleet_status) =
        match state.session.lock() {
            Ok(s) => (
                s.blue_pool.alliance_ids.len(),
                s.blue_pool.corp_ids.len(),
                s.blue_pool.character_ids.len(),
                s.blue_pool.last_sync_epoch,
                s.use_live_esi_fleet,
                s.esi_fleet_status.clone(),
            ),
            Err(_) => (
                0,
                0,
                0,
                0,
                true,
                EsiFleetPollResult {
                    in_fleet: false,
                    fleet_id: None,
                    fc_role: String::new(),
                    can_read_members: false,
                    status_message: "Session unavailable".to_string(),
                    members: Vec::new(),
                },
            ),
        };

    match auth {
        Some(a) => SsoStatusView {
            client_id: if !a.client_id.is_empty() {
                a.client_id
            } else {
                client_id
            },
            logged_in: true,
            character_id: a.character_id,
            character_name: a.character_name,
            corporation_id: a.corporation_id,
            alliance_id: a.alliance_id,
            blue_alliances,
            blue_corps,
            blue_chars,
            last_standings_sync_epoch: last_sync,
            use_live_esi_fleet: use_live,
            fleet_status,
        },
        None => SsoStatusView {
            client_id,
            logged_in: false,
            character_id: 0,
            character_name: String::new(),
            corporation_id: 0,
            alliance_id: 0,
            blue_alliances,
            blue_corps,
            blue_chars,
            last_standings_sync_epoch: last_sync,
            use_live_esi_fleet: use_live,
            fleet_status,
        },
    }
}

/// Ensures global ESI kills/jumps/sov cache is fresh (< 15 min old and before ESI hourly expiry),
/// and persists any newly rolled ESI hourly kills bucket into SQLite for instant region-wide deltas.
async fn ensure_universe_activity(state: &FcState) -> Result<UniverseActivityCache, String> {
    let now = now_epoch();
    let existing = state
        .universe_activity
        .lock()
        .map(|u| u.clone())
        .unwrap_or_default();
    let before_expiry = existing.kills_expires_epoch == 0 || now < existing.kills_expires_epoch;
    if existing.updated_epoch > 0 && now - existing.updated_epoch < 900 && before_expiry {
        return Ok(existing);
    }

    let fresh = scouting::fetch_universe_activity().await?;
    if !fresh.kills.is_empty() {
        if let Ok(conn) = state.conn.lock() {
            let _ = db::save_npc_kill_snapshot(&conn, fresh.kills_bucket_epoch, &fresh.kills);
        }
    }
    if let Ok(mut guard) = state.universe_activity.lock() {
        *guard = fresh.clone();
    }
    Ok(fresh)
}

/// Resolves a solar system name from SQLite cache or public ESI, caching it permanently.
async fn resolve_system_cached_opts(
    state: &FcState,
    name: &str,
    require_coords: bool,
) -> Result<CachedSystem, String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("System name cannot be empty.".to_string());
    }
    {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        if let Some(sys) = db::get_cached_system_by_name(&conn, clean) {
            if !require_coords || sys.has_coords {
                return Ok(sys);
            }
        }
    }
    let resolved = scouting::resolve_single_system_from_esi(clean).await?;
    {
        if let Ok(conn) = state.conn.lock() {
            let _ = db::upsert_systems(&conn, &[resolved.clone()]);
        }
        if let Ok(mut ks) = state.known_system_names.lock() {
            ks.insert(resolved.system_name.to_lowercase());
        }
    }
    Ok(resolved)
}

async fn resolve_system_cached(state: &FcState, name: &str) -> Result<CachedSystem, String> {
    resolve_system_cached_opts(state, name, false).await
}

/// Helper: gets cached shortest-path jump distance between two system IDs (queries ESI if missing).
async fn get_cached_jump_dist(state: &FcState, origin_id: i64, dest_id: i64) -> Option<i64> {
    if origin_id == dest_id {
        return Some(0);
    }
    if let Ok(cache) = state.route_dist_cache.lock() {
        if let Some(&d) = cache.get(&(origin_id, dest_id)) {
            return Some(d);
        }
    }
    if let Ok(hops) = scouting::fetch_esi_route(origin_id, dest_id, "shortest").await {
        let dist = (hops.len() as i64 - 1).max(0);
        if let Ok(mut cache) = state.route_dist_cache.lock() {
            cache.insert((origin_id, dest_id), dist);
            cache.insert((dest_id, origin_id), dist);
        }
        return Some(dist);
    }
    None
}

// --- Window Controls ---
#[tauri::command]
pub fn set_click_through(window: tauri::WebviewWindow, ignore: bool) -> Result<(), String> {
    CLICK_THROUGH.store(ignore, Ordering::SeqCst);
    window
        .set_ignore_cursor_events(ignore)
        .map_err(|e| e.to_string())?;
    let _ = window.emit("overlay-lock-changed", ignore);
    Ok(())
}

#[tauri::command]
pub fn set_overlay_size(window: tauri::WebviewWindow, width: f64, height: f64) -> Result<(), String> {
    window
        .set_size(tauri::Size::Logical(tauri::LogicalSize::new(width, height)))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn open_intel_window(app: tauri::AppHandle) -> Result<(), String> {
    open_scouting_window(app).await
}

#[tauri::command]
pub async fn open_scouting_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("scouting") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(());
    }

    // Build hidden first so it opens straight onto the second monitor without flashing on Monitor 1
    let win = WebviewWindowBuilder::new(&app, "scouting", WebviewUrl::App("scouting.html".into()))
        .title("EVE FC Scouting, Deep Recon & Alliance Intel")
        .inner_size(1260.0, 820.0)
        .min_inner_size(900.0, 580.0)
        .resizable(true)
        .decorations(true)
        .transparent(false)
        .always_on_top(false)
        .visible(false)
        .build()
        .map_err(|e| format!("Failed to open Scouting window: {}", e))?;

    let current_mon = app
        .get_webview_window("main")
        .and_then(|m| m.current_monitor().ok().flatten());

    if let Ok(monitors) = app.available_monitors() {
        let target_mon = monitors.into_iter().find(|m| match &current_mon {
            Some(cur) => m.position() != cur.position(),
            None => false,
        });

        if let Some(mon) = target_mon {
            let pos = mon.position();
            let _ = win.set_position(Position::Physical(PhysicalPosition::new(
                pos.x + 40,
                pos.y + 40,
            )));
        }
    }

    let _ = win.show();
    let _ = win.set_focus();
    Ok(())
}

#[tauri::command]
pub fn get_db_path(state: State<FcState>) -> String {
    state.db_path.clone()
}

// --- Slice 5: Scouting, Route Ahead, System Recon & Fleet/Alliance Intel Commands ---
#[tauri::command]
pub fn get_scouting_config(state: State<FcState>) -> ScoutingConfigView {
    let (current_system, watched_files, logs_active) = state
        .log_status
        .lock()
        .map(|s| {
            (
                s.current_system.clone(),
                s.watched_intel_files.clone(),
                s.active,
            )
        })
        .unwrap_or_else(|_| ("Unknown".to_string(), Vec::new(), false));

    let (home_system, home_alert_jumps) = state
        .session
        .lock()
        .map(|s| (s.home_system.clone(), s.home_alert_jumps))
        .unwrap_or_else(|_| (String::new(), 5));

    let watched_channels = state
        .watched_intel_channels
        .lock()
        .map(|v| v.clone())
        .unwrap_or_default();

    ScoutingConfigView {
        current_system,
        home_system,
        home_alert_jumps,
        watched_channels,
        watched_files,
        logs_active,
    }
}

#[tauri::command]
pub fn save_scouting_config(
    state: State<FcState>,
    home_system: String,
    home_alert_jumps: i64,
    watched_channels: Vec<String>,
) -> Result<ScoutingConfigView, String> {
    let clean_home = home_system.trim().to_string();
    let clamped_jumps = home_alert_jumps.clamp(1, 30);
    let clean_chans: Vec<String> = watched_channels
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        db::set_setting(&conn, "home_system", &clean_home)?;
        db::set_setting(&conn, "home_alert_jumps", &clamped_jumps.to_string())?;
        let chans_json =
            serde_json::to_string(&clean_chans).unwrap_or_else(|_| "[]".to_string());
        db::set_setting(&conn, "watched_intel_channels", &chans_json)?;
    }

    if let Ok(mut sess) = state.session.lock() {
        sess.home_system = clean_home;
        sess.home_alert_jumps = clamped_jumps;
    }
    if let Ok(mut wc) = state.watched_intel_channels.lock() {
        *wc = clean_chans;
    }

    Ok(get_scouting_config(state))
}

#[tauri::command]
pub fn discover_intel_channels(state: State<FcState>) -> Vec<DiscoveredChatChannel> {
    let override_dir = state.custom_logs_dir.lock().ok().and_then(|g| g.clone());
    if let Some(dir) = logs::detect_eve_logs_dir(override_dir.as_deref()) {
        return intel_chat::discover_recent_chat_channels(&dir.join("Chatlogs"));
    }
    Vec::new()
}

/// Returns recent Fleet + Alliance intel reports, enriching jump distances from Current & Home systems
/// and flagging Home Safety Threats within `home_alert_jumps`.
#[tauri::command]
pub async fn get_intel_feed(
    state: State<'_, FcState>,
    include_junk: bool,
    max_age_minutes: i64,
) -> Result<Vec<IntelChatReport>, String> {
    let now = now_epoch();
    let cutoff = now - (max_age_minutes.max(1) * 60);

    let (current_sys_name, home_sys_name, home_alert_jumps) = {
        let cur = state
            .log_status
            .lock()
            .map(|s| s.current_system.clone())
            .unwrap_or_default();
        let (home, hj) = state
            .session
            .lock()
            .map(|s| (s.home_system.clone(), s.home_alert_jumps))
            .unwrap_or_else(|_| (String::new(), 5));
        (cur, home, hj)
    };

    let cur_id = if !current_sys_name.is_empty() && current_sys_name != "Unknown" {
        resolve_system_cached(&state, &current_sys_name)
            .await
            .ok()
            .map(|s| s.system_id)
    } else {
        None
    };

    let home_id = if !home_sys_name.is_empty() {
        resolve_system_cached(&state, &home_sys_name)
            .await
            .ok()
            .map(|s| s.system_id)
    } else {
        cur_id
    };

    let mut feed: Vec<IntelChatReport> = if let Ok(mut guard) = state.intel_feed.lock() {
        guard.retain(|r| r.timestamp_epoch >= cutoff);
        guard.clone()
    } else {
        Vec::new()
    };

    feed.retain(|r| r.timestamp_epoch >= cutoff && (include_junk || !r.is_junk));
    feed.sort_by(|a, b| b.timestamp_epoch.cmp(&a.timestamp_epoch)); // Newest first by real EVE timestamp
    feed.truncate(80);

    // Enrich top 25 non-junk reports that mention a solar system with cached jump distances
    let mut enriched_count = 0usize;
    for rep in &mut feed {
        if rep.is_junk || rep.systems.is_empty() || enriched_count >= 25 {
            continue;
        }
        enriched_count += 1;
        let first_sys = rep.systems[0].clone();
        if let Ok(sys_info) = resolve_system_cached(&state, &first_sys).await {
            if let Some(cid) = cur_id {
                rep.jumps_from_current = get_cached_jump_dist(&state, cid, sys_info.system_id).await;
            }
            if let Some(hid) = home_id {
                rep.jumps_from_home = get_cached_jump_dist(&state, hid, sys_info.system_id).await;
                let is_clear_only = rep.tags.len() == 1 && rep.tags[0] == "CLEAR";
                if !is_clear_only {
                    if let Some(jh) = rep.jumps_from_home {
                        if jh <= home_alert_jumps {
                            rep.is_home_threat = true;
                            if !rep.tags.contains(&"HOME".to_string()) {
                                rep.tags.insert(0, "HOME".to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(feed)
}

#[tauri::command]
pub fn simulate_intel_chat(app: tauri::AppHandle, state: State<FcState>) -> Result<usize, String> {
    let home = state
        .session
        .lock()
        .map(|s| s.home_system.clone())
        .unwrap_or_default();
    let cur = state
        .log_status
        .lock()
        .map(|s| s.current_system.clone())
        .unwrap_or_default();
    let sample_home = if !home.is_empty() {
        home
    } else if !cur.is_empty() && cur != "Unknown" {
        cur
    } else {
        "9HXQ-G".to_string()
    };

    let known = state
        .known_system_names
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();

    let now = now_epoch();
    let ts_now = intel_chat::format_eve_chat_timestamp_utc(now);
    let ts_1m = intel_chat::format_eve_chat_timestamp_utc(now - 45);
    let ts_2m = intel_chat::format_eve_chat_timestamp_utc(now - 90);
    let ts_3m = intel_chat::format_eve_chat_timestamp_utc(now - 140);
    let ts_4m = intel_chat::format_eve_chat_timestamp_utc(now - 200);

    let samples = [
        (
            "Alliance Intel",
            "ALLIANCE",
            format!(
                "[ {} ] ScoutOne > {} 4x Loki + Sabre + Huginn spiking local, bubble on gate",
                ts_4m, sample_home
            ),
        ),
        (
            "Alliance Intel",
            "ALLIANCE",
            format!(
                "[ {} ] HomeDefense > ZXB-VC hostiles robbing ESS main bank, 2x Vagabond + Scythe",
                ts_3m
            ),
        ),
        (
            "Fleet",
            "FLEET",
            format!("[ {} ] LinePilot > o7", ts_2m),
        ),
        (
            "Fleet",
            "FLEET",
            format!(
                "[ {} ] ForwardScout > GE-8JV clr nv, next gate clean",
                ts_1m
            ),
        ),
        (
            "Alliance Intel",
            "ALLIANCE",
            format!(
                "[ {} ] CynoWatch > 1DQ1-A Arazu spotted on dscan, possible cyno / blops",
                ts_now
            ),
        ),
    ];

    let mut added = 0usize;
    for (chan, kind, line) in samples {
        if let Some(rep) = intel_chat::parse_intel_chat_line(&line, chan, kind, &known) {
            if let Ok(mut feed) = state.intel_feed.lock() {
                feed.push(rep.clone());
                added += 1;
            }
            let _ = app.emit("eve-intel-chat-event", rep);
        }
    }
    Ok(added)
}

#[tauri::command]
pub fn clear_intel_feed(state: State<FcState>) -> Result<(), String> {
    if let Ok(mut feed) = state.intel_feed.lock() {
        feed.clear();
    }
    Ok(())
}

#[tauri::command]
pub async fn list_eve_regions(state: State<'_, FcState>) -> Result<Vec<CachedRegion>, String> {
    {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        let cached = db::list_cached_regions(&conn)?;
        if !cached.is_empty() {
            return Ok(cached);
        }
    }

    let fetched = scouting::fetch_kspace_regions().await?;
    {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        db::upsert_regions(&conn, &fetched)?;
    }
    Ok(fetched)
}

#[tauri::command]
pub async fn scan_region_targets(
    state: State<'_, FcState>,
    region_id: i64,
    mode: String,
    origin_system_name: String,
    staging_system_name: Option<String>,
    jump_range_ly: Option<f64>,
    max_jumps: Option<i64>,
    force_refresh: bool,
    use_shortcuts: Option<bool>,
    fleet_ship_size: Option<String>,
    skip_crit_eol: Option<bool>,
) -> Result<Vec<ScoutSystemRow>, String> {
    if force_refresh {
        if let Ok(mut act) = state.universe_activity.lock() {
            act.updated_epoch = 0;
        }
    }

    let want_coords = staging_system_name
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);

    let systems = {
        let existing = {
            let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
            db::list_cached_systems_by_region(&conn, region_id)?
        };
        let has_hubs_for_ly = state.conn.lock().ok().and_then(|c| db::list_recorded_hubs(&c).ok()).map(|v| !v.is_empty()).unwrap_or(false);
        let coords_ok = (!want_coords && !has_hubs_for_ly) || existing.iter().any(|s| s.has_coords);
        if !existing.is_empty() && coords_ok {
            existing
        } else {
            let fetched = scouting::fetch_region_systems(region_id).await?;
            {
                let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
                db::upsert_systems(&conn, &fetched)?;
            }
            if let Ok(mut ks) = state.known_system_names.lock() {
                for s in &fetched {
                    ks.insert(s.system_name.to_lowercase());
                }
            }
            fetched
        }
    };

    let activity = ensure_universe_activity(&state).await?;

    let origin_id = if !origin_system_name.trim().is_empty() && origin_system_name != "Unknown" {
        resolve_system_cached(&state, &origin_system_name)
            .await
            .ok()
            .map(|s| s.system_id)
    } else {
        None
    };

    let staging_sys = match staging_system_name {
        Some(ref sn) if !sn.trim().is_empty() => resolve_system_cached_opts(&state, sn, true).await.ok(),
        _ => None,
    };

    let blue_pool = state
        .session
        .lock()
        .map(|s| s.blue_pool.clone())
        .unwrap_or_default();
    let recent_intel = state
        .intel_feed
        .lock()
        .map(|f| f.clone())
        .unwrap_or_default();
    let scout_obs = state
        .conn
        .lock()
        .ok()
        .and_then(|c| db::list_scout_observations(&c).ok())
        .unwrap_or_default();
    let recorded_hubs = state
        .conn
        .lock()
        .ok()
        .and_then(|c| db::list_recorded_hubs(&c).ok())
        .unwrap_or_default();
    let shortcut_edges = state
        .shortcut_edges
        .lock()
        .map(|e| e.clone())
        .unwrap_or_default();
    let cfg = state
        .integrations_cfg
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    let mut alliance_cache = state
        .alliance_name_cache
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    let mut route_cache = state
        .route_dist_cache
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();

    let prev_npc_snapshot = state
        .conn
        .lock()
        .ok()
        .and_then(|c| db::load_previous_npc_snapshot(&c, activity.kills_bucket_epoch));
    let prev_npc_ref = prev_npc_snapshot.as_ref().map(|(ep, map)| (*ep, map));

    let rows = scouting::score_region_systems(
        &systems,
        &activity,
        prev_npc_ref,
        &blue_pool,
        origin_id,
        staging_sys.as_ref(),
        jump_range_ly.unwrap_or(0.0),
        &mode,
        max_jumps,
        &recent_intel,
        &scout_obs,
        &recorded_hubs,
        &shortcut_edges,
        use_shortcuts.unwrap_or(cfg.use_shortcuts_default),
        fleet_ship_size.as_deref().unwrap_or(&cfg.fleet_ship_size),
        skip_crit_eol.unwrap_or(cfg.skip_crit_eol),
        &mut alliance_cache,
        &mut route_cache,
    )
    .await;

    if let Ok(mut ac) = state.alliance_name_cache.lock() {
        *ac = alliance_cache;
    }
    if let Ok(mut rc) = state.route_dist_cache.lock() {
        *rc = route_cache;
    }

    Ok(rows)
}

#[tauri::command]
pub async fn get_route_ahead(
    state: State<'_, FcState>,
    origin_name: String,
    destination_name: String,
    route_flag: String,
    use_shortcuts: Option<bool>,
    fleet_ship_size: Option<String>,
    skip_crit_eol: Option<bool>,
) -> Result<RouteAheadResult, String> {
    let origin = resolve_system_cached(&state, &origin_name).await?;
    let dest = resolve_system_cached(&state, &destination_name).await?;

    let direct_hop_ids =
        scouting::fetch_esi_route(origin.system_id, dest.system_id, &route_flag).await?;
    let direct_gate_jumps = direct_hop_ids.len().saturating_sub(1);

    let cfg = state
        .integrations_cfg
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    let shortcut_edges = state
        .shortcut_edges
        .lock()
        .map(|e| e.clone())
        .unwrap_or_default();

    let want_shortcuts = use_shortcuts.unwrap_or(cfg.use_shortcuts_default);
    let ship_size = fleet_ship_size.unwrap_or(cfg.fleet_ship_size);
    let skip_crit = skip_crit_eol.unwrap_or(cfg.skip_crit_eol);

    let mut route_cache = state
        .route_dist_cache
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();

    let chosen_hybrid = if want_shortcuts && !shortcut_edges.is_empty() {
        scouting::find_best_hybrid_route(
            origin.system_id,
            dest.system_id,
            direct_gate_jumps,
            &route_flag,
            &shortcut_edges,
            &ship_size,
            skip_crit,
            &mut route_cache,
        )
        .await
    } else {
        None
    };

    if let Ok(mut rc) = state.route_dist_cache.lock() {
        *rc = route_cache;
    }

    let activity = ensure_universe_activity(&state).await?;
    let blue_pool = state
        .session
        .lock()
        .map(|s| s.blue_pool.clone())
        .unwrap_or_default();
    let recent_intel = state
        .intel_feed
        .lock()
        .map(|f| f.clone())
        .unwrap_or_default();
    let now = now_epoch();

    let client = reqwest::Client::builder()
        .user_agent("EVE-FC-Target-Priority-Overlay/0.7.0 (Hybrid Route Ahead)")
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    // Build ordered list of (system_id, fallback_name, hop_kind, shortcut_source, shortcut_detail)
    let mut raw_steps: Vec<(i64, Option<String>, String, String, String)> = Vec::new();
    let (used_shortcut, shortcut_summary, total_jumps, jumps_saved) = match chosen_hybrid {
        Some(hyb) => {
            for (idx, sid) in hyb.gate_hops_in.iter().enumerate() {
                raw_steps.push((
                    *sid,
                    None,
                    if idx == 0 {
                        "START".to_string()
                    } else {
                        "GATE".to_string()
                    },
                    String::new(),
                    String::new(),
                ));
            }
            for ws in &hyb.wh_steps {
                let is_pochven_gate = ws.wh_type.eq_ignore_ascii_case("Pochven Gate");
                let (hop_kind, sc_src, detail) = if is_pochven_gate {
                    (
                        "GATE".to_string(),
                        "POCHVEN".to_string(),
                        format!("Pochven Highway Gate ({})", ws.map_name),
                    )
                } else {
                    let mut detail_parts = vec![
                        format!("{} / {}", ws.sig_in, ws.sig_out),
                        ws.wh_type.clone(),
                        ws.max_ship_size.clone(),
                        ws.mass_status.clone(),
                    ];
                    if ws.is_eol {
                        detail_parts.push("EOL".to_string());
                    }
                    (
                        "WORMHOLE".to_string(),
                        ws.source_tool.clone(),
                        format!("{} ({})", detail_parts.join(" • "), ws.map_name),
                    )
                };
                raw_steps.push((
                    ws.to_system_id,
                    Some(ws.to_system_name.clone()),
                    hop_kind,
                    sc_src,
                    detail,
                ));
            }
            for sid in hyb.gate_hops_out.iter().skip(1) {
                raw_steps.push((*sid, None, "GATE".to_string(), String::new(), String::new()));
            }
            let saved = direct_gate_jumps.saturating_sub(hyb.total_jumps);
            (true, hyb.summary, hyb.total_jumps, saved)
        }
        None => {
            for (idx, sid) in direct_hop_ids.iter().enumerate() {
                raw_steps.push((
                    *sid,
                    None,
                    if idx == 0 {
                        "START".to_string()
                    } else {
                        "GATE".to_string()
                    },
                    String::new(),
                    String::new(),
                ));
            }
            let note = if want_shortcuts && shortcut_edges.is_empty() {
                "Direct gates (no Nexum/EVE-Scout shortcuts synced yet)".to_string()
            } else if want_shortcuts {
                format!(
                    "Direct gates ({} jumps) — no shorter wormhole shortcut found for {} hull",
                    direct_gate_jumps, ship_size
                )
            } else {
                "Direct stargates only (Shortcuts disabled)".to_string()
            };
            (false, note, direct_gate_jumps, 0)
        }
    };

    // Resolve system metadata for each hop (using fallback name for simulated/J-space systems if ESI 404s)
    let mut hop_systems: Vec<(CachedSystem, String, String, String)> =
        Vec::with_capacity(raw_steps.len());
    let mut missing_alliances: Vec<i64> = Vec::new();
    let mut alliance_cache = state
        .alliance_name_cache
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();

    for (sid, fallback_name, hop_kind, sc_src, sc_det) in raw_steps {
        let cached = {
            let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
            db::get_cached_system_by_id(&conn, sid)
        };
        let sys = match cached {
            Some(s) => s,
            None => match scouting::fetch_single_system_by_id(&client, sid).await {
                Ok(fetched) => {
                    if let Ok(conn) = state.conn.lock() {
                        let _ = db::upsert_systems(&conn, &[fetched.clone()]);
                    }
                    fetched
                }
                Err(_) => CachedSystem {
                    system_id: sid,
                    system_name: fallback_name.unwrap_or_else(|| format!("J-Space {}", sid)),
                    region_id: 0,
                    region_name: "W-Space".to_string(),
                    security_status: -1.0,
                    pos_x: 0.0,
                    pos_y: 0.0,
                    pos_z: 0.0,
                    has_coords: false,
                },
            },
        };
        if let Some(&aid) = activity.sov_alliance.get(&sys.system_id) {
            if aid > 0 && !alliance_cache.contains_key(&aid) {
                missing_alliances.push(aid);
            }
        }
        hop_systems.push((sys, hop_kind, sc_src, sc_det));
    }

    if !missing_alliances.is_empty() {
        let resolved = scouting::resolve_ids_to_names(&client, &missing_alliances).await;
        for (id, name) in resolved {
            alliance_cache.insert(id, name);
        }
        if let Ok(mut ac) = state.alliance_name_cache.lock() {
            *ac = alliance_cache.clone();
        }
    }

    let recorded_hubs = state
        .conn
        .lock()
        .ok()
        .and_then(|c| db::list_recorded_hubs(&c).ok())
        .unwrap_or_default();
    let route_cache_snap = state
        .route_dist_cache
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();

    let mut hops: Vec<RouteHopRow> = Vec::with_capacity(hop_systems.len());
    for (idx, (s, hop_kind, sc_src, sc_det)) in hop_systems.into_iter().enumerate() {
        let (npc, ship_k, pod_k) = activity
            .kills
            .get(&s.system_id)
            .copied()
            .unwrap_or((0, 0, 0));
        let jumps_1h = activity.jumps.get(&s.system_id).copied().unwrap_or(0);
        let sov_id = activity.sov_alliance.get(&s.system_id).copied().unwrap_or(0);
        let is_blue_sov = sov_id > 0 && blue_pool.alliance_ids.contains(&sov_id);
        let sov_name = if integrations::is_pochven_system_name(&s.system_name) {
            "Pochven (Triglavian)".to_string()
        } else if !integrations::is_kspace_system_id(s.system_id) {
            "Wormhole Space".to_string()
        } else if sov_id > 0 {
            alliance_cache
                .get(&sov_id)
                .cloned()
                .unwrap_or_else(|| format!("Alliance {}", sov_id))
        } else if s.security_status >= 0.45 {
            "High-Sec".to_string()
        } else if s.security_status > 0.0 {
            "Low-Sec".to_string()
        } else {
            "NPC Null".to_string()
        };

        let intel_alerts: Vec<String> = recent_intel
            .iter()
            .rev()
            .filter(|r| {
                !r.is_junk
                    && now - r.timestamp_epoch <= 1200
                    && r.systems
                        .iter()
                        .any(|sys_n| sys_n.eq_ignore_ascii_case(&s.system_name))
            })
            .take(3)
            .map(|r| {
                format!(
                    "[{}] {}",
                    r.tags.first().cloned().unwrap_or_else(|| "INTEL".to_string()),
                    r.raw_message
                )
            })
            .collect();

        let has_camp_intel = intel_alerts
            .iter()
            .any(|a| a.contains("[CAMP]") || a.contains("[CYNO]"));
        let gatecamp_risk = if has_camp_intel || ship_k >= 8 || pod_k >= 5 {
            "HIGH"
        } else if !intel_alerts.is_empty() || ship_k >= 3 || pod_k >= 2 {
            "MED"
        } else {
            "LOW"
        };

        let hub_proximity_warning =
            scouting::route_hop_hub_warning(&s, &recorded_hubs, &route_cache_snap);

        hops.push(RouteHopRow {
            hop_index: idx,
            system_id: s.system_id,
            system_name: s.system_name,
            security_status: s.security_status,
            sov_alliance_name: sov_name,
            is_blue_sov,
            ship_jumps_1h: jumps_1h,
            ship_kills_1h: ship_k,
            pod_kills_1h: pod_k,
            npc_kills_1h: npc,
            gatecamp_risk: gatecamp_risk.to_string(),
            intel_alerts,
            hop_kind,
            shortcut_source: sc_src,
            shortcut_detail: sc_det,
            hub_proximity_warning,
        });
    }

    Ok(RouteAheadResult {
        origin_name: origin.system_name,
        destination_name: dest.system_name,
        route_flag,
        total_jumps,
        direct_gate_jumps,
        jumps_saved,
        used_shortcut,
        shortcut_summary,
        hops,
    })
}

#[tauri::command]
pub async fn get_system_recon(
    state: State<'_, FcState>,
    system_name: String,
    origin_system_name: String,
    staging_system_name: Option<String>,
    jump_range_ly: Option<f64>,
) -> Result<SystemReconReport, String> {
    let want_coords = staging_system_name
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    let target = resolve_system_cached_opts(&state, &system_name, true).await?;
    let activity = ensure_universe_activity(&state).await?;

    let jumps_away = if !origin_system_name.trim().is_empty() && origin_system_name != "Unknown" {
        if let Ok(orig) = resolve_system_cached(&state, &origin_system_name).await {
            get_cached_jump_dist(&state, orig.system_id, target.system_id).await
        } else {
            None
        }
    } else {
        None
    };

    let staging_sys = match staging_system_name {
        Some(ref sn) if !sn.trim().is_empty() => resolve_system_cached_opts(&state, sn, true).await.ok(),
        _ => None,
    };

    let blue_pool = state
        .session
        .lock()
        .map(|s| s.blue_pool.clone())
        .unwrap_or_default();
    let recent_intel = state
        .intel_feed
        .lock()
        .map(|f| f.clone())
        .unwrap_or_default();
    let (latest_obs, recorded_hubs) = state
        .conn
        .lock()
        .ok()
        .map(|c| {
            let obs = db::list_scout_observations(&c)
                .ok()
                .and_then(|list| {
                    list.into_iter()
                        .find(|o| o.system_name.eq_ignore_ascii_case(&target.system_name))
                });
            let hubs = db::list_recorded_hubs(&c).unwrap_or_default();
            (obs, hubs)
        })
        .unwrap_or((None, Vec::new()));
    let mut alliance_cache = state
        .alliance_name_cache
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    let mut route_cache = state
        .route_dist_cache
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();

    let report = scouting::fetch_system_recon(
        &target,
        &activity,
        &blue_pool,
        jumps_away,
        staging_sys.as_ref(),
        jump_range_ly.unwrap_or(0.0),
        &recent_intel,
        latest_obs,
        &recorded_hubs,
        &mut route_cache,
        &mut alliance_cache,
    )
    .await?;

    if let Ok(mut ac) = state.alliance_name_cache.lock() {
        *ac = alliance_cache;
    }
    if let Ok(mut rc) = state.route_dist_cache.lock() {
        *rc = route_cache;
    }

    Ok(report)
}

// --- Slice 6: On-Demand Deep Audit, ESS Key Quadrants, Alliance Dossier, EVE-Scout WH, Scout Log ---
#[tauri::command]
pub fn get_ess_quadrants() -> Vec<EssQuadrantInfo> {
    scouting::ess_quadrant_table()
}

#[tauri::command]
pub async fn get_region_ship_meta(
    state: State<'_, FcState>,
    region_id: i64,
    force_refresh: bool,
) -> Result<RegionShipMetaReport, String> {
    let systems = {
        let existing = {
            let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
            db::list_cached_systems_by_region(&conn, region_id)?
        };
        if !existing.is_empty() {
            existing
        } else {
            let fetched = scouting::fetch_region_systems(region_id).await?;
            {
                let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
                db::upsert_systems(&conn, &fetched)?;
            }
            fetched
        }
    };

    let region_name = systems
        .first()
        .map(|s| s.region_name.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            state
                .conn
                .lock()
                .ok()
                .and_then(|c| db::list_cached_regions(&c).ok())
                .and_then(|list| {
                    list.into_iter()
                        .find(|r| r.region_id == region_id)
                        .map(|r| r.region_name)
                })
                .unwrap_or_else(|| format!("Region {}", region_id))
        });

    let activity = ensure_universe_activity(&state).await?;
    let blue_pool = state
        .session
        .lock()
        .map(|s| s.blue_pool.clone())
        .unwrap_or_default();
    let mut alliance_cache = state
        .alliance_name_cache
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    let mut ship_cache = state
        .zkill_ship_cache
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();

    let report = scouting::fetch_region_ship_meta(
        region_id,
        &region_name,
        &systems,
        &activity,
        &blue_pool,
        force_refresh,
        &mut alliance_cache,
        &mut ship_cache,
    )
    .await?;

    if let Ok(mut ac) = state.alliance_name_cache.lock() {
        *ac = alliance_cache;
    }
    if let Ok(mut sc) = state.zkill_ship_cache.lock() {
        *sc = ship_cache;
    }

    Ok(report)
}

#[tauri::command]
pub async fn run_system_deep_audit(
    state: State<'_, FcState>,
    system_name: String,
) -> Result<DeepAuditReport, String> {
    let target = resolve_system_cached(&state, &system_name).await?;
    scouting::run_system_deep_audit(&target).await
}

#[tauri::command]
pub fn get_npc_delta_status(state: State<FcState>) -> DeltaStatusView {
    let now = now_epoch();
    let (current_bucket_epoch, next_rollover_epoch) = state
        .universe_activity
        .lock()
        .map(|u| (u.kills_bucket_epoch, u.kills_expires_epoch))
        .unwrap_or((0, 0));
    let bucket_ref = if current_bucket_epoch > 0 {
        current_bucket_epoch
    } else {
        now
    };

    let (snapshots_collected, adjacent_span_mins) = state
        .conn
        .lock()
        .ok()
        .map(|c| {
            (
                db::count_recent_npc_snapshots(&c, now),
                db::get_adjacent_npc_snapshot_span_mins(&c, bucket_ref),
            )
        })
        .unwrap_or((0, None));

    let seconds_until_rollover = if next_rollover_epoch > now {
        next_rollover_epoch - now
    } else {
        0
    };

    let ready = adjacent_span_mins.is_some();
    let status_text = if let Some(mins) = adjacent_span_mins {
        format!("Delta: Live (~{}m window)", mins)
    } else if snapshots_collected >= 1 || current_bucket_epoch > 0 {
        if seconds_until_rollover > 0 {
            let mins = ((seconds_until_rollover + 59) / 60).max(1);
            format!("Delta: Warming up (1/2) — live in ~{}m", mins)
        } else {
            "Delta: Warming up (1/2) — waiting on next ESI hour".to_string()
        }
    } else {
        "Delta: Collecting first local snapshot...".to_string()
    };

    DeltaStatusView {
        snapshots_collected,
        ready,
        next_rollover_epoch,
        seconds_until_rollover,
        status_text,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AllianceAuditProgressPayload {
    pub alliance_id: i64,
    pub label: String,
    pub done: usize,
    pub total: usize,
    pub phase: String,
}

#[tauri::command]
pub async fn run_alliance_deep_audit(
    app: tauri::AppHandle,
    state: State<'_, FcState>,
    alliance_query: String,
    force_refresh: Option<bool>,
    audit_mode: Option<String>,
) -> Result<DeepAuditReport, String> {
    let (alliance_id, alliance_name, ticker) =
        scouting::resolve_alliance_identity(&alliance_query).await?;
    let label = if ticker.is_empty() {
        alliance_name.clone()
    } else {
        format!("{} [{}]", alliance_name, ticker)
    };

    let clean_mode = match audit_mode.as_deref() {
        Some(m) if m.eq_ignore_ascii_case("deep") => "deep",
        _ => "quick",
    };

    let now = now_epoch();
    let bypass_cache = force_refresh.unwrap_or(false);

    // 1. Check 6-hour local SQLite cache first (require v3 Engine; a cached "deep" report satisfies "quick" too)
    if !bypass_cache {
        let cached_json = state
            .conn
            .lock()
            .ok()
            .and_then(|c| db::get_cached_alliance_audit(&c, alliance_id, now, 6 * 3600));
        if let Some(raw) = cached_json {
            if let Ok(mut rep) = serde_json::from_str::<DeepAuditReport>(&raw) {
                let mode_ok = rep.audit_mode == clean_mode
                    || (clean_mode == "quick" && rep.audit_mode == "deep");
                if rep.compiler_version >= 3 && mode_ok {
                    rep.cached_from_db = true;
                    return Ok(rep);
                }
            }
        }
    }

    // Load ESI sov map & recorded hubs for Regional Home Defense (HD) footprint
    let activity = ensure_universe_activity(&state).await?;
    let recorded_hubs = state
        .conn
        .lock()
        .ok()
        .and_then(|c| db::list_recorded_hubs(&c).ok())
        .unwrap_or_default();

    // 2. Run v3 Two-Pass Battle Expansion + Fit Fingerprinting + ESI group_id Compiler
    let app_clone = app.clone();
    let label_clone = label.clone();
    let report = scouting::run_alliance_deep_audit_v3(
        &state.conn,
        alliance_id,
        &alliance_name,
        &ticker,
        clean_mode,
        &activity.sov_alliance,
        &recorded_hubs,
        move |done, total, phase| {
            let _ = app_clone.emit(
                "alliance-audit-progress",
                AllianceAuditProgressPayload {
                    alliance_id,
                    label: label_clone.clone(),
                    done,
                    total,
                    phase: phase.to_string(),
                },
            );
        },
    )
    .await?;

    // 3. Persist compiled doctrine audit in fc_intel.db for 6 hours
    if let Ok(json_str) = serde_json::to_string(&report) {
        if let Ok(conn) = state.conn.lock() {
            let _ = db::upsert_cached_alliance_audit(
                &conn,
                alliance_id,
                &alliance_name,
                &json_str,
                now_epoch(),
            );
        }
    }

    Ok(report)
}

#[tauri::command]
pub async fn get_alliance_recon(
    state: State<'_, FcState>,
    alliance_query: String,
) -> Result<AllianceReconReport, String> {
    let activity = ensure_universe_activity(&state).await?;
    let blue_pool = state
        .session
        .lock()
        .map(|s| s.blue_pool.clone())
        .unwrap_or_default();
    scouting::fetch_alliance_recon(&alliance_query, &activity, &blue_pool).await
}

#[tauri::command]
pub async fn get_eve_scout_wormholes(
    state: State<'_, FcState>,
    origin_system_name: String,
    selected_region_name: Option<String>,
) -> Result<Vec<EveScoutWormhole>, String> {
    let origin_id = if !origin_system_name.trim().is_empty() && origin_system_name != "Unknown" {
        resolve_system_cached(&state, &origin_system_name)
            .await
            .ok()
            .map(|s| s.system_id)
    } else {
        None
    };

    let mut route_cache = state
        .route_dist_cache
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();

    let holes = scouting::fetch_eve_scout_wormholes(
        origin_id,
        selected_region_name.as_deref(),
        &mut route_cache,
    )
    .await?;

    if let Ok(mut rc) = state.route_dist_cache.lock() {
        *rc = route_cache;
    }

    // Feed live Thera/Turnur wormholes straight into the hybrid shortcut router
    let es_edges = integrations::convert_evescout_to_edges(&holes);
    if let Ok(mut edges) = state.shortcut_edges.lock() {
        edges.retain(|e| e.source_tool != "EVE-SCOUT");
        edges.extend(es_edges);
    }

    Ok(holes)
}

// --- Slice 7: Google Sheets Deep Audit Bridge & Nexum / EVE Metro Shortcut Commands ---
fn summarize_edges(edges: &[ShortcutEdge], notes: Vec<String>) -> ShortcutSyncSummary {
    let nexum_edges = edges.iter().filter(|e| e.source_tool == "NEXUM").count();
    let evescout_edges = edges.iter().filter(|e| e.source_tool == "EVE-SCOUT").count();
    let evemetro_edges = edges.iter().filter(|e| e.source_tool == "EVE-METRO").count();
    let sim_edges = edges.iter().filter(|e| e.source_tool == "SIM-NEXUM").count();
    ShortcutSyncSummary {
        total_edges: edges.len(),
        nexum_edges,
        evescout_edges,
        evemetro_edges,
        sim_edges,
        notes,
    }
}

#[tauri::command]
pub fn get_integrations_config(state: State<FcState>) -> IntegrationsConfig {
    state
        .integrations_cfg
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default()
}

#[tauri::command]
pub fn save_integrations_config(
    state: State<FcState>,
    config: IntegrationsConfig,
) -> Result<IntegrationsConfig, String> {
    {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        integrations::save_integrations_config(&conn, &config)?;
    }
    if let Ok(mut guard) = state.integrations_cfg.lock() {
        *guard = config.clone();
    }
    Ok(config)
}

#[tauri::command]
pub fn get_apps_script_template() -> String {
    integrations::APPS_SCRIPT_CODE_GS.to_string()
}

#[tauri::command]
pub async fn test_google_sheet_bridge(
    state: State<'_, FcState>,
    webapp_url: Option<String>,
) -> Result<SheetExportResult, String> {
    let url = webapp_url.unwrap_or_else(|| {
        state
            .integrations_cfg
            .lock()
            .map(|c| c.sheets_webapp_url.clone())
            .unwrap_or_default()
    });
    integrations::test_google_sheet_bridge(&url).await
}

#[tauri::command]
pub async fn export_deep_audit_to_sheet(
    state: State<'_, FcState>,
    system_name: String,
    recon: serde_json::Value,
    audit: DeepAuditReport,
    open_in_browser: Option<bool>,
) -> Result<SheetExportResult, String> {
    let cfg = state
        .integrations_cfg
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();

    let payload = serde_json::json!({
        "system_name": system_name,
        "recon": recon,
        "audit": audit,
    });
    let should_open = open_in_browser.unwrap_or(cfg.sheets_auto_open);
    integrations::push_audit_to_google_sheet(&cfg.sheets_webapp_url, &payload, should_open).await
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterAffiliationLookup {
    pub character_name: String,
    pub character_id: String,
    pub corporation_id: String,
    pub alliance_id: String,
}

fn resolve_evemetro_identity(state: &FcState, cfg: &IntegrationsConfig) -> EveMetroIdentity {
    let sso = state.sso_auth.lock().ok().and_then(|a| a.clone());

    let pick = |manual: &str, sso_val: Option<i64>| -> Option<String> {
        let m = manual.trim();
        if !m.is_empty() && m != "0" {
            return Some(m.to_string());
        }
        sso_val.filter(|&v| v > 0).map(|v| v.to_string())
    };

    EveMetroIdentity {
        character_id: pick(&cfg.evemetro_character_id, sso.as_ref().map(|a| a.character_id)),
        corporation_id: pick(&cfg.evemetro_corporation_id, sso.as_ref().map(|a| a.corporation_id)),
        alliance_id: pick(&cfg.evemetro_alliance_id, sso.as_ref().map(|a| a.alliance_id)),
    }
}

#[tauri::command]
pub async fn test_evemetro_bridge(
    state: State<'_, FcState>,
    api_url: Option<String>,
    api_key: Option<String>,
    character_id: Option<String>,
    corporation_id: Option<String>,
    alliance_id: Option<String>,
) -> Result<EveMetroTestResult, String> {
    let mut cfg = state
        .integrations_cfg
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    if let Some(u) = api_url {
        cfg.evemetro_api_url = u;
    }
    if let Some(k) = api_key {
        cfg.evemetro_api_key = k;
    }
    if let Some(cid) = character_id {
        cfg.evemetro_character_id = cid;
    }
    if let Some(crp) = corporation_id {
        cfg.evemetro_corporation_id = crp;
    }
    if let Some(aid) = alliance_id {
        cfg.evemetro_alliance_id = aid;
    }

    let identity = resolve_evemetro_identity(&state, &cfg);
    integrations::test_evemetro_connection(&cfg.evemetro_api_url, &cfg.evemetro_api_key, &identity)
        .await
}

#[tauri::command]
pub async fn lookup_eve_character_ids(
    character_name: String,
) -> Result<CharacterAffiliationLookup, String> {
    let clean = character_name.trim();
    if clean.is_empty() {
        return Err("Enter an EVE character name to look up IDs.".to_string());
    }
    let client = reqwest::Client::builder()
        .user_agent("EVE-FC-Target-Priority-Overlay/0.8.0 (EVE Metro ID Lookup)")
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;

    let id_resp = client
        .post("https://esi.evetech.net/latest/universe/ids/?datasource=tranquility")
        .json(&vec![clean.to_string()])
        .send()
        .await
        .map_err(|e| format!("ESI /universe/ids/ failed: {}", e))?;
    if !id_resp.status().is_success() {
        return Err(format!("ESI /universe/ids/ returned HTTP {}", id_resp.status()));
    }
    let id_json: serde_json::Value = id_resp.json().await.map_err(|e| e.to_string())?;
    let hit = id_json
        .get("characters")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .ok_or_else(|| format!("Character '{}' not found in EVE Online.", clean))?;

    let char_id = hit.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
    let resolved_name = hit
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(clean)
        .to_string();
    if char_id <= 0 {
        return Err(format!("Invalid character ID for '{}'.", clean));
    }

    let aff_resp = client
        .post("https://esi.evetech.net/latest/characters/affiliation/?datasource=tranquility")
        .json(&vec![char_id])
        .send()
        .await
        .map_err(|e| format!("ESI /characters/affiliation/ failed: {}", e))?;
    if !aff_resp.status().is_success() {
        return Err(format!(
            "ESI /characters/affiliation/ returned HTTP {}",
            aff_resp.status()
        ));
    }
    let aff_arr: Vec<serde_json::Value> = aff_resp.json().await.map_err(|e| e.to_string())?;
    let first = aff_arr.first();
    let corp_id = first
        .and_then(|v| v.get("corporation_id"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let ally_id = first
        .and_then(|v| v.get("alliance_id"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    Ok(CharacterAffiliationLookup {
        character_name: resolved_name,
        character_id: char_id.to_string(),
        corporation_id: if corp_id > 0 { corp_id.to_string() } else { String::new() },
        alliance_id: if ally_id > 0 { ally_id.to_string() } else { String::new() },
    })
}

#[tauri::command]
pub async fn fetch_nexum_maps(
    base_url: String,
    api_key: String,
) -> Result<Vec<NexumMapSummary>, String> {
    integrations::fetch_nexum_maps(&base_url, &api_key).await
}

#[tauri::command]
pub fn get_shortcut_summary(state: State<FcState>) -> ShortcutSyncSummary {
    let edges = state
        .shortcut_edges
        .lock()
        .map(|e| e.clone())
        .unwrap_or_default();
    summarize_edges(&edges, Vec::new())
}

#[tauri::command]
pub async fn sync_shortcuts_now(
    state: State<'_, FcState>,
    include_evescout: bool,
) -> Result<ShortcutSyncSummary, String> {
    let cfg = state
        .integrations_cfg
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();

    let mut new_edges: Vec<ShortcutEdge> = Vec::new();
    let mut notes: Vec<String> = Vec::new();

    // Keep any active simulated test edges only if user explicitly has them and no live Nexum key
    let prev_sim: Vec<ShortcutEdge> = state
        .shortcut_edges
        .lock()
        .map(|e| {
            e.iter()
                .filter(|x| x.source_tool == "SIM-NEXUM")
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    // 1. Nexum External API
    if !cfg.nexum_api_key.trim().is_empty() {
        match integrations::fetch_nexum_edges(
            &cfg.nexum_base_url,
            &cfg.nexum_api_key,
            &cfg.nexum_map_ids,
        )
        .await
        {
            Ok(edges) => {
                notes.push(format!("Nexum: synced {} wormhole connections", edges.len()));
                new_edges.extend(edges);
            }
            Err(e) => notes.push(format!("Nexum error: {}", e)),
        }
    } else if !prev_sim.is_empty() {
        new_edges.extend(prev_sim);
        notes.push("Nexum: using simulated chain (add API key for live maps)".to_string());
    } else {
        notes.push("Nexum: no API key configured".to_string());
    }

    // 2. EVE-Scout (Thera & Turnur)
    if include_evescout {
        let mut rc = state
            .route_dist_cache
            .lock()
            .map(|c| c.clone())
            .unwrap_or_default();
        match scouting::fetch_eve_scout_wormholes(None, None, &mut rc).await {
            Ok(holes) => {
                let es_edges = integrations::convert_evescout_to_edges(&holes);
                notes.push(format!("EVE-Scout: synced {} Thera/Turnur holes", es_edges.len()));
                new_edges.extend(es_edges);
            }
            Err(e) => notes.push(format!("EVE-Scout error: {}", e)),
        }
        if let Ok(mut guard) = state.route_dist_cache.lock() {
            *guard = rc;
        }
    }

    // 3. EVE Metro Authenticated Pochven API (`POST /connections` with `x-api-key` + Entity IDs)
    if !cfg.evemetro_api_key.trim().is_empty() {
        let identity = resolve_evemetro_identity(&state, &cfg);
        match integrations::fetch_evemetro_edges(
            &cfg.evemetro_api_url,
            &cfg.evemetro_api_key,
            &identity,
        )
        .await
        {
            Ok(edges) => {
                notes.push(format!("EVE Metro: synced {} Pochven connections", edges.len()));
                new_edges.extend(edges);
            }
            Err(e) => notes.push(format!("EVE Metro error: {}", e)),
        }
    }

    let summary = summarize_edges(&new_edges, notes);
    if let Ok(mut guard) = state.shortcut_edges.lock() {
        *guard = new_edges;
    }

    Ok(summary)
}

#[tauri::command]
pub fn simulate_nexum_chain(state: State<FcState>) -> Result<ShortcutSyncSummary, String> {
    let sim = integrations::build_simulated_nexum_edges();
    let mut guard = state
        .shortcut_edges
        .lock()
        .map_err(|_| "Shortcut lock poisoned".to_string())?;
    guard.retain(|e| e.source_tool != "SIM-NEXUM");
    guard.extend(sim);
    Ok(summarize_edges(
        &guard,
        vec!["Loaded simulated Nexum chains: 9HXQ-G <-> J114522 <-> 1DQ1-A and Jita/Amamake <-> J150137 <-> ZXB-VC".to_string()],
    ))
}

#[tauri::command]
pub fn clear_simulated_shortcuts(state: State<FcState>) -> Result<ShortcutSyncSummary, String> {
    let mut guard = state
        .shortcut_edges
        .lock()
        .map_err(|_| "Shortcut lock poisoned".to_string())?;
    guard.retain(|e| e.source_tool != "SIM-NEXUM");
    Ok(summarize_edges(
        &guard,
        vec!["Cleared simulated Nexum chain.".to_string()],
    ))
}


// --- Slice 8: Recorded Hubs & Staging Directory (Two-Way Sync with Same Google Sheet) ---
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HubsSyncResponse {
    pub hubs: Vec<RecordedHub>,
    pub sheet_url: String,
    pub message: String,
}

#[tauri::command]
pub fn list_recorded_hubs(state: State<FcState>) -> Result<Vec<RecordedHub>, String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::list_recorded_hubs(&conn)
}

#[tauri::command]
pub async fn save_recorded_hub(
    state: State<'_, FcState>,
    system_name: String,
    alliance_owner: String,
    hub_type: String,
    max_jump_ly: f64,
    has_ansiblex: bool,
    confidence: String,
    notes: String,
    push_to_sheet: bool,
) -> Result<HubsSyncResponse, String> {
    let sys_opt = resolve_system_cached_opts(&state, &system_name, true).await.ok();
    let (resolved_name, sys_id, reg_name, px, py, pz, hc) = match sys_opt {
        Some(s) => (
            s.system_name,
            s.system_id,
            s.region_name,
            s.pos_x,
            s.pos_y,
            s.pos_z,
            s.has_coords,
        ),
        None => (
            system_name.trim().to_string(),
            0,
            String::new(),
            0.0,
            0.0,
            0.0,
            false,
        ),
    };

    let today_utc = scouting::format_utc_datetime(now_epoch())
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_string();

    let new_hub = RecordedHub {
        id: 0,
        system_name: resolved_name.clone(),
        system_id: sys_id,
        region_name: reg_name,
        pos_x: px,
        pos_y: py,
        pos_z: pz,
        has_coords: hc,
        alliance_owner: alliance_owner.trim().to_string(),
        hub_type: hub_type.trim().to_string(),
        max_jump_ly: max_jump_ly.max(0.0),
        has_ansiblex,
        confidence: confidence.trim().to_uppercase(),
        verified_utc: today_utc.clone(),
        notes: notes.trim().to_string(),
        source: if push_to_sheet {
            "Overlay + Sheet".to_string()
        } else {
            "Local".to_string()
        },
        updated_epoch: now_epoch(),
    };

    {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        db::upsert_recorded_hub(&conn, &new_hub)?;
    }

    let mut sheet_url = String::new();
    let mut msg = format!("Saved hub '{}' locally.", resolved_name);

    if push_to_sheet {
        let webapp_url = state
            .integrations_cfg
            .lock()
            .map(|c| c.sheets_webapp_url.clone())
            .unwrap_or_default();
        if webapp_url.trim().starts_with("https://") {
            let row = SheetHubRow {
                system_name: new_hub.system_name.clone(),
                alliance_owner: new_hub.alliance_owner.clone(),
                hub_type: new_hub.hub_type.clone(),
                max_jump_ly: new_hub.max_jump_ly,
                has_ansiblex: new_hub.has_ansiblex,
                confidence: new_hub.confidence.clone(),
                verified_utc: new_hub.verified_utc.clone(),
                notes: new_hub.notes.clone(),
                source: "Overlay".to_string(),
            };
            match integrations::push_hub_to_google_sheet(&webapp_url, &row).await {
                Ok(res) => {
                    sheet_url = res.sheet_url;
                    msg = format!("✓ {}", res.message);
                }
                Err(e) => {
                    msg = format!("Saved locally, but Google Sheet push failed: {}", e);
                }
            }
        } else {
            msg = format!(
                "Saved '{}' locally (configure Google Sheet URL in Integrations to sync).",
                resolved_name
            );
        }
    }

    let hubs = {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        db::list_recorded_hubs(&conn)?
    };
    Ok(HubsSyncResponse {
        hubs,
        sheet_url,
        message: msg,
    })
}

#[tauri::command]
pub async fn delete_recorded_hub(
    state: State<'_, FcState>,
    hub_id: i64,
    delete_from_sheet: bool,
) -> Result<HubsSyncResponse, String> {
    let existing = {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        let h = db::get_recorded_hub_by_id(&conn, hub_id);
        db::delete_recorded_hub(&conn, hub_id)?;
        h
    };

    let mut msg = "Deleted hub locally.".to_string();
    if delete_from_sheet {
        if let Some(h) = existing {
            let webapp_url = state
                .integrations_cfg
                .lock()
                .map(|c| c.sheets_webapp_url.clone())
                .unwrap_or_default();
            if webapp_url.trim().starts_with("https://") {
                match integrations::delete_hub_from_google_sheet(
                    &webapp_url,
                    &h.system_name,
                    &h.alliance_owner,
                )
                .await
                {
                    Ok(r) => msg = r.message,
                    Err(e) => msg = format!("Deleted locally (Sheet sync note: {})", e),
                }
            }
        }
    }

    let hubs = {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        db::list_recorded_hubs(&conn)?
    };
    Ok(HubsSyncResponse {
        hubs,
        sheet_url: String::new(),
        message: msg,
    })
}

#[tauri::command]
pub async fn sync_hubs_from_sheet(
    state: State<'_, FcState>,
    open_sheet: Option<bool>,
) -> Result<HubsSyncResponse, String> {
    let webapp_url = state
        .integrations_cfg
        .lock()
        .map(|c| c.sheets_webapp_url.clone())
        .unwrap_or_default();

    let fetched = integrations::fetch_hubs_from_google_sheet(&webapp_url).await?;
    let now = now_epoch();

    // Resolve each hub's ESI system_id, region_name & 3D (x,y,z) coords (cached permanently in eve_systems!)
    let mut resolved_hubs: Vec<RecordedHub> = Vec::with_capacity(fetched.hubs.len());
    for row in fetched.hubs {
        let sys_opt = resolve_system_cached_opts(&state, &row.system_name, true)
            .await
            .ok();
        let (clean_name, sys_id, reg_name, px, py, pz, hc) = match sys_opt {
            Some(s) => (
                s.system_name,
                s.system_id,
                s.region_name,
                s.pos_x,
                s.pos_y,
                s.pos_z,
                s.has_coords,
            ),
            None => (row.system_name, 0, String::new(), 0.0, 0.0, 0.0, false),
        };

        resolved_hubs.push(RecordedHub {
            id: 0,
            system_name: clean_name,
            system_id: sys_id,
            region_name: reg_name,
            pos_x: px,
            pos_y: py,
            pos_z: pz,
            has_coords: hc,
            alliance_owner: row.alliance_owner,
            hub_type: row.hub_type,
            max_jump_ly: row.max_jump_ly,
            has_ansiblex: row.has_ansiblex,
            confidence: row.confidence,
            verified_utc: row.verified_utc,
            notes: row.notes,
            source: if row.source.is_empty() {
                "Google Sheet".to_string()
            } else {
                row.source
            },
            updated_epoch: now,
        });
    }

    let hubs = {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        db::replace_all_recorded_hubs(&conn, &resolved_hubs)?
    };

    let mut msg = format!("✓ {}", fetched.message);
    if open_sheet.unwrap_or(false) {
        if fetched.sheet_url.is_empty() {
            msg = format!("{} (Sheet URL missing from Apps Script response — redeploy Slice 8 Code.gs as New version)", msg);
        } else if let Err(e) = open::that(&fetched.sheet_url) {
            msg = format!("{} (Could not open browser: {})", msg, e);
        } else {
            msg = format!("{} — Opened in browser!", msg);
        }
    }

    Ok(HubsSyncResponse {
        hubs,
        sheet_url: fetched.sheet_url,
        message: msg,
    })
}

#[tauri::command]
pub fn list_scout_observations(state: State<FcState>) -> Result<Vec<ScoutObservation>, String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::list_scout_observations(&conn)
}

#[tauri::command]
pub async fn add_scout_observation(
    state: State<'_, FcState>,
    system_name: String,
    reserve_isk_m: f64,
    main_isk_m: f64,
    observer: String,
    notes: String,
    source: String,
) -> Result<ScoutObservation, String> {
    let sys_opt = resolve_system_cached(&state, &system_name).await.ok();
    let (resolved_name, sys_id, reg_name) = match sys_opt {
        Some(s) => (s.system_name, s.system_id, s.region_name),
        None => (system_name.trim().to_string(), 0, String::new()),
    };

    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::add_scout_observation(
        &conn,
        &resolved_name,
        sys_id,
        &reg_name,
        reserve_isk_m,
        main_isk_m,
        &observer,
        &notes,
        &source,
        now_epoch(),
    )
}

#[tauri::command]
pub fn delete_scout_observation(state: State<FcState>, obs_id: i64) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::delete_scout_observation(&conn, obs_id)
}

#[tauri::command]
pub async fn get_region_for_system(
    state: State<'_, FcState>,
    system_name: String,
) -> Result<CachedSystem, String> {
    resolve_system_cached(&state, &system_name).await
}

// --- Doctrine & EFT Fit Commands (Slices 2 / 2.2) ---
#[tauri::command]
pub fn parse_eft_fit(state: State<FcState>, eft_text: String) -> Result<ParsedFit, String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    eft::parse_eft_block(&conn, &eft_text)
}

#[tauri::command]
pub fn list_doctrines(state: State<FcState>) -> Result<Vec<Doctrine>, String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::list_doctrines(&conn)
}

#[tauri::command]
pub fn create_doctrine(
    state: State<FcState>,
    name: String,
    description: String,
) -> Result<Doctrine, String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::create_doctrine(&conn, &name, &description)
}

#[tauri::command]
pub fn delete_doctrine(state: State<FcState>, doctrine_id: i64) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::delete_doctrine(&conn, doctrine_id)
}

#[tauri::command]
pub fn save_fit_to_doctrine(
    state: State<FcState>,
    fit: ParsedFit,
    doctrine_id: Option<i64>,
    target_count: i64,
    variant_tag: Option<String>,
) -> Result<SavedFit, String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    let tag = variant_tag.unwrap_or_else(|| "CORE".to_string());
    db::save_fit_to_doctrine(&conn, &fit, doctrine_id, target_count, &tag)
}

#[tauri::command]
pub fn get_doctrine_summary(
    state: State<FcState>,
    doctrine_id: i64,
) -> Result<DoctrineSummary, String> {
    if let Ok(mut sess) = state.session.lock() {
        sess.active_doctrine_id = Some(doctrine_id);
    }
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::get_doctrine_summary(&conn, doctrine_id)
}

#[tauri::command]
pub fn set_fit_ammo(state: State<FcState>, fit_id: i64, ammo_name: String) -> Result<SavedFit, String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::set_fit_ammo(&conn, fit_id, &ammo_name)
}

#[tauri::command]
pub fn set_doctrine_ammo(
    state: State<FcState>,
    doctrine_id: i64,
    ammo_name: String,
) -> Result<DoctrineSummary, String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::set_doctrine_ammo(&conn, doctrine_id, &ammo_name)
}

#[tauri::command]
pub fn recommend_doctrine_ammo(
    state: State<FcState>,
    doctrine_id: i64,
    target_range_km: f64,
    target_profile: String,
    enemy_tank: String,
) -> Result<Vec<AmmoRecommendation>, String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::recommend_doctrine_ammo(
        &conn,
        doctrine_id,
        target_range_km,
        &target_profile,
        &enemy_tank,
    )
}

#[tauri::command]
pub fn update_doctrine_fit_count(
    state: State<FcState>,
    doctrine_id: i64,
    fit_id: i64,
    target_count: i64,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::update_doctrine_fit_count(&conn, doctrine_id, fit_id, target_count)
}

#[tauri::command]
pub fn set_doctrine_fit_variant(
    state: State<FcState>,
    doctrine_id: i64,
    fit_id: i64,
    variant_tag: String,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::set_doctrine_fit_variant(&conn, doctrine_id, fit_id, &variant_tag)
}

#[tauri::command]
pub fn reset_doctrine_counts(state: State<FcState>, doctrine_id: i64) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::reset_doctrine_counts(&conn, doctrine_id)
}

#[tauri::command]
pub fn remove_fit_from_doctrine(
    state: State<FcState>,
    doctrine_id: i64,
    fit_id: i64,
) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::remove_fit_from_doctrine(&conn, doctrine_id, fit_id)
}

// --- Slice 4: EVE SSO PKCE, Live Blue Standings Sync, & Live ESI Fleet Sync ---
#[tauri::command]
pub fn get_sso_status(state: State<FcState>) -> SsoStatusView {
    build_sso_view_from_state(&state)
}

#[tauri::command]
pub fn save_eve_client_id(state: State<FcState>, client_id: String) -> Result<SsoStatusView, String> {
    let clean = client_id.trim().to_string();
    {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        db::set_setting(&conn, "eve_client_id", &clean)?;
    }
    Ok(build_sso_view_from_state(&state))
}

#[tauri::command]
pub async fn start_eve_sso_login(
    state: State<'_, FcState>,
    client_id: String,
) -> Result<FleetSyncEventPayload, String> {
    let clean_id = client_id.trim().to_string();
    if clean_id.is_empty() {
        return Err("Paste your EVE Developer App Client ID before clicking Login.".to_string());
    }
    {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        db::set_setting(&conn, "eve_client_id", &clean_id)?;
    }

    let auth = sso::run_pkce_login(&clean_id).await?;

    {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        db::save_sso_auth(&conn, &auth)?;
    }
    {
        let mut guard = state
            .sso_auth
            .lock()
            .map_err(|_| "Auth lock poisoned".to_string())?;
        *guard = Some(auth.clone());
    }

    if let Ok((rows, sync_epoch)) = esi_sync::sync_all_blue_standings(&auth).await {
        let pool_res = {
            let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
            db::replace_blue_standings(&conn, &rows, sync_epoch)
        };
        if let Ok(pool) = pool_res {
            if let Ok(mut sess) = state.session.lock() {
                sess.blue_pool = pool;
            }
        }
    }

    let mut name_cache = state
        .esi_name_cache
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    if let Ok(fleet_res) = esi_sync::poll_live_esi_fleet(&auth, &mut name_cache).await {
        if let Ok(mut c) = state.esi_name_cache.lock() {
            *c = name_cache;
        }
        if let Ok(mut sess) = state.session.lock() {
            sess.esi_fleet_members = fleet_res.members.clone();
            sess.esi_fleet_status = fleet_res;
        }
    }

    let snapshot = {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        let sess = state
            .session
            .lock()
            .map_err(|_| "Session lock poisoned".to_string())?;
        build_snapshot_locked(&conn, &sess)
    };

    Ok(FleetSyncEventPayload {
        sso: build_sso_view_from_state(&state),
        snapshot,
    })
}

#[tauri::command]
pub fn logout_eve_sso(state: State<FcState>) -> Result<FleetSyncEventPayload, String> {
    {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        db::clear_sso_auth(&conn)?;
    }
    if let Ok(mut a) = state.sso_auth.lock() {
        *a = None;
    }
    let snapshot = {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        let mut sess = state
            .session
            .lock()
            .map_err(|_| "Session lock poisoned".to_string())?;
        sess.blue_pool = BlueStandingsPool::default();
        sess.esi_fleet_members.clear();
        sess.esi_fleet_status = EsiFleetPollResult {
            in_fleet: false,
            fleet_id: None,
            fc_role: String::new(),
            can_read_members: false,
            status_message: "Logged out of EVE SSO".to_string(),
            members: Vec::new(),
        };
        build_snapshot_locked(&conn, &sess)
    };

    Ok(FleetSyncEventPayload {
        sso: build_sso_view_from_state(&state),
        snapshot,
    })
}

#[tauri::command]
pub async fn sync_blue_standings_now(
    state: State<'_, FcState>,
) -> Result<FleetSyncEventPayload, String> {
    let auth_opt = state.sso_auth.lock().ok().and_then(|a| a.clone());
    let auth = auth_opt.ok_or_else(|| "Not logged in to EVE SSO.".to_string())?;

    let (valid_auth, refreshed) = sso::ensure_valid_token(&auth).await?;
    if refreshed {
        if let Ok(conn) = state.conn.lock() {
            let _ = db::save_sso_auth(&conn, &valid_auth);
        }
        if let Ok(mut a) = state.sso_auth.lock() {
            *a = Some(valid_auth.clone());
        }
    }

    let (rows, sync_epoch) = esi_sync::sync_all_blue_standings(&valid_auth).await?;
    let pool = {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        db::replace_blue_standings(&conn, &rows, sync_epoch)?
    };

    let snapshot = {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        let mut sess = state
            .session
            .lock()
            .map_err(|_| "Session lock poisoned".to_string())?;
        sess.blue_pool = pool;
        build_snapshot_locked(&conn, &sess)
    };

    Ok(FleetSyncEventPayload {
        sso: build_sso_view_from_state(&state),
        snapshot,
    })
}

#[tauri::command]
pub fn set_use_live_esi_fleet(
    state: State<FcState>,
    enabled: bool,
) -> Result<FleetSyncEventPayload, String> {
    let snapshot = {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        let mut sess = state
            .session
            .lock()
            .map_err(|_| "Session lock poisoned".to_string())?;
        sess.use_live_esi_fleet = enabled;
        build_snapshot_locked(&conn, &sess)
    };
    Ok(FleetSyncEventPayload {
        sso: build_sso_view_from_state(&state),
        snapshot,
    })
}

// --- Slice 3: Logs, Clipboard, Whitelist, Scoring & Bulk Public Local Intel ---
#[tauri::command]
pub fn get_log_status(state: State<FcState>) -> LogWatcherStatus {
    state
        .log_status
        .lock()
        .map(|s| s.clone())
        .unwrap_or(LogWatcherStatus {
            logs_dir: String::new(),
            chatlog_file: String::new(),
            gamelog_file: String::new(),
            watched_intel_files: Vec::new(),
            current_system: "Unknown".to_string(),
            active: false,
        })
}

#[tauri::command]
pub fn set_custom_logs_dir(state: State<FcState>, path: String) -> Result<LogWatcherStatus, String> {
    let clean = path.trim().to_string();
    {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        db::set_setting(&conn, "eve_logs_dir", &clean)?;
    }
    if let Ok(mut d) = state.custom_logs_dir.lock() {
        *d = if clean.is_empty() { None } else { Some(clean) };
    }
    Ok(get_log_status(state))
}

#[tauri::command]
pub fn get_blue_tickers(state: State<FcState>) -> Vec<String> {
    state
        .session
        .lock()
        .map(|s| s.blue_tickers.clone())
        .unwrap_or_default()
}

#[tauri::command]
pub fn set_blue_tickers(state: State<FcState>, tickers_csv: String) -> Result<TacticalSnapshot, String> {
    let parsed: Vec<String> = tickers_csv
        .split(|c| c == ',' || c == ' ')
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty())
        .collect();

    let joined = parsed.join(", ");
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    db::set_setting(&conn, "blue_tickers", &joined)?;

    let mut sess = state
        .session
        .lock()
        .map_err(|_| "Session lock poisoned".to_string())?;
    sess.blue_tickers = parsed;
    Ok(build_snapshot_locked(&conn, &sess))
}

#[tauri::command]
pub fn set_tactical_modes(
    state: State<FcState>,
    scale_mode: Option<String>,
    filter_mode: Option<String>,
    doctrine_id: Option<i64>,
) -> Result<TacticalSnapshot, String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    let mut sess = state
        .session
        .lock()
        .map_err(|_| "Session lock poisoned".to_string())?;

    if let Some(s) = scale_mode {
        sess.scale_mode = s;
    }
    if let Some(f) = filter_mode {
        sess.filter_mode = f;
    }
    if let Some(d) = doctrine_id {
        sess.active_doctrine_id = Some(d);
    }

    Ok(build_snapshot_locked(&conn, &sess))
}

#[tauri::command]
pub fn get_tactical_snapshot(state: State<FcState>) -> Result<TacticalSnapshot, String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    let sess = state
        .session
        .lock()
        .map_err(|_| "Session lock poisoned".to_string())?;
    Ok(build_snapshot_locked(&conn, &sess))
}

#[tauri::command]
pub fn record_combat_event(
    state: State<FcState>,
    event: CombatLogEvent,
) -> Result<TacticalSnapshot, String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    let mut sess = state
        .session
        .lock()
        .map_err(|_| "Session lock poisoned".to_string())?;

    sess.combat_events.push(event);
    if sess.combat_events.len() > 80 {
        let drop_n = sess.combat_events.len() - 80;
        sess.combat_events.drain(0..drop_n);
    }
    Ok(build_snapshot_locked(&conn, &sess))
}

#[tauri::command]
pub fn clear_combat_state(state: State<FcState>) -> Result<TacticalSnapshot, String> {
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    let mut sess = state
        .session
        .lock()
        .map_err(|_| "Session lock poisoned".to_string())?;
    sess.combat_events.clear();
    sess.dscan_entries.clear();
    Ok(build_snapshot_locked(&conn, &sess))
}

#[tauri::command]
pub fn ingest_clipboard_text(
    state: State<FcState>,
    text: String,
) -> Result<ClipboardIngestResult, String> {
    let payload = parser::classify_and_parse(&text);
    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    let mut sess = state
        .session
        .lock()
        .map_err(|_| "Session lock poisoned".to_string())?;

    let (kind, msg, eft_raw) = match payload {
        ClipboardPayload::DScan { entries } => {
            let count = entries.len();
            sess.dscan_entries = entries;
            (
                "dscan".to_string(),
                format!("D-Scan parsed: {} ships", count),
                None,
            )
        }
        ClipboardPayload::FleetComp { members } => {
            let count = members.len();
            sess.pasted_fleet_members = members;
            (
                "fleet_comp".to_string(),
                format!("Pasted Fleet Whitelist: {} pilots", count),
                None,
            )
        }
        ClipboardPayload::Local { pilots } => {
            let count = pilots.len();
            sess.local_pilots = pilots;
            (
                "local".to_string(),
                format!("Local parsed: {} pilots (bulk affiliation check...)", count),
                None,
            )
        }
        ClipboardPayload::Eft { raw } => (
            "eft".to_string(),
            "EFT fit detected in clipboard".to_string(),
            Some(raw),
        ),
        ClipboardPayload::Unknown => (
            "unknown".to_string(),
            "Unrecognized clipboard text".to_string(),
            None,
        ),
    };

    let snapshot = build_snapshot_locked(&conn, &sess);
    Ok(ClipboardIngestResult {
        detected_kind: kind,
        message: msg,
        snapshot,
        local_pilots_count: sess.local_pilots.len(),
        fleet_count: sess
            .esi_fleet_members
            .len()
            .max(sess.pasted_fleet_members.len()),
        eft_raw,
    })
}

#[tauri::command]
pub async fn enrich_current_local(state: State<'_, FcState>) -> Result<LocalIntelView, String> {
    let now = now_epoch();

    let (local_pilots, esi_fleet, pasted_fleet, blue_pool, blue_tickers, filter_mode) = {
        let sess = state
            .session
            .lock()
            .map_err(|_| "Session lock poisoned".to_string())?;
        (
            sess.local_pilots.clone(),
            sess.esi_fleet_members.clone(),
            sess.pasted_fleet_members.clone(),
            sess.blue_pool.clone(),
            sess.blue_tickers.clone(),
            sess.filter_mode.clone(),
        )
    };

    let mut missing: Vec<String> = Vec::new();
    {
        let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
        for p in &local_pilots {
            match db::get_cached_pilot_intel(&conn, p) {
                Some(cached)
                    if cached.corporation_id > 0 && now - cached.updated_epoch < 86400 => {}
                _ => missing.push(p.clone()),
            }
        }
    }

    if !missing.is_empty() {
        if let Ok(fresh) =
            intel::enrich_pilots_bulk(missing, &blue_pool, &blue_tickers, &filter_mode, 15).await
        {
            if let Ok(conn) = state.conn.lock() {
                for item in &fresh {
                    let _ = db::upsert_pilot_intel(&conn, item);
                }
            }
        }
    }

    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    let mut pilots_view: Vec<PilotIntel> = Vec::new();
    let mut filtered_blue_count = 0usize;

    for p in &local_pilots {
        let cached = db::get_cached_pilot_intel(&conn, p);
        let (char_id, corp_id, ally_id, fac_id, ct, at) = match &cached {
            Some(c) => (
                c.character_id,
                c.corporation_id,
                c.alliance_id,
                c.faction_id,
                c.corp_ticker.as_str(),
                c.alliance_ticker.as_str(),
            ),
            None => (0, 0, 0, 0, "", ""),
        };

        if scoring::is_pilot_whitelisted(
            p,
            char_id,
            corp_id,
            ally_id,
            fac_id,
            ct,
            at,
            &filter_mode,
            &esi_fleet,
            &pasted_fleet,
            &blue_pool,
            &blue_tickers,
        ) {
            filtered_blue_count += 1;
            continue;
        }

        if let Some(c) = cached {
            pilots_view.push(c);
        } else {
            pilots_view.push(PilotIntel {
                pilot_name: p.clone(),
                character_id: 0,
                corporation_id: 0,
                alliance_id: 0,
                faction_id: 0,
                corp_ticker: String::new(),
                alliance_ticker: String::new(),
                danger_ratio: 0,
                gang_ratio: 0,
                ships_destroyed: 0,
                ships_lost: 0,
                avg_loss_isk_m: 0.0,
                tags: Vec::new(),
                updated_epoch: 0,
            });
        }
    }

    pilots_view.sort_by(|a, b| {
        let a_score = a.danger_ratio + (a.tags.len() as i64 * 25);
        let b_score = b.danger_ratio + (b.tags.len() as i64 * 25);
        b_score.cmp(&a_score)
    });

    Ok(LocalIntelView {
        total_local: local_pilots.len(),
        filtered_blue_count,
        hostile_count: pilots_view.len(),
        pilots: pilots_view,
    })
}

#[tauri::command]
pub fn simulate_test_fight(state: State<FcState>) -> Result<TacticalSnapshot, String> {
    let sample_dscan = "\
631\tHostile Logi 1\tScythe\t24 km
631\tHostile Logi 2\tScythe\t26 km
11174\tAnnoying Damps\tKeres\t31 km
22456\tBubble Boy\tSabre\t16 km
621\tLine DPS 1\tCaracal\t22 km
621\tLine DPS 2\tCaracal\t25 km
621\tLine DPS 3\tCaracal\t29 km
11969\tWeb Recon\tHuginn\t34 km";

    let now = now_epoch();

    let sample_combat = CombatLogEvent {
        id: format!("{}:sneakyalt:JAM", now),
        timestamp_epoch: now,
        pilot_name: "SneakyAlt".to_string(),
        corp_ticker: "RED".to_string(),
        hull_type: "Falcon".to_string(),
        threat_kind: "JAM".to_string(),
        severity: 3,
        detail: "JAM — SneakyAlt (Falcon)".to_string(),
    };

    let conn = state.conn.lock().map_err(|_| "DB lock poisoned".to_string())?;
    let mut sess = state
        .session
        .lock()
        .map_err(|_| "Session lock poisoned".to_string())?;

    if let ClipboardPayload::DScan { entries } = parser::classify_and_parse(sample_dscan) {
        sess.dscan_entries = entries;
    }
    sess.combat_events.push(sample_combat);

    Ok(build_snapshot_locked(&conn, &sess))
}

fn spawn_esi_background_sync(app_handle: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut tick_count: u64 = 0;
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            tick_count += 1;

            let state = app_handle.state::<FcState>();
            let auth_opt = state.sso_auth.lock().ok().and_then(|a| a.clone());
            let Some(auth) = auth_opt else {
                continue;
            };

            let valid_auth = match sso::ensure_valid_token(&auth).await {
                Ok((updated, refreshed)) => {
                    if refreshed {
                        if let Ok(conn) = state.conn.lock() {
                            let _ = db::save_sso_auth(&conn, &updated);
                        }
                        if let Ok(mut guard) = state.sso_auth.lock() {
                            *guard = Some(updated.clone());
                        }
                    }
                    updated
                }
                Err(_) => continue,
            };

            let last_sync = state
                .session
                .lock()
                .map(|s| s.blue_pool.last_sync_epoch)
                .unwrap_or(0);
            let now = now_epoch();

            if tick_count == 1 && (now - last_sync > 900) || (tick_count % 180 == 0) {
                if let Ok((rows, epoch)) = esi_sync::sync_all_blue_standings(&valid_auth).await {
                    let pool_opt = state
                        .conn
                        .lock()
                        .ok()
                        .and_then(|c| db::replace_blue_standings(&c, &rows, epoch).ok());
                    if let Some(pool) = pool_opt {
                        if let Ok(mut sess) = state.session.lock() {
                            sess.blue_pool = pool;
                        }
                    }
                }
            }

            let mut local_cache = state
                .esi_name_cache
                .lock()
                .map(|c| c.clone())
                .unwrap_or_default();

            if let Ok(fleet_res) =
                esi_sync::poll_live_esi_fleet(&valid_auth, &mut local_cache).await
            {
                if let Ok(mut c) = state.esi_name_cache.lock() {
                    *c = local_cache;
                }

                let snapshot_opt = {
                    let conn_res = state.conn.lock();
                    let sess_res = state.session.lock();
                    if let (Ok(conn), Ok(mut sess)) = (conn_res, sess_res) {
                        sess.esi_fleet_members = fleet_res.members.clone();
                        sess.esi_fleet_status = fleet_res;
                        Some(build_snapshot_locked(&conn, &sess))
                    } else {
                        None
                    }
                };

                if let Some(snapshot) = snapshot_opt {
                    let payload = FleetSyncEventPayload {
                        sso: build_sso_view_from_state(&state),
                        snapshot,
                    };
                    let _ = app_handle.emit("eve-fleet-updated", payload);
                }
            }
        }
    });
}


/// Background tray poller: fetches `/universe/system_kills/` once on startup and then
/// shortly after each ESI hourly `Expires` rollover, storing universe-wide NPC kill
/// snapshots in `fc_intel.db` so every region has live 1h deltas ready immediately.
fn spawn_npc_kills_tray_poller(app_handle: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        // Brief delay on launch so startup UI and DB init stay snappy
        tokio::time::sleep(Duration::from_secs(3)).await;

        loop {
            match scouting::fetch_system_kills_snapshot().await {
                Ok(snap) => {
                    let state = app_handle.state::<FcState>();

                    if let Ok(conn) = state.conn.lock() {
                        let _ = db::save_npc_kill_snapshot(&conn, snap.bucket_epoch, &snap.kills);
                    }

                    if let Ok(mut act) = state.universe_activity.lock() {
                        act.kills = snap.kills;
                        act.kills_bucket_epoch = snap.bucket_epoch;
                        act.kills_expires_epoch = snap.expires_epoch;
                    }

                    // Wake up ~20s after CCP's hourly cache rolls over
                    let now = now_epoch();
                    let wait_secs = if snap.expires_epoch > now {
                        (snap.expires_epoch - now + 20).clamp(120, 3700) as u64
                    } else {
                        1800
                    };
                    tokio::time::sleep(Duration::from_secs(wait_secs)).await;
                }
                Err(_) => {
                    // Retry politely in 5 minutes if offline or ESI is in downtime
                    tokio::time::sleep(Duration::from_secs(300)).await;
                }
            }
        }
    });
}

/// Initializes the FC Intel & Scouting database (`fc_intel.db`), background log watcher,
/// ESI background sync, and registers `FcState` on the host Tauri app.
pub fn init_fc_module(app: &tauri::App) -> Result<(), String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Could not resolve AppData directory: {}", e))?;
    std::fs::create_dir_all(&data_dir)
        .map_err(|e| format!("Could not create AppData directory: {}", e))?;

    let db_path = data_dir.join("fc_intel.db");
    let conn = db::init_database(&db_path)?;

    let saved_logs_dir = db::get_setting(&conn, "eve_logs_dir").filter(|s| !s.is_empty());
    let saved_blues: Vec<String> = db::get_setting(&conn, "blue_tickers")
        .unwrap_or_default()
        .split(|c| c == ',' || c == ' ')
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty())
        .collect();
    let saved_sso = db::load_sso_auth(&conn);
    let saved_blue_pool = db::load_blue_standings_pool(&conn).unwrap_or_default();

    let saved_home_sys = db::get_setting(&conn, "home_system").unwrap_or_default();
    let saved_home_jumps = db::get_setting(&conn, "home_alert_jumps")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(5);
    let saved_intel_channels: Vec<String> =
        db::get_setting(&conn, "watched_intel_channels")
            .and_then(|j| serde_json::from_str::<Vec<String>>(&j).ok())
            .unwrap_or_else(|| vec!["Intel".to_string()]);

    let cached_sys_names: HashSet<String> = db::list_all_cached_system_names(&conn)
        .into_iter()
        .map(|s| s.to_lowercase())
        .collect();

    let mut session = LiveSession::default();
    session.blue_tickers = saved_blues;
    session.blue_pool = saved_blue_pool;
    session.home_system = saved_home_sys;
    session.home_alert_jumps = saved_home_jumps;
    if saved_sso.is_some() {
        session.esi_fleet_status.status_message = "Connecting to ESI...".to_string();
    }

    let custom_logs_dir = Arc::new(Mutex::new(saved_logs_dir));
    let log_status = Arc::new(Mutex::new(LogWatcherStatus {
        logs_dir: "Detecting...".to_string(),
        chatlog_file: "None".to_string(),
        gamelog_file: "None".to_string(),
        watched_intel_files: Vec::new(),
        current_system: "Unknown".to_string(),
        active: false,
    }));
    let watched_intel_channels = Arc::new(Mutex::new(saved_intel_channels));
    let known_system_names = Arc::new(Mutex::new(cached_sys_names));
    let intel_feed = Arc::new(Mutex::new(Vec::<IntelChatReport>::new()));

    logs::spawn_log_watcher(
        app.handle().clone(),
        Arc::clone(&custom_logs_dir),
        Arc::clone(&log_status),
        Arc::clone(&watched_intel_channels),
        Arc::clone(&known_system_names),
        Arc::clone(&intel_feed),
    );

    let saved_integrations = integrations::load_integrations_config(&conn);

    app.manage(FcState {
        conn: Mutex::new(conn),
        db_path: db_path.to_string_lossy().to_string(),
        session: Mutex::new(session),
        sso_auth: Mutex::new(saved_sso),
        esi_name_cache: Mutex::new(HashMap::new()),
        custom_logs_dir,
        log_status,
        watched_intel_channels,
        known_system_names,
        intel_feed,
        universe_activity: Mutex::new(UniverseActivityCache::default()),
        alliance_name_cache: Mutex::new(HashMap::new()),
        route_dist_cache: Mutex::new(HashMap::new()),
        zkill_ship_cache: Mutex::new(HashMap::new()),
        integrations_cfg: Mutex::new(saved_integrations),
        shortcut_edges: Mutex::new(Vec::new()),
    });

    spawn_esi_background_sync(app.handle().clone());
    spawn_npc_kills_tray_poller(app.handle().clone());
    Ok(())
}
