/**
 * EVE FC Overlay — Deep Audit & Collaborative Hubs/Staging Google Sheets Bridge (Slice 8)
 *
 * SETUP / UPGRADE (2 minutes):
 * 1. Open your EVE FC Google Sheet -> Extensions -> Apps Script.
 * 2. Replace ALL code in Code.gs with this file and press Ctrl+S.
 * 3. First time: Deploy -> New deployment -> Web app ("Execute as: Me", "Who has access: Anyone").
 *    Upgrading from Slice 7: Deploy -> Manage deployments -> Edit (pencil) -> Version: "New version" -> Deploy.
 *    (Keeping the exact same /exec Web App URL!)
 * 4. Click "Sync From Sheet" inside EVE FC Scouting -> Hubs & Staging to auto-create and sync the "Hubs & Staging" tab.
 */

var HUBS_TAB_NAME = "Hubs & Staging";
var HUBS_HEADERS = [
  "System Name",
  "Alliance / Owner",
  "Hub Type",
  "Max Jump LY",
  "Has Ansiblex?",
  "Confidence",
  "Verified UTC",
  "Notes",
  "Source"
];

function doGet(e) {
  try {
    var action = (e && e.parameter && e.parameter.action) ? String(e.parameter.action) : "";
    if (action === "hubs") {
      return handleGetHubs();
    }
    var ss = SpreadsheetApp.getActiveSpreadsheet();
    return jsonOut({
      ok: true,
      service: "EVE FC Deep Audit & Hubs Bridge (v0.8)",
      sheetUrl: ss.getUrl(),
      status: "Ready for POST/GET requests from EVE FC Overlay"
    });
  } catch (err) {
    return jsonOut({ ok: false, error: String(err) });
  }
}

function doPost(e) {
  try {
    var raw = (e && e.postData && e.postData.contents) ? e.postData.contents : "";
    if (!raw) {
      return jsonOut({ ok: false, error: "Empty POST payload." });
    }
    var data = JSON.parse(raw);

    if (data.test === true) {
      var ssTest = SpreadsheetApp.getActiveSpreadsheet();
      ensureHubsSheet(ssTest);
      return jsonOut({
        ok: true,
        sheetUrl: ssTest.getUrl(),
        tabName: ssTest.getName(),
        message: "Connected to Google Sheet: " + ssTest.getName() + " (Deep Audit + Hubs & Staging ready)"
      });
    }

    if (data.action === "get_hubs") {
      return handleGetHubs();
    }
    if (data.action === "upsert_hub") {
      return handleUpsertHub(data.hub || {});
    }
    if (data.action === "delete_hub") {
      return handleDeleteHub(data.system_name || "", data.alliance_owner || "");
    }

    return handleDeepAuditExport(data);
  } catch (err) {
    return jsonOut({ ok: false, error: String(err) });
  }
}

