use reqwest::Client;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

use super::db;
use super::scouting::EveScoutWormhole;

const USER_AGENT: &str = "EVE-FC-Target-Priority-Overlay/0.8.0 (Google Sheets & Nexum Routing)";

/// Exact Google Apps Script Web App code bundled right inside the project.
pub const APPS_SCRIPT_CODE_GS: &str = include_str!("../../../google-sheets-bridge/Code.gs");

/// Known EVE system IDs for Thera and Turnur hubs.
pub const THERA_SYSTEM_ID: i64 = 31000005;
pub const TURNUR_SYSTEM_ID: i64 = 30002086;

pub const DEFAULT_EVEMETRO_API_URL: &str = "https://api.evemetro.com/connections";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntegrationsConfig {
    pub sheets_webapp_url: String,
    pub sheets_auto_open: bool,
    pub nexum_base_url: String,
    pub nexum_api_key: String,
    pub nexum_map_ids: Vec<String>,
    pub evemetro_api_url: String,
    pub evemetro_api_key: String,
    #[serde(default)]
    pub evemetro_character_id: String,
    #[serde(default)]
    pub evemetro_corporation_id: String,
    #[serde(default)]
    pub evemetro_alliance_id: String,
    pub use_shortcuts_default: bool,
    pub fleet_ship_size: String, // "small" | "medium" | "large" | "xl"
    pub skip_crit_eol: bool,
}

