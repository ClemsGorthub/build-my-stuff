use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedFit {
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
    pub module_count: i64,
    pub eft_raw: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AmmoProfile {
    pub opt_mult: f64,
    pub fall_mult: f64,
    pub trk_mult: f64,
    pub dps_mult: f64,
    pub ex_rad_mult: f64,
    pub ex_vel_mult: f64,
    pub damage_type: String, // "EM", "Thermal", "Kinetic", "Explosive", "Kin/Therm", "EM/Therm", "Therm/Exp", "Exp/Kin"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AmmoRecommendation {
    pub ammo_name: String,
    pub applied_dps: f64,
    pub hit_chance_pct: f64,
    pub damage_type: String,
    pub effective_range_m: f64,
    pub reason: String,
}

#[derive(Debug)]
struct HullBaseline {
    ship_class: String,
    default_role: String,
    base_ehp: f64,
    base_dps: f64,
    optimal_m: f64,
    falloff_m: f64,
    tracking: f64,
}

fn lookup_hull(conn: &Connection, hull_name: &str) -> HullBaseline {
    let res = conn.query_row(
        "SELECT ship_class, default_role, base_ehp, base_dps, optimal_m, falloff_m, tracking
         FROM sde_hulls WHERE lower(hull_name) = lower(?1)",
        params![hull_name],
        |row| {
            Ok(HullBaseline {
                ship_class: row.get(0)?,
                default_role: row.get(1)?,
                base_ehp: row.get(2)?,
                base_dps: row.get(3)?,
                optimal_m: row.get(4)?,
                falloff_m: row.get(5)?,
                tracking: row.get(6)?,
            })
        },
    );

    match res {
        Ok(h) => h,
        Err(_) => HullBaseline {
            ship_class: "Unknown".to_string(),
            default_role: "Mainline DPS".to_string(),
            base_ehp: 35000.0,
            base_dps: 350.0,
            optimal_m: 15000.0,
            falloff_m: 10000.0,
            tracking: 0.08,
        },
    }
}

/// Parses an EFT fit block, optionally overriding the active loaded ammo to recalculate combat stats.
pub fn parse_eft_block_with_ammo(
    conn: &Connection,
    raw: &str,
    ammo_override: Option<&str>,
) -> Result<ParsedFit, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Clipboard or text box is empty.".to_string());
    }

    let mut lines = trimmed.lines();
    let header = lines
        .next()
        .map(|l| l.trim())
        .ok_or_else(|| "Missing EFT header line.".to_string())?;

    if !header.starts_with('[') || !header.ends_with(']') {
        return Err(
            "Not a valid EFT fit. First line must look like: [Hull Name, Fit Name]".to_string(),
        );
    }

    let inner = &header[1..header.len() - 1];
    let (hull_raw, fit_raw) = inner
        .split_once(',')
        .ok_or_else(|| "Header must separate Hull and Fit Name with a comma.".to_string())?;

    let hull_name = hull_raw.trim().to_string();
    let fit_name = fit_raw.trim().to_string();
    if hull_name.is_empty() {
        return Err("Hull name cannot be empty.".to_string());
    }
    let fit_name = if fit_name.is_empty() {
        format!("{} Fit", hull_name)
    } else {
        fit_name
    };

    let baseline = lookup_hull(conn, &hull_name);

    let mut module_count: i64 = 0;
    let mut weapon_count: f64 = 0.0;
    let mut dmg_mod_count: f64 = 0.0;
    let mut tracking_mod_count: f64 = 0.0;
    let mut guidance_mod_count: f64 = 0.0;
    let mut rep_mod_count: f64 = 0.0;
    let mut rep_size_factor: f64 = 1.0;
    let mut web_count: f64 = 0.0;
    let mut paint_count: f64 = 0.0;
    let mut ewar_count: f64 = 0.0;
    let mut tackle_count: f64 = 0.0;
    let mut command_burst_count: f64 = 0.0;
    let mut tank_mod_count: f64 = 0.0;

    let mut detected_weapon = String::new();
    let mut weapon_size = "Medium".to_string();
    let mut loaded_ammo = String::new();
    let mut cargo_items: Vec<String> = Vec::new();
    let mut inline_charges: Vec<String> = Vec::new();

    for raw_line in lines {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('[') {
            continue;
        }
        let line = line.strip_suffix("/offline").unwrap_or(line).trim();

        // Capture cargo / drone quantity lines (e.g., "Barrage M x2000", "Hail M x1500")
        if let Some(item_name) = extract_quantity_item(line) {
            cargo_items.push(item_name.to_string());
            continue;
        }

        let (mod_name, charge_opt) = match line.split_once(',') {
            Some((m, c)) => (m.trim(), Some(c.trim())),
            None => (line, None),
        };
        let m_low = mod_name.to_lowercase();
        module_count += 1;

        if m_low.contains("remote shield booster") || m_low.contains("remote armor repairer") {
            rep_mod_count += 1.0;
            if m_low.contains("large") {
                rep_size_factor = 1.8;
            } else if m_low.contains("small") {
                rep_size_factor = 0.45;
            }
            continue;
        }

        if m_low.contains("command burst") {
            command_burst_count += 1.0;
            continue;
        }

        if m_low.contains("stasis webifier") || m_low.contains("stasis grappler") {
            web_count += 1.0;
        } else if m_low.contains("target painter") {
            paint_count += 1.0;
        } else if m_low.contains("ecm")
            || m_low.contains("sensor dampener")
            || m_low.contains("tracking disruptor")
            || m_low.contains("guidance disruptor")
            || m_low.contains("energy neutralizer")
        {
            ewar_count += 1.0;
        } else if m_low.contains("warp disruptor")
            || m_low.contains("warp scrambler")
            || m_low.contains("interdiction sphere")
            || m_low.contains("warp disruption field")
        {
            tackle_count += 1.0;
        }

        if m_low.contains("gyrostabilizer")
            || m_low.contains("magnetic field stabilizer")
            || m_low.contains("heat sink")
            || m_low.contains("ballistic control")
            || m_low.contains("entropic radiation sink")
            || m_low.contains("drone damage amplifier")
        {
            dmg_mod_count += 1.0;
        } else if m_low.contains("tracking computer")
            || m_low.contains("tracking enhancer")
            || m_low.contains("rigor")
        {
            tracking_mod_count += 1.0;
        } else if m_low.contains("missile guidance") {
            guidance_mod_count += 1.0;
        } else if m_low.contains("shield extender")
            || m_low.contains("armor plate")
            || m_low.contains("rolled tungsten")
            || m_low.contains("damage control")
            || m_low.contains("multispectrum")
            || m_low.contains("energized adaptive")
            || m_low.contains("trimark")
            || m_low.contains("core defense field extender")
        {
            tank_mod_count += 1.0;
        }

        if let Some((w_type, w_size)) = classify_weapon(&m_low) {
            weapon_count += 1.0;
            if detected_weapon.is_empty() {
                detected_weapon = w_type.to_string();
                weapon_size = w_size.to_string();
            }
            if let Some(c) = charge_opt {
                if !c.is_empty() {
                    if loaded_ammo.is_empty() {
                        loaded_ammo = c.to_string();
                    }
                    if !inline_charges.iter().any(|x| x.eq_ignore_ascii_case(c)) {
                        inline_charges.push(c.to_string());
                    }
                }
            }
        }
    }

    // Build deduplicated list of compatible ammo from loaded weapons + cargo hold
    let mut available_ammo: Vec<String> = Vec::new();
    for c in inline_charges {
        if !available_ammo.iter().any(|x| x.eq_ignore_ascii_case(&c)) {
            available_ammo.push(c);
        }
    }
    if !detected_weapon.is_empty() {
        for item in cargo_items {
            if is_compatible_ammo(&item, &detected_weapon, &weapon_size)
                && !available_ammo.iter().any(|x| x.eq_ignore_ascii_case(&item))
            {
                available_ammo.push(item);
            }
        }
    }

    // Choose effective ammo (override if provided and compatible or non-empty)
    let effective_ammo = match ammo_override {
        Some(ov) if !ov.trim().is_empty() => ov.trim().to_string(),
        _ => {
            if !loaded_ammo.is_empty() {
                loaded_ammo.clone()
            } else if let Some(first) = available_ammo.first() {
                first.clone()
            } else {
                "Standard".to_string()
            }
        }
    };

    // Determine effective Role
    let role = if rep_mod_count >= 2.0 {
        "Logi".to_string()
    } else if baseline.default_role == "FC Anchor" {
        "FC Anchor".to_string()
    } else if ewar_count >= 2.0 {
        "EWAR".to_string()
    } else if (web_count + paint_count) >= 2.0
        && (baseline.default_role == "Web/Paint Support" || weapon_count <= 4.0)
    {
        "Web/Paint Support".to_string()
    } else if command_burst_count >= 1.0
        && (baseline.ship_class.contains("Command") || baseline.default_role == "Command / Links")
    {
        "Command / Links".to_string()
    } else if baseline.default_role == "Tackle" || (tackle_count >= 2.0 && weapon_count <= 4.0) {
        "Tackle".to_string()
    } else {
        baseline.default_role.clone()
    };

    // Baseline weapon application & damage estimates
    let (mut optimal_m, mut falloff_m, mut tracking, mut ex_vel, mut ex_rad, cycle_s) =
        weapon_defaults(&detected_weapon, &weapon_size, &baseline);

    let ammo_prof = ammo_profile(&effective_ammo);
    optimal_m *= ammo_prof.opt_mult;
    falloff_m *= ammo_prof.fall_mult;
    tracking *= ammo_prof.trk_mult;
    if ex_rad > 0.0 {
        ex_rad *= ammo_prof.ex_rad_mult;
        ex_vel *= ammo_prof.ex_vel_mult;
    }

    if tracking_mod_count > 0.0 {
        let bonus = 1.0 + 0.14 * tracking_mod_count.min(3.0) * 0.85;
        optimal_m *= 1.0 + 0.07 * tracking_mod_count.min(3.0);
        tracking *= bonus;
    }
    if guidance_mod_count > 0.0 {
        let bonus = 1.0 + 0.15 * guidance_mod_count.min(3.0) * 0.85;
        optimal_m *= 1.0 + 0.10 * guidance_mod_count.min(3.0);
        ex_vel *= bonus;
        ex_rad /= bonus;
    }

    let dmg_mult = 1.0 + 0.16 * dmg_mod_count.min(4.0) * 0.82;
    let dps = if role == "Logi" {
        baseline.base_dps
    } else if weapon_count > 0.0 {
        (baseline.base_dps * dmg_mult * ammo_prof.dps_mult).round()
    } else {
        baseline.base_dps.round()
    };
    let alpha = (dps * cycle_s).round();

    let rep_hps = if rep_mod_count > 0.0 {
        let logi_hull_bonus = if baseline.default_role == "Logi" { 1.35 } else { 1.0 };
        (rep_mod_count * 125.0 * rep_size_factor * logi_hull_bonus).round()
    } else {
        0.0
    };

    let web_range_m = if web_count > 0.0 {
        match hull_name.to_lowercase().as_str() {
            "huginn" | "rapier" => 48000.0,
            "hyena" => 36000.0,
            "loki" | "ashimmu" | "daredevil" | "vigilant" => 24000.0,
            _ => 12000.0,
        }
    } else {
        0.0
    };

    let paint_range_m = if paint_count > 0.0 {
        match hull_name.to_lowercase().as_str() {
            "huginn" | "rapier" | "hyena" | "bellicose" | "vigil" | "golem" => 55000.0,
            _ => 32000.0,
        }
    } else {
        0.0
    };

    let tank_scale = 0.78 + (tank_mod_count.min(6.0) * 0.10);
    let ehp_est = (baseline.base_ehp * tank_scale).round();

    let weapon_type = if detected_weapon.is_empty() {
        if role == "Logi" {
            "Remote Reps".to_string()
        } else {
            "Drones / Utility".to_string()
        }
    } else {
        format!("{} {}", weapon_size, detected_weapon)
    };

    Ok(ParsedFit {
        hull_name,
        fit_name,
        ship_class: baseline.ship_class,
        role,
        weapon_type,
        loaded_ammo: effective_ammo,
        available_ammo,
        dps,
        alpha,
        optimal_m: optimal_m.round(),
        falloff_m: falloff_m.round(),
        tracking: (tracking * 1000.0).round() / 1000.0,
        explosion_vel: ex_vel.round(),
        explosion_rad: ex_rad.round(),
        rep_hps,
        web_range_m,
        paint_range_m,
        ehp_est,
        module_count,
        eft_raw: trimmed.to_string(),
    })
}