function ensureHubsSheet(ss) {
  var sheet = ss.getSheetByName(HUBS_TAB_NAME);
  if (!sheet) {
    sheet = ss.insertSheet(HUBS_TAB_NAME, 0);
    sheet.getRange(1, 1, 1, HUBS_HEADERS.length)
      .setValues([HUBS_HEADERS])
      .setBackground("#0d1b2a")
      .setFontColor("#ffffff")
      .setFontWeight("bold")
      .setFontSize(10);
    sheet.setFrozenRows(1);

    var nowUtc = Utilities.formatDate(new Date(), "UTC", "yyyy-MM-dd");
    var seeds = [
      ["Jita", "Caldari Navy (NPC)", "Trade / Transit Hub", 0, "No", "VERIFIED", nowUtc, "Main High-Sec Trade Hub", "Pre-Seed"],
      ["Amarr", "Amarr Empire (NPC)", "Trade / Transit Hub", 0, "No", "VERIFIED", nowUtc, "Southern High-Sec Trade Hub", "Pre-Seed"],
      ["Dodixie", "Gallente Federation (NPC)", "Trade / Transit Hub", 0, "No", "VERIFIED", nowUtc, "Western High-Sec Trade Hub", "Pre-Seed"],
      ["Rens", "Minmatar Republic (NPC)", "Trade / Transit Hub", 0, "No", "VERIFIED", nowUtc, "Eastern High-Sec Trade Hub", "Pre-Seed"],
      ["Hek", "Minmatar Republic (NPC)", "Trade / Transit Hub", 0, "No", "VERIFIED", nowUtc, "Metropolis Trade Hub", "Pre-Seed"],
      ["Thera", "Sisters of EVE (NPC)", "Trade / Transit Hub", 0, "No", "VERIFIED", nowUtc, "Wormhole Transit Hub (EVE-Scout)", "Pre-Seed"],
      ["Turnur", "Minmatar / FW", "Trade / Transit Hub", 0, "No", "VERIFIED", nowUtc, "Low-Sec Wormhole Transit Hub", "Pre-Seed"]
    ];
    sheet.getRange(2, 1, seeds.length, HUBS_HEADERS.length).setValues(seeds).setFontSize(9.5);

    sheet.setColumnWidth(1, 130);
    sheet.setColumnWidth(2, 175);
    sheet.setColumnWidth(3, 155);
    sheet.setColumnWidth(4, 100);
    sheet.setColumnWidth(5, 105);
    sheet.setColumnWidth(6, 110);
    sheet.setColumnWidth(7, 115);
    sheet.setColumnWidth(8, 260);
    sheet.setColumnWidth(9, 100);

    var typeRule = SpreadsheetApp.newDataValidation()
      .requireValueInList(["Alliance Staging", "Capital Umbrella", "Standing Fleet Hub", "Friendly Home", "Trade / Transit Hub"], true)
      .build();
    var ansRule = SpreadsheetApp.newDataValidation()
      .requireValueInList(["Yes", "No"], true)
      .build();
    var confRule = SpreadsheetApp.newDataValidation()
      .requireValueInList(["VERIFIED", "PROBABLE", "OUTDATED"], true)
      .build();

    sheet.getRange(2, 3, 250, 1).setDataValidation(typeRule);
    sheet.getRange(2, 5, 250, 1).setDataValidation(ansRule);
    sheet.getRange(2, 6, 250, 1).setDataValidation(confRule);
  }
  return sheet;
}

function handleGetHubs() {
  var ss = SpreadsheetApp.getActiveSpreadsheet();
  var sheet = ensureHubsSheet(ss);
  var lastRow = sheet.getLastRow();
  var hubs = [];

  if (lastRow >= 2) {
    var vals = sheet.getRange(2, 1, lastRow - 1, HUBS_HEADERS.length).getDisplayValues();
    for (var i = 0; i < vals.length; i++) {
      var row = vals[i];
      var sysName = (row[0] || "").trim();
      if (!sysName) continue;

      var lyVal = parseFloat(row[3]);
      if (isNaN(lyVal) || lyVal < 0) lyVal = 0;
      var ansStr = (row[4] || "").trim().toLowerCase();
      var hasAns = (ansStr === "yes" || ansStr === "true" || ansStr === "1" || ansStr === "y");

      hubs.push({
        system_name: sysName,
        alliance_owner: (row[1] || "").trim(),
        hub_type: (row[2] || "Alliance Staging").trim(),
        max_jump_ly: lyVal,
        has_ansiblex: hasAns,
        confidence: (row[5] || "VERIFIED").trim().toUpperCase(),
        verified_utc: (row[6] || "").trim(),
        notes: (row[7] || "").trim(),
        source: (row[8] || "Google Sheet").trim()
      });
    }
  }

  return jsonOut({
    ok: true,
    sheetUrl: ss.getUrl() + "#gid=" + sheet.getSheetId(),
    tabName: HUBS_TAB_NAME,
    hubs: hubs,
    message: "Loaded " + hubs.length + " hubs from '" + HUBS_TAB_NAME + "'"
  });
}

