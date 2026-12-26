import { create } from "zustand";
import { useMail } from "./mail";

export interface MailUndoEntry {
  noticeId: number;
  label: string;
  run: () => Promise<void>;
}

export interface MailUndoState {
  pending: MailUndoEntry | null;
  running: boolean;
  setPending: (entry: MailUndoEntry | null) => void;
  clear: () => void;
  runUndo: () => Promise<void>;
}

export const useMailUndo = create<MailUndoState>((set, get) => ({
  pending: null,
  running: false,

  setPending: (entry) => set({ pending: entry }),

  clear: () => set({ pending: null }),

  runUndo: async () => {
    const { pending, running } = get();
    if (!pending || running) return;
    set({ pending: null, running: true });
    const currentNotice = useMail.getState().actionNotice;
    if (currentNotice?.id === pending.noticeId) {
      useMail.getState().clearActionNotice();
    }
    try {
      await pending.run();
    } finally {
      set({ running: false });
    }
  },
}));
