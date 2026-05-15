import { create } from "zustand";
import { listMessages } from "@/api/ipc";
import type { Message, ListMessagesRequest } from "@/types";

interface MessagesState {
  messages: Message[];
  selected: Message | null;
  loading: boolean;
  error: string | null;
  fetchMessages: (req: ListMessagesRequest) => Promise<void>;
  selectMessage: (msg: Message | null) => void;
}

export const useMessagesStore = create<MessagesState>((set) => ({
  messages: [],
  selected: null,
  loading: false,
  error: null,

  fetchMessages: async (req: ListMessagesRequest) => {
    set({ loading: true, error: null });
    try {
      const messages = await listMessages(req);
      set({ messages, loading: false });
    } catch (e) {
      set({ error: String(e), loading: false });
    }
  },

  selectMessage: (msg) => set({ selected: msg }),
}));
