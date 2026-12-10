import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { check } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";

type Tab = "overview" | "jobs" | "blueprints" | "stockpile" | "wallet" | "accounts";

interface CharacterSummary {
  character_id: number;
  character_name: string;
  expires_at: number;
  added_at: number;
}

interface CharacterOverview {
  character_id: number;
  character_name: string;
  wallet_balance: number;
  mfg_active: number;
  mfg_max: number;
  sci_active: number;
  sci_max: number;
  rxn_active: number;
  rxn_max: number;
  updated_at: number;
}

interface JobView {
  job_id: number;
  character_id: number;
  character_name: string;
  activity_id: number;
  activity_name: string;
  item_name: string;
  runs: number;
  status: string;
  start_date: string;
  end_date: string;
  facility_id: number;
  facility_name: string;
  cost: number;
}

interface BlueprintView {
  item_id: number;
  character_name: string;
  item_name: string;
  is_bpc: boolean;
  material_efficiency: number;
  time_efficiency: number;
  runs: number;
  stack_qty: number;
  location_name: string;
}

interface AssetPoolView {
  type_id: number;
  item_name: string;
  root_location_id: number;
  location_name: string;
  total_quantity: number;
  owners: string;
}

interface JournalView {
  id: number;
  character_name: string;
  date: string;
  ref_type: string;
  amount: number;
  balance: number;
  description: string;
}

interface TransactionView {
  transaction_id: number;
  character_name: string;
  date: string;
  item_name: string;
  quantity: number;
  unit_price: number;
  total_isk: number;
  is_buy: boolean;
}

interface DashboardData {
  total_liquid_isk: number;
  total_mfg_active: number;
  total_mfg_max: number;
  total_sci_active: number;
  total_sci_max: number;
  total_rxn_active: number;
  total_rxn_max: number;
  industry_fees_30d: number;
  broker_and_tax_30d: number;
  characters: CharacterOverview[];
  jobs: JobView[];
  blueprints: BlueprintView[];
  assets: AssetPoolView[];
  journal: JournalView[];
  transactions: TransactionView[];
}

interface SyncReport {
  synced_characters: number;
  resolved_names: number;
  resolved_locations: number;
  warnings: string[];
}

function formatIsk(value: number): string {
  const abs = Math.abs(value);
  const sign = value < 0 ? "-" : "";
  if (abs >= 1_000_000_000) return `${sign}${(abs / 1_000_000_000).toFixed(2)}B ISK`;
  if (abs >= 1_000_000) return `${sign}${(abs / 1_000_000).toFixed(2)}M ISK`;
  return `${sign}${Math.round(abs).toLocaleString()} ISK`;
}

function formatCountdown(endIso: string, nowMs: number): string {
  const diffSec = Math.floor((Date.parse(endIso) - nowMs) / 1000);
  if (Number.isNaN(diffSec)) return endIso;
  if (diffSec <= 0) return "READY";
  const d = Math.floor(diffSec / 86400);
  const h = Math.floor((diffSec % 86400) / 3600);
  const m = Math.floor((diffSec % 3600) / 60);
  if (d > 0) return `${d}d ${h}h ${m}m`;
  if (h > 0) return `${h}h ${m}m`;
  return `${m}m`;
}

function formatShortDate(iso: string): string {
  return iso.replace("T", " ").replace("Z", " UTC");
}

