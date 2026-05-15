import { useEffect, useState } from "react";
import { getSettings } from "@/api/ipc";
import type { AppSettings } from "@/types";

export function SettingsPage() {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    getSettings()
      .then(setSettings)
      .catch((e) => setError(String(e)));
  }, []);

  if (error) return <div style={{ color: "red" }}>Error loading settings: {error}</div>;
  if (!settings) return <div>Loading…</div>;

  return (
    <div style={{ maxWidth: 480 }}>
      <h2>Settings</h2>

      <section style={{ marginBottom: "1.5rem" }}>
        <h3 style={{ fontSize: "0.95rem" }}>Privacy</h3>
        <label style={{ display: "flex", alignItems: "center", gap: "0.5rem", marginBottom: "0.5rem" }}>
          <input type="checkbox" checked={settings.telemetry_enabled} readOnly />
          Telemetry (default: off)
        </label>
        <label style={{ display: "flex", alignItems: "center", gap: "0.5rem", marginBottom: "0.5rem" }}>
          <input type="checkbox" checked={settings.cloud_ai_enabled} readOnly />
          Cloud AI classification (requires explicit consent)
        </label>
        <label style={{ display: "flex", alignItems: "center", gap: "0.5rem" }}>
          <input type="checkbox" checked={settings.cloud_asr_enabled} readOnly />
          Cloud transcription (requires explicit consent)
        </label>
      </section>

      <section style={{ marginBottom: "1.5rem" }}>
        <h3 style={{ fontSize: "0.95rem" }}>Notifications</h3>
        <label style={{ display: "flex", alignItems: "center", gap: "0.5rem", marginBottom: "0.5rem" }}>
          <input type="checkbox" checked={settings.notification_desktop} readOnly />
          Desktop notifications
        </label>
        <label style={{ display: "flex", alignItems: "center", gap: "0.5rem" }}>
          <input type="checkbox" checked={settings.notification_badge} readOnly />
          Badge counter
        </label>
      </section>

      <section>
        <h3 style={{ fontSize: "0.95rem" }}>Sync</h3>
        <p style={{ fontSize: "0.85rem", color: "#555" }}>
          Sync interval: {settings.sync_interval_seconds} seconds
        </p>
      </section>

      <p style={{ fontSize: "0.75rem", color: "#aaa", marginTop: "2rem" }}>
        Settings editing coming in a future release.
      </p>
    </div>
  );
}
