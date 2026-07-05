import { useEffect, useState } from "react";
import { useMessagesStore, PAGE_SIZE } from "@/store/messages";
import { useAccountsStore } from "@/store/accounts";

const FOLDERS = ["INBOX", "Sent", "Drafts", "Archive", "Spam", "Trash"];

export function MessageList() {
  const {
    messages,
    loading,
    error,
    selected,
    selectMessage,
    currentAccountId,
    currentFolder,
    setCurrentAccount,
    setCurrentFolder,
    syncing,
    syncAccount,
    fetchMessages,
    loadMore,
    hasMore,
  } = useMessagesStore();
  const accounts = useAccountsStore((s) => s.accounts);

  const [searchInput, setSearchInput] = useState("");
  const [debouncedSearch, setDebouncedSearch] = useState("");
  const [unreadOnly, setUnreadOnly] = useState(false);

  // Auto-select the first account on mount
  useEffect(() => {
    if (accounts.length > 0 && !currentAccountId) {
      setCurrentAccount(accounts[0].id);
    }
  }, [accounts, currentAccountId, setCurrentAccount]);

  // Debounce search input (300 ms)
  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchInput), 300);
    return () => clearTimeout(timer);
  }, [searchInput]);

  // Re-fetch (page 1) whenever account, folder, search, or unread filter changes
  useEffect(() => {
    if (currentAccountId) {
      fetchMessages({
        account_id: currentAccountId,
        folder: currentFolder,
        unread_only: unreadOnly,
        search: debouncedSearch || undefined,
        limit: PAGE_SIZE,
        offset: 0,
      });
    }
  }, [currentAccountId, currentFolder, debouncedSearch, unreadOnly, fetchMessages]);

  // Build the current filter request (shared between fetchMessages and loadMore)
  const currentReq = {
    account_id: currentAccountId ?? "",
    folder: currentFolder,
    unread_only: unreadOnly,
    search: debouncedSearch || undefined,
    limit: PAGE_SIZE,
    offset: 0,
  };

  const unreadCount = messages.filter((m) => !m.is_read).length;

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
        {unreadCount > 0 && (
          <span
            style={{
              background: "#1976d2",
              color: "#fff",
              borderRadius: 10,
              padding: "0.1rem 0.45rem",
              fontSize: "0.7rem",
              fontWeight: 700,
              flexShrink: 0,
            }}
          >
            {unreadCount}
          </span>
        )}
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

      {/* Folder tabs */}
      <div
        style={{
          display: "flex",
          overflowX: "auto",
          borderBottom: "1px solid #e0e0e0",
          background: "#fafafa",
        }}
      >
        {FOLDERS.map((f) => (
          <button
            key={f}
            onClick={() => setCurrentFolder(f)}
            disabled={!currentAccountId}
            style={{
              flexShrink: 0,
              padding: "0.35rem 0.65rem",
              fontSize: "0.75rem",
              border: "none",
              borderBottom: currentFolder === f ? "2px solid #1976d2" : "2px solid transparent",
              background: "none",
              color: currentFolder === f ? "#1976d2" : "#555",
              fontWeight: currentFolder === f ? 700 : 400,
              cursor: currentAccountId ? "pointer" : "default",
              opacity: !currentAccountId ? 0.5 : 1,
            }}
          >
            {f}
          </button>
        ))}
      </div>

      {/* Filter bar: search + unread toggle */}
      <div
        style={{
          display: "flex",
          gap: "0.5rem",
          padding: "0.4rem 0.5rem",
          borderBottom: "1px solid #e0e0e0",
          alignItems: "center",
          background: "#fafafa",
        }}
      >
        <input
          type="search"
          placeholder="Search from / subject…"
          value={searchInput}
          onChange={(e) => setSearchInput(e.target.value)}
          disabled={!currentAccountId}
          style={{
            flex: 1,
            fontSize: "0.8rem",
            padding: "0.25rem 0.5rem",
            border: "1px solid #ccc",
            borderRadius: 3,
          }}
        />
        <label
          style={{
            display: "flex",
            alignItems: "center",
            gap: "0.25rem",
            fontSize: "0.75rem",
            color: "#555",
            cursor: "pointer",
            whiteSpace: "nowrap",
          }}
        >
          <input
            type="checkbox"
            checked={unreadOnly}
            onChange={(e) => setUnreadOnly(e.target.checked)}
            disabled={!currentAccountId}
          />
          Unread only
        </label>
      </div>

      {/* Message list body */}
      <div style={{ flex: 1, overflowY: "auto" }}>
        {loading && messages.length === 0 && (
          <div style={{ padding: "1rem", color: "#888" }}>Loading messages…</div>
        )}
        {error && <div style={{ padding: "1rem", color: "red" }}>Error: {error}</div>}
        {!loading && !error && messages.length === 0 && (
          <div style={{ padding: "1rem", color: "#888" }}>
            {debouncedSearch || unreadOnly
              ? "No messages match the current filter."
              : `No messages in ${currentFolder}.`}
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

        {/* Load more */}
        {hasMore && (
          <div style={{ padding: "0.75rem", textAlign: "center" }}>
            <button
              onClick={() => currentAccountId && loadMore(currentReq)}
              disabled={loading || !currentAccountId}
              style={{
                fontSize: "0.8rem",
                padding: "0.3rem 1rem",
                cursor: loading ? "default" : "pointer",
                opacity: loading ? 0.6 : 1,
              }}
            >
              {loading ? "Loading…" : `Load more (showing ${messages.length})`}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
