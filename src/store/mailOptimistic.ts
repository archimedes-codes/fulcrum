import { describeIpcError } from "@/lib/ipcError";
import {
  mailGetThread,
  mailListMailboxes,
  mailMutateMessages,
  type MailMarkReadMode,
  type MailMutation,
  type MailSettings,
  type MailThreadDetail,
  type MailThreadSummary,
  type Mailbox,
} from "../lib/tauri";
import {
  fetchThreadPage,
  listTokenOf,
  loadedRangeLimit,
  threadPageState,
  type MailSmartFilter,
} from "../lib/mailPaging";
import { useMailUndo } from "./mailUndo";

export interface MailActionNotice {
  id: number;
  message: string;
}

export interface MailOptimisticSnapshot {
  threads: MailThreadSummary[];
  searchResults: MailThreadSummary[] | null;
  mailboxes: Mailbox[];
  activeThreadId: string | null;
  activeThread: MailThreadDetail | null;
}

export interface MailOptimisticPatch {
  threads: MailThreadSummary[];
  searchResults: MailThreadSummary[] | null;
  mailboxes: Mailbox[];
  activeThreadId: string | null;
  activeThread: MailThreadDetail | null;
  noticeMessage: string;
  removedActive: boolean;
}

let nextNoticeId = 1;

export function createActionNotice(message: string): MailActionNotice {
  return { id: nextNoticeId++, message };
}

export function describeMutationAction(mutation: MailMutation): string {
  switch (mutation.kind) {
    case "archive":
      return "Archived conversation";
    case "trash":
      return "Moved to Trash";
    case "restoreToInbox":
      return "Moved to Inbox";
    case "moveToMailbox":
      return "Moved conversation";
    case "markSeen":
      return mutation.seen ? "Marked as read" : "Marked as unread";
    case "setFlagged":
      return mutation.flagged ? "Starred" : "Removed star";
    case "junk":
      return mutation.junk ? "Reported as junk" : "Reported as not junk";
  }
}

export function defaultMailSettings(): MailSettings {
  return {
    undoSendSecs: 8,
    translationModel: null,
    syncDays: 90,
    maxBootstrapThreads: 500,
    blobCacheMb: 256,
    autoSuggestSpaces: false,
    notifyNewMail: true,
    notificationActions: ["archive", "markRead"],
    markReadOnView: true,
    remoteImageAllowedDomains: [],
    previewActions: ["archive", "star", "markRead", "junk"],
    swipeRight: "archive",
    swipeLeft: "snooze",
    swipeLeftFull: "trash",
    swipeMouseEnabled: false,
    markReadMode: "immediately",
    writeLikeMe: false,
    answerTokenLimit: 10_000,
    mailAiModel: null,
    lastTranslateLanguage: null,
    voiceAcknowledgedHosts: [],
  };
}

export function normalizeDomain(raw: string): string | null {
  const trimmed = raw.trim().toLowerCase().replace(/^@+/, "");
  if (!trimmed || !trimmed.includes(".") || /\s/.test(trimmed)) return null;
  return trimmed;
}

export function senderDomainOf(email?: string | null): string | null {
  if (!email) return null;
  const at = email.lastIndexOf("@");
  if (at < 0) return null;
  return normalizeDomain(email.slice(at + 1));
}

/**
 * Whether a mutation removes the row from EVERY mailbox the conversation could
 * still appear in. Archive/Trash replace membership wholesale (`vec![...]`), and
 * `moveToMailbox` replaces it too, so those keep the role-constant test below.
 *
 * Junk is the exception: its wire patch is a SET DIFFERENCE — junking removes
 * only INBOX and adds Junk, un-junking removes only Junk — so the rows that
 * leave the view are exactly the threads whose membership in the SOURCE mailbox
 * is gone. A conversation that keeps a mailbox membership (a reply in Archive
 * inside a junk conversation, or an Archive membership on an un-junked thread)
 * must stay visible: closing it and selecting a neighbour would drop the user
 * off a conversation that still belongs in the current list.
 */