function App() {
  const [tab, setTab] = useState<Tab>("overview");
  const [walletSubTab, setWalletSubTab] = useState<"transactions" | "journal">("transactions");
  const [bpSearch, setBpSearch] = useState("");
  const [bpFilter, setBpFilter] = useState<"all" | "bpo" | "bpc">("all");
  const [assetSearch, setAssetSearch] = useState("");
  const [dashboard, setDashboard] = useState<DashboardData | null>(null);
  const [characters, setCharacters] = useState<CharacterSummary[]>([]);
  const [appVersion, setAppVersion] = useState<string>("");
  const [syncing, setSyncing] = useState(false);
  const [openingIntel, setOpeningIntel] = useState(false);
  const [addingChar, setAddingChar] = useState(false);
  const [updating, setUpdating] = useState(false);
  const [message, setMessage] = useState<string>("");
  const [error, setError] = useState<string>("");
  const [nowMs, setNowMs] = useState<number>(() => Date.now());

  async function loadAll() {
    try {
      const [chars, data] = await Promise.all([
        invoke<CharacterSummary[]>("get_characters"),
        invoke<DashboardData>("get_dashboard_data"),
      ]);
      setCharacters(chars);
      setDashboard(data);
    } catch (err) {
      setError(`Failed to load local data: ${String(err)}`);
    }
  }

  async function handleOpenIntel() {
    setOpeningIntel(true);
    setError("");
    try {
      await invoke("open_intel_window");
    } catch (err) {
      setError(`Failed to open Intel & Scouting window: ${String(err)}`);
    } finally {
      setOpeningIntel(false);
    }
  }

  async function handleSyncNow() {
    setSyncing(true);
    setError("");
    setMessage("Syncing jobs, blueprints, assets, structures, and wallet from EVE ESI...");
    try {
      const report = await invoke<SyncReport>("sync_all_characters");
      await loadAll();
      const summary = `Synced ${report.synced_characters} character(s) (${report.resolved_names} new items, ${report.resolved_locations ?? 0} new locations).`;
      setMessage(summary);
      if (report.warnings.length > 0) {
        setError(report.warnings.join(" | "));
      }
    } catch (err) {
      setMessage("");
      setError(`Sync failed: ${String(err)}`);
    } finally {
      setSyncing(false);
    }
  }

  async function handleAddCharacter() {
    setAddingChar(true);
    setError("");
    setMessage("Browser opened — sign in with EVE SSO to link a character...");
    try {
      const added = await invoke<CharacterSummary>("start_eve_login");
      setMessage(`Linked ${added.character_name}. Click Sync Now to fetch live data.`);
      await loadAll();
    } catch (err) {
      setMessage("");
      setError(String(err));
    } finally {
      setAddingChar(false);
    }
  }

  async function handleRemoveCharacter(id: number, name: string) {
    setError("");
    try {
      await invoke("remove_character", { characterId: id });
      setMessage(`Removed ${name}`);
      await loadAll();
    } catch (err) {
      setError(`Failed to remove character: ${String(err)}`);
    }
  }

  async function handleCheckUpdates() {
    setUpdating(true);
    setError("");
    setMessage("Checking GitHub for updates...");
    try {
      const update = await check();
      if (!update) {
        setMessage(`You are on the latest version (v${appVersion}).`);
        return;
      }
      setMessage(`Downloading v${update.version}...`);
      await update.downloadAndInstall();
      await relaunch();
    } catch (err) {
      setMessage("");
      setError(`Update check failed: ${String(err)}`);
    } finally {
      setUpdating(false);
    }
  }

  useEffect(() => {
    loadAll();
    getVersion().then(setAppVersion).catch(() => {});
    const timer = window.setInterval(() => setNowMs(Date.now()), 30_000);
    return () => window.clearInterval(timer);
  }, []);

  const navBtn = (id: Tab, label: string) => (
    <button
      key={id}
      onClick={() => setTab(id)}
      style={{
        textAlign: "left",
        padding: "0.65rem 0.9rem",
        borderRadius: 6,
        border: "none",
        cursor: "pointer",
        fontWeight: tab === id ? 700 : 500,
        background: tab === id ? "#2563eb" : "transparent",
        color: tab === id ? "#ffffff" : "inherit",
      }}
    >
      {label}
    </button>
  );

  const cardStyle: React.CSSProperties = {
    padding: "1rem",
    borderRadius: 8,
    border: "1px solid #333",
    background: "rgba(255,255,255,0.03)",
  };

  const bpQuery = bpSearch.trim().toLowerCase();
  const filteredBlueprints = (dashboard?.blueprints ?? []).filter((b) => {
    if (bpFilter === "bpo" && b.is_bpc) return false;
    if (bpFilter === "bpc" && !b.is_bpc) return false;
    if (!bpQuery) return true;
    return (
      b.item_name.toLowerCase().includes(bpQuery) ||
      b.character_name.toLowerCase().includes(bpQuery) ||
      b.location_name.toLowerCase().includes(bpQuery)
    );
  });

  const assetQuery = assetSearch.trim().toLowerCase();
  const filteredAssets = (dashboard?.assets ?? []).filter((a) => {
    if (!assetQuery) return true;
    return (
      a.item_name.toLowerCase().includes(assetQuery) ||
      a.location_name.toLowerCase().includes(assetQuery) ||
      a.owners.toLowerCase().includes(assetQuery)
    );
  });

  return (
    <div
      style={{
        display: "flex",
        minHeight: "100vh",
        fontFamily: "system-ui, sans-serif",
      }}
    >
      {/* Sidebar */}
      <aside
        style={{
          width: 220,
          padding: "1.25rem 1rem",
          borderRight: "1px solid #333",
          display: "flex",
          flexDirection: "column",
          gap: "0.4rem",
          flexShrink: 0,
        }}
      >
        <div style={{ marginBottom: "1rem" }}>
          <div style={{ fontWeight: 700, fontSize: "1.1rem" }}>Build My Stuff</div>
          <div style={{ fontSize: "0.8rem", opacity: 0.6 }}>
            {appVersion ? `v${appVersion}` : ""} • {characters.length} alt(s)
          </div>
        </div>

        {navBtn("overview", "Overview & Slots")}
        {navBtn("jobs", `Active Jobs (${dashboard?.jobs?.length ?? 0})`)}
        {navBtn("blueprints", `Blueprints (${dashboard?.blueprints?.length ?? 0})`)}
        {navBtn("stockpile", `Stockpile (${dashboard?.assets?.length ?? 0})`)}
        {navBtn("wallet", "Wallet")}
        {navBtn("accounts", "Accounts & Updates")}

        <div style={{ marginTop: "auto", paddingTop: "1rem", display: "flex", flexDirection: "column", gap: "0.45rem" }}>
          <button
            onClick={handleOpenIntel}
            disabled={openingIntel}
            style={{
              width: "100%",
              padding: "0.65rem",
              fontWeight: 600,
              borderRadius: 6,
              border: "1px solid #d29922",
              background: "rgba(227, 179, 65, 0.16)",
              color: "#f0c674",
              cursor: openingIntel ? "wait" : "pointer",
            }}
          >
            {openingIntel ? "Opening Intel..." : "Intel & Scouting"}
          </button>

          <button
            onClick={handleSyncNow}
            disabled={syncing || characters.length === 0}
            style={{
              width: "100%",
              padding: "0.65rem",
              fontWeight: 600,
              cursor: syncing ? "wait" : "pointer",
            }}
          >
            {syncing ? "Syncing ESI..." : "Sync Now"}
          </button>
        </div>
      </aside>

      {/* Main Content */}
      <main style={{ flex: 1, padding: "1.5rem 2rem", overflowX: "auto" }}>
        {message && (
          <div
            style={{
              padding: "0.7rem 1rem",
              marginBottom: "1rem",
              borderRadius: 6,
              background: "#1e3a2f",
              color: "#d1fae5",
            }}
          >
            {message}
          </div>
        )}

        {error && (
          <div
            style={{
              padding: "0.7rem 1rem",
              marginBottom: "1rem",
              borderRadius: 6,
              background: "#451a1a",
              color: "#fecaca",
            }}
          >
            {error}
          </div>
        )}

        {tab === "overview" && dashboard && (
          <div>
            <h2 style={{ marginTop: 0 }}>Pooled Overview</h2>
            <div
              style={{
                display: "grid",
                gridTemplateColumns: "repeat(auto-fit, minmax(170px, 1fr))",
                gap: "0.85rem",
                marginBottom: "1.5rem",
              }}
            >
              <div style={cardStyle}>
                <div style={{ fontSize: "0.8rem", opacity: 0.7 }}>Total Liquid ISK</div>
                <div style={{ fontSize: "1.35rem", fontWeight: 700, marginTop: 4 }}>
                  {formatIsk(dashboard.total_liquid_isk)}
                </div>
              </div>
              <div style={cardStyle}>
                <div style={{ fontSize: "0.8rem", opacity: 0.7 }}>Manufacturing Slots</div>
                <div style={{ fontSize: "1.35rem", fontWeight: 700, marginTop: 4 }}>
                  {dashboard.total_mfg_active} / {dashboard.total_mfg_max}
                </div>
              </div>
              <div style={cardStyle}>
                <div style={{ fontSize: "0.8rem", opacity: 0.7 }}>Science Slots</div>
                <div style={{ fontSize: "1.35rem", fontWeight: 700, marginTop: 4 }}>
                  {dashboard.total_sci_active} / {dashboard.total_sci_max}
                </div>
              </div>
              <div style={cardStyle}>
                <div style={{ fontSize: "0.8rem", opacity: 0.7 }}>Reaction Slots</div>
                <div style={{ fontSize: "1.35rem", fontWeight: 700, marginTop: 4 }}>
                  {dashboard.total_rxn_active} / {dashboard.total_rxn_max}
                </div>
              </div>
            </div>

            <h3>Per-Character Breakdown</h3>
            {(dashboard.characters?.length ?? 0) === 0 ? (
              <p style={{ opacity: 0.75 }}>
                No characters linked yet. Open <strong>Accounts &amp; Updates</strong> to add your
                first character.
              </p>
            ) : (
              <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "0.92rem" }}>
                <thead>
                  <tr style={{ textAlign: "left", borderBottom: "1px solid #444" }}>
                    <th style={{ padding: "0.5rem" }}>Character</th>
                    <th style={{ padding: "0.5rem" }}>Liquid ISK</th>
                    <th style={{ padding: "0.5rem" }}>Mfg</th>
                    <th style={{ padding: "0.5rem" }}>Science</th>
                    <th style={{ padding: "0.5rem" }}>Reactions</th>
                    <th style={{ padding: "0.5rem" }}>Last Sync</th>
                  </tr>
                </thead>
                <tbody>
                  {(dashboard.characters ?? []).map((c) => (
                    <tr key={c.character_id} style={{ borderBottom: "1px solid #2a2a2a" }}>
                      <td style={{ padding: "0.55rem", fontWeight: 600 }}>{c.character_name}</td>
                      <td style={{ padding: "0.55rem" }}>{formatIsk(c.wallet_balance)}</td>
                      <td style={{ padding: "0.55rem" }}>
                        {c.mfg_active} / {c.mfg_max}
                      </td>
                      <td style={{ padding: "0.55rem" }}>
                        {c.sci_active} / {c.sci_max}
                      </td>
                      <td style={{ padding: "0.55rem" }}>
                        {c.rxn_active} / {c.rxn_max}
                      </td>
                      <td style={{ padding: "0.55rem", opacity: 0.7 }}>
                        {c.updated_at > 0
                          ? new Date(c.updated_at * 1000).toLocaleTimeString()
                          : "Never"}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        )}

        {tab === "jobs" && dashboard && (
          <div>
            <h2 style={{ marginTop: 0 }}>Active Industry Jobs ({dashboard.jobs?.length ?? 0})</h2>
            {(dashboard.jobs?.length ?? 0) === 0 ? (
              <p style={{ opacity: 0.75 }}>
                No active jobs cached. Click <strong>Sync Now</strong> to pull live jobs from ESI.
              </p>
            ) : (
              <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "0.9rem" }}>
                <thead>
                  <tr style={{ textAlign: "left", borderBottom: "1px solid #444" }}>
                    <th style={{ padding: "0.5rem" }}>Character</th>
                    <th style={{ padding: "0.5rem" }}>Activity</th>
                    <th style={{ padding: "0.5rem" }}>Item / Blueprint</th>
                    <th style={{ padding: "0.5rem" }}>Location</th>
                    <th style={{ padding: "0.5rem" }}>Runs</th>
                    <th style={{ padding: "0.5rem" }}>Remaining</th>
                    <th style={{ padding: "0.5rem" }}>Install Fee</th>
                  </tr>
                </thead>
                <tbody>
                  {(dashboard.jobs ?? []).map((j) => {
                    const remaining = formatCountdown(j.end_date, nowMs);
                    const isReady = remaining === "READY" || j.status === "ready";
                    return (
                      <tr key={j.job_id} style={{ borderBottom: "1px solid #2a2a2a" }}>
                        <td style={{ padding: "0.5rem" }}>{j.character_name}</td>
                        <td style={{ padding: "0.5rem" }}>{j.activity_name}</td>
                        <td style={{ padding: "0.5rem", fontWeight: 600 }}>{j.item_name}</td>
                        <td style={{ padding: "0.5rem", opacity: 0.85 }}>{j.facility_name}</td>
                        <td style={{ padding: "0.5rem" }}>{j.runs}</td>
                        <td
                          style={{
                            padding: "0.5rem",
                            fontWeight: isReady ? 700 : 500,
                            color: isReady ? "#4ade80" : "inherit",
                          }}
                        >
                          {remaining}
                        </td>
                        <td style={{ padding: "0.5rem" }}>{formatIsk(j.cost)}</td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            )}
          </div>
        )}

        {tab === "blueprints" && dashboard && (
          <div>
            <h2 style={{ marginTop: 0 }}>Blueprints ({filteredBlueprints.length})</h2>
            <div style={{ display: "flex", gap: "0.6rem", marginBottom: "1rem", flexWrap: "wrap" }}>
              <input
                type="text"
                placeholder="Search blueprint, character, or structure..."
                value={bpSearch}
                onChange={(e) => setBpSearch(e.target.value)}
                style={{ padding: "0.5rem 0.75rem", minWidth: 280 }}
              />
              {(["all", "bpo", "bpc"] as const).map((mode) => (
                <button
                  key={mode}
                  onClick={() => setBpFilter(mode)}
                  style={{ fontWeight: bpFilter === mode ? 700 : 400 }}
                >
                  {mode.toUpperCase()}
                </button>
              ))}
            </div>

            {filteredBlueprints.length === 0 ? (
              <p style={{ opacity: 0.75 }}>
                No matching blueprints. Click <strong>Sync Now</strong> to pull personal BPOs and
                BPCs.
              </p>
            ) : (
              <>
                <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "0.88rem" }}>
                  <thead>
                    <tr style={{ textAlign: "left", borderBottom: "1px solid #444" }}>
                      <th style={{ padding: "0.45rem" }}>Blueprint</th>
                      <th style={{ padding: "0.45rem" }}>Type</th>
                      <th style={{ padding: "0.45rem" }}>ME</th>
                      <th style={{ padding: "0.45rem" }}>TE</th>
                      <th style={{ padding: "0.45rem" }}>Runs</th>
                      <th style={{ padding: "0.45rem" }}>Owner</th>
                      <th style={{ padding: "0.45rem" }}>Location</th>
                    </tr>
                  </thead>
                  <tbody>
                    {filteredBlueprints.slice(0, 300).map((b) => (
                      <tr key={b.item_id} style={{ borderBottom: "1px solid #2a2a2a" }}>
                        <td style={{ padding: "0.45rem", fontWeight: 600 }}>
                          {b.item_name}
                          {b.stack_qty > 1 ? ` (x${b.stack_qty})` : ""}
                        </td>
                        <td
                          style={{
                            padding: "0.45rem",
                            fontWeight: 600,
                            color: b.is_bpc ? "#60a5fa" : "#facc15",
                          }}
                        >
                          {b.is_bpc ? "BPC" : "BPO"}
                        </td>
                        <td style={{ padding: "0.45rem" }}>{b.material_efficiency}%</td>
                        <td style={{ padding: "0.45rem" }}>{b.time_efficiency}%</td>
                        <td style={{ padding: "0.45rem" }}>{b.runs < 0 ? "∞" : b.runs}</td>
                        <td style={{ padding: "0.45rem" }}>{b.character_name}</td>
                        <td style={{ padding: "0.45rem", opacity: 0.85 }}>{b.location_name}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
                {filteredBlueprints.length > 300 && (
                  <p style={{ fontSize: "0.82rem", opacity: 0.7 }}>
                    Showing first 300 of {filteredBlueprints.length} blueprints — use search to
                    filter.
                  </p>
                )}
              </>
            )}
          </div>
        )}

        {tab === "stockpile" && dashboard && (
          <div>
            <h2 style={{ marginTop: 0 }}>Pooled Stockpile ({filteredAssets.length} stacks)</h2>
            <div style={{ marginBottom: "1rem" }}>
              <input
                type="text"
                placeholder="Search mineral, component, structure, or character..."
                value={assetSearch}
                onChange={(e) => setAssetSearch(e.target.value)}
                style={{ padding: "0.5rem 0.75rem", minWidth: 320 }}
              />
            </div>

            {filteredAssets.length === 0 ? (
              <p style={{ opacity: 0.75 }}>
                No assets cached yet. Click <strong>Sync Now</strong> to pull personal hangars and
                containers.
              </p>
            ) : (
              <>
                <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "0.88rem" }}>
                  <thead>
                    <tr style={{ textAlign: "left", borderBottom: "1px solid #444" }}>
                      <th style={{ padding: "0.45rem" }}>Item</th>
                      <th style={{ padding: "0.45rem" }}>Total Qty</th>
                      <th style={{ padding: "0.45rem" }}>Location</th>
                      <th style={{ padding: "0.45rem" }}>Characters</th>
                    </tr>
                  </thead>
                  <tbody>
                    {filteredAssets.slice(0, 300).map((a) => (
                      <tr
                        key={`${a.type_id}-${a.root_location_id}`}
                        style={{ borderBottom: "1px solid #2a2a2a" }}
                      >
                        <td style={{ padding: "0.45rem", fontWeight: 600 }}>{a.item_name}</td>
                        <td style={{ padding: "0.45rem" }}>{a.total_quantity.toLocaleString()}</td>
                        <td style={{ padding: "0.45rem", opacity: 0.85 }}>{a.location_name}</td>
                        <td style={{ padding: "0.45rem", opacity: 0.75 }}>{a.owners}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
                {filteredAssets.length > 300 && (
                  <p style={{ fontSize: "0.82rem", opacity: 0.7 }}>
                    Showing first 300 of {filteredAssets.length} pooled stacks — use search to
                    narrow down.
                  </p>
                )}
              </>
            )}
          </div>
        )}

        {tab === "wallet" && dashboard && (
          <div>
            <h2 style={{ marginTop: 0 }}>Wallet &amp; Overhead</h2>
            <div
              style={{
                display: "grid",
                gridTemplateColumns: "repeat(auto-fit, minmax(190px, 1fr))",
                gap: "0.85rem",
                marginBottom: "1.25rem",
              }}
            >
              <div style={cardStyle}>
                <div style={{ fontSize: "0.8rem", opacity: 0.7 }}>Pooled Liquid ISK</div>
                <div style={{ fontSize: "1.3rem", fontWeight: 700, marginTop: 4 }}>
                  {formatIsk(dashboard.total_liquid_isk)}
                </div>
              </div>
              <div style={cardStyle}>
                <div style={{ fontSize: "0.8rem", opacity: 0.7 }}>30d Industry Job Fees</div>
                <div style={{ fontSize: "1.3rem", fontWeight: 700, marginTop: 4 }}>
                  {formatIsk(dashboard.industry_fees_30d)}
                </div>
              </div>
              <div style={cardStyle}>
                <div style={{ fontSize: "0.8rem", opacity: 0.7 }}>30d Broker &amp; Sales Tax</div>
                <div style={{ fontSize: "1.3rem", fontWeight: 700, marginTop: 4 }}>
                  {formatIsk(dashboard.broker_and_tax_30d)}
                </div>
              </div>
            </div>

            <div style={{ display: "flex", gap: "0.5rem", marginBottom: "1rem" }}>
              <button
                onClick={() => setWalletSubTab("transactions")}
                style={{ fontWeight: walletSubTab === "transactions" ? 700 : 400 }}
              >
                Market Transactions ({dashboard.transactions?.length ?? 0})
              </button>
              <button
                onClick={() => setWalletSubTab("journal")}
                style={{ fontWeight: walletSubTab === "journal" ? 700 : 400 }}
              >
                Wallet Journal ({dashboard.journal?.length ?? 0})
              </button>
            </div>

            {walletSubTab === "transactions" ? (
              <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "0.88rem" }}>
                <thead>
                  <tr style={{ textAlign: "left", borderBottom: "1px solid #444" }}>
                    <th style={{ padding: "0.45rem" }}>Date</th>
                    <th style={{ padding: "0.45rem" }}>Character</th>
                    <th style={{ padding: "0.45rem" }}>Side</th>
                    <th style={{ padding: "0.45rem" }}>Item</th>
                    <th style={{ padding: "0.45rem" }}>Qty</th>
                    <th style={{ padding: "0.45rem" }}>Total</th>
                  </tr>
                </thead>
                <tbody>
                  {(dashboard.transactions ?? []).map((t) => (
                    <tr key={t.transaction_id} style={{ borderBottom: "1px solid #2a2a2a" }}>
                      <td style={{ padding: "0.45rem", opacity: 0.75 }}>{formatShortDate(t.date)}</td>
                      <td style={{ padding: "0.45rem" }}>{t.character_name}</td>
                      <td
                        style={{
                          padding: "0.45rem",
                          fontWeight: 600,
                          color: t.is_buy ? "#f87171" : "#4ade80",
                        }}
                      >
                        {t.is_buy ? "BUY" : "SELL"}
                      </td>
                      <td style={{ padding: "0.45rem" }}>{t.item_name}</td>
                      <td style={{ padding: "0.45rem" }}>{t.quantity.toLocaleString()}</td>
                      <td style={{ padding: "0.45rem" }}>{formatIsk(t.total_isk)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            ) : (
              <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "0.88rem" }}>
                <thead>
                  <tr style={{ textAlign: "left", borderBottom: "1px solid #444" }}>
                    <th style={{ padding: "0.45rem" }}>Date</th>
                    <th style={{ padding: "0.45rem" }}>Character</th>
                    <th style={{ padding: "0.45rem" }}>Type</th>
                    <th style={{ padding: "0.45rem" }}>Amount</th>
                    <th style={{ padding: "0.45rem" }}>Balance</th>
                  </tr>
                </thead>
                <tbody>
                  {(dashboard.journal ?? []).map((j) => (
                    <tr key={j.id} style={{ borderBottom: "1px solid #2a2a2a" }}>
                      <td style={{ padding: "0.45rem", opacity: 0.75 }}>{formatShortDate(j.date)}</td>
                      <td style={{ padding: "0.45rem" }}>{j.character_name}</td>
                      <td style={{ padding: "0.45rem" }}>{j.ref_type}</td>
                      <td
                        style={{
                          padding: "0.45rem",
                          fontWeight: 600,
                          color: j.amount < 0 ? "#f87171" : "#4ade80",
                        }}
                      >
                        {formatIsk(j.amount)}
                      </td>
                      <td style={{ padding: "0.45rem" }}>{formatIsk(j.balance)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        )}

        {tab === "accounts" && (
          <div>
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                marginBottom: "1.25rem",
              }}
            >
              <h2 style={{ margin: 0 }}>Linked EVE Characters</h2>
              <div style={{ display: "flex", gap: "0.5rem" }}>
                <button onClick={handleCheckUpdates} disabled={updating}>
                  {updating ? "Updating..." : "Check for Updates"}
                </button>
                <button onClick={handleAddCharacter} disabled={addingChar}>
                  {addingChar ? "Waiting for EVE SSO..." : "+ Add EVE Character"}
                </button>
              </div>
            </div>

            {characters.length === 0 ? (
              <p style={{ opacity: 0.75 }}>No characters linked yet.</p>
            ) : (
              <ul
                style={{
                  listStyle: "none",
                  padding: 0,
                  margin: 0,
                  display: "grid",
                  gap: "0.75rem",
                }}
              >
                {characters.map((c) => (
                  <li
                    key={c.character_id}
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      padding: "0.75rem 1rem",
                      border: "1px solid #333",
                      borderRadius: 8,
                    }}
                  >
                    <div style={{ display: "flex", alignItems: "center", gap: "0.85rem" }}>
                      <img
                        src={`https://images.evetech.net/characters/${c.character_id}/portrait?size=64`}
                        alt={c.character_name}
                        width={48}
                        height={48}
                        style={{ borderRadius: 6 }}
                      />
                      <div>
                        <div style={{ fontWeight: 600 }}>{c.character_name}</div>
                        <div style={{ fontSize: "0.85rem", opacity: 0.65 }}>
                          ID: {c.character_id}
                        </div>
                      </div>
                    </div>
                    <button onClick={() => handleRemoveCharacter(c.character_id, c.character_name)}>
                      Remove
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}
      </main>
    </div>
  );
}

export default App;