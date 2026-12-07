import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { check } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";

interface CharacterSummary {
  character_id: number;
  character_name: string;
  expires_at: number;
  added_at: number;
}

function App() {
  const [characters, setCharacters] = useState<CharacterSummary[]>([]);
  const [loading, setLoading] = useState(false);
  const [message, setMessage] = useState<string>("");
  const [error, setError] = useState<string>("");
  const [appVersion, setAppVersion] = useState<string>("");
  const [updating, setUpdating] = useState(false);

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
      // On Windows, NSIS automatically exits and installs; relaunch is a safe fallback
      await relaunch();
    } catch (err) {
      setMessage("");
      setError(`Update check failed: ${String(err)}`);
    } finally {
      setUpdating(false);
    }
  }

  async function refreshCharacters() {
    try {
      const list = await invoke<CharacterSummary[]>("get_characters");
      setCharacters(list);
    } catch (err) {
      setError(`Failed to load characters: ${String(err)}`);
    }
  }

  async function handleAddCharacter() {
    setLoading(true);
    setError("");
    setMessage("Browser opened — sign in with EVE SSO to link a character...");
    try {
      const added = await invoke<CharacterSummary>("start_eve_login");
      setMessage(`Linked ${added.character_name} (${added.character_id})`);
      await refreshCharacters();
    } catch (err) {
      setMessage("");
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }

  async function handleRemoveCharacter(id: number, name: string) {
    setError("");
    try {
      await invoke("remove_character", { characterId: id });
      setMessage(`Removed ${name}`);
      await refreshCharacters();
    } catch (err) {
      setError(`Failed to remove character: ${String(err)}`);
    }
  }

useEffect(() => {
    refreshCharacters();
    getVersion().then(setAppVersion).catch(() => {});
  }, []);

  return (
    <main
      style={{
        padding: "2rem",
        maxWidth: 760,
        margin: "0 auto",
        fontFamily: "system-ui, sans-serif",
      }}
    >
      <header
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: "1.5rem",
        }}
      >
      
<div style={{ display: "flex", gap: "0.5rem" }}>
          <button onClick={handleCheckUpdates} disabled={updating}>
            {updating ? "Updating..." : "Check for Updates"}
          </button>
          <button
            onClick={handleAddCharacter}
            disabled={loading}
            style={{
              padding: "0.65rem 1.1rem",
              fontWeight: 600,
              cursor: loading ? "wait" : "pointer",
            }}
          >
            {loading ? "Waiting for EVE SSO..." : "+ Add EVE Character"}
          </button>
        </div>
      </header>

      {message && (
        <div
          style={{
            padding: "0.75rem 1rem",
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
            padding: "0.75rem 1rem",
            marginBottom: "1rem",
            borderRadius: 6,
            background: "#451a1a",
            color: "#fecaca",
          }}
        >
          {error}
        </div>
      )}

      <section>
        {characters.length === 0 ? (
          <p style={{ opacity: 0.75 }}>
            No characters linked yet. Click <strong>+ Add EVE Character</strong> to
            sign in via EVE SSO.
          </p>
        ) : (
          <ul style={{ listStyle: "none", padding: 0, margin: 0, display: "grid", gap: "0.75rem" }}>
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
      </section>
    </main>
  );
}

export default App;