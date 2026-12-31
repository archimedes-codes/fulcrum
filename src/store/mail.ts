import { create } from "zustand";
import {
  saveMailSettings,
  type MailSettingsUpdate,
} from "./mailSettingsWrite";
import { describeIpcError } from "@/lib/ipcError";
import {
  mailCancelSend,
  mailConnectApiToken,
  mailConnectFastmailOauth,
  mailDisconnectAccount,
  mailGetDraft,
  mailGetSettings,
  mailGetThread,
  mailListAccounts,
  mailListMailboxes,
  mailListOutbox,
  mailQueueSend,
  mailDeleteDraft,
  mailSaveDraft,
  mailSearch,
  mailSyncNow,
  type DraftInput,
  type MailAccount,
  type MailAccountStatusPayload,
  type MailDraftReadyPayload,
  type MailIdentity,
  type MailMutation,
  type MailOutboxUpdatedPayload,
  type MailSettings,
  type MailSyncUpdatedPayload,
  type MailThreadDetail,
  type MailThreadSummary,
  type Mailbox,
  type OutboxEntry,
  type SavedDraft,
} from "@/lib/tauri";
import {
  draftSeedFromMessage,
  draftSeedFromOutboxEntry,
  draftFromDraftReadyEvent,
} from "@/lib/mailDraftSeeds";
import {
  composerIsCurrent,
  composerRequestIsCurrent,
  composerRequestTokenOf,
  composerTokenOf,
  setIfComposerUnchanged,
} from "./mailComposerIdentity";
import { resolveComposerIdentity } from "./mailComposerIdentityDefault";
import { ACCOUNT_VIEW_CLEARED, planAccountLoss } from "./mailAccountLoss";
import {
  defaultMailSettings,
  executeOptimisticMutation,
  markThreadReadOnView,
  normalizeDomain,
  type MailActionNotice,
} from "./mailOptimistic";
import {
  fetchAccountView,
  fetchThreadPage,
  listIsCurrent,
  listTokenOf,
  loadedRangeLimit,
  threadPageState,
  type MailSmartFilter,
} from "@/lib/mailPaging";
import type { MailSearchState } from "./mailSearchState";

// The two draft-seed mappers live in `lib/mailDraftSeeds` and the paging helpers
// in `lib/mailPaging`; both are re-exported here so `store/mail`'s public surface
// is unchanged — the reading pane, the thread list, the outbox toast and the
// store's own tests keep importing these names from this module.
export { draftSeedFromMessage, draftSeedFromOutboxEntry };

// The paging subject's filter type is defined in `lib/mailPaging` (the layer that
// consumes it) and re-exported here so `store/mail`'s public surface is unchanged:
// `MailSidebar` still imports `type MailSmartFilter` from this module.
export type { MailSmartFilter };

export interface QueueSendParams {
  draftEmailId: string;
  identityId: string;
  subject: string;
  toSummary: string;
  /**
   * Which account owns the draft. Optional and defaulted, because the composer
   * already knows the account it is drafting on — but the outbox is NOT scoped that
   * way: `mailListOutbox(null)` returns rows for every account, so a failed row can
   * belong to an account the user has switched away from. Retrying such a row
   * through the ACTIVE account would look the draft up in the wrong Fastmail
   * account, so the retry names the row's own.
   */
  accountId?: string;
  /**
   * Leave an open composer alone. `queueSend` closes the composer because for the
   * composer's own Send the message it was writing is now queued — but the outbox's
   * Retry button is a second caller with a different situation: the user may have an
   * UNRELATED draft open, and autosave is debounced by 1.2s, so closing the composer
   * would discard unsaved work.
   */
  keepComposerOpen?: boolean;
}

