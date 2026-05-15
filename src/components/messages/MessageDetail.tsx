import { useMessagesStore } from "@/store/messages";

export function MessageDetail() {
  const selected = useMessagesStore((s) => s.selected);

  if (!selected) {
    return (
      <div style={{ color: "#888", padding: "2rem", textAlign: "center" }}>
        Select a message to read it.
      </div>
    );
  }

  return (
    <article style={{ maxWidth: 720 }}>
      <h2 style={{ margin: "0 0 0.5rem", fontSize: "1.1rem" }}>
        {selected.subject || "(no subject)"}
      </h2>
      <table style={{ fontSize: "0.8rem", borderCollapse: "collapse", marginBottom: "1rem" }}>
        <tbody>
          <tr>
            <td style={{ color: "#888", paddingRight: "1rem" }}>From</td>
            <td>{selected.from_addr}</td>
          </tr>
          <tr>
            <td style={{ color: "#888" }}>To</td>
            <td>{selected.to_addrs.join(", ")}</td>
          </tr>
          <tr>
            <td style={{ color: "#888" }}>Date</td>
            <td>{selected.date_received}</td>
          </tr>
          {selected.classification && (
            <tr>
              <td style={{ color: "#888" }}>Folder</td>
              <td>{selected.classification}</td>
            </tr>
          )}
        </tbody>
      </table>
      {/* Body rendered from local .eml via asset protocol — no remote content */}
      <div
        style={{
          border: "1px solid #e0e0e0",
          borderRadius: 4,
          padding: "1rem",
          background: "#fafafa",
          fontSize: "0.9rem",
          color: "#333",
        }}
      >
        {selected.eml_path
          ? <span style={{ color: "#888" }}>Body loaded from local .eml — not yet rendered.</span>
          : <span style={{ color: "#888" }}>Message not yet downloaded.</span>}
      </div>
    </article>
  );
}