pub fn parse_eft_block(conn: &Connection, raw: &str) -> Result<ParsedFit, String> {
    parse_eft_block_with_ammo(conn, raw, None)
}

/// Evaluates effective applied DPS of a single fit with a given ammo against a target scenario.
pub fn evaluate_applied_dps(
    fit: &ParsedFit,
    target_range_m: f64,
    target_sig_m: f64,
    target_ang_vel: f64,
    target_speed_ms: f64,
    enemy_tank: &str, // "balanced", "shield", "armor"
) -> (f64, f64) {
    let prof = ammo_profile(&fit.loaded_ammo);
    let resist_mult = tank_resist_multiplier(&prof.damage_type, enemy_tank);

    // Missile application path
    if fit.explosion_rad > 0.0 {
        if target_range_m > fit.optimal_m {
            return (0.0, 0.0);
        }
        let sig_ratio = (target_sig_m / fit.explosion_rad).min(1.0);
        let speed_ratio = if target_speed_ms > 1.0 {
            ((fit.explosion_vel / target_speed_ms) * (target_sig_m / fit.explosion_rad))
                .powf(0.65)
                .min(1.0)
        } else {
            1.0
        };
        let app = sig_ratio.min(speed_ratio).clamp(0.05, 1.0);
        return ((fit.dps * app * resist_mult), app * 100.0);
    }

    // Turret hit chance formula: 0.5 ^ (tracking_term^2 + range_term^2)
    let tracking_term = if fit.tracking > 0.0 && target_sig_m > 0.0 {
        (target_ang_vel * 40000.0) / (fit.tracking * target_sig_m)
    } else {
        0.0
    };

    let range_term = if target_range_m <= fit.optimal_m {
        0.0
    } else if fit.falloff_m > 1.0 {
        (target_range_m - fit.optimal_m) / fit.falloff_m
    } else {
        5.0 // Hard dropoff if zero falloff
    };

    let hit_chance = 0.5_f64.powf(tracking_term.powi(2) + range_term.powi(2));
    // EVE average damage multiplier scales ~1:1 with hit chance (including wrecking/glancing average)
    let avg_dmg_factor = if hit_chance < 0.01 {
        0.0
    } else {
        (hit_chance * 0.98 + 0.02 * hit_chance.min(0.01) * 3.0).clamp(0.0, 1.0)
    };
    let applied = fit.dps * avg_dmg_factor * resist_mult;
    (applied, hit_chance * 100.0)
}

