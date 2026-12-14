import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";

interface CachedRegion {
  region_id: number;
  region_name: string;
}

interface CachedSystem {
  system_id: number;
  system_name: string;
  region_id: number;
  region_name: string;
  security_status: number;
  pos_x: number;
  pos_y: number;
  pos_z: number;
  has_coords: boolean;
}

interface EssQuadrantInfo {
  quadrant: string;
  keys: string;
  regions: string[];
  payout_note: string;
}

interface WindowSummary {
  window_hours: number;
  prime_window: string;
  prime_kills: number;
  off_window: string;
  off_kills: number;
  reduction_pct: number | null;
}

interface TimezoneAnalytics {
  sample_size: number;
  confidence_tier: string;
  retrieved_utc: string;
  current_utc_dow: number;
  current_utc_hour: number;
  matrix_7x24: number[][];
  hourly_24: number[];
  heatmap_source: string;
  peak_utc_hours: string;
  timezone_status: string;
  today_2h: WindowSummary;
  today_3h: WindowSummary;
  overall_2h: WindowSummary;
  downtime_note: string;
}

interface ScoutObservation {
  id: number;
  system_name: string;
  system_id: number;
  region_name: string;
  reserve_isk_m: number;
  main_isk_m: number;
  observer: string;
  notes: string;
  source: string;
  confidence: string;
  observed_epoch: number;
}

interface ScoutingConfigView {
  current_system: string;
  home_system: string;
  home_alert_jumps: number;
  watched_channels: string[];
  watched_files: string[];
  logs_active: boolean;
}

interface DiscoveredChatChannel {
  channel_prefix: string;
  latest_file: string;
  modified_epoch: number;
  is_fleet: boolean;
}

interface IntelChatReport {
  id: string;
  timestamp_epoch: number;
  timestamp_str: string;
  channel_name: string;
  channel_kind: string;
  reporter: string;
  raw_message: string;
  systems: string[];
  hulls: string[];
  tags: string[];
  severity: number;
  is_junk: boolean;
  jumps_from_current: number | null;
  jumps_from_home: number | null;
  is_home_threat: boolean;
}

interface RecordedHub {
  id: number;
  system_name: string;
  system_id: number;
  region_name: string;
  pos_x: number;
  pos_y: number;
  pos_z: number;
  has_coords: boolean;
  alliance_owner: string;
  hub_type: string;
  max_jump_ly: number;
  has_ansiblex: boolean;
  confidence: string;
  verified_utc: string;
  notes: string;
  source: string;
  updated_epoch: number;
}

interface HubResponseEstimate {
  hub_system_name: string;
  hub_system_id: number;
  alliance_owner: string;
  hub_type: string;
  confidence: string;
  verified_utc: string;
  has_ansiblex: boolean;
  max_jump_ly: number;
  gate_jumps: number | null;
  ly_dist: number | null;
  in_umbrella: boolean;
  umbrella_label: string;
  qrf_eta_min: number;
  qrf_eta_max: number;
  fleet_eta_min: number;
  fleet_eta_max: number;
  summary_pill: string;
  risk_level: string;
  caveat: string;
}

interface HubsSyncResponse {
  hubs: RecordedHub[];
  sheet_url: string;
  message: string;
}

interface ScoutSystemRow {
  system_id: number;
  system_name: string;
  region_name: string;
  ess_quadrant: string;
  security_status: number;
  sov_alliance_id: number;
  sov_alliance_name: string;
  is_blue_sov: boolean;
  jumps_away: number | null;
  ly_dist: number | null;
  in_jump_range: boolean;
  npc_kills_1h: number;
  npc_prev_1h: number | null;
  npc_delta_1h: number | null;
  npc_delta_minutes: number | null;
  ship_kills_1h: number;
  pod_kills_1h: number;
  ship_jumps_1h: number;
  ess_heat: string;
  score: number;
  intel_count: number;
  intel_note: string;
  scout_reserve_m: number | null;
  scout_age_hours: number | null;
  shortcut_jumps: number | null;
  shortcut_label: string;
  response_eta_pill: string;
  response_risk: string;
  response_detail: string;
  is_suspected_hub: boolean;
}

interface RouteHopRow {
  hop_index: number;
  system_id: number;
  system_name: string;
  security_status: number;
  sov_alliance_name: string;
  is_blue_sov: boolean;
  ship_jumps_1h: number;
  ship_kills_1h: number;
  pod_kills_1h: number;
  npc_kills_1h: number;
  gatecamp_risk: string;
  intel_alerts: string[];
  hop_kind: string;
  shortcut_source: string;
  shortcut_detail: string;
  hub_proximity_warning: string;
}

interface RouteAheadResult {
  origin_name: string;
  destination_name: string;
  route_flag: string;
  total_jumps: number;
  direct_gate_jumps: number;
  jumps_saved: number;
  used_shortcut: boolean;
  shortcut_summary: string;
  hops: RouteHopRow[];
}

interface SystemReconReport {
  system_id: number;
  system_name: string;
  region_name: string;
  ess_quadrant: string;
  security_status: number;
  sov_alliance_id: number;
  sov_alliance_name: string;
  is_blue_sov: boolean;
  jumps_away: number | null;
  ly_dist: number | null;
  staging_name: string | null;
  in_jump_range: boolean;
  npc_kills_1h: number;
  ship_kills_1h: number;
  pod_kills_1h: number;
  ship_jumps_1h: number;
  ess_heat: string;
  ess_verdict: string;
  tz: TimezoneAnalytics;
  top_defender_ships: string[];
  recent_intel: string[];
  latest_observation: ScoutObservation | null;
  nearest_response_hubs: HubResponseEstimate[];
  live_intel_override: string | null;
}

interface AllianceReconReport {
  alliance_id: number;
  alliance_name: string;
  ticker: string;
  corp_count: number;
  sov_system_count: number;
  is_blue_alliance: boolean;
  tz: TimezoneAnalytics;
  top_ships: string[];
  zkill_ships_destroyed: number;
  zkill_ships_lost: number;
  zkill_danger_ratio: number;
}

interface NameCount {
  name: string;
  count: number;
}

interface AuditedKillmailRow {
  killmail_id: number;
  killmail_time_utc: string;
  victim_hull: string;
  total_value_m: number;
  attacker_count: number;
  solo: boolean;
  primary_attacker_group: string;
  zkill_url: string;
}

interface AllianceShipMeta {
  alliance_id: number;
  alliance_name: string;
  sov_system_count: number;
  is_blue: boolean;
  danger_ratio: number;
  top_ships_7d: NameCount[];
}

interface RegionShipMetaReport {
  region_id: number;
  region_name: string;
  retrieved_utc: string;
  region_top_ships_7d: NameCount[];
  alliances: AllianceShipMeta[];
}

interface DeltaStatusView {
  snapshots_collected: number;
  ready: boolean;
  next_rollover_epoch: number;
  seconds_until_rollover: number;
  status_text: string;
}

interface DoctrineCompRow {
  label: string;
  tier: string;
  engagements: number;
  hd_engagements?: number;
  avg_alliance_pilots: number;
  top_hulls: NameCount[];
  logi_hulls?: NameCount[];
  support_hulls?: NameCount[];
  fit_fingerprint?: string;
}

interface CoalitionWingRow {
  alliance_name: string;
  shared_fights: number;
  top_core_hulls: NameCount[];
}

interface AllianceAuditProgressPayload {
  alliance_id: number;
  label: string;
  done: number;
  total: number;
  phase?: string;
}

interface DeepAuditReport {
  audit_scope?: string;
  system_id: number;
  system_name: string;
  retrieved_utc: string;
  confidence_tier: string;
  total_zkb_fetched: number;
  audited_pvp_count: number;
  npc_kills_excluded: number;
  solo_kills_count: number;
  oldest_km_utc: string;
  newest_km_utc: string;
  kills_last_7d: number;
  kills_older: number;
  unique_pilots: number;
  estimated_engagements: number;
  engagement_rule: string;
  total_isk_b: number;
  mean_isk_m: number;
  median_isk_m: number;
  top_attacker_groups: NameCount[];
  top_attacker_hulls: NameCount[];
  top_victim_hulls: NameCount[];
  limitations: string[];
  scout_checklist: string[];
  killmails: AuditedKillmailRow[];
  audit_mode?: string;
  compiler_version?: number;
  alliance_kills_count?: number;
  alliance_losses_count?: number;
  hd_core_hulls?: NameCount[];
  qrf_hulls?: NameCount[];
  mainline_hulls?: NameCount[];
  logi_hulls?: NameCount[];
  support_logi_hulls?: NameCount[];
  krab_loss_hulls?: NameCount[];
  doctrine_comps?: DoctrineCompRow[];
  coalition_wings?: CoalitionWingRow[];
  active_hotspots?: NameCount[];
  km_cache_hits?: number;
  home_regions_count?: number;
  cached_from_db?: boolean;
}

interface EveScoutWormhole {
  hub_name: string;
  kspace_system_id: number;
  kspace_system: string;
  kspace_region: string;
  kspace_sec: number;
  in_sig: string;
  out_sig: string;
  wh_type: string;
  max_ship_size: string;
  remaining_hours: number;
  jumps_from_origin: number | null;
  matches_selected_region: boolean;
}

interface IntegrationsConfig {
  sheets_webapp_url: string;
  sheets_auto_open: boolean;
  nexum_base_url: string;
  nexum_api_key: string;
  nexum_map_ids: string[];
  evemetro_api_url: string;
  evemetro_api_key: string;
  evemetro_character_id: string;
  evemetro_corporation_id: string;
  evemetro_alliance_id: string;
  use_shortcuts_default: boolean;
  fleet_ship_size: string;
  skip_crit_eol: boolean;
}

interface EveMetroTestResult {
  ok: boolean;
  access: boolean;
  edge_count: number;
  pochven_systems: number;
  used_ids: string;
  message: string;
}

interface CharacterAffiliationLookup {
  character_name: string;
  character_id: string;
  corporation_id: string;
  alliance_id: string;
}

interface NexumMapSummary {
  id: string;
  name: string;
  scope: string;
}

interface ShortcutSyncSummary {
  total_edges: number;
  nexum_edges: number;
  evescout_edges: number;
  evemetro_edges: number;
  sim_edges: number;
  notes: string[];
}

interface SheetExportResult {
  ok: boolean;
  sheet_url: string;
  tab_name: string;
  message: string;
}

interface UiPrefs {
  fontScalePct: number;
  rowDensity: "compact" | "normal" | "relaxed";
  theme: "midnight" | "oled" | "slate";
  leftColPct: number;
  reconRowPct: number;
  showIntelFeed: boolean;
  collapseShipMetaDefault: boolean;
  npcGreen: number;
  npcAmber: number;
  npcRed: number;
  intelMaxMinutes: number;
}

const DEFAULT_UI_PREFS: UiPrefs = {
  fontScalePct: 100,
  rowDensity: "normal",
  theme: "midnight",
  leftColPct: 52,
  reconRowPct: 60,
  showIntelFeed: true,
  collapseShipMetaDefault: false,
  npcGreen: 250,
  npcAmber: 600,
  npcRed: 1000,
  intelMaxMinutes: 15,
};
const UI_PREFS_STORAGE_KEY = "eve_scouting_ui_prefs_v1";

const DAY_NAMES = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

// DOM Refs — Top Bar
const curSysBadge = document.getElementById("cur-sys-badge")!;
const utcClock = document.getElementById("utc-clock")!;
const scoutMode = document.getElementById("scout-mode") as HTMLSelectElement;
const essKeyFilter = document.getElementById("ess-key-filter") as HTMLSelectElement;
const regionSelect = document.getElementById("region-select") as HTMLSelectElement;
const btnMyRegion = document.getElementById("btn-my-region") as HTMLButtonElement;
const maxJumpsInput = document.getElementById("max-jumps") as HTMLInputElement;
const btnScanRegion = document.getElementById("btn-scan-region") as HTMLButtonElement;
const shortcutPill = document.getElementById("shortcut-pill")!;
const btnSyncChainsTop = document.getElementById("btn-sync-chains-top") as HTMLButtonElement;
const btnToggleInteg = document.getElementById("btn-toggle-integ") as HTMLButtonElement;
const stagingSysInput = document.getElementById("staging-sys-input") as HTMLInputElement;
const jumpRangeSelect = document.getElementById("jump-range-select") as HTMLSelectElement;
const targetSysInput = document.getElementById("target-sys-input") as HTMLInputElement;
const routeFlag = document.getElementById("route-flag") as HTMLSelectElement;
const btnReconSys = document.getElementById("btn-recon-sys") as HTMLButtonElement;
const btnRouteSys = document.getElementById("btn-route-sys") as HTMLButtonElement;

// Integrations Drawer Refs
const integrationsDrawer = document.getElementById("integrations-drawer")!;
const cfgSheetsUrl = document.getElementById("cfg-sheets-url") as HTMLInputElement;
const cfgSheetsAuto = document.getElementById("cfg-sheets-auto") as HTMLInputElement;
const btnCopyCodeGs = document.getElementById("btn-copy-code-gs") as HTMLButtonElement;
const btnTestSheet = document.getElementById("btn-test-sheet") as HTMLButtonElement;
const cfgNexumUrl = document.getElementById("cfg-nexum-url") as HTMLInputElement;
const cfgNexumKey = document.getElementById("cfg-nexum-key") as HTMLInputElement;
const btnFetchNexumMaps = document.getElementById("btn-fetch-nexum-maps") as HTMLButtonElement;
const btnSyncShortcuts = document.getElementById("btn-sync-shortcuts") as HTMLButtonElement;
const btnSimNexum = document.getElementById("btn-sim-nexum") as HTMLButtonElement;
const btnClearSim = document.getElementById("btn-clear-sim") as HTMLButtonElement;
const nexumMapsChips = document.getElementById("nexum-maps-chips")!;
const cfgMetroUrl = document.getElementById("cfg-metro-url") as HTMLInputElement;
const cfgMetroKey = document.getElementById("cfg-metro-key") as HTMLInputElement;
const cfgMetroCharSearch = document.getElementById("cfg-metro-char-search") as HTMLInputElement;
const btnLookupMetroIds = document.getElementById("btn-lookup-metro-ids") as HTMLButtonElement;
const cfgMetroCharId = document.getElementById("cfg-metro-char-id") as HTMLInputElement;
const cfgMetroCorpId = document.getElementById("cfg-metro-corp-id") as HTMLInputElement;
const cfgMetroAllyId = document.getElementById("cfg-metro-ally-id") as HTMLInputElement;
const btnTestMetro = document.getElementById("btn-test-metro") as HTMLButtonElement;
const cfgUseShortcuts = document.getElementById("cfg-use-shortcuts") as HTMLInputElement;
const cfgShipSize = document.getElementById("cfg-ship-size") as HTMLSelectElement;
const cfgSkipCrit = document.getElementById("cfg-skip-crit") as HTMLInputElement;
const btnSaveInteg = document.getElementById("btn-save-integ") as HTMLButtonElement;
const integStatus = document.getElementById("integ-status")!;
const integStatusText = document.getElementById("integ-status-text")!;

// Left Pane Tabs & Views
const leftTabFinder = document.getElementById("left-tab-finder")!;
const leftTabRoute = document.getElementById("left-tab-route")!;
const leftTabObs = document.getElementById("left-tab-obs")!;
const leftTabHubs = document.getElementById("left-tab-hubs")!;
const leftTabWh = document.getElementById("left-tab-wh")!;
const leftTabSettings = document.getElementById("left-tab-settings")!;
const deltaStatusPill = document.getElementById("delta-status-pill")!;
const leftStatus = document.getElementById("left-status")!;
const paneFinder = document.getElementById("pane-finder")!;
const paneRoute = document.getElementById("pane-route")!;
const paneObs = document.getElementById("pane-obs")!;
const paneHubs = document.getElementById("pane-hubs")!;
const paneWh = document.getElementById("pane-wh")!;
const paneSettings = document.getElementById("pane-settings")!;

// Resizable Splitters & Settings Controls
const workspaceEl = document.getElementById("workspace")!;
const rightColEl = document.getElementById("right-col")!;
const splitterCol = document.getElementById("splitter-col")!;
const splitterRow = document.getElementById("splitter-row")!;
const setFontScale = document.getElementById("set-font-scale") as HTMLInputElement;
const setFontVal = document.getElementById("set-font-val")!;
const fontPresetsEl = document.getElementById("font-presets")!;
const setRowDensity = document.getElementById("set-row-density") as HTMLSelectElement;
const setTheme = document.getElementById("set-theme") as HTMLSelectElement;
const setColSplit = document.getElementById("set-col-split") as HTMLInputElement;
const setColVal = document.getElementById("set-col-val")!;
const setRowSplit = document.getElementById("set-row-split") as HTMLInputElement;
const setRowVal = document.getElementById("set-row-val")!;
const setShowIntelFeed = document.getElementById("set-show-intel-feed") as HTMLInputElement;
const setCollapseShipMeta = document.getElementById("set-collapse-ship-meta") as HTMLInputElement;
const setNpcGreen = document.getElementById("set-npc-green") as HTMLInputElement;
const setNpcAmber = document.getElementById("set-npc-amber") as HTMLInputElement;
const setNpcRed = document.getElementById("set-npc-red") as HTMLInputElement;
const setIntelWindow = document.getElementById("set-intel-window") as HTMLSelectElement;
const btnResetUiSettings = document.getElementById("btn-reset-ui-settings") as HTMLButtonElement;

