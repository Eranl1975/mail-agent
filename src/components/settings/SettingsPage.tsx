import { useEffect, useState } from "react";
import { getSettings, updateSetting } from "@/api/ipc";
import { QuarantineSection } from "@/components/settings/QuarantineSection";
import type { AppSettings } from "@/types";

export function SettingsPage() {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);

  useEffect(() => {
    getSettings()
      .then(setSettings)
      .catch((e) => setError(String(e)));
  }, []);

  if (error) return <div style={{ color: "red" }}>Error loading settings: {error}</div>;
  if (!settings) return <div>Loading…</div>;

  function toggle(key: keyof AppSettings, currentValue: boolean) {
    const newVal = !currentValue;
    setSaveError(null);
    updateSetting(key, newVal)
      .then(() => setSettings((s) => s ? { ...s, [key]: newVal } : s))
      .catch((e) => setSaveError(String(e)));
  }

  return (
    <div style={{ maxWidth: 480 }}>
      <h2>Settings</h2>

      {saveError && (
        <div
          style={{
            background: "#fff3e0",
            border: "1px solid #ffcc80",
            borderRadius: 4,
            padding: "0.5rem 0.75rem",
            fontSize: "0.8rem",
            color: "#b26500",
            marginBottom: "1rem",
          }}
        >
          {saveError}
        </div>
      )}

      <section style={{ marginBottom: "1.5rem" }}>
        <h3 style={{ fontSize: "0.95rem" }}>Privacy</h3>
        <label style={{ display: "flex", alignItems: "center", gap: "0.5rem", marginBottom: "0.5rem", cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={settings.telemetry_enabled}
            onChange={() => toggle("telemetry_enabled", settings.telemetry_enabled)}
          />
          Telemetry (default: off)
        </label>
        <label style={{ display: "flex", alignItems: "center", gap: "0.5rem", marginBottom: "0.5rem", cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={settings.cloud_ai_enabled}
            onChange={() => toggle("cloud_ai_enabled", settings.cloud_ai_enabled)}
          />
          Cloud AI classification (requires explicit consent)
        </label>
        <label style={{ display: "flex", alignItems: "center", gap: "0.5rem", cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={settings.cloud_asr_enabled}
            onChange={() => toggle("cloud_asr_enabled", settings.cloud_asr_enabled)}
          />
          Cloud transcription (requires explicit consent)
        </label>
      </section>

      <section style={{ marginBottom: "1.5rem" }}>
        <h3 style={{ fontSize: "0.95rem" }}>Quiet Hours</h3>
        <label style={{ display: "flex", alignItems: "center", gap: "0.5rem", marginBottom: "0.5rem", cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={settings.quiet_hours_enabled}
            onChange={() => toggle("quiet_hours_enabled", settings.quiet_hours_enabled)}
          />
          Enable quiet hours ({settings.quiet_hours_start} – {settings.quiet_hours_end})
        </label>
      </section>

      <section style={{ marginBottom: "1.5rem" }}>
        <h3 style={{ fontSize: "0.95rem" }}>Notifications</h3>
        <label style={{ display: "flex", alignItems: "center", gap: "0.5rem", marginBottom: "0.5rem", cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={settings.notification_desktop}
            onChange={() => toggle("notification_desktop", settings.notification_desktop)}
          />
          Desktop notifications
        </label>
        <label style={{ display: "flex", alignItems: "center", gap: "0.5rem", cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={settings.notification_badge}
            onChange={() => toggle("notification_badge", settings.notification_badge)}
          />
          Badge counter
        </label>
      </section>

      <QuarantineSection
        autoCleanup={settings.auto_cleanup_enabled}
        onToggleAutoCleanup={() => toggle("auto_cleanup_enabled", settings.auto_cleanup_enabled)}
      />

      <section>
        <h3 style={{ fontSize: "0.95rem" }}>Sync</h3>
        <p style={{ fontSize: "0.85rem", color: "#555" }}>
          Sync interval: {settings.sync_interval_seconds} seconds
        </p>
      </section>
    </div>
  );
}