export interface MailState extends MailSearchState {
  accounts: MailAccount[];
  identities: MailIdentity[];
  activeAccountId: string | null;
  mailboxes: Mailbox[];
  activeMailboxId: string | null;
  smartFilter: MailSmartFilter;
  threads: MailThreadSummary[];
  /**
   * How many threads of the current page-0 view have been fetched so far.
   * `mailListThreads` defaults to `limit: 50, offset: 0` and no caller used to
   * pass either, so an 800-thread mailbox was unreachable except by guessing
   * search terms. `threadOffset` is the offset the NEXT page will ask for.
   */
  threadOffset: number;
  /** Whether the last fetched page looked full, i.e. a newer page may exist. */
  threadsHasMore: boolean;
  /**
   * Bumped by EVERY fetch that REPLACES the thread list (page 0 of a new account,
   * mailbox or filter, and a refresh of the loaded range). It is what makes a page
   * issued against an OLDER generation of the same view recognisably stale: a
   * background refresh replaces the list while account, mailbox AND filter still
   * match, so no coordinate check can catch the page that then appends — only a
   * version can. Read by `listTokenOf`/`listIsCurrent` (see `lib/mailPaging`).
   */
  listVersion: number;
  activeThreadId: string | null;
  activeThread: MailThreadDetail | null;
  outbox: OutboxEntry[];
  settings: MailSettings | null;
  actionNotice: MailActionNotice | null;
  loading: boolean;
  error: string | null;
  composerDraft: DraftInput | null;
  draftAgentNotice: boolean;
  /**
   * A per-open token for the composer, bumped ONLY where a genuinely different
   * draft is installed (`openComposer`, `applyDraftReadyEvent`) and never by
   * `saveDraft`.
   *
   * `MailComposer` derives its re-seed key from store state. Deriving it from
   * `composerDraft.draftId` was the bug: the first autosave of a NEW draft mints
   * a real JMAP id, the key flips `new:` → `M_123`, and the re-sync effect
   * overwrites whatever the user is typing with the store copy. `composerSeed`
   * changes exactly when a different draft arrives, so an id mint cannot re-seed
   * the fields while a real draft switch (a reply, an agent draft-ready, wave 6's
   * `editDraft`) still can.
   *
   * IT IS ALSO THE COMPOSER IDENTITY, and since wave 8b that is its primary job.
   * Every store action with a composer write after an `await` captures it first
   * and drops the write if it moved — see `mailComposerIdentity`, which owns the
   * rule, and `saveDraft` / `discardDraft` / `editDraft` / `queueSend`, which are
   * the four sites. The token is `{ seed, open }` and not the draft itself, for
   * the reason stated there: a draft's own `draftId` changes during its lifetime,
   * so a token that embedded it would misjudge an overlapping autosave.
   */
  composerSeed: number;
  /**
   * The request slot a read-then-install claims BEFORE it awaits, bumped by
   * `editDraft` only.
   *
   * `composerSeed` identifies a composer OPENING, and two Edit-draft clicks that
   * have not installed anything yet are inside the SAME opening — they hold the same
   * seed, so the seed cannot say which of them the user asked for last. Without this
   * second axis the first read to land installs itself, bumps the seed, and the draft
   * the user clicked SECOND is dropped as stale (thread `PRRT_kwDOUl7Qls6_fDPF`).
   *
   * It is deliberately NOT bumped by `saveDraft` / `discardDraft` / `queueSend` /
   * `openComposer`: those act on the composer that is already open and are ordered by
   * the seed, and two overlapping autosaves of the SAME composer must both be allowed
   * to land. `lib/mailPaging`'s `listVersion` is the same idea on the list side. The
   * rule and both predicates live in `mailComposerIdentity`.
   */
  composerRequestId: number;
  loadedOnce: boolean;

  loadInitial: () => Promise<void>;
  selectAccount: (accountId: string) => Promise<void>;
  selectMailbox: (mailboxId: string | null) => Promise<void>;
  setSmartFilter: (filter: MailSmartFilter) => Promise<void>;
  loadMoreThreads: () => Promise<void>;
  selectThread: (threadId: string | null) => Promise<void>;
  runSearch: (query: string, remote?: boolean) => Promise<void>;
  mutateSelected: (emailIds: string[], mutation: MailMutation) => Promise<void>;
  mutateThread: (
    thread: MailThreadSummary,
    mutation: MailMutation,
  ) => Promise<void>;
  clearActionNotice: () => void;
  allowRemoteImagesDomain: (domain: string) => Promise<void>;
  removeRemoteImagesDomain: (domain: string) => Promise<void>;
  openComposer: (draft?: Partial<DraftInput>) => void;
  /**
   * Continue a draft that already exists on the server, in place.
   *
   * THE BUG THIS CLOSES. `openComposer` accepts a `draftId` and `handleSend`
   * honours it, but no call site in the frontend ever passed one, so a draft found
   * in the Drafts mailbox — or the draft behind a failed send — could not be
   * resumed at all. Pressing Reply on it composed a NEW message, whose autosave
   * minted a SECOND draft and orphaned the first: a user who closed the composer
   * or restarted the app could never edit or send what they had saved.
   *
   * Passing the stored draft's own id is what makes this an EDIT rather than a
   * duplicate: `jmap/mutate.rs` destroys `draft.draft_id` once the replacement is
   * created, and it verifies the id really is a draft before destroying it.
   *
   * Routes THROUGH `openComposer` rather than setting `composerDraft` itself, so
   * `composerSeed` bumps. Wave 3 made that counter the only thing the composer's
   * re-sync effect treats as a draft switch, and this IS one: without the bump the
   * boxes would keep showing whatever draft was open before while the store held
   * this one.
   */
  editDraft: (
    seed: Partial<DraftInput> & { draftId: string },
  ) => Promise<void>;
  closeComposer: () => void;
  /**
   * Delete the server draft behind the open composer, then close it. Returns
   * `false` (and KEEPS the composer open) when the provider refused.
   *
   * The counterpart of `closeComposer`, which is the KEEP half: autosave means a
   * live composer usually has a real draft in Fastmail, and closing without
   * deleting leaves a full, sendable draft in a folder this app never shows.
   */
  discardDraft: () => Promise<boolean>;
  saveDraft: (draft: DraftInput) => Promise<SavedDraft | null>;
  queueSend: (params: QueueSendParams) => Promise<OutboxEntry | null>;
  cancelSend: (outboxId: string) => Promise<boolean>;
  connectFastmailOAuth: () => Promise<MailAccount | null>;
  connectApiToken: (
    token: string,
    sessionUrl?: string | null,
  ) => Promise<MailAccount | null>;
  disconnectAccount: (accountId: string) => Promise<void>;
  /**
   * THE ONE OWNER of "this account is gone" — see the implementation. Both the
   * disconnect command and the `disconnected` event route here, so the decision is
   * made once no matter which of them arrives first.
   */
  settleAccountLoss: (accountId: string) => Promise<void>;
  syncNow: (accountId?: string) => Promise<void>;
  saveSettings: (settings: MailSettingsUpdate) => Promise<void>;
  applySyncEvent: (payload: MailSyncUpdatedPayload) => Promise<void>;
  applyAccountStatusEvent: (payload: MailAccountStatusPayload) => void;
  applyOutboxEvent: (payload: MailOutboxUpdatedPayload) => void;
  applyDraftReadyEvent: (payload: MailDraftReadyPayload) => void;
}

