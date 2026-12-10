use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

use super::intel_chat::{
    extract_channel_prefix_from_filename, parse_intel_chat_line, IntelChatReport,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CombatLogEvent {
    pub id: String,
    pub timestamp_epoch: i64,
    pub pilot_name: String,
    pub corp_ticker: String,
    pub hull_type: String,
    pub threat_kind: String,
    pub severity: i64,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogWatcherStatus {
    pub logs_dir: String,
    pub chatlog_file: String,
    pub gamelog_file: String,
    pub watched_intel_files: Vec<String>,
    pub current_system: String,
    pub active: bool,
}

/// Auto-detects the EVE Online logs folder across standard Windows Documents and OneDrive Documents.
pub fn detect_eve_logs_dir(custom_override: Option<&str>) -> Option<PathBuf> {
    if let Some(ov) = custom_override {
        let p = PathBuf::from(ov.trim());
        if !ov.trim().is_empty() && p.exists() {
            return Some(p);
        }
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let base = PathBuf::from(&profile);
        candidates.push(base.join("Documents").join("EVE").join("logs"));
        candidates.push(
            base.join("OneDrive")
                .join("Documents")
                .join("EVE")
                .join("logs"),
        );
    }
    if let Ok(od) = std::env::var("OneDrive") {
        candidates.push(PathBuf::from(od).join("Documents").join("EVE").join("logs"));
    }
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(PathBuf::from(home).join("Documents").join("EVE").join("logs"));
    }

    let mut best: Option<(SystemTime, PathBuf)> = None;
    for dir in candidates {
        if !dir.exists() {
            continue;
        }
        let newest_game = find_latest_file(&dir.join("Gamelogs"), "", ".txt")
            .and_then(|p| fs::metadata(p).ok()?.modified().ok());
        let newest_chat = find_latest_file(&dir.join("Chatlogs"), "Local_", ".txt")
            .and_then(|p| fs::metadata(p).ok()?.modified().ok());
        let ts = newest_game.max(newest_chat).unwrap_or(UNIX_EPOCH);
        match &best {
            Some((best_ts, _)) if ts <= *best_ts => {}
            _ => best = Some((ts, dir)),
        }
    }

    best.map(|(_, p)| p)
}

fn find_latest_file(dir: &Path, prefix: &str, suffix: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut newest: Option<(SystemTime, PathBuf)> = None;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = path.file_name()?.to_string_lossy();
        if !prefix.is_empty() && !name.starts_with(prefix) {
            continue;
        }
        if !suffix.is_empty() && !name.ends_with(suffix) {
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(UNIX_EPOCH);
        match &newest {
            Some((t, _)) if modified <= *t => {}
            _ => newest = Some((modified, path)),
        }
    }
    newest.map(|(_, p)| p)
}

/// Finds the latest chatlog file for each watched channel prefix (Fleet + configured Alliance Intel prefixes).
fn find_latest_intel_chat_files(
    chat_dir: &Path,
    watched_prefixes: &[String],
) -> Vec<(String, String, PathBuf)> {
    // Returns Vec<(channel_name, channel_kind, path)>
    let Ok(entries) = fs::read_dir(chat_dir) else {
        return Vec::new();
    };

    let mut best_per_channel: HashMap<String, (SystemTime, String, PathBuf)> = HashMap::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(fname) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        if !fname.ends_with(".txt") {
            continue;
        }
        let Some(chan_name) = extract_channel_prefix_from_filename(&fname) else {
            continue;
        };
        if chan_name.eq_ignore_ascii_case("Local") {
            continue;
        }

        let is_fleet = chan_name.eq_ignore_ascii_case("Fleet");
        let matches_alliance = watched_prefixes.iter().any(|wp| {
            let clean = wp.trim().to_lowercase();
            !clean.is_empty()
                && (chan_name.to_lowercase() == clean || chan_name.to_lowercase().contains(&clean))
        });

        if !is_fleet && !matches_alliance {
            continue;
        }

        let modified = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(UNIX_EPOCH);
        let kind = if is_fleet {
            "FLEET".to_string()
        } else {
            "ALLIANCE".to_string()
        };

        best_per_channel
            .entry(chan_name.clone())
            .and_modify(|cur| {
                if modified > cur.0 {
                    *cur = (modified, kind.clone(), path.clone());
                }
            })
            .or_insert((modified, kind, path));
    }

    best_per_channel
        .into_iter()
        .map(|(chan, (_, kind, path))| (chan, kind, path))
        .collect()
}

