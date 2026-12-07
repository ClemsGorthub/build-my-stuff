import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

function App() {
  const [status, setStatus] = useState("Checking local database...");

  async function checkDb() {
    try {
      const count = await invoke<number>("ping_db");
      setStatus(`SQLite connected — ${count} linked character(s)`);
    } catch (err) {
      setStatus(`Database error: ${String(err)}`);
    }
  }

  useEffect(() => {
    checkDb();
  }, []);

  return (
    <main style={{ padding: "2rem", fontFamily: "system-ui, sans-serif" }}>
      <h1>EVE Indy Desk</h1>
      <p>{status}</p>
      <button onClick={checkDb}>Re-check DB</button>
    </main>
  );
}

export default App;