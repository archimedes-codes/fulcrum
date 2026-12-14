import {
  mailListIdentities,
  mailListMailboxes,
  mailListThreads,
  type Mailbox,
  type MailIdentity,
  type MailThreadSummary,
  type SmartCategory,
} from "./tauri";

/**
 * The thread-list paging subject: what a page costs, how one is fetched, and
 * what a fetched page implies about whether another exists.
 *
 * Extracted from `store/mail.ts` so the store holds state and transitions and
 * this holds the wire-shaped paging arithmetic. `MailSmartFilter` and
 * `smartFilterQuery` came with it deliberately: `fetchThreadPage` is the only
 * reader of the filter → query mapping, and a `src/lib` module may not reach up
 * into `src/store` (pinned by `lib/layerBoundary.test.ts`), so the filter type
 * lives at the layer that consumes it and `store/mail.ts` re-exports the name to
 * keep its public surface unchanged.
 */
export type MailSmartFilter = SmartCategory | "all";

function smartFilterQuery(filter: MailSmartFilter): {
  smartCategory: SmartCategory | null;
  linkedOnly: boolean;
} {
  if (filter === "all") {
    return { smartCategory: null, linkedOnly: false };
  }
  return { smartCategory: filter, linkedOnly: false };
}

/**
 * The thread page size. `mailListThreads` defaults to `limit: 50, offset: 0` and
 * no caller used to pass either, so browsing stopped at 50 no matter how large
 * the mailbox. The page size stays at the wire default so a page costs the same
 * as the single fetch it replaced.
 */
const THREAD_PAGE_SIZE = 50;

export function fetchThreadPage(
  accountId: string,
  mailboxId: string | null,
  filter: MailSmartFilter,
  offset: number,
  limit = THREAD_PAGE_SIZE,
): Promise<MailThreadSummary[]> {
  const { smartCategory, linkedOnly } = smartFilterQuery(filter);
  return mailListThreads({
    accountId,
    mailboxId,
    smartCategory,
    linkedOnly,
    limit,
    offset,
  });
}

/**
 * The paging bookkeeping a fetched page implies. A short page is the end of the
 * mailbox — the backend clamps `limit` and returns fewer rows than asked for
 * once it runs out — so `threadsHasMore` gates the "Load more" affordance
 * without a second round trip to ask.
 */
export function threadPageState(
  page: MailThreadSummary[],
  offset: number,
  pageSize = THREAD_PAGE_SIZE,
): { threadOffset: number; threadsHasMore: boolean } {
  return {
    threadOffset: offset + page.length,
    // FULL means "there may be another page", so it is a comparison against the
    // size THIS request asked for. A refresh of the loaded range asks for
    // `threadOffset` rows rather than one page, and answering "no more" from a
    // page-size comparison there would turn Load-more off for a mailbox that has
    // more — hence the injected size, defaulted to the page size for every
    // single-page caller.
    threadsHasMore: page.length === pageSize,
  };
}

/**
 * The identity of ONE LIST REQUEST, captured before the `await` that fetches it.
 *
 * THE BUG CLASS THIS ENDS (PR #245 wave 9, two review threads). `loadMoreThreads`
 * checked `activeAccountId` and `activeMailboxId` after its await and nothing else,
 * so a Load-more started under "All" that finished after the user switched to
 * "People" appended the All rows onto the People list — and then wrote back the
 * offset IT had captured, so People resumed from 100 and pages 50-99 were
 * unreachable for the rest of the session. `loading` guards the ENTRY to
 * `loadMoreThreads`, not the world it resumes into, so it cannot help.
 *
 * THE RULE, ONCE, in the composer's own dialect (see `mailComposerIdentity`, whose
 * shape this deliberately copies rather than inventing a second one): capture the
 * token before the await; drop the write if it moved.
 *
 * THREE COORDINATES AND A VERSION, and the version is not redundant with them.
 * Account, mailbox and filter say WHICH VIEW a page belongs to; a background
 * refresh can replace the list while every one of those still matches, so a page
 * also has to know WHICH GENERATION of that view it was issued against.
 * `listVersion` is bumped by every fetch that REPLACES the list, so a page issued
 * before a replacement is stale by construction rather than by luck.
 *
 * THE OFFSET IS IN THE TOKEN AND IS NOT TRUSTED AT THE WRITE. The append recomputes
 * where the list actually ends; the captured offset is kept only to name what the
 * request asked for, which is what makes "did a page land out of order" answerable
 * at the call site at all.
 */
