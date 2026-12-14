use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::eft::{
    ammo_profile, evaluate_applied_dps, parse_eft_block_with_ammo, AmmoRecommendation, ParsedFit,
};
use super::sde_seed::seed_sde_hulls;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Doctrine {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub active_ammo_override: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedFit {
    pub id: i64,
    pub hull_name: String,
    pub fit_name: String,
    pub ship_class: String,
    pub role: String,
    pub weapon_type: String,
    pub loaded_ammo: String,
    pub available_ammo: Vec<String>,
    pub dps: f64,
    pub alpha: f64,
    pub optimal_m: f64,
    pub falloff_m: f64,
    pub tracking: f64,
    pub explosion_vel: f64,
    pub explosion_rad: f64,
    pub rep_hps: f64,
    pub web_range_m: f64,
    pub paint_range_m: f64,
    pub ehp_est: f64,
    pub eft_raw: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctrineFitEntry {
    pub doctrine_id: i64,
    pub fit: SavedFit,
    pub target_count: i64,
    pub variant_tag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctrineSummary {
    pub doctrine: Doctrine,
    pub entries: Vec<DoctrineFitEntry>,
    pub doctrine_ammo_options: Vec<String>,
    pub total_ships: i64,
    pub saved_fit_variants: i64,
    pub total_dps: f64,
    pub total_alpha: f64,
    pub total_rep_hps: f64,
    pub avg_optimal_m: f64,
    pub avg_falloff_m: f64,
    pub avg_tracking: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SdeHullInfo {
    pub hull_name: String,
    pub ship_class: String,
    pub default_role: String,
    pub sig_radius: f64,
    pub base_ehp: f64,
    pub base_dps: f64,
    pub optimal_m: f64,
    pub falloff_m: f64,
    pub tracking: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PilotIntel {
    pub pilot_name: String,
    pub character_id: i64,
    pub corporation_id: i64,
    pub alliance_id: i64,
    pub faction_id: i64,
    pub corp_ticker: String,
    pub alliance_ticker: String,
    pub danger_ratio: i64,
    pub gang_ratio: i64,
    pub ships_destroyed: i64,
    pub ships_lost: i64,
    pub avg_loss_isk_m: f64,
    pub tags: Vec<String>,
    pub updated_epoch: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SsoAuthRecord {
    pub client_id: String,
    pub character_id: i64,
    pub character_name: String,
    pub corporation_id: i64,
    pub alliance_id: i64,
    pub faction_id: i64,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BlueStandingsPool {
    pub character_ids: HashSet<i64>,
    pub corp_ids: HashSet<i64>,
    pub alliance_ids: HashSet<i64>,
    pub faction_ids: HashSet<i64>,
    pub last_sync_epoch: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueStandingRow {
    pub contact_id: i64,
    pub contact_type: String, // "character" | "corporation" | "alliance" | "faction"
    pub standing: f64,
    pub source: String, // "character" | "corporation" | "alliance" | "self"
}

pub fn init_database(db_path: &Path) -> Result<Connection, String> {
    let conn = Connection::open(db_path).map_err(|e| format!("Failed to open DB: {}", e))?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .map_err(|e| e.to_string())?;

    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS sde_hulls (
            hull_name TEXT PRIMARY KEY,
            ship_class TEXT NOT NULL,
            default_role TEXT NOT NULL,
            sig_radius REAL NOT NULL,
            base_ehp REAL NOT NULL,
            base_dps REAL NOT NULL,
            optimal_m REAL NOT NULL,
            falloff_m REAL NOT NULL,
            tracking REAL NOT NULL
        );

        CREATE TABLE IF NOT EXISTS doctrines (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE,
            description TEXT NOT NULL DEFAULT '',
            active_ammo_override TEXT NOT NULL DEFAULT ''
        );

        CREATE TABLE IF NOT EXISTS fits (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            hull_name TEXT NOT NULL,
            fit_name TEXT NOT NULL,
            ship_class TEXT NOT NULL DEFAULT 'Unknown',
            role TEXT NOT NULL,
            weapon_type TEXT NOT NULL,
            loaded_ammo TEXT NOT NULL DEFAULT 'Standard',
            available_ammo_json TEXT NOT NULL DEFAULT '[]',
            dps REAL NOT NULL DEFAULT 0,
            alpha REAL NOT NULL DEFAULT 0,
            optimal_m REAL NOT NULL DEFAULT 0,
            falloff_m REAL NOT NULL DEFAULT 0,
            tracking REAL NOT NULL DEFAULT 0,
            explosion_vel REAL NOT NULL DEFAULT 0,
            explosion_rad REAL NOT NULL DEFAULT 0,
            rep_hps REAL NOT NULL DEFAULT 0,
            web_range_m REAL NOT NULL DEFAULT 0,
            paint_range_m REAL NOT NULL DEFAULT 0,
            ehp_est REAL NOT NULL DEFAULT 30000,
            eft_raw TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS doctrine_fits (
            doctrine_id INTEGER NOT NULL,
            fit_id INTEGER NOT NULL,
            target_count INTEGER NOT NULL DEFAULT 0,
            variant_tag TEXT NOT NULL DEFAULT 'CORE',
            PRIMARY KEY (doctrine_id, fit_id),
            FOREIGN KEY (doctrine_id) REFERENCES doctrines(id) ON DELETE CASCADE,
            FOREIGN KEY (fit_id) REFERENCES fits(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS pilot_intel (
            pilot_name TEXT PRIMARY KEY COLLATE NOCASE,
            character_id INTEGER NOT NULL DEFAULT 0,
            corporation_id INTEGER NOT NULL DEFAULT 0,
            alliance_id INTEGER NOT NULL DEFAULT 0,
            faction_id INTEGER NOT NULL DEFAULT 0,
            corp_ticker TEXT NOT NULL DEFAULT '',
            alliance_ticker TEXT NOT NULL DEFAULT '',
            danger_ratio INTEGER NOT NULL DEFAULT 0,
            gang_ratio INTEGER NOT NULL DEFAULT 0,
            ships_destroyed INTEGER NOT NULL DEFAULT 0,
            ships_lost INTEGER NOT NULL DEFAULT 0,
            avg_loss_isk_m REAL NOT NULL DEFAULT 0,
            tags_json TEXT NOT NULL DEFAULT '[]',
            updated_epoch INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS app_settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS sso_auth (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            client_id TEXT NOT NULL,
            character_id INTEGER NOT NULL,
            character_name TEXT NOT NULL,
            corporation_id INTEGER NOT NULL DEFAULT 0,
            alliance_id INTEGER NOT NULL DEFAULT 0,
            faction_id INTEGER NOT NULL DEFAULT 0,
            access_token TEXT NOT NULL,
            refresh_token TEXT NOT NULL,
            expires_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS blue_standings (
            contact_id INTEGER NOT NULL,
            contact_type TEXT NOT NULL,
            standing REAL NOT NULL,
            source TEXT NOT NULL,
            PRIMARY KEY (contact_id, contact_type)
        );
        CREATE TABLE IF NOT EXISTS eve_regions (
            region_id INTEGER PRIMARY KEY,
            region_name TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS eve_systems (
            system_id INTEGER PRIMARY KEY,
            system_name TEXT NOT NULL COLLATE NOCASE,
            region_id INTEGER NOT NULL DEFAULT 0,
            region_name TEXT NOT NULL DEFAULT '',
            security_status REAL NOT NULL DEFAULT 0.0,
            pos_x REAL NOT NULL DEFAULT 0.0,
            pos_y REAL NOT NULL DEFAULT 0.0,
            pos_z REAL NOT NULL DEFAULT 0.0,
            has_coords INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS scout_observations (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            system_name TEXT NOT NULL COLLATE NOCASE,
            system_id INTEGER NOT NULL DEFAULT 0,
            region_name TEXT NOT NULL DEFAULT '',
            reserve_isk_m REAL NOT NULL DEFAULT 0.0,
            main_isk_m REAL NOT NULL DEFAULT 0.0,
            observer TEXT NOT NULL DEFAULT 'Scout',
            notes TEXT NOT NULL DEFAULT '',
            source TEXT NOT NULL DEFAULT 'In-Game / Agency',
            confidence TEXT NOT NULL DEFAULT 'VERIFIED',
            observed_epoch INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS recorded_hubs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            system_name TEXT NOT NULL COLLATE NOCASE,
            system_id INTEGER NOT NULL DEFAULT 0,
            region_name TEXT NOT NULL DEFAULT '',
            pos_x REAL NOT NULL DEFAULT 0.0,
            pos_y REAL NOT NULL DEFAULT 0.0,
            pos_z REAL NOT NULL DEFAULT 0.0,
            has_coords INTEGER NOT NULL DEFAULT 0,
            alliance_owner TEXT NOT NULL DEFAULT '' COLLATE NOCASE,
            hub_type TEXT NOT NULL DEFAULT 'Alliance Staging',
            max_jump_ly REAL NOT NULL DEFAULT 0.0,
            has_ansiblex INTEGER NOT NULL DEFAULT 0,
            confidence TEXT NOT NULL DEFAULT 'VERIFIED',
            verified_utc TEXT NOT NULL DEFAULT '',
            notes TEXT NOT NULL DEFAULT '',
            source TEXT NOT NULL DEFAULT 'Local',
            updated_epoch INTEGER NOT NULL DEFAULT 0,
            UNIQUE(system_name, alliance_owner)
        );

        CREATE TABLE IF NOT EXISTS npc_snapshot_runs (
            snapshot_epoch INTEGER PRIMARY KEY
        );

        CREATE TABLE IF NOT EXISTS npc_kill_snapshots (
            snapshot_epoch INTEGER NOT NULL,
            system_id INTEGER NOT NULL,
            npc_kills INTEGER NOT NULL,
            PRIMARY KEY (snapshot_epoch, system_id),
            FOREIGN KEY (snapshot_epoch) REFERENCES npc_snapshot_runs(snapshot_epoch) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS alliance_audit_cache (
            alliance_id INTEGER PRIMARY KEY,
            alliance_name TEXT NOT NULL DEFAULT '',
            report_json TEXT NOT NULL,
            updated_epoch INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS eve_type_meta (
            type_id INTEGER PRIMARY KEY,
            type_name TEXT NOT NULL,
            group_id INTEGER NOT NULL DEFAULT 0,
            group_name TEXT NOT NULL DEFAULT ''
        );

        CREATE TABLE IF NOT EXISTS alliance_km_cache (
            killmail_id INTEGER PRIMARY KEY,
            timestamp_epoch INTEGER NOT NULL,
            solar_system_id INTEGER NOT NULL,
            total_value_isk REAL NOT NULL DEFAULT 0.0,
            is_solo INTEGER NOT NULL DEFAULT 0,
            victim_alliance_id INTEGER NOT NULL DEFAULT 0,
            victim_corp_id INTEGER NOT NULL DEFAULT 0,
            victim_char_id INTEGER NOT NULL DEFAULT 0,
            victim_ship_type_id INTEGER NOT NULL DEFAULT 0,
            fit_items_json TEXT NOT NULL DEFAULT '[]',
            attackers_json TEXT NOT NULL DEFAULT '[]'
        );

        CREATE INDEX IF NOT EXISTS idx_eve_systems_name ON eve_systems(system_name);
        CREATE INDEX IF NOT EXISTS idx_eve_systems_region ON eve_systems(region_id);
        CREATE INDEX IF NOT EXISTS idx_npc_kill_snapshots_epoch ON npc_kill_snapshots(snapshot_epoch);
        CREATE INDEX IF NOT EXISTS idx_alliance_km_ts ON alliance_km_cache(timestamp_epoch);
",
    )
    .map_err(|e| format!("Failed to initialize schema: {}", e))?;

    // Safe idempotent migrations for existing Slice 2 / Slice 3 databases
    let _ = conn.execute(
        "ALTER TABLE fits ADD COLUMN available_ammo_json TEXT NOT NULL DEFAULT '[]'",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE doctrines ADD COLUMN active_ammo_override TEXT NOT NULL DEFAULT ''",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE doctrine_fits ADD COLUMN variant_tag TEXT NOT NULL DEFAULT 'CORE'",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE pilot_intel ADD COLUMN corporation_id INTEGER NOT NULL DEFAULT 0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE pilot_intel ADD COLUMN alliance_id INTEGER NOT NULL DEFAULT 0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE pilot_intel ADD COLUMN faction_id INTEGER NOT NULL DEFAULT 0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE eve_systems ADD COLUMN pos_x REAL NOT NULL DEFAULT 0.0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE eve_systems ADD COLUMN pos_y REAL NOT NULL DEFAULT 0.0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE eve_systems ADD COLUMN pos_z REAL NOT NULL DEFAULT 0.0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE eve_systems ADD COLUMN has_coords INTEGER NOT NULL DEFAULT 0",
        [],
    );

    seed_sde_hulls(&conn).map_err(|e| format!("Failed to seed SDE hulls: {}", e))?;
    backfill_cargo_ammo(&conn);

    let doc_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM doctrines", [], |r| r.get(0))
        .unwrap_or(0);
    if doc_count == 0 {
        let _ = conn.execute(
            "INSERT OR IGNORE INTO doctrines (name, description) VALUES (?1, ?2)",
            params!["Starter Skirmish", "Default doctrine — paste your EFT fits here"],
        );
    }

    Ok(conn)
}

pub fn get_setting(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM app_settings WHERE key = ?1",
        params![key],
        |r| r.get(0),
    )
    .ok()
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT OR REPLACE INTO app_settings (key, value) VALUES (?1, ?2)",
        params![key, value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// --- SSO Auth & Blue Standings Persistence ---
pub fn load_sso_auth(conn: &Connection) -> Option<SsoAuthRecord> {
    conn.query_row(
        "SELECT client_id, character_id, character_name, corporation_id, alliance_id, faction_id,
                access_token, refresh_token, expires_at
         FROM sso_auth WHERE id = 1",
        [],
        |r| {
            Ok(SsoAuthRecord {
                client_id: r.get(0)?,
                character_id: r.get(1)?,
                character_name: r.get(2)?,
                corporation_id: r.get(3)?,
                alliance_id: r.get(4)?,
                faction_id: r.get(5)?,
                access_token: r.get(6)?,
                refresh_token: r.get(7)?,
                expires_at: r.get(8)?,
            })
        },
    )
    .ok()
}

pub fn save_sso_auth(conn: &Connection, auth: &SsoAuthRecord) -> Result<(), String> {
    conn.execute(
        "INSERT OR REPLACE INTO sso_auth (
            id, client_id, character_id, character_name, corporation_id, alliance_id, faction_id,
            access_token, refresh_token, expires_at
         ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            auth.client_id,
            auth.character_id,
            auth.character_name,
            auth.corporation_id,
            auth.alliance_id,
            auth.faction_id,
            auth.access_token,
            auth.refresh_token,
            auth.expires_at
        ],
    )
    .map_err(|e| format!("Failed to save SSO auth: {}", e))?;
    Ok(())
}

pub fn clear_sso_auth(conn: &Connection) -> Result<(), String> {
    conn.execute("DELETE FROM sso_auth WHERE id = 1", [])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM blue_standings", [])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn replace_blue_standings(
    conn: &Connection,
    rows: &[BlueStandingRow],
    sync_epoch: i64,
) -> Result<BlueStandingsPool, String> {
    conn.execute("DELETE FROM blue_standings", [])
        .map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "INSERT OR REPLACE INTO blue_standings (contact_id, contact_type, standing, source)
             VALUES (?1, ?2, ?3, ?4)",
        )
        .map_err(|e| e.to_string())?;

    for row in rows {
        stmt.execute(params![
            row.contact_id,
            row.contact_type,
            row.standing,
            row.source
        ])
        .map_err(|e| e.to_string())?;
    }
    let _ = set_setting(conn, "blue_standings_sync_epoch", &sync_epoch.to_string());
    load_blue_standings_pool(conn)
}

pub fn load_blue_standings_pool(conn: &Connection) -> Result<BlueStandingsPool, String> {
    let mut pool = BlueStandingsPool::default();
    pool.last_sync_epoch = get_setting(conn, "blue_standings_sync_epoch")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);

    let mut stmt = conn
        .prepare("SELECT contact_id, contact_type FROM blue_standings WHERE standing > 0.0")
        .map_err(|e| e.to_string())?;
    let mapped = stmt
        .query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?;

    for row in mapped.flatten() {
        match row.1.as_str() {
            "character" => {
                pool.character_ids.insert(row.0);
            }
            "corporation" => {
                pool.corp_ids.insert(row.0);
            }
            "alliance" => {
                pool.alliance_ids.insert(row.0);
            }
            "faction" => {
                pool.faction_ids.insert(row.0);
            }
            _ => {}
        }
    }
    Ok(pool)
}

pub fn lookup_sde_hull(conn: &Connection, hull_name: &str) -> Option<SdeHullInfo> {
    conn.query_row(
        "SELECT hull_name, ship_class, default_role, sig_radius, base_ehp, base_dps, optimal_m, falloff_m, tracking
         FROM sde_hulls WHERE lower(hull_name) = lower(?1)",
        params![hull_name.trim()],
        |r| {
            Ok(SdeHullInfo {
                hull_name: r.get(0)?,
                ship_class: r.get(1)?,
                default_role: r.get(2)?,
                sig_radius: r.get(3)?,
                base_ehp: r.get(4)?,
                base_dps: r.get(5)?,
                optimal_m: r.get(6)?,
                falloff_m: r.get(7)?,
                tracking: r.get(8)?,
            })
        },
    )
    .ok()
}

pub fn get_cached_pilot_intel(conn: &Connection, pilot_name: &str) -> Option<PilotIntel> {
    conn.query_row(
        "SELECT pilot_name, character_id, corporation_id, alliance_id, faction_id,
                corp_ticker, alliance_ticker,
                danger_ratio, gang_ratio, ships_destroyed, ships_lost, avg_loss_isk_m, tags_json, updated_epoch
         FROM pilot_intel WHERE lower(pilot_name) = lower(?1)",
        params![pilot_name.trim()],
        |r| {
            let tags_json: String = r.get(12)?;
            let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
            Ok(PilotIntel {
                pilot_name: r.get(0)?,
                character_id: r.get(1)?,
                corporation_id: r.get(2)?,
                alliance_id: r.get(3)?,
                faction_id: r.get(4)?,
                corp_ticker: r.get(5)?,
                alliance_ticker: r.get(6)?,
                danger_ratio: r.get(7)?,
                gang_ratio: r.get(8)?,
                ships_destroyed: r.get(9)?,
                ships_lost: r.get(10)?,
                avg_loss_isk_m: r.get(11)?,
                tags,
                updated_epoch: r.get(13)?,
            })
        },
    )
    .ok()
}

pub fn upsert_pilot_intel(conn: &Connection, intel: &PilotIntel) -> Result<(), String> {
    let tags_json = serde_json::to_string(&intel.tags).unwrap_or_else(|_| "[]".to_string());
    conn.execute(
        "INSERT OR REPLACE INTO pilot_intel (
            pilot_name, character_id, corporation_id, alliance_id, faction_id,
            corp_ticker, alliance_ticker,
            danger_ratio, gang_ratio, ships_destroyed, ships_lost, avg_loss_isk_m, tags_json, updated_epoch
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            intel.pilot_name,
            intel.character_id,
            intel.corporation_id,
            intel.alliance_id,
            intel.faction_id,
            intel.corp_ticker,
            intel.alliance_ticker,
            intel.danger_ratio,
            intel.gang_ratio,
            intel.ships_destroyed,
            intel.ships_lost,
            intel.avg_loss_isk_m,
            tags_json,
            intel.updated_epoch
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn backfill_cargo_ammo(conn: &Connection) {
    let mut rows_to_fix: Vec<(i64, String, String)> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT id, eft_raw, loaded_ammo FROM fits WHERE available_ammo_json = '[]' OR available_ammo_json = ''",
    ) {
        if let Ok(mapped) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        }) {
            for r in mapped.flatten() {
                rows_to_fix.push(r);
            }
        }
    }

    for (id, eft_raw, loaded_ammo) in rows_to_fix {
        let ov = if loaded_ammo.is_empty() || loaded_ammo == "Standard" {
            None
        } else {
            Some(loaded_ammo.as_str())
        };
        if let Ok(parsed) = parse_eft_block_with_ammo(conn, &eft_raw, ov) {
            let ammo_json = serde_json::to_string(&parsed.available_ammo)
                .unwrap_or_else(|_| "[]".to_string());
            let _ = conn.execute(
                "UPDATE fits SET available_ammo_json = ?1, loaded_ammo = ?2, dps = ?3, alpha = ?4,
                 optimal_m = ?5, falloff_m = ?6, tracking = ?7, explosion_vel = ?8, explosion_rad = ?9
                 WHERE id = ?10",
                params![
                    ammo_json,
                    parsed.loaded_ammo,
                    parsed.dps,
                    parsed.alpha,
                    parsed.optimal_m,
                    parsed.falloff_m,
                    parsed.tracking,
                    parsed.explosion_vel,
                    parsed.explosion_rad,
                    id
                ],
            );
        }
    }
}

pub fn list_doctrines(conn: &Connection) -> Result<Vec<Doctrine>, String> {
    let mut stmt = conn
        .prepare("SELECT id, name, description, active_ammo_override FROM doctrines ORDER BY name ASC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(Doctrine {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                active_ammo_override: row.get(3)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

pub fn create_doctrine(conn: &Connection, name: &str, description: &str) -> Result<Doctrine, String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("Doctrine name cannot be empty.".to_string());
    }
    conn.execute(
        "INSERT INTO doctrines (name, description, active_ammo_override) VALUES (?1, ?2, '')",
        params![clean, description.trim()],
    )
    .map_err(|e| format!("Could not create doctrine (name may already exist): {}", e))?;
    let id = conn.last_insert_rowid();
    Ok(Doctrine {
        id,
        name: clean.to_string(),
        description: description.trim().to_string(),
        active_ammo_override: String::new(),
    })
}

pub fn delete_doctrine(conn: &Connection, doctrine_id: i64) -> Result<(), String> {
    conn.execute("DELETE FROM doctrines WHERE id = ?1", params![doctrine_id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn save_fit_to_doctrine(
    conn: &Connection,
    fit: &ParsedFit,
    doctrine_id: Option<i64>,
    target_count: i64,
    variant_tag: &str,
) -> Result<SavedFit, String> {
    let ammo_json =
        serde_json::to_string(&fit.available_ammo).unwrap_or_else(|_| "[]".to_string());

    conn.execute(
        "INSERT INTO fits (
            hull_name, fit_name, ship_class, role, weapon_type, loaded_ammo, available_ammo_json,
            dps, alpha, optimal_m, falloff_m, tracking, explosion_vel, explosion_rad,
            rep_hps, web_range_m, paint_range_m, ehp_est, eft_raw
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
        params![
            fit.hull_name,
            fit.fit_name,
            fit.ship_class,
            fit.role,
            fit.weapon_type,
            fit.loaded_ammo,
            ammo_json,
            fit.dps,
            fit.alpha,
            fit.optimal_m,
            fit.falloff_m,
            fit.tracking,
            fit.explosion_vel,
            fit.explosion_rad,
            fit.rep_hps,
            fit.web_range_m,
            fit.paint_range_m,
            fit.ehp_est,
            fit.eft_raw
        ],
    )
    .map_err(|e| format!("Failed to save fit: {}", e))?;

    let fit_id = conn.last_insert_rowid();

    if let Some(d_id) = doctrine_id {
        let count = target_count.max(0);
        let tag = normalize_variant_tag(variant_tag);
        conn.execute(
            "INSERT OR REPLACE INTO doctrine_fits (doctrine_id, fit_id, target_count, variant_tag)
             VALUES (?1, ?2, ?3, ?4)",
            params![d_id, fit_id, count, tag],
        )
        .map_err(|e| format!("Failed to link fit to doctrine: {}", e))?;
    }

    Ok(SavedFit {
        id: fit_id,
        hull_name: fit.hull_name.clone(),
        fit_name: fit.fit_name.clone(),
        ship_class: fit.ship_class.clone(),
        role: fit.role.clone(),
        weapon_type: fit.weapon_type.clone(),
        loaded_ammo: fit.loaded_ammo.clone(),
        available_ammo: fit.available_ammo.clone(),
        dps: fit.dps,
        alpha: fit.alpha,
        optimal_m: fit.optimal_m,
        falloff_m: fit.falloff_m,
        tracking: fit.tracking,
        explosion_vel: fit.explosion_vel,
        explosion_rad: fit.explosion_rad,
        rep_hps: fit.rep_hps,
        web_range_m: fit.web_range_m,
        paint_range_m: fit.paint_range_m,
        ehp_est: fit.ehp_est,
        eft_raw: fit.eft_raw.clone(),
    })
}

fn normalize_variant_tag(tag: &str) -> &'static str {
    match tag.trim().to_uppercase().as_str() {
        "OPT" | "OPTIMAL" => "OPT",
        "META" => "META",
        "FLEX" | "ALT" => "FLEX",
        _ => "CORE",
    }
}

pub fn set_fit_ammo(conn: &Connection, fit_id: i64, ammo_name: &str) -> Result<SavedFit, String> {
    let eft_raw: String = conn
        .query_row("SELECT eft_raw FROM fits WHERE id = ?1", params![fit_id], |r| r.get(0))
        .map_err(|e| format!("Fit not found: {}", e))?;

    let recalc = parse_eft_block_with_ammo(conn, &eft_raw, Some(ammo_name))?;
    let ammo_json =
        serde_json::to_string(&recalc.available_ammo).unwrap_or_else(|_| "[]".to_string());

    conn.execute(
        "UPDATE fits SET loaded_ammo = ?1, available_ammo_json = ?2, dps = ?3, alpha = ?4,
         optimal_m = ?5, falloff_m = ?6, tracking = ?7, explosion_vel = ?8, explosion_rad = ?9
         WHERE id = ?10",
        params![
            recalc.loaded_ammo,
            ammo_json,
            recalc.dps,
            recalc.alpha,
            recalc.optimal_m,
            recalc.falloff_m,
            recalc.tracking,
            recalc.explosion_vel,
            recalc.explosion_rad,
            fit_id
        ],
    )
    .map_err(|e| e.to_string())?;

    Ok(SavedFit {
        id: fit_id,
        hull_name: recalc.hull_name,
        fit_name: recalc.fit_name,
        ship_class: recalc.ship_class,
        role: recalc.role,
        weapon_type: recalc.weapon_type,
        loaded_ammo: recalc.loaded_ammo,
        available_ammo: recalc.available_ammo,
        dps: recalc.dps,
        alpha: recalc.alpha,
        optimal_m: recalc.optimal_m,
        falloff_m: recalc.falloff_m,
        tracking: recalc.tracking,
        explosion_vel: recalc.explosion_vel,
        explosion_rad: recalc.explosion_rad,
        rep_hps: recalc.rep_hps,
        web_range_m: recalc.web_range_m,
        paint_range_m: recalc.paint_range_m,
        ehp_est: recalc.ehp_est,
        eft_raw: recalc.eft_raw,
    })
}

pub fn set_doctrine_ammo(
    conn: &Connection,
    doctrine_id: i64,
    ammo_name: &str,
) -> Result<DoctrineSummary, String> {
    let clean = ammo_name.trim();
    conn.execute(
        "UPDATE doctrines SET active_ammo_override = ?1 WHERE id = ?2",
        params![clean, doctrine_id],
    )
    .map_err(|e| e.to_string())?;

    let summary = get_doctrine_summary(conn, doctrine_id)?;
    if !clean.is_empty() {
        for entry in &summary.entries {
            if entry
                .fit
                .available_ammo
                .iter()
                .any(|a| a.eq_ignore_ascii_case(clean))
            {
                let _ = set_fit_ammo(conn, entry.fit.id, clean);
            }
        }
    }

    get_doctrine_summary(conn, doctrine_id)
}

pub fn recommend_doctrine_ammo(
    conn: &Connection,
    doctrine_id: i64,
    target_range_km: f64,
    target_profile: &str,
    enemy_tank: &str,
) -> Result<Vec<AmmoRecommendation>, String> {
    let summary = get_doctrine_summary(conn, doctrine_id)?;
    if summary.doctrine_ammo_options.is_empty() {
        return Ok(Vec::new());
    }

    let range_m = (target_range_km.max(0.5)) * 1000.0;
    let (sig_m, ang_vel, speed_ms) = match target_profile {
        "frigate" => (40.0, 0.14, 1800.0),
        "bc_bs" => (290.0, 0.012, 420.0),
        _ => (125.0, 0.045, 950.0),
    };

    let has_active_dps = summary
        .entries
        .iter()
        .any(|e| e.fit.role != "Logi" && e.target_count > 0);

    let mut recs: Vec<AmmoRecommendation> = Vec::new();

    for ammo in &summary.doctrine_ammo_options {
        let mut total_applied_dps = 0.0;
        let mut weighted_hit_pct = 0.0;
        let mut weighted_range = 0.0;
        let mut matching_ships = 0.0;

        for entry in &summary.entries {
            if entry.fit.role == "Logi" {
                continue;
            }
            let c = if has_active_dps {
                if entry.target_count <= 0 {
                    continue;
                }
                entry.target_count as f64
            } else {
                1.0
            };

            let carries_ammo = entry
                .fit
                .available_ammo
                .iter()
                .any(|a| a.eq_ignore_ascii_case(ammo));

            let sim_fit = if carries_ammo {
                parse_eft_block_with_ammo(conn, &entry.fit.eft_raw, Some(ammo)).ok()
            } else {
                None
            };

            if let Some(sf) = sim_fit {
                let (applied, hit_pct) =
                    evaluate_applied_dps(&sf, range_m, sig_m, ang_vel, speed_ms, enemy_tank);
                total_applied_dps += applied * c;
                weighted_hit_pct += hit_pct * c;
                weighted_range += (sf.optimal_m + sf.falloff_m) * c;
                matching_ships += c;
            }
        }

        if matching_ships > 0.0 {
            let avg_hit = (weighted_hit_pct / matching_ships).round();
            let avg_range = (weighted_range / matching_ships).round();
            let prof = ammo_profile(ammo);

            let mode_prefix = if !has_active_dps { "Standby preview • " } else { "" };
            let reason = if total_applied_dps <= 1.0 {
                format!("{}Out of range / zero application", mode_prefix)
            } else {
                let tank_note = match (enemy_tank, prof.damage_type.as_str()) {
                    ("shield", "EM") | ("shield", "EM/Therm") => " • Hits Shield Hole",
                    ("armor", "Explosive") | ("armor", "Exp/Kin") => " • Hits Armor Hole",
                    _ => "",
                };
                format!(
                    "{}{:.0}% app • Opt+Fall {:.1} km{}",
                    mode_prefix,
                    avg_hit,
                    avg_range / 1000.0,
                    tank_note
                )
            };

            recs.push(AmmoRecommendation {
                ammo_name: ammo.clone(),
                applied_dps: total_applied_dps.round(),
                hit_chance_pct: avg_hit,
                damage_type: prof.damage_type,
                effective_range_m: avg_range,
                reason,
            });
        }
    }

    recs.sort_by(|a, b| {
        b.applied_dps
            .partial_cmp(&a.applied_dps)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    Ok(recs)
}

pub fn update_doctrine_fit_count(
    conn: &Connection,
    doctrine_id: i64,
    fit_id: i64,
    target_count: i64,
) -> Result<(), String> {
    let clamped = target_count.max(0);
    conn.execute(
        "UPDATE doctrine_fits SET target_count = ?1 WHERE doctrine_id = ?2 AND fit_id = ?3",
        params![clamped, doctrine_id, fit_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn set_doctrine_fit_variant(
    conn: &Connection,
    doctrine_id: i64,
    fit_id: i64,
    variant_tag: &str,
) -> Result<(), String> {
    let tag = normalize_variant_tag(variant_tag);
    conn.execute(
        "UPDATE doctrine_fits SET variant_tag = ?1 WHERE doctrine_id = ?2 AND fit_id = ?3",
        params![tag, doctrine_id, fit_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn reset_doctrine_counts(conn: &Connection, doctrine_id: i64) -> Result<(), String> {
    conn.execute(
        "UPDATE doctrine_fits SET target_count = 0 WHERE doctrine_id = ?1",
        params![doctrine_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn remove_fit_from_doctrine(
    conn: &Connection,
    doctrine_id: i64,
    fit_id: i64,
) -> Result<(), String> {
    conn.execute(
        "DELETE FROM doctrine_fits WHERE doctrine_id = ?1 AND fit_id = ?2",
        params![doctrine_id, fit_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn get_doctrine_summary(conn: &Connection, doctrine_id: i64) -> Result<DoctrineSummary, String> {
    let doctrine = conn
        .query_row(
            "SELECT id, name, description, active_ammo_override FROM doctrines WHERE id = ?1",
            params![doctrine_id],
            |r| {
                Ok(Doctrine {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    active_ammo_override: r.get(3)?,
                })
            },
        )
        .map_err(|e| format!("Doctrine not found: {}", e))?;

    let mut stmt = conn
        .prepare(
            "SELECT df.target_count, df.variant_tag,
                    f.id, f.hull_name, f.fit_name, f.ship_class, f.role, f.weapon_type, f.loaded_ammo, f.available_ammo_json,
                    f.dps, f.alpha, f.optimal_m, f.falloff_m, f.tracking,
                    f.explosion_vel, f.explosion_rad, f.rep_hps, f.web_range_m, f.paint_range_m, f.ehp_est, f.eft_raw
             FROM doctrine_fits df
             JOIN fits f ON f.id = df.fit_id
             WHERE df.doctrine_id = ?1
             ORDER BY
               CASE df.variant_tag
                 WHEN 'CORE' THEN 0
                 WHEN 'OPT' THEN 1
                 WHEN 'META' THEN 2
                 ELSE 3
               END ASC,
               f.role ASC,
               f.hull_name ASC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(params![doctrine_id], |r| {
            let target_count: i64 = r.get(0)?;
            let variant_tag: String = r.get(1)?;
            let ammo_json: String = r.get(9)?;
            let available_ammo: Vec<String> =
                serde_json::from_str(&ammo_json).unwrap_or_default();
            let fit = SavedFit {
                id: r.get(2)?,
                hull_name: r.get(3)?,
                fit_name: r.get(4)?,
                ship_class: r.get(5)?,
                role: r.get(6)?,
                weapon_type: r.get(7)?,
                loaded_ammo: r.get(8)?,
                available_ammo,
                dps: r.get(10)?,
                alpha: r.get(11)?,
                optimal_m: r.get(12)?,
                falloff_m: r.get(13)?,
                tracking: r.get(14)?,
                explosion_vel: r.get(15)?,
                explosion_rad: r.get(16)?,
                rep_hps: r.get(17)?,
                web_range_m: r.get(18)?,
                paint_range_m: r.get(19)?,
                ehp_est: r.get(20)?,
                eft_raw: r.get(21)?,
            };
            Ok(DoctrineFitEntry {
                doctrine_id,
                fit,
                target_count,
                variant_tag,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut entries = Vec::new();
    let mut doctrine_ammo_options: Vec<String> = Vec::new();
    let mut total_ships: i64 = 0;
    let mut total_dps = 0.0;
    let mut total_alpha = 0.0;
    let mut total_rep_hps = 0.0;
    let mut dps_ships_weight = 0.0;
    let mut sum_opt = 0.0;
    let mut sum_fall = 0.0;
    let mut sum_trk = 0.0;

    for row in rows {
        let entry = row.map_err(|e| e.to_string())?;
        let c = entry.target_count.max(0) as f64;
        total_ships += entry.target_count.max(0);
        total_dps += entry.fit.dps * c;
        total_alpha += entry.fit.alpha * c;
        total_rep_hps += entry.fit.rep_hps * c;

        if entry.fit.role != "Logi" && entry.fit.dps > 0.0 {
            if c > 0.0 {
                dps_ships_weight += c;
                sum_opt += entry.fit.optimal_m * c;
                sum_fall += entry.fit.falloff_m * c;
                sum_trk += entry.fit.tracking * c;
            }
            for a in &entry.fit.available_ammo {
                if !doctrine_ammo_options
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(a))
                {
                    doctrine_ammo_options.push(a.clone());
                }
            }
        }
        entries.push(entry);
    }

    let (avg_optimal_m, avg_falloff_m, avg_tracking) = if dps_ships_weight > 0.0 {
        (
            (sum_opt / dps_ships_weight).round(),
            (sum_fall / dps_ships_weight).round(),
            ((sum_trk / dps_ships_weight) * 1000.0).round() / 1000.0,
        )
    } else {
        (0.0, 0.0, 0.0)
    };

    let saved_fit_variants = entries.len() as i64;

    Ok(DoctrineSummary {
        doctrine,
        entries,
        doctrine_ammo_options,
        total_ships,
        saved_fit_variants,
        total_dps: total_dps.round(),
        total_alpha: total_alpha.round(),
        total_rep_hps: total_rep_hps.round(),
        avg_optimal_m,
        avg_falloff_m,
        avg_tracking,
    })
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedRegion {
    pub region_id: i64,
    pub region_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedSystem {
    pub system_id: i64,
    pub system_name: String,
    pub region_id: i64,
    pub region_name: String,
    pub security_status: f64,
    pub pos_x: f64,
    pub pos_y: f64,
    pub pos_z: f64,
    pub has_coords: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoutObservation {
    pub id: i64,
    pub system_name: String,
    pub system_id: i64,
    pub region_name: String,
    pub reserve_isk_m: f64,
    pub main_isk_m: f64,
    pub observer: String,
    pub notes: String,
    pub source: String,
    pub confidence: String,
    pub observed_epoch: i64,
}

pub fn list_cached_regions(conn: &Connection) -> Result<Vec<CachedRegion>, String> {
    let mut stmt = conn
        .prepare("SELECT region_id, region_name FROM eve_regions ORDER BY region_name ASC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(CachedRegion {
                region_id: r.get(0)?,
                region_name: r.get(1)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

pub fn upsert_regions(conn: &Connection, regions: &[CachedRegion]) -> Result<(), String> {
    let mut stmt = conn
        .prepare("INSERT OR REPLACE INTO eve_regions (region_id, region_name) VALUES (?1, ?2)")
        .map_err(|e| e.to_string())?;
    for reg in regions {
        stmt.execute(params![reg.region_id, reg.region_name])
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn list_cached_systems_by_region(
    conn: &Connection,
    region_id: i64,
) -> Result<Vec<CachedSystem>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT system_id, system_name, region_id, region_name, security_status,
                    pos_x, pos_y, pos_z, has_coords
             FROM eve_systems WHERE region_id = ?1 ORDER BY system_name ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![region_id], |r| {
            let hc: i64 = r.get(8)?;
            Ok(CachedSystem {
                system_id: r.get(0)?,
                system_name: r.get(1)?,
                region_id: r.get(2)?,
                region_name: r.get(3)?,
                security_status: r.get(4)?,
                pos_x: r.get(5)?,
                pos_y: r.get(6)?,
                pos_z: r.get(7)?,
                has_coords: hc != 0,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

pub fn upsert_systems(conn: &Connection, systems: &[CachedSystem]) -> Result<(), String> {
    let mut stmt = conn
        .prepare(
            "INSERT OR REPLACE INTO eve_systems
             (system_id, system_name, region_id, region_name, security_status, pos_x, pos_y, pos_z, has_coords)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )
        .map_err(|e| e.to_string())?;
    for s in systems {
        stmt.execute(params![
            s.system_id,
            s.system_name,
            s.region_id,
            s.region_name,
            s.security_status,
            s.pos_x,
            s.pos_y,
            s.pos_z,
            if s.has_coords { 1 } else { 0 }
        ])
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn get_cached_system_by_name(conn: &Connection, name: &str) -> Option<CachedSystem> {
    conn.query_row(
        "SELECT system_id, system_name, region_id, region_name, security_status,
                pos_x, pos_y, pos_z, has_coords
         FROM eve_systems WHERE lower(system_name) = lower(?1) LIMIT 1",
        params![name.trim()],
        |r| {
            let hc: i64 = r.get(8)?;
            Ok(CachedSystem {
                system_id: r.get(0)?,
                system_name: r.get(1)?,
                region_id: r.get(2)?,
                region_name: r.get(3)?,
                security_status: r.get(4)?,
                pos_x: r.get(5)?,
                pos_y: r.get(6)?,
                pos_z: r.get(7)?,
                has_coords: hc != 0,
            })
        },
    )
    .ok()
}

pub fn get_cached_system_by_id(conn: &Connection, system_id: i64) -> Option<CachedSystem> {
    conn.query_row(
        "SELECT system_id, system_name, region_id, region_name, security_status,
                pos_x, pos_y, pos_z, has_coords
         FROM eve_systems WHERE system_id = ?1 LIMIT 1",
        params![system_id],
        |r| {
            let hc: i64 = r.get(8)?;
            Ok(CachedSystem {
                system_id: r.get(0)?,
                system_name: r.get(1)?,
                region_id: r.get(2)?,
                region_name: r.get(3)?,
                security_status: r.get(4)?,
                pos_x: r.get(5)?,
                pos_y: r.get(6)?,
                pos_z: r.get(7)?,
                has_coords: hc != 0,
            })
        },
    )
    .ok()
}

pub fn list_all_cached_system_names(conn: &Connection) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT system_name FROM eve_systems") {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for r in rows.flatten() {
                out.push(r);
            }
        }
    }
    out
}

// --- Persistent Scout & Agency ESS Observation Log ---
pub fn add_scout_observation(
    conn: &Connection,
    system_name: &str,
    system_id: i64,
    region_name: &str,
    reserve_isk_m: f64,
    main_isk_m: f64,
    observer: &str,
    notes: &str,
    source: &str,
    observed_epoch: i64,
) -> Result<ScoutObservation, String> {
    let clean_sys = system_name.trim();
    if clean_sys.is_empty() {
        return Err("System name cannot be empty.".to_string());
    }
    let clean_obs = if observer.trim().is_empty() {
        "Scout"
    } else {
        observer.trim()
    };
    let clean_src = if source.trim().is_empty() {
        "In-Game / Agency"
    } else {
        source.trim()
    };

    conn.execute(
        "INSERT INTO scout_observations (
            system_name, system_id, region_name, reserve_isk_m, main_isk_m,
            observer, notes, source, confidence, observed_epoch
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'VERIFIED', ?9)",
        params![
            clean_sys,
            system_id,
            region_name.trim(),
            reserve_isk_m.max(0.0),
            main_isk_m.max(0.0),
            clean_obs,
            notes.trim(),
            clean_src,
            observed_epoch
        ],
    )
    .map_err(|e| format!("Failed to save scout observation: {}", e))?;

    let id = conn.last_insert_rowid();
    Ok(ScoutObservation {
        id,
        system_name: clean_sys.to_string(),
        system_id,
        region_name: region_name.trim().to_string(),
        reserve_isk_m: reserve_isk_m.max(0.0),
        main_isk_m: main_isk_m.max(0.0),
        observer: clean_obs.to_string(),
        notes: notes.trim().to_string(),
        source: clean_src.to_string(),
        confidence: "VERIFIED".to_string(),
        observed_epoch,
    })
}

pub fn list_scout_observations(conn: &Connection) -> Result<Vec<ScoutObservation>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, system_name, system_id, region_name, reserve_isk_m, main_isk_m,
                    observer, notes, source, confidence, observed_epoch
             FROM scout_observations
             ORDER BY observed_epoch DESC
             LIMIT 100",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(ScoutObservation {
                id: r.get(0)?,
                system_name: r.get(1)?,
                system_id: r.get(2)?,
                region_name: r.get(3)?,
                reserve_isk_m: r.get(4)?,
                main_isk_m: r.get(5)?,
                observer: r.get(6)?,
                notes: r.get(7)?,
                source: r.get(8)?,
                confidence: r.get(9)?,
                observed_epoch: r.get(10)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

pub fn delete_scout_observation(conn: &Connection, obs_id: i64) -> Result<(), String> {
    conn.execute("DELETE FROM scout_observations WHERE id = ?1", params![obs_id])
        .map_err(|e| e.to_string())?;
    Ok(())
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordedHub {
    pub id: i64,
    pub system_name: String,
    pub system_id: i64,
    pub region_name: String,
    pub pos_x: f64,
    pub pos_y: f64,
    pub pos_z: f64,
    pub has_coords: bool,
    pub alliance_owner: String,
    pub hub_type: String,   // "Alliance Staging" | "Capital Bridge Hub" | "Standing Fleet Hub" | "Friendly Home" | "Trade / Transit Hub"
    pub max_jump_ly: f64,   // 0.0 = subcap only, 6.0 = Super/Titan, 7.0 = Cap/Dread/FAX, 8.0 = BLOPS/Lancer, 10.0 = JF
    pub has_ansiblex: bool,
    pub confidence: String, // "VERIFIED" | "PROBABLE" | "OUTDATED"
    pub verified_utc: String,
    pub notes: String,
    pub source: String,
    pub updated_epoch: i64,
}

pub fn list_recorded_hubs(conn: &Connection) -> Result<Vec<RecordedHub>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, system_name, system_id, region_name, pos_x, pos_y, pos_z, has_coords,
                    alliance_owner, hub_type, max_jump_ly, has_ansiblex, confidence, verified_utc,
                    notes, source, updated_epoch
             FROM recorded_hubs
             ORDER BY
               CASE hub_type
                 WHEN 'Capital Bridge Hub' THEN 0
                 WHEN 'Capital Umbrella' THEN 0
                 WHEN 'Alliance Staging' THEN 1
                 WHEN 'Standing Fleet Hub' THEN 2
                 WHEN 'Friendly Home' THEN 3
                 ELSE 4
               END ASC,
               system_name ASC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |r| {
            let hc: i64 = r.get(7)?;
            let ans: i64 = r.get(11)?;
            Ok(RecordedHub {
                id: r.get(0)?,
                system_name: r.get(1)?,
                system_id: r.get(2)?,
                region_name: r.get(3)?,
                pos_x: r.get(4)?,
                pos_y: r.get(5)?,
                pos_z: r.get(6)?,
                has_coords: hc != 0,
                alliance_owner: r.get(8)?,
                hub_type: r.get(9)?,
                max_jump_ly: r.get(10)?,
                has_ansiblex: ans != 0,
                confidence: r.get(12)?,
                verified_utc: r.get(13)?,
                notes: r.get(14)?,
                source: r.get(15)?,
                updated_epoch: r.get(16)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

pub fn upsert_recorded_hub(conn: &Connection, hub: &RecordedHub) -> Result<RecordedHub, String> {
    let clean_sys = hub.system_name.trim();
    if clean_sys.is_empty() {
        return Err("Hub system name cannot be empty.".to_string());
    }
    let clean_owner = hub.alliance_owner.trim();
    let clean_type = if hub.hub_type.trim().is_empty() {
        "Alliance Staging"
    } else {
        hub.hub_type.trim()
    };
    let clean_conf = match hub.confidence.trim().to_uppercase().as_str() {
        "PROBABLE" => "PROBABLE",
        "OUTDATED" => "OUTDATED",
        _ => "VERIFIED",
    };

    conn.execute(
        "INSERT INTO recorded_hubs (
            system_name, system_id, region_name, pos_x, pos_y, pos_z, has_coords,
            alliance_owner, hub_type, max_jump_ly, has_ansiblex, confidence,
            verified_utc, notes, source, updated_epoch
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
         ON CONFLICT(system_name, alliance_owner) DO UPDATE SET
            system_id = CASE WHEN excluded.system_id > 0 THEN excluded.system_id ELSE recorded_hubs.system_id END,
            region_name = CASE WHEN excluded.region_name != '' THEN excluded.region_name ELSE recorded_hubs.region_name END,
            pos_x = CASE WHEN excluded.has_coords = 1 THEN excluded.pos_x ELSE recorded_hubs.pos_x END,
            pos_y = CASE WHEN excluded.has_coords = 1 THEN excluded.pos_y ELSE recorded_hubs.pos_y END,
            pos_z = CASE WHEN excluded.has_coords = 1 THEN excluded.pos_z ELSE recorded_hubs.pos_z END,
            has_coords = CASE WHEN excluded.has_coords = 1 THEN 1 ELSE recorded_hubs.has_coords END,
            hub_type = excluded.hub_type,
            max_jump_ly = excluded.max_jump_ly,
            has_ansiblex = excluded.has_ansiblex,
            confidence = excluded.confidence,
            verified_utc = excluded.verified_utc,
            notes = excluded.notes,
            source = excluded.source,
            updated_epoch = excluded.updated_epoch",
        params![
            clean_sys,
            hub.system_id,
            hub.region_name.trim(),
            hub.pos_x,
            hub.pos_y,
            hub.pos_z,
            if hub.has_coords { 1 } else { 0 },
            clean_owner,
            clean_type,
            hub.max_jump_ly.max(0.0),
            if hub.has_ansiblex { 1 } else { 0 },
            clean_conf,
            hub.verified_utc.trim(),
            hub.notes.trim(),
            hub.source.trim(),
            hub.updated_epoch
        ],
    )
    .map_err(|e| format!("Failed to save recorded hub: {}", e))?;

    let saved = conn
        .query_row(
            "SELECT id, system_name, system_id, region_name, pos_x, pos_y, pos_z, has_coords,
                    alliance_owner, hub_type, max_jump_ly, has_ansiblex, confidence, verified_utc,
                    notes, source, updated_epoch
             FROM recorded_hubs
             WHERE lower(system_name) = lower(?1) AND lower(alliance_owner) = lower(?2)
             LIMIT 1",
            params![clean_sys, clean_owner],
            |r| {
                let hc: i64 = r.get(7)?;
                let ans: i64 = r.get(11)?;
                Ok(RecordedHub {
                    id: r.get(0)?,
                    system_name: r.get(1)?,
                    system_id: r.get(2)?,
                    region_name: r.get(3)?,
                    pos_x: r.get(4)?,
                    pos_y: r.get(5)?,
                    pos_z: r.get(6)?,
                    has_coords: hc != 0,
                    alliance_owner: r.get(8)?,
                    hub_type: r.get(9)?,
                    max_jump_ly: r.get(10)?,
                    has_ansiblex: ans != 0,
                    confidence: r.get(12)?,
                    verified_utc: r.get(13)?,
                    notes: r.get(14)?,
                    source: r.get(15)?,
                    updated_epoch: r.get(16)?,
                })
            },
        )
        .map_err(|e| e.to_string())?;
    Ok(saved)
}

pub fn replace_all_recorded_hubs(conn: &Connection, hubs: &[RecordedHub]) -> Result<Vec<RecordedHub>, String> {
    conn.execute("DELETE FROM recorded_hubs", [])
        .map_err(|e| e.to_string())?;
    for h in hubs {
        let _ = upsert_recorded_hub(conn, h);
    }
    list_recorded_hubs(conn)
}

pub fn get_recorded_hub_by_id(conn: &Connection, hub_id: i64) -> Option<RecordedHub> {
    conn.query_row(
        "SELECT id, system_name, system_id, region_name, pos_x, pos_y, pos_z, has_coords,
                alliance_owner, hub_type, max_jump_ly, has_ansiblex, confidence, verified_utc,
                notes, source, updated_epoch
         FROM recorded_hubs WHERE id = ?1 LIMIT 1",
        params![hub_id],
        |r| {
            let hc: i64 = r.get(7)?;
            let ans: i64 = r.get(11)?;
            Ok(RecordedHub {
                id: r.get(0)?,
                system_name: r.get(1)?,
                system_id: r.get(2)?,
                region_name: r.get(3)?,
                pos_x: r.get(4)?,
                pos_y: r.get(5)?,
                pos_z: r.get(6)?,
                has_coords: hc != 0,
                alliance_owner: r.get(8)?,
                hub_type: r.get(9)?,
                max_jump_ly: r.get(10)?,
                has_ansiblex: ans != 0,
                confidence: r.get(12)?,
                verified_utc: r.get(13)?,
                notes: r.get(14)?,
                source: r.get(15)?,
                updated_epoch: r.get(16)?,
            })
        },
    )
    .ok()
}

pub fn delete_recorded_hub(conn: &Connection, hub_id: i64) -> Result<(), String> {
    conn.execute("DELETE FROM recorded_hubs WHERE id = ?1", params![hub_id])
        .map_err(|e| e.to_string())?;
    Ok(())
}


// --- Background Hourly NPC Kill Snapshots (Universe-Wide Delta History) ---

/// Saves a universe-wide ESI `/universe/system_kills/` snapshot for a given hourly bucket.
/// Returns `Ok(true)` if a new bucket was written, or `Ok(false)` if this bucket was already stored.
/// Automatically prunes snapshots older than 24 hours.
pub fn save_npc_kill_snapshot(
    conn: &Connection,
    snapshot_epoch: i64,
    kills: &HashMap<i64, (i64, i64, i64)>,
) -> Result<bool, String> {
    if snapshot_epoch <= 0 || kills.is_empty() {
        return Ok(false);
    }

    // Skip if this exact bucket already exists
    let already_exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM npc_snapshot_runs WHERE snapshot_epoch = ?1",
            params![snapshot_epoch],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if already_exists > 0 {
        return Ok(false);
    }

    // Also skip if a snapshot was already recorded within +/- 30 minutes (guards against fallback timestamps)
    let latest_epoch: Option<i64> = conn
        .query_row(
            "SELECT MAX(snapshot_epoch) FROM npc_snapshot_runs",
            [],
            |r| r.get(0),
        )
        .ok()
        .flatten();
    if let Some(latest) = latest_epoch {
        if (snapshot_epoch - latest).abs() < 1800 {
            return Ok(false);
        }
    }

    conn.execute_batch("BEGIN IMMEDIATE;")
        .map_err(|e| format!("Failed to begin NPC snapshot transaction: {}", e))?;

    let write_res: Result<(), String> = (|| {
        conn.execute(
            "INSERT OR IGNORE INTO npc_snapshot_runs (snapshot_epoch) VALUES (?1)",
            params![snapshot_epoch],
        )
        .map_err(|e| format!("Failed to insert snapshot run: {}", e))?;

        {
            let mut stmt = conn
                .prepare(
                    "INSERT OR REPLACE INTO npc_kill_snapshots (snapshot_epoch, system_id, npc_kills)
                     VALUES (?1, ?2, ?3)",
                )
                .map_err(|e| format!("Failed to prepare NPC snapshot insert: {}", e))?;

            for (&sys_id, &(npc_kills, _, _)) in kills {
                if npc_kills > 0 {
                    stmt.execute(params![snapshot_epoch, sys_id, npc_kills])
                        .map_err(|e| format!("Failed to insert system NPC kills: {}", e))?;
                }
            }
        }

        // Keep 24 hours of hourly history
        let prune_cutoff = snapshot_epoch - 86_400;
        let _ = conn.execute(
            "DELETE FROM npc_kill_snapshots WHERE snapshot_epoch < ?1",
            params![prune_cutoff],
        );
        let _ = conn.execute(
            "DELETE FROM npc_snapshot_runs WHERE snapshot_epoch < ?1",
            params![prune_cutoff],
        );

        Ok(())
    })();

    match write_res {
        Ok(()) => {
            conn.execute_batch("COMMIT;")
                .map_err(|e| format!("Failed to commit NPC snapshot: {}", e))?;
            Ok(true)
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK;");
            Err(e)
        }
    }
}

/// Loads the most recent stored NPC kill snapshot strictly prior to `current_snapshot_epoch`
/// ONLY if it is from the adjacent ESI hour (<= 90 minutes prior), so reopening the app
/// hours later resets Delta instead of showing a multi-hour gap as a 1h delta.
pub fn load_previous_npc_snapshot(
    conn: &Connection,
    current_snapshot_epoch: i64,
) -> Option<(i64, HashMap<i64, i64>)> {
    if current_snapshot_epoch <= 0 {
        return None;
    }

    let min_epoch = current_snapshot_epoch - 5_400; // Adjacent ESI hour only (<= 90 min)
    let prev_epoch: i64 = conn
        .query_row(
            "SELECT snapshot_epoch
             FROM npc_snapshot_runs
             WHERE snapshot_epoch < ?1 AND snapshot_epoch >= ?2
             ORDER BY snapshot_epoch DESC
             LIMIT 1",
            params![current_snapshot_epoch, min_epoch],
            |r| r.get(0),
        )
        .ok()?;

    let mut stmt = conn
        .prepare(
            "SELECT system_id, npc_kills
             FROM npc_kill_snapshots
             WHERE snapshot_epoch = ?1",
        )
        .ok()?;

    let rows = stmt
        .query_map(params![prev_epoch], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })
        .ok()?;

    let mut map = HashMap::new();
    for row in rows.flatten() {
        map.insert(row.0, row.1);
    }

    Some((prev_epoch, map))
}


/// Checks whether a valid adjacent-hour previous snapshot exists strictly before
/// `current_bucket_epoch` (within <= 90 minutes) and returns its age in minutes if ready.
pub fn get_adjacent_npc_snapshot_span_mins(
    conn: &Connection,
    current_bucket_epoch: i64,
) -> Option<i64> {
    if current_bucket_epoch <= 0 {
        return None;
    }
    let min_epoch = current_bucket_epoch - 5_400;
    let prev_epoch: i64 = conn
        .query_row(
            "SELECT snapshot_epoch
             FROM npc_snapshot_runs
             WHERE snapshot_epoch < ?1 AND snapshot_epoch >= ?2
             ORDER BY snapshot_epoch DESC
             LIMIT 1",
            params![current_bucket_epoch, min_epoch],
            |r| r.get(0),
        )
        .ok()?;
    Some(((current_bucket_epoch - prev_epoch).max(60) + 30) / 60)
}

/// Counts how many local hourly NPC kill snapshots exist within the last 95 minutes (used for Delta readiness UI).
pub fn count_recent_npc_snapshots(conn: &Connection, now_epoch: i64) -> usize {
    let min_epoch = now_epoch - 5_700;
    conn.query_row(
        "SELECT COUNT(*) FROM npc_snapshot_runs WHERE snapshot_epoch >= ?1",
        params![min_epoch],
        |r| r.get::<_, i64>(0),
    )
    .map(|c| c.max(0) as usize)
    .unwrap_or(0)
}

// --- 6-Hour SQLite Cache for Compiled Alliance Doctrine & QRF Audits ---

pub fn get_cached_alliance_audit(
    conn: &Connection,
    alliance_id: i64,
    now_epoch: i64,
    max_age_secs: i64,
) -> Option<String> {
    if alliance_id <= 0 {
        return None;
    }
    let cutoff = now_epoch - max_age_secs;
    conn.query_row(
        "SELECT report_json FROM alliance_audit_cache WHERE alliance_id = ?1 AND updated_epoch >= ?2",
        params![alliance_id, cutoff],
        |r| r.get::<_, String>(0),
    )
    .ok()
}

pub fn upsert_cached_alliance_audit(
    conn: &Connection,
    alliance_id: i64,
    alliance_name: &str,
    report_json: &str,
    updated_epoch: i64,
) -> Result<(), String> {
    if alliance_id <= 0 {
        return Ok(());
    }
    conn.execute(
        "INSERT OR REPLACE INTO alliance_audit_cache (alliance_id, alliance_name, report_json, updated_epoch)
         VALUES (?1, ?2, ?3, ?4)",
        params![alliance_id, alliance_name, report_json, updated_epoch],
    )
    .map_err(|e| format!("Failed to cache alliance audit: {}", e))?;
    Ok(())
}


// --- Permanent ESI Type Metadata Cache (Ship & Module group_id + name) ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedTypeMeta {
    pub type_id: i64,
    pub type_name: String,
    pub group_id: i64,
    pub group_name: String,
}

pub fn load_type_meta_batch(conn: &Connection, type_ids: &[i64]) -> HashMap<i64, CachedTypeMeta> {
    let mut out = HashMap::new();
    let Ok(mut stmt) = conn.prepare(
        "SELECT type_id, type_name, group_id, group_name FROM eve_type_meta WHERE type_id = ?1",
    ) else {
        return out;
    };
    for &tid in type_ids {
        if tid <= 0 || out.contains_key(&tid) {
            continue;
        }
        if let Ok(item) = stmt.query_row(params![tid], |r| {
            Ok(CachedTypeMeta {
                type_id: r.get(0)?,
                type_name: r.get(1)?,
                group_id: r.get(2)?,
                group_name: r.get(3)?,
            })
        }) {
            out.insert(tid, item);
        }
    }
    out
}

pub fn upsert_type_meta_batch(conn: &Connection, items: &[CachedTypeMeta]) -> Result<(), String> {
    if items.is_empty() {
        return Ok(());
    }
    let mut stmt = conn
        .prepare(
            "INSERT OR REPLACE INTO eve_type_meta (type_id, type_name, group_id, group_name)
             VALUES (?1, ?2, ?3, ?4)",
        )
        .map_err(|e| format!("Failed to prepare eve_type_meta insert: {}", e))?;
    for it in items {
        if it.type_id > 0 {
            stmt.execute(params![it.type_id, it.type_name, it.group_id, it.group_name])
                .map_err(|e| format!("Failed to upsert type meta: {}", e))?;
        }
    }
    Ok(())
}

/// Loads all cached `system_id -> region_id` mappings from `eve_systems` for Regional Home Defense detection.
pub fn load_system_region_map(conn: &Connection) -> HashMap<i64, i64> {
    let mut out = HashMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT system_id, region_id FROM eve_systems WHERE region_id > 0") {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))) {
            for r in rows.flatten() {
                out.insert(r.0, r.1);
            }
        }
    }
    out
}

// --- Incremental Local Killmail Summary Cache (Fast Repeat Compiles + 30-90d History) ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedKmAttacker {
    pub char_id: i64,
    pub corp_id: i64,
    pub alliance_id: i64,
    pub ship_type_id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedKmItem {
    pub item_type_id: i64,
    pub flag: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedKillmailSummary {
    pub killmail_id: i64,
    pub timestamp_epoch: i64,
    pub solar_system_id: i64,
    pub total_value_isk: f64,
    pub is_solo: bool,
    pub victim_alliance_id: i64,
    pub victim_corp_id: i64,
    pub victim_char_id: i64,
    pub victim_ship_type_id: i64,
    pub fit_items: Vec<CachedKmItem>,
    pub attackers: Vec<CachedKmAttacker>,
}

pub fn load_cached_killmails(
    conn: &Connection,
    km_ids: &[i64],
) -> HashMap<i64, CachedKillmailSummary> {
    let mut out = HashMap::new();
    let Ok(mut stmt) = conn.prepare(
        "SELECT killmail_id, timestamp_epoch, solar_system_id, total_value_isk, is_solo,
                victim_alliance_id, victim_corp_id, victim_char_id, victim_ship_type_id,
                fit_items_json, attackers_json
         FROM alliance_km_cache WHERE killmail_id = ?1",
    ) else {
        return out;
    };

    for &kid in km_ids {
        if kid <= 0 || out.contains_key(&kid) {
            continue;
        }
        if let Ok(row) = stmt.query_row(params![kid], |r| {
            let solo_i: i64 = r.get(4)?;
            let fit_json: String = r.get(9)?;
            let att_json: String = r.get(10)?;
            Ok(CachedKillmailSummary {
                killmail_id: r.get(0)?,
                timestamp_epoch: r.get(1)?,
                solar_system_id: r.get(2)?,
                total_value_isk: r.get(3)?,
                is_solo: solo_i != 0,
                victim_alliance_id: r.get(5)?,
                victim_corp_id: r.get(6)?,
                victim_char_id: r.get(7)?,
                victim_ship_type_id: r.get(8)?,
                fit_items: serde_json::from_str(&fit_json).unwrap_or_default(),
                attackers: serde_json::from_str(&att_json).unwrap_or_default(),
            })
        }) {
            out.insert(kid, row);
        }
    }
    out
}

pub fn upsert_cached_killmails(
    conn: &Connection,
    rows: &[CachedKillmailSummary],
    now_epoch: i64,
) -> Result<(), String> {
    if rows.is_empty() {
        return Ok(());
    }
    conn.execute_batch("BEGIN IMMEDIATE;")
        .map_err(|e| format!("Failed to begin km cache transaction: {}", e))?;

    let res: Result<(), String> = (|| {
        {
            let mut stmt = conn
                .prepare(
                    "INSERT OR REPLACE INTO alliance_km_cache (
                        killmail_id, timestamp_epoch, solar_system_id, total_value_isk, is_solo,
                        victim_alliance_id, victim_corp_id, victim_char_id, victim_ship_type_id,
                        fit_items_json, attackers_json
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                )
                .map_err(|e| format!("Failed to prepare km cache insert: {}", e))?;

            for k in rows {
                let fit_json = serde_json::to_string(&k.fit_items).unwrap_or_else(|_| "[]".to_string());
                let att_json = serde_json::to_string(&k.attackers).unwrap_or_else(|_| "[]".to_string());
                stmt.execute(params![
                    k.killmail_id,
                    k.timestamp_epoch,
                    k.solar_system_id,
                    k.total_value_isk,
                    if k.is_solo { 1 } else { 0 },
                    k.victim_alliance_id,
                    k.victim_corp_id,
                    k.victim_char_id,
                    k.victim_ship_type_id,
                    fit_json,
                    att_json
                ])
                .map_err(|e| format!("Failed to insert cached km: {}", e))?;
            }
        }
        // Retain 90 days of incremental killmail summaries so DB stays compact
        let prune_cutoff = now_epoch - (90 * 86_400);
        let _ = conn.execute(
            "DELETE FROM alliance_km_cache WHERE timestamp_epoch > 0 AND timestamp_epoch < ?1",
            params![prune_cutoff],
        );
        Ok(())
    })();

    match res {
        Ok(()) => {
            conn.execute_batch("COMMIT;")
                .map_err(|e| format!("Failed to commit km cache: {}", e))?;
            Ok(())
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK;");
            Err(e)
        }
    }
}