pub fn tank_resist_multiplier(damage_type: &str, enemy_tank: &str) -> f64 {
    match (enemy_tank.to_lowercase().as_str(), damage_type) {
        // Shield tanks naturally have lowest EM resist, then Thermal
        ("shield", "EM") => 1.18,
        ("shield", "EM/Therm") => 1.12,
        ("shield", "Thermal") => 1.06,
        ("shield", "Kin/Therm") => 1.00,
        ("shield", "Kinetic") => 0.94,
        ("shield", "Therm/Exp") => 0.96,
        ("shield", "Exp/Kin") => 0.90,
        ("shield", "Explosive") => 0.86,
        // Armor tanks naturally have lowest Explosive resist, then Kinetic
        ("armor", "Explosive") => 1.18,
        ("armor", "Exp/Kin") => 1.13,
        ("armor", "Kinetic") => 1.07,
        ("armor", "Therm/Exp") => 1.05,
        ("armor", "Kin/Therm") => 1.02,
        ("armor", "Thermal") => 0.98,
        ("armor", "EM/Therm") => 0.90,
        ("armor", "EM") => 0.85,
        _ => 1.0,
    }
}

fn extract_quantity_item(line: &str) -> Option<&str> {
    if let Some((head, tail)) = line.rsplit_once(" x") {
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
            return Some(head.trim());
        }
    }
    None
}