export interface ListToken {
  readonly accountId: string;
  readonly mailboxId: string | null;
  readonly smartFilter: MailSmartFilter;
  readonly listVersion: number;
  readonly offset: number;
}

/** The slice of mail state the token is read from (kept structural so this module
 *  owns no store type and cannot become a store itself — `mailComposerIdentity`
 *  uses the same shape for the same reason, and `lib/layerBoundary.test.ts` pins
 *  that a `src/lib` module may not reach up into `src/store`). */
export interface ListTokenSource {
  activeAccountId: string | null;
  activeMailboxId: string | null;
  smartFilter: MailSmartFilter;
  listVersion: number;
  threadOffset: number;
}

export function listTokenOf(state: ListTokenSource): ListToken {
  return {
    accountId: state.activeAccountId ?? "",
    mailboxId: state.activeMailboxId,
    smartFilter: state.smartFilter,
    listVersion: state.listVersion,
    offset: state.threadOffset,
  };
}

/** Whether the store still holds the list `token` was fetched for. */
export function listIsCurrent(token: ListToken, state: ListTokenSource): boolean {
  return (
    token.accountId === (state.activeAccountId ?? "") &&
    token.mailboxId === state.activeMailboxId &&
    token.smartFilter === state.smartFilter &&
    token.listVersion === state.listVersion
  );
}

/**
 * The range the user has actually loaded, as a `limit`.
 *
 * A refresh used to fetch page 0 and install it as the whole list, so every sync —
 * and every star, seen-flag and archive, which refresh through `mutateSelected` —
 * discarded the extra pages the user loaded and could drop the conversation they
 * have open out of the list while it stays open in the reading pane. Re-fetching
 * the loaded range is the fix, and `Math.max` is what keeps it honest for the
 * common case: a one-row mailbox must not ask for `limit: 1`, because a page-size
 * comparison is what answers "is there more" and a 1-row answer would switch
 * Load-more off for a mailbox that has thousands.
 *
 * `threadOffset` is rows LOADED, not a row count the backend reports, so a
 * partially loaded mailbox can never ask for more than the user has seen.
 */
export function loadedRangeLimit(threadOffset: number): number {
  return Math.max(threadOffset, THREAD_PAGE_SIZE);
}

/**
 * The mailbox the thread list shows when the caller has no preference: the
 * `inbox`-role mailbox, else whatever the account happens to have first.
 */
function defaultMailboxId(mailboxes: Mailbox[]): string | null {
  const inbox = mailboxes.find(
    (mb) => mb.role?.toLowerCase() === "inbox",
  );
  return inbox?.id ?? mailboxes[0]?.id ?? null;
}

/**
 * Load one account's opening view: identities, mailboxes, the resolved active
 * mailbox, and page 0 of its threads with the paging bookkeeping that implies.
 *
 * Lives with the paging helpers because it is their only page-0 caller — it
 * composes `fetchThreadPage` and `threadPageState` rather than duplicating them.
 */
export async function fetchAccountView(
  accountId: string,
  preferredMailboxId: string | null,
  filter: MailSmartFilter,
): Promise<{
  identities: MailIdentity[];
  mailboxes: Mailbox[];
  activeMailboxId: string | null;
  threads: MailThreadSummary[];
  threadOffset: number;
  threadsHasMore: boolean;
}> {
  const [identities, mailboxes] = await Promise.all([
    mailListIdentities(accountId),
    mailListMailboxes(accountId),
  ]);
  const activeMailboxId =
    preferredMailboxId && mailboxes.some((mb) => mb.id === preferredMailboxId)
      ? preferredMailboxId
      : defaultMailboxId(mailboxes);
  const threads = await fetchThreadPage(
    accountId,
    activeMailboxId,
    filter,
    0,
  );
  return {
    identities,
    mailboxes,
    activeMailboxId,
    threads,
    ...threadPageState(threads, 0),
  };
}
