use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use rand::rngs::OsRng;
use rand::RngCore;
use reqwest::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::db::SsoAuthRecord;

pub const CALLBACK_PORT: u16 = 4916;
pub const REDIRECT_URI: &str = "http://localhost:4916/callback";
pub const SSO_SCOPES: &str = "esi-fleets.read_fleet.v1 esi-characters.read_contacts.v1 esi-corporations.read_contacts.v1 esi-alliances.read_contacts.v1";
const USER_AGENT: &str = "EVE-FC-Target-Priority-Overlay/0.4.0 (EVE SSO PKCE)";

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: i64,
    refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct JwtPayload {
    sub: String,
    name: String,
    exp: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct EsiCharInfo {
    corporation_id: Option<i64>,
    alliance_id: Option<i64>,
    faction_id: Option<i64>,
}

fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn random_b64(byte_len: usize) -> String {
    let mut bytes = vec![0u8; byte_len];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn decode_eve_jwt(access_token: &str) -> Result<(i64, String, i64), String> {
    let parts: Vec<&str> = access_token.split('.').collect();
    if parts.len() < 2 {
        return Err("Invalid EVE SSO JWT format.".to_string());
    }
    let payload_bytes = URL_SAFE_NO_PAD
        .decode(parts[1])
        .map_err(|e| format!("Failed to decode JWT payload: {}", e))?;
    let payload: JwtPayload = serde_json::from_slice(&payload_bytes)
        .map_err(|e| format!("Failed to parse JWT JSON: {}", e))?;

    // sub format: "CHARACTER:EVE:<character_id>"
    let char_id_str = payload
        .sub
        .rsplit(':')
        .next()
        .ok_or_else(|| "Missing character ID in JWT sub".to_string())?;
    let char_id = char_id_str
        .parse::<i64>()
        .map_err(|e| format!("Invalid character ID in JWT: {}", e))?;
    let exp = payload.exp.unwrap_or_else(|| now_epoch() + 1100);
    Ok((char_id, payload.name, exp))
}

/// Runs the complete EVE Online Desktop OAuth2 PKCE login flow:
/// 1. Starts temporary localhost:4916 callback server
/// 2. Opens default browser to login.eveonline.com
/// 3. Captures authorization code, exchanges for tokens, decodes character JWT, fetches corp/alliance IDs
pub async fn run_pkce_login(client_id: &str) -> Result<SsoAuthRecord, String> {
    let clean_client_id = client_id.trim();
    if clean_client_id.is_empty() {
        return Err("Please enter your EVE Developer Application Client ID first.".to_string());
    }

    // Bind callback listener BEFORE opening browser
    let listener = TcpListener::bind(("127.0.0.1", CALLBACK_PORT))
        .await
        .map_err(|e| {
            format!(
                "Could not bind localhost:{} for EVE SSO callback ({}). Close any other app using port {}.",
                CALLBACK_PORT, e, CALLBACK_PORT
            )
        })?;

    let code_verifier = random_b64(32);
    let mut hasher = Sha256::new();
    hasher.update(code_verifier.as_bytes());
    let code_challenge = URL_SAFE_NO_PAD.encode(hasher.finalize());
    let state_nonce = random_b64(16);

    let auth_url = format!(
        "https://login.eveonline.com/v2/oauth/authorize/?response_type=code&redirect_uri={}&client_id={}&scope={}&code_challenge={}&code_challenge_method=S256&state={}",
        urlencoding::encode(REDIRECT_URI),
        urlencoding::encode(clean_client_id),
        urlencoding::encode(SSO_SCOPES),
        urlencoding::encode(&code_challenge),
        urlencoding::encode(&state_nonce),
    );

    open::that(&auth_url)
        .map_err(|e| format!("Could not open web browser for EVE SSO login: {}", e))?;

    // Wait up to 3 minutes for user to finish EVE login in browser
    let (auth_code, returned_state) = wait_for_callback(listener).await?;

    if returned_state != state_nonce {
        return Err("EVE SSO state verification failed (possible stale login tab). Please try again.".to_string());
    }

    // Exchange authorization code + PKCE verifier for access & refresh tokens
    let client = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;

    let form_body = format!(
        "grant_type=authorization_code&code={}&client_id={}&code_verifier={}",
        urlencoding::encode(&auth_code),
        urlencoding::encode(clean_client_id),
        urlencoding::encode(&code_verifier)
    );

    let token_resp = client
        .post("https://login.eveonline.com/v2/oauth/token")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form_body)
        .send()
        .await
        .map_err(|e| format!("Token exchange network error: {}", e))?;

    if !token_resp.status().is_success() {
        let status = token_resp.status();
        let body = token_resp.text().await.unwrap_or_default();
        return Err(format!("EVE SSO rejected token exchange ({}): {}", status, body));
    }

    let tok: TokenResponse = token_resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse token response: {}", e))?;

    let (character_id, character_name, jwt_exp) = decode_eve_jwt(&tok.access_token)?;
    let expires_at = jwt_exp.min(now_epoch() + tok.expires_in);
    let refresh_token = tok
        .refresh_token
        .ok_or_else(|| "EVE SSO did not return a refresh token.".to_string())?;

    // Fetch character's public corporation / alliance / faction IDs
    let (corp_id, ally_id, fac_id) = fetch_character_affil(&client, character_id).await;

    Ok(SsoAuthRecord {
        client_id: clean_client_id.to_string(),
        character_id,
        character_name,
        corporation_id: corp_id,
        alliance_id: ally_id,
        faction_id: fac_id,
        access_token: tok.access_token,
        refresh_token,
        expires_at,
    })
}

async fn wait_for_callback(listener: TcpListener) -> Result<(String, String), String> {
    let deadline = Duration::from_secs(180);
    let result = tokio::time::timeout(deadline, async {
        loop {
            let (mut socket, _) = listener
                .accept()
                .await
                .map_err(|e| format!("Callback socket error: {}", e))?;

            let mut buf = [0u8; 4096];
            let n = socket.read(&mut buf).await.unwrap_or(0);
            if n == 0 {
                continue;
            }
            let req = String::from_utf8_lossy(&buf[..n]);
            let first_line = req.lines().next().unwrap_or("");
            // Example: "GET /callback?code=abc&state=xyz HTTP/1.1"
            let path = first_line.split_whitespace().nth(1).unwrap_or("");

            if !path.starts_with("/callback") {
                let not_found = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                let _ = socket.write_all(not_found.as_bytes()).await;
                continue;
            }

            let query = path.split_once('?').map(|(_, q)| q).unwrap_or("");
            let mut code = String::new();
            let mut state = String::new();
            let mut error_msg = String::new();

            for pair in query.split('&') {
                if let Some((k, v)) = pair.split_once('=') {
                    let dec = urlencoding::decode(v)
                        .map(|c| c.into_owned())
                        .unwrap_or_else(|_| v.to_string());
                    match k {
                        "code" => code = dec,
                        "state" => state = dec,
                        "error" | "error_description" => error_msg = dec,
                        _ => {}
                    }
                }
            }

            if !code.is_empty() {
                let html = "<!doctype html><html><body style='background:#0b0f16;color:#e6edf3;font-family:Segoe UI,sans-serif;text-align:center;padding-top:60px;'><h2 style='color:#3fb950;'>EVE SSO Connected!</h2><p>Your FC Target Priority Overlay is now authenticated.<br/>You can close this tab and return to EVE Online.</p></body></html>";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    html.len(),
                    html
                );
                let _ = socket.write_all(resp.as_bytes()).await;
                let _ = socket.shutdown().await;
                return Ok((code, state));
            } else {
                let html = "<!doctype html><html><body style='background:#0b0f16;color:#ff7b72;font-family:Segoe UI,sans-serif;text-align:center;padding-top:60px;'><h2>EVE SSO Login Cancelled or Failed</h2><p>You can close this tab and retry in the overlay.</p></body></html>";
                let resp = format!(
                    "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    html.len(),
                    html
                );
                let _ = socket.write_all(resp.as_bytes()).await;
                let _ = socket.shutdown().await;
                return Err(if error_msg.is_empty() {
                    "EVE SSO callback did not contain an authorization code.".to_string()
                } else {
                    format!("EVE SSO error: {}", error_msg)
                });
            }
        }
    })
    .await;

    match result {
        Ok(inner) => inner,
        Err(_) => Err("EVE SSO login timed out after 3 minutes. Please try again.".to_string()),
    }
}

