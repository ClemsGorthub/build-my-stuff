use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use super::sde_seed::HULL_SEEDS;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntelChatReport {
    pub id: String,
    pub timestamp_epoch: i64,
    pub timestamp_str: String,
    pub channel_name: String,
    pub channel_kind: String, // "FLEET" | "ALLIANCE"
    pub reporter: String,
    pub raw_message: String,
    pub systems: Vec<String>,
    pub hulls: Vec<String>,
    pub tags: Vec<String>, // "CAMP", "CYNO", "ESS", "CAP", "HOSTILE", "CLEAR", "HOME"
    pub severity: i64,     // 3 = Critical (Camp/Cyno/Cap/ESS/Home), 2 = Hostile Sighting, 1 = Clear/Info, 0 = Junk
    pub is_junk: bool,
    pub jumps_from_current: Option<i64>,
    pub jumps_from_home: Option<i64>,
    pub is_home_threat: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredChatChannel {
    pub channel_prefix: String,
    pub latest_file: String,
    pub modified_epoch: i64,
    pub is_fleet: bool,
}

/// Scans `Documents/EVE/logs/Chatlogs/` for recent unique EVE chat channel prefixes
/// (excluding `Local`) so the user can toggle Alliance/Home Intel channels in 1 click.
pub fn discover_recent_chat_channels(chatlogs_dir: &Path) -> Vec<DiscoveredChatChannel> {
    let Ok(entries) = fs::read_dir(chatlogs_dir) else {
        return Vec::new();
    };

    let mut latest_by_channel: HashMap<String, (i64, String)> = HashMap::new();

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
        let Some(prefix) = extract_channel_prefix_from_filename(&fname) else {
            continue;
        };
        if prefix.eq_ignore_ascii_case("Local")
            || prefix.eq_ignore_ascii_case("Rookie Help")
            || prefix.eq_ignore_ascii_case("Help")
            || prefix.eq_ignore_ascii_case("Mining")
            || prefix.eq_ignore_ascii_case("Recruitment")
            || prefix.eq_ignore_ascii_case("Jita")
        {
            continue;
        }

        let mod_epoch = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        latest_by_channel
            .entry(prefix)
            .and_modify(|cur| {
                if mod_epoch > cur.0 {
                    *cur = (mod_epoch, fname.clone());
                }
            })
            .or_insert((mod_epoch, fname));
    }

    let mut out: Vec<DiscoveredChatChannel> = latest_by_channel
        .into_iter()
        .map(|(prefix, (mod_epoch, latest_file))| {
            let is_fleet = prefix.eq_ignore_ascii_case("Fleet");
            DiscoveredChatChannel {
                channel_prefix: prefix,
                latest_file,
                modified_epoch: mod_epoch,
                is_fleet,
            }
        })
        .collect();

    out.sort_by(|a, b| b.modified_epoch.cmp(&a.modified_epoch));
    out.truncate(30);
    out
}

/// Extracts channel name from EVE chatlog filename format:
/// `<ChannelName>_YYYYMMDD_HHMMSS_<CharID>.txt` -> `<ChannelName>`
pub fn extract_channel_prefix_from_filename(filename: &str) -> Option<String> {
    let stem = filename.strip_suffix(".txt")?;
    let parts: Vec<&str> = stem.split('_').collect();
    if parts.len() < 4 {
        return None;
    }
    // Last 3 parts are YYYYMMDD, HHMMSS, CharacterID
    let date_ok = parts[parts.len() - 3].len() == 8
        && parts[parts.len() - 3].chars().all(|c| c.is_ascii_digit());
    let time_ok = parts[parts.len() - 2].len() == 6
        && parts[parts.len() - 2].chars().all(|c| c.is_ascii_digit());
    let char_ok = parts[parts.len() - 1].chars().all(|c| c.is_ascii_digit());
    if date_ok && time_ok && char_ok {
        let name = parts[..parts.len() - 3].join("_");
        if !name.is_empty() {
            return Some(name);
        }
    }
    None
}


