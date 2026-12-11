use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::task::JoinSet;

use super::db::{BlueStandingsPool, CachedRegion, CachedSystem, RecordedHub, ScoutObservation};
use super::integrations::{edge_allowed_for_fleet, is_kspace_system_id, ShortcutEdge};
use super::intel_chat::IntelChatReport;

const USER_AGENT: &str = "EVE-FC-Target-Priority-Overlay/0.8.0 (Deep Recon & Scouting)";
const METERS_PER_LY: f64 = 9_460_730_472_580_800.0;
const DAY_NAMES: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

#[derive(Debug, Clone, Default)]
pub struct UniverseActivityCache {
    pub updated_epoch: i64,
    pub kills_bucket_epoch: i64,
    pub kills_expires_epoch: i64,
    pub kills: HashMap<i64, (i64, i64, i64)>, // system_id -> (npc_kills, ship_kills, pod_kills)
    pub jumps: HashMap<i64, i64>,             // system_id -> ship_jumps
    pub sov_alliance: HashMap<i64, i64>,      // system_id -> alliance_id
}

#[derive(Debug, Clone)]
pub struct KillsSnapshotFetch {
    pub bucket_epoch: i64,
    pub expires_epoch: i64,
    pub kills: HashMap<i64, (i64, i64, i64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EssQuadrantInfo {
    pub quadrant: String, // "NW" | "NE" | "SE" | "SW"
    pub keys: String,
    pub regions: Vec<String>,
    pub payout_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowSummary {
    pub window_hours: usize,
    pub prime_window: String,
    pub prime_kills: u64,
    pub off_window: String,
    pub off_kills: u64,
    pub reduction_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimezoneAnalytics {
    pub sample_size: u64,
    pub confidence_tier: String, // "HIGH CONFIDENCE" | "PROBABLE" | "LOW SAMPLE" | "UNVERIFIED"
    pub retrieved_utc: String,
    pub current_utc_dow: usize,  // 0=Sun..6=Sat
    pub current_utc_hour: usize, // 0..23
    pub matrix_7x24: Vec<Vec<u64>>,
    pub hourly_24: Vec<u64>,
    pub heatmap_source: String,
    pub peak_utc_hours: String,
    pub timezone_status: String, // "PEAK TIME" | "MODERATE" | "OFF-TIMEZONE" | "UNKNOWN"
    pub today_2h: WindowSummary,
    pub today_3h: WindowSummary,
    pub overall_2h: WindowSummary,
    pub downtime_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HubResponseEstimate {
    pub hub_system_name: String,
    pub hub_system_id: i64,
    pub alliance_owner: String,
    pub hub_type: String,
    pub confidence: String,
    pub verified_utc: String,
    pub has_ansiblex: bool,
    pub max_jump_ly: f64,
    pub gate_jumps: Option<i64>,
    pub ly_dist: Option<f64>,
    pub in_umbrella: bool,
    pub umbrella_label: String,
    pub qrf_eta_min: i64,
    pub qrf_eta_max: i64,
    pub fleet_eta_min: i64,
    pub fleet_eta_max: i64,
    pub summary_pill: String,
    pub risk_level: String, // "CRITICAL" | "HIGH" | "MED" | "LOW" | "NONE"
    pub caveat: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoutSystemRow {
    pub system_id: i64,
    pub system_name: String,
    pub region_name: String,
    pub ess_quadrant: String, // "NW" | "NE" | "SE" | "SW" | ""
    pub security_status: f64,
    pub sov_alliance_id: i64,
    pub sov_alliance_name: String,
    pub is_blue_sov: bool,
    pub jumps_away: Option<i64>,
    pub ly_dist: Option<f64>,
    pub in_jump_range: bool,
    pub npc_kills_1h: i64,
    pub npc_prev_1h: Option<i64>,
    pub npc_delta_1h: Option<i64>,
    pub npc_delta_minutes: Option<i64>,
    pub ship_kills_1h: i64,
    pub pod_kills_1h: i64,
    pub ship_jumps_1h: i64,
    pub ess_heat: String,
    pub score: f64,
    pub intel_count: usize,
    pub intel_note: String,
    pub scout_reserve_m: Option<f64>,
    pub scout_age_hours: Option<f64>,
    pub shortcut_jumps: Option<i64>,
    pub shortcut_label: String,
    pub response_eta_pill: String,
    pub response_risk: String,
    pub response_detail: String,
    pub is_suspected_hub: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteHopRow {
    pub hop_index: usize,
    pub system_id: i64,
    pub system_name: String,
    pub security_status: f64,
    pub sov_alliance_name: String,
    pub is_blue_sov: bool,
    pub ship_jumps_1h: i64,
    pub ship_kills_1h: i64,
    pub pod_kills_1h: i64,
    pub npc_kills_1h: i64,
    pub gatecamp_risk: String,
    pub intel_alerts: Vec<String>,
    pub hop_kind: String,        // "START" | "GATE" | "WORMHOLE"
    pub shortcut_source: String, // "" | "NEXUM" | "EVE-SCOUT" | "EVE-METRO" | "SIM-NEXUM"
    pub shortcut_detail: String,
    pub hub_proximity_warning: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteAheadResult {
    pub origin_name: String,
    pub destination_name: String,
    pub route_flag: String,
    pub total_jumps: usize,
    pub direct_gate_jumps: usize,
    pub jumps_saved: usize,
    pub used_shortcut: bool,
    pub shortcut_summary: String,
    pub hops: Vec<RouteHopRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemReconReport {
    pub system_id: i64,
    pub system_name: String,
    pub region_name: String,
    pub ess_quadrant: String,
    pub security_status: f64,
    pub sov_alliance_id: i64,
    pub sov_alliance_name: String,
    pub is_blue_sov: bool,
    pub jumps_away: Option<i64>,
    pub ly_dist: Option<f64>,
    pub staging_name: Option<String>,
    pub in_jump_range: bool,
    pub npc_kills_1h: i64,
    pub ship_kills_1h: i64,
    pub pod_kills_1h: i64,
    pub ship_jumps_1h: i64,
    pub ess_heat: String,
    pub ess_verdict: String,
    pub tz: TimezoneAnalytics,
    pub top_defender_ships: Vec<String>,
    pub recent_intel: Vec<String>,
    pub latest_observation: Option<ScoutObservation>,
    pub nearest_response_hubs: Vec<HubResponseEstimate>,
    pub live_intel_override: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AllianceReconReport {
    pub alliance_id: i64,
    pub alliance_name: String,
    pub ticker: String,
    pub corp_count: usize,
    pub sov_system_count: usize,
    pub is_blue_alliance: bool,
    pub tz: TimezoneAnalytics,
    pub top_ships: Vec<String>,
    pub zkill_ships_destroyed: i64,
    pub zkill_ships_lost: i64,
    pub zkill_danger_ratio: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NameCount {
    pub name: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditedKillmailRow {
    pub killmail_id: i64,
    pub killmail_time_utc: String,
    pub victim_hull: String,
    pub total_value_m: f64,
    pub attacker_count: usize,
    pub solo: bool,
    pub primary_attacker_group: String,
    pub zkill_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AllianceShipMeta {
    pub alliance_id: i64,
    pub alliance_name: String,
    pub sov_system_count: usize,
    pub is_blue: bool,
    pub danger_ratio: i64,
    pub top_ships_7d: Vec<NameCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionShipMetaReport {
    pub region_id: i64,
    pub region_name: String,
    pub retrieved_utc: String,
    pub region_top_ships_7d: Vec<NameCount>,
    pub alliances: Vec<AllianceShipMeta>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeltaStatusView {
    pub snapshots_collected: usize,
    pub ready: bool,
    pub next_rollover_epoch: i64,
    pub seconds_until_rollover: i64,
    pub status_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctrineCompRow {
    pub label: String,
    pub tier: String, // "HD MAINLINE" | "MAINLINE" | "HD QRF" | "QRF"
    pub engagements: usize,
    #[serde(default)]
    pub hd_engagements: usize,
    pub avg_alliance_pilots: f64,
    pub top_hulls: Vec<NameCount>,
    #[serde(default)]
    pub support_hulls: Vec<NameCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoalitionWingRow {
    pub alliance_name: String,
    pub shared_fights: usize,
    pub top_core_hulls: Vec<NameCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeepAuditReport {
    #[serde(default)]
    pub audit_scope: String, // "SYSTEM" | "ALLIANCE"
    #[serde(default)]
    pub compiler_version: u32,
    pub system_id: i64,
    pub system_name: String,
    pub retrieved_utc: String,
    pub confidence_tier: String,
    pub total_zkb_fetched: usize,
    pub audited_pvp_count: usize,
    pub npc_kills_excluded: usize,
    pub solo_kills_count: usize,
    pub oldest_km_utc: String,
    pub newest_km_utc: String,
    pub kills_last_7d: usize,
    pub kills_older: usize,
    pub unique_pilots: usize,
    pub estimated_engagements: usize,
    pub engagement_rule: String,
    pub total_isk_b: f64,
    pub mean_isk_m: f64,
    pub median_isk_m: f64,
    pub top_attacker_groups: Vec<NameCount>,
    pub top_attacker_hulls: Vec<NameCount>,
    pub top_victim_hulls: Vec<NameCount>,
    pub limitations: Vec<String>,
    pub scout_checklist: Vec<String>,
    pub killmails: Vec<AuditedKillmailRow>,
    // Alliance Doctrine & QRF Compiler extensions
    #[serde(default)]
    pub alliance_kills_count: usize,
    #[serde(default)]
    pub alliance_losses_count: usize,
    #[serde(default)]
    pub hd_core_hulls: Vec<NameCount>,
    #[serde(default)]
    pub qrf_hulls: Vec<NameCount>,
    #[serde(default)]
    pub mainline_hulls: Vec<NameCount>,
    #[serde(default)]
    pub support_logi_hulls: Vec<NameCount>,
    #[serde(default)]
    pub krab_loss_hulls: Vec<NameCount>,
    #[serde(default)]
    pub doctrine_comps: Vec<DoctrineCompRow>,
    #[serde(default)]
    pub coalition_wings: Vec<CoalitionWingRow>,
    #[serde(default)]
    pub active_hotspots: Vec<NameCount>,
    #[serde(default)]
    pub cached_from_db: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EveScoutWormhole {
    pub hub_name: String,       // "Thera" | "Turnur"
    pub kspace_system_id: i64,
    pub kspace_system: String,
    pub kspace_region: String,
    pub kspace_sec: f64,
    pub in_sig: String,
    pub out_sig: String,
    pub wh_type: String,
    pub max_ship_size: String,
    pub remaining_hours: f64,
    pub jumps_from_origin: Option<i64>,
    pub matches_selected_region: bool,
}

#[derive(Debug, Deserialize)]
struct EsiSystemKills {
    system_id: i64,
    npc_kills: i64,
    pod_kills: i64,
    ship_kills: i64,
}

#[derive(Debug, Deserialize)]
struct EsiSystemJumps {
    system_id: i64,
    ship_jumps: i64,
}

#[derive(Debug, Deserialize)]
struct EsiSovMap {
    system_id: i64,
    alliance_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct EsiUniverseName {
    id: i64,
    name: String,
}

#[derive(Debug, Deserialize)]
struct EsiRegionDetail {
    name: String,
    constellations: Vec<i64>,
}

#[derive(Debug, Deserialize)]
struct EsiConstellationDetail {
    region_id: i64,
    systems: Vec<i64>,
}

#[derive(Debug, Deserialize)]
struct EsiPosition {
    x: f64,
    y: f64,
    z: f64,
}

#[derive(Debug, Deserialize)]
struct EsiSystemDetail {
    system_id: i64,
    name: String,
    constellation_id: i64,
    security_status: f64,
    position: Option<EsiPosition>,
}

#[derive(Debug, Deserialize)]
struct EsiIdsResp {
    systems: Option<Vec<EsiUniverseName>>,
    alliances: Option<Vec<EsiUniverseName>>,
}

#[derive(Debug, Deserialize)]
struct EsiAlliancePublic {
    name: String,
    ticker: String,
}

#[derive(Debug, Deserialize)]
struct ZkbKillEntry {
    killmail_id: i64,
    zkb: Option<ZkbMeta>,
}

#[derive(Debug, Deserialize)]
struct ZkbMeta {
    hash: Option<String>,
    #[serde(rename = "totalValue")]
    total_value: Option<f64>,
    npc: Option<bool>,
    solo: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct EsiKillmailFull {
    killmail_id: i64,
    killmail_time: String,
    solar_system_id: Option<i64>,
    victim: Option<EsiKmVictim>,
    attackers: Option<Vec<EsiKmAttacker>>,
}

#[derive(Debug, Deserialize)]
struct EsiKmVictim {
    character_id: Option<i64>,
    corporation_id: Option<i64>,
    alliance_id: Option<i64>,
    ship_type_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct EsiKmAttacker {
    character_id: Option<i64>,
    corporation_id: Option<i64>,
    alliance_id: Option<i64>,
    ship_type_id: Option<i64>,
}

fn build_client() -> Result<Client, String> {
    Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("HTTP client error: {}", e))
}

pub fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Pure-Rust UTC date formatter (`YYYY-MM-DD HH:MM UTC`) using Howard Hinnant's civil-from-days formula.
pub fn format_utc_datetime(epoch: i64) -> String {
    let days = epoch.div_euclid(86400);
    let secs_of_day = epoch.rem_euclid(86400);
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;

    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };

    format!("{:04}-{:02}-{:02} {:02}:{:02} UTC", year, m, d, hour, minute)
}

/// Returns `(dow, hour)` in UTC where `dow` is `0=Sun .. 6=Sat` (matching zKillboard's `activity` index).
pub fn current_utc_dow_and_hour(epoch: i64) -> (usize, usize) {
    let days = epoch.div_euclid(86400);
    // 1970-01-01 was Thursday (4)
    let dow = ((days + 4).rem_euclid(7)) as usize;
    let hour = ((epoch.rem_euclid(86400)) / 3600) as usize;
    (dow, hour)
}

/// Parses ESI ISO-8601 UTC timestamp (`2026-12-05T08:15:32Z`) to Unix epoch seconds.
pub fn parse_iso_utc_to_epoch(s: &str) -> Option<i64> {
    let clean = s.trim().trim_end_matches('Z');
    let (date_part, time_part) = clean.split_once('T')?;
    let mut d_it = date_part.split('-');
    let y: i64 = d_it.next()?.parse().ok()?;
    let m: u32 = d_it.next()?.parse().ok()?;
    let d: u32 = d_it.next()?.parse().ok()?;

    let mut t_it = time_part.split(':');
    let hh: i64 = t_it.next()?.parse().ok()?;
    let mm: i64 = t_it.next()?.parse().ok()?;
    let ss: i64 = t_it.next()?.split('.').next()?.parse().ok()?;

    // Howard Hinnant days-from-civil
    let y_adj = y - if m <= 2 { 1 } else { 0 };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = (y_adj - era * 400) as u64;
    let m_adj = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * m_adj + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + (doe as i64) - 719468;

    Some(days * 86400 + hh * 3600 + mm * 60 + ss)
}

/// Parses an HTTP RFC 2822 / IMF-fixdate header (`Thu, 10 Dec 2026 01:45:00 GMT`) into Unix epoch seconds.
pub fn parse_http_date_to_epoch(s: &str) -> Option<i64> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() < 5 {
        return None;
    }
    let d: u32 = parts[1].parse().ok()?;
    let m: u32 = match parts[2].to_ascii_lowercase().as_str() {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return None,
    };
    let y: i64 = parts[3].parse().ok()?;
    let mut t_it = parts[4].split(':');
    let hh: i64 = t_it.next()?.parse().ok()?;
    let mm: i64 = t_it.next()?.parse().ok()?;
    let ss: i64 = t_it.next()?.parse().ok()?;

    let y_adj = y - if m <= 2 { 1 } else { 0 };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = (y_adj - era * 400) as u64;
    let m_adj = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * m_adj + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + (doe as i64) - 719468;

    Some(days * 86400 + hh * 3600 + mm * 60 + ss)
}

/// Verified EVE Online ESS Reserve Bank Security Key Quadrant -> Regions mapping.
pub fn ess_quadrant_table() -> Vec<EssQuadrantInfo> {
    vec![
        EssQuadrantInfo {
            quadrant: "NW".to_string(),
            keys: "ESS-NW-15 / ESS-NW-45".to_string(),
            regions: vec![
                "Branch", "Deklein", "Pure Blind", "Tenal", "Tribute", "Cloud Ring", "Fade",
                "Fountain", "The Kalevala Expanse", "Vale of the Silent",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            payout_note: "15m key: ~1.55B cap (peaks ~5m) | 45m key: ~4.55B cap (peaks ~15m)".to_string(),
        },
        EssQuadrantInfo {
            quadrant: "NE".to_string(),
            keys: "ESS-NE-15 / ESS-NE-45".to_string(),
            regions: vec![
                "Cobalt Edge", "Etherium Reach", "Malpais", "Oasa", "Outer Passage",
                "Perrigen Falls", "The Spire", "Cache",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            payout_note: "15m key: ~1.55B cap (peaks ~5m) | 45m key: ~4.55B cap (peaks ~15m)".to_string(),
        },
        EssQuadrantInfo {
            quadrant: "SE".to_string(),
            keys: "ESS-SE-15 / ESS-SE-45".to_string(),
            regions: vec![
                "Geminate", "Detorid", "Immensea", "Insmother", "Omist", "Scalding Pass",
                "Tenerifis", "Wicked Creek",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            payout_note: "15m key: ~1.55B cap (peaks ~5m) | 45m key: ~4.55B cap (peaks ~15m)".to_string(),
        },
        EssQuadrantInfo {
            quadrant: "SW".to_string(),
            keys: "ESS-SW-15 / ESS-SW-45".to_string(),
            regions: vec![
                "Feythabolis", "Impass", "Delve", "Period Basis", "Querious", "Catch",
                "Esoteria", "Paragon Soul", "Providence",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            payout_note: "15m key: ~1.55B cap (peaks ~5m) | 45m key: ~4.55B cap (peaks ~15m)".to_string(),
        },
    ]
}

pub fn ess_quadrant_for_region(region_name: &str) -> String {
    let low = region_name.trim().to_lowercase();
    for q in ess_quadrant_table() {
        if q.regions.iter().any(|r| r.to_lowercase() == low) {
            return q.quadrant;
        }
    }
    String::new()
}

/// Computes exact 3D jump-drive distance in Light-Years (LY) between two systems with ESI coordinates.
pub fn light_years_between(a: &CachedSystem, b: &CachedSystem) -> Option<f64> {
    if !a.has_coords || !b.has_coords {
        return None;
    }
    if a.system_id == b.system_id {
        return Some(0.0);
    }
    let dx = a.pos_x - b.pos_x;
    let dy = a.pos_y - b.pos_y;
    let dz = a.pos_z - b.pos_z;
    let dist_m = (dx * dx + dy * dy + dz * dz).sqrt();
    let ly = dist_m / METERS_PER_LY;
    Some((ly * 100.0).round() / 100.0)
}

/// Computes rolling `win_len`-hour Prime-Time and Off-Time windows on a 24-hour slice,
/// automatically skipping any window that includes `11:00 UTC` (EVE daily downtime).
fn compute_rolling_window(hours_24: &[u64], win_len: usize) -> WindowSummary {
    let mut best_start = 0usize;
    let mut best_sum = 0u64;
    let mut worst_start = 0usize;
    let mut worst_sum = u64::MAX;
    let mut valid_found = false;

    for start in 0..24 {
        let mut crosses_dt = false;
        let mut sum = 0u64;
        for offset in 0..win_len {
            let h = (start + offset) % 24;
            if h == 11 {
                crosses_dt = true;
                break;
            }
            sum += hours_24.get(h).copied().unwrap_or(0);
        }
        if crosses_dt {
            continue;
        }
        valid_found = true;
        if sum > best_sum {
            best_sum = sum;
            best_start = start;
        }
        if sum < worst_sum {
            worst_sum = sum;
            worst_start = start;
        }
    }

    if !valid_found || best_sum == 0 {
        return WindowSummary {
            window_hours: win_len,
            prime_window: "Insufficient data".to_string(),
            prime_kills: 0,
            off_window: "Insufficient data".to_string(),
            off_kills: 0,
            reduction_pct: None,
        };
    }

    let fmt_win = |s: usize| -> String {
        let end = (s + win_len) % 24;
        format!("{:02}:00–{:02}:00 UTC", s, end)
    };

    let reduction_pct = if best_sum > 0 {
        let pct = 100.0 * ((best_sum as f64 - worst_sum as f64) / best_sum as f64);
        Some((pct * 10.0).round() / 10.0)
    } else {
        None
    };

    WindowSummary {
        window_hours: win_len,
        prime_window: fmt_win(best_start),
        prime_kills: best_sum,
        off_window: fmt_win(worst_start),
        off_kills: worst_sum,
        reduction_pct,
    }
}

/// Builds complete TimezoneAnalytics from a 7×24 (Sun..Sat × 00..23 UTC) matrix.
pub fn build_timezone_analytics(matrix: Vec<Vec<u64>>, source_label: String) -> TimezoneAnalytics {
    let now = now_epoch();
    let (dow, hour) = current_utc_dow_and_hour(now);

    let mut hourly_24 = vec![0u64; 24];
    let mut sample_size = 0u64;
    for day in 0..7 {
        for h in 0..24 {
            let v = matrix.get(day).and_then(|r| r.get(h)).copied().unwrap_or(0);
            hourly_24[h] += v;
            sample_size += v;
        }
    }

    let confidence_tier = if sample_size >= 100 {
        "HIGH CONFIDENCE"
    } else if sample_size >= 25 {
        "PROBABLE"
    } else if sample_size > 0 {
        "LOW SAMPLE"
    } else {
        "UNVERIFIED"
    };

    let today_row = matrix.get(dow).cloned().unwrap_or_else(|| vec![0u64; 24]);
    let today_2h = compute_rolling_window(&today_row, 2);
    let today_3h = compute_rolling_window(&today_row, 3);
    let overall_2h = compute_rolling_window(&hourly_24, 2);

    // Peak hours & current UTC status using today's weekday if today has >= 12 kills, else overall 7d
    let today_sum: u64 = today_row.iter().sum();
    let ref_hours = if today_sum >= 12 { &today_row } else { &hourly_24 };
    let max_val = ref_hours.iter().copied().max().unwrap_or(0);

    let (peak_utc_hours, timezone_status) = if max_val == 0 {
        ("Unknown".to_string(), "UNKNOWN".to_string())
    } else {
        let mut indexed: Vec<(usize, u64)> = ref_hours.iter().copied().enumerate().collect();
        indexed.sort_by(|a, b| b.1.cmp(&a.1));
        let top_hrs: Vec<String> = indexed
            .iter()
            .take(3)
            .filter(|(_, v)| *v > 0)
            .map(|(h, _)| format!("{:02}:00", h))
            .collect();
        let cur_val = ref_hours[hour];
        let ratio = cur_val as f64 / max_val as f64;
        let status = if ratio >= 0.65 {
            "PEAK TIME"
        } else if ratio >= 0.30 {
            "MODERATE"
        } else {
            "OFF-TIMEZONE"
        };
        (top_hrs.join(", "), status.to_string())
    };

    TimezoneAnalytics {
        sample_size,
        confidence_tier: confidence_tier.to_string(),
        retrieved_utc: format_utc_datetime(now),
        current_utc_dow: dow,
        current_utc_hour: hour,
        matrix_7x24: matrix,
        hourly_24,
        heatmap_source: source_label,
        peak_utc_hours,
        timezone_status,
        today_2h,
        today_3h,
        overall_2h,
        downtime_note: format!(
            "Rolling windows exclude 11:00 UTC downtime • Today = {} UTC",
            DAY_NAMES[dow]
        ),
    }
}

/// Fetches all standard K-space regions from ESI (`10000001..=10000070`).
pub async fn fetch_kspace_regions() -> Result<Vec<CachedRegion>, String> {
    let client = build_client()?;
    let resp = client
        .get("https://esi.evetech.net/latest/universe/regions/?datasource=tranquility")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch ESI regions: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("ESI /regions/ returned {}", resp.status()));
    }
    let all_ids: Vec<i64> = resp.json().await.map_err(|e| e.to_string())?;
    let kspace_ids: Vec<i64> = all_ids
        .into_iter()
        .filter(|id| *id >= 10000001 && *id <= 10000070)
        .collect();

    let name_map = resolve_ids_to_names(&client, &kspace_ids).await;
    let mut regions: Vec<CachedRegion> = kspace_ids
        .into_iter()
        .filter_map(|id| {
            let name = name_map.get(&id)?.clone();
            if name.starts_with("A821") || name.starts_with("J7HZ") || name.starts_with("UUA") {
                return None;
            }
            Some(CachedRegion {
                region_id: id,
                region_name: name,
            })
        })
        .collect();
    regions.sort_by(|a, b| a.region_name.cmp(&b.region_name));
    Ok(regions)
}

/// Lightweight hourly poller for `/universe/system_kills/` used by the background tray loop.
/// Reads ESI `Last-Modified` and `Expires` headers so snapshots align to CCP's exact hourly cache.
pub async fn fetch_system_kills_snapshot() -> Result<KillsSnapshotFetch, String> {
    let client = build_client()?;
    let resp = client
        .get("https://esi.evetech.net/latest/universe/system_kills/?datasource=tranquility")
        .send()
        .await
        .map_err(|e| format!("ESI system_kills request failed: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("ESI /universe/system_kills/ returned {}", resp.status()));
    }

    let now = now_epoch();
    let last_mod = resp
        .headers()
        .get("last-modified")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_http_date_to_epoch);
    let expires = resp
        .headers()
        .get("expires")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_http_date_to_epoch);

    let bucket_epoch = last_mod
        .or_else(|| expires.map(|e| e - 3600))
        .unwrap_or(now);
    let expires_epoch = expires.unwrap_or(bucket_epoch + 3600);

    let list: Vec<EsiSystemKills> = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse ESI system_kills JSON: {}", e))?;

    let mut kills = HashMap::with_capacity(list.len());
    for k in list {
        kills.insert(k.system_id, (k.npc_kills, k.ship_kills, k.pod_kills));
    }

    Ok(KillsSnapshotFetch {
        bucket_epoch,
        expires_epoch,
        kills,
    })
}

/// Refreshes global hourly system kills, system jumps, and sovereignty map from public ESI.
pub async fn fetch_universe_activity() -> Result<UniverseActivityCache, String> {
    let client = build_client()?;
    let (kills_res, jumps_res, sov_res) = tokio::join!(
        client
            .get("https://esi.evetech.net/latest/universe/system_kills/?datasource=tranquility")
            .send(),
        client
            .get("https://esi.evetech.net/latest/universe/system_jumps/?datasource=tranquility")
            .send(),
        client
            .get("https://esi.evetech.net/latest/sovereignty/map/?datasource=tranquility")
            .send(),
    );

    let now = now_epoch();
    let mut cache = UniverseActivityCache {
        updated_epoch: now,
        kills_bucket_epoch: now,
        kills_expires_epoch: now + 3600,
        kills: HashMap::new(),
        jumps: HashMap::new(),
        sov_alliance: HashMap::new(),
    };

    if let Ok(r) = kills_res {
        if r.status().is_success() {
            let last_mod = r
                .headers()
                .get("last-modified")
                .and_then(|v| v.to_str().ok())
                .and_then(parse_http_date_to_epoch);
            let expires = r
                .headers()
                .get("expires")
                .and_then(|v| v.to_str().ok())
                .and_then(parse_http_date_to_epoch);
            cache.kills_bucket_epoch = last_mod
                .or_else(|| expires.map(|e| e - 3600))
                .unwrap_or(now);
            cache.kills_expires_epoch = expires.unwrap_or(cache.kills_bucket_epoch + 3600);

            if let Ok(list) = r.json::<Vec<EsiSystemKills>>().await {
                for k in list {
                    cache
                        .kills
                        .insert(k.system_id, (k.npc_kills, k.ship_kills, k.pod_kills));
                }
            }
        }
    }

    if let Ok(r) = jumps_res {
        if r.status().is_success() {
            if let Ok(list) = r.json::<Vec<EsiSystemJumps>>().await {
                for j in list {
                    cache.jumps.insert(j.system_id, j.ship_jumps);
                }
            }
        }
    }

    if let Ok(r) = sov_res {
        if r.status().is_success() {
            if let Ok(list) = r.json::<Vec<EsiSovMap>>().await {
                for s in list {
                    if let Some(aid) = s.alliance_id {
                        cache.sov_alliance.insert(s.system_id, aid);
                    }
                }
            }
        }
    }

    Ok(cache)
}

/// Resolves a list of ESI IDs (regions, systems, alliances, ships) into `HashMap<id, name>` in bulk.
pub async fn resolve_ids_to_names(client: &Client, ids: &[i64]) -> HashMap<i64, String> {
    let mut out = HashMap::new();
    let unique: Vec<i64> = ids
        .iter()
        .copied()
        .filter(|id| *id > 0)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    for chunk in unique.chunks(500) {
        if let Ok(resp) = client
            .post("https://esi.evetech.net/latest/universe/names/?datasource=tranquility")
            .json(chunk)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(items) = resp.json::<Vec<EsiUniverseName>>().await {
                    for it in items {
                        out.insert(it.id, it.name);
                    }
                }
            }
        }
    }
    out
}

/// Fetches all solar systems inside an EVE Region (with security statuses & 3D coordinates) concurrently.
pub async fn fetch_region_systems(region_id: i64) -> Result<Vec<CachedSystem>, String> {
    let client = build_client()?;
    let reg_url = format!(
        "https://esi.evetech.net/latest/universe/regions/{}/?datasource=tranquility",
        region_id
    );
    let reg_resp = client
        .get(&reg_url)
        .send()
        .await
        .map_err(|e| format!("ESI region detail failed: {}", e))?;
    if !reg_resp.status().is_success() {
        return Err(format!("ESI region {} returned {}", region_id, reg_resp.status()));
    }
    let reg: EsiRegionDetail = reg_resp.json().await.map_err(|e| e.to_string())?;
    let region_name = reg.name;

    let mut c_set = JoinSet::new();
    for cid in reg.constellations {
        let cl = client.clone();
        c_set.spawn(async move {
            let url = format!(
                "https://esi.evetech.net/latest/universe/constellations/{}/?datasource=tranquility",
                cid
            );
            if let Ok(r) = cl.get(&url).send().await {
                if r.status().is_success() {
                    if let Ok(cd) = r.json::<EsiConstellationDetail>().await {
                        return cd.systems;
                    }
                }
            }
            Vec::new()
        });
    }

    let mut sys_ids: Vec<i64> = Vec::new();
    while let Some(res) = c_set.join_next().await {
        if let Ok(list) = res {
            sys_ids.extend(list);
        }
    }

    let mut systems: Vec<CachedSystem> = Vec::with_capacity(sys_ids.len());
    for chunk in sys_ids.chunks(18) {
        let mut s_set = JoinSet::new();
        for &sid in chunk {
            let cl = client.clone();
            let rname = region_name.clone();
            s_set.spawn(async move {
                let url = format!(
                    "https://esi.evetech.net/latest/universe/systems/{}/?datasource=tranquility",
                    sid
                );
                if let Ok(r) = cl.get(&url).send().await {
                    if r.status().is_success() {
                        if let Ok(sd) = r.json::<EsiSystemDetail>().await {
                            let (px, py, pz, hc) = match sd.position {
                                Some(p) => (p.x, p.y, p.z, true),
                                None => (0.0, 0.0, 0.0, false),
                            };
                            return Some(CachedSystem {
                                system_id: sd.system_id,
                                system_name: sd.name,
                                region_id,
                                region_name: rname,
                                security_status: (sd.security_status * 100.0).round() / 100.0,
                                pos_x: px,
                                pos_y: py,
                                pos_z: pz,
                                has_coords: hc,
                            });
                        }
                    }
                }
                None
            });
        }
        while let Some(res) = s_set.join_next().await {
            if let Ok(Some(sys)) = res {
                systems.push(sys);
            }
        }
    }

    systems.sort_by(|a, b| a.system_name.cmp(&b.system_name));
    Ok(systems)
}

/// Resolves a single EVE solar system name via ESI `/universe/ids/` + `/universe/systems/{id}/`.
pub async fn resolve_single_system_from_esi(system_name: &str) -> Result<CachedSystem, String> {
    let client = build_client()?;
    let body = vec![system_name.trim().to_string()];
    let resp = client
        .post("https://esi.evetech.net/latest/universe/ids/?datasource=tranquility")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("ESI /universe/ids/ failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("ESI /universe/ids/ returned {}", resp.status()));
    }
    let parsed: EsiIdsResp = resp.json().await.map_err(|e| e.to_string())?;
    let sys_hit = parsed
        .systems
        .and_then(|v| v.into_iter().next())
        .ok_or_else(|| format!("System '{}' not found in EVE Online.", system_name.trim()))?;

    fetch_single_system_by_id(&client, sys_hit.id).await
}

pub async fn fetch_single_system_by_id(client: &Client, system_id: i64) -> Result<CachedSystem, String> {
    let url = format!(
        "https://esi.evetech.net/latest/universe/systems/{}/?datasource=tranquility",
        system_id
    );
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("ESI system {} failed: {}", system_id, e))?;
    if !resp.status().is_success() {
        return Err(format!("ESI system {} returned {}", system_id, resp.status()));
    }
    let sd: EsiSystemDetail = resp.json().await.map_err(|e| e.to_string())?;

    let mut region_id = 0i64;
    let mut region_name = String::new();
    let c_url = format!(
        "https://esi.evetech.net/latest/universe/constellations/{}/?datasource=tranquility",
        sd.constellation_id
    );
    if let Ok(cr) = client.get(&c_url).send().await {
        if cr.status().is_success() {
            if let Ok(cd) = cr.json::<EsiConstellationDetail>().await {
                region_id = cd.region_id;
                let nmap = resolve_ids_to_names(client, &[region_id]).await;
                if let Some(rn) = nmap.get(&region_id) {
                    region_name = rn.clone();
                }
            }
        }
    }

    let (px, py, pz, hc) = match sd.position {
        Some(p) => (p.x, p.y, p.z, true),
        None => (0.0, 0.0, 0.0, false),
    };

    Ok(CachedSystem {
        system_id: sd.system_id,
        system_name: sd.name,
        region_id,
        region_name,
        security_status: (sd.security_status * 100.0).round() / 100.0,
        pos_x: px,
        pos_y: py,
        pos_z: pz,
        has_coords: hc,
    })
}

/// Fetches the EVE shortest/secure/insecure route system IDs between two systems.
pub async fn fetch_esi_route(
    origin_id: i64,
    dest_id: i64,
    flag: &str,
) -> Result<Vec<i64>, String> {
    if origin_id == dest_id {
        return Ok(vec![origin_id]);
    }
    let client = build_client()?;
    let clean_flag = match flag {
        "secure" | "insecure" => flag,
        _ => "shortest",
    };
    let url = format!(
        "https://esi.evetech.net/latest/route/{}/{}/?datasource=tranquility&flag={}",
        origin_id, dest_id, clean_flag
    );
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("ESI route request failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("No route found (ESI status {})", resp.status()));
    }
    resp.json::<Vec<i64>>().await.map_err(|e| e.to_string())
}

pub fn classify_ess_heat(
    security_status: f64,
    npc_kills_1h: i64,
    ship_kills_1h: i64,
    is_blue_sov: bool,
) -> (&'static str, String) {
    if security_status >= 0.0 {
        return ("N/A", "No ESS (High/Low-sec)".to_string());
    }
    if is_blue_sov {
        return (
            "BLUE",
            format!("Friendly Sov ({} NPC/hr — Home Defense)", npc_kills_1h),
        );
    }
    if npc_kills_1h >= 1000 && ship_kills_1h <= 8 {
        (
            "HOT",
            format!(
                "Heavy Ratting Hotspot ({} NPC/hr, {} PvP kills/hr — strong ESS candidate; confirm balance in Agency)",
                npc_kills_1h, ship_kills_1h
            ),
        )
    } else if npc_kills_1h >= 600 && ship_kills_1h <= 12 {
        (
            "WARM",
            format!(
                "Active Ratting ({} NPC/hr, {} PvP kills/hr — confirm ISK in Agency)",
                npc_kills_1h, ship_kills_1h
            ),
        )
    } else if npc_kills_1h >= 250 {
        ("COOL", format!("Moderate Ratting ({} NPC/hr)", npc_kills_1h))
    } else {
        ("COLD", "Quiet / Minimal Ratting (<250 NPC/hr)".to_string())
    }
}

/// Scores & ranks all systems in a Region with optional BLOPS/Cap Light-Year distance & Scout Log badges.
#[allow(clippy::too_many_arguments)]
pub async fn score_region_systems(
    systems: &[CachedSystem],
    activity: &UniverseActivityCache,
    prev_npc_snapshot: Option<(i64, &HashMap<i64, i64>)>,
    blue_pool: &BlueStandingsPool,
    origin_system_id: Option<i64>,
    staging_sys: Option<&CachedSystem>,
    jump_range_ly: f64,
    mode: &str, // "ess" | "pvp" | "home_safety"
    max_jumps_filter: Option<i64>,
    recent_intel: &[IntelChatReport],
    scout_obs: &[ScoutObservation],
    recorded_hubs: &[RecordedHub],
    shortcut_edges: &[ShortcutEdge],
    use_shortcuts: bool,
    fleet_ship_size: &str,
    skip_crit_eol: bool,
    alliance_name_cache: &mut HashMap<i64, String>,
    route_dist_cache: &mut HashMap<(i64, i64), i64>,
) -> Vec<ScoutSystemRow> {
    let client = match build_client() {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };

    let now = now_epoch();

    // Index latest Scout/Agency observation per system
    let mut latest_obs_by_sys: HashMap<String, &ScoutObservation> = HashMap::new();
    for o in scout_obs {
        latest_obs_by_sys
            .entry(o.system_name.to_lowercase())
            .and_modify(|cur| {
                if o.observed_epoch > cur.observed_epoch {
                    *cur = o;
                }
            })
            .or_insert(o);
    }

    let mut intel_by_sys: HashMap<String, (usize, String, i64)> = HashMap::new();
    for rep in recent_intel {
        if rep.is_junk || now - rep.timestamp_epoch > 1200 {
            continue;
        }
        for s in &rep.systems {
            let key = s.to_lowercase();
            let note = format!(
                "{} {}",
                rep.tags.first().cloned().unwrap_or_default(),
                rep.hulls.join("/")
            )
            .trim()
            .to_string();
            intel_by_sys
                .entry(key)
                .and_modify(|e| {
                    e.0 += 1;
                    if rep.severity > e.2 {
                        e.1 = note.clone();
                        e.2 = rep.severity;
                    }
                })
                .or_insert((1, note, rep.severity));
        }
    }

    let mut missing_alliances: Vec<i64> = Vec::new();
    for s in systems {
        if let Some(&aid) = activity.sov_alliance.get(&s.system_id) {
            if aid > 0 && !alliance_name_cache.contains_key(&aid) {
                missing_alliances.push(aid);
            }
        }
    }
    if !missing_alliances.is_empty() {
        let resolved = resolve_ids_to_names(&client, &missing_alliances).await;
        for (id, name) in resolved {
            alliance_name_cache.insert(id, name);
        }
    }

    let mut rows: Vec<ScoutSystemRow> = Vec::new();
    for s in systems {
        let (npc, ship_k, pod_k) = activity
            .kills
            .get(&s.system_id)
            .copied()
            .unwrap_or((0, 0, 0));
        let jumps_1h = activity.jumps.get(&s.system_id).copied().unwrap_or(0);
        let sov_id = activity.sov_alliance.get(&s.system_id).copied().unwrap_or(0);
        let is_blue_sov = sov_id > 0 && blue_pool.alliance_ids.contains(&sov_id);
        let sov_name = if sov_id > 0 {
            alliance_name_cache
                .get(&sov_id)
                .cloned()
                .unwrap_or_else(|| format!("Alliance {}", sov_id))
        } else if s.security_status >= 0.45 {
            "Empire (High-Sec)".to_string()
        } else if s.security_status > 0.0 {
            "Empire (Low-Sec)".to_string()
        } else {
            "NPC Null-Sec".to_string()
        };

        let (intel_count, intel_note, intel_sev) = intel_by_sys
            .get(&s.system_name.to_lowercase())
            .cloned()
            .unwrap_or((0, String::new(), 0));

        let (ess_heat, _) = classify_ess_heat(s.security_status, npc, ship_k, is_blue_sov);
        let ess_quadrant = ess_quadrant_for_region(&s.region_name);

        let ly_dist = staging_sys.and_then(|st| light_years_between(st, s));
        let in_jump_range = match (ly_dist, jump_range_ly > 0.0) {
            (Some(ly), true) => ly <= jump_range_ly,
            _ => false,
        };

        let (scout_reserve_m, scout_age_hours) = match latest_obs_by_sys.get(&s.system_name.to_lowercase()) {
            Some(obs) => {
                let age_h = ((now - obs.observed_epoch).max(0) as f64) / 3600.0;
                (Some(obs.reserve_isk_m), Some((age_h * 10.0).round() / 10.0))
            }
            None => (None, None),
        };

        let score: f64 = match mode {
            "ess" => {
                if s.security_status >= 0.0 || is_blue_sov {
                    continue;
                }
                let npc_score = (npc as f64).min(2500.0) * 1.15;
                let danger_penalty = (ship_k as f64 * 12.0) + (pod_k as f64 * 15.0);
                let traffic_penalty = if jumps_1h > 80 {
                    (jumps_1h - 80) as f64 * 0.6
                } else {
                    0.0
                };
                let ess_intel_bonus = if intel_note.contains("ESS") { 120.0 } else { 0.0 };
                let verified_reserve_bonus = match (scout_reserve_m, scout_age_hours) {
                    (Some(m), Some(age)) if m >= 500.0 && age <= 24.0 => (m / 20.0).min(250.0),
                    _ => 0.0,
                };
                (npc_score + ess_intel_bonus + verified_reserve_bonus - danger_penalty - traffic_penalty).max(0.0)
            }
            "home_safety" => {
                if !is_blue_sov && intel_count == 0 {
                    continue;
                }
                let intel_score = (intel_count as f64 * 90.0) + (intel_sev as f64 * 60.0);
                let pvp_score = (ship_k as f64 * 35.0) + (pod_k as f64 * 45.0);
                let traffic_score = if jumps_1h > 40 {
                    (jumps_1h as f64) * 0.4
                } else {
                    0.0
                };
                let ratter_exposure = if (intel_count > 0 || ship_k > 0) && npc >= 50 {
                    40.0
                } else {
                    0.0
                };
                let blue_bonus = if is_blue_sov { 25.0 } else { 0.0 };
                intel_score + pvp_score + traffic_score + ratter_exposure + blue_bonus
            }
            _ => {
                let blue_mult = if is_blue_sov { 0.25 } else { 1.0 };
                let pvp_score =
                    (ship_k as f64 * 28.0) + (pod_k as f64 * 20.0) + (jumps_1h as f64 * 0.9);
                let intel_score = (intel_count as f64 * 65.0) + (intel_sev as f64 * 35.0);
                let target_pool_bonus = (npc as f64 * 0.12).min(45.0);
                let blops_bonus = if in_jump_range { 30.0 } else { 0.0 };
                (pvp_score + intel_score + target_pool_bonus + blops_bonus) * blue_mult
            }
        };

        let (npc_prev_1h, npc_delta_1h, npc_delta_minutes) = match prev_npc_snapshot {
            Some((prev_epoch, prev_map)) => {
                let prev_val = prev_map.get(&s.system_id).copied().unwrap_or(0);
                let bucket_ep = if activity.kills_bucket_epoch > 0 {
                    activity.kills_bucket_epoch
                } else {
                    now
                };
                let mins = ((bucket_ep - prev_epoch).max(60) + 30) / 60;
                (Some(prev_val), Some(npc - prev_val), Some(mins))
            }
            None => (None, None, None),
        };

        rows.push(ScoutSystemRow {
            system_id: s.system_id,
            system_name: s.system_name.clone(),
            region_name: s.region_name.clone(),
            ess_quadrant,
            security_status: s.security_status,
            sov_alliance_id: sov_id,
            sov_alliance_name: sov_name,
            is_blue_sov,
            jumps_away: origin_system_id.and_then(|oid| {
                if oid == s.system_id {
                    Some(0)
                } else {
                    route_dist_cache.get(&(oid, s.system_id)).copied()
                }
            }),
            ly_dist,
            in_jump_range,
            npc_kills_1h: npc,
            npc_prev_1h,
            npc_delta_1h,
            npc_delta_minutes,
            ship_kills_1h: ship_k,
            pod_kills_1h: pod_k,
            ship_jumps_1h: jumps_1h,
            ess_heat: ess_heat.to_string(),
            score: score.round(),
            intel_count,
            intel_note,
            scout_reserve_m,
            scout_age_hours,
            shortcut_jumps: None,
            shortcut_label: String::new(),
            response_eta_pill: String::new(),
            response_risk: "NONE".to_string(),
            response_detail: String::new(),
            is_suspected_hub: false,
        });
    }

    rows.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.npc_kills_1h.cmp(&a.npc_kills_1h))
    });

    if let Some(oid) = origin_system_id {
        let to_route: Vec<i64> = rows
            .iter()
            .take(30)
            .filter(|r| r.jumps_away.is_none() && r.system_id != oid)
            .map(|r| r.system_id)
            .collect();

        if !to_route.is_empty() {
            let mut r_set = JoinSet::new();
            for dest_id in to_route {
                let cl = client.clone();
                r_set.spawn(async move {
                    let url = format!(
                        "https://esi.evetech.net/latest/route/{}/{}/?datasource=tranquility&flag=shortest",
                        oid, dest_id
                    );
                    if let Ok(resp) = cl.get(&url).send().await {
                        if resp.status().is_success() {
                            if let Ok(hops) = resp.json::<Vec<i64>>().await {
                                let jumps = (hops.len() as i64 - 1).max(0);
                                return Some((dest_id, jumps));
                            }
                        }
                    }
                    None
                });
            }
            while let Some(res) = r_set.join_next().await {
                if let Ok(Some((dest_id, jumps))) = res {
                    route_dist_cache.insert((oid, dest_id), jumps);
                }
            }
        }

        for r in &mut rows {
            if r.system_id == oid {
                r.jumps_away = Some(0);
            } else if let Some(&j) = route_dist_cache.get(&(oid, r.system_id)) {
                r.jumps_away = Some(j);
            }
        }
    }

    // Evaluate Nexum / EVE-Scout / EVE Metro shortcuts for top 20 systems when enabled
    if use_shortcuts && !shortcut_edges.is_empty() {
        if let Some(oid) = origin_system_id {
            let bridges = find_kspace_bridges(shortcut_edges, fleet_ship_size, skip_crit_eol);
            if !bridges.is_empty() {
                // Collect up to 14 prioritized unique K-space bridge entries/exits
                let mut touchpoints: Vec<i64> = Vec::new();
                for b in &bridges {
                    if !touchpoints.contains(&b.entry_id) {
                        touchpoints.push(b.entry_id);
                    }
                    if !touchpoints.contains(&b.exit_id) {
                        touchpoints.push(b.exit_id);
                    }
                    if touchpoints.len() >= 14 {
                        break;
                    }
                }

                // Batch-resolve origin -> entry distances
                let mut pairs_to_fetch: Vec<(i64, i64)> = Vec::new();
                for &tp in &touchpoints {
                    if tp != oid && !route_dist_cache.contains_key(&(oid, tp)) {
                        pairs_to_fetch.push((oid, tp));
                    }
                }
                // Batch-resolve exit -> top 15 target systems
                let top_dests: Vec<i64> = rows.iter().take(15).map(|r| r.system_id).collect();
                for &tp in &touchpoints {
                    for &dest_id in &top_dests {
                        if tp != dest_id
                            && !route_dist_cache.contains_key(&(tp, dest_id))
                            && pairs_to_fetch.len() < 45
                        {
                            pairs_to_fetch.push((tp, dest_id));
                        }
                    }
                }

                if !pairs_to_fetch.is_empty() {
                    let mut s_set = JoinSet::new();
                    for (a, b) in pairs_to_fetch {
                        let cl = client.clone();
                        s_set.spawn(async move {
                            let url = format!(
                                "https://esi.evetech.net/latest/route/{}/{}/?datasource=tranquility&flag=shortest",
                                a, b
                            );
                            if let Ok(resp) = cl.get(&url).send().await {
                                if resp.status().is_success() {
                                    if let Ok(hops) = resp.json::<Vec<i64>>().await {
                                        return Some((a, b, (hops.len() as i64 - 1).max(0)));
                                    }
                                }
                            }
                            None
                        });
                    }
                    while let Some(res) = s_set.join_next().await {
                        if let Ok(Some((a, b, dist))) = res {
                            route_dist_cache.insert((a, b), dist);
                            route_dist_cache.insert((b, a), dist);
                        }
                    }
                }

                // Compute best shortcut distance for each row
                for r in rows.iter_mut().take(20) {
                    let direct = r.jumps_away.unwrap_or(999);
                    let mut best_j = direct;
                    let mut best_lbl = String::new();
                    for b in &bridges {
                        let d_in = if oid == b.entry_id {
                            Some(0)
                        } else {
                            route_dist_cache.get(&(oid, b.entry_id)).copied()
                        };
                        let d_out = if b.exit_id == r.system_id {
                            Some(0)
                        } else {
                            route_dist_cache.get(&(b.exit_id, r.system_id)).copied()
                        };
                        if let (Some(di), Some(do_)) = (d_in, d_out) {
                            let total = di + (b.wh_hops as i64) + do_;
                            if total < best_j {
                                best_j = total;
                                best_lbl = format!("{} ({} -> {})", b.source_label, b.entry_name, b.exit_name);
                            }
                        }
                    }
                    if best_j < direct {
                        r.shortcut_jumps = Some(best_j);
                        r.shortcut_label = best_lbl;
                    }
                }
            }
        }
    }

    if let Some(max_j) = max_jumps_filter {
        if max_j > 0 {
            rows.retain(|r| r.shortcut_jumps.or(r.jumps_away).map(|j| j <= max_j).unwrap_or(true));
        }
    }

    rows.truncate(45);

    // Enrich top 25 rows with Recorded Hub Response ETA (3D LY Umbrella + Gate QRF ETA) + ESI Suspected Hub hints
    let sys_by_id: HashMap<i64, &CachedSystem> = systems.iter().map(|s| (s.system_id, s)).collect();
    let hostile_hubs: Vec<&RecordedHub> = recorded_hubs
        .iter()
        .filter(|h| is_hostile_response_hub(h) && h.system_id > 0)
        .collect();

    if !hostile_hubs.is_empty() {
        // Resolve gate distances between relevant hostile hubs (same region OR within 16 LY) and top 25 candidate systems
        let mut hub_pairs: Vec<(i64, i64)> = Vec::new();
        for r in rows.iter().take(25) {
            let Some(sys_obj) = sys_by_id.get(&r.system_id) else {
                continue;
            };
            for h in &hostile_hubs {
                if !hub_is_candidate_for_system(h, sys_obj, &r.sov_alliance_name) {
                    continue;
                }
                if h.system_id != r.system_id
                    && !route_dist_cache.contains_key(&(h.system_id, r.system_id))
                    && hub_pairs.len() < 45
                {
                    hub_pairs.push((h.system_id, r.system_id));
                }
            }
        }

        if !hub_pairs.is_empty() {
            let mut h_set = JoinSet::new();
            for (hid, sid) in hub_pairs {
                let cl = client.clone();
                h_set.spawn(async move {
                    let url = format!(
                        "https://esi.evetech.net/latest/route/{}/{}/?datasource=tranquility&flag=shortest",
                        hid, sid
                    );
                    if let Ok(resp) = cl.get(&url).send().await {
                        if resp.status().is_success() {
                            if let Ok(hops) = resp.json::<Vec<i64>>().await {
                                return Some((hid, sid, (hops.len() as i64 - 1).max(0)));
                            }
                        }
                    }
                    None
                });
            }
            while let Some(res) = h_set.join_next().await {
                if let Ok(Some((hid, sid, dist))) = res {
                    route_dist_cache.insert((hid, sid), dist);
                    route_dist_cache.insert((sid, hid), dist);
                }
            }
        }

        for r in rows.iter_mut().take(25) {
            if r.is_blue_sov {
                continue;
            }
            if let Some(sys_obj) = sys_by_id.get(&r.system_id) {
                let ests = compute_hub_responses_sync(
                    sys_obj,
                    &r.sov_alliance_name,
                    "MODERATE",
                    recorded_hubs,
                    route_dist_cache,
                );
                if let Some(best) = ests.first() {
                    r.response_eta_pill = best.summary_pill.clone();
                    r.response_risk = best.risk_level.clone();
                    r.response_detail = format!(
                        "From {} ({}) • Fast Resp {}–{}m / Fleet {}–{}m{}{}",
                        best.hub_system_name,
                        if best.alliance_owner.is_empty() {
                            best.hub_type.as_str()
                        } else {
                            best.alliance_owner.as_str()
                        },
                        best.qrf_eta_min,
                        best.qrf_eta_max,
                        best.fleet_eta_min,
                        best.fleet_eta_max,
                        if best.umbrella_label.is_empty() {
                            String::new()
                        } else {
                            format!(" • {}", best.umbrella_label)
                        },
                        if best.caveat.is_empty() {
                            String::new()
                        } else {
                            format!(" • {}", best.caveat)
                        }
                    );
                }
                // Live intel override for immediate sightings in this system
                if r.intel_count > 0 && !r.intel_note.contains("CLEAR") {
                    r.response_eta_pill = "LIVE <2m".to_string();
                    r.response_risk = "CRITICAL".to_string();
                    r.response_detail = format!(
                        "Live Intel sighting in system ({}) — immediate local presence{}",
                        r.intel_note,
                        if r.response_detail.is_empty() {
                            String::new()
                        } else {
                            format!(" | {}", r.response_detail)
                        }
                    );
                }
            }
        }
    }

    // Fallback ESI "Suspected Hub (UNVERIFIED)" hint: if no hostile hub is recorded for this region,
    // flag the single highest-traffic non-blue nullsec system (>= 120 jumps/1h) so scouts know where to check.
    let region_name_opt = systems.first().map(|s| s.region_name.as_str()).unwrap_or("");
    let has_recorded_in_region = hostile_hubs
        .iter()
        .any(|h| h.region_name.eq_ignore_ascii_case(region_name_opt));
    if !has_recorded_in_region && !region_name_opt.is_empty() {
        if let Some((best_idx, _)) = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| !r.is_blue_sov && r.security_status < 0.0 && r.ship_jumps_1h >= 120)
            .max_by_key(|(_, r)| r.ship_jumps_1h + (r.ship_kills_1h * 10))
        {
            rows[best_idx].is_suspected_hub = true;
            if rows[best_idx].response_eta_pill.is_empty() {
                rows[best_idx].response_eta_pill = "SUSPECTED HUB?".to_string();
                rows[best_idx].response_risk = "MED".to_string();
                rows[best_idx].response_detail = format!(
                    "Unverified ESI hint: highest traffic in {} ({} jumps/1h). Verify in-game & log in Hubs & Staging.",
                    region_name_opt, rows[best_idx].ship_jumps_1h
                );
            }
        }
    }

    rows
}

/// Fetches full System Recon + 168-cell (7x24) UTC Activity Matrix + Confidence/Sample Badges + BLOPS LY.
#[allow(clippy::too_many_arguments)]
pub async fn fetch_system_recon(
    sys: &CachedSystem,
    activity: &UniverseActivityCache,
    blue_pool: &BlueStandingsPool,
    jumps_away: Option<i64>,
    staging_sys: Option<&CachedSystem>,
    jump_range_ly: f64,
    recent_intel: &[IntelChatReport],
    latest_observation: Option<ScoutObservation>,
    recorded_hubs: &[RecordedHub],
    route_dist_cache: &mut HashMap<(i64, i64), i64>,
    alliance_name_cache: &mut HashMap<i64, String>,
) -> Result<SystemReconReport, String> {
    let client = build_client()?;
    let now = now_epoch();

    let (npc, ship_k, pod_k) = activity
        .kills
        .get(&sys.system_id)
        .copied()
        .unwrap_or((0, 0, 0));
    let ship_jumps = activity.jumps.get(&sys.system_id).copied().unwrap_or(0);
    let sov_id = activity.sov_alliance.get(&sys.system_id).copied().unwrap_or(0);
    let is_blue_sov = sov_id > 0 && blue_pool.alliance_ids.contains(&sov_id);

    if sov_id > 0 && !alliance_name_cache.contains_key(&sov_id) {
        let resolved = resolve_ids_to_names(&client, &[sov_id]).await;
        for (id, name) in resolved {
            alliance_name_cache.insert(id, name);
        }
    }

    let sov_name = if sov_id > 0 {
        alliance_name_cache
            .get(&sov_id)
            .cloned()
            .unwrap_or_else(|| format!("Alliance {}", sov_id))
    } else if sys.security_status >= 0.45 {
        "Empire (High-Sec)".to_string()
    } else if sys.security_status > 0.0 {
        "Empire (Low-Sec)".to_string()
    } else {
        "NPC Null-Sec".to_string()
    };

    let (ess_heat, ess_verdict) = classify_ess_heat(sys.security_status, npc, ship_k, is_blue_sov);
    let ess_quadrant = ess_quadrant_for_region(&sys.region_name);

    let ly_dist = staging_sys.and_then(|st| light_years_between(st, sys));
    let in_jump_range = match (ly_dist, jump_range_ly > 0.0) {
        (Some(ly), true) => ly <= jump_range_ly,
        _ => false,
    };

    let sys_zk_url = format!(
        "https://zkillboard.com/api/stats/solarSystemID/{}/",
        sys.system_id
    );
    let ally_zk_url = if sov_id > 0 {
        Some(format!(
            "https://zkillboard.com/api/stats/allianceID/{}/",
            sov_id
        ))
    } else {
        None
    };

    let sys_fut = fetch_zkill_matrix_and_meta(&client, &sys_zk_url);
    let ally_fut = async {
        match ally_zk_url {
            Some(url) => fetch_zkill_matrix_and_meta(&client, &url).await,
            None => ZkillParsedStats::empty(),
        }
    };
    let (sys_stats, ally_stats) = tokio::join!(sys_fut, ally_fut);

    let sys_total: u64 = sys_stats
        .matrix_7x24
        .iter()
        .flat_map(|r| r.iter())
        .sum();
    let ally_total: u64 = ally_stats
        .matrix_7x24
        .iter()
        .flat_map(|r| r.iter())
        .sum();

    let tz = if ally_total > 0 {
        build_timezone_analytics(
            ally_stats.matrix_7x24,
            format!("Sov Alliance ({}) • zKill 7×24", sov_name),
        )
    } else if sys_total > 0 {
        build_timezone_analytics(
            sys_stats.matrix_7x24,
            format!("Solar System ({}) • zKill 7×24", sys.system_name),
        )
    } else {
        build_timezone_analytics(vec![vec![0u64; 24]; 7], "No zKillboard Activity Data".to_string())
    };

    let mut top_defender_ships: Vec<String> = Vec::new();
    for s in sys_stats
        .top_ships
        .into_iter()
        .chain(ally_stats.top_ships.into_iter())
    {
        if !top_defender_ships.iter().any(|x| x.eq_ignore_ascii_case(&s)) {
            top_defender_ships.push(s);
        }
        if top_defender_ships.len() >= 6 {
            break;
        }
    }

    let recent_intel_lines: Vec<String> = recent_intel
        .iter()
        .rev()
        .filter(|r| {
            !r.is_junk
                && now - r.timestamp_epoch <= 1800
                && r.systems
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case(&sys.system_name))
        })
        .take(5)
        .map(|r| format!("[{}] {}: {}", r.channel_name, r.reporter, r.raw_message))
        .collect();

    // Compute Nearest Recorded Hostile Response Hubs & Physics-Based Response Time (ETA)
    let nearest_response_hubs = compute_hub_responses_async(
        &client,
        sys,
        &sov_name,
        &tz.timezone_status,
        recorded_hubs,
        route_dist_cache,
    )
    .await;

    let live_intel_override = recent_intel
        .iter()
        .rev()
        .find(|r| {
            !r.is_junk
                && r.severity >= 2
                && now - r.timestamp_epoch <= 900
                && r.systems
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case(&sys.system_name))
        })
        .map(|r| {
            format!(
                "LIVE SIGHTING (<2m): [{}] {} ({}m ago)",
                r.tags.first().cloned().unwrap_or_else(|| "HOSTILE".to_string()),
                r.raw_message,
                ((now - r.timestamp_epoch).max(0) / 60)
            )
        });

    Ok(SystemReconReport {
        system_id: sys.system_id,
        system_name: sys.system_name.clone(),
        region_name: sys.region_name.clone(),
        ess_quadrant,
        security_status: sys.security_status,
        sov_alliance_id: sov_id,
        sov_alliance_name: sov_name,
        is_blue_sov,
        jumps_away,
        ly_dist,
        staging_name: staging_sys.map(|s| s.system_name.clone()),
        in_jump_range,
        npc_kills_1h: npc,
        ship_kills_1h: ship_k,
        pod_kills_1h: pod_k,
        ship_jumps_1h: ship_jumps,
        ess_heat: ess_heat.to_string(),
        ess_verdict,
        tz,
        top_defender_ships,
        recent_intel: recent_intel_lines,
        latest_observation,
        nearest_response_hubs,
        live_intel_override,
    })
}

/// Dedicated Alliance Dossier Lookup (ESI public profile + corp count + Sov count + zKill 7x24 matrix).
pub async fn fetch_alliance_recon(
    alliance_query: &str,
    activity: &UniverseActivityCache,
    blue_pool: &BlueStandingsPool,
) -> Result<AllianceReconReport, String> {
    let clean = alliance_query.trim();
    if clean.is_empty() {
        return Err("Enter an alliance name to look up.".to_string());
    }
    let client = build_client()?;

    // Allow either exact Alliance ID or Alliance Name
    let alliance_id: i64 = if let Ok(id) = clean.parse::<i64>() {
        id
    } else {
        let resp = client
            .post("https://esi.evetech.net/latest/universe/ids/?datasource=tranquility")
            .json(&vec![clean.to_string()])
            .send()
            .await
            .map_err(|e| format!("ESI alliance search failed: {}", e))?;
        if !resp.status().is_success() {
            return Err(format!("ESI /universe/ids/ returned {}", resp.status()));
        }
        let parsed: EsiIdsResp = resp.json().await.map_err(|e| e.to_string())?;
        parsed
            .alliances
            .and_then(|v| v.into_iter().next())
            .map(|a| a.id)
            .ok_or_else(|| {
                format!(
                    "Alliance '{}' not found (use exact alliance name or numeric ID).",
                    clean
                )
            })?
    };

    let info_url = format!(
        "https://esi.evetech.net/latest/alliances/{}/?datasource=tranquility",
        alliance_id
    );
    let corps_url = format!(
        "https://esi.evetech.net/latest/alliances/{}/corporations/?datasource=tranquility",
        alliance_id
    );
    let zkill_url = format!(
        "https://zkillboard.com/api/stats/allianceID/{}/",
        alliance_id
    );

    let (info_res, corps_res, zk_stats) = tokio::join!(
        client.get(&info_url).send(),
        client.get(&corps_url).send(),
        fetch_zkill_matrix_and_meta(&client, &zkill_url),
    );

    let (alliance_name, ticker) = match info_res {
        Ok(r) if r.status().is_success() => match r.json::<EsiAlliancePublic>().await {
            Ok(p) => (p.name, p.ticker),
            Err(_) => (format!("Alliance {}", alliance_id), String::new()),
        },
        _ => return Err(format!("Could not load alliance {} from ESI.", alliance_id)),
    };

    let corp_count = match corps_res {
        Ok(r) if r.status().is_success() => r
            .json::<Vec<i64>>()
            .await
            .map(|v| v.len())
            .unwrap_or(0),
        _ => 0,
    };

    let sov_system_count = activity
        .sov_alliance
        .values()
        .filter(|&&aid| aid == alliance_id)
        .count();
    let is_blue_alliance = blue_pool.alliance_ids.contains(&alliance_id);

    let tz = build_timezone_analytics(
        zk_stats.matrix_7x24,
        format!("Alliance {} [{}] • zKill 7×24", alliance_name, ticker),
    );

    Ok(AllianceReconReport {
        alliance_id,
        alliance_name,
        ticker,
        corp_count,
        sov_system_count,
        is_blue_alliance,
        tz,
        top_ships: zk_stats.top_ships,
        zkill_ships_destroyed: zk_stats.ships_destroyed,
        zkill_ships_lost: zk_stats.ships_lost,
        zkill_danger_ratio: zk_stats.danger_ratio,
    })
}

/// On-Demand **Deep Audit** of a specific solar system's recent individual killmails:
/// Pulls recent killmail IDs/hashes from zKillboard, deduplicates, fetches full ESI killmail bodies
/// for the latest 25 PvP kills in polite batches of 5, clusters engagements (15-min gap rule),
/// and reports recurring attacker groups, hulls, unique pilots, mean/median ISK, and explicit limitations.
pub async fn run_system_deep_audit(sys: &CachedSystem) -> Result<DeepAuditReport, String> {
    let client = build_client()?;
    let now = now_epoch();

    let zkb_url = format!(
        "https://zkillboard.com/api/solarSystemID/{}/",
        sys.system_id
    );
    let resp = client
        .get(&zkb_url)
        .send()
        .await
        .map_err(|e| format!("zKillboard request failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("zKillboard returned HTTP {}", resp.status()));
    }
    let raw_entries: Vec<ZkbKillEntry> = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse zKillboard killmail list: {}", e))?;

    // Deduplicate by killmail_id and separate NPC vs PvP
    let mut seen_ids: HashSet<i64> = HashSet::new();
    let mut pvp_candidates: Vec<(i64, String, f64, bool)> = Vec::new();
    let mut npc_excluded = 0usize;
    let mut solo_count = 0usize;

    for entry in &raw_entries {
        if !seen_ids.insert(entry.killmail_id) {
            continue;
        }
        if let Some(meta) = &entry.zkb {
            if meta.npc.unwrap_or(false) {
                npc_excluded += 1;
                continue;
            }
            if meta.solo.unwrap_or(false) {
                solo_count += 1;
            }
            if let Some(hash) = &meta.hash {
                if !hash.is_empty() {
                    pvp_candidates.push((
                        entry.killmail_id,
                        hash.clone(),
                        meta.total_value.unwrap_or(0.0),
                        meta.solo.unwrap_or(false),
                    ));
                }
            }
        }
    }

    let total_zkb_fetched = seen_ids.len();

    // Audit the latest 25 deduplicated PvP killmails via CCP ESI (fast, official, avoids hammering zKill)
    let to_audit: Vec<(i64, String, f64, bool)> = pvp_candidates.into_iter().take(25).collect();
    let mut audited_rows: Vec<(EsiKillmailFull, f64, i64, bool)> = Vec::new();

    for chunk in to_audit.chunks(5) {
        let mut set = JoinSet::new();
        for (km_id, hash, val_isk, is_solo) in chunk {
            let cl = client.clone();
            let km_id = *km_id;
            let hash = hash.clone();
            let val_isk = *val_isk;
            let is_solo = *is_solo;
            set.spawn(async move {
                let url = format!(
                    "https://esi.evetech.net/latest/killmails/{}/{}/?datasource=tranquility",
                    km_id, hash
                );
                if let Ok(r) = cl.get(&url).send().await {
                    if r.status().is_success() {
                        if let Ok(km) = r.json::<EsiKillmailFull>().await {
                            let ep = parse_iso_utc_to_epoch(&km.killmail_time).unwrap_or(0);
                            return Some((km, val_isk, ep, is_solo));
                        }
                    }
                }
                None
            });
        }
        while let Some(res) = set.join_next().await {
            if let Ok(Some(item)) = res {
                audited_rows.push(item);
            }
        }
    }

    // Sort newest -> oldest
    audited_rows.sort_by(|a, b| b.2.cmp(&a.2));

    let audited_pvp_count = audited_rows.len();
    let newest_km_utc = audited_rows
        .first()
        .map(|r| format_utc_datetime(r.2))
        .unwrap_or_else(|| "None".to_string());
    let oldest_km_utc = audited_rows
        .last()
        .map(|r| format_utc_datetime(r.2))
        .unwrap_or_else(|| "None".to_string());

    let seven_days_ago = now - (7 * 86400);
    let mut kills_last_7d = 0usize;
    let mut kills_older = 0usize;
    let mut unique_pilots: HashSet<i64> = HashSet::new();
    let mut attacker_group_counts: HashMap<i64, usize> = HashMap::new();
    let mut attacker_hull_counts: HashMap<i64, usize> = HashMap::new();
    let mut victim_hull_counts: HashMap<i64, usize> = HashMap::new();
    let mut isk_values: Vec<f64> = Vec::new();
    let mut timestamps_asc: Vec<i64> = Vec::new();

    for (km, val_isk, ep, _) in &audited_rows {
        if *ep > 0 {
            timestamps_asc.push(*ep);
            if *ep >= seven_days_ago {
                kills_last_7d += 1;
            } else {
                kills_older += 1;
            }
        }
        if *val_isk > 0.0 {
            isk_values.push(*val_isk);
        }

        if let Some(v) = &km.victim {
            if let Some(cid) = v.character_id {
                unique_pilots.insert(cid);
            }
            if let Some(ship_id) = v.ship_type_id {
                if ship_id != 670 && ship_id != 33328 {
                    // Exclude Capsules from victim hull chart
                    *victim_hull_counts.entry(ship_id).or_insert(0) += 1;
                }
            }
        }

        // Count unique attacker alliances/corps per killmail so 1 blob kill doesn't overcount 1 alliance 50x
        let mut km_attacker_groups: HashSet<i64> = HashSet::new();
        if let Some(atts) = &km.attackers {
            for a in atts {
                if let Some(cid) = a.character_id {
                    unique_pilots.insert(cid);
                }
                if let Some(aid) = a.alliance_id {
                    km_attacker_groups.insert(aid);
                } else if let Some(corp_id) = a.corporation_id {
                    km_attacker_groups.insert(corp_id);
                }
                if let Some(ship_id) = a.ship_type_id {
                    if ship_id != 670 && ship_id != 33328 {
                        *attacker_hull_counts.entry(ship_id).or_insert(0) += 1;
                    }
                }
            }
        }
        for gid in km_attacker_groups {
            *attacker_group_counts.entry(gid).or_insert(0) += 1;
        }
    }

    // Time-gap engagement clustering (15-minute threshold between consecutive PvP killmails)
    timestamps_asc.sort();
    let mut estimated_engagements = 0usize;
    let mut prev_ts: Option<i64> = None;
    for ts in timestamps_asc {
        match prev_ts {
            None => estimated_engagements = 1,
            Some(p) if ts - p > 900 => estimated_engagements += 1,
            _ => {}
        }
        prev_ts = Some(ts);
    }

    // Mean & Median ISK
    isk_values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let total_isk: f64 = isk_values.iter().sum();
    let total_isk_b = ((total_isk / 1_000_000_000.0) * 100.0).round() / 100.0;
    let mean_isk_m = if !isk_values.is_empty() {
        (((total_isk / isk_values.len() as f64) / 1_000_000.0) * 10.0).round() / 10.0
    } else {
        0.0
    };
    let median_isk_m = if !isk_values.is_empty() {
        let mid = isk_values.len() / 2;
        let med = if isk_values.len() % 2 == 0 {
            (isk_values[mid - 1] + isk_values[mid]) / 2.0
        } else {
            isk_values[mid]
        };
        ((med / 1_000_000.0) * 10.0).round() / 10.0
    } else {
        0.0
    };

    // Bulk resolve top IDs -> names via ESI /universe/names/
    let top_group_ids = top_k_ids(&attacker_group_counts, 6);
    let top_att_hull_ids = top_k_ids(&attacker_hull_counts, 6);
    let top_vic_hull_ids = top_k_ids(&victim_hull_counts, 6);

    let mut all_ids_to_name: Vec<i64> = Vec::new();
    for (id, _) in &top_group_ids {
        all_ids_to_name.push(*id);
    }
    for (id, _) in &top_att_hull_ids {
        all_ids_to_name.push(*id);
    }
    for (id, _) in &top_vic_hull_ids {
        all_ids_to_name.push(*id);
    }
    for (km, _, _, _) in &audited_rows {
        if let Some(v) = &km.victim {
            if let Some(sid) = v.ship_type_id {
                all_ids_to_name.push(sid);
            }
        }
        if let Some(atts) = &km.attackers {
            if let Some(first_a) = atts.first() {
                if let Some(aid) = first_a.alliance_id {
                    all_ids_to_name.push(aid);
                } else if let Some(cid) = first_a.corporation_id {
                    all_ids_to_name.push(cid);
                }
            }
        }
    }
    let name_map = resolve_ids_to_names(&client, &all_ids_to_name).await;

    let killmails: Vec<AuditedKillmailRow> = audited_rows
        .iter()
        .map(|(km, val_isk, ep, is_solo)| {
            let vic_hull = km
                .victim
                .as_ref()
                .and_then(|v| v.ship_type_id)
                .and_then(|sid| name_map.get(&sid).cloned())
                .unwrap_or_else(|| "Unknown Hull".to_string());
            let att_cnt = km.attackers.as_ref().map(|a| a.len()).unwrap_or(0);
            let prim_group = km
                .attackers
                .as_ref()
                .and_then(|atts| {
                    atts.iter().find_map(|a| {
                        a.alliance_id
                            .and_then(|id| name_map.get(&id).cloned())
                            .or_else(|| a.corporation_id.and_then(|id| name_map.get(&id).cloned()))
                    })
                })
                .unwrap_or_else(|| "Unknown".to_string());
            AuditedKillmailRow {
                killmail_id: km.killmail_id,
                killmail_time_utc: if *ep > 0 {
                    format_utc_datetime(*ep)
                } else {
                    km.killmail_time.clone()
                },
                victim_hull: vic_hull,
                total_value_m: ((*val_isk / 1_000_000.0) * 10.0).round() / 10.0,
                attacker_count: att_cnt,
                solo: *is_solo,
                primary_attacker_group: prim_group,
                zkill_url: format!("https://zkillboard.com/kill/{}/", km.killmail_id),
            }
        })
        .collect();

    let map_counts = |pairs: Vec<(i64, usize)>| -> Vec<NameCount> {
        pairs
            .into_iter()
            .map(|(id, count)| NameCount {
                name: name_map
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| format!("ID {}", id)),
                count,
            })
            .collect()
    };

    let confidence_tier = if audited_pvp_count >= 20 {
        "HIGH CONFIDENCE"
    } else if audited_pvp_count >= 8 {
        "PROBABLE"
    } else if audited_pvp_count > 0 {
        "LOW SAMPLE"
    } else {
        "UNVERIFIED"
    };

    let limitations = vec![
        format!(
            "Sample audited: latest {} deduplicated PvP killmails out of {} zKillboard records ({} NPC kills excluded).",
            audited_pvp_count, total_zkb_fetched, npc_excluded
        ),
        "Killboards only record posted combat losses — unposted kills, cloaked hunters, and online non-combat pilots are invisible.".to_string(),
        "Estimated engagements group consecutive killmails within 15 minutes; large multi-grid fights may merge or split.".to_string(),
    ];

    let scout_checklist = vec![
        format!("Verify live Local count and D-Scan in {} before committing assets.", sys.system_name),
        "Confirm actual ESS Main/Reserve ISK balance inside the in-game Agency window.".to_string(),
        "Check nearby staging gates, cynos, and Ansiblex/wormhole exits for response paths.".to_string(),
    ];

    Ok(DeepAuditReport {
        audit_scope: "SYSTEM".to_string(),
        compiler_version: 2,
        system_id: sys.system_id,
        system_name: sys.system_name.clone(),
        retrieved_utc: format_utc_datetime(now),
        confidence_tier: confidence_tier.to_string(),
        total_zkb_fetched,
        audited_pvp_count,
        npc_kills_excluded: npc_excluded,
        solo_kills_count: solo_count,
        oldest_km_utc,
        newest_km_utc,
        kills_last_7d,
        kills_older,
        unique_pilots: unique_pilots.len(),
        estimated_engagements,
        engagement_rule: "15-min time-gap cluster".to_string(),
        total_isk_b,
        mean_isk_m,
        median_isk_m,
        top_attacker_groups: map_counts(top_group_ids),
        top_attacker_hulls: map_counts(top_att_hull_ids),
        top_victim_hulls: map_counts(top_vic_hull_ids),
        limitations,
        scout_checklist,
        killmails,
        alliance_kills_count: 0,
        alliance_losses_count: 0,
        hd_core_hulls: Vec::new(),
        qrf_hulls: Vec::new(),
        mainline_hulls: Vec::new(),
        support_logi_hulls: Vec::new(),
        krab_loss_hulls: Vec::new(),
        doctrine_comps: Vec::new(),
        coalition_wings: Vec::new(),
        active_hotspots: Vec::new(),
        cached_from_db: false,
    })
}

fn top_k_ids(map: &HashMap<i64, usize>, k: usize) -> Vec<(i64, usize)> {
    let mut v: Vec<(i64, usize)> = map.iter().map(|(&id, &cnt)| (id, cnt)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v.truncate(k);
    v
}

/// Fetches active public Thera & Turnur wormholes from EVE-Scout v2 API (`GET /v2/public/signatures`).
pub async fn fetch_eve_scout_wormholes(
    origin_system_id: Option<i64>,
    selected_region_name: Option<&str>,
    route_dist_cache: &mut HashMap<(i64, i64), i64>,
) -> Result<Vec<EveScoutWormhole>, String> {
    let client = build_client()?;
    let resp = client
        .get("https://api.eve-scout.com/v2/public/signatures")
        .send()
        .await
        .map_err(|e| format!("EVE-Scout request failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("EVE-Scout returned HTTP {}", resp.status()));
    }
    let arr: Vec<Value> = resp
        .json()
        .await
        .map_err(|e| format!("EVE-Scout JSON error: {}", e))?;

    let mut holes: Vec<EveScoutWormhole> = Vec::new();
    for item in arr {
        // Only keep active wormholes
        let sig_type = item
            .get("signature_type")
            .and_then(|v| v.as_str())
            .unwrap_or("wormhole");
        if !sig_type.eq_ignore_ascii_case("wormhole") {
            continue;
        }
        let completed = item
            .get("completed")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        if !completed {
            continue;
        }

        let in_sys = item
            .get("in_system_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let out_sys = item
            .get("out_system_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let out_sys_id = item
            .get("out_system_id")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let in_sys_id = item
            .get("in_system_id")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);

        // Identify which side is the hub (Thera / Turnur) vs K-space destination
        let (hub_name, k_id, k_name, k_region, k_sec, in_sig, out_sig) =
            if in_sys.eq_ignore_ascii_case("Thera") || in_sys.eq_ignore_ascii_case("Turnur") {
                (
                    in_sys,
                    out_sys_id,
                    out_sys,
                    item.get("out_region_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    item.get("out_system_class")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.parse::<f64>().ok())
                        .or_else(|| item.get("out_system_sec").and_then(|v| v.as_f64()))
                        .unwrap_or(0.0),
                    item.get("in_signature")
                        .and_then(|v| v.as_str())
                        .unwrap_or("—")
                        .to_string(),
                    item.get("out_signature")
                        .and_then(|v| v.as_str())
                        .unwrap_or("—")
                        .to_string(),
                )
            } else {
                (
                    out_sys,
                    in_sys_id,
                    in_sys,
                    item.get("in_region_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    item.get("in_system_sec").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    item.get("out_signature")
                        .and_then(|v| v.as_str())
                        .unwrap_or("—")
                        .to_string(),
                    item.get("in_signature")
                        .and_then(|v| v.as_str())
                        .unwrap_or("—")
                        .to_string(),
                )
            };

        // Skip J-space destinations (only show K-space shortcuts)
        if k_name.is_empty()
            || (k_name.starts_with('J')
                && k_name.len() == 7
                && k_name[1..].chars().all(|c| c.is_ascii_digit()))
        {
            continue;
        }

        let wh_type = item
            .get("wh_type")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        let max_ship_size = item
            .get("max_ship_size")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string();
        let remaining_hours = item
            .get("remaining_hours")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);

        let matches_selected_region = selected_region_name
            .map(|rn| !rn.is_empty() && k_region.eq_ignore_ascii_case(rn))
            .unwrap_or(false);

        let jumps_from_origin = origin_system_id.and_then(|oid| {
            if oid == k_id {
                Some(0)
            } else {
                route_dist_cache.get(&(oid, k_id)).copied()
            }
        });

        holes.push(EveScoutWormhole {
            hub_name,
            kspace_system_id: k_id,
            kspace_system: k_name,
            kspace_region: k_region,
            kspace_sec: (k_sec * 10.0).round() / 10.0,
            in_sig,
            out_sig,
            wh_type,
            max_ship_size,
            remaining_hours: (remaining_hours * 10.0).round() / 10.0,
            jumps_from_origin,
            matches_selected_region,
        });
    }

    // Resolve ESI jump distances from origin for up to 20 K-space exits concurrently
    if let Some(oid) = origin_system_id {
        let to_route: Vec<i64> = holes
            .iter()
            .filter(|h| h.jumps_from_origin.is_none() && h.kspace_system_id > 0 && h.kspace_system_id != oid)
            .take(20)
            .map(|h| h.kspace_system_id)
            .collect();

        if !to_route.is_empty() {
            let mut r_set = JoinSet::new();
            for dest_id in to_route {
                let cl = client.clone();
                r_set.spawn(async move {
                    let url = format!(
                        "https://esi.evetech.net/latest/route/{}/{}/?datasource=tranquility&flag=shortest",
                        oid, dest_id
                    );
                    if let Ok(r) = cl.get(&url).send().await {
                        if r.status().is_success() {
                            if let Ok(hops) = r.json::<Vec<i64>>().await {
                                return Some((dest_id, (hops.len() as i64 - 1).max(0)));
                            }
                        }
                    }
                    None
                });
            }
            while let Some(res) = r_set.join_next().await {
                if let Ok(Some((dest_id, jumps))) = res {
                    route_dist_cache.insert((oid, dest_id), jumps);
                }
            }
        }

        for h in &mut holes {
            if h.kspace_system_id == oid {
                h.jumps_from_origin = Some(0);
            } else if let Some(&j) = route_dist_cache.get(&(oid, h.kspace_system_id)) {
                h.jumps_from_origin = Some(j);
            }
        }
    }

    // Sort: matching target region first, then closest jumps from you
    holes.sort_by(|a, b| {
        b.matches_selected_region
            .cmp(&a.matches_selected_region)
            .then_with(|| {
                a.jumps_from_origin
                    .unwrap_or(999)
                    .cmp(&b.jumps_from_origin.unwrap_or(999))
            })
    });

    Ok(holes)
}

struct ZkillParsedStats {
    matrix_7x24: Vec<Vec<u64>>,
    top_ships: Vec<String>,
    top_ship_counts: Vec<NameCount>,
    ships_destroyed: i64,
    ships_lost: i64,
    danger_ratio: i64,
}

impl ZkillParsedStats {
    fn empty() -> Self {
        Self {
            matrix_7x24: vec![vec![0u64; 24]; 7],
            top_ships: Vec::new(),
            top_ship_counts: Vec::new(),
            ships_destroyed: 0,
            ships_lost: 0,
            danger_ratio: 0,
        }
    }
}

/// Parses zKillboard `/api/stats/...` JSON to preserve the FULL 7×24 (168-cell) weekday/hour matrix
/// (`activity["0".."6"]["0".."23"]`), top ships, and summary counts.
async fn fetch_zkill_matrix_and_meta(client: &Client, url: &str) -> ZkillParsedStats {
    let mut out = ZkillParsedStats::empty();

    let Ok(resp) = client.get(url).send().await else {
        return out;
    };
    if !resp.status().is_success() {
        return out;
    }
    let Ok(val) = resp.json::<Value>().await else {
        return out;
    };

    out.ships_destroyed = val.get("shipsDestroyed").and_then(|v| v.as_i64()).unwrap_or(0);
    out.ships_lost = val.get("shipsLost").and_then(|v| v.as_i64()).unwrap_or(0);
    out.danger_ratio = val.get("dangerRatio").and_then(|v| v.as_i64()).unwrap_or(0);

    if let Some(act_obj) = val.get("activity").and_then(|v| v.as_object()) {
        for (day_key, day_val) in act_obj {
            if let Ok(day_idx) = day_key.parse::<usize>() {
                if day_idx < 7 {
                    if let Some(hour_map) = day_val.as_object() {
                        for (h_key, count_val) in hour_map {
                            if let Ok(h_idx) = h_key.parse::<usize>() {
                                if h_idx < 24 {
                                    if let Some(cnt) = count_val.as_u64() {
                                        out.matrix_7x24[day_idx][h_idx] = cnt;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut unresolved_ship_ids: Vec<(i64, usize)> = Vec::new();
    if let Some(lists) = val.get("topLists").and_then(|v| v.as_array()) {
        for list in lists {
            if list.get("type").and_then(|t| t.as_str()) == Some("shipType") {
                if let Some(vals) = list.get("values").and_then(|v| v.as_array()) {
                    for item in vals.iter().take(12) {
                        let kills = item
                            .get("kills")
                            .and_then(|k| k.as_u64())
                            .unwrap_or(0) as usize;
                        let name_opt = item
                            .get("shipName")
                            .or_else(|| item.get("name"))
                            .and_then(|n| n.as_str());

                        if let Some(name) = name_opt {
                            let low = name.to_lowercase();
                            if low.contains("capsule") || low.contains("shuttle") {
                                continue;
                            }
                            if !out.top_ships.iter().any(|x| x.eq_ignore_ascii_case(name)) {
                                out.top_ships.push(name.to_string());
                                out.top_ship_counts.push(NameCount {
                                    name: name.to_string(),
                                    count: kills,
                                });
                            }
                        } else if let Some(sid) = item
                            .get("shipTypeID")
                            .or_else(|| item.get("id"))
                            .and_then(|v| v.as_i64())
                        {
                            if sid != 670 && sid != 33328 {
                                unresolved_ship_ids.push((sid, kills));
                            }
                        }
                        if out.top_ship_counts.len() >= 8 {
                            break;
                        }
                    }
                }
            }
        }
    }

    if out.top_ship_counts.is_empty() && !unresolved_ship_ids.is_empty() {
        let ids: Vec<i64> = unresolved_ship_ids.iter().map(|(id, _)| *id).collect();
        let nmap = resolve_ids_to_names(client, &ids).await;
        for (sid, kills) in unresolved_ship_ids {
            if let Some(name) = nmap.get(&sid) {
                let low = name.to_lowercase();
                if low.contains("capsule") || low.contains("shuttle") {
                    continue;
                }
                if !out.top_ships.iter().any(|x| x.eq_ignore_ascii_case(name)) {
                    out.top_ships.push(name.clone());
                    out.top_ship_counts.push(NameCount {
                        name: name.clone(),
                        count: kills,
                    });
                }
                if out.top_ship_counts.len() >= 8 {
                    break;
                }
            }
        }
    }

    out
}


// --- Slice 7: Hybrid Wormhole + Stargate Shortcut Router (Nexum + EVE-Scout + EVE Metro) ---

#[derive(Debug, Clone)]
pub struct WormholeStep {
    pub from_system_id: i64,
    pub from_system_name: String,
    pub to_system_id: i64,
    pub to_system_name: String,
    pub source_tool: String,
    pub map_name: String,
    pub sig_in: String,
    pub sig_out: String,
    pub wh_type: String,
    pub max_ship_size: String,
    pub mass_status: String,
    pub is_eol: bool,
}

#[derive(Debug, Clone)]
pub struct KspaceBridge {
    pub entry_id: i64,
    pub entry_name: String,
    pub exit_id: i64,
    pub exit_name: String,
    pub wh_hops: usize,
    pub source_label: String,
    pub priority_rank: u8, // 0 = NEXUM/SIM-NEXUM, 1 = EVE-METRO, 2 = EVE-SCOUT
    pub steps: Vec<WormholeStep>,
}

/// Runs BFS over all active, ship-size-compatible, non-critical/EOL wormhole edges
/// to produce every shortest K-space-to-K-space bridge across Nexum, EVE Metro, and EVE-Scout.
pub fn find_kspace_bridges(
    edges: &[ShortcutEdge],
    fleet_ship_size: &str,
    skip_crit_eol: bool,
) -> Vec<KspaceBridge> {
    let mut adj: HashMap<i64, Vec<WormholeStep>> = HashMap::new();
    let mut kspace_nodes: HashMap<i64, String> = HashMap::new();

    for e in edges {
        if !edge_allowed_for_fleet(e, fleet_ship_size, skip_crit_eol) {
            continue;
        }
        if is_kspace_system_id(e.from_system_id) {
            kspace_nodes
                .entry(e.from_system_id)
                .or_insert_with(|| e.from_system_name.clone());
        }
        if is_kspace_system_id(e.to_system_id) {
            kspace_nodes
                .entry(e.to_system_id)
                .or_insert_with(|| e.to_system_name.clone());
        }

        // Bidirectional traversal through wormholes
        adj.entry(e.from_system_id).or_default().push(WormholeStep {
            from_system_id: e.from_system_id,
            from_system_name: e.from_system_name.clone(),
            to_system_id: e.to_system_id,
            to_system_name: e.to_system_name.clone(),
            source_tool: e.source_tool.clone(),
            map_name: e.map_name.clone(),
            sig_in: e.sig_in.clone(),
            sig_out: e.sig_out.clone(),
            wh_type: e.wh_type.clone(),
            max_ship_size: e.max_ship_size.clone(),
            mass_status: e.mass_status.clone(),
            is_eol: e.is_eol,
        });
        adj.entry(e.to_system_id).or_default().push(WormholeStep {
            from_system_id: e.to_system_id,
            from_system_name: e.to_system_name.clone(),
            to_system_id: e.from_system_id,
            to_system_name: e.from_system_name.clone(),
            source_tool: e.source_tool.clone(),
            map_name: e.map_name.clone(),
            sig_in: e.sig_out.clone(),
            sig_out: e.sig_in.clone(),
            wh_type: e.wh_type.clone(),
            max_ship_size: e.max_ship_size.clone(),
            mass_status: e.mass_status.clone(),
            is_eol: e.is_eol,
        });
    }

    let mut bridges: Vec<KspaceBridge> = Vec::new();
    for (&start_id, start_name) in &kspace_nodes {
        let mut visited: HashSet<i64> = HashSet::new();
        let mut queue: VecDeque<(i64, Vec<WormholeStep>)> = VecDeque::new();
        visited.insert(start_id);
        queue.push_back((start_id, Vec::new()));

        while let Some((curr_id, path)) = queue.pop_front() {
            if path.len() >= 6 {
                continue; // Cap deep chains at 6 wormhole hops
            }
            if let Some(neighbors) = adj.get(&curr_id) {
                for step in neighbors {
                    if !visited.insert(step.to_system_id) {
                        continue;
                    }
                    let mut next_path = path.clone();
                    next_path.push(step.clone());

                    if is_kspace_system_id(step.to_system_id) && step.to_system_id != start_id {
                        let source_label = next_path
                            .first()
                            .map(|s| s.source_tool.clone())
                            .unwrap_or_else(|| "WH".to_string());
                        let priority_rank = match source_label.as_str() {
                            "NEXUM" | "SIM-NEXUM" => 0,
                            "EVE-METRO" => 1,
                            _ => 2,
                        };
                        bridges.push(KspaceBridge {
                            entry_id: start_id,
                            entry_name: start_name.clone(),
                            exit_id: step.to_system_id,
                            exit_name: step.to_system_name.clone(),
                            wh_hops: next_path.len(),
                            source_label,
                            priority_rank,
                            steps: next_path.clone(),
                        });
                    } else {
                        queue.push_back((step.to_system_id, next_path));
                    }
                }
            }
        }
    }

    // Prioritize Nexum/Metro bridges first, then fewer WH hops
    bridges.sort_by(|a, b| {
        a.priority_rank
            .cmp(&b.priority_rank)
            .then_with(|| a.wh_hops.cmp(&b.wh_hops))
    });
    bridges
}

#[derive(Debug, Clone)]
pub struct ChosenHybridShortcut {
    pub gate_hops_in: Vec<i64>,
    pub wh_steps: Vec<WormholeStep>,
    pub gate_hops_out: Vec<i64>,
    pub total_jumps: usize,
    pub summary: String,
}

/// Evaluates all Nexum / EVE-Scout / EVE Metro K-space bridges against the direct stargate count
/// and returns the strictly shortest hybrid path (Origin --gates--> Entry --WH--> Exit --gates--> Dest).
#[allow(clippy::too_many_arguments)]
pub async fn find_best_hybrid_route(
    origin_id: i64,
    dest_id: i64,
    direct_gate_jumps: usize,
    route_flag: &str,
    edges: &[ShortcutEdge],
    fleet_ship_size: &str,
    skip_crit_eol: bool,
    route_dist_cache: &mut HashMap<(i64, i64), i64>,
) -> Option<ChosenHybridShortcut> {
    if direct_gate_jumps <= 2 || edges.is_empty() {
        return None;
    }

    let bridges = find_kspace_bridges(edges, fleet_ship_size, skip_crit_eol);
    if bridges.is_empty() {
        return None;
    }

    // Gather up to 18 prioritized unique K-space touchpoints (Nexum & Metro first, then EVE-Scout)
    let mut touchpoints: Vec<i64> = Vec::new();
    for b in &bridges {
        if !touchpoints.contains(&b.entry_id) {
            touchpoints.push(b.entry_id);
        }
        if !touchpoints.contains(&b.exit_id) {
            touchpoints.push(b.exit_id);
        }
        if touchpoints.len() >= 18 {
            break;
        }
    }

    let client = build_client().ok()?;
    let clean_flag = match route_flag {
        "secure" | "insecure" => route_flag,
        _ => "shortest",
    };

    // Fetch ESI routes origin -> tp and tp -> dest concurrently
    let mut route_in_map: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut route_out_map: HashMap<i64, Vec<i64>> = HashMap::new();

    route_in_map.insert(origin_id, vec![origin_id]);
    route_out_map.insert(dest_id, vec![dest_id]);

    let mut set = JoinSet::new();
    for &tp in &touchpoints {
        if tp != origin_id {
            let cl = client.clone();
            let fl = clean_flag.to_string();
            set.spawn(async move {
                let url = format!(
                    "https://esi.evetech.net/latest/route/{}/{}/?datasource=tranquility&flag={}",
                    origin_id, tp, fl
                );
                if let Ok(r) = cl.get(&url).send().await {
                    if r.status().is_success() {
                        if let Ok(hops) = r.json::<Vec<i64>>().await {
                            return Some((true, tp, hops));
                        }
                    }
                }
                None
            });
        }
        if tp != dest_id {
            let cl = client.clone();
            let fl = clean_flag.to_string();
            set.spawn(async move {
                let url = format!(
                    "https://esi.evetech.net/latest/route/{}/{}/?datasource=tranquility&flag={}",
                    tp, dest_id, fl
                );
                if let Ok(r) = cl.get(&url).send().await {
                    if r.status().is_success() {
                        if let Ok(hops) = r.json::<Vec<i64>>().await {
                            return Some((false, tp, hops));
                        }
                    }
                }
                None
            });
        }
    }

    while let Some(res) = set.join_next().await {
        if let Ok(Some((is_in, tp, hops))) = res {
            let dist = (hops.len() as i64 - 1).max(0);
            if is_in {
                if clean_flag == "shortest" {
                    route_dist_cache.insert((origin_id, tp), dist);
                    route_dist_cache.insert((tp, origin_id), dist);
                }
                route_in_map.insert(tp, hops);
            } else {
                if clean_flag == "shortest" {
                    route_dist_cache.insert((tp, dest_id), dist);
                    route_dist_cache.insert((dest_id, tp), dist);
                }
                route_out_map.insert(tp, hops);
            }
        }
    }

    let mut best: Option<ChosenHybridShortcut> = None;
    for b in &bridges {
        let Some(r_in) = route_in_map.get(&b.entry_id) else {
            continue;
        };
        let Some(r_out) = route_out_map.get(&b.exit_id) else {
            continue;
        };
        let j_in = r_in.len().saturating_sub(1);
        let j_out = r_out.len().saturating_sub(1);
        let total = j_in + b.wh_hops + j_out;

        if total < direct_gate_jumps {
            let is_better = match &best {
                None => true,
                Some(prev) => total < prev.total_jumps,
            };
            if is_better {
                let summary = format!(
                    "{} shortcut: {} → {} ({} WH hop{}, saves {} jumps vs {} gates)",
                    b.source_label,
                    b.entry_name,
                    b.exit_name,
                    b.wh_hops,
                    if b.wh_hops == 1 { "" } else { "s" },
                    direct_gate_jumps - total,
                    direct_gate_jumps
                );
                best = Some(ChosenHybridShortcut {
                    gate_hops_in: r_in.clone(),
                    wh_steps: b.steps.clone(),
                    gate_hops_out: r_out.clone(),
                    total_jumps: total,
                    summary,
                });
            }
        }
    }

    best
}


// --- Slice 8: Recorded Hubs & Physics-Based Response Time (ETA) Engine ---

pub fn is_hostile_response_hub(h: &RecordedHub) -> bool {
    let t = h.hub_type.trim().to_lowercase();
    !t.contains("trade") && !t.contains("transit") && !t.contains("friendly")
}

pub fn light_years_between_hub_and_sys(h: &RecordedHub, sys: &CachedSystem) -> Option<f64> {
    if !h.has_coords || !sys.has_coords {
        return None;
    }
    if h.system_id == sys.system_id && h.system_id > 0 {
        return Some(0.0);
    }
    let dx = h.pos_x - sys.pos_x;
    let dy = h.pos_y - sys.pos_y;
    let dz = h.pos_z - sys.pos_z;
    let dist_m = (dx * dx + dy * dy + dz * dz).sqrt();
    let ly = dist_m / METERS_PER_LY;
    Some((ly * 100.0).round() / 100.0)
}

pub fn hub_is_candidate_for_system(
    h: &RecordedHub,
    sys: &CachedSystem,
    sov_alliance_name: &str,
) -> bool {
    if !is_hostile_response_hub(h) {
        return false;
    }
    // 1. Same region
    if !h.region_name.is_empty() && h.region_name.eq_ignore_ascii_case(&sys.region_name) {
        return true;
    }
    // 2. Owner matches Sov Alliance name (substring case-insensitive)
    if !h.alliance_owner.is_empty() && !sov_alliance_name.is_empty() {
        let ho = h.alliance_owner.to_lowercase();
        let sn = sov_alliance_name.to_lowercase();
        if sn.contains(&ho) || ho.contains(&sn) {
            return true;
        }
    }
    // 3. Within 16 LY in 3D space (cross-region umbrellas / neighboring staging!)
    if let Some(ly) = light_years_between_hub_and_sys(h, sys) {
        if ly <= 16.0 {
            return true;
        }
    }
    false
}

fn build_hub_estimate(
    h: &RecordedHub,
    sys: &CachedSystem,
    tz_status: &str,
    gate_jumps: Option<i64>,
) -> HubResponseEstimate {
    let ly_dist = light_years_between_hub_and_sys(h, sys);
    let in_umbrella = match (ly_dist, h.max_jump_ly >= 5.0) {
        (Some(ly), true) if sys.security_status < 0.45 => ly <= h.max_jump_ly,
        _ => false,
    };

    let umbrella_label = if in_umbrella {
        if h.max_jump_ly <= 6.2 {
            format!("IN {:.0} LY SUPER/TITAN BRIDGE RANGE", h.max_jump_ly)
        } else if h.max_jump_ly <= 7.5 {
            format!("IN {:.0} LY CAP/DREAD/FAX BRIDGE RANGE", h.max_jump_ly)
        } else if h.max_jump_ly <= 8.5 {
            format!("IN {:.0} LY BLOPS/LANCER RANGE", h.max_jump_ly)
        } else {
            format!("IN {:.0} LY JUMP RANGE", h.max_jump_ly)
        }
    } else if let Some(ly) = ly_dist {
        if h.max_jump_ly >= 5.0 {
            format!("{:.1} LY (Outside {:.0} LY bridge)", ly, h.max_jump_ly)
        } else {
            format!("{:.1} LY", ly)
        }
    } else {
        String::new()
    };

    // Timezone form-up buffers (minutes)
    let (qrf_buf_min, qrf_buf_max, flt_buf_min, flt_buf_max) = match tz_status {
        "PEAK TIME" => (1i64, 3i64, 6i64, 10i64),
        "OFF-TIMEZONE" => (5i64, 10i64, 10i64, 18i64),
        _ => (3i64, 6i64, 8i64, 14i64),
    };

    let j = gate_jumps.unwrap_or(12).max(0) as f64;
    let mut qrf_min = (j * 0.60).round() as i64 + qrf_buf_min;
    let mut qrf_max = (j * 0.85).ceil() as i64 + qrf_buf_max;
    let fleet_min = (j * 0.95).round() as i64 + flt_buf_min;
    let fleet_max = (j * 1.25).ceil() as i64 + flt_buf_max;

    if in_umbrella {
        qrf_min = 1;
        qrf_max = 2;
    } else if gate_jumps == Some(0) {
        qrf_min = 1;
        qrf_max = 2;
    }

    let (summary_pill, risk_level) = if in_umbrella {
        (
            format!(
                "⚡ 1–2m ({:.1} LY BRIDGE RANGE)",
                ly_dist.unwrap_or(0.0)
            ),
            "CRITICAL".to_string(),
        )
    } else if let Some(gj) = gate_jumps {
        let risk = if gj <= 2 || qrf_min <= 3 {
            "CRITICAL"
        } else if qrf_min <= 6 {
            "HIGH"
        } else if qrf_min <= 11 {
            "MED"
        } else {
            "LOW"
        };
        (format!("~{}–{}m ({}j)", qrf_min, qrf_max, gj), risk.to_string())
    } else {
        ("Unrouted".to_string(), "LOW".to_string())
    };

    let mut caveats: Vec<String> = Vec::new();
    if h.has_ansiblex && !in_umbrella {
        caveats.push("Ansiblex logged — subcap travel may be ~40–60% faster".to_string());
    } else if !in_umbrella && gate_jumps.unwrap_or(0) >= 3 {
        caveats.push("Gates only — unmapped Ansiblex can shorten travel".to_string());
    }
    if h.confidence.eq_ignore_ascii_case("OUTDATED") {
        caveats.push("Staging marked OUTDATED — re-verify".to_string());
    }

    HubResponseEstimate {
        hub_system_name: h.system_name.clone(),
        hub_system_id: h.system_id,
        alliance_owner: h.alliance_owner.clone(),
        hub_type: h.hub_type.clone(),
        confidence: h.confidence.clone(),
        verified_utc: h.verified_utc.clone(),
        has_ansiblex: h.has_ansiblex,
        max_jump_ly: h.max_jump_ly,
        gate_jumps,
        ly_dist,
        in_umbrella,
        umbrella_label,
        qrf_eta_min: qrf_min,
        qrf_eta_max: qrf_max,
        fleet_eta_min: fleet_min,
        fleet_eta_max: fleet_max,
        summary_pill,
        risk_level,
        caveat: caveats.join(" • "),
    }
}

pub fn compute_hub_responses_sync(
    sys: &CachedSystem,
    sov_alliance_name: &str,
    tz_status: &str,
    recorded_hubs: &[RecordedHub],
    route_dist_cache: &HashMap<(i64, i64), i64>,
) -> Vec<HubResponseEstimate> {
    let mut ests: Vec<HubResponseEstimate> = Vec::new();
    for h in recorded_hubs {
        if !hub_is_candidate_for_system(h, sys, sov_alliance_name) {
            continue;
        }
        let gj = if h.system_id == sys.system_id && h.system_id > 0 {
            Some(0)
        } else if h.system_id > 0 {
            route_dist_cache.get(&(h.system_id, sys.system_id)).copied()
        } else {
            None
        };
        if gj.is_none() && light_years_between_hub_and_sys(h, sys).is_none() {
            continue;
        }
        // Only keep hubs within 18 gates OR within umbrella/10 LY
        let close_enough = gj.map(|d| d <= 18).unwrap_or(false)
            || light_years_between_hub_and_sys(h, sys)
                .map(|ly| ly <= h.max_jump_ly.max(10.0))
                .unwrap_or(false);
        if !close_enough {
            continue;
        }
        ests.push(build_hub_estimate(h, sys, tz_status, gj));
    }

    ests.sort_by(|a, b| {
        b.in_umbrella
            .cmp(&a.in_umbrella)
            .then_with(|| a.qrf_eta_min.cmp(&b.qrf_eta_min))
            .then_with(|| a.gate_jumps.unwrap_or(99).cmp(&b.gate_jumps.unwrap_or(99)))
    });
    ests.truncate(3);
    ests
}

pub async fn compute_hub_responses_async(
    client: &Client,
    sys: &CachedSystem,
    sov_alliance_name: &str,
    tz_status: &str,
    recorded_hubs: &[RecordedHub],
    route_dist_cache: &mut HashMap<(i64, i64), i64>,
) -> Vec<HubResponseEstimate> {
    let candidates: Vec<&RecordedHub> = recorded_hubs
        .iter()
        .filter(|h| h.system_id > 0 && hub_is_candidate_for_system(h, sys, sov_alliance_name))
        .take(8)
        .collect();

    let mut to_fetch: Vec<i64> = Vec::new();
    for h in &candidates {
        if h.system_id != sys.system_id && !route_dist_cache.contains_key(&(h.system_id, sys.system_id)) {
            to_fetch.push(h.system_id);
        }
    }

    if !to_fetch.is_empty() {
        let mut set = JoinSet::new();
        let target_id = sys.system_id;
        for hid in to_fetch {
            let cl = client.clone();
            set.spawn(async move {
                let url = format!(
                    "https://esi.evetech.net/latest/route/{}/{}/?datasource=tranquility&flag=shortest",
                    hid, target_id
                );
                if let Ok(r) = cl.get(&url).send().await {
                    if r.status().is_success() {
                        if let Ok(hops) = r.json::<Vec<i64>>().await {
                            return Some((hid, (hops.len() as i64 - 1).max(0)));
                        }
                    }
                }
                None
            });
        }
        while let Some(res) = set.join_next().await {
            if let Ok(Some((hid, dist))) = res {
                route_dist_cache.insert((hid, sys.system_id), dist);
                route_dist_cache.insert((sys.system_id, hid), dist);
            }
        }
    }

    compute_hub_responses_sync(sys, sov_alliance_name, tz_status, recorded_hubs, route_dist_cache)
}

/// Checks if a route hop brushes dangerously close to any recorded hostile staging or capital umbrella.
pub fn route_hop_hub_warning(
    sys: &CachedSystem,
    recorded_hubs: &[RecordedHub],
    route_dist_cache: &HashMap<(i64, i64), i64>,
) -> String {
    let mut best_warn = String::new();
    for h in recorded_hubs {
        if !is_hostile_response_hub(h) || h.system_id <= 0 {
            continue;
        }
        if h.system_id == sys.system_id {
            return format!(
                "🚨 HOSTILE HUB: {} ({})",
                if h.alliance_owner.is_empty() {
                    h.hub_type.as_str()
                } else {
                    h.alliance_owner.as_str()
                },
                h.hub_type
            );
        }
        if let Some(ly) = light_years_between_hub_and_sys(h, sys) {
            if h.max_jump_ly >= 5.0 && sys.security_status < 0.45 && ly <= h.max_jump_ly {
                return format!(
                    "⚡ {:.1} LY from {} ({:.0} LY Bridge Range)",
                    ly, h.system_name, h.max_jump_ly
                );
            }
        }
        if let Some(&gj) = route_dist_cache.get(&(h.system_id, sys.system_id)) {
            if gj <= 2 && best_warn.is_empty() {
                best_warn = format!(
                    "⚠ {}j from {} ({})",
                    gj,
                    h.system_name,
                    if h.alliance_owner.is_empty() {
                        h.hub_type.as_str()
                    } else {
                        h.alliance_owner.as_str()
                    }
                );
            }
        }
    }
    best_warn
}


// --- Region & All Sov Alliances 7-Day Ship Meta + Alliance-Only Deep Audit ---

/// Fetches 7-day most commonly flown ships from zKillboard for the selected region
/// AND for every player sov-holding alliance inside that region (with 30-min in-memory cache).
#[allow(clippy::too_many_arguments)]
pub async fn fetch_region_ship_meta(
    region_id: i64,
    region_name: &str,
    systems: &[CachedSystem],
    activity: &UniverseActivityCache,
    blue_pool: &BlueStandingsPool,
    force_refresh: bool,
    alliance_name_cache: &mut HashMap<i64, String>,
    zkill_ship_cache: &mut HashMap<(String, i64), (i64, i64, Vec<NameCount>)>,
) -> Result<RegionShipMetaReport, String> {
    let client = build_client()?;
    let now = now_epoch();
    let ttl_secs = 1800i64; // 30 minutes

    // 1. Tally all player sov-holding alliances in this region
    let mut sov_counts: HashMap<i64, usize> = HashMap::new();
    for s in systems {
        if let Some(&aid) = activity.sov_alliance.get(&s.system_id) {
            if aid > 0 {
                *sov_counts.entry(aid).or_insert(0) += 1;
            }
        }
    }

    let mut alliance_entries: Vec<(i64, usize)> = sov_counts.into_iter().collect();
    alliance_entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    // Resolve any missing alliance names via bulk ESI
    let missing_names: Vec<i64> = alliance_entries
        .iter()
        .map(|(aid, _)| *aid)
        .filter(|aid| !alliance_name_cache.contains_key(aid))
        .collect();
    if !missing_names.is_empty() {
        let resolved = resolve_ids_to_names(&client, &missing_names).await;
        for (id, name) in resolved {
            alliance_name_cache.insert(id, name);
        }
    }

    // 2. Fetch Region 7d top ships (cached 30m)
    let reg_key = ("region".to_string(), region_id);
    let region_top_ships_7d = if !force_refresh {
        if let Some((ep, _, ships)) = zkill_ship_cache.get(&reg_key) {
            if now - *ep < ttl_secs {
                ships.clone()
            } else {
                let url = format!("https://zkillboard.com/api/stats/regionID/{}/", region_id);
                let stats = fetch_zkill_matrix_and_meta(&client, &url).await;
                zkill_ship_cache.insert(reg_key, (now, stats.danger_ratio, stats.top_ship_counts.clone()));
                stats.top_ship_counts
            }
        } else {
            let url = format!("https://zkillboard.com/api/stats/regionID/{}/", region_id);
            let stats = fetch_zkill_matrix_and_meta(&client, &url).await;
            zkill_ship_cache.insert(reg_key, (now, stats.danger_ratio, stats.top_ship_counts.clone()));
            stats.top_ship_counts
        }
    } else {
        let url = format!("https://zkillboard.com/api/stats/regionID/{}/", region_id);
        let stats = fetch_zkill_matrix_and_meta(&client, &url).await;
        zkill_ship_cache.insert(reg_key, (now, stats.danger_ratio, stats.top_ship_counts.clone()));
        stats.top_ship_counts
    };

    // 3. Fetch 7d top ships for ALL sov-holding alliances in the region (polite batches of 3)
    let to_fetch_alliances: Vec<i64> = alliance_entries
        .iter()
        .map(|(aid, _)| *aid)
        .filter(|aid| {
            if force_refresh {
                return true;
            }
            match zkill_ship_cache.get(&("alliance".to_string(), *aid)) {
                Some((ep, _, _)) => now - *ep >= ttl_secs,
                None => true,
            }
        })
        .collect();

    for (batch_idx, chunk) in to_fetch_alliances.chunks(3).enumerate() {
        if batch_idx > 0 {
            tokio::time::sleep(Duration::from_millis(160)).await;
        }
        let mut set = JoinSet::new();
        for &aid in chunk {
            let cl = client.clone();
            set.spawn(async move {
                let url = format!("https://zkillboard.com/api/stats/allianceID/{}/", aid);
                let stats = fetch_zkill_matrix_and_meta(&cl, &url).await;
                (aid, stats.danger_ratio, stats.top_ship_counts)
            });
        }
        while let Some(res) = set.join_next().await {
            if let Ok((aid, danger, ships)) = res {
                zkill_ship_cache.insert(("alliance".to_string(), aid), (now, danger, ships));
            }
        }
    }

    let mut alliances: Vec<AllianceShipMeta> = Vec::with_capacity(alliance_entries.len());
    for (aid, sov_cnt) in alliance_entries {
        let name = alliance_name_cache
            .get(&aid)
            .cloned()
            .unwrap_or_else(|| format!("Alliance {}", aid));
        let (danger_ratio, top_ships_7d) = zkill_ship_cache
            .get(&("alliance".to_string(), aid))
            .map(|(_, dr, ships)| (*dr, ships.clone()))
            .unwrap_or((0, Vec::new()));

        alliances.push(AllianceShipMeta {
            alliance_id: aid,
            alliance_name: name,
            sov_system_count: sov_cnt,
            is_blue: blue_pool.alliance_ids.contains(&aid),
            danger_ratio,
            top_ships_7d,
        });
    }

    Ok(RegionShipMetaReport {
        region_id,
        region_name: region_name.to_string(),
        retrieved_utc: format_utc_datetime(now),
        region_top_ships_7d,
        alliances,
    })
}

/// Resolves an alliance name or numeric ID to `(alliance_id, alliance_name, ticker)`.
pub async fn resolve_alliance_identity(alliance_query: &str) -> Result<(i64, String, String), String> {
    let clean = alliance_query.trim();
    if clean.is_empty() {
        return Err("Enter an alliance name or ID to compile doctrines.".to_string());
    }
    let client = build_client()?;
    let alliance_id: i64 = if let Ok(id) = clean.parse::<i64>() {
        id
    } else {
        let resp = client
            .post("https://esi.evetech.net/latest/universe/ids/?datasource=tranquility")
            .json(&vec![clean.to_string()])
            .send()
            .await
            .map_err(|e| format!("ESI alliance lookup failed: {}", e))?;
        if !resp.status().is_success() {
            return Err(format!("ESI /universe/ids/ returned {}", resp.status()));
        }
        let parsed: EsiIdsResp = resp.json().await.map_err(|e| e.to_string())?;
        parsed
            .alliances
            .and_then(|v| v.into_iter().next())
            .map(|a| a.id)
            .ok_or_else(|| format!("Alliance '{}' not found in EVE Online.", clean))?
    };

    let info_url = format!(
        "https://esi.evetech.net/latest/alliances/{}/?datasource=tranquility",
        alliance_id
    );
    let (alliance_name, ticker) = match client.get(&info_url).send().await {
        Ok(r) if r.status().is_success() => match r.json::<EsiAlliancePublic>().await {
            Ok(p) => (p.name, p.ticker),
            Err(_) => (format!("Alliance {}", alliance_id), String::new()),
        },
        _ => (format!("Alliance {}", alliance_id), String::new()),
    };

    Ok((alliance_id, alliance_name, ticker))
}

fn is_non_combat_hull_id(ship_id: i64) -> bool {
    // Capsules (670, 33328) and rookie corvettes/shuttles
    matches!(
        ship_id,
        670 | 33328 | 672 | 11129 | 11132 | 11134 | 21097 | 27299 | 29266 | 30842
    )
}

fn is_non_combat_hull_name(name: &str) -> bool {
    let low = name.to_lowercase();
    let skip_contains = [
        "capsule", "shuttle", "corvette", "mobile ", "orbital ", "customs office",
        "ansiblex", "mercenary den", "skyhook", "metenox", "astrahus", "fortizar",
        "keepstar", "raitaru", "azbel", "sotiyo", "athanor", "tatara", "control tower",
        "fighter", "cyno beacon", "cyno jammer", "jump gate", "infrastructure hub",
        "territorial claim", "sovereignty", "moon drill", "warp disruption probe",
        "velator", "ibis", "impairor", "reaper", "apotheosis",
    ];
    skip_contains.iter().any(|k| low.contains(k))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HullDoctrineRole {
    CoreDps,
    Capital,
    Logi,
    TackleSupport,
    KrabIndy,
}

/// Classifies an EVE hull name so mainline/HD DPS ships (HACs, T3Cs, BCs, BSs, Capitals)
/// are separated cleanly from tackle/interdictor/scout noise and logistics wings.
fn classify_hull_role(name: &str) -> HullDoctrineRole {
    let n = name.trim().to_lowercase();

    // 1. Combat Capitals (Dreads, Lancers, Carriers, Supercarriers, Titans)
    const CAPITALS: &[&str] = &[
        "revelation", "revelation navy issue", "phoenix", "phoenix navy issue",
        "moros", "moros navy issue", "naglfar", "naglfar fleet issue",
        "zirnitra", "bane", "karura", "hubris", "valravn", "vehement",
        "chemosh", "caiman", "dagon",
        "archon", "chimera", "thanatos", "nidhoggur",
        "aeon", "wyvern", "nyx", "hel", "revenant", "vendetta",
        "avatar", "leviathan", "erebus", "ragnarok", "vanquisher", "molok", "komodo", "azariel",
    ];
    if CAPITALS.iter().any(|&c| c == n) {
        return HullDoctrineRole::Capital;
    }

    // 2. Logistics (Subcap Logi Cruisers/Frigs + Force Auxiliaries)
    const LOGI: &[&str] = &[
        "basilisk", "scimitar", "guardian", "oneiros",
        "osprey", "scythe", "augoror", "exequror",
        "rodiva", "zarmazd", "kirin", "scalpel", "deacon", "thalia",
        "bantam", "burst", "inquisitor", "navitas",
        "apostle", "minokawa", "lif", "ninazu", "loggerhead", "rabisu", "etana",
    ];
    if LOGI.iter().any(|&c| c == n) {
        return HullDoctrineRole::Logi;
    }

    // 3. Tackle, Interceptors, Dictors, HICs, Recons, Command Destroyers, Bombers, EWAR, Scouts, Monitor
    const TACKLE_SUPPORT: &[&str] = &[
        // Interceptors
        "stiletto", "malediction", "ares", "crow", "claw", "taranis", "crusader", "raptor",
        // Interdictors & HICs
        "sabre", "eris", "flycatcher", "heretic", "onyx", "broadsword", "phobos", "devoter",
        // Command Destroyers & T3Ds
        "bifrost", "pontifex", "stork", "magus", "draugur",
        "jackdaw", "hecate", "confessor", "svipul",
        // Recons & EWAR
        "huginn", "rapier", "lachesis", "arazu", "falcon", "rook", "curse", "pilgrim",
        "hyena", "keres", "kitsune", "sentinel", "maulus", "maulus navy issue",
        "crucifier", "crucifier navy issue", "griffin", "griffin navy issue",
        "vigil", "vigil fleet issue", "blackbird", "celestis", "arbitrator", "bellicose",
        // Covert Ops, Bombers & FC ship
        "cheetah", "buzzard", "helios", "anathema", "pacifier", "astero",
        "manticore", "nemesis", "purifier", "hound", "monitor",
        // Assault Frigs & T1/Navy Frigs & T1/Navy Destroyers (frequently whore on every KM)
        "retribution", "vengeance", "harpy", "hawk", "ishkur", "enyo", "jaguar", "wolf", "nergal",
        "atron", "slasher", "condor", "executioner", "tristan", "incursus", "rifter", "merlin",
        "punisher", "tormentor", "kestrel", "breacher", "probe", "heron", "imicus", "magnate",
        "probe fleet issue", "heron navy issue", "imicus navy issue", "magnate navy issue",
        "federation navy comet", "imperial navy slicer", "republic fleet firetail",
        "caldari navy hookbill", "worm", "garmur", "dramiel", "daredevil", "succubus", "cruor",
        "thrasher", "catalyst", "coercer", "cormorant", "algos", "dragoon", "corax", "talwar",
        "thrasher fleet issue", "catalyst navy issue", "coercer navy issue", "cormorant navy issue",
        "kikimora", "mekubal", "mamba", "sunesis",
    ];
    if TACKLE_SUPPORT.iter().any(|&c| c == n) {
        return HullDoctrineRole::TackleSupport;
    }

    // 4. Krabbing / Mining / Hauling Hulls (still shown in Losses / Krabs, excluded from leading Fleet Doctrine titles)
    const KRAB_INDY: &[&str] = &[
        "ishtar", "gila", "vexor", "vexor navy issue", "myrmidon", "myrmidon navy issue",
        "praxis", "rattlesnake", "dominix", "dominix navy issue", "stormbringer", "thunderchild",
        "rorqual", "orca", "porpoise", "hulk", "mackinaw", "skiff", "covetor", "retriever",
        "procurer", "venture", "prospect", "endurance", "epithal", "nereus", "badger", "tayra",
        "bestower", "sigil", "wreathe", "hoarder", "mammoth", "iteron mark v", "kryos", "miasmos",
        "prowler", "prorator", "crane", "viator", "mastodon", "impel", "bustard", "occator",
        "charon", "obelisk", "fenrir", "providence", "rhea", "anshar", "nomad", "ark",
        "bowhead", "avalanche", "squall", "deluge", "torrent", "noctis", "paladin", "vargur",
        "golem", "kronos",
    ];
    // Note: Marauders (Paladin/Vargur/Golem/Kronos) are frequently used in BOTH krabbing AND Home Defense QRF!
    // Keep Marauders as CoreDps on kills so HD Marauder drops show up, while pure PVE/Indy hulls stay KrabIndy.
    if matches!(n.as_str(), "paladin" | "vargur" | "golem" | "kronos") {
        return HullDoctrineRole::CoreDps;
    }
    if KRAB_INDY.iter().any(|&c| c == n) {
        return HullDoctrineRole::KrabIndy;
    }

    // 5. Everything else (HACs: Cerberus/Muninn/Eagle/Zealot/Sacrilege/Deimos/Vagabond,
    //    T3Cs: Legion/Tengu/Loki/Proteus, BCs: Ferox/Drake Navy Issue/Hurricane/Cyclone/Harbinger/Brutix/Drekavac,
    //    BSs: Nightmare/Maelstrom/Barghest/Machariel/Tempest/Typhoon/Raven/Megathron/Apocalypse/Rokh/Abaddon/Bhaalgorn/Leshak,
    //    Command Ships, Navy Cruisers, Pirate Cruisers) -> Core Doctrine DPS
    HullDoctrineRole::CoreDps
}

/// Spreads `target_count` picks evenly across a time-ordered killmail candidate list,
/// selecting the highest-value killmail inside each stride bucket so mega-bloc audits
/// span days/weeks of distinct battles instead of one recent brawl.
fn spread_sample_killmails(
    candidates: &[(i64, String, f64, bool)],
    target_count: usize,
) -> Vec<(i64, String, f64, bool)> {
    if candidates.len() <= target_count || target_count == 0 {
        return candidates.to_vec();
    }
    let mut sorted = candidates.to_vec();
    sorted.sort_by(|a, b| b.0.cmp(&a.0)); // newest killmail_id first

    let n = sorted.len();
    let mut picked = Vec::with_capacity(target_count);
    for i in 0..target_count {
        let start = (i * n) / target_count;
        let end = (((i + 1) * n) / target_count).max(start + 1).min(n);
        let best = sorted[start..end]
            .iter()
            .max_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap();
        picked.push(best.clone());
    }
    picked
}

/// On-Demand **Full Alliance Doctrine, Home Defense & Coalition Wing Compiler (v2)**:
/// - Paginates up to 5 pages of zKillboard `/kills/` (up to 1,000 kills) + 1 page of `/losses/` (up to 200 losses)
/// - Spread-samples ~120 non-solo PvP kills across the full multi-day/week span + ~25 high-value losses
/// - Resolves all hull, alliance, and system names in bulk BEFORE clustering
/// - Separates **Core DPS / Capitals** from **Tackle / Support / Logi** so interceptors/dictors never hijack doctrine names
/// - Cross-references ESI `sov_alliance_map` to tag **Home Defense (HD)** vs away deployments
/// - Extracts **Coalition / Allied Support Wings** fighting alongside the alliance on the same grids
pub async fn run_alliance_deep_audit_with_progress<F>(
    alliance_id: i64,
    alliance_name: &str,
    ticker: &str,
    sov_alliance_map: &HashMap<i64, i64>,
    mut on_progress: F,
) -> Result<DeepAuditReport, String>
where
    F: FnMut(usize, usize),
{
    let client = build_client()?;
    let now = now_epoch();

    let display_title = if ticker.is_empty() {
        alliance_name.to_string()
    } else {
        format!("{} [{}]", alliance_name, ticker)
    };

    // 1. Multi-page zKillboard fetch: up to 5 pages of /kills/ + 1 page of /losses/
    let mut seen_ids: HashSet<i64> = HashSet::new();
    let mut kill_candidates: Vec<(i64, String, f64, bool)> = Vec::new();
    let mut loss_candidates: Vec<(i64, String, f64, bool)> = Vec::new();
    let mut npc_excluded = 0usize;
    let mut solo_count = 0usize;

    for page in 1..=5usize {
        if page > 1 {
            tokio::time::sleep(Duration::from_millis(220)).await;
        }
        let url = if page == 1 {
            format!("https://zkillboard.com/api/allianceID/{}/kills/", alliance_id)
        } else {
            format!(
                "https://zkillboard.com/api/allianceID/{}/kills/page/{}/",
                alliance_id, page
            )
        };
        let resp = match client.get(&url).send().await {
            Ok(r) => r,
            Err(e) => {
                if page == 1 {
                    return Err(format!("zKillboard alliance kills request failed: {}", e));
                }
                break;
            }
        };
        if !resp.status().is_success() {
            if page == 1 {
                return Err(format!("zKillboard returned HTTP {}", resp.status()));
            }
            break;
        }
        let entries: Vec<ZkbKillEntry> = match resp.json().await {
            Ok(v) => v,
            Err(_) => break,
        };
        let raw_len = entries.len();
        for entry in entries {
            if !seen_ids.insert(entry.killmail_id) {
                continue;
            }
            if let Some(meta) = entry.zkb {
                if meta.npc.unwrap_or(false) {
                    npc_excluded += 1;
                    continue;
                }
                let is_solo = meta.solo.unwrap_or(false);
                if is_solo {
                    solo_count += 1;
                    continue; // Exclude solo ganks from fleet/QRF doctrine compilation
                }
                if let Some(hash) = meta.hash {
                    if !hash.is_empty() {
                        kill_candidates.push((
                            entry.killmail_id,
                            hash,
                            meta.total_value.unwrap_or(0.0),
                            false,
                        ));
                    }
                }
            }
        }
        if raw_len < 190 {
            break; // Reached end of alliance kill history
        }
    }

    // Fetch page 1 of alliance /losses/ for Common Losses / Krabbing Targets
    tokio::time::sleep(Duration::from_millis(180)).await;
    let loss_url = format!("https://zkillboard.com/api/allianceID/{}/losses/", alliance_id);
    if let Ok(r) = client.get(&loss_url).send().await {
        if r.status().is_success() {
            if let Ok(entries) = r.json::<Vec<ZkbKillEntry>>().await {
                for entry in entries {
                    if !seen_ids.insert(entry.killmail_id) {
                        continue;
                    }
                    if let Some(meta) = entry.zkb {
                        if meta.npc.unwrap_or(false) {
                            npc_excluded += 1;
                            continue;
                        }
                        if let Some(hash) = meta.hash {
                            if !hash.is_empty() {
                                loss_candidates.push((
                                    entry.killmail_id,
                                    hash,
                                    meta.total_value.unwrap_or(0.0),
                                    meta.solo.unwrap_or(false),
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    let total_zkb_fetched = seen_ids.len();

    // 2. Spread-sample 120 fleet kills across the full multi-page span + 25 losses
    let sampled_kills = spread_sample_killmails(&kill_candidates, 120);
    let sampled_losses = spread_sample_killmails(&loss_candidates, 25);

    let mut to_audit: Vec<(i64, String, f64, bool)> =
        Vec::with_capacity(sampled_kills.len() + sampled_losses.len());
    to_audit.extend(sampled_kills);
    to_audit.extend(sampled_losses);

    let total_target = to_audit.len();
    on_progress(0, total_target);

    // 3. Fetch full ESI killmail bodies in polite batches of 6
    let mut audited_rows: Vec<(EsiKillmailFull, f64, i64, bool)> = Vec::with_capacity(total_target);
    let mut completed = 0usize;

    for (batch_idx, chunk) in to_audit.chunks(6).enumerate() {
        if batch_idx > 0 {
            tokio::time::sleep(Duration::from_millis(90)).await;
        }
        let mut set = JoinSet::new();
        for (km_id, hash, val_isk, is_solo) in chunk {
            let cl = client.clone();
            let km_id = *km_id;
            let hash = hash.clone();
            let val_isk = *val_isk;
            let is_solo = *is_solo;
            set.spawn(async move {
                let url = format!(
                    "https://esi.evetech.net/latest/killmails/{}/{}/?datasource=tranquility",
                    km_id, hash
                );
                for attempt in 0..2 {
                    if let Ok(r) = cl.get(&url).send().await {
                        if r.status().is_success() {
                            if let Ok(km) = r.json::<EsiKillmailFull>().await {
                                let ep = parse_iso_utc_to_epoch(&km.killmail_time).unwrap_or(0);
                                return Some((km, val_isk, ep, is_solo));
                            }
                            return None;
                        } else if r.status().as_u16() == 429 && attempt == 0 {
                            let wait = r
                                .headers()
                                .get("retry-after")
                                .and_then(|v| v.to_str().ok())
                                .and_then(|s| s.parse::<u64>().ok())
                                .unwrap_or(2)
                                .clamp(1, 8);
                            tokio::time::sleep(Duration::from_secs(wait)).await;
                            continue;
                        }
                    }
                    break;
                }
                None
            });
        }
        while let Some(res) = set.join_next().await {
            if let Ok(Some(item)) = res {
                audited_rows.push(item);
            }
        }
        completed = (completed + chunk.len()).min(total_target);
        on_progress(completed, total_target);
    }

    audited_rows.sort_by(|a, b| b.2.cmp(&a.2));

    // 4. Bulk-resolve ALL ship_type_ids, solar_system_ids, and alliance/corp IDs BEFORE clustering
    //    so we can accurately classify Core DPS vs Tackle/Logi/Capital/Krab by hull name!
    let mut resolve_ids: HashSet<i64> = HashSet::new();
    for (km, _, _, _) in &audited_rows {
        if let Some(sys_id) = km.solar_system_id {
            if sys_id >= 30_000_000 {
                resolve_ids.insert(sys_id);
            }
        }
        if let Some(v) = &km.victim {
            if let Some(sid) = v.ship_type_id {
                resolve_ids.insert(sid);
            }
            if let Some(aid) = v.alliance_id {
                resolve_ids.insert(aid);
            } else if let Some(cid) = v.corporation_id {
                resolve_ids.insert(cid);
            }
        }
        if let Some(atts) = &km.attackers {
            for a in atts {
                if let Some(sid) = a.ship_type_id {
                    resolve_ids.insert(sid);
                }
                if let Some(aid) = a.alliance_id {
                    resolve_ids.insert(aid);
                } else if let Some(cid) = a.corporation_id {
                    resolve_ids.insert(cid);
                }
            }
        }
    }
    let ids_vec: Vec<i64> = resolve_ids.into_iter().collect();
    let name_map = resolve_ids_to_names(&client, &ids_vec).await;

    let ship_role = |sid: i64| -> Option<HullDoctrineRole> {
        if is_non_combat_hull_id(sid) {
            return None;
        }
        let nm = name_map.get(&sid).map(|s| s.as_str()).unwrap_or("");
        if nm.is_empty() || is_non_combat_hull_name(nm) {
            return None;
        }
        Some(classify_hull_role(nm))
    };

    let audited_pvp_count = audited_rows.len();
    let newest_km_utc = audited_rows
        .first()
        .map(|r| format_utc_datetime(r.2))
        .unwrap_or_else(|| "None".to_string());
    let oldest_km_utc = audited_rows
        .last()
        .map(|r| format_utc_datetime(r.2))
        .unwrap_or_else(|| "None".to_string());

    let seven_days_ago = now - (7 * 86400);
    let mut kills_last_7d = 0usize;
    let mut kills_older = 0usize;
    let mut alliance_kills = 0usize;
    let mut alliance_losses = 0usize;
    let mut unique_alliance_pilots: HashSet<i64> = HashSet::new();
    let mut opponent_group_counts: HashMap<i64, usize> = HashMap::new();
    let mut victim_hull_counts: HashMap<i64, usize> = HashMap::new();
    let mut krab_loss_hull_counts: HashMap<i64, usize> = HashMap::new();
    let mut hotspot_system_counts: HashMap<i64, usize> = HashMap::new();
    let mut isk_values: Vec<f64> = Vec::new();

    struct EngagementAcc {
        sys_id: i64,
        in_own_sov: bool,
        end_ts: i64,
        alliance_pilots: HashSet<i64>,
        alliance_pilot_hulls: HashMap<i64, i64>,
        extra_hulls: HashMap<i64, usize>,
        had_alliance_kill: bool,
        // Co-fighting allied alliances on our kills: ally_id -> (char_id -> hull_id)
        coalition_pilot_hulls: HashMap<i64, HashMap<i64, i64>>,
    }

    let mut rows_asc: Vec<usize> = (0..audited_rows.len()).collect();
    rows_asc.sort_by_key(|&idx| audited_rows[idx].2);

    let mut engagements_by_sys: HashMap<i64, Vec<EngagementAcc>> = HashMap::new();

    for &idx in &rows_asc {
        let (km, val_isk, ep, _) = &audited_rows[idx];
        if *ep > 0 {
            if *ep >= seven_days_ago {
                kills_last_7d += 1;
            } else {
                kills_older += 1;
            }
        }
        if *val_isk > 0.0 {
            isk_values.push(*val_isk);
        }

        let sys_id = km.solar_system_id.unwrap_or(0);
        let in_own_sov = sov_alliance_map.get(&sys_id) == Some(&alliance_id);
        let sys_engs = engagements_by_sys.entry(sys_id).or_default();
        let need_new = match sys_engs.last() {
            None => true,
            Some(last) => (*ep - last.end_ts).abs() > 900,
        };
        if need_new {
            sys_engs.push(EngagementAcc {
                sys_id,
                in_own_sov,
                end_ts: *ep,
                alliance_pilots: HashSet::new(),
                alliance_pilot_hulls: HashMap::new(),
                extra_hulls: HashMap::new(),
                had_alliance_kill: false,
                coalition_pilot_hulls: HashMap::new(),
            });
        }
        let eng = sys_engs.last_mut().unwrap();
        if *ep > eng.end_ts {
            eng.end_ts = *ep;
        }

        let victim_is_self = km
            .victim
            .as_ref()
            .and_then(|v| v.alliance_id)
            .map(|aid| aid == alliance_id)
            .unwrap_or(false);

        if victim_is_self {
            alliance_losses += 1;
        } else {
            alliance_kills += 1;
            eng.had_alliance_kill = true;
            if sys_id >= 30_000_000 {
                *hotspot_system_counts.entry(sys_id).or_insert(0) += 1;
            }
        }

        let mut km_opponents: HashSet<i64> = HashSet::new();

        if let Some(v) = &km.victim {
            if let Some(sid) = v.ship_type_id {
                if ship_role(sid).is_some() {
                    *victim_hull_counts.entry(sid).or_insert(0) += 1;
                    if victim_is_self {
                        *krab_loss_hull_counts.entry(sid).or_insert(0) += 1;
                        if let Some(cid) = v.character_id {
                            eng.alliance_pilots.insert(cid);
                            eng.alliance_pilot_hulls.entry(cid).or_insert(sid);
                        } else {
                            *eng.extra_hulls.entry(sid).or_insert(0) += 1;
                        }
                    }
                }
            }
            if victim_is_self {
                if let Some(cid) = v.character_id {
                    unique_alliance_pilots.insert(cid);
                }
            } else if let Some(aid) = v.alliance_id {
                km_opponents.insert(aid);
            } else if let Some(cid) = v.corporation_id {
                km_opponents.insert(cid);
            }
        }

        if let Some(atts) = &km.attackers {
            let self_att_count = atts
                .iter()
                .filter(|a| a.alliance_id == Some(alliance_id))
                .count();

            for a in atts {
                let att_is_self = a.alliance_id == Some(alliance_id);
                if att_is_self {
                    if let Some(cid) = a.character_id {
                        unique_alliance_pilots.insert(cid);
                        eng.alliance_pilots.insert(cid);
                    }
                    if let Some(sid) = a.ship_type_id {
                        if ship_role(sid).is_some() {
                            if let Some(cid) = a.character_id {
                                eng.alliance_pilot_hulls.entry(cid).or_insert(sid);
                            } else {
                                *eng.extra_hulls.entry(sid).or_insert(0) += 1;
                            }
                        }
                    }
                } else {
                    // On an alliance KILL (with >= 2 target-alliance attackers), other attackers are coalition co-fighters!
                    if !victim_is_self && self_att_count >= 2 {
                        if let (Some(other_aid), Some(sid)) = (a.alliance_id, a.ship_type_id) {
                            if other_aid != alliance_id && ship_role(sid).is_some() {
                                let pilot_key = a.character_id.unwrap_or(-sid);
                                eng.coalition_pilot_hulls
                                    .entry(other_aid)
                                    .or_default()
                                    .entry(pilot_key)
                                    .or_insert(sid);
                            }
                        }
                    }
                    if victim_is_self {
                        if let Some(aid) = a.alliance_id {
                            km_opponents.insert(aid);
                        } else if let Some(cid) = a.corporation_id {
                            km_opponents.insert(cid);
                        }
                    }
                }
            }
        }

        for gid in km_opponents {
            if gid != alliance_id {
                *opponent_group_counts.entry(gid).or_insert(0) += 1;
            }
        }
    }

    // 5. Compile Core-DPS-First Mainline / HD Doctrines, QRF Hulls, Support/Logi, and Coalition Wings
    let mut estimated_engagements = 0usize;
    let mut hd_core_hull_counts: HashMap<i64, usize> = HashMap::new();
    let mut mainline_core_counts: HashMap<i64, usize> = HashMap::new();
    let mut qrf_core_counts: HashMap<i64, usize> = HashMap::new();
    let mut support_logi_counts: HashMap<i64, usize> = HashMap::new();
    let mut all_core_flown_counts: HashMap<i64, usize> = HashMap::new();

    // Key: (is_mainline, primary_core_hull_id)
    struct CompCluster {
        is_mainline: bool,
        engagements: usize,
        hd_engagements: usize,
        total_pilots: usize,
        core_hulls: HashMap<i64, usize>,
        support_hulls: HashMap<i64, usize>,
    }
    let mut comp_clusters: HashMap<(bool, i64), CompCluster> = HashMap::new();

    // Coalition wing accumulator: ally_id -> (shared_fights, total_pilots, core_hulls, all_hulls)
    let mut coalition_acc: HashMap<i64, (usize, usize, HashMap<i64, usize>, HashMap<i64, usize>)> =
        HashMap::new();

    for eng_list in engagements_by_sys.values() {
        for eng in eng_list {
            estimated_engagements += 1;
            let _sys = eng.sys_id;

            // Accumulate coalition co-fighters on alliance kills
            for (&other_aid, pilot_map) in &eng.coalition_pilot_hulls {
                if pilot_map.is_empty() {
                    continue;
                }
                let entry = coalition_acc
                    .entry(other_aid)
                    .or_insert_with(|| (0, 0, HashMap::new(), HashMap::new()));
                entry.0 += 1;
                entry.1 += pilot_map.len();
                for &sid in pilot_map.values() {
                    *entry.3.entry(sid).or_insert(0) += 1;
                    if matches!(
                        ship_role(sid),
                        Some(HullDoctrineRole::CoreDps | HullDoctrineRole::Capital)
                    ) {
                        *entry.2.entry(sid).or_insert(0) += 1;
                    }
                }
            }

            let pilot_cnt = eng.alliance_pilots.len();
            if pilot_cnt < 2 {
                continue;
            }

            let mut fight_core: HashMap<i64, usize> = HashMap::new();
            let mut fight_support: HashMap<i64, usize> = HashMap::new();
            let mut cap_pilots = 0usize;

            let mut tally_ship = |sid: i64, cnt: usize| {
                match ship_role(sid) {
                    Some(HullDoctrineRole::Capital) => {
                        cap_pilots += cnt;
                        *fight_core.entry(sid).or_insert(0) += cnt;
                        *all_core_flown_counts.entry(sid).or_insert(0) += cnt;
                    }
                    Some(HullDoctrineRole::CoreDps) => {
                        *fight_core.entry(sid).or_insert(0) += cnt;
                        *all_core_flown_counts.entry(sid).or_insert(0) += cnt;
                    }
                    Some(HullDoctrineRole::Logi | HullDoctrineRole::TackleSupport) => {
                        *fight_support.entry(sid).or_insert(0) += cnt;
                        *support_logi_counts.entry(sid).or_insert(0) += cnt;
                    }
                    Some(HullDoctrineRole::KrabIndy) | None => {}
                }
            };

            for &sid in eng.alliance_pilot_hulls.values() {
                tally_ship(sid, 1);
            }
            for (&sid, &cnt) in &eng.extra_hulls {
                tally_ship(sid, cnt);
            }

            if fight_core.is_empty() && fight_support.is_empty() {
                continue;
            }

            // Mainline / Formed Fleet = 10+ alliance pilots OR a 2+ Capital drop
            let is_mainline = pilot_cnt >= 10 || cap_pilots >= 2;

            if eng.in_own_sov {
                for (&sid, &cnt) in &fight_core {
                    *hd_core_hull_counts.entry(sid).or_insert(0) += cnt;
                }
            }

            if is_mainline {
                for (&sid, &cnt) in &fight_core {
                    *mainline_core_counts.entry(sid).or_insert(0) += cnt;
                }
            } else {
                for (&sid, &cnt) in &fight_core {
                    *qrf_core_counts.entry(sid).or_insert(0) += cnt;
                }
            }

            // Build doctrine cards ONLY from fights with real alliance combat participation
            if eng.had_alliance_kill || pilot_cnt >= 4 {
                // Anchor doctrine card on the #1 Core DPS / Capital hull (NOT tackle frigs!)
                let primary_id = fight_core
                    .iter()
                    .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
                    .map(|(&id, _)| id)
                    .or_else(|| {
                        fight_support
                            .iter()
                            .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
                            .map(|(&id, _)| id)
                    });

                if let Some(pid) = primary_id {
                    let cluster = comp_clusters
                        .entry((is_mainline, pid))
                        .or_insert_with(|| CompCluster {
                            is_mainline,
                            engagements: 0,
                            hd_engagements: 0,
                            total_pilots: 0,
                            core_hulls: HashMap::new(),
                            support_hulls: HashMap::new(),
                        });
                    cluster.engagements += 1;
                    if eng.in_own_sov {
                        cluster.hd_engagements += 1;
                    }
                    cluster.total_pilots += pilot_cnt;
                    for (&sid, &cnt) in &fight_core {
                        *cluster.core_hulls.entry(sid).or_insert(0) += cnt;
                    }
                    for (&sid, &cnt) in &fight_support {
                        *cluster.support_hulls.entry(sid).or_insert(0) += cnt;
                    }
                }
            }
        }
    }

    isk_values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let total_isk: f64 = isk_values.iter().sum();
    let total_isk_b = ((total_isk / 1_000_000_000.0) * 100.0).round() / 100.0;
    let mean_isk_m = if !isk_values.is_empty() {
        (((total_isk / isk_values.len() as f64) / 1_000_000.0) * 10.0).round() / 10.0
    } else {
        0.0
    };
    let median_isk_m = if !isk_values.is_empty() {
        let mid = isk_values.len() / 2;
        let med = if isk_values.len() % 2 == 0 {
            (isk_values[mid - 1] + isk_values[mid]) / 2.0
        } else {
            isk_values[mid]
        };
        ((med / 1_000_000.0) * 10.0).round() / 10.0
    } else {
        0.0
    };

    let map_counts = |pairs: Vec<(i64, usize)>| -> Vec<NameCount> {
        pairs
            .into_iter()
            .map(|(id, count)| NameCount {
                name: name_map
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| format!("ID {}", id)),
                count,
            })
            .collect()
    };

    // Rank compiled doctrines: Mainline/HD first by (engagements * pilot weight), then QRF
    let mut comp_vec: Vec<CompCluster> = comp_clusters.into_values().collect();
    comp_vec.sort_by(|a, b| {
        b.is_mainline
            .cmp(&a.is_mainline)
            .then_with(|| (b.engagements * 3 + b.hd_engagements * 2).cmp(&(a.engagements * 3 + a.hd_engagements * 2)))
            .then_with(|| b.total_pilots.cmp(&a.total_pilots))
    });
    comp_vec.truncate(8);

    let doctrine_comps: Vec<DoctrineCompRow> = comp_vec
        .into_iter()
        .map(|c| {
            let core_named = map_counts(top_k_ids(&c.core_hulls, 4));
            let supp_named = map_counts(top_k_ids(&c.support_hulls, 3));
            let is_hd = c.hd_engagements > 0 && (c.hd_engagements * 5 >= c.engagements * 2);
            let tier = match (c.is_mainline, is_hd) {
                (true, true) => "HD MAINLINE".to_string(),
                (true, false) => "MAINLINE".to_string(),
                (false, true) => "HD QRF".to_string(),
                (false, false) => "QRF".to_string(),
            };
            let label = if !core_named.is_empty() {
                core_named
                    .iter()
                    .take(2)
                    .map(|h| h.name.as_str())
                    .collect::<Vec<_>>()
                    .join(" / ")
            } else {
                supp_named
                    .iter()
                    .take(2)
                    .map(|h| h.name.as_str())
                    .collect::<Vec<_>>()
                    .join(" / ")
            };
            let avg_p = if c.engagements > 0 {
                ((c.total_pilots as f64 / c.engagements as f64) * 10.0).round() / 10.0
            } else {
                0.0
            };
            DoctrineCompRow {
                label,
                tier,
                engagements: c.engagements,
                hd_engagements: c.hd_engagements,
                avg_alliance_pilots: avg_p,
                top_hulls: if core_named.is_empty() {
                    supp_named.clone()
                } else {
                    core_named
                },
                support_hulls: supp_named,
            }
        })
        .collect();

    // Rank Coalition / Allied Support Wings
    let mut coal_vec: Vec<(i64, usize, usize, HashMap<i64, usize>, HashMap<i64, usize>)> =
        coalition_acc
            .into_iter()
            .filter(|(_, (fights, pilots, _, _))| *fights >= 2 || *pilots >= 5)
            .map(|(aid, (f, p, ch, ah))| (aid, f, p, ch, ah))
            .collect();
    coal_vec.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
    coal_vec.truncate(6);

    let coalition_wings: Vec<CoalitionWingRow> = coal_vec
        .into_iter()
        .map(|(aid, fights, _, core_h, all_h)| {
            let aname = name_map
                .get(&aid)
                .cloned()
                .unwrap_or_else(|| format!("Alliance {}", aid));
            let hulls = if !core_h.is_empty() {
                map_counts(top_k_ids(&core_h, 4))
            } else {
                map_counts(top_k_ids(&all_h, 4))
            };
            CoalitionWingRow {
                alliance_name: aname,
                shared_fights: fights,
                top_core_hulls: hulls,
            }
        })
        .collect();

    let killmails: Vec<AuditedKillmailRow> = audited_rows
        .iter()
        .take(40)
        .map(|(km, val_isk, ep, is_solo)| {
            let vic_hull = km
                .victim
                .as_ref()
                .and_then(|v| v.ship_type_id)
                .and_then(|sid| name_map.get(&sid).cloned())
                .unwrap_or_else(|| "Unknown Hull".to_string());
            let att_cnt = km.attackers.as_ref().map(|a| a.len()).unwrap_or(0);
            let prim_group = km
                .attackers
                .as_ref()
                .and_then(|atts| {
                    atts.iter().find_map(|a| {
                        a.alliance_id
                            .and_then(|id| name_map.get(&id).cloned())
                            .or_else(|| a.corporation_id.and_then(|id| name_map.get(&id).cloned()))
                    })
                })
                .unwrap_or_else(|| "Unknown".to_string());
            AuditedKillmailRow {
                killmail_id: km.killmail_id,
                killmail_time_utc: if *ep > 0 {
                    format_utc_datetime(*ep)
                } else {
                    km.killmail_time.clone()
                },
                victim_hull: vic_hull,
                total_value_m: ((*val_isk / 1_000_000.0) * 10.0).round() / 10.0,
                attacker_count: att_cnt,
                solo: *is_solo,
                primary_attacker_group: prim_group,
                zkill_url: format!("https://zkillboard.com/kill/{}/", km.killmail_id),
            }
        })
        .collect();

    let top_opp_named = map_counts(top_k_ids(&opponent_group_counts, 6));
    let top_core_named = map_counts(top_k_ids(&all_core_flown_counts, 10));
    let top_vic_named = map_counts(top_k_ids(&victim_hull_counts, 8));
    let hd_core_named = map_counts(top_k_ids(&hd_core_hull_counts, 8));
    let mainline_named = map_counts(top_k_ids(&mainline_core_counts, 8));
    let qrf_named = map_counts(top_k_ids(&qrf_core_counts, 8));
    let support_named = map_counts(top_k_ids(&support_logi_counts, 8));
    let krab_named = map_counts(top_k_ids(&krab_loss_hull_counts, 8));
    let hotspot_named = map_counts(top_k_ids(&hotspot_system_counts, 8));

    let confidence_tier = if audited_pvp_count >= 60 {
        "HIGH CONFIDENCE"
    } else if audited_pvp_count >= 20 {
        "PROBABLE"
    } else if audited_pvp_count > 0 {
        "LOW SAMPLE"
    } else {
        "UNVERIFIED"
    };

    let limitations = vec![
        format!(
            "Multi-page battle spread: sampled {} kills + {} losses across {} zKillboard records ({} NPC & {} solo ganks excluded).",
            alliance_kills, alliance_losses, total_zkb_fetched, npc_excluded, solo_count
        ),
        "Core Doctrine DPS (HACs, T3Cs, BCs, BSs, Capitals) is separated from Tackle/Logi so interceptors & dictors never hijack doctrine cards.".to_string(),
        "HD tag marks doctrines fought inside this alliance's own ESI sov space. Cached 6h locally — click Recompile to refresh.".to_string(),
    ];

    let scout_checklist = vec![
        format!("Check {}'s HD MAINLINE & QRF Core DPS doctrines first — support/logi hulls are listed right beside each comp.", display_title),
        "Review Coalition Support Wings to anticipate allied batphones (e.g. support BCs or capital drops).".to_string(),
        "Verify Active Kill Hotspots & Recorded Hubs for hostile bridge ranges or Ansiblex gates.".to_string(),
    ];

    Ok(DeepAuditReport {
        audit_scope: "ALLIANCE".to_string(),
        compiler_version: 2,
        system_id: alliance_id,
        system_name: display_title,
        retrieved_utc: format_utc_datetime(now),
        confidence_tier: confidence_tier.to_string(),
        total_zkb_fetched,
        audited_pvp_count,
        npc_kills_excluded: npc_excluded,
        solo_kills_count: solo_count,
        oldest_km_utc,
        newest_km_utc,
        kills_last_7d,
        kills_older,
        unique_pilots: unique_alliance_pilots.len(),
        estimated_engagements,
        engagement_rule: "System + 15-min cluster (Core-DPS anchored)".to_string(),
        total_isk_b,
        mean_isk_m,
        median_isk_m,
        top_attacker_groups: top_opp_named,
        top_attacker_hulls: top_core_named,
        top_victim_hulls: top_vic_named,
        limitations,
        scout_checklist,
        killmails,
        alliance_kills_count: alliance_kills,
        alliance_losses_count: alliance_losses,
        hd_core_hulls: hd_core_named,
        qrf_hulls: qrf_named,
        mainline_hulls: mainline_named,
        support_logi_hulls: support_named,
        krab_loss_hulls: krab_named,
        doctrine_comps,
        coalition_wings,
        active_hotspots: hotspot_named,
        cached_from_db: false,
    })
}