function removesFromCurrentView(
  mutation: MailMutation,
  activeMailboxId: string | null,
  mailboxes: Mailbox[],
  summary?: MailThreadSummary,
): boolean {
  const activeMailbox =
    activeMailboxId !== null
      ? mailboxes.find((mb) => mb.id === activeMailboxId)
      : undefined;
  const activeRole = activeMailbox?.role?.toLowerCase() ?? null;
  switch (mutation.kind) {
    case "archive":
      return activeRole !== "archive";
    case "trash":
      return activeRole !== "trash";
    case "restoreToInbox":
      return activeRole === "archive" || activeRole === "trash";
    case "moveToMailbox":
      return activeMailboxId !== null && mutation.mailboxId !== activeMailboxId;
    case "junk": {
      // Membership-driven: removal keys off the membership ACTUALLY REMOVED
      // (INBOX when junking, Junk when un-junking), not off the active view
      // being the destination. A null summary or an unknown active mailbox
      // means nothing can be proven, so the row stays and the refresh
      // reconciles.
      const sourceRole = mutation.junk ? "inbox" : "junk";
      if (!summary || activeRole !== sourceRole) return false;
      const sourceIds = new Set(
        mailboxes
          .filter((mb) => mb.role?.toLowerCase() === sourceRole)
          .map((mb) => mb.id),
      );
      // The current view IS the source mailbox, so the row leaves only if the
      // thread actually HOLDS that membership — the membership the wire patch
      // removes. Without it the patch removes nothing from this view.
      return summary.mailboxIds.some((id) => sourceIds.has(id));
    }
    case "markSeen":
    case "setFlagged":
      return false;
  }
}

function updateSummary(
  summary: MailThreadSummary,
  mutation: MailMutation,
): MailThreadSummary {
  switch (mutation.kind) {
    case "markSeen":
      return {
        ...summary,
        unreadCount: mutation.seen ? 0 : Math.max(1, summary.messageCount),
      };
    case "setFlagged":
      return { ...summary, isFlagged: mutation.flagged };
    default:
      // Deliberate no-op, not an oversight: `junk` (and the others here) carry no
      // thread-summary state — `MailThreadSummary` has no `isJunk` field — and the
      // message-level flag lives on the active thread's messages instead.
      return summary;
  }
}

function adjustMailboxUnread(
  mailboxes: Mailbox[],
  mailboxIds: string[],
  unreadDelta: number,
  threadDelta: number,
): Mailbox[] {
  if (unreadDelta === 0 && threadDelta === 0) return mailboxes;
  const target = new Set(mailboxIds);
  return mailboxes.map((mb) => {
    if (!target.has(mb.id)) return mb;
    return {
      ...mb,
      unreadThreads: Math.max(0, mb.unreadThreads + unreadDelta),
      unreadEmails: Math.max(0, mb.unreadEmails + unreadDelta),
      totalThreads: Math.max(0, mb.totalThreads + threadDelta),
    };
  });
}