/// Parses an EVE Online chatlog UTC timestamp (`YYYY.MM.DD HH:MM:SS`) into Unix epoch seconds.
pub fn parse_eve_chat_timestamp_utc(ts_str: &str) -> Option<i64> {
    let clean = ts_str.trim();
    let (date_part, time_part) = clean.split_once(' ')?;
    let mut d_it = date_part.split('.');
    let y: i64 = d_it.next()?.parse().ok()?;
    let m: u32 = d_it.next()?.parse().ok()?;
    let d: u32 = d_it.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || y < 2003 {
        return None;
    }

    let mut t_it = time_part.split(':');
    let hh: i64 = t_it.next()?.parse().ok()?;
    let mm: i64 = t_it.next()?.parse().ok()?;
    let ss: i64 = t_it.next()?.parse().ok()?;
    if !(0..=23).contains(&hh) || !(0..=59).contains(&mm) || !(0..=59).contains(&ss) {
        return None;
    }

    // Howard Hinnant civil-to-days formula (UTC)
    let y_adj = y - if m <= 2 { 1 } else { 0 };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = (y_adj - era * 400) as u64;
    let m_adj = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * m_adj + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + (doe as i64) - 719468;

    Some(days * 86400 + hh * 3600 + mm * 60 + ss)
}

/// Formats a Unix epoch timestamp into EVE Online's UTC chatlog format (`YYYY.MM.DD HH:MM:SS`).
pub fn format_eve_chat_timestamp_utc(epoch: i64) -> String {
    let days = epoch.div_euclid(86400);
    let secs_of_day = epoch.rem_euclid(86400);
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;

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

    format!(
        "{:04}.{:02}.{:02} {:02}:{:02}:{:02}",
        year, m, d, hour, minute, second
    )
}

/// Parses a single EVE Chatlog line from Fleet or an Alliance Intel channel through the
/// two-stage tactical signal/junk filter.
/// Format: `[ 2026.12.05 09:15:22 ] Pilot Name > ZXB-VC 3x Loki + Sabre on gate`
pub fn parse_intel_chat_line(
    raw_line: &str,
    channel_name: &str,
    channel_kind: &str,
    known_systems: &HashSet<String>,
) -> Option<IntelChatReport> {
    let line = raw_line.trim().trim_start_matches('\u{feff}');
    if !line.starts_with('[') {
        return None;
    }
    let close_br = line.find(']')?;
    let ts_str = line[1..close_br].trim().to_string();
    let rest = line[close_br + 1..].trim();
    let (reporter_raw, msg_raw) = rest.split_once('>')?;
    let reporter = reporter_raw.trim().to_string();
    let msg = msg_raw.trim().to_string();

    if msg.is_empty() || reporter.eq_ignore_ascii_case("EVE System") {
        return None;
    }

    // Require a valid EVE UTC timestamp so malformed/partial lines cannot spoof current time
    let msg_epoch = parse_eve_chat_timestamp_utc(&ts_str)?;

    let msg_low = msg.to_lowercase();

    // Quick obvious banter check (single-word chatter like "x", "o7", "gf", "ty", "lol", "1")
    let obvious_banter = [
        "x", "o7", "o/", "gf", "ty", "thx", "thanks", "lol", "lmao", "kek", "brb", "afk",
        "ready", "rdy", "here", "inv", "invite", "fleet", "warp", "align", "jump", "hold",
        "gate is red", "gate is green", "undock", "dock", "yes", "no", "ok", "okay", "np",
        "gg", "rip", "f", "wb", "hi", "hey", "hello", "sup", "yo",
    ];
    let is_short_banter = obvious_banter.iter().any(|b| msg_low == *b);

    // 1. Extract Solar Systems mentioned in the message
    let systems = extract_systems_from_text(&msg, known_systems);

    // 2. Extract known PvP Ship Hulls mentioned in the message
    let hulls = extract_hulls_from_text(&msg_low);

    // 3. Detect tactical intel tags
    let mut tags: Vec<String> = Vec::new();
    if msg_low.contains("camp")
        || msg_low.contains("bubble")
        || msg_low.contains("drag")
        || msg_low.contains("smartbomb")
        || msg_low.contains("sabre on")
        || msg_low.contains("dictor")
    {
        tags.push("CAMP".to_string());
    }
    if msg_low.contains("cyno") || msg_low.contains("blops") || msg_low.contains("bridge") || msg_low.contains("hotdrop") {
        tags.push("CYNO".to_string());
    }
    if msg_low.contains("ess") || msg_low.contains("main bank") || msg_low.contains("reserve") || msg_low.contains("robbing") || msg_low.contains("stealing") {
        tags.push("ESS".to_string());
    }
    if msg_low.contains("dread")
        || msg_low.contains("fax")
        || msg_low.contains("carrier")
        || msg_low.contains("super")
        || msg_low.contains("titan")
        || msg_low.contains("rorq")
        || msg_low.contains("capitals")
        || msg_low.contains("marauder")
    {
        tags.push("CAP".to_string());
    }
    if msg_low.contains("clr")
        || msg_low.contains("clear")
        || msg_low.contains("nv")
        || msg_low.contains("empty")
        || msg_low.contains("gone")
        || msg_low.contains("safe")
    {
        tags.push("CLEAR".to_string());
    }

    let has_hostile_keyword = msg_low.contains("spike")
        || msg_low.contains("neut")
        || msg_low.contains("red")
        || msg_low.contains("hostile")
        || msg_low.contains("gang")
        || msg_low.contains("roam")
        || msg_low.contains("tackled")
        || msg_low.contains("point")
        || msg_low.contains("gate")
        || msg_low.contains("wormhole")
        || msg_low.contains(" wh ")
        || msg_low.ends_with(" wh")
        || msg_low.contains("status")
        || msg_low.contains("spotted")
        || msg_low.contains("in local")
        || msg_low.contains("on scan")
        || msg_low.contains("dscan");

    if (has_hostile_keyword || !hulls.is_empty() || (!systems.is_empty() && !tags.contains(&"CLEAR".to_string())))
        && !tags.contains(&"CLEAR".to_string())
    {
        if !tags.contains(&"HOSTILE".to_string()) && (!systems.is_empty() || !hulls.is_empty() || has_hostile_keyword) {
            tags.push("HOSTILE".to_string());
        }
    }

    // Stage 1 Signal vs. Junk Gate
    // In Alliance Intel channels, a system name OR tactical keyword OR hull is signal;
    // In Fleet chat (noisier), require a system name OR tactical tag/hull (reject banter).
    let has_tactical_signal = !systems.is_empty()
        || !hulls.is_empty()
        || !tags.is_empty()
        || (channel_kind == "ALLIANCE" && has_hostile_keyword);

    let is_junk = is_short_banter || !has_tactical_signal;

    let severity = if is_junk {
        0
    } else if tags.iter().any(|t| t == "CAMP" || t == "CYNO" || t == "ESS" || t == "CAP") {
        3
    } else if tags.iter().any(|t| t == "HOSTILE") {
        2
    } else {
        1
    };

    let id = format!(
        "{}:{}:{}",
        msg_epoch,
        channel_name.to_lowercase(),
        simple_hash(&format!("{}|{}|{}", ts_str, reporter, msg))
    );

    Some(IntelChatReport {
        id,
        timestamp_epoch: msg_epoch,
        timestamp_str: ts_str,
        channel_name: channel_name.to_string(),
        channel_kind: channel_kind.to_string(),
        reporter,
        raw_message: msg,
        systems,
        hulls,
        tags,
        severity,
        is_junk,
        jumps_from_current: None,
        jumps_from_home: None,
        is_home_threat: false,
    })
}

