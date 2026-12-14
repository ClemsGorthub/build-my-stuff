use rusqlite::{params, Connection, Result};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct DbState(pub Mutex<Connection>);

#[derive(Serialize)]
pub struct CharacterSummary {
    pub character_id: i64,
    pub character_name: String,
    pub expires_at: i64,
    pub added_at: i64,
}

pub struct CharacterTokens {
    pub character_id: i64,
    pub character_name: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: i64,
}

pub struct NewJobRow {
    pub job_id: i64,
    pub character_id: i64,
    pub activity_id: i64,
    pub blueprint_type_id: i64,
    pub product_type_id: Option<i64>,
    pub runs: i64,
    pub status: String,
    pub start_date: String,
    pub end_date: String,
    pub facility_id: i64,
    pub cost: f64,
}

pub struct NewJournalRow {
    pub id: i64,
    pub character_id: i64,
    pub date: String,
    pub ref_type: String,
    pub amount: f64,
    pub balance: f64,
    pub description: String,
}

pub struct NewTransactionRow {
    pub transaction_id: i64,
    pub character_id: i64,
    pub date: String,
    pub type_id: i64,
    pub quantity: i64,
    pub unit_price: f64,
    pub is_buy: bool,
    pub location_id: i64,
}

pub struct NewBlueprintRow {
    pub item_id: i64,
    pub character_id: i64,
    pub type_id: i64,
    pub location_id: i64,
    pub root_location_id: i64,
    pub location_flag: String,
    pub quantity: i64,
    pub time_efficiency: i64,
    pub material_efficiency: i64,
    pub runs: i64,
}

pub struct NewAssetRow {
    pub item_id: i64,
    pub character_id: i64,
    pub type_id: i64,
    pub location_id: i64,
    pub root_location_id: i64,
    pub location_flag: String,
    pub quantity: i64,
    pub is_singleton: bool,
}

#[derive(Serialize)]
pub struct CharacterOverview {
    pub character_id: i64,
    pub character_name: String,
    pub wallet_balance: f64,
    pub mfg_active: i64,
    pub mfg_max: i64,
    pub sci_active: i64,
    pub sci_max: i64,
    pub rxn_active: i64,
    pub rxn_max: i64,
    pub updated_at: i64,
}

#[derive(Serialize)]
pub struct JobView {
    pub job_id: i64,
    pub character_id: i64,
    pub character_name: String,
    pub activity_id: i64,
    pub activity_name: String,
    pub item_name: String,
    pub runs: i64,
    pub status: String,
    pub start_date: String,
    pub end_date: String,
    pub facility_id: i64,
    pub facility_name: String,
    pub cost: f64,
}

#[derive(Serialize)]
pub struct BlueprintView {
    pub item_id: i64,
    pub character_name: String,
    pub item_name: String,
    pub is_bpc: bool,
    pub material_efficiency: i64,
    pub time_efficiency: i64,
    pub runs: i64,
    pub stack_qty: i64,
    pub location_name: String,
}

#[derive(Serialize)]
pub struct AssetPoolView {
    pub type_id: i64,
    pub item_name: String,
    pub root_location_id: i64,
    pub location_name: String,
    pub total_quantity: i64,
    pub owners: String,
}

#[derive(Serialize)]
pub struct JournalView {
    pub id: i64,
    pub character_name: String,
    pub date: String,
    pub ref_type: String,
    pub amount: f64,
    pub balance: f64,
    pub description: String,
}

#[derive(Serialize)]
pub struct TransactionView {
    pub transaction_id: i64,
    pub character_name: String,
    pub date: String,
    pub item_name: String,
    pub quantity: i64,
    pub unit_price: f64,
    pub total_isk: f64,
    pub is_buy: bool,
}