pub fn is_compatible_ammo(item_name: &str, weapon_type: &str, weapon_size: &str) -> bool {
    let a = item_name.to_lowercase();
    // Filter out obvious non-weapon cargo items (drones, scripts, cap boosters, paste, probes, implants)
    if a.contains("script")
        || a.contains("cap booster")
        || a.contains("nanite")
        || a.contains("probe")
        || a.contains("charge") && a.contains("burst")
        || a.contains("strontium")
        || a.contains("ozone")
        || a.contains("isotope")
        || a.contains("warrior")
        || a.contains("hobgoblin")
        || a.contains("hornet")
        || a.contains("acolyte")
        || a.contains("valkyrie")
        || a.contains("hammerhead")
        || a.contains("vespa")
        || a.contains("infiltrator")
        || a.contains("berserker")
        || a.contains("ogre")
        || a.contains("wasp")
        || a.contains("praetor")
        || a.contains("booster")
        || a.contains("filament")
        || a.contains("mobile ")
    {
        return false;
    }

    // Check size suffix for turret charges (" s", " m", " l")
    let size_suffix_ok = |s: &str| -> bool {
        match weapon_size {
            "Small" => s.ends_with(" s") || !s.ends_with(" m") && !s.ends_with(" l") && !s.ends_with(" xl"),
            "Medium" => s.ends_with(" m") || !s.ends_with(" s") && !s.ends_with(" l") && !s.ends_with(" xl"),
            "Large" => s.ends_with(" l") || !s.ends_with(" s") && !s.ends_with(" m") && !s.ends_with(" xl"),
            _ => true,
        }
    };

    match weapon_type {
        "Autocannons" => {
            size_suffix_ok(&a)
                && (a.contains("emp ")
                    || a.contains("phased plasma")
                    || a.contains("fusion ")
                    || a.contains("titanium sabot")
                    || a.contains("depleted uranium")
                    || a.contains("nuclear ")
                    || a.contains("proton ")
                    || a.contains("carbonized lead")
                    || a.contains("hail ")
                    || a.contains("barrage "))
        }
        "Artillery" => {
            size_suffix_ok(&a)
                && (a.contains("emp ")
                    || a.contains("phased plasma")
                    || a.contains("fusion ")
                    || a.contains("titanium sabot")
                    || a.contains("depleted uranium")
                    || a.contains("nuclear ")
                    || a.contains("proton ")
                    || a.contains("carbonized lead")
                    || a.contains("quake ")
                    || a.contains("tremor "))
        }
        "Blasters" => {
            size_suffix_ok(&a)
                && (a.contains("antimatter")
                    || a.contains("plutonium")
                    || a.contains("uranium") && !a.contains("depleted")
                    || a.contains("thorium")
                    || a.contains("lead charge")
                    || a.contains("iridium")
                    || a.contains("tungsten")
                    || a.contains("iron charge")
                    || a.contains("void ")
                    || a.contains("null "))
        }
        "Railguns" => {
            size_suffix_ok(&a)
                && (a.contains("antimatter")
                    || a.contains("plutonium")
                    || a.contains("uranium") && !a.contains("depleted")
                    || a.contains("thorium")
                    || a.contains("lead charge")
                    || a.contains("iridium")
                    || a.contains("tungsten")
                    || a.contains("iron charge")
                    || a.contains("javelin ")
                    || a.contains("spike "))
        }
        "Pulse Lasers" => {
            size_suffix_ok(&a)
                && (a.contains("multifrequency")
                    || a.contains("gamma ")
                    || a.contains("xray ")
                    || a.contains("ultraviolet")
                    || a.contains("standard ")
                    || a.contains("infrared")
                    || a.contains("microwave")
                    || a.contains("radio ")
                    || a.contains("conflagration")
                    || a.contains("scorch "))
        }
        "Beam Lasers" => {
            size_suffix_ok(&a)
                && (a.contains("multifrequency")
                    || a.contains("gamma ")
                    || a.contains("xray ")
                    || a.contains("ultraviolet")
                    || a.contains("standard ")
                    || a.contains("infrared")
                    || a.contains("microwave")
                    || a.contains("radio ")
                    || a.contains("gleam ")
                    || a.contains("aurora "))
        }
        "Disintegrators" => {
            size_suffix_ok(&a)
                && (a.contains("occult")
                    || a.contains("tetryon")
                    || a.contains("baryon")
                    || a.contains("meson")
                    || a.contains("mystic"))
        }
        "Rockets" => a.contains("rocket"),
        "Light Missiles" | "Rapid Light Missiles" => a.contains("light missile"),
        "Heavy Assault Missiles" => a.contains("heavy assault missile"),
        "Heavy Missiles" | "Rapid Heavy Missiles" => {
            a.contains("heavy missile") && !a.contains("assault")
        }
        "Cruise Missiles" => a.contains("cruise missile"),
        "Torpedoes" => a.contains("torpedo"),
        _ => false,
    }
}

