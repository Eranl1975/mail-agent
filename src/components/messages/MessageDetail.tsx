import { useEffect, useState } from "react";
import { useMessagesStore } from "@/store/messages";
import { useAccountsStore } from "@/store/accounts";
import { moveMessage, deleteMessage, fetchMessageBody, getAttachmentBytes } from "@/api/ipc";
import type { Attachment, MessageBodyResponse } from "@/types";
import { ComposeModal } from "@/components/messages/ComposeModal";
import type { ComposeInitialValues } from "@/components/messages/ComposeModal";

const COMMON_FOLDERS = ["INBOX", "Sent", "Drafts", "Archive", "Spam", "Trash"];

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function AttachmentPanel({ attachments }: { attachments: Attachment[] }) {
  const [downloading, setDownloading] = useState<string | null>(null);
  const [errors, setErrors] = useState<Record<string, string>>({});

  const handleDownload = async (att: Attachment) => {
    setDownloading(att.id);
    setErrors((prev) => ({ ...prev, [att.id]: "" }));
    try {
      const result = await getAttachmentBytes(att.id);
      // Decode base64 → Uint8Array → Blob → object URL → click
      const binary = atob(result.data_base64);
      const bytes = new Uint8Array(binary.length);
      for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
      const blob = new Blob([bytes], { type: result.mime_type || "application/octet-stream" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = result.filename;
      a.click();
      URL.revokeObjectURL(url);
    } catch (e) {
      setErrors((prev) => ({ ...prev, [att.id]: String(e) }));
    } finally {
      setDownloading(null);
    }
  };

  return (
    <div style={{ marginTop: "1rem", borderTop: "1px solid #e0e0e0", paddingTop: "0.75rem" }}>
      <div style={{ fontSize: "0.8rem", color: "#555", fontWeight: 600, marginBottom: "0.5rem" }}>
        Attachments ({attachments.length})
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: "0.4rem" }}>
        {attachments.map((att) => (
          <div
            key={att.id}
            style={{
              display: "flex",
              alignItems: "center",
              gap: "0.75rem",
              padding: "0.4rem 0.6rem",
              background: "#f5f5f5",
              borderRadius: 4,
              fontSize: "0.8rem",
            }}
          >
            <span style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
              {att.filename}
            </span>
            <span style={{ color: "#888", whiteSpace: "nowrap" }}>
              {formatBytes(att.size_bytes)}
            </span>
            <button
              onClick={() => handleDownload(att)}
              disabled={downloading === att.id}
              style={{
                fontSize: "0.75rem",
                padding: "0.2rem 0.6rem",
                background: "#1976d2",
                color: "#fff",
                border: "none",
                borderRadius: 3,
                cursor: downloading === att.id ? "default" : "pointer",
                opacity: downloading === att.id ? 0.6 : 1,
                whiteSpace: "nowrap",
              }}
            >
              {downloading === att.id ? "Saving…" : "Download"}
            </button>
            {errors[att.id] && (
              <span style={{ color: "red", fontSize: "0.7rem" }}>{errors[att.id]}</span>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}

type ReplyMode = "reply" | "replyAll" | "forward";

export function MessageDetail() {
  const { selected, selectMessage, currentAccountId, fetchMessages } = useMessagesStore();
  const accounts = useAccountsStore((s) => s.accounts);
  const [targetFolder, setTargetFolder] = useState("Archive");
  const [moving, setMoving] = useState(false);
  const [moveError, setMoveError] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<string | null>(null);
  const [confirmHardDelete, setConfirmHardDelete] = useState(false);
  const [replyMode, setReplyMode] = useState<ReplyMode | null>(null);
  const [body, setBody] = useState<{
    loading: boolean;
    data?: MessageBodyResponse;
    error?: string;
  }>({ loading: false });

  useEffect(() => {
    if (!selected || !currentAccountId) {
      setBody({ loading: false });
      return;
    }
    setBody({ loading: true });
    fetchMessageBody(currentAccountId, selected.id)
      .then((data) => setBody({ loading: false, data }))
      .catch((e) => setBody({ loading: false, error: String(e) }));
  }, [selected?.id, currentAccountId]);

  if (!selected) {
    return (
      <div style={{ color: "#888", padding: "2rem", textAlign: "center" }}>
        Select a message to read it.
      </div>
    );
  }

  const handleMove = async () => {
    if (!currentAccountId) return;
    setMoving(true);
    setMoveError(null);
    try {
      await moveMessage(currentAccountId, selected.id, targetFolder, true);
      // Deselect after successful move
      selectMessage(null);
    } catch (e) {
      setMoveError(String(e));
    } finally {
      setMoving(false);
    }
  };

  const refreshAndDeselect = () => {
    selectMessage(null);
    if (currentAccountId) {
      fetchMessages({ account_id: currentAccountId, unread_only: false, limit: 50, offset: 0 });
    }
  };

  const handleTrash = async () => {
    setDeleting(true);
    setDeleteError(null);
    try {
      await deleteMessage(selected.id, false, false);
      refreshAndDeselect();
    } catch (e) {
      setDeleteError(String(e));
    } finally {
      setDeleting(false);
    }
  };

  const handleHardDelete = async () => {
    setDeleting(true);
    setDeleteError(null);
    try {
      await deleteMessage(selected.id, true, true);
      setConfirmHardDelete(false);
      refreshAndDeselect();
    } catch (e) {
      setDeleteError(String(e));
    } finally {
      setDeleting(false);
    }
  };

  // Build pre-filled values for reply / reply-all / forward
  const buildReplyValues = (mode: ReplyMode): ComposeInitialValues => {
    const selfAlias = accounts.find((a) => a.id === currentAccountId)?.alias ?? "";
    const quotedText = body.data?.text
      ? `\n\n--- On ${selected!.date_received}, ${selected!.from_addr} wrote:\n${
          body.data.text.split("\n").map((l) => `> ${l}`).join("\n")
        }`
      : "";

    const reSubject = selected!.subject.startsWith("Re: ")
      ? selected!.subject
      : `Re: ${selected!.subject}`;
    const fwdSubject = selected!.subject.startsWith("Fwd: ")
      ? selected!.subject
      : `Fwd: ${selected!.subject}`;

    switch (mode) {
      case "reply":
        return {
          accountId: currentAccountId ?? undefined,
          to: selected!.from_addr,
          cc: "",
          subject: reSubject,
          body: quotedText,
        };
      case "replyAll": {
        const replyAllCc = [...selected!.to_addrs, ...selected!.cc_addrs]
          .filter((a) => a.toLowerCase() !== selfAlias.toLowerCase())
          .join(", ");
        return {
          accountId: currentAccountId ?? undefined,
          to: selected!.from_addr,
          cc: replyAllCc,
          subject: reSubject,
          body: quotedText,
        };
      }
      case "forward":
        return {
          accountId: currentAccountId ?? undefined,
          to: "",
          cc: "",
          subject: fwdSubject,
          body: `\n\n--- Forwarded message ---\nFrom: ${selected!.from_addr}\nDate: ${
            selected!.date_received
          }\nSubject: ${selected!.subject}\n\n${body.data?.text ?? ""}`,
        };
    }
  };

  const REPLY_LABEL: Record<ReplyMode, string> = {
    reply: "Reply",
    replyAll: "Reply All",
    forward: "Forward",
  };

  return (
    <>
    {replyMode && (
      <ComposeModal
        title={REPLY_LABEL[replyMode]}
        initialValues={buildReplyValues(replyMode)}
        onClose={() => setReplyMode(null)}
      />
    )}
    <article style={{ maxWidth: 720, padding: "1rem" }}>
      <h2 style={{ margin: "0 0 0.5rem", fontSize: "1.1rem" }}>
        {selected.subject || "(no subject)"}
      </h2>

      <table style={{ fontSize: "0.8rem", borderCollapse: "collapse", marginBottom: "1rem" }}>
        <tbody>
          <tr>
            <td style={{ color: "#888", paddingRight: "1rem", verticalAlign: "top" }}>From</td>
            <td>{selected.from_addr}</td>
          </tr>
          <tr>
            <td style={{ color: "#888", verticalAlign: "top" }}>To</td>
            <td>{selected.to_addrs.join(", ")}</td>
          </tr>
          {selected.cc_addrs.length > 0 && (
            <tr>
              <td style={{ color: "#888", verticalAlign: "top" }}>Cc</td>
              <td>{selected.cc_addrs.join(", ")}</td>
            </tr>
          )}
          <tr>
            <td style={{ color: "#888" }}>Date</td>
            <td>{selected.date_received}</td>
          </tr>
          <tr>
            <td style={{ color: "#888" }}>Folder</td>
            <td>{selected.folder}</td>
          </tr>
        </tbody>
      </table>

      {/* Body — parsed MIME, rendered via sandboxed srcdoc iframe */}
      {body.loading && (
        <div style={{ padding: "1rem", color: "#888", fontSize: "0.9rem" }}>Loading…</div>
      )}
      {!body.loading && body.data?.html && (
        <iframe
          srcDoc={body.data.html}
          sandbox=""
          style={{ border: "1px solid #e0e0e0", borderRadius: 4, width: "100%", height: 500 }}
          title="Message body"
        />
      )}
      {!body.loading && !body.data?.html && body.data?.text && (
        <pre
          style={{
            border: "1px solid #e0e0e0",
            borderRadius: 4,
            padding: "1rem",
            background: "#fafafa",
            fontSize: "0.85rem",
            whiteSpace: "pre-wrap",
            wordBreak: "break-word",
          }}
        >
          {body.data.text}
        </pre>
      )}
      {!body.loading && !body.data && !body.error && (
        <div
          style={{
            border: "1px solid #e0e0e0",
            borderRadius: 4,
            padding: "1rem",
            background: "#fafafa",
            color: "#888",
            fontSize: "0.9rem",
          }}
        >
          Select a message to load its body.
        </div>
      )}
      {body.error && (
        <div style={{ color: "red", fontSize: "0.85rem", padding: "0.5rem 0" }}>
          Error loading body: {body.error}
        </div>
      )}

      {/* Attachments */}
      {body.data && body.data.attachments.length > 0 && (
        <AttachmentPanel attachments={body.data.attachments} />
      )}

      {/* Reply actions */}
      <div style={{ marginTop: "1rem", display: "flex", gap: "0.5rem" }}>
        {(["reply", "replyAll", "forward"] as ReplyMode[]).map((mode) => (
          <button
            key={mode}
            onClick={() => setReplyMode(mode)}
            style={{ fontSize: "0.8rem", padding: "0.25rem 0.75rem", cursor: "pointer" }}
          >
            {REPLY_LABEL[mode]}
          </button>
        ))}
      </div>

      {/* Move to folder */}
      <div style={{ marginTop: "1rem", display: "flex", gap: "0.5rem", alignItems: "center" }}>
        <label style={{ fontSize: "0.8rem", color: "#555" }}>Move to:</label>
        <select
          value={targetFolder}
          onChange={(e) => setTargetFolder(e.target.value)}
          style={{ fontSize: "0.8rem", padding: "0.25rem" }}
        >
          {COMMON_FOLDERS.map((f) => (
            <option key={f} value={f}>{f}</option>
          ))}
        </select>
        <button
          onClick={handleMove}
          disabled={moving || !currentAccountId}
          style={{
            fontSize: "0.8rem",
            padding: "0.25rem 0.75rem",
            cursor: moving || !currentAccountId ? "default" : "pointer",
            opacity: moving || !currentAccountId ? 0.6 : 1,
          }}
        >
          {moving ? "Moving…" : "Move"}
        </button>
        {moveError && <span style={{ color: "red", fontSize: "0.75rem" }}>{moveError}</span>}
      </div>

      {/* Delete actions */}
      <div style={{ marginTop: "0.5rem", display: "flex", gap: "0.5rem", alignItems: "center" }}>
        <button
          onClick={handleTrash}
          disabled={deleting || moving}
          style={{
            fontSize: "0.8rem",
            padding: "0.25rem 0.75rem",
            cursor: deleting || moving ? "default" : "pointer",
            opacity: deleting || moving ? 0.6 : 1,
          }}
        >
          {deleting && !confirmHardDelete ? "Trashing…" : "Move to Trash"}
        </button>
        <button
          onClick={() => { setConfirmHardDelete(true); setDeleteError(null); }}
          disabled={deleting || moving || confirmHardDelete}
          style={{
            fontSize: "0.8rem",
            padding: "0.25rem 0.75rem",
            background: "#d32f2f",
            color: "#fff",
            border: "none",
            borderRadius: 3,
            cursor: deleting || moving || confirmHardDelete ? "default" : "pointer",
            opacity: deleting || moving ? 0.6 : 1,
          }}
        >
          Delete Permanently
        </button>
      </div>

      {/* Hard-delete confirmation gate */}
      {confirmHardDelete && (
        <div
          style={{
            marginTop: "0.5rem",
            padding: "0.75rem",
            background: "#fff3e0",
            border: "1px solid #ffb300",
            borderRadius: 4,
            fontSize: "0.85rem",
          }}
        >
          <strong>This cannot be undone.</strong> The message will be permanently removed
          from local storage.
          <div style={{ marginTop: "0.5rem", display: "flex", gap: "0.5rem" }}>
            <button
              onClick={handleHardDelete}
              disabled={deleting}
              style={{
                fontSize: "0.8rem",
                padding: "0.25rem 0.75rem",
                background: "#d32f2f",
                color: "#fff",
                border: "none",
                borderRadius: 3,
                cursor: deleting ? "default" : "pointer",
                opacity: deleting ? 0.6 : 1,
              }}
            >
              {deleting ? "Deleting…" : "Confirm Delete"}
            </button>
            <button
              onClick={() => setConfirmHardDelete(false)}
              disabled={deleting}
              style={{ fontSize: "0.8rem", padding: "0.25rem 0.75rem" }}
            >
              Cancel
            </button>
          </div>
        </div>
      )}

      {deleteError && (
        <div style={{ color: "red", fontSize: "0.75rem", marginTop: "0.25rem" }}>
          {deleteError}
        </div>
      )}
    </article>
    </>
  );
}
