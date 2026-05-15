import { useState } from "react";
import { addAccount } from "@/api/ipc";
import { useAccountsStore } from "@/store/accounts";
import type { Provider } from "@/types";

interface Props {
  onClose: () => void;
}

export function AddAccountModal({ onClose }: Props) {
  const [provider, setProvider] = useState<Provider>("gmail");
  const [alias, setAlias] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const fetchAccounts = useAccountsStore((s) => s.fetchAccounts);

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    setLoading(true);
    setError(null);
    try {
      await addAccount({ provider, alias });
      await fetchAccounts();
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }

  return (
    <div
      style={{
        position: "fixed",
        inset: 0,
        background: "rgba(0,0,0,0.4)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        zIndex: 100,
      }}
    >
      <div
        style={{
          background: "#fff",
          borderRadius: 8,
          padding: "1.5rem",
          minWidth: 320,
          boxShadow: "0 4px 24px rgba(0,0,0,0.15)",
        }}
      >
        <h2 style={{ margin: "0 0 1rem" }}>Add Account</h2>
        <form onSubmit={handleSubmit}>
          <label style={{ display: "block", marginBottom: "0.75rem" }}>
            <span style={{ fontSize: "0.85rem", fontWeight: 600 }}>Provider</span>
            <select
              value={provider}
              onChange={(e) => setProvider(e.target.value as Provider)}
              style={{ display: "block", width: "100%", marginTop: 4, padding: "0.4rem" }}
            >
              <option value="gmail">Gmail</option>
              <option value="microsoft">Microsoft 365 / Outlook</option>
              <option value="imap">Generic IMAP/SMTP</option>
            </select>
          </label>
          <label style={{ display: "block", marginBottom: "1rem" }}>
            <span style={{ fontSize: "0.85rem", fontWeight: 600 }}>Display name / email</span>
            <input
              type="text"
              value={alias}
              onChange={(e) => setAlias(e.target.value)}
              required
              placeholder="user@example.com"
              style={{ display: "block", width: "100%", marginTop: 4, padding: "0.4rem" }}
            />
          </label>
          {error && <p style={{ color: "red", fontSize: "0.8rem" }}>{error}</p>}
          <div style={{ display: "flex", gap: "0.5rem", justifyContent: "flex-end" }}>
            <button type="button" onClick={onClose} disabled={loading}>
              Cancel
            </button>
            <button type="submit" disabled={loading}>
              {loading ? "Connecting…" : "Connect"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