impl Default for IntegrationsConfig {
    fn default() -> Self {
        Self {
            sheets_webapp_url: String::new(),
            sheets_auto_open: true,
            nexum_base_url: "https://eve-nexum.com".to_string(),
            nexum_api_key: String::new(),
            nexum_map_ids: Vec::new(),
            evemetro_api_url: DEFAULT_EVEMETRO_API_URL.to_string(),
            evemetro_api_key: String::new(),
            evemetro_character_id: String::new(),
            evemetro_corporation_id: String::new(),
            evemetro_alliance_id: String::new(),
            use_shortcuts_default: true,
            fleet_ship_size: "medium".to_string(),
            skip_crit_eol: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EveMetroIdentity {
    pub character_id: Option<String>,
    pub corporation_id: Option<String>,
    pub alliance_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EveMetroTestResult {
    pub ok: bool,
    pub access: bool,
    pub edge_count: usize,
    pub pochven_systems: usize,
    pub used_ids: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NexumMapSummary {
    pub id: String,
    pub name: String,
    pub scope: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutEdge {
    pub source_tool: String, // "NEXUM" | "EVE-SCOUT" | "EVE-METRO" | "SIM-NEXUM"
    pub map_name: String,
    pub from_system_id: i64,
    pub from_system_name: String,
    pub to_system_id: i64,
    pub to_system_name: String,
    pub sig_in: String,
    pub sig_out: String,
    pub wh_type: String,
    pub max_ship_size: String, // "small" | "medium" | "large" | "xl"
    pub mass_status: String,   // "stable" | "destabilized" | "critical"
    pub is_eol: bool,
    pub remaining_hours: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutSyncSummary {
    pub total_edges: usize,
    pub nexum_edges: usize,
    pub evescout_edges: usize,
    pub evemetro_edges: usize,
    pub sim_edges: usize,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SheetExportResult {
    pub ok: bool,
    pub sheet_url: String,
    pub tab_name: String,
    pub message: String,
}

fn build_client() -> Result<Client, String> {
    Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(18))
        .build()
        .map_err(|e| format!("HTTP client error: {}", e))
}

pub fn load_integrations_config(conn: &Connection) -> IntegrationsConfig {
    let mut cfg = IntegrationsConfig::default();
    if let Some(v) = db::get_setting(conn, "sheets_webapp_url") {
        cfg.sheets_webapp_url = v;
    }
    if let Some(v) = db::get_setting(conn, "sheets_auto_open") {
        cfg.sheets_auto_open = v != "false";
    }
    if let Some(v) = db::get_setting(conn, "nexum_base_url") {
        if !v.trim().is_empty() {
            cfg.nexum_base_url = v;
        }
    }
    if let Some(v) = db::get_setting(conn, "nexum_api_key") {
        cfg.nexum_api_key = v;
    }
    if let Some(v) = db::get_setting(conn, "nexum_map_ids") {
        if let Ok(parsed) = serde_json::from_str::<Vec<String>>(&v) {
            cfg.nexum_map_ids = parsed;
        }
    }
    if let Some(v) = db::get_setting(conn, "evemetro_api_url") {
        if !v.trim().is_empty() {
            cfg.evemetro_api_url = v;
        }
    }
    if let Some(v) = db::get_setting(conn, "evemetro_api_key") {
        cfg.evemetro_api_key = v;
    }
    if let Some(v) = db::get_setting(conn, "evemetro_character_id") {
        cfg.evemetro_character_id = v;
    }
    if let Some(v) = db::get_setting(conn, "evemetro_corporation_id") {
        cfg.evemetro_corporation_id = v;
    }
    if let Some(v) = db::get_setting(conn, "evemetro_alliance_id") {
        cfg.evemetro_alliance_id = v;
    }
    if let Some(v) = db::get_setting(conn, "use_shortcuts_default") {
        cfg.use_shortcuts_default = v != "false";
    }
    if let Some(v) = db::get_setting(conn, "fleet_ship_size") {
        if !v.trim().is_empty() {
            cfg.fleet_ship_size = v;
        }
    }
    if let Some(v) = db::get_setting(conn, "skip_crit_eol") {
        cfg.skip_crit_eol = v != "false";
    }
    cfg
}

pub fn save_integrations_config(conn: &Connection, cfg: &IntegrationsConfig) -> Result<(), String> {
    db::set_setting(conn, "sheets_webapp_url", cfg.sheets_webapp_url.trim())?;
    db::set_setting(
        conn,
        "sheets_auto_open",
        if cfg.sheets_auto_open { "true" } else { "false" },
    )?;
    let base = cfg.nexum_base_url.trim().trim_end_matches('/');
    db::set_setting(
        conn,
        "nexum_base_url",
        if base.is_empty() {
            "https://eve-nexum.com"
        } else {
            base
        },
    )?;
    db::set_setting(conn, "nexum_api_key", cfg.nexum_api_key.trim())?;
    let maps_json = serde_json::to_string(&cfg.nexum_map_ids).unwrap_or_else(|_| "[]".to_string());
    db::set_setting(conn, "nexum_map_ids", &maps_json)?;
    let metro_url = normalize_evemetro_url(&cfg.evemetro_api_url);
    db::set_setting(conn, "evemetro_api_url", &metro_url)?;
    db::set_setting(conn, "evemetro_api_key", cfg.evemetro_api_key.trim())?;
    db::set_setting(conn, "evemetro_character_id", cfg.evemetro_character_id.trim())?;
    db::set_setting(conn, "evemetro_corporation_id", cfg.evemetro_corporation_id.trim())?;
    db::set_setting(conn, "evemetro_alliance_id", cfg.evemetro_alliance_id.trim())?;
    db::set_setting(
        conn,
        "use_shortcuts_default",
        if cfg.use_shortcuts_default {
            "true"
        } else {
            "false"
        },
    )?;
    db::set_setting(conn, "fleet_ship_size", cfg.fleet_ship_size.trim())?;
    db::set_setting(
        conn,
        "skip_crit_eol",
        if cfg.skip_crit_eol { "true" } else { "false" },
    )?;
    Ok(())
}

/// Checks whether a system ID is standard K-space (`30000000..31000000`), excluding J-space (`31xxxxxx`).
/// Note: Pochven systems are also in `30xxxxxx` and have no normal K-space gates to Empire,
/// which ESI `/route/` naturally handles (returns 404 when unreachable by stargate).
pub fn is_kspace_system_id(sys_id: i64) -> bool {
    (30_000_000..31_000_000).contains(&sys_id)
}

/// All 27 Pochven solar systems (disconnected from K-space stargates, despite having 30xxxxxx IDs).
pub fn is_pochven_system_name(name: &str) -> bool {
    const POCHVEN_SYSTEMS: &[&str] = &[
        "ahtila", "ala", "angymonne", "archee", "arvasaras", "harva", "ichoriya",
        "ignebaener", "kaunokka", "kino", "komo", "konola", "krirald", "kuharah",
        "nalvula", "nani", "niarja", "otanuomi", "otela", "raravoss", "sakenta",
        "senda", "skarkon", "tunudan", "urhinichi", "vale", "wirashoda",
    ];
    let clean = name.trim().to_lowercase();
    POCHVEN_SYSTEMS.iter().any(|&p| p == clean)
}

/// True only for standard stargate-connected K-space systems (excludes J-space, Thera, and Pochven).
pub fn is_routable_kspace_node(sys_id: i64, sys_name: &str) -> bool {
    is_kspace_system_id(sys_id) && !is_pochven_system_name(sys_name)
}

pub fn normalize_evemetro_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return DEFAULT_EVEMETRO_API_URL.to_string();
    }
    if trimmed.eq_ignore_ascii_case("https://api.evemetro.com")
        || trimmed.eq_ignore_ascii_case("http://api.evemetro.com")
    {
        return format!("{}/connections", trimmed);
    }
    trimmed.to_string()
}

pub fn normalize_ship_size(raw: &str) -> String {
    let s = raw.trim().to_lowercase();
    if s.contains("frig") || s.contains("small") || s.contains("dest") {
        "small".to_string()
    } else if s.contains("xl") || s.contains("cap") || s.contains("very") {
        "xl".to_string()
    } else if s.contains("large") || s.contains("bs") || s.contains("battleship") {
        "large".to_string()
    } else if s.contains("med") || s.contains("cruiser") || s.contains("bc") {
        "medium".to_string()
    } else {
        "large".to_string() // Default standard wormhole allows up to Battleship/Large unless tagged smaller
    }
}

pub fn ship_size_rank(size: &str) -> u8 {
    match normalize_ship_size(size).as_str() {
        "small" => 1,
        "medium" => 2,
        "large" => 3,
        "xl" => 4,
        _ => 3,
    }
}

pub fn edge_allowed_for_fleet(edge: &ShortcutEdge, fleet_ship_size: &str, skip_crit_eol: bool) -> bool {
    if skip_crit_eol && (edge.is_eol || edge.mass_status.eq_ignore_ascii_case("critical")) {
        return false;
    }
    let need = ship_size_rank(fleet_ship_size);
    let max_ok = ship_size_rank(&edge.max_ship_size);
    max_ok >= need
}

// --- 1. Google Sheets Deep Audit Web App Bridge ---
pub async fn test_google_sheet_bridge(webapp_url: &str) -> Result<SheetExportResult, String> {
    let clean_url = webapp_url.trim();
    if clean_url.is_empty() || !clean_url.starts_with("https://") {
        return Err("Paste your deployed Google Apps Script Web App URL (https://script.google.com/macros/s/.../exec).".to_string());
    }
    let payload = json!({ "test": true });
    send_to_sheets_webapp(clean_url, &payload, false).await
}

pub async fn push_audit_to_google_sheet(
    webapp_url: &str,
    payload: &Value,
    open_in_browser: bool,
) -> Result<SheetExportResult, String> {
    let clean_url = webapp_url.trim();
    if clean_url.is_empty() || !clean_url.starts_with("https://") {
        return Err("Google Sheet Web App URL is not configured yet. Open Integrations -> Google Sheet Bridge to set it up.".to_string());
    }
    send_to_sheets_webapp(clean_url, payload, open_in_browser).await
}

async fn send_to_sheets_webapp(
    webapp_url: &str,
    payload: &Value,
    open_in_browser: bool,
) -> Result<SheetExportResult, String> {
    let client = build_client()?;
    let body_str = serde_json::to_string(payload).map_err(|e| e.to_string())?;

    // Apps Script doPost executes on POST and returns 302 -> GET to script.googleusercontent.com,
    // which reqwest's default redirect policy handles automatically.
    let resp = client
        .post(webapp_url)
        .header("Content-Type", "text/plain;charset=utf-8")
        .body(body_str)
        .send()
        .await
        .map_err(|e| format!("Failed to reach Google Apps Script Web App: {}", e))?;

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();

    if text.trim_start().starts_with('<') {
        return Err(format!(
            "Google Apps Script returned an HTML page instead of JSON (HTTP {}). Make sure your Web App deployment has 'Execute as: Me' and 'Who has access: Anyone', and use the /exec URL.",
            status
        ));
    }

    let val: Value = serde_json::from_str(&text).map_err(|e| {
        format!(
            "Could not parse response from Google Apps Script ({}): {}",
            e,
            text.chars().take(160).collect::<String>()
        )
    })?;

    let ok = val.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    if !ok {
        let err_msg = val
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown Apps Script error");
        return Err(format!("Google Sheet script error: {}", err_msg));
    }

    let sheet_url = val
        .get("sheetUrl")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let tab_name = val
        .get("tabName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let message = val
        .get("message")
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or_else(|| format!("Exported to Google Sheet tab '{}'", tab_name));

    let mut final_message = message;
    if open_in_browser && !sheet_url.is_empty() {
        if let Err(e) = open::that(&sheet_url) {
            final_message = format!("{} (Could not launch browser automatically: {})", final_message, e);
        }
    }

    Ok(SheetExportResult {
        ok: true,
        sheet_url,
        tab_name,
        message: final_message,
    })
}

// --- 2. Nexum External API (Bearer Token -> GET /api/v1/maps & /api/v1/maps/:mapId) ---
pub async fn fetch_nexum_maps(base_url: &str, api_key: &str) -> Result<Vec<NexumMapSummary>, String> {
    let base = base_url.trim().trim_end_matches('/');
    let key = api_key.trim();
    if base.is_empty() || key.is_empty() {
        return Err("Enter your Nexum Base URL and Bearer API Key first.".to_string());
    }

    let client = build_client()?;
    let url = format!("{}/api/v1/maps", base);
    let resp = client
        .get(&url)
        .bearer_auth(key)
        .send()
        .await
        .map_err(|e| format!("Nexum request failed: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Nexum /api/v1/maps returned HTTP {}. Verify your Bearer API key (from the 🔑 toolbar icon).",
            resp.status()
        ));
    }

    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid Nexum /api/v1/maps JSON: {}", e))?;

    let arr = if let Some(a) = val.as_array() {
        a.clone()
    } else if let Some(a) = val.get("maps").and_then(|v| v.as_array()) {
        a.clone()
    } else if let Some(a) = val.get("data").and_then(|v| v.as_array()) {
        a.clone()
    } else {
        Vec::new()
    };

    let mut out = Vec::new();
    for item in arr {
        let id = json_id_string(&item, &["id", "mapId", "map_id", "slug"]);
        if id.is_empty() {
            continue;
        }
        let name = json_str(&item, &["name", "title", "label"]).unwrap_or_else(|| format!("Map {}", id));
        let scope = json_str(&item, &["scope", "type", "visibility", "owner_type"])
            .unwrap_or_else(|| "map".to_string());
        out.push(NexumMapSummary { id, name, scope });
    }
    Ok(out)
}

/// Pulls active wormhole/chain edges from selected Nexum maps (or all accessible maps if `map_ids` is empty).
pub async fn fetch_nexum_edges(
    base_url: &str,
    api_key: &str,
    selected_map_ids: &[String],
) -> Result<Vec<ShortcutEdge>, String> {
    let base = base_url.trim().trim_end_matches('/');
    let key = api_key.trim();
    if base.is_empty() || key.is_empty() {
        return Ok(Vec::new());
    }

    let maps = fetch_nexum_maps(base, key).await?;
    let target_maps: Vec<NexumMapSummary> = if selected_map_ids.is_empty() {
        maps
    } else {
        maps.into_iter()
            .filter(|m| selected_map_ids.iter().any(|id| id == &m.id))
            .collect()
    };

    let client = build_client()?;
    let mut all_edges: Vec<ShortcutEdge> = Vec::new();

    for m in target_maps.into_iter().take(8) {
        let url = format!("{}/api/v1/maps/{}", base, urlencoding::encode(&m.id));
        let Ok(resp) = client.get(&url).bearer_auth(key).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(val) = resp.json::<Value>().await else {
            continue;
        };

        let mut map_edges = parse_nexum_map_json(&val, &m.name);

        // Fallback: if root map object only returned metadata without connections, probe sub-endpoints
        if map_edges.is_empty() {
            let sys_url = format!("{}/api/v1/maps/{}/systems", base, urlencoding::encode(&m.id));
            let conn_url = format!("{}/api/v1/maps/{}/connections", base, urlencoding::encode(&m.id));
            let (s_res, c_res) = tokio::join!(
                client.get(&sys_url).bearer_auth(key).send(),
                client.get(&conn_url).bearer_auth(key).send(),
            );
            let mut merged = json!({});
            if let Ok(sr) = s_res {
                if sr.status().is_success() {
                    if let Ok(sv) = sr.json::<Value>().await {
                        merged["systems"] = sv;
                    }
                }
            }
            if let Ok(cr) = c_res {
                if cr.status().is_success() {
                    if let Ok(cv) = cr.json::<Value>().await {
                        merged["connections"] = cv;
                    }
                }
            }
            map_edges = parse_nexum_map_json(&merged, &m.name);
        }

        all_edges.extend(map_edges);
    }

    Ok(all_edges)
}

/// Flexibly parses Nexum's map JSON into `ShortcutEdge` records, handling node-id indirection,
/// direct EVE `solar_system_id` fields, mass status, EOL flags, frigate/ship sizes, and signatures.
fn parse_nexum_map_json(val: &Value, map_name: &str) -> Vec<ShortcutEdge> {
    let root = val.get("map").or_else(|| val.get("data")).unwrap_or(val);

    // 1. Build lookup table from node ID / system ID -> (eve_solar_system_id, system_name)
    let mut node_lookup: HashMap<String, (i64, String)> = HashMap::new();
    let systems_arr = root
        .get("systems")
        .or_else(|| root.get("nodes"))
        .and_then(|v| v.as_array())
        .or_else(|| {
            root.get("systems")
                .and_then(|s| s.get("systems").or_else(|| s.get("data")))
                .and_then(|v| v.as_array())
        });

    if let Some(arr) = systems_arr {
        for s in arr {
            let eve_id = json_i64(
                s,
                &["solar_system_id", "solarSystemId", "system_id", "systemId", "eve_id", "id"],
            )
            .unwrap_or(0);
            let name = json_str(
                s,
                &["name", "system_name", "solar_system_name", "systemName", "label"],
            )
            .unwrap_or_else(|| format!("System {}", eve_id));

            if eve_id > 0 {
                node_lookup.insert(eve_id.to_string(), (eve_id, name.clone()));
            }
            let node_id = json_id_string(s, &["id", "node_id", "nodeId", "uuid"]);
            if !node_id.is_empty() && eve_id > 0 {
                node_lookup.insert(node_id, (eve_id, name));
            }
        }
    }

    // 2. Parse connections / edges
    let conns_arr = root
        .get("connections")
        .or_else(|| root.get("edges"))
        .or_else(|| root.get("links"))
        .and_then(|v| v.as_array())
        .or_else(|| {
            root.get("connections")
                .and_then(|c| c.get("connections").or_else(|| c.get("data")))
                .and_then(|v| v.as_array())
        });

    let Some(conns) = conns_arr else {
        return Vec::new();
    };

    let mut edges = Vec::new();
    for c in conns {
        // Skip stargate lines drawn on region-seeded maps (ESI already handles real stargates)
        let conn_type = json_str(c, &["connection_type", "connectionType", "kind", "link_type"])
            .unwrap_or_default()
            .to_lowercase();
        if conn_type == "stargate" || conn_type == "gate" {
            continue;
        }

        let src_key = json_id_string(
            c,
            &[
                "source_system_id",
                "sourceSystemId",
                "from_system_id",
                "fromSystemId",
                "source_id",
                "sourceId",
                "source",
                "from",
            ],
        );
        let dst_key = json_id_string(
            c,
            &[
                "target_system_id",
                "targetSystemId",
                "to_system_id",
                "toSystemId",
                "target_id",
                "targetId",
                "target",
                "to",
            ],
        );

        let (from_id, from_name) = match node_lookup.get(&src_key) {
            Some(pair) => pair.clone(),
            None => match src_key.parse::<i64>() {
                Ok(id) if id >= 30_000_000 => (
                    id,
                    json_str(c, &["source_name", "from_name"]).unwrap_or_else(|| format!("Sys {}", id)),
                ),
                _ => continue,
            },
        };
        let (to_id, to_name) = match node_lookup.get(&dst_key) {
            Some(pair) => pair.clone(),
            None => match dst_key.parse::<i64>() {
                Ok(id) if id >= 30_000_000 => (
                    id,
                    json_str(c, &["target_name", "to_name"]).unwrap_or_else(|| format!("Sys {}", id)),
                ),
                _ => continue,
            },
        };

        if from_id == to_id || from_id <= 0 || to_id <= 0 {
            continue;
        }

        let wh_type = json_str(c, &["wh_type", "whType", "wormhole_type", "type", "code"])
            .unwrap_or_else(|| "WH".to_string());
        let sig_in = json_str(
            c,
            &["source_sig", "sourceSig", "from_sig", "in_sig", "signature_in", "sig"],
        )
        .unwrap_or_else(|| "—".to_string());
        let sig_out = json_str(
            c,
            &["target_sig", "targetSig", "to_sig", "out_sig", "signature_out"],
        )
        .unwrap_or_else(|| "—".to_string());

        let mass_raw = json_str(c, &["mass_status", "massStatus", "mass", "status"])
            .unwrap_or_else(|| "stable".to_string())
            .to_lowercase();
        let mass_status = if mass_raw.contains("crit") || mass_raw.contains("verge") || mass_raw == "2" {
            "critical".to_string()
        } else if mass_raw.contains("destab") || mass_raw.contains("reduc") || mass_raw.contains("shrink") || mass_raw == "1" {
            "destabilized".to_string()
        } else {
            "stable".to_string()
        };

        let is_eol = c
            .get("eol")
            .or_else(|| c.get("is_eol"))
            .or_else(|| c.get("end_of_life"))
            .or_else(|| c.get("isEol"))
            .and_then(|v| {
                v.as_bool()
                    .or_else(|| v.as_i64().map(|n| n != 0))
                    .or_else(|| v.as_str().map(|s| s.eq_ignore_ascii_case("true") || s.eq_ignore_ascii_case("eol")))
            })
            .unwrap_or(false);

        let is_frig = c
            .get("frigate")
            .or_else(|| c.get("is_frigate"))
            .or_else(|| c.get("frig_hole"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let ship_size_raw = json_str(c, &["ship_size", "shipSize", "max_ship_size", "size"])
            .unwrap_or_default();
        let max_ship_size = if is_frig || wh_type.eq_ignore_ascii_case("E004") || wh_type.eq_ignore_ascii_case("Q003") {
            "small".to_string()
        } else if !ship_size_raw.is_empty() {
            normalize_ship_size(&ship_size_raw)
        } else {
            "large".to_string()
        };

        edges.push(ShortcutEdge {
            source_tool: "NEXUM".to_string(),
            map_name: map_name.to_string(),
            from_system_id: from_id,
            from_system_name: from_name,
            to_system_id: to_id,
            to_system_name: to_name,
            sig_in,
            sig_out,
            wh_type,
            max_ship_size,
            mass_status,
            is_eol,
            remaining_hours: None,
        });
    }

    edges
}

// --- 3. EVE Metro Authenticated API Connector (`POST /connections` with `x-api-key` + Entity IDs) ---

fn build_evemetro_body(identity: &EveMetroIdentity) -> Result<(Value, String), String> {
    let mut map = serde_json::Map::new();
    let mut labels: Vec<String> = Vec::new();

    if let Some(ref cid) = identity.character_id {
        let c = cid.trim();
        if !c.is_empty() && c != "0" {
            map.insert("character_id".to_string(), Value::String(c.to_string()));
            labels.push(format!("char={}", c));
        }
    }
    if let Some(ref crp) = identity.corporation_id {
        let c = crp.trim();
        if !c.is_empty() && c != "0" {
            map.insert("corporation_id".to_string(), Value::String(c.to_string()));
            labels.push(format!("corp={}", c));
        }
    }
    if let Some(ref aid) = identity.alliance_id {
        let c = aid.trim();
        if !c.is_empty() && c != "0" {
            map.insert("alliance_id".to_string(), Value::String(c.to_string()));
            labels.push(format!("ally={}", c));
        }
    }

    if map.is_empty() {
        return Err(
            "EVE Metro requires at least one Character, Corp, or Alliance ID to verify access. Log into EVE SSO or use 'Lookup IDs' in Integrations -> EVE Metro."
                .to_string(),
        );
    }

    Ok((Value::Object(map), labels.join(", ")))
}

async fn query_evemetro_raw(
    api_url: &str,
    api_key: &str,
    identity: &EveMetroIdentity,
) -> Result<(Vec<ShortcutEdge>, usize, String), String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Ok((Vec::new(), 0, String::new()));
    }

    let url = normalize_evemetro_url(api_url);
    let (body_val, used_ids) = build_evemetro_body(identity)?;
    let client = build_client()?;

    let resp = client
        .post(&url)
        .header("x-api-key", key)
        .header("Content-Type", "application/json")
        .json(&body_val)
        .send()
        .await
        .map_err(|e| format!("EVE Metro API request failed: {}", e))?;

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();

    if !status.is_success() {
        let api_err = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| {
                v.get("error")
                    .or_else(|| v.get("message"))
                    .and_then(|s| s.as_str())
                    .map(String::from)
            })
            .unwrap_or_else(|| text.chars().take(140).collect());

        return match status.as_u16() {
            403 => Err(format!(
                "EVE Metro rejected API key (HTTP 403: {}). Confirm on EVE Metro Discord that your x-api-key is active on {}.",
                api_err, url
            )),
            400 => Err(format!(
                "EVE Metro returned HTTP 400 ({}). Verify your Character / Corp / Alliance IDs ({}).",
                api_err, used_ids
            )),
            _ => Err(format!("EVE Metro API returned HTTP {}: {}", status, api_err)),
        };
    }

    let val: Value = serde_json::from_str(&text)
        .map_err(|e| format!("EVE Metro JSON parse error ({}): {}", e, text.chars().take(120).collect::<String>()))?;

    if val.get("access").and_then(|v| v.as_bool()) == Some(false) {
        return Err(format!(
            "EVE Metro API key accepted, but access=false for [{}]. Verify which Character, Corp, or Alliance holds your EVE Metro subscription.",
            used_ids
        ));
    }

    let (edges, pochven_count) = parse_evemetro_connections_json(&val);
    Ok((edges, pochven_count, used_ids))
}

fn parse_evemetro_connections_json(val: &Value) -> (Vec<ShortcutEdge>, usize) {
    let arr = val
        .get("connections")
        .and_then(|v| v.as_array())
        .or_else(|| val.as_array())
        .or_else(|| val.get("signatures").and_then(|v| v.as_array()))
        .or_else(|| val.get("data").and_then(|v| v.as_array()));

    let Some(items) = arr else {
        return (Vec::new(), 0);
    };

    let mut edges: Vec<ShortcutEdge> = Vec::new();
    let mut seen_undirected: std::collections::HashSet<(i64, i64, String)> =
        std::collections::HashSet::new();
    let mut pochven_systems = 0usize;

    for item in items {
        // Format A (Official eve-metro-api): nested connections[].systemEdges[]
        if let Some(sys_edges) = item
            .get("systemEdges")
            .or_else(|| item.get("system_edges"))
            .or_else(|| item.get("edges"))
            .and_then(|v| v.as_array())
        {
            let from_id = json_i64(item, &["systemId", "system_id", "solarSystemId", "solar_system_id"])
                .unwrap_or(0);
            if from_id <= 0 {
                continue;
            }
            let from_name = json_str(item, &["systemName", "system_name", "solarSystemName", "name"])
                .unwrap_or_else(|| format!("Sys {}", from_id));
            if is_pochven_system_name(&from_name) {
                pochven_systems += 1;
            }
            let outer_size = json_str(item, &["shipSize", "ship_size", "max_ship_size"]).unwrap_or_default();

            for edge in sys_edges {
                let to_id = json_i64(
                    edge,
                    &[
                        "solarSystemIdDst",
                        "solar_system_id_dst",
                        "systemIdDst",
                        "target_system_id",
                        "to_system_id",
                        "out_system_id",
                    ],
                )
                .unwrap_or(0);
                if to_id <= 0 || to_id == from_id {
                    continue;
                }
                let to_name = json_str(
                    edge,
                    &[
                        "solarSystemNameDst",
                        "solar_system_name_dst",
                        "systemNameDst",
                        "target_name",
                        "to_system_name",
                        "out_system_name",
                    ],
                )
                .unwrap_or_else(|| format!("Sys {}", to_id));

                let edge_source = json_str(edge, &["edgeSource", "edge_source", "source"])
                    .unwrap_or_else(|| "trig-map".to_string());
                let sig_in = json_str(edge, &["signatureSrc", "signature_src", "in_signature", "sig_in"])
                    .unwrap_or_else(|| "—".to_string());
                let sig_out = json_str(edge, &["signatureDst", "signature_dst", "out_signature", "sig_out"])
                    .unwrap_or_else(|| "—".to_string());

                let both_pochven =
                    is_pochven_system_name(&from_name) && is_pochven_system_name(&to_name);
                let src_low = edge_source.to_lowercase();
                let is_pochven_gate = src_low.contains("gate")
                    || (both_pochven && (sig_in == "—" || sig_in.is_empty()) && (sig_out == "—" || sig_out.is_empty()));

                let dedup_sig = if is_pochven_gate {
                    "GATE".to_string()
                } else {
                    let mut pair = [sig_in.to_uppercase(), sig_out.to_uppercase()];
                    pair.sort();
                    format!("{}:{}", pair[0], pair[1])
                };
                let key = (from_id.min(to_id), from_id.max(to_id), dedup_sig);
                if !seen_undirected.insert(key) {
                    continue;
                }

                let wh_type = if is_pochven_gate {
                    "Pochven Gate".to_string()
                } else {
                    json_str(edge, &["wormholeType", "wormhole_type", "wh_type", "type"])
                        .unwrap_or_else(|| format!("Pochven WH ({})", edge_source))
                };

                let raw_size = json_str(edge, &["shipSize", "ship_size", "max_ship_size", "size"])
                    .unwrap_or_else(|| outer_size.clone());
                let max_ship_size = if is_pochven_gate {
                    "xl".to_string()
                } else if !raw_size.is_empty() {
                    normalize_ship_size(&raw_size)
                } else {
                    "large".to_string() // C729 / X450 / U372 allow up to Battleship/Orca
                };

                let mass_raw = json_str(edge, &["massStatus", "mass_status", "mass"])
                    .unwrap_or_else(|| "stable".to_string())
                    .to_lowercase();
                let mass_status = if mass_raw.contains("crit") || mass_raw.contains("verge") {
                    "critical".to_string()
                } else if mass_raw.contains("destab") || mass_raw.contains("reduc") || mass_raw.contains("shrink") {
                    "destabilized".to_string()
                } else {
                    "stable".to_string()
                };

                let life_raw = json_str(edge, &["lifetime", "timeStatus", "time_status", "status"])
                    .unwrap_or_default()
                    .to_lowercase();
                let is_eol = !is_pochven_gate
                    && (edge
                        .get("eol")
                        .or_else(|| edge.get("isEol"))
                        .or_else(|| edge.get("is_eol"))
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                        || life_raw.contains("eol")
                        || life_raw.contains("crit"));

                let rem_h = edge
                    .get("remaining_hours")
                    .or_else(|| edge.get("remainingHours"))
                    .and_then(|v| v.as_f64());

                edges.push(ShortcutEdge {
                    source_tool: "EVE-METRO".to_string(),
                    map_name: if is_pochven_gate {
                        "Pochven Highway".to_string()
                    } else {
                        format!("EVE Metro ({})", edge_source)
                    },
                    from_system_id: from_id,
                    from_system_name: from_name.clone(),
                    to_system_id: to_id,
                    to_system_name: to_name,
                    sig_in,
                    sig_out,
                    wh_type,
                    max_ship_size,
                    mass_status,
                    is_eol,
                    remaining_hours: rem_h,
                });
            }
            continue;
        }

        // Format B (Fallback): flat connection object
        let from_id = json_i64(
            item,
            &["in_system_id", "from_system_id", "source_system_id", "pochven_system_id"],
        )
        .unwrap_or(0);
        let to_id = json_i64(
            item,
            &["out_system_id", "to_system_id", "target_system_id", "kspace_system_id"],
        )
        .unwrap_or(0);
        if from_id <= 0 || to_id <= 0 || from_id == to_id {
            continue;
        }
        let from_name = json_str(item, &["in_system_name", "from_system_name", "source_name"])
            .unwrap_or_else(|| format!("Sys {}", from_id));
        let to_name = json_str(item, &["out_system_name", "to_system_name", "target_name"])
            .unwrap_or_else(|| format!("Sys {}", to_id));
        let sig_in = json_str(item, &["in_signature", "sig_in", "from_sig"]).unwrap_or_else(|| "—".to_string());
        let sig_out = json_str(item, &["out_signature", "sig_out", "to_sig"]).unwrap_or_else(|| "—".to_string());
        let wh_type = json_str(item, &["wh_type", "type"]).unwrap_or_else(|| "Pochven WH".to_string());
        let max_ship_size = normalize_ship_size(
            &json_str(item, &["max_ship_size", "ship_size", "size"]).unwrap_or_else(|| "large".to_string()),
        );
        let is_eol = item.get("eol").and_then(|v| v.as_bool()).unwrap_or(false);
        let rem_h = item.get("remaining_hours").and_then(|v| v.as_f64());

        edges.push(ShortcutEdge {
            source_tool: "EVE-METRO".to_string(),
            map_name: "EVE Metro (Pochven)".to_string(),
            from_system_id: from_id,
            from_system_name: from_name,
            to_system_id: to_id,
            to_system_name: to_name,
            sig_in,
            sig_out,
            wh_type,
            max_ship_size,
            mass_status: "stable".to_string(),
            is_eol,
            remaining_hours: rem_h,
        });
    }

    (edges, pochven_systems)
}

pub async fn fetch_evemetro_edges(
    api_url: &str,
    api_key: &str,
    identity: &EveMetroIdentity,
) -> Result<Vec<ShortcutEdge>, String> {
    let (edges, _, _) = query_evemetro_raw(api_url, api_key, identity).await?;
    Ok(edges)
}

pub async fn test_evemetro_connection(
    api_url: &str,
    api_key: &str,
    identity: &EveMetroIdentity,
) -> Result<EveMetroTestResult, String> {
    if api_key.trim().is_empty() {
        return Err("Paste your EVE Metro x-api-key first.".to_string());
    }
    let (edges, pochven_systems, used_ids) = query_evemetro_raw(api_url, api_key, identity).await?;
    Ok(EveMetroTestResult {
        ok: true,
        access: true,
        edge_count: edges.len(),
        pochven_systems,
        used_ids: used_ids.clone(),
        message: format!(
            "Connected to EVE Metro ({})! Access granted — {} Pochven systems, {} connections loaded.",
            used_ids, pochven_systems, edges.len()
        ),
    })
}

/// Converts live EVE-Scout Thera & Turnur wormholes into unified `ShortcutEdge`s.
pub fn convert_evescout_to_edges(holes: &[EveScoutWormhole]) -> Vec<ShortcutEdge> {
    holes
        .iter()
        .filter(|h| h.kspace_system_id > 0)
        .map(|h| {
            let hub_id = if h.hub_name.eq_ignore_ascii_case("Turnur") {
                TURNUR_SYSTEM_ID
            } else {
                THERA_SYSTEM_ID
            };
            ShortcutEdge {
                source_tool: "EVE-SCOUT".to_string(),
                map_name: h.hub_name.clone(),
                from_system_id: hub_id,
                from_system_name: h.hub_name.clone(),
                to_system_id: h.kspace_system_id,
                to_system_name: h.kspace_system.clone(),
                sig_in: h.in_sig.clone(),
                sig_out: h.out_sig.clone(),
                wh_type: h.wh_type.clone(),
                max_ship_size: normalize_ship_size(&h.max_ship_size),
                mass_status: "stable".to_string(),
                is_eol: h.remaining_hours > 0.0 && h.remaining_hours < 4.0,
                remaining_hours: if h.remaining_hours > 0.0 {
                    Some(h.remaining_hours)
                } else {
                    None
                },
            }
        })
        .collect()
}

/// Sample Nexum wormhole chain so you can test hybrid wormhole+stargate shortcut routing in 1 click.
pub fn build_simulated_nexum_edges() -> Vec<ShortcutEdge> {
    // 9HXQ-G (30001198) <-> J114522 (31001111) <-> 1DQ1-A (30004759)
    // Jita   (30000142) <-> J150137 (31002222) <-> ZXB-VC (30001161)
    // Amamake(30002537) <-> J150137 (31002222)
    vec![
        ShortcutEdge {
            source_tool: "SIM-NEXUM".to_string(),
            map_name: "Sim Corp Chain".to_string(),
            from_system_id: 30001198,
            from_system_name: "9HXQ-G".to_string(),
            to_system_id: 31001111,
            to_system_name: "J114522".to_string(),
            sig_in: "KXP-412".to_string(),
            sig_out: "RBT-109".to_string(),
            wh_type: "K162".to_string(),
            max_ship_size: "large".to_string(),
            mass_status: "stable".to_string(),
            is_eol: false,
            remaining_hours: Some(14.5),
        },
        ShortcutEdge {
            source_tool: "SIM-NEXUM".to_string(),
            map_name: "Sim Corp Chain".to_string(),
            from_system_id: 31001111,
            from_system_name: "J114522".to_string(),
            to_system_id: 30004759,
            to_system_name: "1DQ1-A".to_string(),
            sig_in: "MNV-882".to_string(),
            sig_out: "DQA-204".to_string(),
            wh_type: "Z060".to_string(),
            max_ship_size: "large".to_string(),
            mass_status: "stable".to_string(),
            is_eol: false,
            remaining_hours: Some(11.0),
        },
        ShortcutEdge {
            source_tool: "SIM-NEXUM".to_string(),
            map_name: "Sim Corp Chain".to_string(),
            from_system_id: 30000142,
            from_system_name: "Jita".to_string(),
            to_system_id: 31002222,
            to_system_name: "J150137".to_string(),
            sig_in: "JTA-551".to_string(),
            sig_out: "HSB-091".to_string(),
            wh_type: "B274".to_string(),
            max_ship_size: "large".to_string(),
            mass_status: "stable".to_string(),
            is_eol: false,
            remaining_hours: Some(16.0),
        },
        ShortcutEdge {
            source_tool: "SIM-NEXUM".to_string(),
            map_name: "Sim Corp Chain".to_string(),
            from_system_id: 31002222,
            from_system_name: "J150137".to_string(),
            to_system_id: 30001161,
            to_system_name: "ZXB-VC".to_string(),
            sig_in: "ZXC-773".to_string(),
            sig_out: "K162-02".to_string(),
            wh_type: "C391".to_string(),
            max_ship_size: "large".to_string(),
            mass_status: "destabilized".to_string(),
            is_eol: false,
            remaining_hours: Some(9.5),
        },
        ShortcutEdge {
            source_tool: "SIM-NEXUM".to_string(),
            map_name: "Sim Corp Chain".to_string(),
            from_system_id: 30002537,
            from_system_name: "Amamake".to_string(),
            to_system_id: 31002222,
            to_system_name: "J150137".to_string(),
            sig_in: "AMK-310".to_string(),
            sig_out: "LSW-442".to_string(),
            wh_type: "U210".to_string(),
            max_ship_size: "large".to_string(),
            mass_status: "stable".to_string(),
            is_eol: false,
            remaining_hours: Some(18.0),
        },
    ]
}

fn json_str(v: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(s) = v.get(*k).and_then(|x| x.as_str()) {
            let clean = s.trim();
            if !clean.is_empty() {
                return Some(clean.to_string());
            }
        }
    }
    None
}

fn json_i64(v: &Value, keys: &[&str]) -> Option<i64> {
    for k in keys {
        if let Some(x) = v.get(*k) {
            if let Some(n) = x.as_i64() {
                return Some(n);
            }
            if let Some(s) = x.as_str() {
                if let Ok(n) = s.trim().parse::<i64>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn json_id_string(v: &Value, keys: &[&str]) -> String {
    for k in keys {
        if let Some(x) = v.get(*k) {
            if let Some(s) = x.as_str() {
                if !s.trim().is_empty() {
                    return s.trim().to_string();
                }
            }
            if let Some(n) = x.as_i64() {
                return n.to_string();
            }
        }
    }
    String::new()
}


// --- Slice 8: Two-Way Google Sheet "Hubs & Staging" Tab Sync ---
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SheetHubRow {
    pub system_name: String,
    pub alliance_owner: String,
    pub hub_type: String,
    pub max_jump_ly: f64,
    pub has_ansiblex: bool,
    pub confidence: String,
    pub verified_utc: String,
    pub notes: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SheetHubsFetchResult {
    pub ok: bool,
    pub sheet_url: String,
    pub tab_name: String,
    pub message: String,
    pub hubs: Vec<SheetHubRow>,
}

pub async fn fetch_hubs_from_google_sheet(webapp_url: &str) -> Result<SheetHubsFetchResult, String> {
    let clean_url = webapp_url.trim();
    if clean_url.is_empty() || !clean_url.starts_with("https://") {
        return Err("Google Sheet Web App URL is not configured yet. Open Integrations -> Google Sheet Bridge to paste your /exec URL.".to_string());
    }

    let client = build_client()?;
    let body_str = serde_json::to_string(&json!({ "action": "get_hubs" })).map_err(|e| e.to_string())?;
    let resp = client
        .post(clean_url)
        .header("Content-Type", "text/plain;charset=utf-8")
        .body(body_str)
        .send()
        .await
        .map_err(|e| format!("Failed to reach Google Sheet Web App: {}", e))?;

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if text.trim_start().starts_with('<') {
        return Err(format!(
            "Google Apps Script returned HTML instead of JSON (HTTP {}). Make sure you deployed the updated Slice 8 Code.gs as a New Version with 'Who has access: Anyone'.",
            status
        ));
    }

    let val: Value = serde_json::from_str(&text).map_err(|e| {
        format!(
            "Could not parse Hubs response from Google Apps Script ({}): {}",
            e,
            text.chars().take(160).collect::<String>()
        )
    })?;

    if !val.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        let err_msg = val
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown Apps Script error (make sure you updated Code.gs to Slice 8!)");
        return Err(format!("Google Sheet error: {}", err_msg));
    }

    let mut hubs: Vec<SheetHubRow> = Vec::new();
    if let Some(arr) = val.get("hubs").and_then(|v| v.as_array()) {
        for item in arr {
            let sys = json_str(item, &["system_name"]).unwrap_or_default();
            if sys.is_empty() {
                continue;
            }
            hubs.push(SheetHubRow {
                system_name: sys,
                alliance_owner: json_str(item, &["alliance_owner"]).unwrap_or_default(),
                hub_type: json_str(item, &["hub_type"]).unwrap_or_else(|| "Alliance Staging".to_string()),
                max_jump_ly: item.get("max_jump_ly").and_then(|v| v.as_f64()).unwrap_or(0.0),
                has_ansiblex: item.get("has_ansiblex").and_then(|v| v.as_bool()).unwrap_or(false),
                confidence: json_str(item, &["confidence"]).unwrap_or_else(|| "VERIFIED".to_string()),
                verified_utc: json_str(item, &["verified_utc"]).unwrap_or_default(),
                notes: json_str(item, &["notes"]).unwrap_or_default(),
                source: json_str(item, &["source"]).unwrap_or_else(|| "Google Sheet".to_string()),
            });
        }
    } else {
        return Err("Google Sheet Web App responded without a 'hubs' list. Update Code.gs in Apps Script to the Slice 8 version (Deploy -> Manage deployments -> New version).".to_string());
    }

    Ok(SheetHubsFetchResult {
        ok: true,
        sheet_url: val.get("sheetUrl").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        tab_name: val.get("tabName").and_then(|v| v.as_str()).unwrap_or("Hubs & Staging").to_string(),
        message: val
            .get("message")
            .and_then(|v| v.as_str())
            .map(String::from)
            .unwrap_or_else(|| format!("Synced {} hubs from Google Sheet", hubs.len())),
        hubs,
    })
}

pub async fn push_hub_to_google_sheet(
    webapp_url: &str,
    hub: &SheetHubRow,
) -> Result<SheetExportResult, String> {
    let clean_url = webapp_url.trim();
    if clean_url.is_empty() || !clean_url.starts_with("https://") {
        return Err("No Google Sheet URL configured (saved locally in SQLite only).".to_string());
    }
    let payload = json!({
        "action": "upsert_hub",
        "hub": hub
    });
    send_to_sheets_webapp(clean_url, &payload, false).await
}

pub async fn delete_hub_from_google_sheet(
    webapp_url: &str,
    system_name: &str,
    alliance_owner: &str,
) -> Result<SheetExportResult, String> {
    let clean_url = webapp_url.trim();
    if clean_url.is_empty() || !clean_url.starts_with("https://") {
        return Err("No Google Sheet URL configured.".to_string());
    }
    let payload = json!({
        "action": "delete_hub",
        "system_name": system_name,
        "alliance_owner": alliance_owner
    });
    send_to_sheets_webapp(clean_url, &payload, false).await
}
