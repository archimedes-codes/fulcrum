import {
  mailGetThread,
  mailListMailboxes,
  mailListThreads,
  mailMutateMessages,
  mailSearch,
  type MailMutation,
  type MailThreadSummary,
} from "../lib/tauri";
import { describeIpcError } from "../lib/ipcError";
import { listIsCurrent, listTokenOf, loadedRangeLimit, threadPageState } from "../lib/mailPaging";
import { useMail } from "./mail";
import { useMailUndo } from "./mailUndo";
import { createActionNotice, describeMutationAction } from "./mailDefaults";
import { applyOptimisticMutation } from "./mailOptimistic";
import { useMailSnooze } from "./mailSnooze";
import { useMailSmartViews, applySmartViewOptimisticPatch } from "./mailSmartViews";

export interface BulkMailIO {
  getThread: typeof mailGetThread;
  listMailboxes: typeof mailListMailboxes;
  listThreads: typeof mailListThreads;
  search: typeof mailSearch;
  mutateMessages: typeof mailMutateMessages;
}

export interface BulkMutationResult {
  /** Conversations with at least one confirmed message mutation. */
  succeeded: number;
  /** Failed messages plus conversations whose detail could not be loaded. */
  failed: number;
}

const defaultIO: BulkMailIO = {
  getThread: mailGetThread,
  listMailboxes: mailListMailboxes,
  listThreads: mailListThreads,
  search: mailSearch,
  mutateMessages: mailMutateMessages,
};

interface SuccessfulMessage {
  accountId: string;
  emailId: string;
  /** Null means the existing single-row action has no Undo either. */
  inverse: MailMutation | null;
}

let nextBulkOperation = 0;
let nextBulkRefresh = 0;
const latestBulkRefresh = new Map<string, number>();
const inFlightBulkOperations = new Map<string, number>();

function claimBulkRefresh(accountIds: Iterable<string>): number {
  const operation = ++nextBulkRefresh;
  for (const accountId of accountIds) latestBulkRefresh.set(accountId, operation);
  return operation;
}

function beginBulkOperation(accountIds: Iterable<string>): void {
  for (const accountId of accountIds) {
    inFlightBulkOperations.set(accountId, (inFlightBulkOperations.get(accountId) ?? 0) + 1);
  }
}

function endBulkOperation(accountIds: Iterable<string>): void {
  for (const accountId of accountIds) {
    const count = inFlightBulkOperations.get(accountId) ?? 0;
    if (count <= 1) inFlightBulkOperations.delete(accountId);
    else inFlightBulkOperations.set(accountId, count - 1);
  }
}

function applyBulkOptimisticPatches(
  threads: readonly MailThreadSummary[],
  mutation: MailMutation,
): void {
  for (const thread of threads) {
    const state = useMail.getState();
    if (state.activeAccountId !== thread.accountId) continue;
    const patch = applyOptimisticMutation(state, thread.id, mutation);
    const smartViewPatch = state.searchResults === null
      ? applySmartViewOptimisticPatch(thread.id, mutation, state.activeThreadId, state.mailboxes)
      : null;
    if (smartViewPatch?.removed && state.activeThreadId === thread.id) {
      patch.activeThreadId = smartViewPatch.replacementThreadId;
      patch.activeThread = null;
    }
    useMail.setState({
      threads: patch.threads,
      searchResults: patch.searchResults,
      mailboxes: patch.mailboxes,
      activeThreadId: patch.activeThreadId,
      activeThread: patch.activeThread,
      listVersion: state.listVersion + 1,
    });
  }
}

async function mapWithConcurrency<T, R>(
  items: readonly T[],
  limit: number,
  run: (item: T) => Promise<R>,
): Promise<R[]> {
  const results = new Array<R>(items.length);
  let nextIndex = 0;
  const workers = Array.from({ length: Math.min(limit, items.length) }, async () => {
    while (nextIndex < items.length) {
      const index = nextIndex++;
      results[index] = await run(items[index]!);
    }
  });
  await Promise.all(workers);
  return results;
}