fn classify_weapon(m: &str) -> Option<(&'static str, &'static str)> {
    if m.contains("autocannon") {
        let sz = if m.contains("800mm") || m.contains("650mm") || m.contains("dual 425") {
            "Large"
        } else if m.contains("425mm") || m.contains("220mm") || m.contains("dual 180") {
            "Medium"
        } else {
            "Small"
        };
        return Some(("Autocannons", sz));
    }
    if m.contains("artillery") || m.contains("howitzer") {
        let sz = if m.contains("1400mm") || m.contains("1200mm") {
            "Large"
        } else if m.contains("720mm") || m.contains("650mm") {
            "Medium"
        } else {
            "Small"
        };
        return Some(("Artillery", sz));
    }
    if m.contains("blaster") {
        let sz = if m.contains("neutron blaster cannon")
            || m.contains("ion blaster cannon")
            || m.contains("electron blaster cannon")
        {
            "Large"
        } else if m.contains("heavy ") {
            "Medium"
        } else {
            "Small"
        };
        return Some(("Blasters", sz));
    }
    if m.contains("railgun") {
        let sz = if m.contains("425mm") || m.contains("350mm") || m.contains("dual 250") {
            "Large"
        } else if m.contains("250mm") || m.contains("200mm") || m.contains("dual 150") {
            "Medium"
        } else {
            "Small"
        };
        return Some(("Railguns", sz));
    }
    if m.contains("pulse laser") {
        let sz = if m.contains("mega pulse") || m.contains("dual heavy pulse") {
            "Large"
        } else if m.contains("heavy pulse") || m.contains("focused medium") {
            "Medium"
        } else {
            "Small"
        };
        return Some(("Pulse Lasers", sz));
    }
    if m.contains("beam laser") {
        let sz = if m.contains("tachyon") || m.contains("mega beam") || m.contains("dual heavy beam")
        {
            "Large"
        } else if m.contains("heavy beam") || m.contains("focused medium") || m.contains("quad light")
        {
            "Medium"
        } else {
            "Small"
        };
        return Some(("Beam Lasers", sz));
    }
    if m.contains("disintegrator") {
        let sz = if m.contains("supratidal") {
            "Large"
        } else if m.contains("heavy") {
            "Medium"
        } else {
            "Small"
        };
        return Some(("Disintegrators", sz));
    }
    if m.contains("rocket launcher") {
        return Some(("Rockets", "Small"));
    }
    if m.contains("light missile launcher") {
        return Some(("Light Missiles", "Small"));
    }
    if m.contains("rapid light missile") {
        return Some(("Rapid Light Missiles", "Medium"));
    }
    if m.contains("heavy assault missile") {
        return Some(("Heavy Assault Missiles", "Medium"));
    }
    if m.contains("heavy missile launcher") {
        return Some(("Heavy Missiles", "Medium"));
    }
    if m.contains("rapid heavy missile") {
        return Some(("Rapid Heavy Missiles", "Large"));
    }
    if m.contains("cruise missile") {
        return Some(("Cruise Missiles", "Large"));
    }
    if m.contains("torpedo launcher") {
        return Some(("Torpedoes", "Large"));
    }
    None
}