export function applyOptimisticMutation(
  state: MailOptimisticSnapshot & { activeMailboxId: string | null },
  targetThreadId: string | null,
  mutation: MailMutation,
): MailOptimisticPatch {
  const noticeMessage = describeMutationAction(mutation);
  if (!targetThreadId) {
    return {
      threads: state.threads,
      searchResults: state.searchResults,
      mailboxes: state.mailboxes,
      activeThreadId: state.activeThreadId,
      activeThread: state.activeThread,
      noticeMessage,
      removedActive: false,
    };
  }

  const targetSummary =
    state.threads.find((t) => t.id === targetThreadId) ??
    state.searchResults?.find((t) => t.id === targetThreadId) ??
    (state.activeThread?.summary.id === targetThreadId
      ? state.activeThread.summary
      : undefined);

  const removes = removesFromCurrentView(
    mutation,
    state.activeMailboxId,
    state.mailboxes,
    targetSummary,
  );

  if (removes) {
    const visibleList = state.searchResults ?? state.threads;
    const oldIdx = visibleList.findIndex((t) => t.id === targetThreadId);
    const nextThreads = state.threads.filter((t) => t.id !== targetThreadId);
    const nextSearch = state.searchResults
      ? state.searchResults.filter((t) => t.id !== targetThreadId)
      : null;
    const nextVisible = nextSearch ?? nextThreads;

    const wasActive = state.activeThreadId === targetThreadId;
    let nextActiveId = state.activeThreadId;
    let nextActiveThread = state.activeThread;
    if (wasActive) {
      const replacement =
        oldIdx >= 0
          ? (nextVisible[oldIdx] ?? nextVisible[oldIdx - 1] ?? null)
          : (nextVisible[0] ?? null);
      nextActiveId = replacement?.id ?? null;
      nextActiveThread = null;
    }

    const wasUnread = (targetSummary?.unreadCount ?? 0) > 0;
    const nextMailboxes = targetSummary
      ? adjustMailboxUnread(
          state.mailboxes,
          targetSummary.mailboxIds,
          wasUnread ? -1 : 0,
          -1,
        )
      : state.mailboxes;

    return {
      threads: nextThreads,
      searchResults: nextSearch,
      mailboxes: nextMailboxes,
      activeThreadId: nextActiveId,
      activeThread: nextActiveThread,
      noticeMessage,
      removedActive: wasActive,
    };
  }

  const nextThreads = state.threads.map((t) =>
    t.id === targetThreadId ? updateSummary(t, mutation) : t,
  );
  const nextSearch = state.searchResults
    ? state.searchResults.map((t) =>
        t.id === targetThreadId ? updateSummary(t, mutation) : t,
      )
    : null;

  let nextActiveThread = state.activeThread;
  if (state.activeThread && state.activeThread.summary.id === targetThreadId) {
    nextActiveThread = {
      summary: updateSummary(state.activeThread.summary, mutation),
      messages: state.activeThread.messages.map((m) => {
        if (mutation.kind === "markSeen") return { ...m, isSeen: mutation.seen };
        if (mutation.kind === "setFlagged") {
          return { ...m, isFlagged: mutation.flagged };
        }
        if (mutation.kind === "junk") return { ...m, isJunk: mutation.junk };
        return m;
      }),
    };
  }

  let nextMailboxes = state.mailboxes;
  if (mutation.kind === "markSeen" && targetSummary) {
    const wasUnread = targetSummary.unreadCount > 0;
    const unreadDelta =
      mutation.seen && wasUnread ? -1 : !mutation.seen && !wasUnread ? 1 : 0;
    nextMailboxes = adjustMailboxUnread(
      state.mailboxes,
      targetSummary.mailboxIds,
      unreadDelta,
      0,
    );
  }

  return {
    threads: nextThreads,
    searchResults: nextSearch,
    mailboxes: nextMailboxes,
    activeThreadId: state.activeThreadId,
    activeThread: nextActiveThread,
    noticeMessage,
    removedActive: false,
  };
}

export interface OptimisticMutationStoreState extends MailOptimisticSnapshot {
  activeAccountId: string | null;
  activeMailboxId: string | null;
  smartFilter: MailSmartFilter;
  listVersion: number;
  threadOffset: number;
  threadsHasMore: boolean;
  loading: boolean;
  error: string | null;
  actionNotice: MailActionNotice | null;
  /**
   * Read by `markThreadReadOnView`. The real store carries it (`mail.ts`), and
   * this interface is the slice both that helper and `executeOptimisticMutation`
   * are handed, so the helper's `settings?.markReadOnView` read has to be
   * expressible here — a `MailSettings` field is deliberately NOT added to
   * `MailSettings` itself, which several test files hand-write in full.
   */
  settings: MailSettings | null;
}