function messageAction(
  message: { isSeen: boolean; isFlagged: boolean; isJunk: boolean },
  mutation: MailMutation,
): { mutate: boolean; inverse: MailMutation | null } {
  switch (mutation.kind) {
    case "archive":
    case "trash":
      return { mutate: true, inverse: { kind: "restoreToInbox" } };
    case "junk":
      return message.isJunk === mutation.junk
        ? { mutate: false, inverse: null }
        : { mutate: true, inverse: { kind: "junk", junk: message.isJunk } };
    case "restoreToInbox":
    case "moveToMailbox":
      // These actions deliberately have no Undo in the single-row path either.
      return { mutate: true, inverse: null };
    case "markSeen":
      return message.isSeen === mutation.seen
        ? { mutate: false, inverse: null }
        : { mutate: true, inverse: { kind: "markSeen", seen: message.isSeen } };
    case "setFlagged":
      return message.isFlagged === mutation.flagged
        ? { mutate: false, inverse: null }
        : { mutate: true, inverse: { kind: "setFlagged", flagged: message.isFlagged } };
  }
}

async function refresh(io: BulkMailIO, accountId: string, operation: number) {
  const state = useMail.getState();
  if (state.activeAccountId !== accountId) return;
  if (operation !== nextBulkRefresh && latestBulkRefresh.get(accountId) !== operation) return;
  if ((inFlightBulkOperations.get(accountId) ?? 0) > 0) return;
  const token = listTokenOf(state);
  const activeThreadId = state.activeThreadId;
  const searchQuery = state.searchQuery;
  const searchRemote = state.searchRemote;
  const searchSort = state.searchSort;
  const limit = loadedRangeLimit(state.threadOffset);
  const [mailboxes, threads, activeThread, searchResults] = await Promise.all([
    io.listMailboxes(accountId),
    io.listThreads({
      accountId,
      mailboxId: token.mailboxId,
      smartCategory: token.smartFilter === "all" ? null : token.smartFilter,
      linkedOnly: false,
      limit,
      offset: 0,
    }),
    activeThreadId ? io.getThread(accountId, activeThreadId) : Promise.resolve(null),
    searchQuery.trim() && state.searchResults !== null
      ? io.search({
          accountId,
          query: searchQuery.trim(),
          mailboxId: token.mailboxId,
          remote: searchRemote,
          sort: searchSort,
        })
      : Promise.resolve(state.searchResults),
  ]);
  const latest = useMail.getState();
  if (!listIsCurrent(token, latest) || latestBulkRefresh.get(accountId) !== operation) return;
  const activeUnchanged = latest.activeThreadId === activeThreadId;
  const searchUnchanged =
    latest.searchQuery === searchQuery &&
    latest.searchRemote === searchRemote &&
    latest.searchSort === searchSort;
  useMail.setState({
    mailboxes,
    threads,
    ...threadPageState(threads, 0, limit),
    ...(searchUnchanged ? { searchResults } : {}),
    ...(activeUnchanged && activeThreadId ? { activeThread } : {}),
    listVersion: latest.listVersion + 1,
  });
  const smartViews = useMailSmartViews.getState();
  if (smartViews.activeSmartViewId !== null) {
    await smartViews.refreshForAccount(accountId);
  }
  if (useMailSnooze.getState().snoozedViewActive) {
    await useMailSnooze.getState().loadSnoozes(accountId);
  }
}

async function refreshSafely(io: BulkMailIO, accountId: string, operation: number) {
  try {
    await refresh(io, accountId, operation);
  } catch (error) {
    useMail.setState({ error: describeIpcError(error) });
  }
}

/**
 * Use one IPC call per message. The JMAP provider can partially apply a
 * multi-message Email/set before returning an error, so only individually
 * confirmed messages are eligible for batch Undo.
 */
