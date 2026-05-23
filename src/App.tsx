import { useState, useEffect } from "react";
import { useMessagesStore } from "@/store/messages";
import { Shell } from "@/components/layout/Shell";
import { AccountList } from "@/components/accounts/AccountList";
import { AddAccountModal } from "@/components/accounts/AddAccountModal";
import { MessageList } from "@/components/messages/MessageList";
import { MessageDetail } from "@/components/messages/MessageDetail";
import { ComposeModal } from "@/components/messages/ComposeModal";
import { VoiceReply } from "@/components/voice/VoiceReply";
import { SettingsPage } from "@/components/settings/SettingsPage";

type View = "inbox" | "settings";

export function App() {
  const [view, setView] = useState<View>("inbox");
  const [showAddAccount, setShowAddAccount] = useState(false);
  const [showCompose, setShowCompose] = useState(false);
  const [showVoiceReply, setShowVoiceReply] = useState(false);
  const setupSyncListener = useMessagesStore((s) => s.setupSyncListener);

  useEffect(() => {
    setupSyncListener();
  }, []);

  const sidebar = (
    <div style={{ display: "flex", flexDirection: "column", height: "100%" }}>
      {/* Nav */}
      <nav style={{ padding: "0.75rem" }}>
        <button
          onClick={() => setView("inbox")}
          style={{ display: "block", width: "100%", textAlign: "left", marginBottom: 4, fontWeight: view === "inbox" ? 700 : 400, background: "none", border: "none", cursor: "pointer", padding: "0.3rem 0.5rem", borderRadius: 4, background: view === "inbox" ? "#e8f0fe" : "none" }}
        >
          Inbox
        </button>
        <button
          onClick={() => setView("settings")}
          style={{ display: "block", width: "100%", textAlign: "left", fontWeight: view === "settings" ? 700 : 400, background: "none", border: "none", cursor: "pointer", padding: "0.3rem 0.5rem", borderRadius: 4, background: view === "settings" ? "#e8f0fe" : "none" }}
        >
          Settings
        </button>
      </nav>

      <hr style={{ margin: "0.5rem 0" }} />

      {/* Accounts */}
      <div style={{ flex: 1, overflowY: "auto" }}>
        <div style={{ padding: "0.25rem 0.75rem 0.25rem", fontSize: "0.75rem", color: "#888", fontWeight: 600, textTransform: "uppercase", letterSpacing: "0.05em" }}>
          Accounts
        </div>
        <AccountList />
        <button
          onClick={() => setShowAddAccount(true)}
          style={{ margin: "0.5rem 0.75rem", fontSize: "0.8rem", background: "none", border: "1px solid #ccc", borderRadius: 4, padding: "0.3rem 0.6rem", cursor: "pointer" }}
        >
          + Add account
        </button>
      </div>
    </div>
  );

  const main =
    view === "settings" ? (
      <SettingsPage />
    ) : (
      <div style={{ display: "flex", height: "100%", gap: 0 }}>
        {/* Message list */}
        <div
          style={{
            width: 300,
            borderRight: "1px solid #e0e0e0",
            overflowY: "auto",
          }}
        >
          <div style={{ padding: "0.5rem 0.75rem", borderBottom: "1px solid #eee", display: "flex", alignItems: "center", justifyContent: "space-between" }}>
            <span style={{ fontWeight: 700, fontSize: "0.9rem" }}>Messages</span>
            <div style={{ display: "flex", gap: "0.4rem" }}>
              <button
                onClick={() => setShowCompose(true)}
                style={{ fontSize: "0.75rem", background: "#388e3c", color: "#fff", border: "none", borderRadius: 4, padding: "0.25rem 0.5rem", cursor: "pointer" }}
              >
                Compose
              </button>
              <button
                onClick={() => setShowVoiceReply(true)}
                style={{ fontSize: "0.75rem", background: "#1976d2", color: "#fff", border: "none", borderRadius: 4, padding: "0.25rem 0.5rem", cursor: "pointer" }}
              >
                Voice Reply
              </button>
            </div>
          </div>
          <MessageList />
        </div>

        {/* Message detail */}
        <div style={{ flex: 1, overflowY: "auto", padding: "1rem" }}>
          {showVoiceReply ? (
            <VoiceReply onClose={() => setShowVoiceReply(false)} />
          ) : (
            <MessageDetail />
          )}
        </div>
      </div>
    );

  return (
    <>
      <Shell sidebar={sidebar} main={main} />
      {showAddAccount && (
        <AddAccountModal onClose={() => setShowAddAccount(false)} />
      )}
      {showCompose && (
        <ComposeModal onClose={() => setShowCompose(false)} />
      )}
    </>
  );
}
