import { useState } from "react";
import { useAccountsStore } from "@/store/accounts";
import { approveAndSend } from "@/api/ipc";

export interface ComposeInitialValues {
  accountId?: string;
  to?: string;
  cc?: string;
  subject?: string;
  body?: string;
}

interface Props {
  onClose: () => void;
  title?: string;
  initialValues?: ComposeInitialValues;
}

const FIELD: React.CSSProperties = {
  display: "block",
  width: "100%",
  padding: "0.4rem",
  fontSize: "0.85rem",
  border: "1px solid #ccc",
  borderRadius: 3,
  marginTop: 3,
  boxSizing: "border-box",
};

const LABEL: React.CSSProperties = {
  display: "block",
  marginBottom: "0.65rem",
  fontSize: "0.8rem",
  fontWeight: 600,
  color: "#444",
};

export function ComposeModal({ onClose, title, initialValues }: Props) {
  const accounts = useAccountsStore((s) => s.accounts);
  const enabled = accounts.filter((a) => a.enabled);

  const defaultAccountId = initialValues?.accountId ?? enabled[0]?.id ?? "";
  const [accountId, setAccountId] = useState(defaultAccountId);
  const [to, setTo] = useState(initialValues?.to ?? "");
  const [cc, setCc] = useState(initialValues?.cc ?? "");
  const [subject, setSubject] = useState(initialValues?.subject ?? "");
  const [body, setBody] = useState(initialValues?.body ?? "");
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [sent, setSent] = useState(false);

  const selectedAccount = accounts.find((a) => a.id === accountId);
  const parseAddrs = (raw: string) =>
    raw.split(",").map((s) => s.trim()).filter(Boolean);

  const handleSend = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!accountId || !to.trim()) return;
    setSending(true);
    setError(null);
    try {
      await approveAndSend({
        draft_id: crypto.randomUUID(),
        account_id: accountId,
        final_from: selectedAccount?.alias ?? "",
        final_to: parseAddrs(to),
        final_cc: parseAddrs(cc),
        final_subject: subject,
        final_body: body,
        user_confirmed: true,
      });
      setSent(true);
      setTimeout(onClose, 1500);
    } catch (err) {
      setError(String(err));
    } finally {
      setSending(false);
    }
  };

  return (
    <div
      style={{
        position: "fixed",
        inset: 0,
        background: "rgba(0,0,0,0.4)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        zIndex: 200,
      }}
      onClick={(e) => { if (e.target === e.currentTarget && !sending) onClose(); }}
    >
      <div
        style={{
          background: "#fff",
          borderRadius: 8,
          width: 560,
          maxWidth: "95vw",
          maxHeight: "90vh",
          display: "flex",
          flexDirection: "column",
          boxShadow: "0 4px 32px rgba(0,0,0,0.18)",
        }}
      >
        {/* Header */}
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            padding: "1rem 1.25rem 0.75rem",
            borderBottom: "1px solid #eee",
          }}
        >
          <h2 style={{ margin: 0, fontSize: "1.05rem" }}>{title ?? "New Message"}</h2>
          <button
            onClick={onClose}
            disabled={sending}
            style={{ background: "none", border: "none", fontSize: "1.2rem", cursor: "pointer", color: "#555", lineHeight: 1 }}
          >
            ×
          </button>
        </div>

        {/* Body */}
        <div style={{ flex: 1, overflowY: "auto", padding: "1rem 1.25rem" }}>
          {sent ? (
            <div
              style={{
                padding: "2rem 1rem",
                textAlign: "center",
                color: "#2e7d32",
                fontSize: "1rem",
                fontWeight: 600,
              }}
            >
              Message sent!
            </div>
          ) : (
            <form id="compose-form" onSubmit={handleSend}>
              {/* From */}
              <label style={LABEL}>
                From
                {enabled.length === 0 ? (
                  <div style={{ color: "red", fontSize: "0.8rem", fontWeight: 400, marginTop: 4 }}>
                    No enabled accounts — add an account first.
                  </div>
                ) : (
                  <select
                    value={accountId}
                    onChange={(e) => setAccountId(e.target.value)}
                    required
                    style={FIELD}
                  >
                    {enabled.map((acc) => (
                      <option key={acc.id} value={acc.id}>
                        {acc.alias}
                      </option>
                    ))}
                  </select>
                )}
              </label>

              {/* To */}
              <label style={LABEL}>
                To
                <input
                  type="text"
                  value={to}
                  onChange={(e) => setTo(e.target.value)}
                  required
                  placeholder="recipient@example.com, another@example.com"
                  style={FIELD}
                />
              </label>

              {/* Cc */}
              <label style={LABEL}>
                Cc <span style={{ fontWeight: 400, color: "#999" }}>(optional)</span>
                <input
                  type="text"
                  value={cc}
                  onChange={(e) => setCc(e.target.value)}
                  placeholder="cc@example.com"
                  style={FIELD}
                />
              </label>

              {/* Subject */}
              <label style={LABEL}>
                Subject
                <input
                  type="text"
                  value={subject}
                  onChange={(e) => setSubject(e.target.value)}
                  required
                  placeholder="Message subject"
                  style={FIELD}
                />
              </label>

              {/* Body */}
              <label style={LABEL}>
                Message
                <textarea
                  value={body}
                  onChange={(e) => setBody(e.target.value)}
                  required
                  rows={10}
                  placeholder="Write your message…"
                  style={{ ...FIELD, resize: "vertical", fontFamily: "inherit" }}
                />
              </label>

              {error && (
                <div style={{ color: "red", fontSize: "0.8rem", marginBottom: "0.5rem" }}>
                  {error}
                </div>
              )}
            </form>
          )}
        </div>

        {/* Footer */}
        {!sent && (
          <div
            style={{
              padding: "0.75rem 1.25rem",
              borderTop: "1px solid #eee",
              display: "flex",
              justifyContent: "flex-end",
              gap: "0.5rem",
            }}
          >
            <button
              type="button"
              onClick={onClose}
              disabled={sending}
              style={{ fontSize: "0.85rem", padding: "0.35rem 0.85rem" }}
            >
              Cancel
            </button>
            <button
              type="submit"
              form="compose-form"
              disabled={sending || enabled.length === 0 || !to.trim()}
              style={{
                fontSize: "0.85rem",
                padding: "0.35rem 0.85rem",
                background: "#1976d2",
                color: "#fff",
                border: "none",
                borderRadius: 4,
                cursor: sending || !to.trim() ? "default" : "pointer",
                opacity: sending || !to.trim() ? 0.6 : 1,
              }}
            >
              {sending ? "Sending…" : "Send"}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
