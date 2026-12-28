import { create } from "zustand";
import { describeIpcError } from "@/lib/ipcError";
import {
  mailDeleteSmartView,
  mailDismissThreadReminder,
  mailListSmartViewThreads,
  mailListSmartViews,
  mailReclassifyThread,
  mailSaveClassificationRule,
  mailSaveSmartView,
  type ClassificationRule,
  type ClassificationRuleInput,
  type MailThreadSummary,
  type SmartCategory,
  type SmartView,
  type SmartViewInput,
  type SmartViewThreadItem,
  type SmartViewWithCount,
} from "../lib/tauri";
import { useMail } from "./mail";
import { createActionNotice } from "./mailOptimistic";
import { useMailSnooze } from "./mailSnooze";

const PAGE_SIZE = 50;

export interface MailSmartViewsState {
  views: SmartViewWithCount[];
  activeSmartViewId: string | null;
  threads: SmartViewThreadItem[];
  threadOffset: number;
  threadsHasMore: boolean;
  loading: boolean;
  error: string | null;
  loadViews: (accountId: string) => Promise<void>;
  selectSmartView: (accountId: string, viewId: string) => Promise<void>;
  loadMoreSmartViewThreads: () => Promise<void>;
  clearSmartView: () => void;
  refreshForAccount: (accountId: string) => Promise<void>;
  saveSmartView: (input: SmartViewInput) => Promise<SmartView | null>;
  deleteSmartView: (viewId: string) => Promise<boolean>;
  reclassifyThread: (
    accountId: string,
    threadId: string,
    category: SmartCategory,
  ) => Promise<MailThreadSummary | null>;
  saveClassificationRule: (
    input: ClassificationRuleInput,
  ) => Promise<ClassificationRule | null>;
  dismissReminder: (accountId: string, threadId: string) => Promise<boolean>;
}

const CATEGORY_LABELS: Record<SmartCategory, string> = {
  people: "Direct",
  notifications: "Notifications",
  newsletters: "Newsletters",
  invitations: "Invitations",
};

