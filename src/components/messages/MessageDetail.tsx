import { useState } from "react";
import { useMessagesStore } from "@/store/messages";
import { moveMessage } from "@/api/ipc";

const COMMON_FOLDERS = ["INBOX", "Sent", "Drafts", "Archive", "Spam", "Trash"];

export function MessageDetail() {
  const { selected, selectMessage, currentAccountId } = useMessagesStore();
  const [targetFolder, setTargetFolder] = useState("Archive");
  const [moving, setMoving] = useState(false);
  const [moveError, setMoveError] = useState<string | null>(null);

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

  return (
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

      {/* Body — rendered from local .eml via asset protocol, sandboxed */}
      {selected.eml_path ? (
        <iframe
          src={`asset://localhost${selected.eml_path}`}
          sandbox=""
          style={{ border: "1px solid #e0e0e0", borderRadius: 4, width: "100%", height: 500 }}
          title="Message body"
        />
      ) : (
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
          Message body not yet downloaded.
        </div>
      )}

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
    </article>
  );
}