function handleUpsertHub(hub) {
  var sysName = (hub.system_name || "").toString().trim();
  if (!sysName) {
    return jsonOut({ ok: false, error: "Hub system_name is required." });
  }
  var owner = (hub.alliance_owner || "").toString().trim();
  var hubType = (hub.hub_type || "Alliance Staging").toString().trim();
  var maxLy = Number(hub.max_jump_ly || 0);
  if (isNaN(maxLy) || maxLy < 0) maxLy = 0;
  var hasAns = hub.has_ansiblex ? "Yes" : "No";
  var conf = (hub.confidence || "VERIFIED").toString().trim().toUpperCase();
  var verified = (hub.verified_utc || Utilities.formatDate(new Date(), "UTC", "yyyy-MM-dd")).toString().trim();
  var notes = (hub.notes || "").toString().trim();
  var source = (hub.source || "Overlay").toString().trim();

  var ss = SpreadsheetApp.getActiveSpreadsheet();
  var sheet = ensureHubsSheet(ss);
  var lastRow = sheet.getLastRow();
  var targetRow = -1;

  if (lastRow >= 2) {
    var existing = sheet.getRange(2, 1, lastRow - 1, 2).getDisplayValues();
    for (var i = 0; i < existing.length; i++) {
      if (existing[i][0].trim().toLowerCase() === sysName.toLowerCase() &&
          existing[i][1].trim().toLowerCase() === owner.toLowerCase()) {
        targetRow = i + 2;
        break;
      }
    }
  }

  var rowVals = [[sysName, owner, hubType, maxLy, hasAns, conf, verified, notes, source]];
  if (targetRow > 0) {
    sheet.getRange(targetRow, 1, 1, HUBS_HEADERS.length).setValues(rowVals).setFontSize(9.5);
  } else {
    sheet.getRange(lastRow + 1, 1, 1, HUBS_HEADERS.length).setValues(rowVals).setFontSize(9.5);
  }

  return jsonOut({
    ok: true,
    sheetUrl: ss.getUrl() + "#gid=" + sheet.getSheetId(),
    tabName: HUBS_TAB_NAME,
    message: (targetRow > 0 ? "Updated " : "Added ") + sysName + " in '" + HUBS_TAB_NAME + "'"
  });
}

function handleDeleteHub(systemName, allianceOwner) {
  var sysLow = (systemName || "").toString().trim().toLowerCase();
  var ownLow = (allianceOwner || "").toString().trim().toLowerCase();
  if (!sysLow) {
    return jsonOut({ ok: false, error: "system_name is required to delete." });
  }
  var ss = SpreadsheetApp.getActiveSpreadsheet();
  var sheet = ss.getSheetByName(HUBS_TAB_NAME);
  if (!sheet || sheet.getLastRow() < 2) {
    return jsonOut({ ok: true, message: "No matching row in sheet." });
  }
  var existing = sheet.getRange(2, 1, sheet.getLastRow() - 1, 2).getDisplayValues();
  for (var i = existing.length - 1; i >= 0; i--) {
    if (existing[i][0].trim().toLowerCase() === sysLow &&
        (ownLow === "" || existing[i][1].trim().toLowerCase() === ownLow)) {
      sheet.deleteRow(i + 2);
      return jsonOut({ ok: true, message: "Deleted " + systemName + " from '" + HUBS_TAB_NAME + "'" });
    }
  }
  return jsonOut({ ok: true, message: "Row not found in sheet." });
}