/// Extracts EVE Nullsec/Wormhole system codes (e.g. `1DQ1-A`, `ZXB-VC`, `9HXQ-G`, `J123456`)
/// and matches words against known cached EVE system names.
pub fn extract_systems_from_text(msg: &str, known_systems: &HashSet<String>) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let notable_named = [
        "jita", "amarr", "dodixie", "rens", "hek", "tama", "amamake", "rancer", "ahbazon",
        "hed-gp", "keberz", "vecamia", "dorit", "sendaya", "misaba", "turnur", "zarzakh",
        "stain", "curse", "venal", "syndicate", "delve", "querious", "catch", "fountain",
        "providence", "impass", "esoteria", "tenerifis", "immensea", "feythabolis",
        "sakht", "hophib", "aridia", "lowsec", "pr-8ca",
    ];

    for raw_tok in msg.split_whitespace() {
        let tok = raw_tok
            .trim_matches(|c: char| !c.is_alphanumeric() && c != '-')
            .trim_end_matches('*');
        if tok.len() < 3 || tok.len() > 18 {
            continue;
        }

        // 1. Nullsec system pattern: A-B where left is 1..=4 alnum, right is 1..=5 alnum,
        //    at least one digit OR classic 3-2 / 2-3 / 4-1 uppercase code (and not common English hyphen words)
        if looks_like_nullsec_system_code(tok) {
            let up = tok.to_uppercase();
            if !found.iter().any(|x| x.eq_ignore_ascii_case(&up)) {
                found.push(up);
            }
            continue;
        }

        // 2. Wormhole J-space code: J + 6 digits
        if tok.len() == 7
            && (tok.starts_with('J') || tok.starts_with('j'))
            && tok[1..].chars().all(|c| c.is_ascii_digit())
        {
            let up = tok.to_uppercase();
            if !found.iter().any(|x| x.eq_ignore_ascii_case(&up)) {
                found.push(up);
            }
            continue;
        }

        // 3. Known cached EVE system names from SQLite
        let low = tok.to_lowercase();
        if known_systems.contains(&low)
            || notable_named
                .iter()
                .take(17) // actual solar systems only, not region names
                .any(|s| *s == low)
        {
            let pretty = capitalize_first(tok);
            if !found.iter().any(|x| x.eq_ignore_ascii_case(&pretty)) {
                found.push(pretty);
            }
        }
    }

    found
}

