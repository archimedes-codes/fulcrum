import { create } from "zustand";
import { describeIpcError } from "@/lib/ipcError";
import {
  mailDeleteClassificationRule,
  mailDeleteSmartView,
  mailDismissThreadReminder,
  mailListClassificationRules,
  mailListSmartViewThreads,
  mailListSmartViews,
  mailReapplyClassificationRules,
  mailReclassifyThread,
  mailSaveClassificationRule,
  mailSaveSmartView,
  type ClassificationRule,
  type ClassificationRuleInput,
  type Mailbox,
  type MailMutation,
  type MailThreadSummary,
  type RuleSuggestion,
  type SmartCategory,
  type SmartView,
  type SmartViewInput,
  type SmartViewThreadItem,
  type SmartViewWithCount,
} from "../lib/tauri";
import { useMail } from "./mail";
import { createActionNotice } from "./mailDefaults";
import { updateSummary } from "./mailSearchSummary";
import { useMailSnooze } from "./mailSnooze";

const PAGE_SIZE = 50;

export interface MailSmartViewsState {
  views: SmartViewWithCount[];
  allViews: SmartViewWithCount[];
  rules: ClassificationRule[];
  rulesLoading: boolean;
  activeSmartViewId: string | null;
  threads: SmartViewThreadItem[];
  threadOffset: number;
  threadsHasMore: boolean;
  loading: boolean;
  /** Identifies the newest Smart View refresh; checked at the async write. */
  refreshGeneration: number;
  error: string | null;
  loadViews: (accountId: string) => Promise<void>;
  loadAllViews: (accountId: string) => Promise<void>;
  loadRules: (accountId?: string | null) => Promise<void>;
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
  toggleRule: (rule: ClassificationRule, enabled: boolean) => Promise<boolean>;
  deleteRule: (ruleId: string) => Promise<boolean>;
  reapplyRules: (accountId: string) => Promise<number>;
  applyRuleSuggestions: (
    accountId: string | null,
    suggestions: RuleSuggestion[],
  ) => Promise<number>;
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
  allViews: [],
  rules: [],
  rulesLoading: false,
  activeSmartViewId: null,
  threads: [],
  threadOffset: 0,
  threadsHasMore: false,
  loading: false,
  refreshGeneration: 0,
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

  loadAllViews: async (accountId) => {
    try {
      const allViews = await mailListSmartViews(accountId, true);
      if (useMail.getState().activeAccountId !== accountId) return;
      set({ allViews });
    } catch (err) {
      set({ error: describeIpcError(err) });
    }
  },

