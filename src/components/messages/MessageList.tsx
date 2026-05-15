import { useEffect } from "react";
import { useMessagesStore } from "@/store/messages";
import { useAccountsStore } from "@/store/accounts";

export function MessageList() {
  const { messages, loading, error, fetchMessages, selectMessage, selected } =
    useMessagesStore();
  const accounts = useAccountsStore((s) => s.accounts);

  useEffect(() => {
    if (accounts.length > 0) {
      fetchMessages({
        account_id: accounts[0]?.id,
        unread_only: false,
        limit: 50,
        offset: 0,
      });
    }
  }, [accounts, fetchMessages]);

  if (loading) return <div>Loading messages…</div>;
  if (error) return <div style={{ color: "red" }}>Error: {error}</div>;
  if (messages.length === 0)
    return <div style={{ color: "#888" }}>No messages. Add an account and sync.</div>;

  return (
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
          <div style={{ fontSize: "0.85rem", overflow: "hidden", textOverflow: "ellipsis" }}>
            {msg.from_addr}
          </div>
          <div
            style={{
              fontSize: "0.8rem",
              color: "#444",
              overflow: "hidden",
              textOverflow: "ellipsis",
            }}
          >
            {msg.subject || "(no subject)"}
          </div>
          <div style={{ fontSize: "0.7rem", color: "#999" }}>{msg.date_received}</div>
        </li>
      ))}
    </ul>
  );
}