/**
 * Install a freshly loaded thread as the open one, honouring `markReadOnView`.
 *
 * THE INVARIANT: a conversation the reading pane has just DISPLAYED has been
 * viewed. Two paths display one: `selectThread`, and the optimistic mutation that
 * removes the open thread and shows its neighbour in the same tick. The mark-read
 * rule used to live only in the first, so the second — a thread the user is
 * looking at — stayed unread: bold in the list, its mailbox badge never clearing,
 * and unread again after the next sync reconciled the provider, which had never
 * been told. That is why this lives here rather than in either call site: a rule
 * about what "viewed" means has to be stated once for every path that views.
 *
 * The server write is fire-and-forget with a swallowing `catch`, exactly as
 * `selectThread` has always done it. Marking read is a courtesy to the provider,
 * not a user-visible action with an undo: the local state is already correct, a
 * failed write is reconciled by the next sync, and surfacing an error banner for
 * it would report a failure the user cannot see or act on.
 */
let pendingMarkReadTimer: ReturnType<typeof setTimeout> | null = null;

export function cancelPendingMarkReadOnView(): void {
  if (pendingMarkReadTimer !== null) {
    clearTimeout(pendingMarkReadTimer);
    pendingMarkReadTimer = null;
  }
}

function resolveMarkReadMode(settings: MailSettings | null): MailMarkReadMode {
  if (!settings) return "immediately";
  // Preserve compatibility with callers/settings that toggle `markReadOnView: false`
  // without explicitly updating `markReadMode`.
  if (settings.markReadOnView === false && settings.markReadMode === "immediately") {
    return "manually";
  }
  const mode = settings.markReadMode;
  if (mode === "immediately" || mode === "after2s" || mode === "manually") {
    return mode;
  }
  return settings.markReadOnView ? "immediately" : "manually";
}

export function markThreadReadOnView(
  get: () => OptimisticMutationStoreState,
  set: (patch: Partial<OptimisticMutationStoreState>) => void,
  accountId: string,
  threadId: string,
  detail: MailThreadDetail | null,
): void {
  cancelPendingMarkReadOnView();

  const mode = resolveMarkReadMode(get().settings);
  const unreadIds =
    mode !== "manually" && detail
      ? detail.messages.filter((m) => !m.isSeen && !m.isDraft).map((m) => m.id)
      : [];
  if (!detail || unreadIds.length === 0) {
    set({ activeThread: detail });
    return;
  }

  const applyMarkReadNow = () => {
    const cur = get();
    const activeDetail =
      cur.activeThread?.summary.id === threadId ? cur.activeThread : detail;
    const patch = applyOptimisticMutation(
      {
        threads: cur.threads,
        searchResults: cur.searchResults,
        mailboxes: cur.mailboxes,
        activeMailboxId: cur.activeMailboxId,
        activeThreadId: threadId,
        activeThread: activeDetail,
      },
      threadId,
      { kind: "markSeen", seen: true },
    );
    set({
      threads: patch.threads,
      searchResults: patch.searchResults,
      mailboxes: patch.mailboxes,
      activeThread: patch.activeThread,
    });
    void mailMutateMessages(accountId, unreadIds, {
      kind: "markSeen",
      seen: true,
    }).catch(() => {
      // Best-effort server sync for mark-read-on-view; next sync reconciles.
    });
  };

  if (mode === "immediately") {
    applyMarkReadNow();
    return;
  }

  // "after2s": display immediately as unread, then mark read after 2000ms if still viewing.
  set({ activeThread: detail });
  const initialMailboxId = get().activeMailboxId;
  pendingMarkReadTimer = setTimeout(() => {
    pendingMarkReadTimer = null;
    const cur = get();
    if (
      cur.activeAccountId !== accountId ||
      cur.activeThreadId !== threadId ||
      cur.activeMailboxId !== initialMailboxId
    ) {
      return;
    }
    applyMarkReadNow();
  }, 2000);
}

interface PendingOptimisticOp {
  opId: number;
  targetThreadId: string | null;
  mutation: MailMutation;
}

interface ViewBaseSnapshot {
  threads: MailThreadSummary[];
  searchResults: MailThreadSummary[] | null;
  mailboxes: Mailbox[];
  activeMailboxId: string | null;
}

interface ViewPendingState {
  base: ViewBaseSnapshot;
  ops: PendingOptimisticOp[];
  hadSuccess: boolean;
  lastOptimisticVersion: number;
  pendingMarkReadThreadId: string | null;
}

let nextOpId = 1;
const pendingByView = new Map<string, ViewPendingState>();