  selectSmartView: async (accountId, viewId) => {
    useMailSnooze.getState().setSnoozedViewActive(false);
    // Clear any stale folder selection and search results so Smart View triage
    // and search isolation are never scoped to a previous mailbox.
    useMail.setState({
      activeMailboxId: null,
      searchResults: null,
      searchQuery: "",
    });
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
    const generation = get().refreshGeneration + 1;
    set({ refreshGeneration: generation });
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
          generation === get().refreshGeneration &&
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
        if (get().allViews.length > 0) {
          await get().loadAllViews(accountId);
        }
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
          if (get().allViews.length > 0) {
            await get().loadAllViews(accountId);
          }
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
      await get().loadRules(accountId);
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

  loadRules: async (accountId) => {
    set({ rulesLoading: true, error: null });
    try {
      const rules = await mailListClassificationRules(accountId ?? null);
      set({ rules, rulesLoading: false });
    } catch (err) {
      set({ error: describeIpcError(err), rulesLoading: false });
    }
  },

  toggleRule: async (rule, enabled) => {
    set({ error: null });
    try {
      const updated = await mailSaveClassificationRule({
        id: rule.id,
        accountId: rule.accountId,
        matchType: rule.matchType,
        matchValue: rule.matchValue,
        targetCategory: rule.targetCategory,
        source: rule.source,
        reason: rule.reason,
        enabled,
      });
      set((state) => ({
        rules: state.rules.map((r) => (r.id === updated.id ? updated : r)),
      }));
      const accountId = useMail.getState().activeAccountId;
      if (accountId) {
        await get().refreshForAccount(accountId);
      }
      return true;
    } catch (err) {
      set({ error: describeIpcError(err) });
      return false;
    }
  },

  deleteRule: async (ruleId) => {
    set({ error: null });
    try {
      const deleted = await mailDeleteClassificationRule(ruleId);
      if (deleted) {
        set((state) => ({
          rules: state.rules.filter((r) => r.id !== ruleId),
        }));
        const accountId = useMail.getState().activeAccountId;
        if (accountId) {
          await get().refreshForAccount(accountId);
        }
        useMail.setState({
          actionNotice: createActionNotice("Classification rule deleted"),
        });
      }
      return deleted;
    } catch (err) {
      set({ error: describeIpcError(err) });
      return false;
    }
  },

  reapplyRules: async (accountId) => {
    set({ error: null });
    try {
      const count = await mailReapplyClassificationRules(accountId);
      await get().refreshForAccount(accountId);
      useMail.setState({
        actionNotice: createActionNotice(
          count > 0
            ? `Re-evaluated rules (${count} message${count === 1 ? "" : "s"} updated)`
            : "All messages already match current rules",
        ),
      });
      return count;
    } catch (err) {
      set({ error: describeIpcError(err) });
      return 0;
    }
  },

  applyRuleSuggestions: async (accountId, suggestions) => {
    set({ error: null });
    let savedCount = 0;
    try {
      for (const s of suggestions) {
        await mailSaveClassificationRule({
          accountId,
          matchType: s.matchType,
          matchValue: s.matchValue,
          targetCategory: s.targetCategory,
          source: "agent_approved",
          reason: s.reason,
          enabled: true,
        });
        savedCount += 1;
      }
      const activeAccountId = accountId ?? useMail.getState().activeAccountId;
      await get().loadRules(activeAccountId);
      if (activeAccountId) {
        await get().refreshForAccount(activeAccountId);
      }
      if (savedCount > 0) {
        useMail.setState({
          actionNotice: createActionNotice(
            `Saved ${savedCount} classification rule${savedCount === 1 ? "" : "s"}`,
          ),
        });
      }
      return savedCount;
    } catch (err) {
      set({ error: describeIpcError(err) });
      return savedCount;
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

export interface SmartViewOptimisticResult {
  viewId: string;
  removed: boolean;
  replacementThreadId: string | null;
  prevThreads: SmartViewThreadItem[];
}

export function applySmartViewOptimisticPatch(
  targetThreadId: string | null | undefined,
  mutation: MailMutation,
  activeThreadId: string | null,
  mailboxes: readonly Mailbox[],
): SmartViewOptimisticResult | null {
  if (!targetThreadId) return null;
  const svState = useMailSmartViews.getState();
  if (svState.activeSmartViewId === null) return null;
  const prevThreads = svState.threads;
  const removes =
    mutation.kind === "archive" ||
    mutation.kind === "trash" ||
    (mutation.kind === "junk" && mutation.junk) ||
    (mutation.kind === "moveToMailbox" &&
      mailboxes.some(
        (mb) =>
          mb.id === mutation.mailboxId &&
          ["trash", "junk", "spam"].includes(mb.role?.toLowerCase() ?? ""),
      ));

  if (removes) {
    const oldIdx = prevThreads.findIndex((i) => i.thread.id === targetThreadId);
    const nextThreads = prevThreads.filter(
      (i) => i.thread.id !== targetThreadId,
    );
    const replacement =
      activeThreadId === targetThreadId
        ? oldIdx >= 0
          ? (nextThreads[oldIdx] ?? nextThreads[oldIdx - 1] ?? null)
          : (nextThreads[0] ?? null)
        : null;
    useMailSmartViews.setState({ threads: nextThreads });
    return {
      viewId: svState.activeSmartViewId,
      removed: true,
      replacementThreadId: replacement?.thread.id ?? null,
      prevThreads,
    };
  }

  const nextThreads = prevThreads.map((item) =>
    item.thread.id === targetThreadId
      ? { ...item, thread: updateSummary(item.thread, mutation) }
      : item,
  );
  useMailSmartViews.setState({ threads: nextThreads });
  return {
    viewId: svState.activeSmartViewId,
    removed: false,
    replacementThreadId: null,
    prevThreads,
  };
}

export function refreshActiveSmartViewIfOpen(accountId: string): void {
  const sv = useMailSmartViews.getState();
  if (sv.activeSmartViewId !== null) void sv.refreshForAccount(accountId);
}

export function rollbackSmartViewPatch(
  svPatch: SmartViewOptimisticResult | null,
): void {
  if (svPatch && useMailSmartViews.getState().activeSmartViewId === svPatch.viewId) {
    useMailSmartViews.setState({ threads: svPatch.prevThreads });
  }
}
