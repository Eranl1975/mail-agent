import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { listMessages, markRead, startSync } from "@/api/ipc";
import type { Message, ListMessagesRequest } from "@/types";

export const PAGE_SIZE = 25;

interface MessagesState {
  messages: Message[];
  selected: Message | null;
  loading: boolean;
  error: string | null;
  currentAccountId: string | null;
  currentFolder: string;
  syncing: boolean;
  hasMore: boolean;
  fetchMessages: (req: ListMessagesRequest) => Promise<void>;
  loadMore: (req: ListMessagesRequest) => Promise<void>;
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
  hasMore: false,

  fetchMessages: async (req: ListMessagesRequest) => {
    set({ loading: true, error: null });
    const limit = req.limit ?? PAGE_SIZE;
    try {
      const messages = await listMessages({ ...req, limit, offset: 0 });
      set({ messages, loading: false, hasMore: messages.length === limit });
    } catch (e) {
      set({ error: String(e), loading: false });
    }
  },

  loadMore: async (req: ListMessagesRequest) => {
    const { messages } = get();
    set({ loading: true });
    const limit = req.limit ?? PAGE_SIZE;
    try {
      const more = await listMessages({ ...req, limit, offset: messages.length });
      set((s) => ({
        messages: [...s.messages, ...more],
        loading: false,
        hasMore: more.length === limit,
      }));
    } catch (e) {
      set({ error: String(e), loading: false });
    }
  },

  selectMessage: (msg) => {
    set({ selected: msg });
    if (msg && !msg.is_read) {
      set((s) => ({
        messages: s.messages.map((m) =>
          m.id === msg.id ? { ...m, is_read: true } : m
        ),
      }));
      markRead(msg.id).catch(() => {});
    }
  },

  setCurrentAccount: (id) => {
    set({ currentAccountId: id, currentFolder: "INBOX", selected: null, hasMore: false });
    if (id) {
      get().fetchMessages({ account_id: id, folder: "INBOX", unread_only: false, limit: PAGE_SIZE, offset: 0 });
    }
  },

  setCurrentFolder: (folder) => {
    set({ currentFolder: folder, selected: null, hasMore: false });
  },

  syncAccount: async (accountId: string) => {
    const { currentFolder } = get();
    set({ syncing: true, error: null });
    try {
      await startSync(accountId);
      await get().fetchMessages({ account_id: accountId, folder: currentFolder, unread_only: false, limit: PAGE_SIZE, offset: 0 });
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
        fetchMessages({ account_id: currentAccountId, folder: currentFolder, unread_only: false, limit: PAGE_SIZE, offset: 0 });
      }
    });
  },
}));
