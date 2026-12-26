import { create } from "zustand";
import { describeIpcError } from "@/lib/ipcError";
import {
  mailListSnoozes,
  mailSnoozeThread,
  mailUnsnoozeThread,
  type MailSnoozeEntry,
  type MailThreadSummary,
} from "../lib/tauri";
import { useMail } from "./mail";
import { createActionNotice } from "./mailOptimistic";
import { useMailUndo } from "./mailUndo";

export function formatSnoozeUntil(untilMs: number, now = new Date()): string {
  const target = new Date(untilMs);
  const startOfToday = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate(),
  ).getTime();
  const startOfTarget = new Date(
    target.getFullYear(),
    target.getMonth(),
    target.getDate(),
  ).getTime();
  const dayDiff = Math.round((startOfTarget - startOfToday) / 86_400_000);

  const timeStr = target.toLocaleTimeString(undefined, {
    hour: "numeric",
    minute: "2-digit",
  });
  if (dayDiff === 0) return `Today, ${timeStr}`;
  if (dayDiff === 1) return `Tomorrow, ${timeStr}`;
  const dateStr = target.toLocaleDateString(undefined, {
    weekday: "short",
    month: "short",
    day: "numeric",
  });
  return `${dateStr}, ${timeStr}`;
}

export interface MailSnoozeState {
  snoozes: MailSnoozeEntry[];
  snoozedViewActive: boolean;
  loading: boolean;
  error: string | null;
  loadSnoozes: (accountId: string) => Promise<void>;
  setSnoozedViewActive: (active: boolean) => void;
  snoozeThread: (
    accountId: string,
    thread: MailThreadSummary,
    untilMs: number,
    noReply?: boolean,
  ) => Promise<MailSnoozeEntry | null>;
  unsnoozeThread: (
    accountId: string,
    threadId: string,
    restoreToInbox?: boolean,
  ) => Promise<void>;
}

function upsertSnooze(
  list: MailSnoozeEntry[],
  entry: MailSnoozeEntry,
): MailSnoozeEntry[] {
  const filtered = list.filter(
    (item) =>
      !(item.accountId === entry.accountId && item.threadId === entry.threadId),
  );
  return [...filtered, entry].sort((a, b) => a.untilMs - b.untilMs);
}

export const useMailSnooze = create<MailSnoozeState>((set) => ({
  snoozes: [],
  snoozedViewActive: false,
  loading: false,
  error: null,

  loadSnoozes: async (accountId) => {
    set({ loading: true, error: null });
    try {
      const snoozes = await mailListSnoozes(accountId);
      if (useMail.getState().activeAccountId !== accountId) return;
      set({
        snoozes: snoozes.slice().sort((a, b) => a.untilMs - b.untilMs),
        loading: false,
      });
    } catch (err) {
      set({ error: describeIpcError(err), loading: false });
    }
  },

  setSnoozedViewActive: (active) => set({ snoozedViewActive: active }),

  snoozeThread: async (accountId, thread, untilMs, noReply = false) => {
    set({ error: null });
    try {
      const entry = await mailSnoozeThread(
        accountId,
        thread.id,
        untilMs,
        noReply,
      );
      set((state) => ({
        snoozes: upsertSnooze(state.snoozes, entry),
      }));

      const mailState = useMail.getState();
      const notice = createActionNotice(
        `Snoozed until ${formatSnoozeUntil(untilMs)}`,
      );

      if (mailState.activeAccountId === accountId) {
        const activeMailbox = mailState.mailboxes.find(
          (mb) => mb.id === mailState.activeMailboxId,
        );
        const activeRole = activeMailbox?.role?.toLowerCase() ?? null;
        if (activeRole !== "archive") {
          const visibleList = mailState.searchResults ?? mailState.threads;
          const oldIdx = visibleList.findIndex((t) => t.id === thread.id);
          const nextThreads = mailState.threads.filter(
            (t) => t.id !== thread.id,
          );
          const nextSearch = mailState.searchResults
            ? mailState.searchResults.filter((t) => t.id !== thread.id)
            : null;
          const nextVisible = nextSearch ?? nextThreads;
          const wasActive = mailState.activeThreadId === thread.id;
          const replacement = wasActive
            ? oldIdx >= 0
              ? (nextVisible[oldIdx] ?? nextVisible[oldIdx - 1] ?? null)
              : (nextVisible[0] ?? null)
            : null;

          useMail.setState({
            threads: nextThreads,
            searchResults: nextSearch,
            ...(wasActive
              ? {
                  activeThreadId: replacement?.id ?? null,
                  activeThread: null,
                }
              : {}),
            actionNotice: notice,
          });
          if (wasActive && replacement) {
            void useMail.getState().selectThread(replacement.id);
          }
        } else {
          useMail.setState({ actionNotice: notice });
        }
      } else {
        useMail.setState({ actionNotice: notice });
      }

      useMailUndo.getState().setPending({
        noticeId: notice.id,
        label: notice.message,
        run: async () => {
          await useMailSnooze
            .getState()
            .unsnoozeThread(accountId, thread.id, true);
        },
      });

      return entry;
    } catch (err) {
      const message = describeIpcError(err);
      set({ error: message });
      useMail.setState({ error: message });
      return null;
    }
  },

  unsnoozeThread: async (accountId, threadId, restoreToInbox = true) => {
    set({ error: null });
    try {
      await mailUnsnoozeThread(accountId, threadId, restoreToInbox);
      set((state) => ({
        snoozes: state.snoozes.filter(
          (item) =>
            !(item.accountId === accountId && item.threadId === threadId),
        ),
      }));
      const notice = createActionNotice("Unsnoozed conversation");
      useMail.setState({ actionNotice: notice });
      if (useMail.getState().activeAccountId === accountId) {
        void useMail.getState().applySyncEvent({
          accountId,
          syncedAt: Date.now(),
        });
      }
    } catch (err) {
      const message = describeIpcError(err);
      set({ error: message });
      useMail.setState({ error: message });
    }
  },
}));