async fn fetch_character_affil(client: &Client, character_id: i64) -> (i64, i64, i64) {
    let url = format!(
        "https://esi.evetech.net/latest/characters/{}/?datasource=tranquility",
        character_id
    );
    if let Ok(r) = client.get(&url).send().await {
        if r.status().is_success() {
            if let Ok(info) = r.json::<EsiCharInfo>().await {
                return (
                    info.corporation_id.unwrap_or(0),
                    info.alliance_id.unwrap_or(0),
                    info.faction_id.unwrap_or(0),
                );
            }
        }
    }
    (0, 0, 0)
}

/// Refreshes the EVE SSO access token if expired (or expiring within 90 seconds).
/// Returns `Ok((updated_record, did_refresh))`.
pub async fn ensure_valid_token(auth: &SsoAuthRecord) -> Result<(SsoAuthRecord, bool), String> {
    if now_epoch() < auth.expires_at - 90 {
        return Ok((auth.clone(), false));
    }

    let client = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    let form_body = format!(
        "grant_type=refresh_token&refresh_token={}&client_id={}",
        urlencoding::encode(&auth.refresh_token),
        urlencoding::encode(&auth.client_id)
    );

    let resp = client
        .post("https://login.eveonline.com/v2/oauth/token")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form_body)
        .send()
        .await
        .map_err(|e| format!("Token refresh network error: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!(
            "EVE SSO token refresh failed ({}): {}. Please log in again.",
            status, body
        ));
    }

    let tok: TokenResponse = resp
        .json()
        .await
        .map_err(|e| format!("Token refresh parse error: {}", e))?;

    let (char_id, char_name, jwt_exp) = decode_eve_jwt(&tok.access_token)?;
    let mut updated = auth.clone();
    updated.character_id = char_id;
    updated.character_name = char_name;
    updated.access_token = tok.access_token;
    // Handle refresh token rotation cleanly
    if let Some(new_rt) = tok.refresh_token {
        if !new_rt.is_empty() {
            updated.refresh_token = new_rt;
        }
    }
    updated.expires_at = jwt_exp.min(now_epoch() + tok.expires_in);
    Ok((updated, true))
}