fn looks_like_nullsec_system_code(tok: &str) -> bool {
    let Some((left, right)) = tok.split_once('-') else {
        return false;
    };
    if right.contains('-') {
        return false;
    }
    if left.is_empty() || left.len() > 4 || right.is_empty() || right.len() > 5 {
        return false;
    }
    if !left.chars().all(|c| c.is_ascii_alphanumeric())
        || !right.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return false;
    }

    // Reject common non-system hyphenated tokens (like "t1-t2", "10-15", "re-ping", "in-game", "co-op")
    let low = tok.to_lowercase();
    let false_positives = [
        "in-game", "re-ping", "co-op", "anti-cap", "mid-slot", "low-sec", "high-sec",
        "null-sec", "off-grid", "on-grid", "pre-heat", "semi-afk", "all-in", "x-up",
    ];
    if false_positives.iter().any(|fp| *fp == low) {
        return false;
    }
    if left.chars().all(|c| c.is_ascii_digit()) && right.chars().all(|c| c.is_ascii_digit()) {
        return false; // pure number range like "5-10"
    }

    let has_digit = tok.chars().any(|c| c.is_ascii_digit());
    let has_alpha = tok.chars().any(|c| c.is_ascii_alphabetic());
    let all_upper_or_digit = tok
        .chars()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-');

    // EVE Nullsec codes almost always have a digit+letter combo (1DQ1-A, 9HXQ-G, T5ZI-S, 3-DMQT)
    // OR are written in uppercase like ZXB-VC / HED-GP / J-CIJV
    (has_digit && has_alpha && tok.len() >= 4)
        || (all_upper_or_digit && has_alpha && tok.len() >= 5 && tok.len() <= 7)
}

fn extract_hulls_from_text(msg_low: &str) -> Vec<String> {
    let mut found = Vec::new();
    // Check common PvP hulls from our SDE seed plus extra popular roam/home-defense hulls
    for h in HULL_SEEDS {
        let name_low = h.hull_name.to_lowercase();
        if name_low.len() < 4 {
            continue;
        }
        if contains_word(msg_low, &name_low) && !found.iter().any(|x: &String| x == h.hull_name) {
            found.push(h.hull_name.to_string());
        }
    }
    let extra_hulls = [
        "Ishtar", "Gila", "Praxis", "Rattlesnake", "Tornado", "Naga", "Oracle", "Talos",
        "Redeemer", "Sin", "Panther", "Widow", "Marshal", "Rorqual", "Nidhoggur", "Thanatos",
        "Archon", "Chimera", "Revelation", "Phoenix", "Moros", "Naglfar", "Apostle", "Minokawa",
        "Lif", "Ninazu", "Hel", "Nyx", "Aeon", "Wyvern", "Erebus", "Avatar", "Ragnarok",
        "Leviathan", "Hecate", "Jackdaw", "Confessor", "Svipul", "Catalyst", "Coercer",
        "Manticore", "Nemesis", "Purifier", "Hound", "Astero", "Stratios", "Pacifier",
        "Enforcer", "Cheetah", "Buzzard", "Helios", "Anathema", "Tengu", "Loki", "Legion",
        "Proteus", "Onyx", "Broadsword", "Phobos", "Devoter",
    ];
    for eh in extra_hulls {
        let low = eh.to_lowercase();
        if contains_word(msg_low, &low) && !found.iter().any(|x| x.eq_ignore_ascii_case(eh)) {
            found.push(eh.to_string());
        }
    }
    found.truncate(6);
    found
}

fn contains_word(haystack: &str, needle: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let before_ok = abs == 0
            || !haystack[..abs]
                .chars()
                .next_back()
                .map(|c| c.is_alphanumeric())
                .unwrap_or(false);
        let after_idx = abs + needle.len();
        let after_ok = after_idx >= haystack.len()
            || !haystack[after_idx..]
                .chars()
                .next()
                .map(|c| c.is_alphanumeric())
                .unwrap_or(false);
        if before_ok && after_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn simple_hash(s: &str) -> u64 {
    let mut h: u64 = 14695981039346656037;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}
