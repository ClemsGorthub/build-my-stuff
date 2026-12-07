use rusqlite::{Connection, Result, params};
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

pub fn delete_character(conn: &Connection, character_id: i64) -> Result<()> {
    conn.execute(
        "DELETE FROM characters WHERE character_id = ?1",
        params![character_id],
    )?;
    Ok(())
}
