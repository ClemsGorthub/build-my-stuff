use crate::db::{self, CharacterSummary, DbState};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

const EVE_CLIENT_ID: &str = "7410cb2c2b824533ad86e5c8b7002491";
const CALLBACK_ADDR: &str = "127.0.0.1:17890";
const REDIRECT_URI: &str = "http://localhost:17890/callback";
const AUTH_URL: &str = "https://login.eveonline.com/v2/oauth/authorize";
const TOKEN_URL: &str = "https://login.eveonline.com/v2/oauth/token";

const SCOPES: &str = concat!(
    "esi-industry.read_character_jobs.v1 ",
    "esi-characters.read_blueprints.v1 ",
    "esi-skills.read_skills.v1 ",
    "esi-assets.read_assets.v1 ",
    "esi-universe.read_structures.v1 ",
    "esi-markets.read_character_orders.v1 ",
    "esi-wallet.read_character_wallet.v1"
);

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ScopeClaim {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize)]
struct JwtClaims {
    sub: String,
    name: String,
    exp: i64,
    scp: Option<ScopeClaim>,
}

pub async fn get_valid_access_token(
    state: &DbState,
    client: &reqwest::Client,
    character_id: i64,
) -> Result<String, String> {
    let creds = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        db::get_character_tokens(&conn, character_id)
            .map_err(|e| format!("Could not load tokens for {character_id}: {e}"))?
    };

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs() as i64;

    if creds.expires_at > now + 90 {
        return Ok(creds.access_token);
    }

    let resp = client
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", creds.refresh_token.as_str()),
            ("client_id", EVE_CLIENT_ID),
        ])
        .send()
        .await
        .map_err(|e| format!("Token refresh failed for {}: {e}", creds.character_name))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!(
            "EVE SSO rejected refresh for {} ({status}) — re-link character: {text}",
            creds.character_name
        ));
    }

    let token: TokenResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid refresh JSON: {e}"))?;

    let claims = decode_eve_jwt(&token.access_token)?;

    {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        db::update_character_tokens(
            &conn,
            character_id,
            &token.access_token,
            &token.refresh_token,
            claims.exp,
        )
        .map_err(|e| format!("Failed saving refreshed token: {e}"))?;
    }

    Ok(token.access_token)
}