#[derive(Serialize)]
pub struct DashboardData {
    pub total_liquid_isk: f64,
    pub total_mfg_active: i64,
    pub total_mfg_max: i64,
    pub total_sci_active: i64,
    pub total_sci_max: i64,
    pub total_rxn_active: i64,
    pub total_rxn_max: i64,
    pub industry_fees_30d: f64,
    pub broker_and_tax_30d: f64,
    pub characters: Vec<CharacterOverview>,
    pub jobs: Vec<JobView>,
    pub blueprints: Vec<BlueprintView>,
    pub assets: Vec<AssetPoolView>,
    pub journal: Vec<JournalView>,
    pub transactions: Vec<TransactionView>,
}

pub fn init_db(db_path: PathBuf) -> Result<Connection> {
    let conn = Connection::open(db_path)?;
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;

        CREATE TABLE IF NOT EXISTS characters (
            character_id    INTEGER PRIMARY KEY,
            character_name  TEXT NOT NULL,
            access_token    TEXT NOT NULL,
            refresh_token   TEXT NOT NULL,
            expires_at      INTEGER NOT NULL,
            scopes          TEXT NOT NULL,
            added_at        INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS settings (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS type_names (
            type_id INTEGER PRIMARY KEY,
            name    TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS location_names (
            location_id INTEGER PRIMARY KEY,
            name        TEXT NOT NULL,
            updated_at  INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS character_stats (
            character_id    INTEGER PRIMARY KEY,
            wallet_balance  REAL NOT NULL DEFAULT 0,
            mfg_max         INTEGER NOT NULL DEFAULT 1,
            sci_max         INTEGER NOT NULL DEFAULT 1,
            rxn_max         INTEGER NOT NULL DEFAULT 1,
            updated_at      INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS industry_jobs (
            job_id             INTEGER PRIMARY KEY,
            character_id       INTEGER NOT NULL,
            activity_id        INTEGER NOT NULL,
            blueprint_type_id  INTEGER NOT NULL,
            product_type_id    INTEGER,
            runs               INTEGER NOT NULL,
            status             TEXT NOT NULL,
            start_date         TEXT NOT NULL,
            end_date           TEXT NOT NULL,
            facility_id        INTEGER NOT NULL,
            cost               REAL NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS blueprints (
            item_id              INTEGER PRIMARY KEY,
            character_id         INTEGER NOT NULL,
            type_id              INTEGER NOT NULL,
            location_id          INTEGER NOT NULL,
            root_location_id     INTEGER NOT NULL,
            location_flag        TEXT NOT NULL,
            quantity             INTEGER NOT NULL,
            time_efficiency      INTEGER NOT NULL,
            material_efficiency  INTEGER NOT NULL,
            runs                 INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS assets (
            item_id           INTEGER PRIMARY KEY,
            character_id      INTEGER NOT NULL,
            type_id           INTEGER NOT NULL,
            location_id       INTEGER NOT NULL,
            root_location_id  INTEGER NOT NULL,
            location_flag     TEXT NOT NULL,
            quantity          INTEGER NOT NULL,
            is_singleton      INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS wallet_journal (
            id            INTEGER PRIMARY KEY,
            character_id  INTEGER NOT NULL,
            date          TEXT NOT NULL,
            ref_type      TEXT NOT NULL,
            amount        REAL NOT NULL,
            balance       REAL NOT NULL,
            description   TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS wallet_transactions (
            transaction_id  INTEGER PRIMARY KEY,
            character_id    INTEGER NOT NULL,
            date            TEXT NOT NULL,
            type_id         INTEGER NOT NULL,
            quantity        INTEGER NOT NULL,
            unit_price      REAL NOT NULL,
            is_buy          INTEGER NOT NULL,
            location_id     INTEGER NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_assets_pool
            ON assets(type_id, root_location_id);
        CREATE INDEX IF NOT EXISTS idx_blueprints_char
            ON blueprints(character_id);
        ",
    )?;
    Ok(conn)
}

pub fn upsert_character(
    conn: &Connection,
    character_id: i64,
    character_name: &str,
    access_token: &str,
    refresh_token: &str,
    expires_at: i64,
    scopes: &str,
    added_at: i64,
) -> Result<()> {
    conn.execute(
        "
        INSERT INTO characters (
            character_id, character_name, access_token, refresh_token, expires_at, scopes, added_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
        ON CONFLICT(character_id) DO UPDATE SET
            character_name = excluded.character_name,
            access_token   = excluded.access_token,
            refresh_token  = excluded.refresh_token,
            expires_at     = excluded.expires_at,
            scopes         = excluded.scopes
        ",
        params![
            character_id,
            character_name,
            access_token,
            refresh_token,
            expires_at,
            scopes,
            added_at
        ],
    )?;
    Ok(())
}

pub fn list_characters(conn: &Connection) -> Result<Vec<CharacterSummary>> {
    let mut stmt = conn.prepare(
        "SELECT character_id, character_name, expires_at, added_at
         FROM characters
         ORDER BY added_at ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(CharacterSummary {
            character_id: row.get(0)?,
            character_name: row.get(1)?,
            expires_at: row.get(2)?,
            added_at: row.get(3)?,
        })
    })?;

    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn list_character_tokens(conn: &Connection) -> Result<Vec<CharacterTokens>> {
    let mut stmt = conn.prepare(
        "SELECT character_id, character_name, access_token, refresh_token, expires_at
         FROM characters
         ORDER BY added_at ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(CharacterTokens {
            character_id: row.get(0)?,
            character_name: row.get(1)?,
            access_token: row.get(2)?,
            refresh_token: row.get(3)?,
            expires_at: row.get(4)?,
        })
    })?;

    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn get_character_tokens(conn: &Connection, character_id: i64) -> Result<CharacterTokens> {
    conn.query_row(
        "SELECT character_id, character_name, access_token, refresh_token, expires_at
         FROM characters
         WHERE character_id = ?1",
        params![character_id],
        |row| {
            Ok(CharacterTokens {
                character_id: row.get(0)?,
                character_name: row.get(1)?,
                access_token: row.get(2)?,
                refresh_token: row.get(3)?,
                expires_at: row.get(4)?,
            })
        },
    )
}

pub fn update_character_tokens(
    conn: &Connection,
    character_id: i64,
    access_token: &str,
    refresh_token: &str,
    expires_at: i64,
) -> Result<()> {
    conn.execute(
        "UPDATE characters
         SET access_token = ?1, refresh_token = ?2, expires_at = ?3
         WHERE character_id = ?4",
        params![access_token, refresh_token, expires_at, character_id],
    )?;
    Ok(())
}

pub fn delete_character(conn: &Connection, character_id: i64) -> Result<()> {
    conn.execute("DELETE FROM characters WHERE character_id = ?1", params![character_id])?;
    conn.execute("DELETE FROM character_stats WHERE character_id = ?1", params![character_id])?;
    conn.execute("DELETE FROM industry_jobs WHERE character_id = ?1", params![character_id])?;
    conn.execute("DELETE FROM blueprints WHERE character_id = ?1", params![character_id])?;
    conn.execute("DELETE FROM assets WHERE character_id = ?1", params![character_id])?;
    conn.execute("DELETE FROM wallet_journal WHERE character_id = ?1", params![character_id])?;
    conn.execute("DELETE FROM wallet_transactions WHERE character_id = ?1", params![character_id])?;
    Ok(())
}

pub fn upsert_character_stats(
    conn: &Connection,
    character_id: i64,
    wallet_balance: f64,
    mfg_max: i64,
    sci_max: i64,
    rxn_max: i64,
    updated_at: i64,
) -> Result<()> {
    conn.execute(
        "
        INSERT INTO character_stats (
            character_id, wallet_balance, mfg_max, sci_max, rxn_max, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
        ON CONFLICT(character_id) DO UPDATE SET
            wallet_balance = excluded.wallet_balance,
            mfg_max        = excluded.mfg_max,
            sci_max        = excluded.sci_max,
            rxn_max        = excluded.rxn_max,
            updated_at     = excluded.updated_at
        ",
        params![character_id, wallet_balance, mfg_max, sci_max, rxn_max, updated_at],
    )?;
    Ok(())
}

pub fn replace_character_jobs(
    conn: &mut Connection,
    character_id: i64,
    jobs: &[NewJobRow],
) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute(
        "DELETE FROM industry_jobs WHERE character_id = ?1",
        params![character_id],
    )?;
    {
        let mut stmt = tx.prepare(
            "
            INSERT INTO industry_jobs (
                job_id, character_id, activity_id, blueprint_type_id, product_type_id,
                runs, status, start_date, end_date, facility_id, cost
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            ",
        )?;
        for job in jobs {
            stmt.execute(params![
                job.job_id,
                job.character_id,
                job.activity_id,
                job.blueprint_type_id,
                job.product_type_id,
                job.runs,
                job.status,
                job.start_date,
                job.end_date,
                job.facility_id,
                job.cost
            ])?;
        }
    }
    tx.commit()
}

pub fn replace_character_blueprints(
    conn: &mut Connection,
    character_id: i64,
    rows: &[NewBlueprintRow],
) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute(
        "DELETE FROM blueprints WHERE character_id = ?1",
        params![character_id],
    )?;
    {
        let mut stmt = tx.prepare(
            "
            INSERT OR REPLACE INTO blueprints (
                item_id, character_id, type_id, location_id, root_location_id,
                location_flag, quantity, time_efficiency, material_efficiency, runs
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ",
        )?;
        for b in rows {
            stmt.execute(params![
                b.item_id,
                b.character_id,
                b.type_id,
                b.location_id,
                b.root_location_id,
                b.location_flag,
                b.quantity,
                b.time_efficiency,
                b.material_efficiency,
                b.runs
            ])?;
        }
    }
    tx.commit()
}

pub fn replace_character_assets(
    conn: &mut Connection,
    character_id: i64,
    rows: &[NewAssetRow],
) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute(
        "DELETE FROM assets WHERE character_id = ?1",
        params![character_id],
    )?;
    {
        let mut stmt = tx.prepare(
            "
            INSERT OR REPLACE INTO assets (
                item_id, character_id, type_id, location_id, root_location_id,
                location_flag, quantity, is_singleton
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ",
        )?;
        for a in rows {
            stmt.execute(params![
                a.item_id,
                a.character_id,
                a.type_id,
                a.location_id,
                a.root_location_id,
                a.location_flag,
                a.quantity,
                if a.is_singleton { 1 } else { 0 }
            ])?;
        }
    }
    tx.commit()
}

pub fn insert_wallet_journal(conn: &mut Connection, rows: &[NewJournalRow]) -> Result<()> {
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare(
            "
            INSERT OR IGNORE INTO wallet_journal (
                id, character_id, date, ref_type, amount, balance, description
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ",
        )?;
        for r in rows {
            stmt.execute(params![
                r.id,
                r.character_id,
                r.date,
                r.ref_type,
                r.amount,
                r.balance,
                r.description
            ])?;
        }
    }
    tx.commit()
}

pub fn insert_wallet_transactions(conn: &mut Connection, rows: &[NewTransactionRow]) -> Result<()> {
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare(
            "
            INSERT OR IGNORE INTO wallet_transactions (
                transaction_id, character_id, date, type_id, quantity, unit_price, is_buy, location_id
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ",
        )?;
        for r in rows {
            stmt.execute(params![
                r.transaction_id,
                r.character_id,
                r.date,
                r.type_id,
                r.quantity,
                r.unit_price,
                if r.is_buy { 1 } else { 0 },
                r.location_id
            ])?;
        }
    }
    tx.commit()
}

pub fn find_unknown_type_ids(conn: &Connection) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "
        SELECT DISTINCT tid FROM (
            SELECT blueprint_type_id AS tid FROM industry_jobs
            UNION
            SELECT product_type_id AS tid FROM industry_jobs WHERE product_type_id IS NOT NULL
            UNION
            SELECT type_id AS tid FROM blueprints
            UNION
            SELECT type_id AS tid FROM assets
            UNION
            SELECT type_id AS tid FROM wallet_transactions
        )
        WHERE tid > 0
          AND tid NOT IN (SELECT type_id FROM type_names)
        ",
    )?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn upsert_type_names(conn: &mut Connection, pairs: &[(i64, String)]) -> Result<()> {
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare(
            "INSERT OR REPLACE INTO type_names (type_id, name) VALUES (?1, ?2)",
        )?;
        for (id, name) in pairs {
            stmt.execute(params![id, name])?;
        }
    }
    tx.commit()
}

pub fn find_unknown_locations(conn: &Connection) -> Result<Vec<(i64, i64)>> {
    let mut stmt = conn.prepare(
        "
        SELECT loc_id, MIN(character_id) FROM (
            SELECT facility_id AS loc_id, character_id FROM industry_jobs
            UNION ALL
            SELECT root_location_id AS loc_id, character_id FROM blueprints
            UNION ALL
            SELECT root_location_id AS loc_id, character_id FROM assets
            UNION ALL
            SELECT location_id AS loc_id, character_id FROM wallet_transactions
        )
        WHERE loc_id > 0
          AND loc_id NOT IN (SELECT location_id FROM location_names)
        GROUP BY loc_id
        ",
    )?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn upsert_location_names(
    conn: &mut Connection,
    pairs: &[(i64, String)],
    updated_at: i64,
) -> Result<()> {
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare(
            "INSERT OR REPLACE INTO location_names (location_id, name, updated_at) VALUES (?1, ?2, ?3)",
        )?;
        for (id, name) in pairs {
            stmt.execute(params![id, name, updated_at])?;
        }
    }
    tx.commit()
}

fn activity_label(activity_id: i64) -> &'static str {
    match activity_id {
        1 => "Manufacturing",
        3 => "TE Research",
        4 => "ME Research",
        5 => "Copying",
        7 => "Reverse Eng.",
        8 => "Invention",
        9 | 11 => "Reaction",
        _ => "Other",
    }
}

pub fn get_dashboard_data(conn: &Connection) -> Result<DashboardData> {
    let mut char_stmt = conn.prepare(
        "
        SELECT
            c.character_id,
            c.character_name,
            COALESCE(s.wallet_balance, 0),
            COALESCE(s.mfg_max, 1),
            COALESCE(s.sci_max, 1),
            COALESCE(s.rxn_max, 1),
            COALESCE(s.updated_at, 0),
            (SELECT COUNT(*) FROM industry_jobs j
             WHERE j.character_id = c.character_id
               AND j.status IN ('active', 'ready', 'paused')
               AND j.activity_id = 1),
            (SELECT COUNT(*) FROM industry_jobs j
             WHERE j.character_id = c.character_id
               AND j.status IN ('active', 'ready', 'paused')
               AND j.activity_id IN (3, 4, 5, 7, 8)),
            (SELECT COUNT(*) FROM industry_jobs j
             WHERE j.character_id = c.character_id
               AND j.status IN ('active', 'ready', 'paused')
               AND j.activity_id IN (9, 11))
        FROM characters c
        LEFT JOIN character_stats s ON s.character_id = c.character_id
        ORDER BY c.added_at ASC
        ",
    )?;

    let char_rows = char_stmt.query_map([], |row| {
        Ok(CharacterOverview {
            character_id: row.get(0)?,
            character_name: row.get(1)?,
            wallet_balance: row.get(2)?,
            mfg_max: row.get(3)?,
            sci_max: row.get(4)?,
            rxn_max: row.get(5)?,
            updated_at: row.get(6)?,
            mfg_active: row.get(7)?,
            sci_active: row.get(8)?,
            rxn_active: row.get(9)?,
        })
    })?;

    let mut characters = Vec::new();
    let mut total_liquid_isk = 0.0;
    let mut total_mfg_active = 0;
    let mut total_mfg_max = 0;
    let mut total_sci_active = 0;
    let mut total_sci_max = 0;
    let mut total_rxn_active = 0;
    let mut total_rxn_max = 0;

    for r in char_rows {
        let c = r?;
        total_liquid_isk += c.wallet_balance;
        total_mfg_active += c.mfg_active;
        total_mfg_max += c.mfg_max;
        total_sci_active += c.sci_active;
        total_sci_max += c.sci_max;
        total_rxn_active += c.rxn_active;
        total_rxn_max += c.rxn_max;
        characters.push(c);
    }

    let mut job_stmt = conn.prepare(
        "
        SELECT
            j.job_id,
            j.character_id,
            c.character_name,
            j.activity_id,
            COALESCE(tp.name, tb.name, 'Type #' || COALESCE(j.product_type_id, j.blueprint_type_id)),
            j.runs,
            j.status,
            j.start_date,
            j.end_date,
            j.facility_id,
            COALESCE(ln.name, 'Location #' || j.facility_id),
            j.cost
        FROM industry_jobs j
        JOIN characters c ON c.character_id = j.character_id
        LEFT JOIN type_names tp ON tp.type_id = j.product_type_id
        LEFT JOIN type_names tb ON tb.type_id = j.blueprint_type_id
        LEFT JOIN location_names ln ON ln.location_id = j.facility_id
        ORDER BY j.end_date ASC
        ",
    )?;
    let job_rows = job_stmt.query_map([], |row| {
        let activity_id: i64 = row.get(3)?;
        Ok(JobView {
            job_id: row.get(0)?,
            character_id: row.get(1)?,
            character_name: row.get(2)?,
            activity_id,
            activity_name: activity_label(activity_id).to_string(),
            item_name: row.get(4)?,
            runs: row.get(5)?,
            status: row.get(6)?,
            start_date: row.get(7)?,
            end_date: row.get(8)?,
            facility_id: row.get(9)?,
            facility_name: row.get(10)?,
            cost: row.get(11)?,
        })
    })?;
    let mut jobs = Vec::new();
    for r in job_rows {
        jobs.push(r?);
    }

let mut bp_stmt = conn.prepare(
        "
        SELECT
            b.item_id,
            c.character_name,
            COALESCE(tn.name, 'Type #' || b.type_id) AS item_name,
            b.quantity,
            b.material_efficiency,
            b.time_efficiency,
            b.runs,
            COALESCE(ln.name, 'Location #' || b.root_location_id)
        FROM blueprints b
        JOIN characters c ON c.character_id = b.character_id
        LEFT JOIN type_names tn ON tn.type_id = b.type_id
        LEFT JOIN location_names ln ON ln.location_id = b.root_location_id
        ORDER BY item_name ASC, b.material_efficiency DESC
        ",
    )?;
    let bp_rows = bp_stmt.query_map([], |row| {
        let qty: i64 = row.get(3)?;
        Ok(BlueprintView {
            item_id: row.get(0)?,
            character_name: row.get(1)?,
            item_name: row.get(2)?,
            is_bpc: qty == -2,
            material_efficiency: row.get(4)?,
            time_efficiency: row.get(5)?,
            runs: row.get(6)?,
            stack_qty: if qty > 0 { qty } else { 1 },
            location_name: row.get(7)?,
        })
    })?;
    let mut blueprints = Vec::new();
    for r in bp_rows {
        blueprints.push(r?);
    }

    let mut asset_stmt = conn.prepare(
        "
        SELECT
            a.type_id,
            COALESCE(tn.name, 'Type #' || a.type_id) AS item_name,
            a.root_location_id,
            COALESCE(ln.name, 'Location #' || a.root_location_id) AS location_name,
            SUM(a.quantity) AS total_quantity,
            GROUP_CONCAT(DISTINCT c.character_name) AS owners
        FROM assets a
        JOIN characters c ON c.character_id = a.character_id
        LEFT JOIN type_names tn ON tn.type_id = a.type_id
        LEFT JOIN location_names ln ON ln.location_id = a.root_location_id
        GROUP BY a.type_id, a.root_location_id
        ORDER BY item_name ASC, total_quantity DESC
        ",
    )?;
    let asset_rows = asset_stmt.query_map([], |row| {
        let raw_owners: Option<String> = row.get(5)?;
        Ok(AssetPoolView {
            type_id: row.get(0)?,
            item_name: row.get(1)?,
            root_location_id: row.get(2)?,
            location_name: row.get(3)?,
            total_quantity: row.get(4)?,
            owners: raw_owners.unwrap_or_default().replace(',', ", "),
        })
    })?;
    let mut assets = Vec::new();
    for r in asset_rows {
        assets.push(r?);
    }

    let mut journal_stmt = conn.prepare(
        "
        SELECT j.id, c.character_name, j.date, j.ref_type, j.amount, j.balance, j.description
        FROM wallet_journal j
        JOIN characters c ON c.character_id = j.character_id
        ORDER BY j.date DESC
        LIMIT 100
        ",
    )?;
    let journal_rows = journal_stmt.query_map([], |row| {
        Ok(JournalView {
            id: row.get(0)?,
            character_name: row.get(1)?,
            date: row.get(2)?,
            ref_type: row.get(3)?,
            amount: row.get(4)?,
            balance: row.get(5)?,
            description: row.get(6)?,
        })
    })?;
    let mut journal = Vec::new();
    for r in journal_rows {
        journal.push(r?);
    }

    let mut tx_stmt = conn.prepare(
        "
        SELECT
            t.transaction_id,
            c.character_name,
            t.date,
            COALESCE(tn.name, 'Type #' || t.type_id),
            t.quantity,
            t.unit_price,
            t.is_buy
        FROM wallet_transactions t
        JOIN characters c ON c.character_id = t.character_id
        LEFT JOIN type_names tn ON tn.type_id = t.type_id
        ORDER BY t.date DESC
        LIMIT 100
        ",
    )?;
    let tx_rows = tx_stmt.query_map([], |row| {
        let qty: i64 = row.get(4)?;
        let unit_price: f64 = row.get(5)?;
        let is_buy_int: i64 = row.get(6)?;
        Ok(TransactionView {
            transaction_id: row.get(0)?,
            character_name: row.get(1)?,
            date: row.get(2)?,
            item_name: row.get(3)?,
            quantity: qty,
            unit_price,
            total_isk: (qty as f64) * unit_price,
            is_buy: is_buy_int != 0,
        })
    })?;
    let mut transactions = Vec::new();
    for r in tx_rows {
        transactions.push(r?);
    }

    let industry_fees_30d: f64 = conn.query_row(
        "
        SELECT COALESCE(SUM(ABS(amount)), 0)
        FROM wallet_journal
        WHERE ref_type = 'industry_job_tax'
          AND date >= datetime('now', '-30 days')
        ",
        [],
        |row| row.get(0),
    )?;

    let broker_and_tax_30d: f64 = conn.query_row(
        "
        SELECT COALESCE(SUM(ABS(amount)), 0)
        FROM wallet_journal
        WHERE ref_type IN ('brokers_fee', 'transaction_tax')
          AND date >= datetime('now', '-30 days')
        ",
        [],
        |row| row.get(0),
    )?;

    Ok(DashboardData {
        total_liquid_isk,
        total_mfg_active,
        total_mfg_max,
        total_sci_active,
        total_sci_max,
        total_rxn_active,
        total_rxn_max,
        industry_fees_30d,
        broker_and_tax_30d,
        characters,
        jobs,
        blueprints,
        assets,
        journal,
        transactions,
    })
}