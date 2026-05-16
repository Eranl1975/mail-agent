import { useEffect } from "react";
import { useMessagesStore } from "@/store/messages";
import { useAccountsStore } from "@/store/accounts";

export function MessageList() {
  const {
    messages,
    loading,
    error,
    selected,
    selectMessage,
    currentAccountId,
    setCurrentAccount,
    syncing,
    syncAccount,
  } = useMessagesStore();
  const accounts = useAccountsStore((s) => s.accounts);

  // Auto-select the first account on mount
  useEffect(() => {
    if (accounts.length > 0 && !currentAccountId) {
      setCurrentAccount(accounts[0].id);
    }
  }, [accounts, currentAccountId, setCurrentAccount]);

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%" }}>
      {/* Toolbar: account selector + sync button */}
      <div
        style={{
          display: "flex",
          gap: "0.5rem",
          padding: "0.5rem",
          borderBottom: "1px solid #e0e0e0",
          alignItems: "center",
        }}
      >
        <select
          value={currentAccountId ?? ""}
          onChange={(e) => setCurrentAccount(e.target.value || null)}
          style={{ flex: 1, fontSize: "0.85rem", padding: "0.25rem" }}
        >
          <option value="">— select account —</option>
          {accounts.map((acc) => (
            <option key={acc.id} value={acc.id}>
              {acc.alias}
            </option>
          ))}
        </select>
        <button
          onClick={() => currentAccountId && syncAccount(currentAccountId)}
          disabled={!currentAccountId || syncing}
          style={{
            fontSize: "0.8rem",
            padding: "0.25rem 0.75rem",
            cursor: currentAccountId && !syncing ? "pointer" : "default",
            opacity: !currentAccountId || syncing ? 0.6 : 1,
          }}
        >
          {syncing ? "Syncing…" : "Sync"}
        </button>
      </div>

      {/* Message list body */}
      <div style={{ flex: 1, overflowY: "auto" }}>
        {loading && <div style={{ padding: "1rem", color: "#888" }}>Loading messages…</div>}
        {error && <div style={{ padding: "1rem", color: "red" }}>Error: {error}</div>}
        {!loading && !error && messages.length === 0 && (
          <div style={{ padding: "1rem", color: "#888" }}>
            No messages — click Sync to fetch.
          </div>
        )}
        <ul style={{ listStyle: "none", margin: 0, padding: 0 }}>
          {messages.map((msg) => (
            <li
              key={msg.id}
              onClick={() => selectMessage(msg)}
              style={{
                padding: "0.6rem 1rem",
                borderBottom: "1px solid #eee",
                cursor: "pointer",
                background: selected?.id === msg.id ? "#e8f0fe" : undefined,
                fontWeight: msg.is_read ? 400 : 700,
              }}
            >
              <div
                style={{ fontSize: "0.85rem", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}
              >
                {msg.from_addr}
              </div>
              <div
                style={{
                  fontSize: "0.8rem",
                  color: "#444",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                }}
              >
                {msg.subject || "(no subject)"}
              </div>
              <div style={{ fontSize: "0.7rem", color: "#999" }}>{msg.date_received}</div>
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
}
