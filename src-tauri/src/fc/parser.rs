use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DScanEntry {
    pub type_id: i64,
    pub ship_name: String,
    pub hull_type: String,
    pub distance_m: Option<f64>,
    pub distance_label: String,
    pub on_grid: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetCompMember {
    pub pilot_name: String,
    pub system: String,
    pub hull_type: String,
    pub ship_class: String,
    pub role: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum ClipboardPayload {
    DScan { entries: Vec<DScanEntry> },
    FleetComp { members: Vec<FleetCompMember> },
    Local { pilots: Vec<String> },
    Eft { raw: String },
    Unknown,
}

pub fn classify_and_parse(raw: &str) -> ClipboardPayload {
    let text = raw.trim();
    if text.is_empty() {
        return ClipboardPayload::Unknown;
    }

    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return ClipboardPayload::Unknown;
    }

    // 1. EFT Fit Block: first line starts with '[' and ends with ']' and contains ','
    if lines[0].starts_with('[') && lines[0].ends_with(']') && lines[0].contains(',') {
        return ClipboardPayload::Eft {
            raw: text.to_string(),
        };
    }

    // 2. D-Scan Format: 4 tab-separated columns where col 0 is numeric TypeID
    // Example: "22456\tSabre\tSabre\t14 km" or "631\tHostile Scythe\tScythe\t-"
    let mut dscan_entries = Vec::new();
    let mut dscan_matches = 0usize;
    for line in &lines {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() >= 4 {
            if let Ok(type_id) = cols[0].trim().parse::<i64>() {
                dscan_matches += 1;
                let ship_name = cols[1].trim().to_string();
                let hull_type = cols[2].trim().to_string();
                let dist_str = cols[3].trim();
                let (distance_m, on_grid) = parse_eve_distance(dist_str);

                if !is_non_combat_dscan_object(&hull_type) {
                    dscan_entries.push(DScanEntry {
                        type_id,
                        ship_name,
                        hull_type,
                        distance_m,
                        distance_label: dist_str.to_string(),
                        on_grid,
                    });
                }
            }
        }
    }
    if dscan_matches >= 1 && dscan_matches * 2 >= lines.len().min(10) {
        return ClipboardPayload::DScan {
            entries: dscan_entries,
        };
    }

    // 3. EVE Fleet Composition Format: 5-7 tab-separated columns
    // Example: "PilotName\tTaperoo\tScythe\tCruiser\tSquad Member\t5 - 5 - 5\tWing 1 / Squad 1"
    let mut fleet_members = Vec::new();
    let mut fleet_matches = 0usize;
    for line in &lines {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() >= 5 {
            let role_col = cols[4].trim().to_lowercase();
            let looks_like_role = role_col.contains("commander")
                || role_col.contains("squad member")
                || role_col.contains("fleet boss")
                || role_col.contains("wing")
                || role_col.contains("squad");
            if looks_like_role || cols.len() >= 6 {
                fleet_matches += 1;
                let pilot_name = cols[0].trim().to_string();
                if !pilot_name.is_empty() && !pilot_name.eq_ignore_ascii_case("name") {
                    fleet_members.push(FleetCompMember {
                        pilot_name,
                        system: cols[1].trim().to_string(),
                        hull_type: cols[2].trim().to_string(),
                        ship_class: cols[3].trim().to_string(),
                        role: cols[4].trim().to_string(),
                    });
                }
            }
        }
    }
    if fleet_matches >= 1 && !fleet_members.is_empty() {
        return ClipboardPayload::FleetComp {
            members: fleet_members,
        };
    }

    // 4. Local Member List: Plain single-column pilot names (no tabs, 1..=35 chars, realistic EVE name chars)
    // Require at least 2 lines OR a single clean pilot name without URLs/code punctuation
    if lines.len() >= 2 && lines.len() <= 500 {
        let valid_pilots: Vec<String> = lines
            .iter()
            .filter(|l| is_probable_eve_pilot_name(l))
            .map(|l| l.to_string())
            .collect();

        if valid_pilots.len() >= 2 && valid_pilots.len() * 10 >= lines.len() * 8 {
            return ClipboardPayload::Local {
                pilots: valid_pilots,
            };
        }
    }

    ClipboardPayload::Unknown
}

pub fn parse_eve_distance(dist_str: &str) -> (Option<f64>, bool) {
    let s = dist_str.trim();
    if s.is_empty() || s == "-" || s == "—" {
        return (None, false);
    }

    // Remove thousands separators (commas or narrow spaces)
    let cleaned = s.replace(',', "").replace('\u{00a0}', " ");
    let low = cleaned.to_lowercase();

    if let Some(num_part) = low.strip_suffix(" km") {
        if let Ok(km) = num_part.trim().parse::<f64>() {
            let m = km * 1000.0;
            return (Some(m), m <= 250_000.0);
        }
    } else if let Some(num_part) = low.strip_suffix(" au") {
        if let Ok(au) = num_part.trim().parse::<f64>() {
            return (Some(au * 149_597_870_700.0), false);
        }
    } else if let Some(num_part) = low.strip_suffix(" m") {
        if let Ok(m) = num_part.trim().parse::<f64>() {
            return (Some(m), m <= 250_000.0);
        }
    }
    (None, false)
}

fn is_non_combat_dscan_object(hull: &str) -> bool {
    let h = hull.to_lowercase();
    let skip_terms = [
        "stargate",
        "sun ",
        "planet",
        "moon",
        "asteroid belt",
        "wreck",
        "capsule",
        "mobile tractor unit",
        "mobile depot",
        "mobile cyno",
        "mobile warp disruptor",
        "core scanner probe",
        "combat scanner probe",
        "astrahus",
        "fortizar",
        "keepstar",
        "raitaru",
        "azbel",
        "sotiyo",
        "athanor",
        "tatara",
        "ansiblex",
        "pharos",
        "tenebrex",
        "skyhook",
        "metenox",
        "customs office",
        "starbase",
        "control tower",
        "station",
        "beacon",
        "acceleration gate",
        "cargo container",
        "secure container",
        "biomass",
        "corpse",
        "warp disruption probe",
        "warrior ",
        "hobgoblin ",
        "hornet ",
        "acolyte ",
        "valkyrie ",
        "hammerhead ",
        "vespa ",
        "infiltrator ",
        "berserker ",
        "ogre ",
        "wasp ",
        "praetor ",
        "gecko",
        "fighter",
        "shuttle",
    ];
    skip_terms.iter().any(|t| h.contains(t))
}

fn is_probable_eve_pilot_name(line: &str) -> bool {
    let l = line.trim();
    if l.is_empty() || l.len() > 37 || l.contains('\t') {
        return false;
    }
    if l.contains("://")
        || l.contains('{')
        || l.contains('}')
        || l.contains(';')
        || l.contains('=')
        || l.contains('<')
        || l.contains('>')
        || l.starts_with('[')
    {
        return false;
    }
    // EVE character names allow alphanumeric, space, hyphen, underscore, apostrophe, period
    l.chars().all(|c| {
        c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' || c == '\'' || c == '.'
    })
}