const hubsStatus = document.getElementById("hubs-status")!;
const btnSyncHubs = document.getElementById("btn-sync-hubs") as HTMLButtonElement;
const btnOpenHubsSheet = document.getElementById("btn-open-hubs-sheet") as HTMLButtonElement;
const hubSysInput = document.getElementById("hub-sys") as HTMLInputElement;
const hubOwnerInput = document.getElementById("hub-owner") as HTMLInputElement;
const hubTypeSelect = document.getElementById("hub-type") as HTMLSelectElement;
const hubLySelect = document.getElementById("hub-ly") as HTMLSelectElement;
const hubAnsChk = document.getElementById("hub-ans") as HTMLInputElement;
const hubConfSelect = document.getElementById("hub-conf") as HTMLSelectElement;
const hubNotesInput = document.getElementById("hub-notes") as HTMLInputElement;
const btnSaveHub = document.getElementById("btn-save-hub") as HTMLButtonElement;
const hubsTbody = document.getElementById("hubs-tbody")!;

const essKeyBanner = document.getElementById("ess-key-banner")!;
const regionShipMetaBox = document.getElementById("region-ship-meta")!;
const shipMetaTitle = document.getElementById("ship-meta-title")!;
const shipMetaBody = document.getElementById("ship-meta-body")!;
const btnRefreshShipMeta = document.getElementById("btn-refresh-ship-meta") as HTMLButtonElement;
const btnToggleShipMeta = document.getElementById("btn-toggle-ship-meta") as HTMLButtonElement;
const finderTbody = document.getElementById("finder-tbody")!;
const rtUseShortcuts = document.getElementById("rt-use-shortcuts") as HTMLInputElement;
const rtShipSize = document.getElementById("rt-ship-size") as HTMLSelectElement;
const rtSkipCrit = document.getElementById("rt-skip-crit") as HTMLInputElement;
const btnReroute = document.getElementById("btn-reroute") as HTMLButtonElement;
const routeShortcutBanner = document.getElementById("route-shortcut-banner")!;
const routeSummary = document.getElementById("route-summary")!;
const routeTbody = document.getElementById("route-tbody")!;

const obsSysInput = document.getElementById("obs-sys") as HTMLInputElement;
const obsResInput = document.getElementById("obs-res") as HTMLInputElement;
const obsMainInput = document.getElementById("obs-main") as HTMLInputElement;
const obsNotesInput = document.getElementById("obs-notes") as HTMLInputElement;
const btnAddObs = document.getElementById("btn-add-obs") as HTMLButtonElement;
const obsTbody = document.getElementById("obs-tbody")!;

const whStatus = document.getElementById("wh-status")!;
const btnRefreshWh = document.getElementById("btn-refresh-wh") as HTMLButtonElement;
const whTbody = document.getElementById("wh-tbody")!;

// Right Top Pane — Recon, Alliance, Heatmap & Deep Audit + Google Sheets
const reconTitle = document.getElementById("recon-title")!;
const btnToggleAlliance = document.getElementById("btn-toggle-alliance") as HTMLButtonElement;
const btnDeepAudit = document.getElementById("btn-deep-audit") as HTMLButtonElement;
const btnDeep30d = document.getElementById("btn-deep-30d") as HTMLButtonElement;
const btnAuditSheet = document.getElementById("btn-audit-sheet") as HTMLButtonElement;
const btnCopyBrief = document.getElementById("btn-copy-brief") as HTMLButtonElement;
const btnCopyCsv = document.getElementById("btn-copy-csv") as HTMLButtonElement;
const btnPinCompare = document.getElementById("btn-pin-compare") as HTMLButtonElement;
const btnClearCompare = document.getElementById("btn-clear-compare") as HTMLButtonElement;

const allianceSearchBar = document.getElementById("alliance-search-bar")!;
const allianceQueryInput = document.getElementById("alliance-query-input") as HTMLInputElement;
const btnRunAlliance = document.getElementById("btn-run-alliance") as HTMLButtonElement;

const reconPlaceholder = document.getElementById("recon-placeholder")!;
const reconContent = document.getElementById("recon-content")!;
const rcName = document.getElementById("rc-name")!;
const rcSec = document.getElementById("rc-sec")!;
const rcSovPill = document.getElementById("rc-sov-pill")!;
const btnCompileSovDoctrines = document.getElementById("btn-compile-sov-doctrines") as HTMLButtonElement;
const rcLyPill = document.getElementById("rc-ly-pill")!;
const rcConfPill = document.getElementById("rc-conf-pill")!;
const rcTzPill = document.getElementById("rc-tz-pill")!;
const rcEssVerdict = document.getElementById("rc-ess-verdict")!;
const rcObsBanner = document.getElementById("rc-obs-banner")!;

const rcStat1Val = document.getElementById("rc-stat-1-val")!;
const rcStat1Lbl = document.getElementById("rc-stat-1-lbl")!;
const rcStat2Val = document.getElementById("rc-stat-2-val")!;
const rcStat2Lbl = document.getElementById("rc-stat-2-lbl")!;
const rcStat3Val = document.getElementById("rc-stat-3-val")!;
const rcStat3Lbl = document.getElementById("rc-stat-3-lbl")!;
const rcStat4Val = document.getElementById("rc-stat-4-val")!;
const rcStat4Lbl = document.getElementById("rc-stat-4-lbl")!;

const rcWindows = document.getElementById("rc-windows")!;
const rcResponseHubs = document.getElementById("rc-response-hubs")!;
const rcHmSource = document.getElementById("rc-hm-source")!;
const rcMetaLine = document.getElementById("rc-meta-line")!;
const rcMatrixGrid = document.getElementById("rc-matrix-grid")!;
const rcDtNote = document.getElementById("rc-dt-note")!;
const rcDefenders = document.getElementById("rc-defenders")!;
const rcIntelLines = document.getElementById("rc-intel-lines")!;

const auditCard = document.getElementById("audit-card")!;
const auditHeader = document.getElementById("audit-header")!;
const auditConfPill = document.getElementById("audit-conf-pill")!;
const auditSpan = document.getElementById("audit-span")!;
const sheetStatusBar = document.getElementById("sheet-status-bar")!;
const btnUpgradeDeep30d = document.getElementById("btn-upgrade-deep-30d") as HTMLButtonElement;
const btnRecompileAudit = document.getElementById("btn-recompile-audit") as HTMLButtonElement;
const auditMetrics = document.getElementById("audit-metrics")!;
const auditDoctrines = document.getElementById("audit-doctrines")!;
const auditBreakdowns = document.getElementById("audit-breakdowns")!;
const auditNotes = document.getElementById("audit-notes")!;

const compareCard = document.getElementById("compare-card")!;
const compareBody = document.getElementById("compare-body")!;

// Right Bottom Pane — Intel Feed
const chkHomeOnly = document.getElementById("chk-home-only") as HTMLInputElement;
const chkShowJunk = document.getElementById("chk-show-junk") as HTMLInputElement;
const btnSimIntel = document.getElementById("btn-sim-intel") as HTMLButtonElement;
const btnChannelsCfg = document.getElementById("btn-channels-cfg") as HTMLButtonElement;
const intelConfigDrawer = document.getElementById("intel-config-drawer")!;
const cfgHomeSys = document.getElementById("cfg-home-sys") as HTMLInputElement;
const cfgHomeJumps = document.getElementById("cfg-home-jumps") as HTMLInputElement;
const btnDiscoverChans = document.getElementById("btn-discover-chans") as HTMLButtonElement;
const btnSaveIntelCfg = document.getElementById("btn-save-intel-cfg") as HTMLButtonElement;
const btnClearFeed = document.getElementById("btn-clear-feed") as HTMLButtonElement;
const cfgChanPrefixes = document.getElementById("cfg-chan-prefixes") as HTMLInputElement;
const discoveredChansEl = document.getElementById("discovered-chans")!;
const watchedFilesLine = document.getElementById("watched-files-line")!;
const feedList = document.getElementById("feed-list")!;

// State
let allRegions: CachedRegion[] = [];
let essQuadrants: EssQuadrantInfo[] = [];
let currentSystem = "Unknown";
let homeSystem = "";
let selectedSystemRecon: SystemReconReport | null = null;
let selectedAllianceRecon: AllianceReconReport | null = null;
let latestDeepAudit: DeepAuditReport | null = null;
let pinnedCompareB: SystemReconReport | null = null;
let activeSystemHighlight = "";
let lastFeedRefresh = 0;
let lastRouteDestination = "";
let shipMetaCollapsed = false;
let lastShipMetaRegionId = 0;
let lastFinderRows: ScoutSystemRow[] = [];
let uiPrefs: UiPrefs = { ...DEFAULT_UI_PREFS };


let integConfig: IntegrationsConfig = {
  sheets_webapp_url: "",
  sheets_auto_open: true,
  nexum_base_url: "https://eve-nexum.com",
  nexum_api_key: "",
  nexum_map_ids: [],
  evemetro_api_url: "https://api.evemetro.com/connections",
  evemetro_api_key: "",
  evemetro_character_id: "",
  evemetro_corporation_id: "",
  evemetro_alliance_id: "",
  use_shortcuts_default: true,
  fleet_ship_size: "medium",
  skip_crit_eol: true,
};
let selectedNexumMapIds: string[] = [];