fn decode_eve_chat_bytes(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let start = if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        2
    } else {
        0
    };
    let slice = &bytes[start..];
    let looks_utf16le =
        slice.len() >= 4 && (slice[1] == 0x00 || (slice.len() >= 4 && slice[3] == 0x00));

    if looks_utf16le {
        let mut units = Vec::with_capacity(slice.len() / 2);
        let mut i = 0;
        while i + 1 < slice.len() {
            units.push(u16::from_le_bytes([slice[i], slice[i + 1]]));
            i += 2;
        }
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(slice).to_string()
    }
}

pub fn parse_system_change_line(line: &str) -> Option<String> {
    let clean = line.trim().trim_start_matches('\u{feff}');
    let marker = "Channel changed to Local :";
    if let Some(pos) = clean.find(marker) {
        let sys = clean[pos + marker.len()..].trim();
        if !sys.is_empty() {
            return Some(sys.to_string());
        }
    }
    None
}

pub fn strip_eve_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

pub fn parse_combat_log_line(raw_line: &str) -> Option<CombatLogEvent> {
    if !raw_line.contains("(combat)") {
        return None;
    }
    let clean = strip_eve_tags(raw_line);
    let after_combat = clean.split_once("(combat)")?.1.trim();
    if after_combat.is_empty() {
        return None;
    }

    let low = after_combat.to_lowercase();
    let now_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let is_incoming_ewar =
        low.contains("to you") || low.contains("from ") && !low.contains("from you");

    if !is_incoming_ewar {
        return None;
    }

    let (threat_kind, severity) = if low.contains("jammed") || low.contains("ecm") || low.contains("jam attempt") {
        ("JAM", 3)
    } else if low.contains("warp scramble") || low.contains("warp disrupt") {
        ("SCRAM", 3)
    } else if low.contains("webif") || low.contains("stasis web") || low.contains("grappler") {
        ("WEB", 3)
    } else if low.contains("sensor damp") || low.contains("tracking disrupt") || low.contains("guidance disrupt") {
        ("DAMP", 2)
    } else if low.contains("neutraliz") || low.contains("energy drained") || low.contains("nosferatu") {
        ("NEUT", 2)
    } else if low.contains("target paint") {
        ("PAINT", 2)
    } else if low.contains(" from ")
        && (low.contains("hits")
            || low.contains("penetrates")
            || low.contains("smashes")
            || low.contains("wrecks")
            || low.contains("glances")
            || low.contains("grazes")
            || low.contains("misses you completely"))
    {
        ("DPS", 1)
    } else {
        return None;
    };

    let from_pos = low.find(" from ")?;
    let after_from = after_combat.get(from_pos + 6..)?.trim();

    let entity_part = after_from
        .split(" to you")
        .next()
        .unwrap_or(after_from)
        .split(" - ")
        .next()
        .unwrap_or(after_from)
        .trim()
        .trim_end_matches('!')
        .trim();

    let (pilot_name, corp_ticker, hull_type) = parse_combat_entity(entity_part);
    if pilot_name.is_empty() || pilot_name.eq_ignore_ascii_case("you") {
        return None;
    }

    if corp_ticker.is_empty() && is_likely_npc(&pilot_name, &hull_type) {
        return None;
    }

    let id = format!("{}:{}:{}", now_epoch, pilot_name.to_lowercase(), threat_kind);
    let detail = if hull_type.is_empty() {
        format!("{} ({})", threat_kind, pilot_name)
    } else {
        format!("{} — {} ({})", threat_kind, pilot_name, hull_type)
    };

    Some(CombatLogEvent {
        id,
        timestamp_epoch: now_epoch,
        pilot_name,
        corp_ticker,
        hull_type,
        threat_kind: threat_kind.to_string(),
        severity,
        detail,
    })
}