fn weapon_defaults(
    w_type: &str,
    w_size: &str,
    baseline: &HullBaseline,
) -> (f64, f64, f64, f64, f64, f64) {
    match (w_type, w_size) {
        ("Autocannons", "Small") => (2500.0, 10500.0, 0.28, 0.0, 0.0, 2.5),
        ("Autocannons", "Medium") => (5000.0, 22000.0, 0.085, 0.0, 0.0, 3.2),
        ("Autocannons", "Large") => (12000.0, 42000.0, 0.025, 0.0, 0.0, 4.5),

        ("Artillery", "Small") => (14000.0, 14000.0, 0.12, 0.0, 0.0, 6.5),
        ("Artillery", "Medium") => (32000.0, 26000.0, 0.032, 0.0, 0.0, 8.5),
        ("Artillery", "Large") => (62000.0, 48000.0, 0.011, 0.0, 0.0, 12.0),

        ("Blasters", "Small") => (2500.0, 4500.0, 0.34, 0.0, 0.0, 2.2),
        ("Blasters", "Medium") => (5500.0, 9000.0, 0.10, 0.0, 0.0, 3.0),
        ("Blasters", "Large") => (12000.0, 18000.0, 0.032, 0.0, 0.0, 4.2),

        ("Railguns", "Small") => (22000.0, 8000.0, 0.14, 0.0, 0.0, 3.5),
        ("Railguns", "Medium") => (48000.0, 18000.0, 0.036, 0.0, 0.0, 4.8),
        ("Railguns", "Large") => (95000.0, 35000.0, 0.012, 0.0, 0.0, 6.8),

        ("Pulse Lasers", "Small") => (12000.0, 4500.0, 0.22, 0.0, 0.0, 2.5),
        ("Pulse Lasers", "Medium") => (26000.0, 10000.0, 0.068, 0.0, 0.0, 3.4),
        ("Pulse Lasers", "Large") => (46000.0, 18000.0, 0.022, 0.0, 0.0, 4.8),

        ("Beam Lasers", "Small") => (24000.0, 6000.0, 0.13, 0.0, 0.0, 3.8),
        ("Beam Lasers", "Medium") => (46000.0, 14000.0, 0.038, 0.0, 0.0, 5.2),
        ("Beam Lasers", "Large") => (88000.0, 24000.0, 0.013, 0.0, 0.0, 7.2),

        ("Disintegrators", "Small") => (22000.0, 4000.0, 0.18, 0.0, 0.0, 3.0),
        ("Disintegrators", "Medium") => (30000.0, 6000.0, 0.07, 0.0, 0.0, 3.6),
        ("Disintegrators", "Large") => (48000.0, 10000.0, 0.026, 0.0, 0.0, 4.5),

        ("Rockets", _) => (12000.0, 0.0, 0.0, 210.0, 20.0, 2.5),
        ("Light Missiles", _) | ("Rapid Light Missiles", _) => (42000.0, 0.0, 0.0, 175.0, 40.0, 3.2),
        ("Heavy Assault Missiles", _) => (24000.0, 0.0, 0.0, 115.0, 125.0, 3.8),
        ("Heavy Missiles", _) | ("Rapid Heavy Missiles", _) => (62000.0, 0.0, 0.0, 88.0, 140.0, 5.0),
        ("Cruise Missiles", _) => (120000.0, 0.0, 0.0, 62.0, 330.0, 8.0),
        ("Torpedoes", _) => (36000.0, 0.0, 0.0, 72.0, 450.0, 6.5),

        _ => (
            baseline.optimal_m,
            baseline.falloff_m,
            baseline.tracking,
            0.0,
            0.0,
            3.5,
        ),
    }
}