export const useMailSmartViews = create<MailSmartViewsState>((set, get) => ({
  views: [],
  activeSmartViewId: null,
  threads: [],
  threadOffset: 0,
  threadsHasMore: false,
  loading: false,
  error: null,

  loadViews: async (accountId) => {
    try {
      const views = await mailListSmartViews(accountId);
      if (useMail.getState().activeAccountId !== accountId) return;
      set((state) => {
        const stillExists =
          state.activeSmartViewId !== null &&
          views.some((v) => v.id === state.activeSmartViewId);
        return {
          views,
          ...(state.activeSmartViewId !== null && !stillExists
            ? {
                activeSmartViewId: null,
                threads: [],
                threadOffset: 0,
                threadsHasMore: false,
              }
            : {}),
        };
      });
    } catch (err) {
      set({ error: describeIpcError(err) });
    }
  },

  selectSmartView: async (accountId, viewId) => {
    useMailSnooze.getState().setSnoozedViewActive(false);
    // Clear any active search results so the Smart View renders immediately.
    if (useMail.getState().searchResults !== null) {
      useMail.setState({ searchResults: null, searchQuery: "" });
    }
    set({
      activeSmartViewId: viewId,
      loading: true,
      error: null,
      threadOffset: 0,
      threadsHasMore: false,
    });
    try {
      const items = await mailListSmartViewThreads({
        accountId,
        viewId,
        limit: PAGE_SIZE,
        offset: 0,
      });
      if (
        useMail.getState().activeAccountId !== accountId ||
        get().activeSmartViewId !== viewId
      ) {
        return;
      }
      set({
        threads: items,
        threadOffset: items.length,
        threadsHasMore: items.length >= PAGE_SIZE,
        loading: false,
      });
    } catch (err) {
      set({ error: describeIpcError(err), loading: false });
    }
  },

  loadMoreSmartViewThreads: async () => {
    const accountId = useMail.getState().activeAccountId;
    const { activeSmartViewId, loading, threadsHasMore, threadOffset } = get();
    if (!accountId || !activeSmartViewId || loading || !threadsHasMore) return;
    set({ loading: true, error: null });
    try {
      const nextPage = await mailListSmartViewThreads({
        accountId,
        viewId: activeSmartViewId,
        limit: PAGE_SIZE,
        offset: threadOffset,
      });
      if (
        useMail.getState().activeAccountId !== accountId ||
        get().activeSmartViewId !== activeSmartViewId
      ) {
        return;
      }
      set((state) => {
        const existingIds = new Set(state.threads.map((item) => item.thread.id));
        const deduped = nextPage.filter(
          (item) => !existingIds.has(item.thread.id),
        );
        return {
          threads: [...state.threads, ...deduped],
          threadOffset: state.threadOffset + nextPage.length,
          threadsHasMore: nextPage.length >= PAGE_SIZE,
          loading: false,
        };
      });
    } catch (err) {
      set({ error: describeIpcError(err), loading: false });
    }
  },

  clearSmartView: () =>
    set({
      activeSmartViewId: null,
      threads: [],
      threadOffset: 0,
      threadsHasMore: false,
      loading: false,
    }),

  refreshForAccount: async (accountId) => {
    if (useMail.getState().activeAccountId !== accountId) return;
    await get().loadViews(accountId);
    const activeViewId = get().activeSmartViewId;
    if (activeViewId && useMail.getState().activeAccountId === accountId) {
      try {
        const limit = Math.max(PAGE_SIZE, get().threads.length);
        const items = await mailListSmartViewThreads({
          accountId,
          viewId: activeViewId,
          limit,
          offset: 0,
        });
        if (
          useMail.getState().activeAccountId === accountId &&
          get().activeSmartViewId === activeViewId
        ) {
          set({
            threads: items,
            threadOffset: items.length,
            threadsHasMore: items.length >= limit,
          });
        }
      } catch (err) {
        set({ error: describeIpcError(err) });
      }
    }
  },

  saveSmartView: async (input) => {
    set({ error: null });
    try {
      const saved = await mailSaveSmartView(input);
      const accountId = useMail.getState().activeAccountId;
      if (accountId) {
        await get().loadViews(accountId);
        if (get().activeSmartViewId === saved.id) {
          await get().selectSmartView(accountId, saved.id);
        }
      }
      useMail.setState({
        actionNotice: createActionNotice(`Saved view "${saved.name}"`),
      });
      return saved;
    } catch (err) {
      const message = describeIpcError(err);
      set({ error: message });
      return null;
    }
  },

  deleteSmartView: async (viewId) => {
    set({ error: null });
    try {
      const deleted = await mailDeleteSmartView(viewId);
      if (deleted) {
        if (get().activeSmartViewId === viewId) {
          get().clearSmartView();
        }
        const accountId = useMail.getState().activeAccountId;
        if (accountId) {
          await get().loadViews(accountId);
        }
        useMail.setState({
          actionNotice: createActionNotice("Smart View removed"),
        });
      }
      return deleted;
    } catch (err) {
      set({ error: describeIpcError(err) });
      return false;
    }
  },

  reclassifyThread: async (accountId, threadId, category) => {
    set({ error: null });
    try {
      const updated = await mailReclassifyThread(accountId, threadId, category);
      // Update activeThread summary immediately if open.
      const mailState = useMail.getState();
      if (
        mailState.activeThread &&
        mailState.activeThread.summary.id === threadId &&
        mailState.activeThread.summary.accountId === accountId
      ) {
        useMail.setState({
          activeThread: {
            ...mailState.activeThread,
            summary: {
              ...mailState.activeThread.summary,
              smartCategory: updated.smartCategory,
            },
          },
          threads: mailState.threads.map((t) =>
            t.id === threadId ? { ...t, smartCategory: updated.smartCategory } : t,
          ),
          actionNotice: createActionNotice(
            `Moved to ${CATEGORY_LABELS[category]}`,
          ),
        });
      } else {
        useMail.setState({
          threads: mailState.threads.map((t) =>
            t.id === threadId ? { ...t, smartCategory: updated.smartCategory } : t,
          ),
          actionNotice: createActionNotice(
            `Moved to ${CATEGORY_LABELS[category]}`,
          ),
        });
      }
      await get().refreshForAccount(accountId);
      return updated;
    } catch (err) {
      const message = describeIpcError(err);
      set({ error: message });
      useMail.setState({ error: message });
      return null;
    }
  },

  saveClassificationRule: async (input) => {
    set({ error: null });
    try {
      const rule = await mailSaveClassificationRule(input);
      const accountId = useMail.getState().activeAccountId;
      if (accountId) {
        await get().refreshForAccount(accountId);
      }
      useMail.setState({
        actionNotice: createActionNotice(
          `Rule saved: always classify ${rule.matchValue} as ${CATEGORY_LABELS[rule.targetCategory]}`,
        ),
      });
      return rule;
    } catch (err) {
      const message = describeIpcError(err);
      set({ error: message });
      return null;
    }
  },

  dismissReminder: async (accountId, threadId) => {
    set({ error: null });
    try {
      const dismissed = await mailDismissThreadReminder(accountId, threadId);
      if (dismissed) {
        set((state) => ({
          threads: state.threads.filter((item) => item.thread.id !== threadId),
        }));
        useMail.setState({
          actionNotice: createActionNotice("Reminder dismissed"),
        });
        await get().refreshForAccount(accountId);
      }
      return dismissed;
    } catch (err) {
      const message = describeIpcError(err);
      set({ error: message });
      return false;
    }
  },
}));