fn parse_combat_entity(entity: &str) -> (String, String, String) {
    let mut rest = entity.trim().to_string();
    let mut hull = String::new();
    let mut corp = String::new();

    if let (Some(open_p), Some(close_p)) = (rest.rfind('('), rest.rfind(')')) {
        if close_p > open_p {
            hull = rest[open_p + 1..close_p].trim().to_string();
            rest = rest[..open_p].trim().to_string();
        }
    }

    if let (Some(open_b), Some(close_b)) = (rest.rfind('['), rest.rfind(']')) {
        if close_b > open_b {
            corp = rest[open_b + 1..close_b].trim().to_string();
            rest = rest[..open_b].trim().to_string();
        }
    }

    (rest.trim().to_string(), corp, hull)
}

fn is_likely_npc(name: &str, hull: &str) -> bool {
    if !hull.is_empty() {
        return false;
    }
    let n = name.to_lowercase();
    let npc_prefixes = [
        "guristas", "serpentis", "angel ", "blood ", "sansha", "gisti", "pithi",
        "centii", "corpii", "coreli", "arch ", "dire ", "shadow ", "dark blood",
        "true sansha", "domination", "dread ", "sentry ", "tower ", "concord",
        "caldari navy", "amarr navy", "gallente federation", "republic fleet",
        "rogue drone", "sleeper", "drifter", "triglavian", "edencom",
    ];
    npc_prefixes.iter().any(|p| n.starts_with(p))
}