pub fn ammo_profile(ammo: &str) -> AmmoProfile {
    let a = ammo.to_lowercase();
    let is_faction = a.contains("republic fleet")
        || a.contains("caldari navy")
        || a.contains("imperial navy")
        || a.contains("federation navy")
        || a.contains("amarr navy")
        || a.contains("arch angel")
        || a.contains("domination")
        || a.contains("dread guristas")
        || a.contains("guristas")
        || a.contains("shadow")
        || a.contains("true sansha")
        || a.contains("sanshas")
        || a.contains("dark blood")
        || a.contains("blood ")
        || a.contains("faction");
    let faction_dps = if is_faction { 1.15 } else { 1.0 };

    // Missiles
    if a.contains("missile") || a.contains("rocket") || a.contains("torpedo") {
        let dmg_type = if a.contains("mjolnir") {
            "EM"
        } else if a.contains("inferno") {
            "Thermal"
        } else if a.contains("scourge") {
            "Kinetic"
        } else if a.contains("nova") {
            "Explosive"
        } else {
            "Kinetic"
        };

        if a.contains("fury") || a.contains("rage") {
            return AmmoProfile {
                opt_mult: 0.80,
                fall_mult: 1.0,
                trk_mult: 1.0,
                dps_mult: 1.32,
                ex_rad_mult: 1.45,
                ex_vel_mult: 0.80,
                damage_type: dmg_type.to_string(),
            };
        } else if a.contains("precision") {
            return AmmoProfile {
                opt_mult: 0.75,
                fall_mult: 1.0,
                trk_mult: 1.0,
                dps_mult: 1.00,
                ex_rad_mult: 0.70,
                ex_vel_mult: 1.25,
                damage_type: dmg_type.to_string(),
            };
        } else if a.contains("javelin") {
            return AmmoProfile {
                opt_mult: 1.50,
                fall_mult: 1.0,
                trk_mult: 1.0,
                dps_mult: 0.90,
                ex_rad_mult: 1.0,
                ex_vel_mult: 1.0,
                damage_type: dmg_type.to_string(),
            };
        } else {
            return AmmoProfile {
                opt_mult: 1.0,
                fall_mult: 1.0,
                trk_mult: 1.0,
                dps_mult: faction_dps,
                ex_rad_mult: if is_faction { 0.92 } else { 1.0 },
                ex_vel_mult: if is_faction { 1.05 } else { 1.0 },
                damage_type: dmg_type.to_string(),
            };
        }
    }

    // Projectile T2
    if a.contains("barrage") {
        return AmmoProfile { opt_mult: 1.0, fall_mult: 1.50, trk_mult: 0.75, dps_mult: 1.05, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Exp/Kin".to_string() };
    }
    if a.contains("hail") {
        return AmmoProfile { opt_mult: 0.50, fall_mult: 0.75, trk_mult: 0.70, dps_mult: 1.42, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Exp/Kin".to_string() };
    }
    if a.contains("quake") {
        return AmmoProfile { opt_mult: 0.50, fall_mult: 0.75, trk_mult: 0.75, dps_mult: 1.38, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Exp/Kin".to_string() };
    }
    if a.contains("tremor") {
        return AmmoProfile { opt_mult: 1.80, fall_mult: 1.0, trk_mult: 0.75, dps_mult: 0.88, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Exp/Kin".to_string() };
    }

    // Projectile T1/Faction
    if a.contains("emp") {
        return AmmoProfile { opt_mult: 0.50, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 1.18 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "EM".to_string() };
    }
    if a.contains("phased plasma") {
        return AmmoProfile { opt_mult: 0.50, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 1.18 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Thermal".to_string() };
    }
    if a.contains("fusion") {
        return AmmoProfile { opt_mult: 0.50, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 1.18 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Explosive".to_string() };
    }
    if a.contains("depleted uranium") {
        return AmmoProfile { opt_mult: 1.0, fall_mult: 1.0, trk_mult: 1.20, dps_mult: 0.92 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Therm/Exp".to_string() };
    }
    if a.contains("titanium sabot") {
        return AmmoProfile { opt_mult: 1.0, fall_mult: 1.0, trk_mult: 1.20, dps_mult: 0.88 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Kinetic".to_string() };
    }
    if a.contains("nuclear") {
        return AmmoProfile { opt_mult: 1.60, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 0.65 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Explosive".to_string() };
    }
    if a.contains("proton") {
        return AmmoProfile { opt_mult: 1.60, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 0.65 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "EM".to_string() };
    }
    if a.contains("carbonized lead") {
        return AmmoProfile { opt_mult: 1.60, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 0.65 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Kinetic".to_string() };
    }

    // Hybrid T2 & T1/Faction
    if a.contains("void") {
        return AmmoProfile { opt_mult: 0.75, fall_mult: 0.75, trk_mult: 0.75, dps_mult: 1.42, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Kin/Therm".to_string() };
    }
    if a.contains("null") {
        return AmmoProfile { opt_mult: 1.40, fall_mult: 1.40, trk_mult: 0.75, dps_mult: 1.02, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Kin/Therm".to_string() };
    }
    if a.contains("javelin") {
        return AmmoProfile { opt_mult: 0.50, fall_mult: 1.0, trk_mult: 1.25, dps_mult: 1.30, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Kin/Therm".to_string() };
    }
    if a.contains("spike") {
        return AmmoProfile { opt_mult: 1.80, fall_mult: 1.0, trk_mult: 0.75, dps_mult: 0.88, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Kin/Therm".to_string() };
    }
    if a.contains("antimatter") {
        return AmmoProfile { opt_mult: 0.50, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 1.20 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Kin/Therm".to_string() };
    }
    if a.contains("plutonium") {
        return AmmoProfile { opt_mult: 0.63, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 1.10 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Kin/Therm".to_string() };
    }
    if a.contains("uranium") {
        return AmmoProfile { opt_mult: 0.75, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 1.00 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Kin/Therm".to_string() };
    }
    if a.contains("thorium") {
        return AmmoProfile { opt_mult: 0.88, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 0.90 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Kin/Therm".to_string() };
    }
    if a.contains("lead") {
        return AmmoProfile { opt_mult: 1.00, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 0.80 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Kin/Therm".to_string() };
    }
    if a.contains("iridium") {
        return AmmoProfile { opt_mult: 1.20, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 0.72 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Kin/Therm".to_string() };
    }
    if a.contains("tungsten") {
        return AmmoProfile { opt_mult: 1.40, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 0.62 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Kin/Therm".to_string() };
    }
    if a.contains("iron") {
        return AmmoProfile { opt_mult: 1.60, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 0.54 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Kin/Therm".to_string() };
    }

    // Laser T2 & T1/Faction
    if a.contains("conflagration") {
        return AmmoProfile { opt_mult: 0.70, fall_mult: 1.0, trk_mult: 0.70, dps_mult: 1.42, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "EM/Therm".to_string() };
    }
    if a.contains("scorch") {
        return AmmoProfile { opt_mult: 1.50, fall_mult: 1.0, trk_mult: 0.75, dps_mult: 1.08, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "EM/Therm".to_string() };
    }
    if a.contains("gleam") {
        return AmmoProfile { opt_mult: 0.50, fall_mult: 1.0, trk_mult: 1.25, dps_mult: 1.30, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "EM/Therm".to_string() };
    }
    if a.contains("aurora") {
        return AmmoProfile { opt_mult: 1.80, fall_mult: 1.0, trk_mult: 0.75, dps_mult: 0.88, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "EM/Therm".to_string() };
    }
    if a.contains("multifrequency") {
        return AmmoProfile { opt_mult: 0.50, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 1.20 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "EM/Therm".to_string() };
    }
    if a.contains("gamma") {
        return AmmoProfile { opt_mult: 0.63, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 1.10 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "EM/Therm".to_string() };
    }
    if a.contains("xray") {
        return AmmoProfile { opt_mult: 0.75, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 1.00 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "EM/Therm".to_string() };
    }
    if a.contains("ultraviolet") {
        return AmmoProfile { opt_mult: 0.88, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 0.90 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "EM/Therm".to_string() };
    }
    if a.contains("infrared") {
        return AmmoProfile { opt_mult: 1.20, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 0.72 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "EM/Therm".to_string() };
    }
    if a.contains("microwave") {
        return AmmoProfile { opt_mult: 1.40, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 0.62 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "EM/Therm".to_string() };
    }
    if a.contains("radio") {
        return AmmoProfile { opt_mult: 1.60, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 0.54 * faction_dps, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "EM/Therm".to_string() };
    }

    // Triglavian
    if a.contains("occult") {
        return AmmoProfile { opt_mult: 0.50, fall_mult: 1.0, trk_mult: 0.85, dps_mult: 1.40, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Therm/Exp".to_string() };
    }
    if a.contains("tetryon") {
        return AmmoProfile { opt_mult: 0.75, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 1.15, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Therm/Exp".to_string() };
    }
    if a.contains("baryon") {
        return AmmoProfile { opt_mult: 1.0, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 1.0, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Therm/Exp".to_string() };
    }
    if a.contains("meson") {
        return AmmoProfile { opt_mult: 1.25, fall_mult: 1.0, trk_mult: 1.0, dps_mult: 0.85, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Therm/Exp".to_string() };
    }
    if a.contains("mystic") {
        return AmmoProfile { opt_mult: 1.50, fall_mult: 1.0, trk_mult: 0.85, dps_mult: 1.08, ex_rad_mult: 1.0, ex_vel_mult: 1.0, damage_type: "Therm/Exp".to_string() };
    }

    AmmoProfile {
        opt_mult: 1.0,
        fall_mult: 1.0,
        trk_mult: 1.0,
        dps_mult: faction_dps,
        ex_rad_mult: 1.0,
        ex_vel_mult: 1.0,
        damage_type: "Balanced".to_string(),
    }
}
