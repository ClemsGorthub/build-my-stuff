use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use super::db::{
    get_cached_pilot_intel, get_doctrine_summary, lookup_sde_hull, recommend_doctrine_ammo,
    BlueStandingsPool, DoctrineSummary, PilotIntel,
};
use super::eft::{evaluate_applied_dps, parse_eft_block_with_ammo};
use super::esi_sync::EsiLiveFleetMember;
use super::logs::CombatLogEvent;
use super::parser::{DScanEntry, FleetCompMember};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedTarget {
    pub rank: usize,
    pub source: String, // "COMBAT LOG" | "D-SCAN"
    pub display_name: String,
    pub hull_type: String,
    pub role: String,
    pub distance_label: String,
    pub score: f64,
    pub hit_chance_pct: f64,
    pub reason: String,
    pub tags: Vec<String>,
    pub urgent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TacticalSnapshot {
    pub scale_mode: String,  // "small_gang" | "large_fleet"
    pub filter_mode: String, // "fleet_blues" | "fleet_only" | "strict"
    pub fleet_math_source: String, // "ESI LIVE" | "DOCTRINE"
    pub friendly_ship_count: usize,
    pub friendly_dps: f64,
    pub friendly_alpha: f64,
    pub friendly_rep_hps: f64,
    pub dscan_summary: String,
    pub dscan_enemy_count: usize,
    pub dscan_logi_count: usize,
    pub dscan_ewar_count: usize,
    pub enemy_rep_est_hps: f64,
    pub active_alert: Option<CombatLogEvent>,
    pub ranked_targets: Vec<RankedTarget>,
    pub live_optimum_ammo: Option<String>,
    pub live_optimum_reason: Option<String>,
}

/// Checks if a pilot should be excluded under the active whitelist filter:
/// 1. Hard Layer (All Modes): Active Live ESI Fleet Roster OR Pasted Fleet Composition.
/// 2. Allied Layer (FLEET+BLUES): Synced ESI +0.1..+10.0 Blue Standings (char/corp/alliance/faction IDs)
///    OR manual Blue Corp/Alliance Tickers.
#[allow(clippy::too_many_arguments)]
pub fn is_pilot_whitelisted(
    pilot_name: &str,
    character_id: i64,
    corporation_id: i64,
    alliance_id: i64,
    faction_id: i64,
    corp_ticker: &str,
    alliance_ticker: &str,
    filter_mode: &str,
    esi_fleet_members: &[EsiLiveFleetMember],
    pasted_fleet_members: &[FleetCompMember],
    blue_pool: &BlueStandingsPool,
    blue_tickers: &[String],
) -> bool {
    let p_low = pilot_name.trim().to_lowercase();

    // 1. Live ESI Fleet Roster (Hard Whitelist — always excluded)
    if (character_id > 0
        && esi_fleet_members
            .iter()
            .any(|m| m.character_id == character_id))
        || (!p_low.is_empty()
            && esi_fleet_members
                .iter()
                .any(|m| m.pilot_name.trim().eq_ignore_ascii_case(&p_low)))
    {
        return true;
    }

    // 2. Pasted Fleet Composition (Hard Whitelist — always excluded)
    if !p_low.is_empty()
        && pasted_fleet_members
            .iter()
            .any(|m| m.pilot_name.trim().eq_ignore_ascii_case(&p_low))
    {
        return true;
    }

    // 3. Allied / Coalition Blues (Active in FLEET+BLUES mode)
    if filter_mode == "fleet_blues" {
        if character_id > 0 && blue_pool.character_ids.contains(&character_id) {
            return true;
        }
        if corporation_id > 0 && blue_pool.corp_ids.contains(&corporation_id) {
            return true;
        }
        if alliance_id > 0 && blue_pool.alliance_ids.contains(&alliance_id) {
            return true;
        }
        if faction_id > 0 && blue_pool.faction_ids.contains(&faction_id) {
            return true;
        }

        let c_up = corp_ticker.trim().to_uppercase();
        let a_up = alliance_ticker.trim().to_uppercase();
        for bt in blue_tickers {
            let t = bt.trim().to_uppercase();
            if t.is_empty() {
                continue;
            }
            if (!c_up.is_empty() && c_up == t) || (!a_up.is_empty() && a_up == t) {
                return true;
            }
        }
    }

    false
}

/// Computes live friendly fleet DPS, Alpha, Reps, and representative weapon fit.
/// When live ESI fleet sync is active, maps each live fleetmate's hull to the active Doctrine's
/// saved EFT fits (including 0-count standby variants!), with SDE hull baseline fallback for
/// off-doctrine / kitchen-sink hulls.
fn compute_friendly_fleet_power(
    conn: &Connection,
    doc_summary: Option<&DoctrineSummary>,
    esi_fleet_members: &[EsiLiveFleetMember],
    use_live_esi_fleet: bool,
) -> (String, usize, f64, f64, f64, Option<super::eft::ParsedFit>) {
    if use_live_esi_fleet && !esi_fleet_members.is_empty() {
        let mut total_dps = 0.0;
        let mut total_alpha = 0.0;
        let mut total_rep_hps = 0.0;
        let mut hull_counts: HashMap<String, usize> = HashMap::new();

        for m in esi_fleet_members {
            let h_low = m.hull_name.to_lowercase();
            // Skip capsules / pods in combat DPS totals
            if h_low.contains("capsule") || h_low.contains("shuttle") {
                continue;
            }
            *hull_counts.entry(h_low).or_insert(0) += 1;
        }

        let mut best_rep_fit: Option<super::eft::ParsedFit> = None;
        let mut best_rep_count = 0usize;

        for (h_low, count) in &hull_counts {
            let c = *count as f64;
            // Try matching against saved fits in the active doctrine (SQL sorts CORE > OPT > META > FLEX)
            let matched_entry = doc_summary.and_then(|ds| {
                ds.entries
                    .iter()
                    .find(|e| e.fit.hull_name.to_lowercase() == *h_low)
            });

            if let Some(entry) = matched_entry {
                total_dps += entry.fit.dps * c;
                total_alpha += entry.fit.alpha * c;
                total_rep_hps += entry.fit.rep_hps * c;

                if entry.fit.role != "Logi" && *count > best_rep_count {
                    let ov = if entry.fit.loaded_ammo.is_empty()
                        || entry.fit.loaded_ammo == "Standard"
                    {
                        None
                    } else {
                        Some(entry.fit.loaded_ammo.as_str())
                    };
                    if let Ok(pf) = parse_eft_block_with_ammo(conn, &entry.fit.eft_raw, ov) {
                        best_rep_fit = Some(pf);
                        best_rep_count = *count;
                    }
                }
            } else if let Some(sde) = lookup_sde_hull(conn, h_low) {
                // Off-doctrine kitchen-sink fallback using SDE baseline hull stats
                total_dps += sde.base_dps * c;
                total_alpha += (sde.base_dps * 3.5) * c;
                if sde.default_role == "Logi" {
                    let rep_est = if sde.ship_class == "Logistics" {
                        750.0
                    } else if sde.ship_class.contains("Frigate") {
                        220.0
                    } else {
                        480.0
                    };
                    total_rep_hps += rep_est * c;
                }
            }
        }

        // Fallback representative fit if all fleetmates were off-doctrine
        if best_rep_fit.is_none() {
            best_rep_fit = doc_summary.and_then(|ds| {
                ds.entries
                    .iter()
                    .find(|e| e.fit.role != "Logi")
                    .and_then(|e| {
                        let ov = if e.fit.loaded_ammo.is_empty()
                            || e.fit.loaded_ammo == "Standard"
                        {
                            None
                        } else {
                            Some(e.fit.loaded_ammo.as_str())
                        };
                        parse_eft_block_with_ammo(conn, &e.fit.eft_raw, ov).ok()
                    })
            });
        }

        return (
            "ESI LIVE".to_string(),
            esi_fleet_members.len(),
            total_dps.round(),
            total_alpha.round(),
            total_rep_hps.round(),
            best_rep_fit,
        );
    }

    // Fallback: Manual Doctrine counts
    let ship_count = doc_summary
        .map(|d| d.total_ships.max(0) as usize)
        .unwrap_or(0);
    let dps = doc_summary.map(|d| d.total_dps).unwrap_or(0.0);
    let alpha = doc_summary.map(|d| d.total_alpha).unwrap_or(0.0);
    let reps = doc_summary.map(|d| d.total_rep_hps).unwrap_or(0.0);

    let rep_fit = doc_summary.and_then(|d| {
        d.entries
            .iter()
            .filter(|e| e.fit.role != "Logi" && e.target_count > 0)
            .max_by_key(|e| e.target_count)
            .or_else(|| d.entries.iter().find(|e| e.fit.role != "Logi"))
            .and_then(|e| {
                let ov = if e.fit.loaded_ammo.is_empty() || e.fit.loaded_ammo == "Standard" {
                    None
                } else {
                    Some(e.fit.loaded_ammo.as_str())
                };
                parse_eft_block_with_ammo(conn, &e.fit.eft_raw, ov).ok()
            })
    });

    ("DOCTRINE".to_string(), ship_count, dps, alpha, reps, rep_fit)
}

#[allow(clippy::too_many_arguments)]
pub fn compute_tactical_snapshot(
    conn: &Connection,
    doctrine_id: Option<i64>,
    scale_mode: &str,
    filter_mode: &str,
    use_live_esi_fleet: bool,
    esi_fleet_members: &[EsiLiveFleetMember],
    pasted_fleet_members: &[FleetCompMember],
    blue_pool: &BlueStandingsPool,
    blue_tickers: &[String],
    dscan_entries: &[DScanEntry],
    combat_events: &[CombatLogEvent],
) -> TacticalSnapshot {
    let doc_summary: Option<DoctrineSummary> =
        doctrine_id.and_then(|id| get_doctrine_summary(conn, id).ok());

    let (
        fleet_math_source,
        friendly_ship_count,
        friendly_dps,
        friendly_alpha,
        friendly_rep_hps,
        rep_fit,
    ) = compute_friendly_fleet_power(
        conn,
        doc_summary.as_ref(),
        esi_fleet_members,
        use_live_esi_fleet,
    );

    // Build friendly hull counts to subtract from D-Scan (prefers live ESI fleet hulls automatically!)
    let mut friendly_hull_counts: HashMap<String, usize> = HashMap::new();
    if filter_mode != "strict" {
        if !esi_fleet_members.is_empty() {
            for m in esi_fleet_members {
                *friendly_hull_counts
                    .entry(m.hull_name.to_lowercase())
                    .or_insert(0) += 1;
            }
        } else if !pasted_fleet_members.is_empty() {
            for m in pasted_fleet_members {
                *friendly_hull_counts
                    .entry(m.hull_type.to_lowercase())
                    .or_insert(0) += 1;
            }
        } else if let Some(ds) = &doc_summary {
            for e in &ds.entries {
                if e.target_count > 0 {
                    *friendly_hull_counts
                        .entry(e.fit.hull_name.to_lowercase())
                        .or_insert(0) += e.target_count as usize;
                }
            }
        }
    }

    let now_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let mut candidates: Vec<RankedTarget> = Vec::new();
    let mut active_alert: Option<CombatLogEvent> = None;

    // --- 1. Score Active Combat Log Threats (Last 90 seconds, Named Pilots) ---
    let mut seen_combat_pilots: HashMap<String, &CombatLogEvent> = HashMap::new();
    for ev in combat_events.iter().rev() {
        if now_epoch - ev.timestamp_epoch > 90 {
            continue;
        }
        let cached_intel: Option<PilotIntel> = get_cached_pilot_intel(conn, &ev.pilot_name);
        let (char_id, corp_id, ally_id, fac_id, ally_ticker, cached_corp_t) = match &cached_intel {
            Some(i) => (
                i.character_id,
                i.corporation_id,
                i.alliance_id,
                i.faction_id,
                i.alliance_ticker.as_str(),
                i.corp_ticker.as_str(),
            ),
            None => (0, 0, 0, 0, "", ""),
        };
        let corp_t = if !ev.corp_ticker.is_empty() {
            ev.corp_ticker.as_str()
        } else {
            cached_corp_t
        };

        if is_pilot_whitelisted(
            &ev.pilot_name,
            char_id,
            corp_id,
            ally_id,
            fac_id,
            corp_t,
            ally_ticker,
            filter_mode,
            esi_fleet_members,
            pasted_fleet_members,
            blue_pool,
            blue_tickers,
        ) {
            continue;
        }

        if ev.severity >= 2 && now_epoch - ev.timestamp_epoch <= 35 {
            match &active_alert {
                Some(prev) if prev.severity >= ev.severity => {}
                _ => active_alert = Some(ev.clone()),
            }
        }

        let key = ev.pilot_name.to_lowercase();
        seen_combat_pilots
            .entry(key)
            .and_modify(|existing| {
                if ev.severity > existing.severity {
                    *existing = ev;
                }
            })
            .or_insert(ev);
    }

    for (_, ev) in seen_combat_pilots {
        let hull_info = lookup_sde_hull(conn, &ev.hull_type);
        let role = hull_info
            .as_ref()
            .map(|h| h.default_role.clone())
            .unwrap_or_else(|| {
                if ev.severity >= 2 {
                    "EWAR".to_string()
                } else {
                    "Mainline DPS".to_string()
                }
            });
        let sig = hull_info.as_ref().map(|h| h.sig_radius).unwrap_or(110.0);
        let ehp = hull_info.as_ref().map(|h| h.base_ehp).unwrap_or(32000.0);

        let intel = get_cached_pilot_intel(conn, &ev.pilot_name);
        let mut tags: Vec<String> = intel.as_ref().map(|i| i.tags.clone()).unwrap_or_default();
        tags.insert(0, ev.threat_kind.clone());

        let base_role_score = role_weight(&role, scale_mode);
        let combat_boost = match ev.threat_kind.as_str() {
            "JAM" | "SCRAM" | "WEB" => 1.55,
            "DAMP" | "NEUT" | "PAINT" => 1.35,
            _ => 1.15,
        };
        let intel_mult = pilot_intel_multiplier(&tags, scale_mode);
        let ttk_factor = ttk_priority_factor(ehp, friendly_dps, friendly_alpha);

        let hit_pct = if let Some(rf) = &rep_fit {
            let (_, hp) = evaluate_applied_dps(rf, 20000.0, sig, 0.04, 800.0, "balanced");
            hp
        } else {
            85.0
        };

        let score = (base_role_score
            * combat_boost
            * intel_mult
            * ttk_factor
            * (0.45 + 0.55 * (hit_pct / 100.0)))
            .round();
        let reason = format!(
            "LIVE {} • {}{}",
            ev.threat_kind,
            role,
            if friendly_alpha >= ehp * 0.9 && friendly_alpha > 0.0 {
                " • Volleyable"
            } else {
                ""
            }
        );

        candidates.push(RankedTarget {
            rank: 0,
            source: "COMBAT LOG".to_string(),
            display_name: ev.pilot_name.clone(),
            hull_type: if ev.hull_type.is_empty() {
                "Hostile Ship".to_string()
            } else {
                ev.hull_type.clone()
            },
            role,
            distance_label: "On Grid (Live)".to_string(),
            score,
            hit_chance_pct: hit_pct.round(),
            reason,
            tags,
            urgent: ev.severity >= 2,
        });
    }

    // --- 2. Process & Score D-Scan Ships (with Friendly Hull Subtraction) ---
    let mut enemy_dscan_total = 0usize;
    let mut enemy_logi_count = 0usize;
    let mut enemy_ewar_count = 0usize;
    let mut enemy_rep_est_hps = 0.0;

    struct DScanGroup {
        hull_type: String,
        sample_name: String,
        count: usize,
        closest_m: Option<f64>,
        closest_label: String,
        on_grid: bool,
    }
    let mut groups: HashMap<String, DScanGroup> = HashMap::new();

    for entry in dscan_entries {
        let h_low = entry.hull_type.to_lowercase();
        if let Some(rem) = friendly_hull_counts.get_mut(&h_low) {
            if *rem > 0 {
                *rem -= 1;
                continue;
            }
        }

        enemy_dscan_total += 1;
        let hull_info = lookup_sde_hull(conn, &entry.hull_type);
        let role = hull_info
            .as_ref()
            .map(|h| h.default_role.as_str())
            .unwrap_or("Mainline DPS");

        if role == "Logi" {
            enemy_logi_count += 1;
            let ship_cls = hull_info
                .as_ref()
                .map(|h| h.ship_class.as_str())
                .unwrap_or("");
            enemy_rep_est_hps += if ship_cls == "Logistics" {
                750.0
            } else if ship_cls.contains("Frigate") {
                220.0
            } else {
                480.0
            };
        } else if role == "EWAR" || role == "Web/Paint Support" {
            enemy_ewar_count += 1;
        }

        let g = groups.entry(h_low).or_insert_with(|| DScanGroup {
            hull_type: entry.hull_type.clone(),
            sample_name: entry.ship_name.clone(),
            count: 0,
            closest_m: entry.distance_m,
            closest_label: entry.distance_label.clone(),
            on_grid: entry.on_grid,
        });
        g.count += 1;
        if let Some(d_m) = entry.distance_m {
            match g.closest_m {
                Some(prev) if d_m >= prev => {}
                _ => {
                    g.closest_m = Some(d_m);
                    g.closest_label = entry.distance_label.clone();
                    g.on_grid = entry.on_grid;
                    g.sample_name = entry.ship_name.clone();
                }
            }
        }
    }

    let mut primary_range_km_for_ammo: Option<(f64, String)> = None;

    for (_, grp) in groups {
        let hull_info = lookup_sde_hull(conn, &grp.hull_type);
        let role = hull_info
            .as_ref()
            .map(|h| h.default_role.clone())
            .unwrap_or_else(|| "Mainline DPS".to_string());
        let ship_class = hull_info
            .as_ref()
            .map(|h| h.ship_class.clone())
            .unwrap_or_else(|| "Cruiser".to_string());
        let sig = hull_info.as_ref().map(|h| h.sig_radius).unwrap_or(125.0);
        let ehp = hull_info.as_ref().map(|h| h.base_ehp).unwrap_or(38000.0);

        let base_role_score = role_weight(&role, scale_mode);
        let ttk_factor = ttk_priority_factor(ehp, friendly_dps, friendly_alpha);

        let (app_mult, hit_pct) = if let Some(d_m) = grp.closest_m {
            if !grp.on_grid {
                (0.28, 0.0)
            } else if let Some(rf) = &rep_fit {
                let est_ang = if sig <= 45.0 {
                    0.12
                } else if sig <= 150.0 {
                    0.045
                } else {
                    0.014
                };
                let est_spd = if sig <= 45.0 { 1600.0 } else { 800.0 };
                let (_, hp) = evaluate_applied_dps(rf, d_m, sig, est_ang, est_spd, "balanced");
                (0.25 + 0.75 * (hp / 100.0), hp)
            } else {
                (0.85, 85.0)
            }
        } else {
            (0.35, 0.0)
        };

        let brick_penalty = if role == "FC Anchor" && ehp >= 250000.0 && scale_mode == "small_gang"
        {
            0.30
        } else {
            1.0
        };

        let score = (base_role_score * ttk_factor * app_mult * brick_penalty).round();
        let display_name = if grp.count > 1 {
            format!("{}x {}", grp.count, grp.hull_type)
        } else if !grp.sample_name.is_empty()
            && !grp.sample_name.eq_ignore_ascii_case(&grp.hull_type)
        {
            format!("{} ({})", grp.hull_type, grp.sample_name)
        } else {
            grp.hull_type.clone()
        };

        let mut tags = vec![role.clone()];
        tags.push(if grp.on_grid {
            "ON-GRID".to_string()
        } else {
            "OFF-GRID".to_string()
        });

        let app_note = if grp.on_grid && hit_pct > 0.0 {
            format!(" • {:.0}% App", hit_pct)
        } else if !grp.on_grid {
            " • Pre-Fight".to_string()
        } else {
            String::new()
        };
        let break_note = if friendly_alpha > 0.0 && friendly_alpha >= ehp * 0.85 {
            " • Volley"
        } else if friendly_dps > 0.0
            && enemy_rep_est_hps > 0.0
            && friendly_dps > enemy_rep_est_hps * 1.15
        {
            " • Breakable"
        } else {
            ""
        };

        candidates.push(RankedTarget {
            rank: 0,
            source: "D-SCAN".to_string(),
            display_name,
            hull_type: grp.hull_type.clone(),
            role,
            distance_label: if grp.closest_label.is_empty() || grp.closest_label == "-" {
                "Off-Grid".to_string()
            } else {
                grp.closest_label.clone()
            },
            score,
            hit_chance_pct: hit_pct.round(),
            reason: format!("{}{}{}", ship_class, app_note, break_note),
            tags,
            urgent: false,
        });
    }

    candidates.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    for (i, c) in candidates.iter_mut().enumerate() {
        c.rank = i + 1;
    }

    if let Some(top) = candidates.first() {
        let range_km = extract_km_from_label(&top.distance_label).unwrap_or(20.0);
        let size_profile = if let Some(h) = lookup_sde_hull(conn, &top.hull_type) {
            if h.sig_radius <= 65.0 {
                "frigate".to_string()
            } else if h.sig_radius >= 230.0 {
                "bc_bs".to_string()
            } else {
                "cruiser".to_string()
            }
        } else {
            "cruiser".to_string()
        };
        primary_range_km_for_ammo = Some((range_km, size_profile));
    }

    let (live_optimum_ammo, live_optimum_reason) =
        if let (Some(d_id), Some((r_km, sz))) = (doctrine_id, primary_range_km_for_ammo) {
            if let Ok(recs) = recommend_doctrine_ammo(conn, d_id, r_km, &sz, "balanced") {
                if let Some(best) = recs.first() {
                    (
                        Some(best.ammo_name.clone()),
                        Some(format!("@{:.0}km ({} • {})", r_km, sz, best.reason)),
                    )
                } else {
                    (None, None)
                }
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };

    let dscan_summary = if enemy_dscan_total == 0 {
        "No hostile D-Scan pasted yet".to_string()
    } else {
        let break_verdict = if enemy_rep_est_hps <= 0.0 {
            "No Logi Detected"
        } else if friendly_dps <= 0.0 {
            "Set Fleet Counts / Log In ESI"
        } else if friendly_dps >= enemy_rep_est_hps * 1.25 {
            "DPS Breaks Logi"
        } else if friendly_alpha >= 28000.0 {
            "Alpha / Switch Targets"
        } else {
            "Haze EWAR / Split Reps"
        };
        format!(
            "Hostiles: {} ({} Logi • {} EWAR) | {}",
            enemy_dscan_total, enemy_logi_count, enemy_ewar_count, break_verdict
        )
    };

    candidates.truncate(6);

    TacticalSnapshot {
        scale_mode: scale_mode.to_string(),
        filter_mode: filter_mode.to_string(),
        fleet_math_source,
        friendly_ship_count,
        friendly_dps,
        friendly_alpha,
        friendly_rep_hps,
        dscan_summary,
        dscan_enemy_count: enemy_dscan_total,
        dscan_logi_count: enemy_logi_count,
        dscan_ewar_count: enemy_ewar_count,
        enemy_rep_est_hps: enemy_rep_est_hps.round(),
        active_alert,
        ranked_targets: candidates,
        live_optimum_ammo,
        live_optimum_reason,
    }
}

fn role_weight(role: &str, scale_mode: &str) -> f64 {
    if scale_mode == "large_fleet" {
        match role {
            "Logi" => 100.0,
            "FC Anchor" => 95.0,
            "Command / Links" => 88.0,
            "EWAR" => 84.0,
            "Web/Paint Support" => 82.0,
            "Tackle" => 70.0,
            _ => 62.0,
        }
    } else {
        match role {
            "EWAR" => 100.0,
            "Web/Paint Support" => 96.0,
            "Tackle" => 92.0,
            "Logi" => 86.0,
            "Command / Links" => 76.0,
            "Mainline DPS" => 72.0,
            "FC Anchor" => 55.0,
            _ => 65.0,
        }
    }
}

fn pilot_intel_multiplier(tags: &[String], scale_mode: &str) -> f64 {
    let mut mult = 1.0;
    for t in tags {
        match t.as_str() {
            "FC" => mult *= if scale_mode == "large_fleet" { 1.35 } else { 1.20 },
            "LOGI" => mult *= 1.15,
            "DANGER" => mult *= 1.18,
            "BLING" => mult *= if scale_mode == "small_gang" { 1.20 } else { 1.08 },
            "BAIT" => mult *= if scale_mode == "small_gang" { 0.45 } else { 0.70 },
            _ => {}
        }
    }
    mult
}

fn ttk_priority_factor(ehp: f64, friendly_dps: f64, friendly_alpha: f64) -> f64 {
    if ehp <= 12000.0 {
        1.25
    } else if friendly_alpha > 0.0 && friendly_alpha >= ehp * 0.85 {
        1.30
    } else if friendly_dps > 0.0 && (ehp / friendly_dps) <= 12.0 {
        1.15
    } else if ehp >= 180000.0 {
        0.78
    } else {
        1.0
    }
}

fn extract_km_from_label(label: &str) -> Option<f64> {
    let low = label.trim().to_lowercase().replace(',', "");
    if let Some(km) = low.strip_suffix(" km") {
        km.trim().parse::<f64>().ok()
    } else if let Some(m) = low.strip_suffix(" m") {
        m.trim().parse::<f64>().ok().map(|v| (v / 1000.0).max(1.0))
    } else {
        None
    }
}
