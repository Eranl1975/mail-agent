import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { listMessages, markRead, startSync } from "@/api/ipc";
import type { Message, ListMessagesRequest } from "@/types";

interface MessagesState {
  messages: Message[];
  selected: Message | null;
  loading: boolean;
  error: string | null;
  currentAccountId: string | null;
  currentFolder: string;
  syncing: boolean;
  fetchMessages: (req: ListMessagesRequest) => Promise<void>;
  selectMessage: (msg: Message | null) => void;
  setCurrentAccount: (id: string | null) => void;
  setCurrentFolder: (folder: string) => void;
  syncAccount: (accountId: string) => Promise<void>;
  setupSyncListener: () => Promise<void>;
}

export const useMessagesStore = create<MessagesState>((set, get) => ({
  messages: [],
  selected: null,
  loading: false,
  error: null,
  currentAccountId: null,
  currentFolder: "INBOX",
  syncing: false,

  fetchMessages: async (req: ListMessagesRequest) => {
    set({ loading: true, error: null });
    try {
      const messages = await listMessages(req);
      set({ messages, loading: false });
    } catch (e) {
      set({ error: String(e), loading: false });
    }
  },

  selectMessage: (msg) => {
    set({ selected: msg });
    if (msg && !msg.is_read) {
      // Optimistic UI update — clear bold immediately
      set((s) => ({
        messages: s.messages.map((m) =>
          m.id === msg.id ? { ...m, is_read: true } : m
        ),
      }));
      // Persist to DB best-effort
      markRead(msg.id).catch(() => {});
    }
  },

  setCurrentAccount: (id) => {
    set({ currentAccountId: id, currentFolder: "INBOX", selected: null });
    if (id) {
      get().fetchMessages({ account_id: id, folder: "INBOX", unread_only: false, limit: 50, offset: 0 });
    }
  },

  setCurrentFolder: (folder) => {
    set({ currentFolder: folder, selected: null });
  },

  syncAccount: async (accountId: string) => {
    const { currentFolder } = get();
    set({ syncing: true, error: null });
    try {
      await startSync(accountId);
      await get().fetchMessages({ account_id: accountId, folder: currentFolder, unread_only: false, limit: 50, offset: 0 });
    } catch (e) {
      set({ error: String(e) });
    } finally {
      set({ syncing: false });
    }
  },

  setupSyncListener: async () => {
    await listen("sync:updated", () => {
      const { currentAccountId, currentFolder, fetchMessages } = get();
      if (currentAccountId) {
        fetchMessages({ account_id: currentAccountId, folder: currentFolder, unread_only: false, limit: 50, offset: 0 });
      }
    });
  },
}));