/**
 * Clear module-scoped optimistic mutation bookkeeping between tests.
 * Called from `resetStores()` so in-flight ledgers never leak across cases.
 */
export function resetMailOptimisticState(): void {
  cancelPendingMarkReadOnView();
  pendingByView.clear();
  nextOpId = 1;
  nextNoticeId = 1;
}

function viewKeyOf(
  accountId: string | null,
  mailboxId: string | null,
  smartFilter: MailSmartFilter,
): string {
  return `${accountId ?? ""}\0${mailboxId ?? ""}\0${smartFilter}`;
}

function replayPendingOps(
  base: ViewBaseSnapshot,
  ops: readonly PendingOptimisticOp[],
  activeThreadId: string | null,
  activeThread: MailThreadDetail | null,
): MailOptimisticSnapshot {
  let acc: MailOptimisticSnapshot = {
    threads: base.threads,
    searchResults: base.searchResults,
    mailboxes: base.mailboxes,
    activeThreadId,
    activeThread,
  };
  for (const op of ops) {
    const next = applyOptimisticMutation(
      { ...acc, activeMailboxId: base.activeMailboxId },
      op.targetThreadId,
      op.mutation,
    );
    acc = {
      threads: next.threads,
      searchResults: next.searchResults,
      mailboxes: next.mailboxes,
      activeThreadId: next.activeThreadId,
      activeThread: next.activeThread,
    };
  }
  return acc;
}

/**
 * Shared optimistic mutation executor for `mutateSelected` and `mutateThread`:
 * applies the optimistic patch synchronously, tracks overlapping in-flight ops
 * per view (`accountId` + `mailboxId` + `smartFilter`), resolves email ids if
 * needed, sends the provider mutation, reconciles the loaded range once the
 * view's pending queue drains, and replays only surviving ops on rollback
 * without overwriting an unrelated thread selection the user navigated to.
 */