function esc(s: string): string {
  return s
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function setIntegStatus(msg: string, isErr = false) {
  integStatusText.textContent = msg;
  integStatus.classList.toggle("err", isErr);
}

function getEffectiveOrigin(): string {
  if (currentSystem && currentSystem !== "Unknown") return currentSystem;
  if (homeSystem) return homeSystem;
  return "";
}

function getStagingParams(): { stagingSystemName: string | null; jumpRangeLy: number | null } {
  const st = stagingSysInput.value.trim();
  const ly = Number(jumpRangeSelect.value) || 0;
  return {
    stagingSystemName: st.length > 0 ? st : null,
    jumpRangeLy: ly > 0 ? ly : null,
  };
}

async function refreshDeltaStatus() {
  try {
    const st = await invoke<DeltaStatusView>("get_npc_delta_status");
    deltaStatusPill.textContent = st.status_text;
    deltaStatusPill.classList.toggle("live", st.ready);
    deltaStatusPill.title = st.ready
      ? `Local SQLite tray poller has ${st.snapshots_collected} hourly snapshots ready across all regions.`
      : "ESI only provides the current 1-hour NPC kills bucket. The local tray poller records hourly snapshots automatically — once 2 buckets exist, deltas appear for every region.";
  } catch {
    // ignore
  }
}

function updateUtcClock() {
  const d = new Date();
  const hh = String(d.getUTCHours()).padStart(2, "0");
  const mm = String(d.getUTCMinutes()).padStart(2, "0");
  const dow = DAY_NAMES[d.getUTCDay()];
  utcClock.textContent = `UTC ${dow} ${hh}:${mm}`;
}

function renderShortcutPill(summary: ShortcutSyncSummary) {
  const parts: string[] = [];
  if (summary.nexum_edges > 0) parts.push(`Nexum:${summary.nexum_edges}`);
  if (summary.sim_edges > 0) parts.push(`Sim:${summary.sim_edges}`);
  if (summary.evescout_edges > 0) parts.push(`WH:${summary.evescout_edges}`);
  if (summary.evemetro_edges > 0) parts.push(`Metro:${summary.evemetro_edges}`);

  shortcutPill.textContent =
    summary.total_edges > 0 ? `⚡ ${summary.total_edges} Chains` : "⚡ 0 Chains";
  shortcutPill.classList.toggle("live", summary.total_edges > 0);
  shortcutPill.title =
    parts.length > 0
      ? `Active shortcut edges: ${parts.join(" | ")}`
      : "No active wormhole shortcuts synced yet. Click Sync Chains or Integrations.";
}

function switchLeftTab(which: "finder" | "route" | "obs" | "hubs" | "wh" | "settings") {
  leftTabFinder.classList.toggle("active", which === "finder");
  leftTabRoute.classList.toggle("active", which === "route");
  leftTabObs.classList.toggle("active", which === "obs");
  leftTabHubs.classList.toggle("active", which === "hubs");
  leftTabWh.classList.toggle("active", which === "wh");
  leftTabSettings.classList.toggle("active", which === "settings");

  paneFinder.style.display = which === "finder" ? "block" : "none";
  paneRoute.style.display = which === "route" ? "block" : "none";
  paneObs.style.display = which === "obs" ? "block" : "none";
  paneHubs.style.display = which === "hubs" ? "block" : "none";
  paneWh.style.display = which === "wh" ? "block" : "none";
  paneSettings.style.display = which === "settings" ? "block" : "none";

  if (which === "obs") void refreshScoutObservations();
  if (which === "hubs") void refreshRecordedHubs();
}

leftTabFinder.addEventListener("click", () => switchLeftTab("finder"));
leftTabRoute.addEventListener("click", () => switchLeftTab("route"));
leftTabObs.addEventListener("click", () => switchLeftTab("obs"));
leftTabHubs.addEventListener("click", () => switchLeftTab("hubs"));
leftTabWh.addEventListener("click", () => switchLeftTab("wh"));
leftTabSettings.addEventListener("click", () => switchLeftTab("settings"));

// --- UI Settings Persistence & Draggable Splitters ---
function loadUiPrefs(): UiPrefs {
  try {
    const raw = localStorage.getItem(UI_PREFS_STORAGE_KEY);
    if (!raw) return { ...DEFAULT_UI_PREFS };
    const parsed = JSON.parse(raw) as Partial<UiPrefs>;
    return {
      fontScalePct: Math.min(140, Math.max(85, Number(parsed.fontScalePct) || 100)),
      rowDensity:
        parsed.rowDensity === "compact" || parsed.rowDensity === "relaxed"
          ? parsed.rowDensity
          : "normal",
      theme:
        parsed.theme === "oled" || parsed.theme === "slate" ? parsed.theme : "midnight",
      leftColPct: Math.min(75, Math.max(25, Number(parsed.leftColPct) || 52)),
      reconRowPct: Math.min(82, Math.max(20, Number(parsed.reconRowPct) || 60)),
      showIntelFeed: parsed.showIntelFeed !== false,
      collapseShipMetaDefault: parsed.collapseShipMetaDefault === true,
      npcGreen: Math.max(10, Number(parsed.npcGreen) || 250),
      npcAmber: Math.max(50, Number(parsed.npcAmber) || 600),
      npcRed: Math.max(100, Number(parsed.npcRed) || 1000),
      intelMaxMinutes: [5, 10, 15].includes(Number(parsed.intelMaxMinutes))
        ? Number(parsed.intelMaxMinutes)
        : 15,
    };
  } catch {
    return { ...DEFAULT_UI_PREFS };
  }
}

function saveUiPrefs() {
  try {
    localStorage.setItem(UI_PREFS_STORAGE_KEY, JSON.stringify(uiPrefs));
  } catch {
    // ignore storage quota errors
  }
}

function applyUiPrefs(rerenderTable = false) {
  const root = document.documentElement;
  root.style.setProperty("--font-scale", String(uiPrefs.fontScalePct / 100));
  const rowPad =
    uiPrefs.rowDensity === "compact"
      ? "2px"
      : uiPrefs.rowDensity === "relaxed"
      ? "6px"
      : "4px";
  root.style.setProperty("--row-pad", rowPad);
  root.style.setProperty("--left-col-pct", `${uiPrefs.leftColPct}%`);
  root.style.setProperty("--recon-row-pct", `${uiPrefs.reconRowPct}%`);

  if (uiPrefs.theme === "midnight") {
    document.body.removeAttribute("data-theme");
  } else {
    document.body.setAttribute("data-theme", uiPrefs.theme);
  }
  rightColEl.classList.toggle("feed-hidden", !uiPrefs.showIntelFeed);

  // Sync Settings UI inputs
  setFontScale.value = String(uiPrefs.fontScalePct);
  setFontVal.textContent = `${uiPrefs.fontScalePct}%`;
  fontPresetsEl.querySelectorAll("button[data-scale]").forEach((btn) => {
    const sc = Number((btn as HTMLElement).dataset.scale);
    btn.classList.toggle("active-preset", sc === uiPrefs.fontScalePct);
  });
  setRowDensity.value = uiPrefs.rowDensity;
  setTheme.value = uiPrefs.theme;
  setColSplit.value = String(Math.round(uiPrefs.leftColPct));
  setColVal.textContent = `${Math.round(uiPrefs.leftColPct)}%`;
  setRowSplit.value = String(Math.round(uiPrefs.reconRowPct));
  setRowVal.textContent = `${Math.round(uiPrefs.reconRowPct)}%`;
  setShowIntelFeed.checked = uiPrefs.showIntelFeed;
  setCollapseShipMeta.checked = uiPrefs.collapseShipMetaDefault;
  setNpcGreen.value = String(uiPrefs.npcGreen);
  setNpcAmber.value = String(uiPrefs.npcAmber);
  setNpcRed.value = String(uiPrefs.npcRed);
  setIntelWindow.value = String(uiPrefs.intelMaxMinutes);

  if (rerenderTable && lastFinderRows.length > 0) {
    renderFinderTable(lastFinderRows);
  }
}

function wireResizableSplitters() {
  // 1. Vertical splitter (Left Pane <-> Right Column)
  let draggingCol = false;
  splitterCol.addEventListener("pointerdown", (e) => {
    draggingCol = true;
    splitterCol.setPointerCapture(e.pointerId);
    splitterCol.classList.add("dragging");
    document.body.classList.add("resizing-v");
    e.preventDefault();
  });
  splitterCol.addEventListener("pointermove", (e) => {
    if (!draggingCol) return;
    const rect = workspaceEl.getBoundingClientRect();
    if (rect.width <= 0) return;
    const rawPct = ((e.clientX - rect.left) / rect.width) * 100;
    uiPrefs.leftColPct = Math.round(Math.min(75, Math.max(25, rawPct)) * 10) / 10;
    applyUiPrefs(false);
  });
  const endColDrag = (e: PointerEvent) => {
    if (!draggingCol) return;
    draggingCol = false;
    if (splitterCol.hasPointerCapture(e.pointerId)) {
      splitterCol.releasePointerCapture(e.pointerId);
    }
    splitterCol.classList.remove("dragging");
    document.body.classList.remove("resizing-v");
    saveUiPrefs();
  };
  splitterCol.addEventListener("pointerup", endColDrag);
  splitterCol.addEventListener("pointercancel", endColDrag);
  splitterCol.addEventListener("dblclick", () => {
    uiPrefs.leftColPct = DEFAULT_UI_PREFS.leftColPct;
    applyUiPrefs(false);
    saveUiPrefs();
  });

  // 2. Horizontal splitter (Recon <-> Intel Feed)
  let draggingRow = false;
  splitterRow.addEventListener("pointerdown", (e) => {
    draggingRow = true;
    splitterRow.setPointerCapture(e.pointerId);
    splitterRow.classList.add("dragging");
    document.body.classList.add("resizing-h");
    e.preventDefault();
  });
  splitterRow.addEventListener("pointermove", (e) => {
    if (!draggingRow) return;
    const rect = rightColEl.getBoundingClientRect();
    if (rect.height <= 0) return;
    const rawPct = ((e.clientY - rect.top) / rect.height) * 100;
    uiPrefs.reconRowPct = Math.round(Math.min(82, Math.max(20, rawPct)) * 10) / 10;
    applyUiPrefs(false);
  });
  const endRowDrag = (e: PointerEvent) => {
    if (!draggingRow) return;
    draggingRow = false;
    if (splitterRow.hasPointerCapture(e.pointerId)) {
      splitterRow.releasePointerCapture(e.pointerId);
    }
    splitterRow.classList.remove("dragging");
    document.body.classList.remove("resizing-h");
    saveUiPrefs();
  };
  splitterRow.addEventListener("pointerup", endRowDrag);
  splitterRow.addEventListener("pointercancel", endRowDrag);
  splitterRow.addEventListener("dblclick", () => {
    uiPrefs.reconRowPct = DEFAULT_UI_PREFS.reconRowPct;
    applyUiPrefs(false);
    saveUiPrefs();
  });
}

function wireSettingsControls() {
  setFontScale.addEventListener("input", () => {
    uiPrefs.fontScalePct = Number(setFontScale.value) || 100;
    applyUiPrefs(false);
    saveUiPrefs();
  });
  fontPresetsEl.querySelectorAll("button[data-scale]").forEach((btn) => {
    btn.addEventListener("click", () => {
      uiPrefs.fontScalePct = Number((btn as HTMLElement).dataset.scale) || 100;
      applyUiPrefs(false);
      saveUiPrefs();
    });
  });
  setRowDensity.addEventListener("change", () => {
    uiPrefs.rowDensity = setRowDensity.value as UiPrefs["rowDensity"];
    applyUiPrefs(false);
    saveUiPrefs();
  });
  setTheme.addEventListener("change", () => {
    uiPrefs.theme = setTheme.value as UiPrefs["theme"];
    applyUiPrefs(false);
    saveUiPrefs();
  });
  setColSplit.addEventListener("input", () => {
    uiPrefs.leftColPct = Number(setColSplit.value) || 52;
    applyUiPrefs(false);
    saveUiPrefs();
  });
  setRowSplit.addEventListener("input", () => {
    uiPrefs.reconRowPct = Number(setRowSplit.value) || 60;
    applyUiPrefs(false);
    saveUiPrefs();
  });
  setShowIntelFeed.addEventListener("change", () => {
    uiPrefs.showIntelFeed = setShowIntelFeed.checked;
    applyUiPrefs(false);
    saveUiPrefs();
  });
  setCollapseShipMeta.addEventListener("change", () => {
    uiPrefs.collapseShipMetaDefault = setCollapseShipMeta.checked;
    shipMetaCollapsed = uiPrefs.collapseShipMetaDefault;
    shipMetaBody.style.display = shipMetaCollapsed ? "none" : "flex";
    btnToggleShipMeta.textContent = shipMetaCollapsed ? "Show" : "Hide";
    saveUiPrefs();
  });

  const onThresholdChange = () => {
    uiPrefs.npcGreen = Math.max(10, Number(setNpcGreen.value) || 250);
    uiPrefs.npcAmber = Math.max(uiPrefs.npcGreen + 10, Number(setNpcAmber.value) || 600);
    uiPrefs.npcRed = Math.max(uiPrefs.npcAmber + 10, Number(setNpcRed.value) || 1000);
    applyUiPrefs(true);
    saveUiPrefs();
  };
  setNpcGreen.addEventListener("change", onThresholdChange);
  setNpcAmber.addEventListener("change", onThresholdChange);
  setNpcRed.addEventListener("change", onThresholdChange);

  setIntelWindow.addEventListener("change", () => {
    uiPrefs.intelMaxMinutes = Number(setIntelWindow.value) || 15;
    saveUiPrefs();
    void refreshIntelFeed();
  });

  btnResetUiSettings.addEventListener("click", () => {
    uiPrefs = { ...DEFAULT_UI_PREFS };
    shipMetaCollapsed = uiPrefs.collapseShipMetaDefault;
    shipMetaBody.style.display = shipMetaCollapsed ? "none" : "flex";
    btnToggleShipMeta.textContent = shipMetaCollapsed ? "Show" : "Hide";
    applyUiPrefs(true);
    saveUiPrefs();
    void refreshIntelFeed();
  });

  // Keyboard zoom shortcuts (Ctrl +/-/0) adjust crisp CSS text scale instead of blurry browser zoom
  window.addEventListener("keydown", (e) => {
    if (!e.ctrlKey && !e.metaKey) return;
    if (e.key === "=" || e.key === "+") {
      e.preventDefault();
      uiPrefs.fontScalePct = Math.min(140, uiPrefs.fontScalePct + 5);
      applyUiPrefs(false);
      saveUiPrefs();
    } else if (e.key === "-") {
      e.preventDefault();
      uiPrefs.fontScalePct = Math.max(85, uiPrefs.fontScalePct - 5);
      applyUiPrefs(false);
      saveUiPrefs();
    } else if (e.key === "0") {
      e.preventDefault();
      uiPrefs.fontScalePct = 100;
      applyUiPrefs(false);
      saveUiPrefs();
    }
  });
}

// --- 0. Integrations (Google Sheets Bridge + Nexum + EVE Metro) ---
async function loadIntegrationsConfig() {
  try {
    integConfig = await invoke<IntegrationsConfig>("get_integrations_config");
    cfgSheetsUrl.value = integConfig.sheets_webapp_url || "";
    cfgSheetsAuto.checked = integConfig.sheets_auto_open;
    cfgNexumUrl.value = integConfig.nexum_base_url || "https://eve-nexum.com";
    cfgNexumKey.value = integConfig.nexum_api_key || "";
    selectedNexumMapIds = [...(integConfig.nexum_map_ids || [])];
    cfgMetroUrl.value = integConfig.evemetro_api_url || "https://api.evemetro.com/connections";
    cfgMetroKey.value = integConfig.evemetro_api_key || "";
    cfgMetroCharId.value = integConfig.evemetro_character_id || "";
    cfgMetroCorpId.value = integConfig.evemetro_corporation_id || "";
    cfgMetroAllyId.value = integConfig.evemetro_alliance_id || "";
    cfgUseShortcuts.checked = integConfig.use_shortcuts_default;
    cfgShipSize.value = integConfig.fleet_ship_size || "medium";
    cfgSkipCrit.checked = integConfig.skip_crit_eol;

    // Sync Route Ahead toolbar defaults
    rtUseShortcuts.checked = integConfig.use_shortcuts_default;
    rtShipSize.value = integConfig.fleet_ship_size || "medium";
    rtSkipCrit.checked = integConfig.skip_crit_eol;

    const sum = await invoke<ShortcutSyncSummary>("get_shortcut_summary");
    renderShortcutPill(sum);
  } catch {
    // ignore
  }
}

async function saveIntegrationsFromUi(): Promise<IntegrationsConfig> {
  const next: IntegrationsConfig = {
    sheets_webapp_url: cfgSheetsUrl.value.trim(),
    sheets_auto_open: cfgSheetsAuto.checked,
    nexum_base_url: cfgNexumUrl.value.trim() || "https://eve-nexum.com",
    nexum_api_key: cfgNexumKey.value.trim(),
    nexum_map_ids: selectedNexumMapIds,
    evemetro_api_url: cfgMetroUrl.value.trim() || "https://api.evemetro.com/connections",
    evemetro_api_key: cfgMetroKey.value.trim(),
    evemetro_character_id: cfgMetroCharId.value.trim(),
    evemetro_corporation_id: cfgMetroCorpId.value.trim(),
    evemetro_alliance_id: cfgMetroAllyId.value.trim(),
    use_shortcuts_default: cfgUseShortcuts.checked,
    fleet_ship_size: cfgShipSize.value,
    skip_crit_eol: cfgSkipCrit.checked,
  };
  integConfig = await invoke<IntegrationsConfig>("save_integrations_config", { config: next });
  rtUseShortcuts.checked = integConfig.use_shortcuts_default;
  rtShipSize.value = integConfig.fleet_ship_size;
  rtSkipCrit.checked = integConfig.skip_crit_eol;
  return integConfig;
}

btnToggleInteg.addEventListener("click", () => {
  integrationsDrawer.classList.toggle("open");
});

btnSaveInteg.addEventListener("click", async () => {
  try {
    await saveIntegrationsFromUi();
    setIntegStatus("Integrations settings saved to SQLite.");
  } catch (err) {
    setIntegStatus(String(err), true);
  }
});

btnCopyCodeGs.addEventListener("click", async () => {
  try {
    const code = await invoke<string>("get_apps_script_template");
    await writeText(code);
    const prev = btnCopyCodeGs.textContent;
    btnCopyCodeGs.textContent = "Copied!";
    setIntegStatus("Copied Code.gs to clipboard! Paste it into Google Sheets -> Extensions -> Apps Script, then Deploy as Web App.");
    setTimeout(() => (btnCopyCodeGs.textContent = prev || "Copy Code.gs"), 1800);
  } catch (err) {
    setIntegStatus(`Copy error: ${String(err)}`, true);
  }
});

btnTestSheet.addEventListener("click", async () => {
  btnTestSheet.disabled = true;
  setIntegStatus("Testing Google Apps Script Web App connection...");
  try {
    await saveIntegrationsFromUi();
    const res = await invoke<SheetExportResult>("test_google_sheet_bridge", {
      webappUrl: cfgSheetsUrl.value.trim(),
    });
    setIntegStatus(`✓ ${res.message}`);
  } catch (err) {
    setIntegStatus(String(err), true);
  } finally {
    btnTestSheet.disabled = false;
  }
});


btnLookupMetroIds.addEventListener("click", async () => {
  const name = cfgMetroCharSearch.value.trim();
  if (!name) {
    setIntegStatus("Enter an EVE character name in the lookup box first.", true);
    cfgMetroCharSearch.focus();
    return;
  }
  btnLookupMetroIds.disabled = true;
  setIntegStatus(`Looking up ESI Character, Corp & Alliance IDs for '${name}'...`);
  try {
    const res = await invoke<CharacterAffiliationLookup>("lookup_eve_character_ids", {
      characterName: name,
    });
    cfgMetroCharId.value = res.character_id;
    cfgMetroCorpId.value = res.corporation_id;
    cfgMetroAllyId.value = res.alliance_id;
    await saveIntegrationsFromUi();
    setIntegStatus(
      `✓ Filled & saved IDs for ${res.character_name} (Char ${res.character_id}${
        res.corporation_id ? `, Corp ${res.corporation_id}` : ""
      }${res.alliance_id ? `, Ally ${res.alliance_id}` : ""}).`
    );
  } catch (err) {
    setIntegStatus(String(err), true);
  } finally {
    btnLookupMetroIds.disabled = false;
  }
});

btnTestMetro.addEventListener("click", async () => {
  btnTestMetro.disabled = true;
  setIntegStatus("Testing EVE Metro POST /connections (x-api-key + entity IDs)...");
  try {
    await saveIntegrationsFromUi();
    const res = await invoke<EveMetroTestResult>("test_evemetro_bridge", {
      apiUrl: cfgMetroUrl.value.trim() || "https://api.evemetro.com/connections",
      apiKey: cfgMetroKey.value.trim(),
      characterId: cfgMetroCharId.value.trim(),
      corporationId: cfgMetroCorpId.value.trim(),
      allianceId: cfgMetroAllyId.value.trim(),
    });
    setIntegStatus(`✓ ${res.message}`);
  } catch (err) {
    setIntegStatus(String(err), true);
  } finally {
    btnTestMetro.disabled = false;
  }
});

btnFetchNexumMaps.addEventListener("click", async () => {
  btnFetchNexumMaps.disabled = true;
  setIntegStatus("Fetching accessible maps from Nexum /api/v1/maps...");
  try {
    await saveIntegrationsFromUi();
    const maps = await invoke<NexumMapSummary[]>("fetch_nexum_maps", {
      baseUrl: cfgNexumUrl.value.trim() || "https://eve-nexum.com",
      apiKey: cfgNexumKey.value.trim(),
    });
    nexumMapsChips.innerHTML = "";
    if (maps.length === 0) {
      nexumMapsChips.innerHTML = `<span class="muted">No maps returned for this API key.</span>`;
      setIntegStatus("Connected to Nexum, but 0 maps were returned.");
      return;
    }
    for (const m of maps) {
      const chip = document.createElement("span");
      const active = selectedNexumMapIds.includes(m.id);
      chip.className = active ? "chan-chip active" : "chan-chip";
      chip.textContent = `${m.name} (${m.scope})`;
      chip.title = `Map ID: ${m.id} — Click to toggle`;
      chip.onclick = () => {
        const idx = selectedNexumMapIds.indexOf(m.id);
        if (idx >= 0) {
          selectedNexumMapIds.splice(idx, 1);
          chip.classList.remove("active");
        } else {
          selectedNexumMapIds.push(m.id);
          chip.classList.add("active");
        }
      };
      nexumMapsChips.appendChild(chip);
    }
    setIntegStatus(`Found ${maps.length} Nexum maps! Click maps to filter (or leave unselected for all), then click Save & Sync.`);
  } catch (err) {
    setIntegStatus(String(err), true);
  } finally {
    btnFetchNexumMaps.disabled = false;
  }
});

async function runShortcutSync() {
  btnSyncShortcuts.disabled = true;
  btnSyncChainsTop.disabled = true;
  setIntegStatus("Syncing live shortcuts from Nexum + EVE-Scout + EVE Metro...");
  try {
    await saveIntegrationsFromUi();
    const sum = await invoke<ShortcutSyncSummary>("sync_shortcuts_now", {
      includeEvescout: true,
    });
    renderShortcutPill(sum);
    setIntegStatus(sum.notes.join(" | "));
  } catch (err) {
    setIntegStatus(String(err), true);
  } finally {
    btnSyncShortcuts.disabled = false;
    btnSyncChainsTop.disabled = false;
  }
}

btnSyncShortcuts.addEventListener("click", () => void runShortcutSync());
btnSyncChainsTop.addEventListener("click", () => void runShortcutSync());

btnSimNexum.addEventListener("click", async () => {
  try {
    const sum = await invoke<ShortcutSyncSummary>("simulate_nexum_chain");
    renderShortcutPill(sum);
    setIntegStatus(sum.notes.join(" | "));
  } catch (err) {
    setIntegStatus(String(err), true);
  }
});

btnClearSim.addEventListener("click", async () => {
  try {
    const sum = await invoke<ShortcutSyncSummary>("clear_simulated_shortcuts");
    renderShortcutPill(sum);
    setIntegStatus(sum.notes.join(" | "));
  } catch (err) {
    setIntegStatus(String(err), true);
  }
});

// --- 1. Regions, ESS Key Quadrant Filter & Region Scanner ---
async function loadRegionsAndQuadrants() {
  try {
    leftStatus.textContent = "Loading New Eden regions...";
    const [regions, quads] = await Promise.all([
      invoke<CachedRegion[]>("list_eve_regions"),
      invoke<EssQuadrantInfo[]>("get_ess_quadrants"),
    ]);
    allRegions = regions;
    essQuadrants = quads;
    populateRegionDropdown();
    leftStatus.textContent = `${regions.length} regions ready`;
  } catch (err) {
    leftStatus.textContent = `Region error: ${String(err)}`;
  }
}

function populateRegionDropdown() {
  const qFilter = essKeyFilter.value;
  let filtered = allRegions;
  if (qFilter !== "ALL") {
    const qObj = essQuadrants.find((q) => q.quadrant === qFilter);
    if (qObj) {
      const allowed = new Set(qObj.regions.map((r) => r.toLowerCase()));
      filtered = allRegions.filter((r) => allowed.has(r.region_name.toLowerCase()));
      essKeyBanner.classList.add("visible");
      essKeyBanner.innerHTML = `<strong>${esc(qObj.keys)}</strong> (${filtered.length} compatible regions) &mdash; ${esc(qObj.payout_note)}`;
    }
  } else {
    essKeyBanner.classList.remove("visible");
  }

  const prev = regionSelect.value;
  regionSelect.innerHTML = "";
  for (const r of filtered) {
    const opt = document.createElement("option");
    opt.value = String(r.region_id);
    opt.textContent = r.region_name;
    regionSelect.appendChild(opt);
  }

  if (prev && filtered.some((r) => String(r.region_id) === prev)) {
    regionSelect.value = prev;
  } else {
    const pref = filtered.find((r) => r.region_name === "Catch" || r.region_name === "Delve");
    if (pref) regionSelect.value = String(pref.region_id);
  }
}

async function selectMyRegionAndScan() {
  const origin = getEffectiveOrigin();
  if (!origin) {
    leftStatus.textContent = "Set a Home System or jump in EVE so Local detects your system.";
    return;
  }
  try {
    leftStatus.textContent = `Finding region for ${origin}...`;
    const sys = await invoke<CachedSystem>("get_region_for_system", { systemName: origin });
    if (sys.region_id > 0) {
      essKeyFilter.value = "ALL";
      populateRegionDropdown();
      regionSelect.value = String(sys.region_id);
      await runRegionScan(false);
    }
  } catch (err) {
    leftStatus.textContent = String(err);
  }
}

async function loadRegionShipMeta(regionId: number, forceRefresh = false) {
  if (!regionId) return;
  lastShipMetaRegionId = regionId;
  regionShipMetaBox.classList.add("visible");
  const regLabel = regionSelect.selectedOptions[0]?.textContent || `Region ${regionId}`;
  shipMetaTitle.textContent = `Recent Flown Ships (7d zKill — ${regLabel}): Loading...`;
  if (!shipMetaCollapsed) {
    shipMetaBody.innerHTML = `<div class="muted" style="padding:3px 2px;">Querying zKillboard 7-day ship stats for ${esc(regLabel)} and all sov alliances...</div>`;
  }
  btnRefreshShipMeta.disabled = true;

  try {
    const meta = await invoke<RegionShipMetaReport>("get_region_ship_meta", {
      regionId,
      forceRefresh,
    });
    if (lastShipMetaRegionId !== regionId) return;
    renderRegionShipMeta(meta);
  } catch (err) {
    shipMetaTitle.textContent = `Recent Flown Ships (7d zKill — ${regLabel})`;
    shipMetaBody.innerHTML = `<div class="muted" style="color:#ff7b72;">zKillboard meta error: ${esc(String(err))}</div>`;
  } finally {
    btnRefreshShipMeta.disabled = false;
  }
}

function renderRegionShipMeta(meta: RegionShipMetaReport) {
  regionShipMetaBox.classList.add("visible");
  shipMetaTitle.textContent = `Recent Flown Ships (7d zKill — ${meta.region_name} • ${meta.alliances.length} Sov Alliance${meta.alliances.length === 1 ? "" : "s"})`;
  shipMetaBody.style.display = shipMetaCollapsed ? "flex" : "flex";
  if (shipMetaCollapsed) {
    shipMetaBody.style.display = "none";
  }

  const regionShipSet = new Set(meta.region_top_ships_7d.map((s) => s.name.toLowerCase()));
  const fmtChips = (items: NameCount[], highlightOverlap: boolean) => {
    if (!items || items.length === 0) {
      return `<span class="muted">No 7d ship kills</span>`;
    }
    return items
      .slice(0, 7)
      .map((s) => {
        const isOverlap = highlightOverlap && regionShipSet.has(s.name.toLowerCase());
        const cls = isOverlap ? "ship-chip overlap" : "ship-chip";
        const tip = isOverlap
          ? `${s.name}: appears in both ${meta.region_name} AND this alliance's 7d top ships (likely local standing/defense meta)`
          : `${s.name}: ${s.count} appearances in 7d zKillboard stats`;
        return `<span class="${cls}" title="${esc(tip)}">${esc(s.name)}${s.count > 0 ? ` (${s.count})` : ""}</span>`;
      })
      .join("");
  };

  shipMetaBody.innerHTML = "";

  // Row 1: Region-wide 7d top ships
  const regRow = document.createElement("div");
  regRow.className = "ship-meta-row";
  regRow.innerHTML = `
    <div class="ship-meta-left">
      <strong style="color:#58a6ff;white-space:nowrap;">Region (${esc(meta.region_name)}):</strong>
      ${fmtChips(meta.region_top_ships_7d, false)}
    </div>
    <span class="muted" style="font-size:calc(8.5px * var(--font-scale, 1));white-space:nowrap;">${esc(meta.retrieved_utc.split(" ")[1] || "")} UTC</span>
  `;
  shipMetaBody.appendChild(regRow);

  // Rows 2+: All sov-holding alliances in this region
  if (meta.alliances.length === 0) {
    const noneRow = document.createElement("div");
    noneRow.className = "muted";
    noneRow.style.padding = "2px 4px";
    noneRow.textContent = "No player sovereignty alliances in this region (Empire / NPC Null).";
    shipMetaBody.appendChild(noneRow);
    return;
  }

  for (const a of meta.alliances) {
    const row = document.createElement("div");
    row.className = "ship-meta-row";
    const bluePill = a.is_blue ? `<span class="pill pill-blue">BLUE</span>` : "";
    row.innerHTML = `
      <div class="ship-meta-left">
        <strong class="meta-ally-link" style="color:${a.is_blue ? "#79c0ff" : "#ffb3b3"};cursor:pointer;text-decoration:underline;white-space:nowrap;" title="Click to open Alliance Dossier (7x24 UTC heatmap)">${esc(a.alliance_name)}</strong>
        <span class="muted" style="white-space:nowrap;">(${a.sov_system_count} sys • ${a.danger_ratio}% Danger)</span>
        ${bluePill}
        ${fmtChips(a.top_ships_7d, true)}
      </div>
      <div style="display:flex;gap:3px;flex-shrink:0;">
        <button class="btn secondary tiny btn-ally-dossier" title="Open 7x24 UTC Alliance Dossier">Dossier</button>
        <button class="btn purple tiny btn-ally-audit" title="Quick Doctrine Compile (~15s)">Quick</button>
        <button class="btn danger tiny btn-ally-deep30" title="Full Deep 30-Day Dossier: Two-Pass Battle Expansion + Logi + Fit Fingerprinting">30d</button>
      </div>
    `;

    const openDossier = () => {
      void loadAllianceRecon(String(a.alliance_id));
    };
    const openAudit = async (mode: "quick" | "deep") => {
      await loadAllianceRecon(String(a.alliance_id));
      await executeDeepAudit(false, false, mode);
    };

    row.querySelector(".meta-ally-link")?.addEventListener("click", openDossier);
    row.querySelector(".btn-ally-dossier")?.addEventListener("click", openDossier);
    row.querySelector(".btn-ally-audit")?.addEventListener("click", () => void openAudit("quick"));
    row.querySelector(".btn-ally-deep30")?.addEventListener("click", () => void openAudit("deep"));

    shipMetaBody.appendChild(row);
  }
}

async function runRegionScan(forceRefresh = false) {
  const regionId = Number(regionSelect.value);
  if (!regionId) return;
  btnScanRegion.disabled = true;
  switchLeftTab("finder");
  leftStatus.textContent = "Scanning ESI kills, jumps, sov, 3D LY & shortcuts...";

  try {
    const maxJ = Number(maxJumpsInput.value) || 0;
    const { stagingSystemName, jumpRangeLy } = getStagingParams();
    const rows = await invoke<ScoutSystemRow[]>("scan_region_targets", {
      regionId,
      mode: scoutMode.value,
      originSystemName: getEffectiveOrigin(),
      stagingSystemName,
      jumpRangeLy,
      maxJumps: maxJ > 0 ? maxJ : null,
      forceRefresh,
      useShortcuts: rtUseShortcuts.checked,
      fleetShipSize: rtShipSize.value,
      skipCritEol: rtSkipCrit.checked,
    });
    renderFinderTable(rows);
    leftStatus.textContent = `${rows.length} systems ranked (${scoutMode.value.toUpperCase()})`;
    void loadRegionShipMeta(regionId, forceRefresh);
    void refreshDeltaStatus();
  } catch (err) {
    leftStatus.textContent = `Scan error: ${String(err)}`;
  } finally {
    btnScanRegion.disabled = false;
  }
}

function npcColorStyle(npc: number, isBlue: boolean): string {
  if (isBlue) return "color:#79c0ff;font-weight:600;";
  if (npc >= uiPrefs.npcRed) return "color:#ff7b72;font-weight:700;";
  if (npc >= uiPrefs.npcAmber) return "color:#f0c674;font-weight:700;";
  if (npc >= uiPrefs.npcGreen) return "color:#7ee787;font-weight:600;";
  return "color:#8b949e;font-weight:500;";
}

function formatNpcDelta(row: ScoutSystemRow): { label: string; style: string; title: string } {
  if (row.npc_delta_1h === null || row.npc_prev_1h === null) {
    return {
      label: "—",
      style: "color:#6e7681;",
      title:
        "Background tray poller recorded the current ESI hour — deltas populate automatically across all regions on the next hourly rollover",
    };
  }

  const diff = row.npc_delta_1h;
  const prev = row.npc_prev_1h;
  const spanLabel = row.npc_delta_minutes ? `~${row.npc_delta_minutes}m` : "1h";

  if (diff > 0) {
    return {
      label: `+${diff}`,
      style: "color:#3fb950;font-weight:700;",
      title: `NPC/1h rose from ${prev} to ${row.npc_kills_1h} (+${diff} over ${spanLabel}) — active ratting wave`,
    };
  }
  if (diff < 0) {
    const heavyDrop = Math.abs(diff) >= 150;
    return {
      label: `${diff}`,
      style: heavyDrop ? "color:#ff7b72;font-weight:700;" : "color:#e3b341;font-weight:600;",
      title: `NPC/1h dropped from ${prev} to ${row.npc_kills_1h} (${diff} over ${spanLabel}) — wave may have cleared or moved`,
    };
  }
  return {
    label: "0",
    style: "color:#8b949e;",
    title: `Unchanged from previous hourly snapshot (${row.npc_kills_1h}/1h over ${spanLabel})`,
  };
}

function riskPillClass(risk: string): string {
  switch (risk) {
    case "CRITICAL":
      return "pill-hot";
    case "HIGH":
      return "pill-warm";
    case "MED":
      return "pill-cool";
    case "LOW":
      return "pill-ok";
    default:
      return "pill-cold";
  }
}

function essPillClass(heat: string): string {
  switch (heat) {
    case "HOT":
      return "pill-hot";
    case "WARM":
      return "pill-warm";
    case "COOL":
      return "pill-cool";
    case "BLUE":
      return "pill-blue";
    default:
      return "pill-cold";
  }
}

function confPillClass(tier: string): string {
  switch (tier) {
    case "VERIFIED":
    case "HIGH CONFIDENCE":
    case "STATISTICALLY SUPPORTED":
      return "pill-ok";
    case "PROBABLE":
      return "pill-cool";
    case "LOW SAMPLE":
      return "pill-warm";
    default:
      return "pill-cold";
  }
}

function fmtIskM(millions: number): string {
  if (millions >= 1000) return `${(millions / 1000).toFixed(2)}B`;
  return `${millions.toFixed(0)}M`;
}

function renderFinderTable(rows: ScoutSystemRow[]) {
  lastFinderRows = rows;
  finderTbody.innerHTML = "";
  if (rows.length === 0) {
    finderTbody.innerHTML = `<tr><td colspan="11" class="muted" style="padding:16px;text-align:center;">
      No matching systems for this mode &amp; filter. Try switching Mode (ESS / PvP / Home Safety) or increasing Max Jumps.
    </td></tr>`;
    return;
  }

  for (const r of rows) {
    const tr = document.createElement("tr");
    tr.className = `clickable${
      r.system_name.toLowerCase() === activeSystemHighlight.toLowerCase() ? " selected-row" : ""
    }`;

    const secColor =
      r.security_status >= 0.45 ? "#3fb950" : r.security_status > 0.0 ? "#e3b341" : "#ff7b72";

    const sovBadge = r.is_blue_sov
      ? `<span class="pill pill-blue" title="${esc(r.sov_alliance_name)}">BLUE</span>`
      : `<span class="muted" title="${esc(r.sov_alliance_name)}">${esc(r.sov_alliance_name.slice(0, 12))}</span>`;

    const jumpsHtml =
      r.shortcut_jumps !== null
        ? `<strong style="color:#3fb950;" title="Shortcut: ${r.shortcut_jumps}j via ${esc(
            r.shortcut_label
          )} (Direct gates: ${r.jumps_away ?? "?"}j)">${r.shortcut_jumps}j ⚡</strong>`
        : r.jumps_away !== null
        ? `${r.jumps_away}j`
        : "—";

    const lyHtml =
      r.ly_dist !== null
        ? `<span style="color:${r.in_jump_range ? "#3fb950" : "#8b949e"};font-weight:${
            r.in_jump_range ? "700" : "400"
          };">${r.ly_dist.toFixed(1)}</span>`
        : `<span class="muted">—</span>`;

    const extraBadges: string[] = [];
    if (r.intel_count > 0) {
      extraBadges.push(
        `<span style="font-size:calc(8.5px * var(--font-scale, 1));color:#ff7b72;font-weight:700;">⚠ ${r.intel_count} ${esc(
          r.intel_note
        )}</span>`
      );
    }
    if (r.scout_reserve_m !== null && r.scout_reserve_m > 0) {
      const stale = (r.scout_age_hours ?? 99) > 6;
      extraBadges.push(
        `<span style="font-size:calc(8.5px * var(--font-scale, 1));color:${stale ? "#8b949e" : "#3fb950"};font-weight:700;">ESS ${fmtIskM(
          r.scout_reserve_m
        )} (${r.scout_age_hours}h)</span>`
      );
    }

    tr.innerHTML = `
      <td><strong>${esc(r.system_name)}</strong>${
      extraBadges.length ? `<div>${extraBadges.join(" • ")}</div>` : ""
    }</td>
      <td style="color:${secColor};font-weight:600;">${r.security_status.toFixed(1)}</td>
      <td>${sovBadge}</td>
      <td>${jumpsHtml}</td>
      <td>${lyHtml}</td>
      <td style="${npcColorStyle(r.npc_kills_1h, r.is_blue_sov)}" title="Hourly NPC kills (${uiPrefs.npcRed}+ red / ${uiPrefs.npcAmber}+ amber / ${uiPrefs.npcGreen}+ green — adjustable in Settings)">${r.npc_kills_1h}</td>
      ${(() => {
        const d = formatNpcDelta(r);
        return `<td style="${d.style}" title="${esc(d.title)}">${esc(d.label)}</td>`;
      })()}
      <td style="color:${r.ship_kills_1h > 0 ? "#ff7b72" : "#8b949e"};">${r.ship_kills_1h}/${r.pod_kills_1h}</td>
      <td>${r.ship_jumps_1h}</td>
      <td title="${esc(r.response_detail || "No hostile staging recorded nearby — log in Hubs & Staging")}">${
        r.response_eta_pill
          ? `<span class="pill ${riskPillClass(r.response_risk)}">${esc(r.response_eta_pill)}</span>`
          : `<span class="muted">—</span>`
      }</td>
      <td style="text-align:right;white-space:nowrap;">
        <button class="btn secondary tiny btn-row-route" title="Plot Hybrid Route Ahead">Route</button>
      </td>
    `;

    tr.addEventListener("click", (ev) => {
      const target = ev.target as HTMLElement;
      if (target.classList.contains("btn-row-route")) {
        ev.stopPropagation();
        targetSysInput.value = r.system_name;
        void runRouteAhead(r.system_name);
        return;
      }
      activeSystemHighlight = r.system_name;
      targetSysInput.value = r.system_name;
      obsSysInput.value = r.system_name;
      void loadSystemRecon(r.system_name);
      finderTbody.querySelectorAll("tr").forEach((row) => row.classList.remove("selected-row"));
      tr.classList.add("selected-row");
    });

    finderTbody.appendChild(tr);
  }
}

// --- 2. Hybrid Route Ahead (Stargates + Nexum + EVE-Scout + EVE Metro) ---
async function runRouteAhead(destName: string) {
  const origin = getEffectiveOrigin();
  if (!origin) {
    switchLeftTab("route");
    routeSummary.textContent = "Current/Home system unknown. Set a Home System or jump in EVE first.";
    return;
  }
  const dest = destName.trim();
  if (!dest) return;
  lastRouteDestination = dest;

  switchLeftTab("route");
  routeShortcutBanner.classList.remove("visible");
  routeSummary.textContent = `Computing hybrid route (${routeFlag.value}${
    rtUseShortcuts.checked ? " + WH shortcuts" : ""
  }) from ${origin} to ${dest}...`;
  routeTbody.innerHTML = "";

  try {
    const res = await invoke<RouteAheadResult>("get_route_ahead", {
      originName: origin,
      destinationName: dest,
      routeFlag: routeFlag.value,
      useShortcuts: rtUseShortcuts.checked,
      fleetShipSize: rtShipSize.value,
      skipCritEol: rtSkipCrit.checked,
    });

    if (res.used_shortcut) {
      routeShortcutBanner.classList.add("visible");
      routeShortcutBanner.textContent = `⚡ SHORTCUT ACTIVE — ${res.shortcut_summary}`;
    } else {
      routeShortcutBanner.classList.remove("visible");
    }

    routeSummary.textContent = `${res.origin_name} → ${res.destination_name} (${res.total_jumps} jumps total • Direct gates: ${res.direct_gate_jumps}j • ${res.shortcut_summary})`;

    for (const h of res.hops) {
      const tr = document.createElement("tr");
      const isWh = h.hop_kind === "WORMHOLE";
      tr.className = `clickable${isWh ? " wh-hop-row" : ""}`;
      const secColor =
        h.security_status >= 0.45 ? "#3fb950" : h.security_status > 0.0 ? "#e3b341" : "#ff7b72";
      const riskCls =
        h.gatecamp_risk === "HIGH" ? "pill-hot" : h.gatecamp_risk === "MED" ? "pill-warm" : "pill-ok";
      const sovHtml = h.is_blue_sov
        ? `<span class="pill pill-blue">BLUE</span>`
        : `<span class="muted">${esc(h.sov_alliance_name.slice(0, 14))}</span>`;

      const viaHtml = isWh
        ? `<span class="pill pill-purple">${esc(h.shortcut_source || "WH")}</span>`
        : h.shortcut_source === "POCHVEN"
        ? `<span class="pill pill-hot">POCHVEN</span>`
        : h.hop_kind === "START"
        ? `<span class="muted">START</span>`
        : `<span class="muted">Gate</span>`;

      const notesParts: string[] = [];
      if (h.shortcut_detail) {
        notesParts.push(
          `<div style="color:#d2a8ff;font-size:calc(9.5px * var(--font-scale, 1));font-family:Consolas,monospace;">${esc(
            h.shortcut_detail
          )}</div>`
        );
      }
      if (h.hub_proximity_warning) {
        notesParts.push(
          `<div style="color:#f0c674;font-size:calc(9.5px * var(--font-scale, 1));font-weight:700;">${esc(
            h.hub_proximity_warning
          )}</div>`
        );
      }
      for (const a of h.intel_alerts) {
        notesParts.push(
          `<div style="color:#ff7b72;font-size:calc(9.5px * var(--font-scale, 1));font-weight:600;">⚠ ${esc(a)}</div>`
        );
      }

      tr.innerHTML = `
        <td class="muted">${h.hop_index}</td>
        <td><strong>${esc(h.system_name)}</strong></td>
        <td>${viaHtml}</td>
        <td style="color:${secColor};font-weight:600;">${h.security_status.toFixed(1)}</td>
        <td>${sovHtml}</td>
        <td>${h.ship_jumps_1h}</td>
        <td style="color:${h.ship_kills_1h > 0 ? "#ff7b72" : "#8b949e"};">${h.ship_kills_1h}/${h.pod_kills_1h}</td>
        <td><span class="pill ${riskCls}">${esc(h.gatecamp_risk)}</span></td>
        <td>${notesParts.length ? notesParts.join("") : '<span class="muted">—</span>'}</td>
      `;

      tr.addEventListener("click", () => {
        if (h.system_id >= 30000000 && h.system_id < 31000000) {
          targetSysInput.value = h.system_name;
          obsSysInput.value = h.system_name;
          void loadSystemRecon(h.system_name);
        }
      });

      routeTbody.appendChild(tr);
    }
  } catch (err) {
    routeSummary.textContent = `Route error: ${String(err)}`;
  }
}

btnReroute.addEventListener("click", () => {
  const dest = targetSysInput.value.trim() || lastRouteDestination;
  if (dest) void runRouteAhead(dest);
});

// --- 3. Persistent Scout & Agency Observation Log ---
async function refreshScoutObservations() {
  try {
    const list = await invoke<ScoutObservation[]>("list_scout_observations");
    obsTbody.innerHTML = "";
    if (list.length === 0) {
      obsTbody.innerHTML = `<tr><td colspan="7" class="muted" style="padding:14px;text-align:center;">
        No scout or Agency ESS balances logged yet. Use the form above to record verified balances.
      </td></tr>`;
      return;
    }

    const nowSec = Math.floor(Date.now() / 1000);
    for (const o of list) {
      const ageHrs = Math.max(0, (nowSec - o.observed_epoch) / 3600);
      const isOutdated = ageHrs > 6;
      const d = new Date(o.observed_epoch * 1000);
      const timeStr = `${String(d.getUTCMonth() + 1).padStart(2, "0")}-${String(
        d.getUTCDate()
      ).padStart(2, "0")} ${String(d.getUTCHours()).padStart(2, "0")}:${String(
        d.getUTCMinutes()
      ).padStart(2, "0")}`;

      const tr = document.createElement("tr");
      tr.className = "clickable";
      tr.innerHTML = `
        <td class="muted" style="white-space:nowrap;">${timeStr}</td>
        <td><strong>${esc(o.system_name)}</strong><div class="muted" style="font-size:calc(8.5px * var(--font-scale, 1));">${esc(
        o.region_name
      )}</div></td>
        <td style="color:#3fb950;font-weight:700;">${o.reserve_isk_m > 0 ? fmtIskM(o.reserve_isk_m) : "—"}</td>
        <td style="color:#79c0ff;">${o.main_isk_m > 0 ? fmtIskM(o.main_isk_m) : "—"}</td>
        <td><span class="pill ${isOutdated ? "pill-cold" : "pill-ok"}">${
        isOutdated ? `OUTDATED (${ageHrs.toFixed(0)}h)` : "VERIFIED"
      }</span></td>
        <td>${esc(o.notes || "—")}</td>
        <td style="text-align:right;"><button class="btn danger tiny btn-del-obs" data-id="${o.id}">&times;</button></td>
      `;

      tr.addEventListener("click", async (ev) => {
        const target = ev.target as HTMLElement;
        if (target.classList.contains("btn-del-obs")) {
          ev.stopPropagation();
          await invoke("delete_scout_observation", { obsId: o.id });
          await refreshScoutObservations();
          return;
        }
        targetSysInput.value = o.system_name;
        void loadSystemRecon(o.system_name);
      });

      obsTbody.appendChild(tr);
    }
  } catch (err) {
    obsTbody.innerHTML = `<tr><td colspan="7" class="muted" style="color:#ff7b72;">${esc(String(err))}</td></tr>`;
  }
}

btnAddObs.addEventListener("click", async () => {
  const sys = obsSysInput.value.trim();
  if (!sys) return;
  btnAddObs.disabled = true;
  try {
    await invoke("add_scout_observation", {
      systemName: sys,
      reserveIskM: Number(obsResInput.value) || 0,
      mainIskM: Number(obsMainInput.value) || 0,
      observer: "FC / Scout",
      notes: obsNotesInput.value.trim(),
      source: "In-Game / Agency",
    });
    obsResInput.value = "";
    obsMainInput.value = "";
    obsNotesInput.value = "";
    await refreshScoutObservations();
  } finally {
    btnAddObs.disabled = false;
  }
});

// Helper: ensure any Google Sheet URL typed into Integrations is persisted before Sheet actions
async function ensureUnsavedSheetUrlSynced(): Promise<void> {
  const typedUrl = cfgSheetsUrl.value.trim();
  if (typedUrl.startsWith("https://") && typedUrl !== integConfig.sheets_webapp_url.trim()) {
    await saveIntegrationsFromUi();
  }
}

// --- 3B. Recorded Hubs & Staging Directory (Two-Way Google Sheet Sync) ---
function renderHubsTable(list: RecordedHub[]) {
  hubsTbody.innerHTML = "";
  if (list.length === 0) {
    hubsTbody.innerHTML = `<tr><td colspan="8" class="muted" style="padding:14px;text-align:center;">
      No hubs recorded yet. Click <strong>Sync From Sheet</strong> (to auto-create &amp; pull your collaborative 'Hubs &amp; Staging' tab) or add a staging above.
    </td></tr>`;
    return;
  }

  for (const h of list) {
    const tr = document.createElement("tr");
    tr.className = "clickable";
    const typeCls =
      h.hub_type === "Capital Bridge Hub" || h.hub_type === "Capital Umbrella"
        ? "pill-hot"
        : h.hub_type === "Alliance Staging"
        ? "pill-warm"
        : h.hub_type === "Friendly Home"
        ? "pill-blue"
        : h.hub_type === "Standing Fleet Hub"
        ? "pill-purple"
        : "pill-cold";

    const confCls =
      h.confidence === "VERIFIED"
        ? "pill-ok"
        : h.confidence === "PROBABLE"
        ? "pill-cool"
        : "pill-cold";

    tr.innerHTML = `
      <td><strong>${esc(h.system_name)}</strong><div class="muted" style="font-size:calc(8.5px * var(--font-scale, 1));">${esc(
      h.region_name || "—"
    )}</div></td>
      <td>${esc(h.alliance_owner || "—")}</td>
      <td><span class="pill ${typeCls}">${esc(h.hub_type)}</span></td>
      <td>${h.max_jump_ly > 0 ? `<strong>${h.max_jump_ly} LY</strong>` : '<span class="muted">Subcap</span>'}</td>
      <td>${h.has_ansiblex ? '<span class="pill pill-warm">Yes</span>' : '<span class="muted">No</span>'}</td>
      <td><span class="pill ${confCls}">${esc(h.confidence)}</span><div class="muted" style="font-size:calc(8.5px * var(--font-scale, 1));">${esc(
      h.verified_utc || ""
    )}</div></td>
      <td>${esc(h.notes || "—")}</td>
      <td style="text-align:right;"><button class="btn danger tiny btn-del-hub" data-id="${h.id}">&times;</button></td>
    `;

    tr.addEventListener("click", async (ev) => {
      const target = ev.target as HTMLElement;
      if (target.classList.contains("btn-del-hub")) {
        ev.stopPropagation();
        await ensureUnsavedSheetUrlSynced();
        const res = await invoke<HubsSyncResponse>("delete_recorded_hub", {
          hubId: h.id,
          deleteFromSheet: integConfig.sheets_webapp_url.trim().startsWith("https://"),
        });
        hubsStatus.textContent = res.message;
        renderHubsTable(res.hubs);
        return;
      }
      targetSysInput.value = h.system_name;
      void loadSystemRecon(h.system_name);
    });

    hubsTbody.appendChild(tr);
  }
}

async function refreshRecordedHubs() {
  try {
    const list = await invoke<RecordedHub[]>("list_recorded_hubs");
    renderHubsTable(list);
  } catch (err) {
    hubsStatus.textContent = `Hubs error: ${String(err)}`;
  }
}

async function runSyncHubsFromSheet(openSheet: boolean) {
  btnSyncHubs.disabled = true;
  btnOpenHubsSheet.disabled = true;
  hubsStatus.textContent = openSheet
    ? "Syncing 'Hubs & Staging' tab and opening Google Sheet in browser..."
    : "Syncing 'Hubs & Staging' tab from Google Sheet & resolving 3D coords via ESI...";
  try {
    await ensureUnsavedSheetUrlSynced();
    const res = await invoke<HubsSyncResponse>("sync_hubs_from_sheet", {
      openSheet,
    });
    hubsStatus.textContent = res.message;
    renderHubsTable(res.hubs);
  } catch (err) {
    hubsStatus.textContent = String(err);
    if (String(err).includes("not configured")) {
      integrationsDrawer.classList.add("open");
    }
  } finally {
    btnSyncHubs.disabled = false;
    btnOpenHubsSheet.disabled = false;
  }
}

btnSyncHubs.addEventListener("click", () => void runSyncHubsFromSheet(false));
btnOpenHubsSheet.addEventListener("click", () => void runSyncHubsFromSheet(true));

btnSaveHub.addEventListener("click", async () => {
  const sys = hubSysInput.value.trim();
  if (!sys) {
    hubsStatus.textContent = "Enter a solar system name first (e.g. 1DQ1-A or ZXB-VC).";
    hubSysInput.focus();
    return;
  }
  btnSaveHub.disabled = true;
  hubsStatus.textContent = `Saving ${sys} & pushing to Google Sheet...`;
  try {
    await ensureUnsavedSheetUrlSynced();
    const res = await invoke<HubsSyncResponse>("save_recorded_hub", {
      systemName: sys,
      allianceOwner: hubOwnerInput.value.trim(),
      hubType: hubTypeSelect.value,
      maxJumpLy: Number(hubLySelect.value) || 0,
      hasAnsiblex: hubAnsChk.checked,
      confidence: hubConfSelect.value,
      notes: hubNotesInput.value.trim(),
      pushToSheet: true,
    });
    hubSysInput.value = "";
    hubNotesInput.value = "";
    hubsStatus.textContent = res.message;
    renderHubsTable(res.hubs);
  } catch (err) {
    hubsStatus.textContent = String(err);
  } finally {
    btnSaveHub.disabled = false;
  }
});

// --- 4. EVE-Scout Thera & Turnur Wormhole Finder ---
async function refreshWormholes() {
  btnRefreshWh.disabled = true;
  whStatus.textContent = "Fetching live Thera & Turnur wormholes from EVE-Scout...";
  try {
    const regName = regionSelect.selectedOptions[0]?.textContent || null;
    const holes = await invoke<EveScoutWormhole[]>("get_eve_scout_wormholes", {
      originSystemName: getEffectiveOrigin(),
      selectedRegionName: regName,
    });
    const sum = await invoke<ShortcutSyncSummary>("get_shortcut_summary");
    renderShortcutPill(sum);

    whStatus.textContent = `${holes.length} active K-space wormholes (loaded into shortcut router)`;
    whTbody.innerHTML = "";
    if (holes.length === 0) {
      whTbody.innerHTML = `<tr><td colspan="8" class="muted" style="padding:12px;text-align:center;">No active K-space Thera/Turnur connections reported right now.</td></tr>`;
      return;
    }
    for (const h of holes) {
      const tr = document.createElement("tr");
      tr.className = `clickable${h.matches_selected_region ? " selected-row" : ""}`;
      tr.innerHTML = `
        <td><span class="pill ${h.hub_name === "Thera" ? "pill-purple" : "pill-warm"}">${esc(
        h.hub_name
      )}</span></td>
        <td><strong>${esc(h.kspace_system)}</strong></td>
        <td>${esc(h.kspace_region)}${
        h.matches_selected_region ? ' <span class="pill pill-ok">MATCH</span>' : ""
      }</td>
        <td style="font-family:Consolas,monospace;font-size:calc(10px * var(--font-scale, 1));">${esc(h.in_sig)} / ${esc(h.out_sig)}</td>
        <td>${esc(h.wh_type)} • ${esc(h.max_ship_size)}</td>
        <td>${h.remaining_hours > 0 ? `${h.remaining_hours}h` : "—"}</td>
        <td>${h.jumps_from_origin !== null ? `${h.jumps_from_origin}j` : "—"}</td>
        <td style="text-align:right;"><button class="btn secondary tiny btn-wh-rt">Route</button></td>
      `;
      tr.addEventListener("click", (ev) => {
        if ((ev.target as HTMLElement).classList.contains("btn-wh-rt")) {
          ev.stopPropagation();
          targetSysInput.value = h.kspace_system;
          void runRouteAhead(h.kspace_system);
          return;
        }
        targetSysInput.value = h.kspace_system;
        void loadSystemRecon(h.kspace_system);
      });
      whTbody.appendChild(tr);
    }
  } catch (err) {
    whStatus.textContent = `EVE-Scout error: ${String(err)}`;
  } finally {
    btnRefreshWh.disabled = false;
  }
}

btnRefreshWh.addEventListener("click", () => void refreshWormholes());

// --- 5. Target System Recon, 168-Cell 7x24 Heatmap, Alliance Dossier & Deep Audit -> Google Sheet ---
async function loadSystemRecon(systemName: string) {
  const clean = systemName.trim();
  if (!clean) return;
  reconTitle.textContent = `Recon: Loading ${clean}...`;
  auditCard.classList.remove("visible");
  sheetStatusBar.textContent = "";
  latestDeepAudit = null;

  try {
    const { stagingSystemName, jumpRangeLy } = getStagingParams();
    const rep = await invoke<SystemReconReport>("get_system_recon", {
      systemName: clean,
      originSystemName: getEffectiveOrigin(),
      stagingSystemName,
      jumpRangeLy,
    });
    selectedSystemRecon = rep;
    selectedAllianceRecon = null;
    btnDeepAudit.disabled = false;
    btnDeep30d.disabled = !(rep.sov_alliance_id > 0);
    btnAuditSheet.disabled = false;
    btnCopyBrief.disabled = false;
    btnCopyCsv.disabled = false;
    btnPinCompare.disabled = false;
    renderSystemReconCard(rep);
  } catch (err) {
    reconTitle.textContent = `Recon error: ${String(err)}`;
  }
}

async function loadAllianceRecon(query: string) {
  const clean = query.trim();
  if (!clean) return;
  reconTitle.textContent = `Alliance Lookup: ${clean}...`;
  auditCard.classList.remove("visible");
  latestDeepAudit = null;

  try {
    const rep = await invoke<AllianceReconReport>("get_alliance_recon", {
      allianceQuery: clean,
    });
    selectedAllianceRecon = rep;
    selectedSystemRecon = null;
    btnDeepAudit.disabled = false;
    btnDeep30d.disabled = false;
    btnAuditSheet.disabled = false;
    btnCopyBrief.disabled = false;
    btnCopyCsv.disabled = false;
    btnPinCompare.disabled = true;
    renderAllianceReconCard(rep);
  } catch (err) {
    reconTitle.textContent = `Alliance error: ${String(err)}`;
  }
}

function renderMatrix7x24(tz: TimezoneAnalytics) {
  rcHmSource.textContent = tz.heatmap_source;
  rcMetaLine.textContent = `n = ${tz.sample_size.toLocaleString()} • ${tz.retrieved_utc}`;
  rcDtNote.textContent = `${tz.downtime_note} • Peak UTC: ${tz.peak_utc_hours}`;

  const fmtRed = (w: WindowSummary) =>
    w.reduction_pct !== null ? ` (${w.reduction_pct}% drop)` : "";

  rcWindows.innerHTML = `
    <div><span class="muted">Today (${DAY_NAMES[tz.current_utc_dow]}) 2h Prime:</span> <strong style="color:#ff7b72;">${esc(
    tz.today_2h.prime_window
  )}</strong> (${tz.today_2h.prime_kills})</div>
    <div><span class="muted">Today 2h Off-Time:</span> <strong style="color:#3fb950;">${esc(
      tz.today_2h.off_window
    )}</strong> (${tz.today_2h.off_kills})${fmtRed(tz.today_2h)}</div>
    <div><span class="muted">Today 3h Off-Time:</span> <strong style="color:#3fb950;">${esc(
      tz.today_3h.off_window
    )}</strong> (${tz.today_3h.off_kills})${fmtRed(tz.today_3h)}</div>
    <div><span class="muted">7d Avg 2h Off-Time:</span> <strong style="color:#79c0ff;">${esc(
      tz.overall_2h.off_window
    )}</strong>${fmtRed(tz.overall_2h)}</div>
  `;

  let maxCell = 1;
  for (let d = 0; d < 7; d++) {
    for (let h = 0; h < 24; h++) {
      const v = tz.matrix_7x24[d]?.[h] ?? 0;
      if (v > maxCell) maxCell = v;
    }
  }

  rcMatrixGrid.innerHTML = "";
  const corner = document.createElement("div");
  corner.className = "mx-hdr";
  corner.textContent = "UTC";
  rcMatrixGrid.appendChild(corner);

  for (let h = 0; h < 24; h++) {
    const hdr = document.createElement("div");
    hdr.className = `mx-hdr${h === 11 ? " dt" : ""}${h === tz.current_utc_hour ? " now-col" : ""}`;
    hdr.textContent = h % 2 === 0 || h === tz.current_utc_hour || h === 11 ? String(h).padStart(2, "0") : "";
    hdr.title = h === 11 ? "11:00 UTC — EVE Daily Downtime" : `${String(h).padStart(2, "0")}:00 UTC`;
    rcMatrixGrid.appendChild(hdr);
  }

  for (let d = 0; d < 7; d++) {
    const dlbl = document.createElement("div");
    dlbl.className = `mx-day${d === tz.current_utc_dow ? " now-day" : ""}`;
    dlbl.textContent = DAY_NAMES[d];
    rcMatrixGrid.appendChild(dlbl);

    for (let h = 0; h < 24; h++) {
      const val = tz.matrix_7x24[d]?.[h] ?? 0;
      const ratio = val / maxCell;
      const cell = document.createElement("div");
      let cls = "mx-cell";
      if (val > 0) {
        if (ratio >= 0.72) cls += " lvl-4";
        else if (ratio >= 0.42) cls += " lvl-3";
        else if (ratio >= 0.16) cls += " lvl-2";
        else cls += " lvl-1";
      }
      if (h === 11) cls += " dt-cell";
      if (d === tz.current_utc_dow && h === tz.current_utc_hour) cls += " now-cell";
      cell.className = cls;
      cell.title = `${DAY_NAMES[d]} ${String(h).padStart(2, "0")}:00 UTC — ${val} kills${
        d === tz.current_utc_dow && h === tz.current_utc_hour ? " (NOW)" : ""
      }${h === 11 ? " [Downtime]" : ""}`;
      rcMatrixGrid.appendChild(cell);
    }
  }
}

function renderSystemReconCard(rep: SystemReconReport) {
  reconPlaceholder.style.display = "none";
  reconContent.style.display = "block";
  reconTitle.textContent = `System Recon: ${rep.system_name} (${rep.region_name || "New Eden"})`;

  rcName.textContent = rep.system_name;
  rcSec.textContent = `(${rep.security_status.toFixed(1)})${
    rep.ess_quadrant ? ` • ESS-${rep.ess_quadrant}` : ""
  }`;

  rcSovPill.textContent = rep.is_blue_sov ? `BLUE: ${rep.sov_alliance_name}` : rep.sov_alliance_name;
  rcSovPill.className = rep.is_blue_sov ? "pill pill-blue" : "pill pill-hostile";
  if (rep.sov_alliance_id > 0) {
    btnCompileSovDoctrines.style.display = "inline-block";
    btnCompileSovDoctrines.textContent = `Compile ${rep.sov_alliance_name.slice(0, 18)} Doctrines`;
    btnCompileSovDoctrines.onclick = async () => {
      await loadAllianceRecon(String(rep.sov_alliance_id));
      await executeDeepAudit(false, false);
    };
  } else {
    btnCompileSovDoctrines.style.display = "none";
  }

  if (rep.ly_dist !== null && rep.staging_name) {
    rcLyPill.style.display = "inline-block";
    rcLyPill.textContent = `${rep.ly_dist.toFixed(2)} LY from ${rep.staging_name}${
      rep.in_jump_range ? " ✓ IN RANGE" : ""
    }`;
    rcLyPill.className = rep.in_jump_range ? "pill pill-ok" : "pill pill-cold";
  } else {
    rcLyPill.style.display = "none";
  }

  rcConfPill.textContent = rep.tz.confidence_tier;
  rcConfPill.className = `pill ${confPillClass(rep.tz.confidence_tier)}`;

  rcTzPill.textContent = `${rep.tz.timezone_status} (${String(rep.tz.current_utc_hour).padStart(
    2,
    "0"
  )}:00 UTC)`;
  rcTzPill.className =
    rep.tz.timezone_status === "PEAK TIME"
      ? "pill pill-hot"
      : rep.tz.timezone_status === "MODERATE"
      ? "pill pill-warm"
      : "pill pill-ok";

  rcEssVerdict.innerHTML = `<span class="pill ${essPillClass(rep.ess_heat)}">${esc(
    rep.ess_heat
  )}</span> ${esc(rep.ess_verdict)}`;

  if (rep.latest_observation) {
    const o = rep.latest_observation;
    const ageH = Math.max(0, (Date.now() / 1000 - o.observed_epoch) / 3600);
    rcObsBanner.style.display = "block";
    rcObsBanner.style.color = ageH > 6 ? "#8b949e" : "#3fb950";
    rcObsBanner.textContent = `Scout Log (${ageH.toFixed(1)}h ago • ${
      ageH > 6 ? "OUTDATED" : "VERIFIED"
    }): Reserve ${fmtIskM(o.reserve_isk_m)} | Main ${fmtIskM(o.main_isk_m)} ${
      o.notes ? `— ${o.notes}` : ""
    }`;
  } else {
    rcObsBanner.style.display = "none";
  }

  rcStat1Lbl.textContent = "Jumps Away";
  rcStat1Val.textContent = rep.jumps_away !== null ? `${rep.jumps_away}j` : "—";
  rcStat2Lbl.textContent = "NPC Kills / 1h";
  rcStat2Val.textContent = String(rep.npc_kills_1h);
  rcStat3Lbl.textContent = "Ship / Pod / 1h";
  rcStat3Val.textContent = `${rep.ship_kills_1h} / ${rep.pod_kills_1h}`;
  rcStat4Lbl.textContent = "Jumps / 1h";
  rcStat4Val.textContent = String(rep.ship_jumps_1h);

  // Render Nearest Recorded Hostile Response Hubs & Physics-Based ETA
  if (rep.live_intel_override || (rep.nearest_response_hubs && rep.nearest_response_hubs.length > 0)) {
    rcResponseHubs.style.display = "block";
    const liveHtml = rep.live_intel_override
      ? `<div class="live-override-bar">🚨 ${esc(rep.live_intel_override)}</div>`
      : "";
    const rowsHtml = (rep.nearest_response_hubs || [])
      .map((h) => {
        const distStr = `${h.gate_jumps !== null ? `${h.gate_jumps}j` : "—"}${
          h.ly_dist !== null ? ` • ${h.ly_dist.toFixed(1)} LY` : ""
        }`;
        const umbBadge = h.in_umbrella
          ? `<span class="pill pill-hot" style="margin-left:4px;">${esc(h.umbrella_label)}</span>`
          : "";
        return `
          <div class="resp-hub-row">
            <div>
              <strong>${esc(h.hub_system_name)}</strong>
              <span class="muted">(${esc(h.alliance_owner || h.hub_type)})</span>
              ${umbBadge}
              <div class="muted" style="font-size:calc(9px * var(--font-scale, 1));">${distStr} • ${esc(h.confidence)}${
          h.verified_utc ? ` (${esc(h.verified_utc)})` : ""
        }${h.caveat ? ` • ${esc(h.caveat)}` : ""}</div>
            </div>
            <div style="text-align:right;white-space:nowrap;">
              <span class="pill ${riskPillClass(h.risk_level)}">${esc(h.summary_pill)}</span>
              <div class="muted" style="font-size:calc(8.5px * var(--font-scale, 1));">Fast Resp ${h.qrf_eta_min}–${h.qrf_eta_max}m | Fleet ${
          h.fleet_eta_min
        }–${h.fleet_eta_max}m</div>
            </div>
          </div>
        `;
      })
      .join("");
    rcResponseHubs.innerHTML = `
      <div style="font-weight:700;color:#ff7b72;margin-bottom:3px;">Nearest Hostile Response Hubs &amp; Estimated ETA</div>
      ${liveHtml}
      ${rowsHtml}
    `;
  } else if (!rep.is_blue_sov && rep.security_status < 0.45) {
    rcResponseHubs.style.display = "block";
    rcResponseHubs.innerHTML = `<div style="display:flex;justify-content:space-between;align-items:center;">
      <span class="muted">No hostile staging hub recorded near ${esc(rep.system_name)} (${esc(rep.region_name)}).</span>
      <button id="btn-quick-log-hub" class="btn secondary tiny">+ Log Staging Hub</button>
    </div>`;
    const qbtn = document.getElementById("btn-quick-log-hub");
    if (qbtn) {
      qbtn.onclick = () => {
        hubSysInput.value = rep.system_name;
        hubOwnerInput.value = rep.sov_alliance_name;
        switchLeftTab("hubs");
      };
    }
  } else {
    rcResponseHubs.style.display = "none";
  }

  renderMatrix7x24(rep.tz);

  rcDefenders.innerHTML =
    rep.top_defender_ships.length > 0
      ? `<strong>Common Defender Hulls:</strong> ${esc(rep.top_defender_ships.join(", "))}`
      : "<strong>Common Defender Hulls:</strong> No recent zKillboard ship breakdown";

  rcIntelLines.innerHTML =
    rep.recent_intel.length > 0
      ? `<strong>Live Intel:</strong> ${rep.recent_intel.map(esc).join(" | ")}`
      : "";

  renderCompareCard();
}

function renderAllianceReconCard(rep: AllianceReconReport) {
  reconPlaceholder.style.display = "none";
  reconContent.style.display = "block";
  reconTitle.textContent = `Alliance Dossier: ${rep.alliance_name} [${rep.ticker}]`;

  rcName.textContent = `${rep.alliance_name} [${rep.ticker}]`;
  rcSec.textContent = `ID ${rep.alliance_id}`;
  rcSovPill.textContent = rep.is_blue_alliance ? "BLUE ALLIANCE" : "NEUTRAL / HOSTILE";
  rcSovPill.className = rep.is_blue_alliance ? "pill pill-blue" : "pill pill-hostile";
  btnCompileSovDoctrines.style.display = "none";
  rcLyPill.style.display = "none";
  rcObsBanner.style.display = "none";
  rcResponseHubs.style.display = "none";

  rcConfPill.textContent = rep.tz.confidence_tier;
  rcConfPill.className = `pill ${confPillClass(rep.tz.confidence_tier)}`;
  rcTzPill.textContent = `${rep.tz.timezone_status} (${String(rep.tz.current_utc_hour).padStart(
    2,
    "0"
  )}:00 UTC)`;
  rcTzPill.className =
    rep.tz.timezone_status === "PEAK TIME"
      ? "pill pill-hot"
      : rep.tz.timezone_status === "MODERATE"
      ? "pill pill-warm"
      : "pill pill-ok";

  rcEssVerdict.textContent = `Alliance-wide 7×24 activity across all regions (includes deployments & roams, not just home defense).`;

  rcStat1Lbl.textContent = "Sov Systems";
  rcStat1Val.textContent = String(rep.sov_system_count);
  rcStat2Lbl.textContent = "Member Corps";
  rcStat2Val.textContent = String(rep.corp_count);
  rcStat3Lbl.textContent = "Danger Ratio";
  rcStat3Val.textContent = `${rep.zkill_danger_ratio}%`;
  rcStat4Lbl.textContent = "Kills / Losses";
  rcStat4Val.textContent = `${rep.zkill_ships_destroyed.toLocaleString()} / ${rep.zkill_ships_lost.toLocaleString()}`;

  renderMatrix7x24(rep.tz);

  rcDefenders.innerHTML =
    rep.top_ships.length > 0
      ? `<strong>Top Observed Hulls:</strong> ${esc(rep.top_ships.join(", "))}`
      : "<strong>Top Observed Hulls:</strong> None reported";
  rcIntelLines.innerHTML = "";
  compareCard.classList.remove("visible");
}

// --- 6. On-Demand System Deep Audit + Export to Google Sheet ---
function syncAuditButtonsState() {
  const hasTarget = Boolean(selectedSystemRecon || selectedAllianceRecon);
  btnDeepAudit.disabled = !hasTarget;
  btnDeep30d.disabled =
    !selectedAllianceRecon && !(selectedSystemRecon && selectedSystemRecon.sov_alliance_id > 0);
  btnAuditSheet.disabled = !hasTarget;
}

async function executeDeepAudit(
  forcePushSheet: boolean,
  forceRecompile = false,
  auditMode: "quick" | "deep" = "quick"
) {
  // If user clicks "Deep 30d" while viewing a System Recon, switch to its Sov Alliance automatically!
  if (auditMode === "deep" && selectedSystemRecon && !selectedAllianceRecon && selectedSystemRecon.sov_alliance_id > 0) {
    await loadAllianceRecon(String(selectedSystemRecon.sov_alliance_id));
  }

  // Branch A: v3 Full Alliance Doctrine, Fit Fingerprinting & Coalition Compiler (+ optional Google Sheet push)
  if (!selectedSystemRecon && selectedAllianceRecon) {
    const ally = selectedAllianceRecon;
    const label = `${ally.alliance_name} [${ally.ticker}]`;
    const isDeep = auditMode === "deep";
    btnDeepAudit.disabled = true;
    btnDeep30d.disabled = true;
    btnAuditSheet.disabled = true;
    btnRecompileAudit.disabled = true;
    btnUpgradeDeep30d.disabled = true;
    auditCard.classList.add("visible");
    auditCard.scrollIntoView({ behavior: "smooth", block: "nearest" });
    sheetStatusBar.classList.remove("err");
    sheetStatusBar.textContent = "";

    const cachedMatchesMode =
      latestDeepAudit &&
      latestDeepAudit.audit_scope === "ALLIANCE" &&
      latestDeepAudit.system_id === ally.alliance_id &&
      (latestDeepAudit.audit_mode === auditMode ||
        (auditMode === "quick" && latestDeepAudit.audit_mode === "deep"));

    let audit = !forceRecompile && cachedMatchesMode ? latestDeepAudit : null;

    try {
      if (!audit) {
        btnDeepAudit.textContent = isDeep ? "Deep 30d..." : "Compiling...";
        auditHeader.textContent = `ALLIANCE DOCTRINE ENGINE v3 (${isDeep ? "DEEP 30D" : "QUICK"}): ${label} — Initializing...`;
        auditConfPill.textContent = "RUNNING";
        auditSpan.textContent = isDeep
          ? "Scanning 10 kill pages + 5 loss pages, Two-Pass Battle Expansion, ESI ship groups & Fit Fingerprinting..."
          : "Checking local cache / scanning 5 kill pages + 2 loss pages + Fit Fingerprinting...";
        auditMetrics.innerHTML = "";
        auditDoctrines.innerHTML = "";
        auditBreakdowns.innerHTML = "";
        auditNotes.innerHTML = "";

        audit = await invoke<DeepAuditReport>("run_alliance_deep_audit", {
          allianceQuery: String(ally.alliance_id),
          forceRefresh: forceRecompile,
          auditMode,
        });
        latestDeepAudit = audit;
        renderDeepAudit(audit);
      }

      await ensureUnsavedSheetUrlSynced();
      const hasSheetUrl = integConfig.sheets_webapp_url.trim().startsWith("https://");
      if (forcePushSheet || (integConfig.sheets_auto_open && hasSheetUrl)) {
        if (!hasSheetUrl) {
          sheetStatusBar.classList.add("err");
          sheetStatusBar.textContent =
            "Google Sheet Web App URL not set yet — click 'Integrations' above to copy Code.gs and paste your Web App URL.";
          integrationsDrawer.classList.add("open");
          return;
        }
        btnAuditSheet.textContent = "Exporting...";
        sheetStatusBar.textContent = "Pushing v3 Alliance Doctrine Audit (doctrines, fit fingerprints, Logi & Coalition wings) to Google Sheets...";
        const compiledCoreHulls = (
          (audit.hd_core_hulls && audit.hd_core_hulls.length > 0
            ? audit.hd_core_hulls
            : audit.mainline_hulls && audit.mainline_hulls.length > 0
            ? audit.mainline_hulls
            : audit.top_attacker_hulls) || []
        )
          .slice(0, 8)
          .map((h) => `${h.name} (${h.count})`);
        const coalNote =
          (audit.coalition_wings?.length ?? 0) > 0
            ? ` | Coalition Wings: ${(audit.coalition_wings ?? [])
                .slice(0, 3)
                .map((w) => `${w.alliance_name} (${w.top_core_hulls.slice(0, 2).map((h) => h.name).join("/")})`)
                .join(", ")}`
            : "";
        const reconPayload = {
          system_id: ally.alliance_id,
          system_name: label,
          region_name: `Alliance-Wide (${ally.sov_system_count} Sov • ${audit.home_regions_count ?? 0} Home Reg)`,
          security_status: -1.0,
          sov_alliance_name: label,
          is_blue_sov: ally.is_blue_alliance,
          jumps_away: null,
          ly_dist: null,
          npc_kills_1h: 0,
          ship_kills_1h: ally.zkill_ships_destroyed,
          pod_kills_1h: ally.zkill_ships_lost,
          ship_jumps_1h: ally.corp_count,
          ess_heat: `${ally.zkill_danger_ratio}% DNG`,
          ess_verdict: `Doctrines: ${audit.doctrine_comps?.map((c) => `[${c.tier}] ${c.label}`).slice(0, 4).join(" | ") || "See breakdown"}${coalNote}`,
          tz: ally.tz,
          top_defender_ships: compiledCoreHulls.length > 0 ? compiledCoreHulls : ally.top_ships,
        };
        const res = await invoke<SheetExportResult>("export_deep_audit_to_sheet", {
          systemName: `Alliance - ${ally.ticker || ally.alliance_name}`,
          recon: reconPayload,
          audit,
          openInBrowser: true,
        });
        sheetStatusBar.classList.remove("err");
        sheetStatusBar.textContent = `✓ Opened Google Sheet tab '${res.tab_name}' in browser!`;
      }
    } catch (err) {
      if (!audit) {
        auditHeader.textContent = `ALLIANCE DOCTRINE COMPILE FAILED (${label})`;
        auditConfPill.textContent = "ERROR";
        auditSpan.textContent = String(err);
      } else {
        sheetStatusBar.classList.add("err");
        sheetStatusBar.textContent = `Google Sheet export error: ${String(err)}`;
      }
    } finally {
      btnDeepAudit.textContent = "Deep Audit";
      btnAuditSheet.textContent = "Audit → Sheet";
      syncAuditButtonsState();
      btnRecompileAudit.disabled = false;
      btnUpgradeDeep30d.disabled = false;
    }
    return;
  }

  // Branch B: System Deep Audit (+ optional Google Sheet push)
  if (!selectedSystemRecon) return;
  const recon = selectedSystemRecon;
  const sysName = recon.system_name;

  btnDeepAudit.disabled = true;
  btnDeep30d.disabled = true;
  btnAuditSheet.disabled = true;
  auditCard.classList.add("visible");
  auditCard.scrollIntoView({ behavior: "smooth", block: "nearest" });
  sheetStatusBar.classList.remove("err");
  sheetStatusBar.textContent = "";

  let audit =
    !forceRecompile &&
    latestDeepAudit &&
    latestDeepAudit.audit_scope !== "ALLIANCE" &&
    latestDeepAudit.system_id === recon.system_id
      ? latestDeepAudit
      : null;

  try {
    if (!audit) {
      btnDeepAudit.textContent = "Auditing...";
      auditHeader.textContent = `DEEP AUDIT: ${sysName} — Fetching deduplicated killmails from zKillboard + ESI...`;
      auditConfPill.textContent = "RUNNING";
      auditSpan.textContent = "";
      auditMetrics.innerHTML = "";
      auditDoctrines.innerHTML = "";
      auditBreakdowns.innerHTML = "";
      auditNotes.innerHTML = "";

      audit = await invoke<DeepAuditReport>("run_system_deep_audit", {
        systemName: sysName,
      });
      latestDeepAudit = audit;
      renderDeepAudit(audit);
    }

    await ensureUnsavedSheetUrlSynced();
    const hasSheetUrl = integConfig.sheets_webapp_url.trim().startsWith("https://");
    if (forcePushSheet || (integConfig.sheets_auto_open && hasSheetUrl)) {
      if (!hasSheetUrl) {
        sheetStatusBar.classList.add("err");
        sheetStatusBar.textContent =
          "Google Sheet Web App URL not set yet — click 'Integrations' above to copy Code.gs and paste your Web App URL.";
        integrationsDrawer.classList.add("open");
        return;
      }
      btnAuditSheet.textContent = "Exporting...";
      sheetStatusBar.textContent = "Pushing Deep Audit (summary, 7×24 matrix & killmails) to Google Sheets...";
      const res = await invoke<SheetExportResult>("export_deep_audit_to_sheet", {
        systemName: sysName,
        recon,
        audit,
        openInBrowser: true,
      });
      sheetStatusBar.classList.remove("err");
      sheetStatusBar.textContent = `✓ Opened Google Sheet tab '${res.tab_name}' in browser!`;
    }
  } catch (err) {
    if (!audit) {
      auditHeader.textContent = `DEEP AUDIT FAILED (${sysName})`;
      auditConfPill.textContent = "ERROR";
      auditSpan.textContent = String(err);
    } else {
      sheetStatusBar.classList.add("err");
      sheetStatusBar.textContent = `Google Sheet export error: ${String(err)}`;
    }
  } finally {
    btnDeepAudit.textContent = "Deep Audit";
    btnAuditSheet.textContent = "Audit → Sheet";
    syncAuditButtonsState();
  }
}

btnDeepAudit.addEventListener("click", () => void executeDeepAudit(false, false, "quick"));
btnDeep30d.addEventListener("click", () => void executeDeepAudit(false, false, "deep"));
btnAuditSheet.addEventListener("click", () => {
  const mode = latestDeepAudit?.audit_mode === "deep" ? "deep" : "quick";
  void executeDeepAudit(true, false, mode);
});
btnRecompileAudit.addEventListener("click", () => {
  const mode = latestDeepAudit?.audit_mode === "deep" ? "deep" : "quick";
  void executeDeepAudit(false, true, mode);
});
btnUpgradeDeep30d.addEventListener("click", () => void executeDeepAudit(false, true, "deep"));

function renderDeepAudit(rep: DeepAuditReport) {
  const isAlliance = rep.audit_scope === "ALLIANCE";
  const isDeep = rep.audit_mode === "deep";
  auditCard.classList.add("visible");
  btnRecompileAudit.style.display = isAlliance ? "inline-block" : "none";
  btnUpgradeDeep30d.style.display = isAlliance && !isDeep ? "inline-block" : "none";

  const modeBadge = isAlliance ? (isDeep ? "DEEP 30D" : "QUICK") : "";
  const cacheTag = isAlliance && rep.cached_from_db ? " • Cached" : "";
  const kmCacheNote =
    isAlliance && (rep.km_cache_hits ?? 0) > 0
      ? ` • ${rep.km_cache_hits} KMs from local DB`
      : "";

  auditHeader.textContent = isAlliance
    ? `ALLIANCE DOCTRINE ENGINE v3 [${modeBadge}]: ${rep.system_name} (${rep.retrieved_utc}${cacheTag})`
    : `DEEP AUDIT: ${rep.system_name} (${rep.retrieved_utc})`;
  auditConfPill.textContent = rep.confidence_tier;
  auditConfPill.className = `pill ${confPillClass(rep.confidence_tier)}`;
  auditSpan.textContent = `Reconstructed ${rep.estimated_engagements} battles from ${rep.audited_pvp_count} PvP KMs (${rep.oldest_km_utc} → ${rep.newest_km_utc}) • ${rep.total_zkb_fetched} zKB scanned (${rep.npc_kills_excluded} NPC, ${rep.solo_kills_count} solo excl.${kmCacheNote})`;

  if (isAlliance) {
    const kCnt = rep.alliance_kills_count ?? 0;
    const lCnt = rep.alliance_losses_count ?? 0;
    auditMetrics.innerHTML = `
      <div class="stat-box"><div class="stat-val">${rep.unique_pilots}</div><div class="stat-lbl">Unique Alliance Pilots</div></div>
      <div class="stat-box"><div class="stat-val">${rep.estimated_engagements}</div><div class="stat-lbl">Battles (Sys+30m)</div></div>
      <div class="stat-box"><div class="stat-val" style="color:#3fb950;">${kCnt} <span class="muted">/</span> <span style="color:#ff7b72;">${lCnt}</span></div><div class="stat-lbl">Kills / Losses Sampled</div></div>
      <div class="stat-box"><div class="stat-val">${rep.total_isk_b}B</div><div class="stat-lbl">Mean ${rep.mean_isk_m}M / Med ${rep.median_isk_m}M</div></div>
    `;
  } else {
    auditMetrics.innerHTML = `
      <div class="stat-box"><div class="stat-val">${rep.unique_pilots}</div><div class="stat-lbl">Unique Pilots</div></div>
      <div class="stat-box"><div class="stat-val">${rep.estimated_engagements}</div><div class="stat-lbl">Est. Fights (15m)</div></div>
      <div class="stat-box"><div class="stat-val">${rep.kills_last_7d} / ${rep.kills_older}</div><div class="stat-lbl">Last 7d / Older</div></div>
      <div class="stat-box"><div class="stat-val">${rep.total_isk_b}B</div><div class="stat-lbl">Mean ${rep.mean_isk_m}M / Med ${rep.median_isk_m}M</div></div>
    `;
  }

  // Compiled Fleet, Home Defense, Fit Fingerprints, Logi & Coalition Wings (Alliance Compiler v3)
  const comps = rep.doctrine_comps ?? [];
  const wings = rep.coalition_wings ?? [];
  if (isAlliance && (comps.length > 0 || wings.length > 0)) {
    const sections: string[] = [];

    if (comps.length > 0) {
      const compRows = comps
        .map((c) => {
          const tierCls =
            c.tier.includes("DOCTRINE") || c.tier.includes("MAINLINE")
              ? "pill-hot"
              : c.tier.includes("STANDING")
              ? "pill-cool"
              : "pill-warm";
          const hullChips = c.top_hulls
            .map((h) => `<span class="ship-chip overlap">${esc(h.name)} (${h.count})</span>`)
            .join(" ");
          const logiLine =
            c.logi_hulls && c.logi_hulls.length > 0
              ? `<span class="pill pill-logi" style="margin-right:4px;">LOGI</span><span style="color:#7dd3fc;font-size:calc(9.5px * var(--font-scale, 1));">${c.logi_hulls
                  .map((l) => `${esc(l.name)} (${l.count})`)
                  .join(", ")}</span>`
              : "";
          const suppLine =
            c.support_hulls && c.support_hulls.length > 0
              ? `<span class="muted" style="font-size:calc(9px * var(--font-scale, 1));">Support: ${c.support_hulls
                  .map((s) => `${esc(s.name)} (${s.count})`)
                  .join(", ")}</span>`
              : "";
          const fitLine = c.fit_fingerprint
            ? `<div class="fit-fp-line">Fit: ${esc(c.fit_fingerprint)}</div>`
            : "";
          const hdTag =
            (c.hd_engagements ?? 0) > 0
              ? ` • <span style="color:#7ee787;">${c.hd_engagements} HD</span>`
              : "";
          const metaLine = [logiLine, suppLine].filter(Boolean).join(" &nbsp;•&nbsp; ");
          return `
            <div class="doctrine-comp-row" style="flex-direction:column;align-items:stretch;gap:2px;">
              <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;flex-wrap:wrap;">
                <div style="display:flex;flex-wrap:wrap;align-items:center;gap:4px;">
                  <span class="pill ${tierCls}">${esc(c.tier)}</span>
                  <strong>${esc(c.label)}</strong>
                  ${hullChips}
                </div>
                <span class="muted" style="white-space:nowrap;">${c.engagements} battle${c.engagements === 1 ? "" : "s"}${hdTag} • avg ${c.avg_alliance_pilots}p</span>
              </div>
              ${fitLine}
              ${metaLine ? `<div>${metaLine}</div>` : ""}
            </div>
          `;
        })
        .join("");
      sections.push(`
        <div style="font-size:calc(10px * var(--font-scale, 1));font-weight:700;color:#f0c674;margin-bottom:2px;">Formed Doctrines (≥5 Core / ≥3 Caps·T3C·BLOPS), Standing &amp; QRF</div>
        ${compRows}
      `);
    }

    if (wings.length > 0) {
      const wingRows = wings
        .map((w) => {
          const wChips = w.top_core_hulls
            .map((h) => `<span class="ship-chip">${esc(h.name)} (${h.count})</span>`)
            .join(" ");
          return `
            <div class="doctrine-comp-row">
              <div style="display:flex;flex-wrap:wrap;align-items:center;gap:4px;">
                <span class="pill pill-purple">ALLY WING</span>
                <strong>${esc(w.alliance_name)}</strong>
                ${wChips}
              </div>
              <span class="muted" style="white-space:nowrap;">${w.shared_fights} shared battle${w.shared_fights === 1 ? "" : "s"}</span>
            </div>
          `;
        })
        .join("");
      sections.push(`
        <div style="font-size:calc(10px * var(--font-scale, 1));font-weight:700;color:#d2a8ff;margin-top:4px;margin-bottom:2px;">Verified Coalition / Allied Support Wings (&lt;10% Hostile Filter)</div>
        ${wingRows}
      `);
    }

    auditDoctrines.innerHTML = sections.join("");
  } else {
    auditDoctrines.innerHTML = "";
  }

  const renderNameList = (title: string, items: NameCount[], color = "#d2a8ff") => {
    const body =
      items && items.length > 0
        ? items.map((x) => `<div>${esc(x.name)} <strong style="color:#79c0ff;">(${x.count})</strong></div>`).join("")
        : `<div class="muted">None</div>`;
    return `<div class="audit-box"><strong style="color:${color};">${title}</strong><div style="margin-top:3px;">${body}</div></div>`;
  };

  if (isAlliance) {
    const hdOrMain =
      (rep.hd_core_hulls?.length ?? 0) > 0
        ? renderNameList("Home Defense Core DPS", rep.hd_core_hulls ?? [], "#ff7b72")
        : renderNameList("Mainline Core DPS", rep.mainline_hulls ?? [], "#ff7b72");
    auditBreakdowns.innerHTML =
      hdOrMain +
      renderNameList("QRF Core DPS (2–9)", rep.qrf_hulls ?? [], "#f0c674") +
      renderNameList("Logi Wings (Kills+Losses)", rep.logi_hulls ?? [], "#7dd3fc") +
      renderNameList("Tackle / Recon / EWAR", rep.support_logi_hulls ?? [], "#d2a8ff") +
      renderNameList("Common Losses / Krabs", rep.krab_loss_hulls ?? [], "#7ee787") +
      renderNameList("Active Kill Hotspots", rep.active_hotspots ?? [], "#79c0ff");
  } else {
    auditBreakdowns.innerHTML =
      renderNameList("Recurring Attackers", rep.top_attacker_groups) +
      renderNameList("Top Attacker Hulls", rep.top_attacker_hulls) +
      renderNameList("Top Victim Hulls", rep.top_victim_hulls);
  }

  const lims = rep.limitations.map((l) => `<li>${esc(l)}</li>`).join("");
  const checks = rep.scout_checklist.map((c) => `<li>${esc(c)}</li>`).join("");
  auditNotes.innerHTML = `
    <div style="margin-top:4px;"><strong>Methodology &amp; Limitations:</strong><ul class="audit-list">${lims}</ul></div>
    <div style="margin-top:4px;"><strong>Manual Scout Validation Checklist:</strong><ul class="audit-list">${checks}</ul></div>
  `;
}

// --- 7. Copy Discord Brief & Export 168-Cell CSV ---
btnCopyBrief.addEventListener("click", async () => {
  let md = "";
  if (selectedSystemRecon) {
    const r = selectedSystemRecon;
    md = [
      `## EVE FC Recon Brief — ${r.system_name} (${r.region_name}, ${r.security_status.toFixed(1)})`,
      `- **Sov:** ${r.sov_alliance_name}${r.is_blue_sov ? " (BLUE)" : ""}${
        r.ess_quadrant ? ` | **ESS Key Quadrant:** ESS-${r.ess_quadrant}-15/45` : ""
      }`,
      `- **Distance:** ${r.jumps_away !== null ? `${r.jumps_away} jumps` : "N/A"}${
        r.ly_dist !== null && r.staging_name
          ? ` | ${r.ly_dist.toFixed(2)} LY from ${r.staging_name}${r.in_jump_range ? " (IN RANGE)" : ""}`
          : ""
      }`,
      `- **1h ESI Activity:** ${r.npc_kills_1h} NPC kills | ${r.ship_kills_1h} ship / ${r.pod_kills_1h} pod kills | ${r.ship_jumps_1h} jumps`,
      `- **ESS Assessment:** [${r.ess_heat}] ${r.ess_verdict}`,
      `- **Timezone (${r.tz.confidence_tier}, n=${r.tz.sample_size}):** Now = ${r.tz.timezone_status} (${String(
        r.tz.current_utc_hour
      ).padStart(2, "0")}:00 UTC) | Today 2h Prime: ${r.tz.today_2h.prime_window} | Today 2h Off-Time: ${
        r.tz.today_2h.off_window
      }${r.tz.today_2h.reduction_pct !== null ? ` (${r.tz.today_2h.reduction_pct}% drop)` : ""}`,
      r.top_defender_ships.length > 0
        ? `- **Common Defender Hulls:** ${r.top_defender_ships.join(", ")}`
        : "",
      r.latest_observation
        ? `- **Scout / Agency Log:** Reserve ${fmtIskM(r.latest_observation.reserve_isk_m)}, Main ${fmtIskM(
            r.latest_observation.main_isk_m
          )} (${r.latest_observation.notes || "no notes"})`
        : "",
      r.nearest_response_hubs && r.nearest_response_hubs.length > 0
        ? `- **Nearest Hostile Hub & ETA:** ${r.nearest_response_hubs[0].hub_system_name} (${
            r.nearest_response_hubs[0].alliance_owner || r.nearest_response_hubs[0].hub_type
          }) — ${r.nearest_response_hubs[0].summary_pill} | Fast Resp ${
            r.nearest_response_hubs[0].qrf_eta_min
          }–${r.nearest_response_hubs[0].qrf_eta_max}m / Fleet ${
            r.nearest_response_hubs[0].fleet_eta_min
          }–${r.nearest_response_hubs[0].fleet_eta_max}m${
            r.nearest_response_hubs[0].caveat ? ` (${r.nearest_response_hubs[0].caveat})` : ""
          }`
        : "",
      latestDeepAudit && latestDeepAudit.system_id === r.system_id
        ? `- **Deep Audit (${latestDeepAudit.audited_pvp_count} PvP KMs, ${latestDeepAudit.oldest_km_utc} → ${latestDeepAudit.newest_km_utc}):** ${latestDeepAudit.unique_pilots} unique pilots, ~${latestDeepAudit.estimated_engagements} engagements, Median ${latestDeepAudit.median_isk_m}M ISK | Top Attackers: ${latestDeepAudit.top_attacker_groups
            .slice(0, 3)
            .map((g) => `${g.name} (${g.count})`)
            .join(", ")}`
        : "",
      `- **Retrieved:** ${r.tz.retrieved_utc} | *Manual check required: verify live Local, D-Scan, gates & Agency ESS balance before committing.*`,
    ]
      .filter(Boolean)
      .join("\n");
  } else if (selectedAllianceRecon) {
    const a = selectedAllianceRecon;
    md = [
      `## EVE Alliance Recon — ${a.alliance_name} [${a.ticker}] (ID ${a.alliance_id})`,
      `- **Profile:** ${a.sov_system_count} Sov systems | ${a.corp_count} corps | Danger ${a.zkill_danger_ratio}%`,
      `- **Timezone (${a.tz.confidence_tier}, n=${a.tz.sample_size}):** Now = ${a.tz.timezone_status} | Today 2h Prime: ${a.tz.today_2h.prime_window} | Today 2h Off-Time: ${a.tz.today_2h.off_window}`,
      `- **Top 7d Hulls:** ${a.top_ships.join(", ") || "None"}`,
      latestDeepAudit && latestDeepAudit.audit_scope === "ALLIANCE" && latestDeepAudit.system_id === a.alliance_id
        ? [
            `- **Alliance Doctrine Compile (${latestDeepAudit.audited_pvp_count} PvP KMs, ${latestDeepAudit.oldest_km_utc} → ${latestDeepAudit.newest_km_utc}):** ${latestDeepAudit.unique_pilots} active pilots, ${latestDeepAudit.estimated_engagements} fights (${latestDeepAudit.alliance_kills_count ?? 0}K / ${latestDeepAudit.alliance_losses_count ?? 0}L), Median ${latestDeepAudit.median_isk_m}M ISK`,
            (latestDeepAudit.doctrine_comps?.length ?? 0) > 0
              ? `- **Compiled Doctrines:** ${(latestDeepAudit.doctrine_comps ?? []).slice(0, 5).map((c) => `[${c.tier}] ${c.label}${c.fit_fingerprint ? ` (${c.fit_fingerprint})` : ""}${c.logi_hulls && c.logi_hulls.length > 0 ? ` + Logi: ${c.logi_hulls.slice(0, 2).map((l) => l.name).join("/")}` : ""} [${c.engagements}b, avg ${c.avg_alliance_pilots}p]`).join(" | ")}`
              : "",
            (latestDeepAudit.hd_core_hulls?.length ?? 0) > 0
              ? `- **Home Defense Core DPS:** ${(latestDeepAudit.hd_core_hulls ?? []).slice(0, 6).map((h) => `${h.name} (${h.count})`).join(", ")}`
              : "",
            (latestDeepAudit.qrf_hulls?.length ?? 0) > 0
              ? `- **QRF Core DPS (2–9):** ${(latestDeepAudit.qrf_hulls ?? []).slice(0, 5).map((h) => `${h.name} (${h.count})`).join(", ")}`
              : "",
            (latestDeepAudit.coalition_wings?.length ?? 0) > 0
              ? `- **Coalition Support Wings:** ${(latestDeepAudit.coalition_wings ?? []).slice(0, 4).map((w) => `${w.alliance_name}: ${w.top_core_hulls.slice(0, 3).map((h) => h.name).join("/")}`).join(" | ")}`
              : "",
            (latestDeepAudit.active_hotspots?.length ?? 0) > 0
              ? `- **Active Hotspots:** ${(latestDeepAudit.active_hotspots ?? []).slice(0, 5).map((s) => `${s.name} (${s.count})`).join(", ")}`
              : "",
          ].filter(Boolean).join("\n")
        : "",
      `- **Retrieved:** ${a.tz.retrieved_utc}`,
    ]
      .filter(Boolean)
      .join("\n");
  }

  if (md) {
    await writeText(md);
    const prev = btnCopyBrief.textContent;
    btnCopyBrief.textContent = "Copied!";
    setTimeout(() => (btnCopyBrief.textContent = prev || "Brief"), 1400);
  }
});

btnCopyCsv.addEventListener("click", async () => {
  const tz = selectedSystemRecon?.tz || selectedAllianceRecon?.tz;
  if (!tz) return;
  const header = ["Weekday_UTC", ...Array.from({ length: 24 }, (_, h) => `${String(h).padStart(2, "0")}:00`)].join(",");
  const rows = tz.matrix_7x24.map((r, d) => [DAY_NAMES[d], ...r.map(String)].join(","));
  const csv = [header, ...rows].join("\n");
  await writeText(csv);
  const prev = btnCopyCsv.textContent;
  btnCopyCsv.textContent = "CSV Copied!";
  setTimeout(() => (btnCopyCsv.textContent = prev || "CSV"), 1400);
});

// --- 8. Side-by-Side Comparison ---
function renderCompareCard() {
  if (!pinnedCompareB || !selectedSystemRecon) {
    compareCard.classList.remove("visible");
    return;
  }
  const a = selectedSystemRecon;
  const b = pinnedCompareB;
  compareCard.classList.add("visible");
  compareBody.innerHTML = `
    <table style="font-size:calc(10px * var(--font-scale, 1));">
      <tr>
        <th style="position:static;background:transparent;">Metric</th>
        <th style="position:static;background:transparent;color:#58a6ff;">A: ${esc(a.system_name)}</th>
        <th style="position:static;background:transparent;color:#3fb950;">B: ${esc(b.system_name)}</th>
      </tr>
      <tr>
        <td>Jumps / LY / ESS</td>
        <td>${a.jumps_away ?? "—"}j / ${a.ly_dist !== null ? `${a.ly_dist}LY` : "—"} • <strong>${esc(a.ess_heat)}</strong></td>
        <td>${b.jumps_away ?? "—"}j / ${b.ly_dist !== null ? `${b.ly_dist}LY` : "—"} • <strong>${esc(b.ess_heat)}</strong></td>
      </tr>
      <tr>
        <td>NPC / PvP / Traffic (1h)</td>
        <td>${a.npc_kills_1h} / ${a.ship_kills_1h} / ${a.ship_jumps_1h}</td>
        <td>${b.npc_kills_1h} / ${b.ship_kills_1h} / ${b.ship_jumps_1h}</td>
      </tr>
      <tr>
        <td>TZ Now / Today Off-Time</td>
        <td><strong>${esc(a.tz.timezone_status)}</strong> (${esc(a.tz.today_2h.off_window)})</td>
        <td><strong>${esc(b.tz.timezone_status)}</strong> (${esc(b.tz.today_2h.off_window)})</td>
      </tr>
    </table>
  `;
}

btnPinCompare.addEventListener("click", () => {
  if (!selectedSystemRecon) return;
  pinnedCompareB = selectedSystemRecon;
  btnClearCompare.style.display = "inline-block";
  renderCompareCard();
});

btnClearCompare.addEventListener("click", () => {
  pinnedCompareB = null;
  btnClearCompare.style.display = "none";
  compareCard.classList.remove("visible");
});

btnToggleAlliance.addEventListener("click", () => {
  allianceSearchBar.classList.toggle("open");
  if (allianceSearchBar.classList.contains("open")) allianceQueryInput.focus();
});

btnRunAlliance.addEventListener("click", () => void loadAllianceRecon(allianceQueryInput.value));
allianceQueryInput.addEventListener("keydown", (e) => {
  if (e.key === "Enter") void loadAllianceRecon(allianceQueryInput.value);
});

// --- 9. Noise-Filtered Fleet & Alliance Intel Feed ---
async function loadScoutingConfig() {
  try {
    const cfg = await invoke<ScoutingConfigView>("get_scouting_config");
    currentSystem = cfg.current_system || "Unknown";
    homeSystem = cfg.home_system || "";
    curSysBadge.textContent = `SYS: ${currentSystem}${homeSystem ? ` | HOME: ${homeSystem}` : ""}`;
    cfgHomeSys.value = cfg.home_system;
    cfgHomeJumps.value = String(cfg.home_alert_jumps);
    cfgChanPrefixes.value = cfg.watched_channels.join(", ");
    watchedFilesLine.textContent =
      cfg.watched_files.length > 0
        ? `Actively tailing: ${cfg.watched_files.join(", ")}`
        : "Tailing Fleet_*.txt (click Scan Chatlogs to add Alliance Intel channels)";
  } catch {
    // ignore
  }
}

async function discoverChannels() {
  try {
    const list = await invoke<DiscoveredChatChannel[]>("discover_intel_channels");
    discoveredChansEl.innerHTML = "";
    if (list.length === 0) {
      discoveredChansEl.innerHTML =
        '<span class="muted">No EVE Chatlogs found yet. Make sure EVE chat logging is enabled.</span>';
      return;
    }

    const activeSet = new Set(
      cfgChanPrefixes.value
        .split(",")
        .map((s) => s.trim().toLowerCase())
        .filter(Boolean)
    );

    for (const ch of list) {
      const chip = document.createElement("span");
      const isSelected = ch.is_fleet || activeSet.has(ch.channel_prefix.toLowerCase());
      chip.className = isSelected ? "chan-chip active" : "chan-chip";
      chip.textContent = ch.is_fleet ? `${ch.channel_prefix} (Always On)` : ch.channel_prefix;
      chip.title = `Latest file: ${ch.latest_file}`;

      if (!ch.is_fleet) {
        chip.onclick = () => {
          const cur = cfgChanPrefixes.value
            .split(",")
            .map((s) => s.trim())
            .filter(Boolean);
          const idx = cur.findIndex((x) => x.toLowerCase() === ch.channel_prefix.toLowerCase());
          if (idx >= 0) {
            cur.splice(idx, 1);
            chip.classList.remove("active");
          } else {
            cur.push(ch.channel_prefix);
            chip.classList.add("active");
          }
          cfgChanPrefixes.value = cur.join(", ");
        };
      }
      discoveredChansEl.appendChild(chip);
    }
  } catch (err) {
    discoveredChansEl.textContent = String(err);
  }
}

async function refreshIntelFeed() {
  lastFeedRefresh = Date.now();
  try {
    const maxMins = uiPrefs.intelMaxMinutes || 15;
    const reports = await invoke<IntelChatReport[]>("get_intel_feed", {
      includeJunk: chkShowJunk.checked,
      maxAgeMinutes: maxMins,
    });

    const filtered = chkHomeOnly.checked ? reports.filter((r) => r.is_home_threat) : reports;
    feedList.innerHTML = "";
    if (filtered.length === 0) {
      feedList.innerHTML = `<div class="muted" style="padding:8px 0;">
        ${
          chkHomeOnly.checked
            ? "No active Home Safety threats within your alert radius."
            : `No fresh Fleet or Alliance intel in the last ${maxMins}m. Click <strong>Channels / Home</strong> to select channels or <strong>Test</strong> to preview.`
        }
      </div>`;
      return;
    }

    const nowSec = Math.floor(Date.now() / 1000);
    for (const rep of filtered) {
      const ageSec = Math.max(0, nowSec - rep.timestamp_epoch);
      const ageStr = ageSec < 60 ? `${ageSec}s` : `${Math.floor(ageSec / 60)}m`;
      const isStale = ageSec > 600;

      const card = document.createElement("div");
      card.className = `feed-card sev-${rep.severity}${rep.is_home_threat ? " home-threat" : ""}${
        rep.is_junk ? " junk" : ""
      }${isStale ? " stale" : ""}`;

      const tagsHtml = rep.tags
        .map((t) => {
          const cls =
            t === "HOME" || t === "CAMP" || t === "CYNO" || t === "CAP" || t === "ESS"
              ? "pill-hot"
              : t === "CLEAR"
              ? "pill-ok"
              : "pill-warm";
          return `<span class="pill ${cls}" style="margin-right:3px;">${esc(t)}</span>`;
        })
        .join("");

      const sysLinksHtml = rep.systems
        .map(
          (s) =>
            `<strong class="intel-sys-link" data-sys="${esc(
              s
            )}" style="color:#58a6ff;cursor:pointer;text-decoration:underline;margin-right:4px;">${esc(
              s
            )}</strong>`
        )
        .join("");

      const distParts: string[] = [];
      if (rep.jumps_from_current !== null) distParts.push(`${rep.jumps_from_current}j from you`);
      if (rep.jumps_from_home !== null && homeSystem)
        distParts.push(`${rep.jumps_from_home}j from HOME`);

      const hullStr = rep.hulls.length > 0 ? ` • Hulls: ${esc(rep.hulls.join(", "))}` : "";

      card.innerHTML = `
        <div class="feed-top">
          <div>${tagsHtml}${sysLinksHtml}<span class="muted">[${esc(rep.channel_name)}]</span></div>
          <span class="muted" style="white-space:nowrap;">${ageStr} ago${
        distParts.length ? ` • ${distParts.join(" / ")}` : ""
      }</span>
        </div>
        <div class="feed-msg">${esc(rep.raw_message)}</div>
        <div class="feed-meta">Reporter: ${esc(rep.reporter)}${hullStr}</div>
      `;

      card.querySelectorAll(".intel-sys-link").forEach((el) => {
        el.addEventListener("click", () => {
          const s = (el as HTMLElement).dataset.sys;
          if (s) {
            targetSysInput.value = s;
            obsSysInput.value = s;
            void loadSystemRecon(s);
          }
        });
      });

      feedList.appendChild(card);
    }
  } catch (err) {
    feedList.innerHTML = `<div class="muted" style="color:#ff7b72;">${esc(String(err))}</div>`;
  }
}

// --- Event Bindings ---
essKeyFilter.addEventListener("change", () => {
  populateRegionDropdown();
  if (essKeyFilter.value !== "ALL") scoutMode.value = "ess";
});
btnScanRegion.addEventListener("click", () => void runRegionScan(true));
btnRefreshShipMeta.addEventListener("click", () => {
  const rid = Number(regionSelect.value);
  if (rid) void loadRegionShipMeta(rid, true);
});
btnToggleShipMeta.addEventListener("click", () => {
  shipMetaCollapsed = !shipMetaCollapsed;
  shipMetaBody.style.display = shipMetaCollapsed ? "none" : "flex";
  btnToggleShipMeta.textContent = shipMetaCollapsed ? "Show" : "Hide";
});
scoutMode.addEventListener("change", () => void runRegionScan(false));
btnMyRegion.addEventListener("click", () => void selectMyRegionAndScan());
btnReconSys.addEventListener("click", () => void loadSystemRecon(targetSysInput.value));
btnRouteSys.addEventListener("click", () => void runRouteAhead(targetSysInput.value));
targetSysInput.addEventListener("keydown", (e) => {
  if (e.key === "Enter") void loadSystemRecon(targetSysInput.value);
});

btnChannelsCfg.addEventListener("click", () => {
  intelConfigDrawer.classList.toggle("open");
  if (intelConfigDrawer.classList.contains("open")) void discoverChannels();
});
btnDiscoverChans.addEventListener("click", () => void discoverChannels());
btnSaveIntelCfg.addEventListener("click", async () => {
  const chans = cfgChanPrefixes.value
    .split(",")
    .map((s) => s.trim())
    .filter(Boolean);
  await invoke("save_scouting_config", {
    homeSystem: cfgHomeSys.value.trim(),
    homeAlertJumps: Number(cfgHomeJumps.value) || 5,
    watchedChannels: chans,
  });
  await loadScoutingConfig();
  await refreshIntelFeed();
  intelConfigDrawer.classList.remove("open");
});

btnSimIntel.addEventListener("click", async () => {
  await invoke("simulate_intel_chat");
  await refreshIntelFeed();
});
btnClearFeed.addEventListener("click", async () => {
  await invoke("clear_intel_feed");
  await refreshIntelFeed();
});
chkHomeOnly.addEventListener("change", () => void refreshIntelFeed());
chkShowJunk.addEventListener("change", () => void refreshIntelFeed());

listen<string>("eve-system-changed", async (event) => {
  currentSystem = event.payload;
  curSysBadge.textContent = `SYS: ${currentSystem}${homeSystem ? ` | HOME: ${homeSystem}` : ""}`;
  await refreshIntelFeed();
});

listen("eve-intel-chat-event", () => {
  if (Date.now() - lastFeedRefresh > 500) void refreshIntelFeed();
});

listen<AllianceAuditProgressPayload>("alliance-audit-progress", (event) => {
  const p = event.payload;
  const phaseStr = p.phase ? `${p.phase}` : "Compiling";
  auditHeader.textContent = `ALLIANCE DOCTRINE ENGINE v3: ${p.label} — ${phaseStr} (${p.done} / ${p.total})`;
  const pct = p.total > 0 ? Math.round((p.done / p.total) * 100) : 0;
  auditConfPill.textContent = `${pct}%`;
});

setInterval(() => {
  updateUtcClock();
  void refreshIntelFeed();
  void refreshDeltaStatus();
}, 20000);

// --- Startup ---
async function init() {
  uiPrefs = loadUiPrefs();
  shipMetaCollapsed = uiPrefs.collapseShipMetaDefault;
  btnToggleShipMeta.textContent = shipMetaCollapsed ? "Show" : "Hide";
  applyUiPrefs(false);
  wireResizableSplitters();
  wireSettingsControls();
  updateUtcClock();
  void refreshDeltaStatus();
  await loadIntegrationsConfig();
  await loadScoutingConfig();
  await loadRegionsAndQuadrants();
  await refreshScoutObservations();
  await refreshRecordedHubs();
  if (integConfig.sheets_webapp_url.trim().startsWith("https://")) {
    void runSyncHubsFromSheet(false);
  }
  await refreshIntelFeed();
}

void init();