function upsertById<T extends { id: string }>(list: T[], item: T): T[] {
  const idx = list.findIndex((existing) => existing.id === item.id);
  if (idx === -1) return [...list, item];
  const next = list.slice();
  next[idx] = item;
  return next;
}

export const useMail = create<MailState>((set, get) => ({
  accounts: [],
  identities: [],
  activeAccountId: null,
  mailboxes: [],
  activeMailboxId: null,
  smartFilter: "all",
  threads: [],
  threadOffset: 0,
  threadsHasMore: false,
  listVersion: 0,
  activeThreadId: null,
  activeThread: null,
  searchQuery: "",
  searchResults: null,
  outbox: [],
  settings: null,
  actionNotice: null,
  loading: false,
  error: null,
  composerDraft: null,
  draftAgentNotice: false,
  composerSeed: 0,
  composerRequestId: 0,
  loadedOnce: false,

  loadInitial: async () => {
    set({ loading: true, error: null, listVersion: get().listVersion + 1 });
    try {
      const [accounts, settings, outbox] = await Promise.all([
        mailListAccounts(),
        mailGetSettings(),
        mailListOutbox(null),
      ]);
      const current = get();
      const activeAccountId =
        current.activeAccountId &&
        accounts.some((acc) => acc.id === current.activeAccountId)
          ? current.activeAccountId
          : (accounts[0]?.id ?? null);

      if (!activeAccountId) {
        set({
          accounts,
          settings,
          outbox,
          activeAccountId: null,
          identities: [],
          mailboxes: [],
          activeMailboxId: null,
          threads: [],
          threadOffset: 0,
          threadsHasMore: false,
          activeThreadId: null,
          activeThread: null,
          loading: false,
          loadedOnce: true,
        });
        return;
      }

      const view = await fetchAccountView(
        activeAccountId,
        current.activeMailboxId,
        current.smartFilter,
      );
      set({
        accounts,
        settings,
        outbox,
        activeAccountId,
        ...view,
        loading: false,
        loadedOnce: true,
      });
    } catch (err) {
      set({
        error: describeIpcError(err),
        loading: false,
        loadedOnce: true,
      });
    }
  },

  selectAccount: async (accountId) => {
    set({
      activeAccountId: accountId,
      activeMailboxId: null,
      activeThreadId: null,
      activeThread: null,
      searchQuery: "",
      searchResults: null,
      loading: true,
      error: null,
      listVersion: get().listVersion + 1,
    });
    try {
      const [view, outbox] = await Promise.all([
        fetchAccountView(accountId, null, get().smartFilter),
        mailListOutbox(accountId),
      ]);
      if (get().activeAccountId !== accountId) return;
      set({
        ...view,
        outbox,
        loading: false,
      });
    } catch (err) {
      set({ error: describeIpcError(err), loading: false });
    }
  },

  selectMailbox: async (mailboxId) => {
    const { activeAccountId } = get();
    set({
      activeMailboxId: mailboxId,
      smartFilter: "all",
      searchQuery: "",
      searchResults: null,
      activeThreadId: null,
      activeThread: null,
      loading: Boolean(activeAccountId),
      error: null,
      // A page-0 fetch is about to REPLACE the list, so every page still in flight
      // belongs to a list that is about to stop existing. Bumped at ISSUE rather than
      // at landing, which is what stops an append landing in the window between the
      // two.
      listVersion: get().listVersion + 1,
    });
    if (!activeAccountId) return;
    try {
      const threads = await fetchThreadPage(
        activeAccountId,
        mailboxId,
        "all",
        0,
      );
      if (
        get().activeAccountId !== activeAccountId ||
        get().activeMailboxId !== mailboxId ||
        get().smartFilter !== "all"
      ) {
        return;
      }
      set({ threads, ...threadPageState(threads, 0), loading: false });
    } catch (err) {
      set({ error: describeIpcError(err), loading: false });
    }
  },

  setSmartFilter: async (filter) => {
    const { activeAccountId, activeMailboxId } = get();
    set({
      smartFilter: filter,
      loading: Boolean(activeAccountId),
      error: null,
      listVersion: get().listVersion + 1,
    });
    if (!activeAccountId) return;
    try {
      const threads = await fetchThreadPage(
        activeAccountId,
        activeMailboxId,
        filter,
        0,
      );
      if (get().smartFilter !== filter) return;
      set({ threads, ...threadPageState(threads, 0), loading: false });
    } catch (err) {
      set({ error: describeIpcError(err), loading: false });
    }
  },

  /**
   * Fetch the next 50-thread page and APPEND it to what is already shown.
   *
   * A page is only ever APPENDED, never a replacement — the page-0 fetchers and the
   * loaded-range refreshers own replacing, and each of those bumps `listVersion` so
   * a page in flight under an older generation of the list can be recognised as
   * retired. The token carries account, mailbox, filter AND version; the filter is
   * the coordinate this site used to omit, which is how a Load-more started under
   * "All" appended the All rows onto a People list. The append recomputes where the
   * list ACTUALLY ends rather than writing back the captured offset, because the
   * captured one belongs to the retired list and adopting it skipped pages.
   */
  loadMoreThreads: async () => {
    const {
      activeAccountId,
      threadsHasMore,
      loading,
      threadOffset,
      smartFilter,
    } = get();
    if (!activeAccountId || !threadsHasMore || loading) return;
    // The identity of THIS list request, taken before the await.
    const token = listTokenOf(get());
    set({ loading: true, error: null });
    try {
      const page = await fetchThreadPage(
        activeAccountId,
        token.mailboxId,
        smartFilter,
        threadOffset,
      );
      // The fetch is over either way, so the action that RAISED the flag is the one
      // that clears it. Leaving it for "whoever superseded me" to clear used to be
      // safe because only a view switch could retire a page and every switch manages
      // `loading`; a background refresh now retires pages too, so the refresh clears
      // the flag at the bump instead (see `applySyncEvent`). A dropped page touching
      // it here would clear a flag a NEWER in-flight fetch owns, which is how the
      // Load-more button flickers back mid-switch.
      if (!listIsCurrent(token, get())) return;
      set((state) => ({
        threads: [...state.threads, ...page],
        ...threadPageState(page, state.threadOffset),
        loading: false,
      }));
    } catch (err) {
      set({ error: describeIpcError(err), loading: false });
    }
  },

  selectThread: async (threadId) => {
    if (!threadId) {
      set({ activeThreadId: null, activeThread: null });
      return;
    }
    const { activeAccountId } = get();
    set({ activeThreadId: threadId, error: null });
    if (!activeAccountId) return;
    try {
      const detail = await mailGetThread(activeAccountId, threadId);
      if (get().activeThreadId !== threadId) return;
      // The mark-read rule lives in `markThreadReadOnView`, because the optimistic
      // path that installs a neighbour displays a thread too.
      markThreadReadOnView(get, set, activeAccountId, threadId, detail);
    } catch (err) {
      set({ error: describeIpcError(err) });
    }
  },

  runSearch: async (query, remote = false) => {
    const trimmed = query.trim();
    set({ searchQuery: query, searchRemote: remote, error: null });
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
      });
      if (get().searchQuery !== query) return;
      set({ searchResults: results, loading: false });
    } catch (err) {
      set({ error: describeIpcError(err), loading: false });
    }
  },

  mutateSelected: async (emailIds, mutation) => {
    if (emailIds.length === 0) return;
    const { activeThreadId, activeThread } = get();
    const targetThreadId =
      activeThread && activeThread.messages.some((m) => emailIds.includes(m.id))
        ? activeThread.summary.id
        : activeThreadId;
    await executeOptimisticMutation(get, set, {
      targetThreadId,
      mutation,
      resolveEmailIds: async () => emailIds,
    });
  },

  mutateThread: async (thread, mutation) => {
    const { activeThread } = get();
    await executeOptimisticMutation(get, set, {
      targetThreadId: thread.id,
      mutation,
      resolveEmailIds: async (accountId) => {
        if (activeThread && activeThread.summary.id === thread.id) {
          const ids = activeThread.messages.map((m) => m.id);
          if (ids.length > 0) return ids;
        }
        const detail = await mailGetThread(accountId, thread.id);
        return detail?.messages.map((m) => m.id) ?? [];
      },
    });
  },

  clearActionNotice: () => set({ actionNotice: null }),

  allowRemoteImagesDomain: async (rawDomain) => {
    const domain = normalizeDomain(rawDomain);
    if (!domain) return;
    const base = get().settings ?? defaultMailSettings();
    if (base.remoteImageAllowedDomains.includes(domain)) return;
    await get().saveSettings({
      ...base,
      remoteImageAllowedDomains: [...base.remoteImageAllowedDomains, domain].sort(),
    });
  },

  removeRemoteImagesDomain: async (rawDomain) => {
    const domain = normalizeDomain(rawDomain);
    if (!domain) return;
    const base = get().settings ?? defaultMailSettings();
    if (!base.remoteImageAllowedDomains.includes(domain)) return;
    await get().saveSettings({
      ...base,
      remoteImageAllowedDomains: base.remoteImageAllowedDomains.filter(
        (d) => d !== domain,
      ),
    });
  },

  openComposer: (draft) => {
    const { identities, settings, activeAccountId } = get();
    const accountId = draft?.accountId ?? activeAccountId ?? "";
    const identityId = resolveComposerIdentity(draft, accountId, identities, settings, activeAccountId);
    set({
      composerDraft: {
        draftId: draft?.draftId ?? null,
        accountId,
        identityId,
        inReplyTo: draft?.inReplyTo ?? null,
        references: draft?.references ?? [],
        threadId: draft?.threadId ?? null,
        to: draft?.to ?? [],
        cc: draft?.cc ?? [],
        bcc: draft?.bcc ?? [],
        subject: draft?.subject ?? "",
        textBody: draft?.textBody ?? "",
        htmlBody: draft?.htmlBody ?? null,
        attachmentBlobIds: draft?.attachmentBlobIds ?? [],
      },
      draftAgentNotice: false,
      // A new composer is a new seed: this is what lets MailComposer re-seed its
      // local fields without keying off composerDraft.draftId (see composerSeed).
      composerSeed: get().composerSeed + 1,
    });
  },

  closeComposer: () => set({ composerDraft: null, draftAgentNotice: false }),

  // Opens a draft that already exists on the server — and loads it IN FULL first.
  //
  // THE BUG THIS CLOSES (round 2, highest damage). The outbox's "Edit draft" handed
  // this an `OutboxEntry`-derived seed, and that row is a queue record with no body:
  // the composer opened EMPTY, one keystroke autosaved the empty body against the real
  // `draftId`, and the supersede path destroyed the draft it replaced. The user's
  // message was destroyed on the recovery path offered after a failed send.
  //
  // So nothing is installed until the complete draft is in hand, and a draft that
  // cannot be read is NOT opened — an empty composer holding a real `draftId` is the
  // destructive state, so closing is the safe one. Field rules (identity default,
  // `draftAgentNotice`, the `composerSeed` bump) stay `openComposer`'s; this only
  // resolves what to hand it.
  editDraft: async (seed) => {
    const accountId = seed.accountId ?? get().activeAccountId ?? "";
    // THIS read is now the newest Edit-draft intent, claimed BEFORE the await and
    // before the token is taken, so the token names the slot this request holds. Two
    // Edit-draft clicks in a row sit inside ONE composer opening and so share one
    // `composerSeed`; without this slot the first read to land would bump the seed and
    // the draft the user clicked second would be discarded as stale (see
    // `composerRequestTokenOf`, thread `PRRT_kwDOUl7Qls6_fDPF`).
    set({ composerRequestId: get().composerRequestId + 1 });
    // The composer identity this read is for, taken before the await below.
    const token = composerRequestTokenOf(get());
    // Can the CALLER vouch for the body? The reading pane seeds from a full
    // `MailMessage` out of the local cache, so it can; the outbox seeds from an
    // `OutboxEntry`, which has no body field at all, so it cannot.
    const seedIsComplete = seed.textBody !== undefined;
    let resolved: Partial<DraftInput>;
    try {
      const loaded = await mailGetDraft(accountId, seed.draftId);
      if (!loaded || loaded.draftId !== seed.draftId) {
        // A response that is not THIS draft is treated as a failure, not merged:
        // opening the wrong draft under the id of the one being repaired means the
        // first save overwrites a different message.
        throw new Error(
          `the draft \`${seed.draftId}\` could not be read back intact`,
        );
      }
      resolved = loaded;
    } catch (err) {
      if (!seedIsComplete) {
        // THE DESTRUCTIVE STATE IS AN EMPTY COMPOSER HOLDING A REAL `draftId`: the
        // first autosave writes an empty body and the supersede destroys the real
        // message. A draft that cannot be read and cannot be vouched for locally is
        // therefore NOT opened — surfaced instead.
        set({ error: describeIpcError(err) });
        return;
      }
      // The reading pane's local copy is complete, so it still opens (an offline
      // browse of a cached draft must keep working) with the failure surfaced. This
      // cannot reproduce the bug: the destructive sequence needs a working provider
      // for the autosave to land, and with one the read above would have succeeded.
      set({ error: describeIpcError(err) });
      resolved = seed;
    }
    // The outbox row's identity is the better answer when the stored draft names
    // only a From address — losing it would resend from the default address.
    // `undefined` is preserved rather than collapsed to `null` on purpose:
    // `openComposer` only applies the default identity when the key is absent, and
    // writing `null` here would pin a repaired draft to no identity at all.
    const identityId = seed.identityId ?? resolved.identityId;
    // FIX 3 (thread `PRRT_kwDOUl7Qls6_dpZY`) — a regression this file's own
    // read-back fix introduced in `52fb5b73`. Loading the draft before installing
    // it is correct (an empty composer holding a real `draftId` destroys the
    // message on the first autosave), but the install was unguarded, so
    // "Edit draft" on A → Compose → type B ended with A's server copy replacing
    // what the user had just typed. `mailGetDraft` is a provider round trip, so the
    // window is ordinary network latency.
    //
    // This site does not use `setIfComposerUnchanged` because its post-await step is
    // not a `set` — it routes through `openComposer`, which owns the identity
    // defaults, `draftAgentNotice` and the `composerSeed` bump. The token is read from
    // the same helper, which is the point: one rule, two shapes of use.
    //
    // TWO AXES, both required (thread `PRRT_kwDOUl7Qls6_fDPF`). The composer axis is
    // wave 8b's: a read that resumes after the user moved to another composer may not
    // install over it. The request axis is the one this thread asked for: a read that
    // is no longer the newest Edit-draft may not install either, because the draft the
    // user asked for LAST has to be the one that ends up on screen. Checking only the
    // first was the bug; checking only the second would re-open it.
    if (!composerRequestIsCurrent(token, get())) return;
    get().openComposer(
      identityId === undefined
        ? { ...resolved }
        : { ...resolved, identityId },
    );
  },

  // Discard = delete. `closeComposer` above is the KEEP half, and the X button in
  // the composer uses it; conflating the two is the bug this method exists to fix.
  //
  // Returns `false` rather than throwing, matching the `saveDraft`/`queueSend`
  // dialect in this file (catch, `set({ error })`, return the negative). The
  // difference is what a swallowed failure costs: on a refused delete the draft is
  // STILL in Fastmail, so the composer is deliberately left open — closing it here
  // would tell the user the message is gone while a full, sendable draft survives
  // in a folder they cannot reach from this app.
  discardDraft: async () => {
    const draft = get().composerDraft;
    if (!draft) return true;
    const draftId = draft.draftId;
    if (!draftId) {
      // Never autosaved, so there is nothing on the server to destroy.
      set({ composerDraft: null, draftAgentNotice: false });
      return true;
    }
    // FIX 2 (thread `PRRT_kwDOUl7Qls6_W9pm`). Captured BEFORE the await, and the
    // window here is the widest of the four: `mailDeleteDraft` is three JMAP round
    // trips (fetch the draft, verify it is one, destroy it). The clear below used to
    // be unconditional, so a Discard that finished after the user opened draft B
    // closed B and destroyed its unsaved text — the composer had just been told,
    // correctly, that a message was deleted, and it took an unrelated one with it.
    //
    // The DELETE is not guarded and cannot be: `draftId`/`accountId` were read from
    // the composer this action started for, so the right message is destroyed
    // whatever the user has opened since. Only the close is conditional, and the
    // return value stays `true` — A really is gone. Callers get the truth about the
    // draft they asked about, not about whichever one is on screen now.
    const token = composerTokenOf(get());
    try {
      await mailDeleteDraft(draft.accountId, draftId);
      setIfComposerUnchanged(set, get, token, {
        composerDraft: null,
        draftAgentNotice: false,
      });
      return true;
    } catch (err) {
      set({ error: describeIpcError(err) });
      return false;
    }
  },

  saveDraft: async (draft) => {
    // THE COMPOSER IDENTITY GUARD. `draft` is a payload captured at call time, so
    // everything written below belongs to the composer that was open THEN.
    set({ error: null });
    const token = composerTokenOf(get());
    try {
      const saved = await mailSaveDraft(draft);
      if (saved.cleanupWarning) {
        // A PARTIAL success: this draft exists and is adoptable (the store takes the
        // new id below), but the superseded one may still be in Drafts as a sendable
        // duplicate. Reported, never silently dropped.
        set({ error: saved.cleanupWarning });
      }
      // FIX 1 (thread `PRRT_kwDOUl7Qls6_WX7L`). The guard used to be
      // `state.composerDraft ? … : null` — truthiness, which says "a composer is
      // open", not "the composer this save is FOR is still open". A save of draft A
      // that resolved after the user opened draft B therefore wrote A's ENTIRE
      // captured payload onto B — `to`, `subject`, `textBody` and, worst of all,
      // `accountId` — together with the `draftEmailId` A's save had just minted.
      // `MailComposer.handleSend` spreads `useMail.getState().composerDraft` and
      // queues `saved.draftEmailId`, so the app sends the message that was NOT on
      // screen. That is the most damaging consequence in this set of findings: a
      // silent wrong-message send, not a cosmetic glitch.
      //
      // The write is dropped rather than merged. There is nothing to merge toward:
      // the store now holds a draft whose every field came from somewhere else, and
      // `saved` describes a different message. `saved` itself is still returned,
      // because the save DID happen and the caller has to know its id.
      setIfComposerUnchanged(set, get, token, {
        composerDraft: {
          // Persist the FULL draft argument, not just the minted ids. Writing only
          // { draftId, threadId } left the store copy holding the pre-edit
          // to/subject/textBody from openComposer, so anything that re-seeded from
          // it (the composer's re-sync effect) replaced what the user had typed
          // with the values from before they typed. The store copy is now never
          // staler than what was just sent, which makes that re-sync a no-op.
          ...draft,
          draftId: saved.draftEmailId,
          threadId: saved.threadId,
        },
      });
      return saved;
    } catch (err) {
      set({ error: describeIpcError(err) });
      return null;
    }
  },

  queueSend: async ({ keepComposerOpen = false, ...params }) => {
    // The row's own account wins when it names one (see `QueueSendParams.accountId`);
    // the composer/active account is the fallback the composer's own Send path uses,
    // unchanged. Spread order matters: `accountId` is applied AFTER `params` so a
    // caller that passed the key as `undefined` cannot overwrite the resolved value.
    // `keepComposerOpen` is destructured off above so it never reaches the wire.
    const accountId =
      params.accountId ||
      get().composerDraft?.accountId ||
      get().activeAccountId;
    if (!accountId) return null;
    set({ error: null });
    // The fourth composer write under this invariant, found by applying the rule
    // uniformly rather than waiting for a fifth report. `keepComposerOpen` already
    // exists because the outbox's Retry must not close an unrelated composer, but
    // the composer's OWN Send closes it unconditionally — and it closed whatever
    // composer was open when `mailQueueSend` RESUMED, not the one whose Send this
    // is. The composer's Send is also the one path where a second composer can
    // appear mid-flight: `applyDraftReadyEvent` arrives on an IPC event.
    const token = composerTokenOf(get());
    try {
      const entry = await mailQueueSend({ ...params, accountId });
      // The ROW lands unconditionally — the send is queued and the outbox must show
      // it — and only the composer close is guarded, so this site spells the rule
      // out with `composerIsCurrent` rather than wrapping the whole patch in
      // `setIfComposerUnchanged`. A caller that dropped the row would hide a queued
      // send the user can no longer cancel.
      set((state) => ({ outbox: upsertById(state.outbox, entry) }));
      if (keepComposerOpen || !composerIsCurrent(token, get())) return entry;
      set({ composerDraft: null, draftAgentNotice: false });
      return entry;
    } catch (err) {
      set({ error: describeIpcError(err) });
      return null;
    }
  },

  cancelSend: async (outboxId) => {
    set({ error: null });
    try {
      const cancelled = await mailCancelSend(outboxId);
      if (cancelled) {
        set((state) => ({
          outbox: state.outbox.filter((entry) => entry.id !== outboxId),
        }));
      }
      return cancelled;
    } catch (err) {
      set({ error: describeIpcError(err) });
      return false;
    }
  },

  connectFastmailOAuth: async () => {
    set({ loading: true, error: null });
    try {
      const account = await mailConnectFastmailOauth();
      set((state) => ({
        accounts: upsertById(state.accounts, account),
        loading: false,
      }));
      await get().selectAccount(account.id);
      return account;
    } catch (err) {
      set({ error: describeIpcError(err), loading: false });
      return null;
    }
  },

  connectApiToken: async (token, sessionUrl = null) => {
    set({ loading: true, error: null });
    try {
      const account = await mailConnectApiToken(token, sessionUrl);
      set((state) => ({
        accounts: upsertById(state.accounts, account),
        loading: false,
      }));
      await get().selectAccount(account.id);
      return account;
    } catch (err) {
      set({ error: describeIpcError(err), loading: false });
      return null;
    }
  },

  disconnectAccount: async (accountId) => {
    set({ error: null });
    try {
      await mailDisconnectAccount(accountId);
      // The whole post-await decision, delegated. It used to read
      // `get().activeAccountId === accountId` HERE, after the await — and the
      // `disconnected` event, which `disconnect_account` emits as its last step
      // before resolving, could already have moved `activeAccountId` and emptied
      // `identities` through the app-lifetime listener. This site then saw a
      // non-active account, skipped its own switch, and nothing loaded the surviving
      // account's identities: an empty From list and a Send that does nothing. There
      // is nothing left here to order wrongly, because this site no longer decides
      // anything about account loss — `settleAccountLoss` does, once.
      await get().settleAccountLoss(accountId);
    } catch (err) {
      set({ error: describeIpcError(err) });
    }
  },

  /**
   * THE ONE OWNER of "this account is gone". `disconnectAccount` calls it when the
   * command returns and `applyAccountStatusEvent` calls it when the event arrives, in
   * whichever order they come, and the second caller finds nothing to do.
   *
   * The reviewer offered two fixes: capture `wasActive` before the await, or let one
   * path own switching to and loading the remaining account. This is the second,
   * deliberately — a hoisted `wasActive` makes the COMMON ordering correct while
   * leaving two owners of one decision, correct only while the one you optimised for
   * wins, and it does nothing at all for an account that vanishes with no
   * `disconnectAccount` in flight (a token revoked elsewhere, a worker giving up),
   * where the permanent listener is the only thing that knows.
   * `mailAccountSwitch.test.ts` pins both shapes.
   *
   * The DECISION is `planAccountLoss`'s (a pure function, so the ordering question is
   * testable without a store); the LOAD is `selectAccount`'s, which is the only place
   * an account's identities, mailboxes and threads are fetched — routing through it is
   * what makes "switched but never loaded" unrepresentable rather than merely
   * unlikely. Idempotence is structural, not a flag: whoever arrives second sees the
   * row already gone from `accounts` and the active account already moved.
   */
  settleAccountLoss: async (accountId) => {
    const plan = planAccountLoss(get(), accountId);
    if (plan.alreadySettled) return;
    set({
      accounts: plan.remaining,
      ...(plan.wasActive
        ? { activeAccountId: plan.nextAccountId, ...ACCOUNT_VIEW_CLEARED }
        : {}),
    });
    // Only a surviving account needs loading, and only the caller that handed the
    // view over gets to do it. `selectAccount` re-checks its own id after its awaits,
    // so a switch the user makes in the meantime still wins.
    if (plan.nextAccountId) await get().selectAccount(plan.nextAccountId);
  },

  syncNow: async (accountId) => {
    const target = accountId ?? get().activeAccountId;
    if (!target) return;
    set({ error: null });
    try {
      await mailSyncNow(target);
      if (get().activeAccountId === target) {
        await get().applySyncEvent({ accountId: target, syncedAt: Date.now() });
      }
    } catch (err) {
      set({ error: describeIpcError(err) });
    }
  },

  saveSettings: async (update) => {
    await saveMailSettings(
      update,
      () => get().settings,
      (settings) => set({ settings }),
      (error) => set({ error }),
    );
  },

  applySyncEvent: async (payload) => {
    const { activeAccountId, activeThreadId } = get();
    if (!activeAccountId || payload.accountId !== activeAccountId) return;
    // The refresh replaces the list, so it retires every page in flight (bump first,
    // then take the token, so the token carries the NEW generation) and re-fetches
    // the range the user has loaded rather than page 0 — a page-0 fetch installed 50
    // rows over a list of 100 and discarded pages 50-99, which is also how an open
    // conversation could vanish from the list while staying open in the reading pane.
    //
    // THE BUMP ALSO RELEASES `loading`, and that is not tidiness. A page in flight
    // owns `loading`, and by convention the action that RAISED the flag is the one
    // that clears it: a page retired by a VIEW switch is released by that switch,
    // which is why `loadMoreThreads` can return silently when it lands stale. A
    // background refresh is not a view switch and never owned the flag, so it must
    // take the flag over at the moment it retires its owner — otherwise `loading`
    // stays `true` for the rest of the session, hiding Load-more and short-circuiting
    // every later `loadMoreThreads` at its entry check.
    set({ listVersion: get().listVersion + 1, loading: false });
    const token = listTokenOf(get());
    const limit = loadedRangeLimit(get().threadOffset);
    try {
      const [mailboxes, threads, activeThread] = await Promise.all([
        mailListMailboxes(activeAccountId),
        fetchThreadPage(activeAccountId, token.mailboxId, token.smartFilter, 0, limit),
        activeThreadId
          ? mailGetThread(activeAccountId, activeThreadId)
          : Promise.resolve(null),
      ]);
      // A background sync refreshes the view the user may have left while these
      // three calls were in flight. The token covers account, mailbox, filter and
      // generation; the thread is the one coordinate a list token cannot carry, and
      // it is the one that used to be missing — a refresh that started while thread A
      // was open wrote A's detail back over selectThread("B"), so the pane showed A
      // while the list highlighted B and Archive/Star/Reply acted on A's messageIds.
      if (!listIsCurrent(token, get()) || get().activeThreadId !== activeThreadId) {
        return;
      }
      set({
        mailboxes,
        threads,
        ...threadPageState(threads, 0, limit),
        ...(activeThreadId ? { activeThread } : {}),
      });
    } catch {
      // Background refresh failures surface via account-status events.
    }
  },

  applyAccountStatusEvent: (payload) => {
    if (payload.disconnected) {
      // The event half of the ONE owner of account loss (see `settleAccountLoss`).
      // This used to be a synchronous `set` that made its own copy of the same
      // decision `disconnectAccount` made, and the two raced: whoever lost left
      // `identities` empty for the account that survived.
      //
      // Fire-and-forget is the dialect this file and `MailEventBridge` already use
      // for an async store action (`void useMail.getState().applySyncEvent(payload)`),
      // and it keeps this handler's `=> void` signature, which the bridge depends on.
      // It is NOT a swallowed failure: `settleAccountLoss` runs its `set` synchronously
      // before its first `await`, so the row removal and the switch land in the same
      // tick the event arrives, and the only thing after the await is `selectAccount`,
      // which catches its own errors into `error`. `set` cannot throw.
      void get().settleAccountLoss(payload.accountId);
      return;
    }
    set((state) => {
      if (payload.account) {
        return { accounts: upsertById(state.accounts, payload.account) };
      }
      return {
        accounts: state.accounts.map((acc) =>
          acc.id === payload.accountId
            ? {
                ...acc,
                status: payload.status ?? acc.status,
                lastError:
                  payload.lastError !== undefined
                    ? payload.lastError
                    : acc.lastError,
                lastSyncedAt:
                  payload.lastSyncedAt !== undefined
                    ? payload.lastSyncedAt
                    : acc.lastSyncedAt,
              }
            : acc,
        ),
      };
    });
  },

  applyOutboxEvent: (payload) => {
    set((state) => {
      if (payload.status === "sent" || payload.status === "cancelled") {
        return {
          outbox: state.outbox.filter((item) => item.id !== payload.outboxId),
        };
      }
      return {
        outbox: upsertById(state.outbox, payload.entry),
      };
    });
  },

  applyDraftReadyEvent: (payload) => {
    set({
      composerDraft: draftFromDraftReadyEvent(payload),
      draftAgentNotice: true,
      // A draft the agent prepared IS a different draft, so it must re-seed the
      // composer's local fields — the counterpart of openComposer's bump.
      composerSeed: get().composerSeed + 1,
    });
  },
}));