export async function executeOptimisticMutation(
  get: () => OptimisticMutationStoreState,
  set: (patch: Partial<OptimisticMutationStoreState>) => void,
  params: {
    targetThreadId: string | null;
    mutation: MailMutation;
    resolveEmailIds: (accountId: string) => Promise<string[]>;
  },
): Promise<void> {
  const state = get();
  const { activeAccountId } = state;
  if (!activeAccountId) return;

  if (params.mutation.kind === "markSeen" && !params.mutation.seen) {
    cancelPendingMarkReadOnView();
  }

  const vKey = viewKeyOf(
    activeAccountId,
    state.activeMailboxId,
    state.smartFilter,
  );
  const nextVersion = state.listVersion + 1;
  const existing = pendingByView.get(vKey);
  let entry: ViewPendingState;
  if (existing && existing.lastOptimisticVersion === state.listVersion) {
    entry = existing;
    entry.lastOptimisticVersion = nextVersion;
  } else {
    entry = {
      base: {
        threads: state.threads,
        searchResults: state.searchResults,
        mailboxes: state.mailboxes,
        activeMailboxId: state.activeMailboxId,
      },
      ops: [],
      hadSuccess: false,
      lastOptimisticVersion: nextVersion,
      pendingMarkReadThreadId: null,
    };
    pendingByView.set(vKey, entry);
  }

  const op: PendingOptimisticOp = {
    opId: nextOpId++,
    targetThreadId: params.targetThreadId,
    mutation: params.mutation,
  };
  entry.ops.push(op);

  const preOpActiveThreadId = state.activeThreadId;
  const preOpActiveThread = state.activeThread;
  const patch = applyOptimisticMutation(
    {
      threads: state.threads,
      searchResults: state.searchResults,
      mailboxes: state.mailboxes,
      activeThreadId: state.activeThreadId,
      activeThread: state.activeThread,
      activeMailboxId: state.activeMailboxId,
    },
    params.targetThreadId,
    params.mutation,
  );
  const expectedActiveThreadId = patch.activeThreadId;
  const notice = createActionNotice(patch.noticeMessage);

  const inverseMutation: MailMutation | null =
    params.mutation.kind === "archive" || params.mutation.kind === "trash"
      ? { kind: "restoreToInbox" }
      : params.mutation.kind === "junk"
        ? { kind: "junk", junk: !params.mutation.junk }
        : null;

  let resolvedEmailIds: string[] = [];
  let resolveForwardOp: (succeeded: boolean) => void = () => {};
  const forwardOpDone = new Promise<boolean>((resolve) => {
    resolveForwardOp = resolve;
  });

  if (inverseMutation) {
    useMailUndo.getState().setPending({
      noticeId: notice.id,
      label: notice.message,
      run: async () => {
        const succeeded = await forwardOpDone;
        if (!succeeded) return;
        const ids =
          resolvedEmailIds.length > 0
            ? resolvedEmailIds
            : await params.resolveEmailIds(activeAccountId);
        if (ids.length === 0) return;
        await mailMutateMessages(activeAccountId, ids, inverseMutation);
        const cur = get();
        if (cur.activeAccountId !== activeAccountId) return;
        const refreshLimit = loadedRangeLimit(cur.threadOffset);
        const [mailboxes, threads] = await Promise.all([
          mailListMailboxes(activeAccountId),
          fetchThreadPage(
            activeAccountId,
            cur.activeMailboxId,
            cur.smartFilter,
            0,
            refreshLimit,
          ),
        ]);
        const latest = get();
        if (
          latest.activeAccountId === activeAccountId &&
          latest.activeMailboxId === cur.activeMailboxId &&
          latest.smartFilter === cur.smartFilter
        ) {
          set({
            mailboxes,
            threads,
            ...threadPageState(threads, 0, refreshLimit),
            listVersion: latest.listVersion + 1,
          });
        }
      },
    });
  } else {
    useMailUndo.getState().clear();
  }

  set({
    error: null,
    loading: false,
    listVersion: nextVersion,
    threads: patch.threads,
    searchResults: patch.searchResults,
    mailboxes: patch.mailboxes,
    activeThreadId: patch.activeThreadId,
    activeThread: patch.activeThread,
    actionNotice: notice,
  });

  const token = listTokenOf(get());
  const limit = loadedRangeLimit(get().threadOffset);

  const viewMatchesEntry = (cur: OptimisticMutationStoreState): boolean =>
    pendingByView.get(vKey) === entry &&
    cur.activeAccountId === activeAccountId &&
    cur.activeMailboxId === token.mailboxId &&
    cur.smartFilter === token.smartFilter &&
    cur.listVersion === entry.lastOptimisticVersion;

  const reconcileViewFromServer = async (
    reconcileVersion: number,
    markReadThreadId: string | null,
  ): Promise<void> => {
    const atStart = get();
    const sameViewAtStart =
      atStart.activeAccountId === activeAccountId &&
      atStart.activeMailboxId === token.mailboxId &&
      atStart.smartFilter === token.smartFilter &&
      atStart.listVersion === reconcileVersion;
    const targetActiveId = sameViewAtStart ? atStart.activeThreadId : null;

    const [mailboxes, threads, refreshedThread] = await Promise.all([
      mailListMailboxes(activeAccountId),
      fetchThreadPage(
        activeAccountId,
        token.mailboxId,
        token.smartFilter,
        0,
        limit,
      ),
      targetActiveId
        ? mailGetThread(activeAccountId, targetActiveId)
        : Promise.resolve(null),
    ]);
    const cur = get();
    if (
      cur.activeAccountId !== activeAccountId ||
      cur.activeMailboxId !== token.mailboxId ||
      cur.smartFilter !== token.smartFilter ||
      cur.listVersion !== reconcileVersion
    ) {
      return;
    }
    const activeUnchanged = cur.activeThreadId === targetActiveId;
    set({
      mailboxes,
      threads,
      ...threadPageState(threads, 0, limit),
      ...(activeUnchanged && targetActiveId
        ? { activeThread: refreshedThread }
        : {}),
    });
    // Only apply `markReadOnView` when an optimistic mutation removed the
    // previously active thread and revealed a replacement neighbour. Leaving
    // this ungated would immediately re-mark a thread read after the user
    // explicitly clicked "Mark unread" (`markSeen: false`).
    if (
      activeUnchanged &&
      markReadThreadId &&
      targetActiveId === markReadThreadId &&
      refreshedThread
    ) {
      markThreadReadOnView(
        get,
        set,
        activeAccountId,
        targetActiveId,
        refreshedThread,
      );
    }
  };

  const rollbackOp = async (errorMessage: string | null): Promise<void> => {
    if (useMailUndo.getState().pending?.noticeId === notice.id) {
      useMailUndo.getState().clear();
    }
    const idx = entry.ops.findIndex((item) => item.opId === op.opId);
    if (idx >= 0) entry.ops.splice(idx, 1);

    const cur = get();
    if (!viewMatchesEntry(cur)) {
      if (entry.ops.length === 0 && pendingByView.get(vKey) === entry) {
        pendingByView.delete(vKey);
      }
      if (errorMessage !== null) {
        set({ error: errorMessage });
      }
      return;
    }

    // Preserve the user's current selection if they navigated elsewhere while
    // this mutation was in flight; restore the pre-op selection only when they
    // are still sitting on the selection this failed op produced.
    const sameSelection = cur.activeThreadId === expectedActiveThreadId;
    const seedActiveId = sameSelection
      ? preOpActiveThreadId
      : cur.activeThreadId;
    const seedActiveThread = sameSelection
      ? preOpActiveThread
      : cur.activeThread;

    const rebuilt = replayPendingOps(
      entry.base,
      entry.ops,
      seedActiveId,
      seedActiveThread,
    );
    set({
      ...rebuilt,
      ...(errorMessage !== null
        ? {
            actionNotice:
              cur.actionNotice?.id === notice.id ? null : cur.actionNotice,
            error: errorMessage,
          }
        : {}),
    });

    if (entry.ops.length === 0) {
      const shouldReconcile = entry.hadSuccess;
      const reconcileVersion = entry.lastOptimisticVersion;
      const markReadTarget = entry.pendingMarkReadThreadId;
      pendingByView.delete(vKey);
      if (shouldReconcile) {
        try {
          await reconcileViewFromServer(reconcileVersion, markReadTarget);
        } catch {
          // Preserve the rollback error already surfaced above; next sync reconciles.
        }
      }
    }
  };

  try {
    const emailIds = await params.resolveEmailIds(activeAccountId);
    resolvedEmailIds = emailIds;
    if (emailIds.length === 0) {
      resolveForwardOp(false);
      await rollbackOp(null);
      return;
    }
    await mailMutateMessages(activeAccountId, emailIds, params.mutation);
    resolveForwardOp(true);
  } catch (err) {
    resolveForwardOp(false);
    await rollbackOp(describeIpcError(err));
    return;
  }

  // Mutation succeeded on the server: remove from pending queue and fold into
  // the view's base snapshot so any sibling rollback keeps this committed change.
  const idx = entry.ops.findIndex((item) => item.opId === op.opId);
  if (idx >= 0) entry.ops.splice(idx, 1);
  entry.hadSuccess = true;
  if (patch.removedActive && expectedActiveThreadId) {
    entry.pendingMarkReadThreadId = expectedActiveThreadId;
  }
  const folded = applyOptimisticMutation(
    {
      ...entry.base,
      activeThreadId: null,
      activeThread: null,
    },
    op.targetThreadId,
    op.mutation,
  );
  entry.base = {
    threads: folded.threads,
    searchResults: folded.searchResults,
    mailboxes: folded.mailboxes,
    activeMailboxId: entry.base.activeMailboxId,
  };

  if (entry.ops.length > 0) {
    return;
  }

  const reconcileVersion = entry.lastOptimisticVersion;
  const markReadTarget = entry.pendingMarkReadThreadId;
  if (pendingByView.get(vKey) === entry) {
    pendingByView.delete(vKey);
  }
  try {
    await reconcileViewFromServer(reconcileVersion, markReadTarget);
  } catch (err) {
    set({ error: describeIpcError(err) });
  }
}