export async function mutateThreads(
  threads: readonly MailThreadSummary[],
  mutation: MailMutation,
  io: BulkMailIO = defaultIO,
): Promise<BulkMutationResult> {
  if (threads.length === 0) return { succeeded: 0, failed: 0 };
  const accountIds = new Set(threads.map((thread) => thread.accountId));
  const operation = ++nextBulkOperation;
  beginBulkOperation(accountIds);
  const startingNotice = useMail.getState().actionNotice;
  const startingUndo = useMailUndo.getState().pending;
  const originalMessages = new Map<string, readonly {
    id: string;
    isSeen: boolean;
    isFlagged: boolean;
    isJunk: boolean;
  }[]>();
  for (const thread of threads) {
    const state = useMail.getState();
    if (state.activeThread?.summary.id === thread.id) {
      originalMessages.set(thread.id, state.activeThread.messages);
    }
  }
  applyBulkOptimisticPatches(threads, mutation);
  const successful = new Map<string, SuccessfulMessage[]>();
  let failed = 0;

  try {
    await mapWithConcurrency(threads, 6, async (thread) => {
      const messages: SuccessfulMessage[] = [];
      try {
        const state = useMail.getState();
        const detail = originalMessages.has(thread.id)
          ? state.activeThread
          : await io.getThread(thread.accountId, thread.id);
        const detailMessages = originalMessages.get(thread.id) ?? detail?.messages ?? [];
        if (detailMessages.length === 0) throw new Error("Conversation has no messages");
        for (const message of detailMessages) {
          const action = messageAction(message, mutation);
          if (!action.mutate) continue;
          try {
            await io.mutateMessages(thread.accountId, [message.id], mutation);
            messages.push({ accountId: thread.accountId, emailId: message.id, inverse: action.inverse });
          } catch {
            failed += 1;
          }
        }
        if (messages.length > 0) successful.set(thread.id, messages);
      } catch {
        failed += 1;
      }
    });
  } finally {
    endBulkOperation(accountIds);
  }

  const succeeded = successful.size;
  const refreshOperation = claimBulkRefresh(accountIds);
  await Promise.all([...accountIds].map((accountId) => refreshSafely(io, accountId, refreshOperation)));

  // A newer bulk operation or a single-row action owns the notice and Undo
  // slot. Never overwrite or clear an entry the operation did not create.
  if (operation !== nextBulkOperation) return { succeeded, failed };
  const currentNotice = useMail.getState().actionNotice;
  const currentUndo = useMailUndo.getState().pending;
  const noticeUnchanged = currentNotice === startingNotice;
  const undoUnchanged = currentUndo === startingUndo;
  if (!noticeUnchanged || !undoUnchanged) return { succeeded, failed };

  const notice = createActionNotice(
    failed > 0
      ? `${describeMutationAction(mutation)}; ${failed} item${failed === 1 ? "" : "s"} could not be updated`
      : describeMutationAction(mutation),
  );
  useMail.setState({ actionNotice: notice });
  const undoable = [...successful.values()].flat().filter((entry) => entry.inverse !== null);
  if (undoable.length > 0) {
    useMailUndo.getState().setPending({
      noticeId: notice.id,
      label: notice.message,
      run: async () => {
        beginBulkOperation(accountIds);
        let results: PromiseSettledResult<void>[];
        try {
          results = await Promise.allSettled(undoable.map(async (entry) => {
            await io.mutateMessages(entry.accountId, [entry.emailId], entry.inverse!);
          }));
        } finally {
          endBulkOperation(accountIds);
        }
        const refreshOperation = claimBulkRefresh(accountIds);
        await Promise.all([...accountIds].map((accountId) => refreshSafely(io, accountId, refreshOperation)));
        const rejected = results.filter((result) => result.status === "rejected");
        if (rejected.length > 0) {
          useMail.setState({ error: `${rejected.length} Undo mutation${rejected.length === 1 ? "" : "s"} failed` });
        }
      },
    });
  } else {
    useMailUndo.getState().clear();
  }

  return { succeeded, failed };
}
