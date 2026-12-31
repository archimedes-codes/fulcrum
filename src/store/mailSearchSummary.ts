import { describeIpcError } from "@/lib/ipcError";
import {
  mailSearch,
  type Mailbox,
  type MailMutation,
  type MailSearchSort,
  type MailThreadSummary,
} from "../lib/tauri";

export interface MailSearchStoreSlice {
  activeAccountId: string | null;
  activeMailboxId: string | null;
  searchQuery: string;
  searchRemote: boolean;
  searchSort: MailSearchSort;
  searchResults: MailThreadSummary[] | null;
  loading: boolean;
  error: string | null;
}

export async function executeMailSearch(
  get: () => MailSearchStoreSlice,
  set: (partial: Partial<MailSearchStoreSlice>) => void,
  query: string,
  remote: boolean,
  sort?: MailSearchSort,
): Promise<void> {
  const trimmed = query.trim();
  const effectiveSort = sort ?? get().searchSort;
  set({
    searchQuery: query,
    searchRemote: remote,
    searchSort: effectiveSort,
    error: null,
  });
  if (!trimmed) {
    set({ searchResults: null });
    return;
  }
  const { activeAccountId, activeMailboxId } = get();
  if (!activeAccountId) return;
  set({ loading: true });
  try {
    const results = await mailSearch({
      accountId: activeAccountId,
      query: trimmed,
      mailboxId: activeMailboxId,
      remote,
      sort: effectiveSort,
    });
    if (
      get().searchQuery !== query ||
      get().searchSort !== effectiveSort ||
      get().searchRemote !== remote
    ) {
      return;
    }
    set({ searchResults: results, loading: false });
  } catch (err) {
    if (
      get().searchQuery !== query ||
      get().searchSort !== effectiveSort ||
      get().searchRemote !== remote
    ) {
      return;
    }
    set({ error: describeIpcError(err), loading: false });
  }
}

export function updateSummary(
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

export function updateSearchSummary(
  summary: MailThreadSummary,
  mutation: MailMutation,
  mailboxes: readonly Mailbox[],
): MailThreadSummary {
  const base = updateSummary(summary, mutation);
  const mailboxIds = searchSummaryMailboxIds(summary, mutation, mailboxes);
  return mailboxIds === null ? base : { ...base, mailboxIds };
}

/** Return the membership to show for a search-result summary, or null if unchanged. */
function searchSummaryMailboxIds(
  summary: MailThreadSummary,
  mutation: MailMutation,
  mailboxes: readonly Mailbox[],
): string[] | null {
  // Mailbox IDs are provider-local. Never let another account's metadata
  // contribute a role or a destination ID to this thread's summary.
  const accountMailboxes = mailboxes.filter(
    (mailbox) => mailbox.accountId === summary.accountId,
  );
  if (accountMailboxes.length === 0) return null;
  const idsForRole = (role: string): string[] =>
    accountMailboxes
      .filter((mailbox) => mailbox.role?.toLowerCase() === role)
      .map((mailbox) => mailbox.id);
  const withoutRoles = (roles: readonly string[]): string[] => {
    const removed = new Set(roles.flatMap((role) => idsForRole(role)));
    return summary.mailboxIds.filter((id) => !removed.has(id));
  };
  const withRole = (role: string, ids: string[]): string[] => {
    const id = idsForRole(role)[0];
    return id !== undefined && !ids.includes(id) ? [...ids, id] : ids;
  };

  switch (mutation.kind) {
    case "archive":
    case "trash": {
      // The JMAP wire patch is a set difference: it adds the destination and
      // removes INBOX, leaving every other mailbox membership untouched. The
      // local mirror's wholesale replacement is not the wire semantics.
      return withRole(mutation.kind, withoutRoles(["inbox"]));
    }
    case "restoreToInbox":
      return withRole("inbox", withoutRoles(["archive", "trash"]));
    case "moveToMailbox":
      return [mutation.mailboxId];
    case "junk": {
      if (mutation.junk && idsForRole("junk").length === 0) return null;
      // Junk is a set difference, unlike Archive/Trash. Un-junk uses the
      // provider's Inbox destination; do not reconstruct the pre-junk folder.
      return mutation.junk
        ? withRole("junk", withoutRoles(["inbox"]))
        : withRole("inbox", withoutRoles(["junk"]));
    }
    default:
      return null;
  }
}