fn random_base64url(len: usize) -> Result<String, String> {
    let mut bytes = vec![0u8; len];
    getrandom::fill(&mut bytes).map_err(|e| format!("RNG error: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn decode_eve_jwt(access_token: &str) -> Result<JwtClaims, String> {
    let payload_b64 = access_token
        .split('.')
        .nth(1)
        .ok_or("Invalid JWT format returned by EVE SSO")?;
    let payload_bytes = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|e| format!("Failed to decode JWT payload: {e}"))?;
    serde_json::from_slice(&payload_bytes).map_err(|e| format!("Failed to parse JWT claims: {e}"))
}

async fn wait_for_callback(listener: TcpListener, expected_state: &str) -> Result<String, String> {
    loop {
        let (mut stream, _) = listener
            .accept()
            .await
            .map_err(|e| format!("Callback accept error: {e}"))?;

        let mut buf = [0u8; 4096];
        let n = stream
            .read(&mut buf)
            .await
            .map_err(|e| format!("Callback read error: {e}"))?;
        let req = String::from_utf8_lossy(&buf[..n]);
        let path = req
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .unwrap_or("");

        // Ignore browser requests for /favicon.ico etc.
        if !path.starts_with("/callback") {
            let _ = stream
                .write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await;
            continue;
        }

        let parsed = Url::parse(&format!("http://localhost:17890{path}"))
            .map_err(|e| format!("Invalid callback URL: {e}"))?;

        let mut code = None;
        let mut state = None;
        let mut error = None;
        for (k, v) in parsed.query_pairs() {
            match k.as_ref() {
                "code" => code = Some(v.into_owned()),
                "state" => state = Some(v.into_owned()),
                "error" => error = Some(v.into_owned()),
                _ => {}
            }
        }

        let (status_line, body, result) = if let Some(err) = error {
            (
                "HTTP/1.1 400 Bad Request",
                "<html><body style='font-family:sans-serif;padding:2rem'><h2>Login Cancelled</h2><p>You can close this tab.</p></body></html>",
                Err(format!("EVE SSO returned error: {err}")),
            )
        } else if state.as_deref() != Some(expected_state) {
            (
                "HTTP/1.1 400 Bad Request",
                "<html><body style='font-family:sans-serif;padding:2rem'><h2>State Mismatch</h2><p>Please try logging in again from Build My Stuff.</p></body></html>",
                Err("OAuth state mismatch".to_string()),
            )
        } else if let Some(auth_code) = code {
            (
                "HTTP/1.1 200 OK",
                "<html><body style='font-family:sans-serif;padding:2rem'><h2>Character Linked!</h2><p>You can close this tab and return to Build My Stuff.</p></body></html>",
                Ok(auth_code),
            )
        } else {
            (
                "HTTP/1.1 400 Bad Request",
                "<html><body style='font-family:sans-serif;padding:2rem'><h2>Missing Code</h2><p>Please try again.</p></body></html>",
                Err("Missing authorization code in callback".to_string()),
            )
        };

        let response = format!(
            "{status_line}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes()).await;
        let _ = stream.shutdown().await;
        return result;
    }
}

#[tauri::command]
pub async fn start_eve_login(
    app: AppHandle,
    state: State<'_, DbState>,
) -> Result<CharacterSummary, String> {
    if EVE_CLIENT_ID == "PASTE_YOUR_CLIENT_ID_HERE" || EVE_CLIENT_ID.trim().is_empty() {
        return Err("Set your EVE_CLIENT_ID inside src-tauri/src/auth.rs first.".to_string());
    }

    // 1. Bind local callback listener before opening browser
    let listener = TcpListener::bind(CALLBACK_ADDR)
        .await
        .map_err(|e| format!("Could not bind {CALLBACK_ADDR} (another login in progress?): {e}"))?;

    // 2. Build PKCE verifier, SHA-256 challenge, and CSRF state
    let verifier = random_base64url(32)?;
    let oauth_state = random_base64url(16)?;
    let digest = Sha256::digest(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(digest.as_slice());

    let mut auth_url = Url::parse(AUTH_URL).map_err(|e| e.to_string())?;
    auth_url
        .query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", REDIRECT_URI)
        .append_pair("client_id", EVE_CLIENT_ID)
        .append_pair("scope", SCOPES)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &oauth_state);

    // 3. Open default browser to EVE SSO
    app.opener()
        .open_url(auth_url.as_str(), None::<&str>)
        .map_err(|e| format!("Failed to open browser: {e}"))?;

    // 4. Wait up to 3 minutes for the browser callback
    let code = tokio::time::timeout(
        Duration::from_secs(180),
        wait_for_callback(listener, &oauth_state),
    )
    .await
    .map_err(|_| "Login timed out after 3 minutes.".to_string())??;

    // 5. Exchange code + verifier for tokens (PKCE)
    let client = reqwest::Client::builder()
        .user_agent("BuildMyStuff/0.1.0")
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("client_id", EVE_CLIENT_ID),
            ("code_verifier", verifier.as_str()),
        ])
        .send()
        .await
        .map_err(|e| format!("Token request failed: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!(
            "EVE SSO rejected token exchange ({status}): {text}"
        ));
    }

    let token: TokenResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid token JSON: {e}"))?;

    // 6. Decode JWT claims to extract character_id, name, and expiry
    let claims = decode_eve_jwt(&token.access_token)?;
    let character_id: i64 = claims
        .sub
        .split(':')
        .nth(2)
        .ok_or("Unexpected EVE JWT sub format")?
        .parse()
        .map_err(|_| "Failed to parse character_id from JWT")?;

    let scopes_str = match claims.scp {
        Some(ScopeClaim::One(s)) => s,
        Some(ScopeClaim::Many(list)) => list.join(" "),
        None => String::new(),
    };

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs() as i64;

    // 7. Save tokens into SQLite
    {
        let conn = state.inner().0.lock().map_err(|e| e.to_string())?;
        db::upsert_character(
            &conn,
            character_id,
            &claims.name,
            &token.access_token,
            &token.refresh_token,
            claims.exp,
            &scopes_str,
            now,
        )
        .map_err(|e| format!("Database save failed: {e}"))?;
    }

    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }

    Ok(CharacterSummary {
        character_id,
        character_name: claims.name,
        expires_at: claims.exp,
        added_at: now,
    })
}

#[tauri::command]
pub fn get_characters(state: State<'_, DbState>) -> Result<Vec<CharacterSummary>, String> {
    let conn = state.inner().0.lock().map_err(|e| e.to_string())?;
    db::list_characters(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn remove_character(state: State<'_, DbState>, character_id: i64) -> Result<(), String> {
    let conn = state.inner().0.lock().map_err(|e| e.to_string())?;
    db::delete_character(&conn, character_id).map_err(|e| e.to_string())
}