/// Spawns the passive EVE log watcher thread:
/// - `Local_*.txt` -> automatic system jump tracking
/// - `Gamelogs/*.txt` -> live combat / EWAR alerts
/// - `Fleet_*.txt` + configured Alliance Intel chatlogs -> noise-filtered intel reports
pub fn spawn_log_watcher(
    app: AppHandle,
    custom_dir_state: Arc<Mutex<Option<String>>>,
    status_state: Arc<Mutex<LogWatcherStatus>>,
    watched_channels_state: Arc<Mutex<Vec<String>>>,
    known_systems_state: Arc<Mutex<HashSet<String>>>,
    intel_feed_state: Arc<Mutex<Vec<IntelChatReport>>>,
) {
    std::thread::spawn(move || {
        let mut active_chat_file: Option<PathBuf> = None;
        let mut chat_offset: u64 = 0;

        let mut active_game_file: Option<PathBuf> = None;
        let mut game_offset: u64 = 0;

        // Track byte offset per active Fleet / Alliance intel log file
        let mut intel_file_offsets: HashMap<PathBuf, u64> = HashMap::new();

        loop {
            let override_dir = custom_dir_state.lock().ok().and_then(|g| g.clone());
            let logs_dir = detect_eve_logs_dir(override_dir.as_deref());

            if let Some(dir) = logs_dir {
                let chat_dir = dir.join("Chatlogs");
                let game_dir = dir.join("Gamelogs");

                // --- 1. Watch Local Chatlog (UTF-16LE) ---
                if let Some(latest_chat) = find_latest_file(&chat_dir, "Local_", ".txt") {
                    if active_chat_file.as_ref() != Some(&latest_chat) {
                        active_chat_file = Some(latest_chat.clone());
                        if let Ok(bytes) = fs::read(&latest_chat) {
                            chat_offset = bytes.len() as u64;
                            let text = decode_eve_chat_bytes(&bytes);
                            let mut last_sys: Option<String> = None;
                            for line in text.lines() {
                                if let Some(sys) = parse_system_change_line(line) {
                                    last_sys = Some(sys);
                                }
                            }
                            if let Some(sys) = last_sys {
                                if let Ok(mut st) = status_state.lock() {
                                    st.current_system = sys.clone();
                                }
                                let _ = app.emit("eve-system-changed", sys);
                            }
                        } else {
                            chat_offset = 0;
                        }
                    } else if let Ok(mut f) = File::open(&latest_chat) {
                        if let Ok(meta) = f.metadata() {
                            let len = meta.len();
                            if len > chat_offset {
                                let aligned = chat_offset - (chat_offset % 2);
                                if f.seek(SeekFrom::Start(aligned)).is_ok() {
                                    let mut buf = Vec::new();
                                    if f.read_to_end(&mut buf).is_ok() {
                                        chat_offset = aligned + buf.len() as u64;
                                        let text = decode_eve_chat_bytes(&buf);
                                        for line in text.lines() {
                                            if let Some(sys) = parse_system_change_line(line) {
                                                if let Ok(mut st) = status_state.lock() {
                                                    st.current_system = sys.clone();
                                                }
                                                let _ = app.emit("eve-system-changed", sys);
                                            }
                                        }
                                    }
                                }
                            } else if len < chat_offset {
                                chat_offset = len;
                            }
                        }
                    }
                }

                // --- 2. Watch Active Gamelog (UTF-8 Combat Events) ---
                if let Some(latest_game) = find_latest_file(&game_dir, "", ".txt") {
                    if active_game_file.as_ref() != Some(&latest_game) {
                        active_game_file = Some(latest_game.clone());
                        game_offset = fs::metadata(&latest_game).map(|m| m.len()).unwrap_or(0);
                    } else if let Ok(mut f) = File::open(&latest_game) {
                        if let Ok(meta) = f.metadata() {
                            let len = meta.len();
                            if len > game_offset {
                                if f.seek(SeekFrom::Start(game_offset)).is_ok() {
                                    let mut buf = Vec::new();
                                    if f.read_to_end(&mut buf).is_ok() {
                                        game_offset += buf.len() as u64;
                                        let chunk = String::from_utf8_lossy(&buf);
                                        for line in chunk.lines() {
                                            if let Some(ev) = parse_combat_log_line(line) {
                                                let _ = app.emit("eve-combat-event", ev);
                                            }
                                        }
                                    }
                                }
                            } else if len < game_offset {
                                game_offset = len;
                            }
                        }
                    }
                }

                // --- 3. Watch Fleet + Configured Alliance Intel Chatlogs ---
                let watched_prefixes = watched_channels_state
                    .lock()
                    .map(|v| v.clone())
                    .unwrap_or_default();
                let known_sys = known_systems_state
                    .lock()
                    .map(|s| s.clone())
                    .unwrap_or_default();

                let active_intel_files = find_latest_intel_chat_files(&chat_dir, &watched_prefixes);
                let mut watched_names: Vec<String> = Vec::new();

                const INTEL_MAX_AGE_SECS: i64 = 15 * 60; // Only keep fresh intel from the last 15 minutes
                let now_secs = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                let freshness_cutoff = now_secs - INTEL_MAX_AGE_SECS;

                // Automatically prune expired intel from memory even when chat is quiet
                if let Ok(mut feed) = intel_feed_state.lock() {
                    feed.retain(|r| r.timestamp_epoch >= freshness_cutoff);
                }

                for (chan_name, chan_kind, path) in active_intel_files {
                    watched_names.push(format!("{} ({})", chan_name, chan_kind));

                    if !intel_file_offsets.contains_key(&path) {
                        // First time attaching to this log file:
                        // If the file hasn't been modified in the last 15 minutes (old/offline session),
                        // jump straight to EOF so zero old intel is loaded or displayed.
                        if let Ok(mut f) = File::open(&path) {
                            let meta = f.metadata().ok();
                            let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                            let mod_secs = meta
                                .as_ref()
                                .and_then(|m| m.modified().ok())
                                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                                .map(|d| d.as_secs() as i64)
                                .unwrap_or(0);

                            if mod_secs < freshness_cutoff {
                                intel_file_offsets.insert(path.clone(), len);
                            } else {
                                // Active session file: scan last ~6 KB, but ONLY ingest lines whose
                                // real EVE UTC timestamp is within the last 15 minutes.
                                let start = len.saturating_sub(6144);
                                let aligned = start - (start % 2);
                                if f.seek(SeekFrom::Start(aligned)).is_ok() {
                                    let mut buf = Vec::new();
                                    if f.read_to_end(&mut buf).is_ok() {
                                        intel_file_offsets
                                            .insert(path.clone(), aligned + buf.len() as u64);
                                        let text = decode_eve_chat_bytes(&buf);
                                        for line in text.lines() {
                                            if let Some(rep) = parse_intel_chat_line(
                                                line,
                                                &chan_name,
                                                &chan_kind,
                                                &known_sys,
                                            ) {
                                                if rep.timestamp_epoch >= freshness_cutoff {
                                                    push_intel_report(&intel_feed_state, &app, rep);
                                                }
                                            }
                                        }
                                    }
                                } else {
                                    intel_file_offsets.insert(path.clone(), len);
                                }
                            }
                        }
                    } else if let Ok(mut f) = File::open(&path) {
                        let prev_off = *intel_file_offsets.get(&path).unwrap_or(&0);
                        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
                        if len > prev_off {
                            let aligned = prev_off - (prev_off % 2);
                            if f.seek(SeekFrom::Start(aligned)).is_ok() {
                                let mut buf = Vec::new();
                                if f.read_to_end(&mut buf).is_ok() {
                                    intel_file_offsets
                                        .insert(path.clone(), aligned + buf.len() as u64);
                                    let text = decode_eve_chat_bytes(&buf);
                                    for line in text.lines() {
                                        if let Some(rep) = parse_intel_chat_line(
                                            line,
                                            &chan_name,
                                            &chan_kind,
                                            &known_sys,
                                        ) {
                                            if rep.timestamp_epoch >= freshness_cutoff {
                                                push_intel_report(&intel_feed_state, &app, rep);
                                            }
                                        }
                                    }
                                }
                            }
                        } else if len < prev_off {
                            intel_file_offsets.insert(path.clone(), len);
                        }
                    }
                }

                watched_names.sort();

                if let Ok(mut st) = status_state.lock() {
                    st.logs_dir = dir.to_string_lossy().to_string();
                    st.chatlog_file = active_chat_file
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "None".to_string());
                    st.gamelog_file = active_game_file
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "None".to_string());
                    st.watched_intel_files = watched_names;
                    st.active = true;
                }
            } else if let Ok(mut st) = status_state.lock() {
                st.active = false;
                st.logs_dir = "Not found (set path in Intel tab)".to_string();
            }

            let _ = app.emit("overlay-heartbeat", ());
            std::thread::sleep(Duration::from_millis(450));
        }
    });
}

fn push_intel_report(
    feed_state: &Arc<Mutex<Vec<IntelChatReport>>>,
    app: &AppHandle,
    report: IntelChatReport,
) {
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let cutoff = now_secs - (15 * 60);
    if report.timestamp_epoch < cutoff {
        return;
    }

    if let Ok(mut feed) = feed_state.lock() {
        feed.retain(|r| r.timestamp_epoch >= cutoff);
        // Deduplicate by ID
        if feed.iter().any(|r| r.id == report.id) {
            return;
        }
        feed.push(report.clone());
        if feed.len() > 200 {
            let drop_n = feed.len() - 200;
            feed.drain(0..drop_n);
        }
    }
    let _ = app.emit("eve-intel-chat-event", report);
}