function handleDeepAuditExport(data) {
  var ss = SpreadsheetApp.getActiveSpreadsheet();
  var sysName = (data.system_name || "Unknown").toString().trim();
  var tabName = ("Audit - " + sysName).replace(/[\\\/\?\*\[\]:]/g, "-").slice(0, 95);

  var sheet = ss.getSheetByName(tabName);
  if (!sheet) {
    sheet = ss.insertSheet(tabName, 0);
  } else {
    sheet.clear();
    sheet.clearFormats();
  }

  var recon = data.recon || {};
  var tz = recon.tz || {};
  var audit = data.audit || {};
  var today2h = tz.today_2h || {};
  var today3h = tz.today_3h || {};
  var overall2h = tz.overall_2h || {};

  var r = 1;

  sheet.getRange(r, 1, 1, 8).merge()
    .setValue("EVE FC DEEP RECON AUDIT — " + sysName + (recon.region_name ? " (" + recon.region_name + ")" : ""))
    .setBackground("#0d1b2a").setFontColor("#ffffff").setFontWeight("bold").setFontSize(13);
  r++;

  sheet.getRange(r, 1, 1, 8).merge()
    .setValue("Retrieved: " + (audit.retrieved_utc || tz.retrieved_utc || "") + "  |  Audit Confidence: " + (audit.confidence_tier || "UNVERIFIED") + "  |  Heatmap Sample: n=" + (tz.sample_size || 0))
    .setBackground("#1b263b").setFontColor("#a9d6e5").setFontSize(9.5);
  r += 2;

  sheet.getRange(r, 1, 1, 4).merge().setValue("TARGET PROFILE & LIVE ESI SNAPSHOT").setBackground("#1f6feb").setFontColor("#ffffff").setFontWeight("bold");
  sheet.getRange(r, 5, 1, 4).merge().setValue("DEEP AUDIT SUMMARY (DEDUPLICATED PVP KILLMAILS)").setBackground("#6e40c9").setFontColor("#ffffff").setFontWeight("bold");
  r++;

  var profileRows = [
    ["Solar System / Sec", sysName + " (" + (recon.security_status !== undefined ? Number(recon.security_status).toFixed(2) : "—") + ")", "Region / ESS Key", (recon.region_name || "—") + (recon.ess_quadrant ? " (ESS-" + recon.ess_quadrant + ")" : ""), "Audited PvP KMs", audit.audited_pvp_count || 0, "Total zKB Fetched", (audit.total_zkb_fetched || 0) + " (" + (audit.npc_kills_excluded || 0) + " NPC excl.)"],
    ["Sovereignty", (recon.sov_alliance_name || "—") + (recon.is_blue_sov ? " [BLUE]" : ""), "Distance", (recon.jumps_away !== null && recon.jumps_away !== undefined ? recon.jumps_away + " jumps" : "—") + (recon.ly_dist !== null && recon.ly_dist !== undefined ? " / " + recon.ly_dist + " LY" : ""), "Date Coverage", (audit.oldest_km_utc || "—") + " -> " + (audit.newest_km_utc || "—"), "Last 7d / Older", (audit.kills_last_7d || 0) + " / " + (audit.kills_older || 0)],
    ["1h ESI Activity", "NPC: " + (recon.npc_kills_1h || 0) + " | PvP: " + (recon.ship_kills_1h || 0) + "/" + (recon.pod_kills_1h || 0) + " | Jumps: " + (recon.ship_jumps_1h || 0), "ESS Heat", (recon.ess_heat || "—") + " — " + (recon.ess_verdict || ""), "Unique Pilots", audit.unique_pilots || 0, "Est. Engagements", (audit.estimated_engagements || 0) + " (" + (audit.engagement_rule || "15m gap") + ")"],
    ["Timezone Now", (tz.timezone_status || "—") + " (" + String(tz.current_utc_hour || 0).padStart(2, "0") + ":00 UTC)", "Today 2h Off-Time", (today2h.off_window || "—") + (today2h.reduction_pct !== null && today2h.reduction_pct !== undefined ? " (" + today2h.reduction_pct + "% drop)" : ""), "Total / Mean / Med ISK", (audit.total_isk_b || 0) + "B total | Mean " + (audit.mean_isk_m || 0) + "M | Med " + (audit.median_isk_m || 0) + "M", "Solo Kills", audit.solo_kills_count || 0],
    ["Today 2h Prime", (today2h.prime_window || "—") + " (" + (today2h.prime_kills || 0) + " kills)", "Today 3h Off-Time", (today3h.off_window || "—") + (today3h.reduction_pct !== null && today3h.reduction_pct !== undefined ? " (" + today3h.reduction_pct + "% drop)" : ""), "7d Avg 2h Off-Time", overall2h.off_window || "—", "Scout / Agency Log", recon.latest_observation ? ("Res " + recon.latest_observation.reserve_isk_m + "M / Main " + recon.latest_observation.main_isk_m + "M") : "None logged"]
  ];

  sheet.getRange(r, 1, profileRows.length, 8).setValues(profileRows).setFontSize(9.5).setWrap(true);
  for (var i = 0; i < profileRows.length; i++) {
    sheet.getRange(r + i, 1).setFontWeight("bold").setBackground("#f0f4f8");
    sheet.getRange(r + i, 3).setFontWeight("bold").setBackground("#f0f4f8");
    sheet.getRange(r + i, 5).setFontWeight("bold").setBackground("#f5f0ff");
    sheet.getRange(r + i, 7).setFontWeight("bold").setBackground("#f5f0ff");
  }
  r += profileRows.length + 1;

  // Nearest Recorded Response Hubs & Estimated Response Time
  var hubs = recon.nearest_response_hubs || [];
  if (hubs.length > 0) {
    sheet.getRange(r, 1, 1, 8).merge()
      .setValue("NEAREST RECORDED RESPONSE HUBS & ESTIMATED RESPONSE TIME (PHYSICS + UTC TZ MODEL)")
      .setBackground("#b62324").setFontColor("#ffffff").setFontWeight("bold");
    r++;
    sheet.getRange(r, 1, 1, 8)
      .setValues([["Staging Hub", "Owner / Type", "Gates / LY", "Umbrella Status", "Fast QRF ETA", "Fleet ETA", "Confidence / Date", "Caveats / Ansiblex"]])
      .setBackground("#fee2e2").setFontWeight("bold").setFontSize(9);
    r++;
    var hRows = hubs.map(function(h) {
      return [
        h.hub_system_name || "",
        (h.alliance_owner || "—") + " (" + (h.hub_type || "") + ")",
        (h.gate_jumps !== null && h.gate_jumps !== undefined ? h.gate_jumps + "j" : "—") + (h.ly_dist !== null && h.ly_dist !== undefined ? " / " + h.ly_dist + " LY" : ""),
        h.umbrella_label || "Outside Drop Range",
        h.qrf_eta_min + "–" + h.qrf_eta_max + " min",
        h.fleet_eta_min + "–" + h.fleet_eta_max + " min",
        (h.confidence || "") + (h.verified_utc ? " (" + h.verified_utc + ")" : ""),
        h.caveat || ""
      ];
    });
    sheet.getRange(r, 1, hRows.length, 8).setValues(hRows).setFontSize(9).setWrap(true);
    r += hRows.length + 1;
  }

  sheet.getRange(r, 1, 1, 2).merge().setValue("RECURRING ATTACKER GROUPS").setBackground("#24292f").setFontColor("#ffffff").setFontWeight("bold");
  sheet.getRange(r, 3, 1, 2).merge().setValue("TOP ATTACKER HULLS").setBackground("#24292f").setFontColor("#ffffff").setFontWeight("bold");
  sheet.getRange(r, 5, 1, 2).merge().setValue("TOP VICTIM HULLS").setBackground("#24292f").setFontColor("#ffffff").setFontWeight("bold");
  sheet.getRange(r, 7, 1, 2).merge().setValue("COMMON DEFENDER HULLS (90D)").setBackground("#24292f").setFontColor("#ffffff").setFontWeight("bold");
  r++;

  var groups = audit.top_attacker_groups || [];
  var attHulls = audit.top_attacker_hulls || [];
  var vicHulls = audit.top_victim_hulls || [];
  var defHulls = recon.top_defender_ships || [];
  var maxBreak = Math.max(groups.length, attHulls.length, vicHulls.length, defHulls.length, 1);

  var breakRows = [];
  for (var b = 0; b < maxBreak; b++) {
    breakRows.push([
      groups[b] ? groups[b].name : "", groups[b] ? groups[b].count : "",
      attHulls[b] ? attHulls[b].name : "", attHulls[b] ? attHulls[b].count : "",
      vicHulls[b] ? vicHulls[b].name : "", vicHulls[b] ? vicHulls[b].count : "",
      defHulls[b] ? defHulls[b] : "", ""
    ]);
  }
  sheet.getRange(r, 1, breakRows.length, 8).setValues(breakRows).setFontSize(9.5);
  r += breakRows.length + 1;

  sheet.getRange(r, 1, 1, 26).merge()
    .setValue("7x24 WEEKDAY / HOUR UTC ACTIVITY MATRIX (" + (tz.heatmap_source || "zKillboard") + ")  —  11:00 UTC = Downtime")
    .setBackground("#0d1b2a").setFontColor("#ffffff").setFontWeight("bold");
  r++;

  var hdr = ["Weekday"];
  for (var h = 0; h < 24; h++) {
    hdr.push((h < 10 ? "0" : "") + h + ":00");
  }
  hdr.push("Row Total");
  sheet.getRange(r, 1, 1, 26).setValues([hdr]).setBackground("#e2e8f0").setFontWeight("bold").setHorizontalAlignment("center").setFontSize(8.5);
  r++;

  var dayNames = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
  var mx = tz.matrix_7x24 || [];
  var maxCell = 1;
  for (var d0 = 0; d0 < 7; d0++) {
    for (var h0 = 0; h0 < 24; h0++) {
      var v0 = (mx[d0] && mx[d0][h0]) ? Number(mx[d0][h0]) : 0;
      if (v0 > maxCell) maxCell = v0;
    }
  }

  var mxRows = [];
  var mxBgs = [];
  var mxFgs = [];
  for (var d = 0; d < 7; d++) {
    var rowVals = [dayNames[d]];
    var rowBg = ["#f0f4f8"];
    var rowFg = ["#111827"];
    var rowSum = 0;
    for (var h2 = 0; h2 < 24; h2++) {
      var val = (mx[d] && mx[d][h2]) ? Number(mx[d][h2]) : 0;
      rowSum += val;
      rowVals.push(val);
      var ratio = val / maxCell;
      if (val === 0) {
        rowBg.push("#f8fafc"); rowFg.push("#94a3b8");
      } else if (ratio >= 0.72) {
        rowBg.push("#dc2626"); rowFg.push("#ffffff");
      } else if (ratio >= 0.42) {
        rowBg.push("#f59e0b"); rowFg.push("#111827");
      } else if (ratio >= 0.16) {
        rowBg.push("#3b82f6"); rowFg.push("#ffffff");
      } else {
        rowBg.push("#dbeafe"); rowFg.push("#1e3a8a");
      }
    }
    rowVals.push(rowSum);
    rowBg.push("#e2e8f0");
    rowFg.push("#0f172a");
    mxRows.push(rowVals);
    mxBgs.push(rowBg);
    mxFgs.push(rowFg);
  }

  sheet.getRange(r, 1, 7, 26)
    .setValues(mxRows)
    .setBackgrounds(mxBgs)
    .setFontColors(mxFgs)
    .setHorizontalAlignment("center")
    .setFontSize(8.5);
  sheet.getRange(r, 1, 7, 1).setFontWeight("bold");
  sheet.getRange(r, 26, 7, 1).setFontWeight("bold");
  r += 8;

  var kms = audit.killmails || [];
  sheet.getRange(r, 1, 1, 8).merge()
    .setValue("AUDITED PVP KILLMAILS (" + kms.length + " DEDUPLICATED RECORDS FROM ZKILLBOARD + CCP ESI)")
    .setBackground("#1f6feb").setFontColor("#ffffff").setFontWeight("bold");
  r++;

  sheet.getRange(r, 1, 1, 8)
    .setValues([["UTC Time", "Victim Hull", "Value (M ISK)", "Attackers", "Solo?", "Primary Attacker Group", "Killmail ID", "zKillboard Link"]])
    .setBackground("#e2e8f0").setFontWeight("bold").setFontSize(9.5);
  r++;

  if (kms.length > 0) {
    var kmRows = kms.map(function(k) {
      return [
        k.killmail_time_utc || "",
        k.victim_hull || "",
        k.total_value_m || 0,
        k.attacker_count || 0,
        k.solo ? "Yes" : "No",
        k.primary_attacker_group || "",
        k.killmail_id || "",
        k.zkill_url || ""
      ];
    });
    sheet.getRange(r, 1, kmRows.length, 8).setValues(kmRows).setFontSize(9);
    r += kmRows.length + 1;
  } else {
    sheet.getRange(r, 1, 1, 8).merge().setValue("No recent PvP killmails found for this system.").setFontStyle("italic");
    r += 2;
  }

  sheet.getRange(r, 1, 1, 4).merge().setValue("METHODOLOGY & LIMITATIONS").setBackground("#24292f").setFontColor("#ffffff").setFontWeight("bold");
  sheet.getRange(r, 5, 1, 4).merge().setValue("MANUAL SCOUT VALIDATION CHECKLIST").setBackground("#238636").setFontColor("#ffffff").setFontWeight("bold");
  r++;

  var lims = audit.limitations || [];
  var checks = audit.scout_checklist || [];
  var noteLen = Math.max(lims.length, checks.length, 1);
  for (var n = 0; n < noteLen; n++) {
    sheet.getRange(r + n, 1, 1, 4).merge().setValue(lims[n] ? ("• " + lims[n]) : "").setWrap(true).setFontSize(9);
    sheet.getRange(r + n, 5, 1, 4).merge().setValue(checks[n] ? ("☐ " + checks[n]) : "").setWrap(true).setFontSize(9);
  }

  sheet.setColumnWidth(1, 155);
  sheet.setColumnWidth(2, 165);
  sheet.setColumnWidth(3, 130);
  sheet.setColumnWidth(4, 150);
  sheet.setColumnWidth(5, 145);
  sheet.setColumnWidth(6, 170);
  sheet.setColumnWidth(7, 130);
  sheet.setColumnWidth(8, 220);
  for (var c = 9; c <= 25; c++) {
    sheet.setColumnWidth(c, 42);
  }
  sheet.setColumnWidth(26, 70);

  var url = ss.getUrl() + "#gid=" + sheet.getSheetId();
  return jsonOut({ ok: true, sheetUrl: url, tabName: tabName });
}

function jsonOut(obj) {
  return ContentService
    .createTextOutput(JSON.stringify(obj))
    .setMimeType(ContentService.MimeType.JSON);
}
