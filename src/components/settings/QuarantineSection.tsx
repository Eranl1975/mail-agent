import { useCallback, useEffect, useState } from "react";
import {
  RETENTION_DAYS,
  deleteQuarantine,
  hasQuarantine,
  loadQuarantine,
  restoreQuarantine,
  type QuarantineSummary,
} from "@/api/quarantine";
import { useAccountsStore } from "@/store/accounts";

const button = { fontSize: "0.8rem", borderRadius: 4, padding: "0.3rem 0.6rem", background: "none" };

function AccountQuarantine({ address }: { address: string }) {
  const [summary, setSummary] = useState<QuarantineSummary | null>(null);
  const [busy, setBusy] = useState(true);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      setSummary(await loadQuarantine(address));
    } catch (e) {
      setSummary(null);
      setError(String(e));
    }
  }, [address]);

  useEffect(() => {
    refresh().finally(() => setBusy(false));
  }, [refresh]);

  async function act(action: (address: string) => Promise<string | null>) {
    setBusy(true);
    setNotice(null);
    setError(null);
    try {
      setNotice((await action(address)) ?? "Nothing was deleted.");
    } catch (e) {
      setError(String(e));
    }
    await refresh();
    setBusy(false);
  }

  const canRestore = !busy && !!summary?.restorable;
  const canDelete = !busy && !!summary?.deletable;

  return (
    <div style={{ marginBottom: "1rem" }}>
      <div style={{ fontWeight: 600, fontSize: "0.85rem" }}>{address}</div>
      <div style={{ fontSize: "0.8rem", color: "#555", margin: "0.25rem 0 0.4rem" }}>
        {summary
          ? `${summary.restorable} in quarantine, ${summary.deletable} older than ${RETENTION_DAYS} days`
          : busy ? "Checking…" : "Quarantine could not be read"}
      </div>
      <div style={{ display: "flex", gap: "0.5rem" }}>
        <button
          disabled={!canRestore}
          onClick={() => act(restoreQuarantine)}
          style={{ ...button, border: "1px solid #ccc", cursor: canRestore ? "pointer" : "default" }}
        >
          Restore all
        </button>
        <button
          disabled={!canDelete}
          onClick={() => act(deleteQuarantine)}
          style={{ ...button, border: `1px solid ${canDelete ? "#c62828" : "#ccc"}`, color: canDelete ? "#c62828" : undefined, cursor: canDelete ? "pointer" : "default" }}
        >
          Delete permanently…
        </button>
      </div>
      <div role="status" style={{ fontSize: "0.8rem", marginTop: "0.3rem" }}>{notice}</div>
      {error && (
        <div role="alert" style={{ fontSize: "0.8rem", color: "#c62828", whiteSpace: "pre-wrap" }}>{error}</div>
      )}
    </div>
  );
}

interface QuarantineSectionProps {
  autoCleanup: boolean;
  onToggleAutoCleanup: () => void;
}

export function QuarantineSection({ autoCleanup, onToggleAutoCleanup }: QuarantineSectionProps) {
  const accounts = useAccountsStore((s) => s.accounts);

  return (
    <section style={{ marginBottom: "1.5rem" }}>
      <h3 style={{ fontSize: "0.95rem" }}>Quarantine</h3>
      <p style={{ fontSize: "0.85rem", color: "#555" }}>
        Cleanup moves promotional mail on this computer to quarantine. Restored mail stays out of
        quarantine. Only mail quarantined more than {RETENTION_DAYS} days ago can be deleted
        permanently, and you are asked to confirm first. Mail on the server is not changed.
      </p>
      <label style={{ display: "flex", alignItems: "center", gap: "0.5rem", marginBottom: "0.75rem", cursor: "pointer" }}>
        <input type="checkbox" checked={autoCleanup} onChange={onToggleAutoCleanup} />
        Move promotional mail to quarantine automatically
      </label>
      {accounts.length === 0 && <div style={{ fontSize: "0.8rem", color: "#888" }}>No accounts.</div>}
      {accounts.map((a) =>
        hasQuarantine(a) ? (
          <AccountQuarantine key={a.id} address={a.alias} />
        ) : (
          <div key={a.id} style={{ fontSize: "0.8rem", color: "#888", marginBottom: "1rem" }}>
            {a.alias}: not available, because the account name is not an email address.
          </div>
        ),
      )}
    </section>
  );
}
