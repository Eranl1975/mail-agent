import { create } from "zustand";
import { listAccounts, removeAccount } from "@/api/ipc";
import type { Account } from "@/types";

interface AccountsState {
  accounts: Account[];
  loading: boolean;
  error: string | null;
  fetchAccounts: () => Promise<void>;
  removeAccount: (id: string) => Promise<void>;
}

export const useAccountsStore = create<AccountsState>((set) => ({
  accounts: [],
  loading: false,
  error: null,

  fetchAccounts: async () => {
    set({ loading: true, error: null });
    try {
      const accounts = await listAccounts();
      set({ accounts, loading: false });
    } catch (e) {
      set({ error: String(e), loading: false });
    }
  },

  removeAccount: async (id: string) => {
    await removeAccount(id);
    set((s) => ({ accounts: s.accounts.filter((a) => a.id !== id) }));
  },
}));
