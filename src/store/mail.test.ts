import { beforeEach, describe, expect, it, vi } from "vitest";
import type {
  DraftInput,
  MailAccount,
  MailIdentity,
  MailSettings,
  MailThreadDetail,
  MailThreadSummary,
  Mailbox,
  OutboxEntry,
  SavedDraft,
} from "@/lib/tauri";

vi.mock("@/lib/tauri", async () => {
  const actual = await vi.importActual<typeof import("@/lib/tauri")>("@/lib/tauri");
  return {
    ...actual,
    mailListAccounts: vi.fn(),
    mailListIdentities: vi.fn(),
    mailConnectFastmailOauth: vi.fn(),
    mailConnectApiToken: vi.fn(),
    mailDisconnectAccount: vi.fn(),
    mailSyncNow: vi.fn(),
    mailGetSettings: vi.fn(),
    mailSaveSettings: vi.fn(),
    mailListMailboxes: vi.fn(),
    mailListThreads: vi.fn(),
    mailGetThread: vi.fn(),
    mailSearch: vi.fn(),
    mailMutateMessages: vi.fn(),
    mailSaveDraft: vi.fn(),
    mailDeleteDraft: vi.fn(),
    mailGetDraft: vi.fn(),
    mailQueueSend: vi.fn(),
    mailCancelSend: vi.fn(),
    mailListOutbox: vi.fn(),
    mailDownloadAttachment: vi.fn(),
  };
});

import {
  mailCancelSend,
  mailConnectApiToken,
  mailConnectFastmailOauth,
  mailDisconnectAccount,
  mailGetSettings,
  mailGetThread,
  mailListAccounts,
  mailListIdentities,
  mailListMailboxes,
  mailListOutbox,
  mailListThreads,
  mailMutateMessages,
  mailQueueSend,
  mailDeleteDraft,
  mailGetDraft,
  mailSaveDraft,
  mailSaveSettings,
  mailSearch,
  mailSyncNow,
} from "@/lib/tauri";
import { resetStores } from "../test/resetStores";
import { draftSeedFromMessage, draftSeedFromOutboxEntry, useMail } from "./mail";

const ACCOUNT_1: MailAccount = {
  id: "acc_1",
  provider: "fastmailJmap",
  authKind: "oauth",
  email: "alice@fastmail.com",
  displayName: "Alice",
  jmapAccountId: "u1",
  status: "idle",
  lastError: null,
  lastSyncedAt: 1_700_000_000_000,
  credentialBackend: "keyring",
};

const ACCOUNT_2: MailAccount = {
  id: "acc_2",
  provider: "fastmailJmap",
  authKind: "apiToken",
  email: "bob@fastmail.com",
  displayName: "Bob",
  jmapAccountId: "u2",
  status: "idle",
  lastError: null,
  lastSyncedAt: null,
  credentialBackend: "file",
};

const IDENTITY_1: MailIdentity = {
  id: "id_1",
  accountId: "acc_1",
  name: "Alice",
  email: "alice@fastmail.com",
  replyTo: [],
  textSignature: "",
  htmlSignature: "",
  mayDelete: false,
};

const INBOX: Mailbox = {
  id: "mb_inbox",
  accountId: "acc_1",
  name: "Inbox",
  parentId: null,
  role: "inbox",
  sortOrder: 0,
  totalEmails: 10,
  unreadEmails: 2,
  totalThreads: 5,
  unreadThreads: 2,
};

const ARCHIVE: Mailbox = {
  id: "mb_archive",
  accountId: "acc_1",
  name: "Archive",
  parentId: null,
  role: "archive",
  sortOrder: 1,
  totalEmails: 20,
  unreadEmails: 0,
  totalThreads: 12,
  unreadThreads: 0,
};

const SENT: Mailbox = {
  id: "mb_sent",
  accountId: "acc_2",
  name: "Sent",
  parentId: null,
  role: "sent",
  sortOrder: 0,
  totalEmails: 3,
  unreadEmails: 0,
  totalThreads: 3,
  unreadThreads: 0,
};

const THREAD_1: MailThreadSummary = {
  id: "t1",
  accountId: "acc_1",
  subject: "Quarterly roadmap",
  snippet: "Let us review Q4 milestones",
  participants: [{ name: "Carol", email: "carol@example.com" }],
  lastReceivedAt: 1_700_000_000_000,
  messageCount: 1,
  unreadCount: 1,
  isFlagged: false,
  hasAttachments: false,
  smartCategory: "people",
  mailboxIds: ["mb_inbox"],
  spaceLinks: [],
};

const THREAD_DETAIL_1: MailThreadDetail = {
  summary: THREAD_1,
  messages: [
    {
      id: "m1",
      accountId: "acc_1",
      threadId: "t1",
      mailboxIds: ["mb_inbox"],
      from: [{ name: "Carol", email: "carol@example.com" }],
      to: [{ name: "Alice", email: "alice@fastmail.com" }],
      cc: [],
      bcc: [],
      replyTo: [],
      subject: "Quarterly roadmap",
      receivedAt: 1_700_000_000_000,
      sentAt: 1_700_000_000_000,
      preview: "Let us review Q4 milestones",
      textBody: "Let us review Q4 milestones",
      htmlBodySanitized: "<p>Let us review Q4 milestones</p>",
      hasRemoteImages: false,
      isSeen: false,
      isFlagged: false,
      isDraft: false,
      isJunk: false,
      smartCategory: "people",
      authResults: null,
      listUnsubscribe: null,
      messageId: null,
      inReplyTo: [],
      references: [],
      attachments: [],
    },
  ],
};

const DEFAULT_SETTINGS: MailSettings = {
  undoSendSecs: 8,
  defaultIdentityIds: {},
  translationModel: null,
  syncDays: 90,
  maxBootstrapThreads: 500,
  blobCacheMb: 256,
  autoSuggestSpaces: false,
  notifyNewMail: true,
  notificationActions: ["archive", "markRead"],
  markReadOnView: true,
  remoteImageAllowedDomains: [],
  remoteImagesEnabledByDefault: false,
  previewActions: ["archive", "star", "markRead"],
  swipeRight: "archive",
  swipeLeft: "snooze",
  swipeLeftFull: "trash",
  swipeMouseEnabled: false,
  markReadMode: "immediately",
  writeLikeMe: false,
  answerTokenLimit: 10_000,
  mailAiModel: null,
  lastTranslateLanguage: null,
  voiceAcknowledgedHosts: [], learnOnceAiClassifier: false, waitingReminderDays: 3, signatures: [], identitySignatureIds: {}, threadMessageOrder: "oldestFirst",
};

const OUTBOX_1: OutboxEntry = {
  id: "outbox_1",
  accountId: "acc_1",
  draftEmailId: "draft_1",
  identityId: "id_1",
  subject: "Hello",
  toSummary: "carol@example.com",
  sendAtMs: 1_700_000_008_000,
  status: "queued",
  attempts: 0,
  lastError: null,
  createdAtMs: 1_700_000_000_000,
};

/** A send the backend gave up on: `mark_outbox_failed` wrote this row and emitted. */
const OUTBOX_FAILED: OutboxEntry = {
  ...OUTBOX_1,
  status: "failed",
  attempts: 3,
  lastError: "provider rejected the submission: from address mismatch",
};

function makeThread(id: string, subject: string): MailThreadSummary {
  return {
    id,
    accountId: "acc_1",
    subject,
    snippet: `${subject} snippet`,
    participants: [{ name: "Carol", email: "carol@example.com" }],
    lastReceivedAt: 1_700_000_000_000,
    messageCount: 1,
    unreadCount: 0,
    isFlagged: false,
    hasAttachments: false,
    smartCategory: "people",
    mailboxIds: ["mb_inbox"],
    spaceLinks: [],
  };
}

const THREAD_2: MailThreadSummary = makeThread("t2", "Deploy notification");

const THREAD_DETAIL_2: MailThreadDetail = {
  summary: THREAD_2,
  messages: [
    {
      ...THREAD_DETAIL_1.messages[0]!,
      id: "m2",
      threadId: "t2",
      subject: "Deploy notification",
    },
  ],
};

/**
 * A promise plus a handle to settle it from the test, so a case can hold an IPC
 * call open while it changes the view underneath it — which is the whole shape
 * of the staleness bugs the guards below pin.
 *
 * The obvious `let resolve: ((v: T) => void) | null = null` assigned inside the
 * Promise executor does NOT compile: an assignment in a callback contributes
 * nothing to control-flow narrowing, so at the call site the variable is still
 * `null`-typed and `resolve?.(v)` is reported as "This expression is not
 * callable / Type 'never' has no call signatures" by `tsc` (which `pnpm build`
 * runs). A mutable handle object sidesteps the narrowing question entirely.
 */
function deferred<T>() {
  const handle = { resolve: (_value: T): void => {} };
  const promise = new Promise<T>((resolve) => {
    handle.resolve = resolve;
  });
  return { promise, handle };
}

describe("useMail store", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();

    vi.mocked(mailListAccounts).mockResolvedValue([ACCOUNT_1]);
    vi.mocked(mailGetSettings).mockResolvedValue(DEFAULT_SETTINGS);
    vi.mocked(mailListOutbox).mockResolvedValue([]);
    vi.mocked(mailListIdentities).mockResolvedValue([IDENTITY_1]);
    vi.mocked(mailListMailboxes).mockResolvedValue([ARCHIVE, INBOX]);
    vi.mocked(mailListThreads).mockResolvedValue([THREAD_1]);
    vi.mocked(mailGetThread).mockResolvedValue(THREAD_DETAIL_1);
    vi.mocked(mailSearch).mockResolvedValue([THREAD_1]);
    vi.mocked(mailMutateMessages).mockResolvedValue(undefined);
    vi.mocked(mailSaveDraft).mockResolvedValue({
      draftEmailId: "draft_1",
      threadId: "t1",
      cleanupWarning: null,
    } satisfies SavedDraft);
    vi.mocked(mailQueueSend).mockResolvedValue(OUTBOX_1);
    vi.mocked(mailCancelSend).mockResolvedValue(true);
    vi.mocked(mailConnectFastmailOauth).mockResolvedValue(ACCOUNT_2);
    vi.mocked(mailConnectApiToken).mockResolvedValue(ACCOUNT_2);
    vi.mocked(mailDisconnectAccount).mockResolvedValue(undefined);
    vi.mocked(mailSyncNow).mockResolvedValue(undefined);
    vi.mocked(mailSaveSettings).mockResolvedValue(undefined);
  });

  it("loadInitial populates accounts, prefers inbox mailbox, loads threads, and marks loadedOnce", async () => {
    await useMail.getState().loadInitial();

    const state = useMail.getState();
    expect(state.loadedOnce).toBe(true);
    expect(state.loading).toBe(false);
    expect(state.error).toBeNull();
    expect(state.accounts).toEqual([ACCOUNT_1]);
    expect(state.activeAccountId).toBe("acc_1");
    expect(state.identities).toEqual([IDENTITY_1]);
    expect(state.activeMailboxId).toBe("mb_inbox");
    expect(state.threads).toEqual([THREAD_1]);
    expect(state.settings).toEqual(DEFAULT_SETTINGS);

    // Page 0 of a THREAD_PAGE_SIZE-sized page: the fetchers now pass limit and
    // offset explicitly instead of relying on the command's defaults, which is
    // what makes anything past thread 50 reachable at all.
    expect(mailListThreads).toHaveBeenCalledWith({
      accountId: "acc_1",
      mailboxId: "mb_inbox",
      smartCategory: null,
      linkedOnly: false,
      limit: 50,
      offset: 0,
    });
  });

  it("loadInitial handles zero accounts cleanly without calling mailbox/thread commands", async () => {
    vi.mocked(mailListAccounts).mockResolvedValueOnce([]);
    await useMail.getState().loadInitial();

    const state = useMail.getState();
    expect(state.loadedOnce).toBe(true);
    expect(state.accounts).toEqual([]);
    expect(state.activeAccountId).toBeNull();
    expect(state.mailboxes).toEqual([]);
    expect(state.threads).toEqual([]);
    expect(mailListMailboxes).not.toHaveBeenCalled();
    expect(mailListThreads).not.toHaveBeenCalled();
  });

  it("setSmartFilter maps people/all to smartCategory, and linkedOnly is always false now", async () => {
    // THE `"linked"` ARM IS GONE. It was the mail↔Space link filter — "threads
    // linked to a Space" — and the link surface is cut, so
    // `MailSmartFilter` is `SmartCategory | "all"` and `smartFilterQuery`'s
    // `linkedOnly` branch went with it. The FIELD stays on the wire args
    // (`linkedOnly: false`, hard-coded, because `mailListThreads`'s signature
    // still carries it and Rust still accepts it) — deleting the key would be a
    // wire change this cut has no reason to make.
    //
    // The old third assertion (`setSmartFilter("all")` → `linkedOnly: true`) was
    // the `"linked"` arm's shape, reached by a filter name that no longer exists.
    await useMail.getState().loadInitial();
    vi.mocked(mailListThreads).mockClear();

    await useMail.getState().setSmartFilter("people");
    expect(mailListThreads).toHaveBeenLastCalledWith({
      accountId: "acc_1",
      mailboxId: "mb_inbox",
      smartCategory: "people",
      linkedOnly: false,
      limit: 50,
      offset: 0,
    });

    await useMail.getState().setSmartFilter("all");
    expect(mailListThreads).toHaveBeenLastCalledWith({
      accountId: "acc_1",
      mailboxId: "mb_inbox",
      smartCategory: null,
      linkedOnly: false,
      limit: 50,
      offset: 0,
    });
  });

  it("selectMailbox and selectThread load thread detail and clear stale search", async () => {
    await useMail.getState().loadInitial();
    await useMail.getState().runSearch("roadmap", true);
    expect(useMail.getState().searchResults).toEqual([THREAD_1]);
    expect(mailSearch).toHaveBeenCalledWith({
      accountId: "acc_1",
      query: "roadmap",
      mailboxId: "mb_inbox",
      remote: true,
      sort: "newest",
    });

    await useMail.getState().selectMailbox("mb_archive");
    expect(useMail.getState().activeMailboxId).toBe("mb_archive");
    expect(useMail.getState().searchQuery).toBe("");
    expect(useMail.getState().searchResults).toBeNull();

    await useMail.getState().selectThread("t1");
    expect(mailGetThread).toHaveBeenCalledWith("acc_1", "t1");
    // `markReadOnView` defaults to true, so opening an unread conversation marks it seen.
    expect(useMail.getState().activeThread).toEqual({
      summary: { ...THREAD_DETAIL_1.summary, unreadCount: 0 },
      messages: THREAD_DETAIL_1.messages.map((m) => ({ ...m, isSeen: true })),
    });
    expect(mailMutateMessages).toHaveBeenCalledWith("acc_1", ["m1"], {
      kind: "markSeen",
      seen: true,
    });

    // When `markReadOnView` is disabled, opening an unread conversation leaves it unread.
    vi.mocked(mailMutateMessages).mockClear();
    useMail.setState({
      settings: { ...DEFAULT_SETTINGS, markReadOnView: false },
      activeThreadId: null,
      activeThread: null,
    });
    await useMail.getState().selectThread("t1");
    expect(useMail.getState().activeThread).toEqual(THREAD_DETAIL_1);
    expect(mailMutateMessages).not.toHaveBeenCalled();
  });

  it("mutateSelected forwards mutation and refreshes threads", async () => {
    await useMail.getState().loadInitial();
    await useMail.getState().selectThread("t1");
    vi.mocked(mailListThreads).mockClear();

    await useMail.getState().mutateSelected(["m1"], { kind: "archive" });
    expect(mailMutateMessages).toHaveBeenCalledWith("acc_1", ["m1"], {
      kind: "archive",
    });
    expect(mailListThreads).toHaveBeenCalledTimes(1);
    expect(mailGetThread).toHaveBeenCalledWith("acc_1", "t1");
  });

  it("composer lifecycle: openComposer -> saveDraft -> queueSend -> cancelSend", async () => {
    await useMail.getState().loadInitial();

    useMail.getState().openComposer({ subject: "Draft subject" });
    const draft = useMail.getState().composerDraft as DraftInput;
    expect(draft).not.toBeNull();
    expect(draft.accountId).toBe("acc_1");
    expect(draft.identityId).toBe("id_1");
    expect(draft.subject).toBe("Draft subject");

    const saved = await useMail.getState().saveDraft(draft);
    expect(saved).toEqual({
      draftEmailId: "draft_1",
      threadId: "t1",
      cleanupWarning: null,
    });
    expect(useMail.getState().composerDraft?.draftId).toBe("draft_1");

    const queued = await useMail.getState().queueSend({
      draftEmailId: "draft_1",
      identityId: "id_1",
      subject: "Draft subject",
      toSummary: "carol@example.com",
    });
    expect(queued).toEqual(OUTBOX_1);
    expect(useMail.getState().composerDraft).toBeNull();
    expect(useMail.getState().outbox).toEqual([OUTBOX_1]);

    const cancelled = await useMail.getState().cancelSend("outbox_1");
    expect(cancelled).toBe(true);
    expect(useMail.getState().outbox).toEqual([]);
  });

  it("connectApiToken / connectFastmailOAuth / disconnectAccount / syncNow / saveSettings", async () => {
    await useMail.getState().loadInitial();

    const connected = await useMail.getState().connectApiToken("fmu1-secret", null);
    expect(connected).toEqual(ACCOUNT_2);
    expect(useMail.getState().accounts.map((a) => a.id)).toEqual(["acc_1", "acc_2"]);
    expect(useMail.getState().activeAccountId).toBe("acc_2");

    await useMail.getState().syncNow();
    expect(mailSyncNow).toHaveBeenCalledWith("acc_2");

    await useMail.getState().disconnectAccount("acc_2");
    expect(mailDisconnectAccount).toHaveBeenCalledWith("acc_2");
    expect(useMail.getState().accounts.map((a) => a.id)).toEqual(["acc_1"]);
    expect(useMail.getState().activeAccountId).toBe("acc_1");

    const updatedSettings: MailSettings = { ...DEFAULT_SETTINGS, undoSendSecs: 15 };
    await useMail.getState().saveSettings(updatedSettings);
    expect(mailSaveSettings).toHaveBeenCalledWith(updatedSettings);
    expect(useMail.getState().settings).toEqual(updatedSettings);

    const oauthAcc = await useMail.getState().connectFastmailOAuth();
    expect(oauthAcc).toEqual(ACCOUNT_2);
  });

  it("event handlers update accounts, outbox, draft composer, and silently refresh on sync", async () => {
    await useMail.getState().loadInitial();
    vi.mocked(mailListThreads).mockClear();

    useMail.getState().applyAccountStatusEvent({
      accountId: "acc_1",
      status: "syncing",
      lastError: null,
      lastSyncedAt: 1_700_000_000_000,
    });
    expect(useMail.getState().accounts[0]?.status).toBe("syncing");

    useMail.getState().applyOutboxEvent({
      accountId: "acc_1",
      outboxId: "outbox_1",
      status: "queued",
      entry: OUTBOX_1,
    });
    expect(useMail.getState().outbox).toEqual([OUTBOX_1]);

    useMail.getState().applyOutboxEvent({
      accountId: "acc_1",
      outboxId: "outbox_1",
      status: "sent",
      entry: { ...OUTBOX_1, status: "sent" },
    });
    expect(useMail.getState().outbox).toEqual([]);

    useMail.getState().applyDraftReadyEvent({
      accountId: "acc_1",
      draftEmailId: "draft_agent",
      threadId: "t1",
      subject: "Re: Roadmap",
      to: [{ name: "Carol", email: "carol@example.com" }],
      cc: [],
      bcc: [],
      textBody: "Sounds good!",
      htmlBody: null,
      identityId: "id_1",
    });
    expect(useMail.getState().draftAgentNotice).toBe(true);
    expect(useMail.getState().composerDraft?.draftId).toBe("draft_agent");

    await useMail.getState().applySyncEvent({
      accountId: "acc_1",
      syncedAt: 1_700_000_010_000,
      upsertedMessages: 1,
    });
    expect(mailListThreads).toHaveBeenCalledTimes(1);

    useMail.getState().applyAccountStatusEvent({
      accountId: "acc_1",
      disconnected: true,
    });
    expect(useMail.getState().accounts).toEqual([]);
    expect(useMail.getState().activeAccountId).toBeNull();
  });

  describe("stale-view guards (PR #245 review)", () => {
    /**
     * REGRESSION: sync restored the previously-selected conversation.
     *
     * applySyncEvent snapshots activeThreadId, awaits three IPC calls, then
     * re-checked ONLY activeAccountId before writing activeThread back. Clicking
     * another thread mid-flight means selectThread had already moved to B, and
     * this write stomped A's detail back over it — the reading pane showed A
     * while the list highlighted B, and Archive/Star/Reply then acted on A's
     * messageIds.
     */
    it("applySyncEvent discards its activeThread when the thread changed mid-flight", async () => {
      await useMail.getState().loadInitial();
      await useMail.getState().selectThread("t1");
      expect(useMail.getState().activeThread?.summary.id).toBe("t1");

      // The sync's own mailGetThread("t1") stays pending so only ITS write can
      // be the one that lands last; the user's click on t2 resolves normally.
      const staleThread = deferred<MailThreadDetail>();
      vi.mocked(mailGetThread).mockImplementation((_accountId, threadId) =>
        threadId === "t1"
          ? staleThread.promise
          : Promise.resolve(THREAD_DETAIL_2),
      );

      const inFlight = useMail.getState().applySyncEvent({
        accountId: "acc_1",
        syncedAt: 1_700_000_010_000,
      });

      await useMail.getState().selectThread("t2");
      expect(useMail.getState().activeThreadId).toBe("t2");
      expect(useMail.getState().activeThread?.summary.id).toBe("t2");

      staleThread.handle.resolve(THREAD_DETAIL_1);
      await inFlight;

      expect(useMail.getState().activeThread?.summary.id).toBe("t2");
    });

    it("applySyncEvent discards its whole refresh when the mailbox changed mid-flight", async () => {
      await useMail.getState().loadInitial();
      const inboxPage = Array.from({ length: 50 }, (_, i) =>
        makeThread(`t_inbox_${i}`, `Inbox thread ${i}`),
      );
      const archivePage = [makeThread("t_archive_only", "Archive only")];
      vi.mocked(mailListThreads).mockImplementation((params) =>
        Promise.resolve(params.mailboxId === "mb_inbox" ? inboxPage : archivePage),
      );

      const mailboxesPending = deferred<Mailbox[]>();
      vi.mocked(mailListMailboxes).mockImplementation(
        () => mailboxesPending.promise,
      );

      const inFlight = useMail.getState().applySyncEvent({
        accountId: "acc_1",
        syncedAt: 1_700_000_010_000,
      });

      await useMail.getState().selectMailbox("mb_archive");
      expect(useMail.getState().activeMailboxId).toBe("mb_archive");

      mailboxesPending.handle.resolve([ARCHIVE, INBOX]);
      await inFlight;

      expect(useMail.getState().threads).toBe(archivePage);
    });

    /**
     * REGRESSION: mutateSelected had NO post-await guard at all — not even the
     * account check applySyncEvent did have — so switching accounts
     * mid-mutation wrote the old account's mailboxes/threads/thread into the new
     * account's view.
     */
    it("mutateSelected discards its refresh when the account changed mid-flight", async () => {
      vi.mocked(mailListMailboxes).mockImplementation((accountId) =>
        Promise.resolve(accountId === "acc_2" ? [SENT] : [ARCHIVE, INBOX]),
      );
      vi.mocked(mailListThreads).mockImplementation((params) =>
        Promise.resolve(
          params.accountId === "acc_2"
            ? [makeThread("t_acc2", "Account two thread")]
            : [THREAD_1],
        ),
      );
      vi.mocked(mailGetThread).mockImplementation((accountId, threadId) =>
        Promise.resolve(accountId === "acc_2" ? THREAD_DETAIL_2 : {
          ...THREAD_DETAIL_1,
          summary: { ...THREAD_DETAIL_1.summary, id: threadId },
        }),
      );

      await useMail.getState().loadInitial();
      await useMail.getState().selectThread("t1");

      const mutationPending = deferred<void>();
      vi.mocked(mailMutateMessages).mockImplementation(
        () => mutationPending.promise,
      );

      const inFlight = useMail.getState().mutateSelected(["m1"], {
        kind: "archive",
      });

      // Switch accounts while the mutation is still in flight.
      await useMail.getState().selectAccount("acc_2");
      expect(useMail.getState().activeAccountId).toBe("acc_2");
      expect(useMail.getState().mailboxes).toEqual([SENT]);

      mutationPending.handle.resolve();
      await inFlight;

      const state = useMail.getState();
      expect(state.mailboxes).toEqual([SENT]);
      expect(state.threads.map((t) => t.id)).toEqual(["t_acc2"]);
      expect(state.activeThread).toBeNull();
      expect(state.error).toBeNull();
    });
  });

  describe("thread paging (PR #245 review)", () => {
    function makePage(prefix: string, count: number, startAt = 0) {
      return Array.from({ length: count }, (_, i) =>
        makeThread(`${prefix}_${startAt + i}`, `Thread ${startAt + i}`),
      );
    }

    it("page-0 fetchers ask for a 50-thread page and record a full page as more", async () => {
      const pageOne = makePage("t", 50);
      vi.mocked(mailListThreads).mockResolvedValue(pageOne);

      await useMail.getState().loadInitial();

      expect(mailListThreads).toHaveBeenCalledWith({
        accountId: "acc_1",
        mailboxId: "mb_inbox",
        smartCategory: null,
        linkedOnly: false,
        limit: 50,
        offset: 0,
      });
      expect(useMail.getState().threadsHasMore).toBe(true);
      expect(useMail.getState().threadOffset).toBe(50);
    });

    it("a short page means there is nothing more to load", async () => {
      await useMail.getState().loadInitial();
      expect(useMail.getState().threadsHasMore).toBe(false);
      expect(useMail.getState().threadOffset).toBe(1);
    });

    it("loadMoreThreads appends the next page and advances the offset", async () => {
      const pageOne = makePage("t", 50);
      const pageTwo = makePage("t", 50, 50);
      vi.mocked(mailListThreads).mockImplementation((params) =>
        Promise.resolve((params.offset ?? 0) === 0 ? pageOne : pageTwo),
      );

      await useMail.getState().loadInitial();
      expect(useMail.getState().threads).toHaveLength(50);

      await useMail.getState().loadMoreThreads();

      expect(mailListThreads).toHaveBeenLastCalledWith({
        accountId: "acc_1",
        mailboxId: "mb_inbox",
        smartCategory: null,
        linkedOnly: false,
        limit: 50,
        offset: 50,
      });
      expect(useMail.getState().threads).toHaveLength(100);
      expect(useMail.getState().threads[50]?.id).toBe("t_50");
      expect(useMail.getState().threadOffset).toBe(100);
      expect(useMail.getState().threadsHasMore).toBe(true);
      expect(useMail.getState().loading).toBe(false);
    });

    it("a final short page ends paging and a further load asks for nothing", async () => {
      const pageOne = makePage("t", 50);
      const pageTwo = makePage("t", 1, 50);
      vi.mocked(mailListThreads).mockImplementation((params) =>
        Promise.resolve((params.offset ?? 0) === 0 ? pageOne : pageTwo),
      );

      await useMail.getState().loadInitial();
      await useMail.getState().loadMoreThreads();

      expect(useMail.getState().threads).toHaveLength(51);
      expect(useMail.getState().threadsHasMore).toBe(false);

      vi.mocked(mailListThreads).mockClear();
      await useMail.getState().loadMoreThreads();
      expect(mailListThreads).not.toHaveBeenCalled();
    });

    it("loadMoreThreads discards a page whose account changed mid-flight", async () => {
      vi.mocked(mailListThreads).mockResolvedValue(makePage("t", 50));
      await useMail.getState().loadInitial();
      expect(useMail.getState().threadsHasMore).toBe(true);

      const pagePending = deferred<MailThreadSummary[]>();
      vi.mocked(mailListThreads).mockImplementation((params) =>
        (params.offset ?? 0) > 0
          ? pagePending.promise
          : Promise.resolve([makeThread("t_acc2", "Account two thread")]),
      );

      const inFlight = useMail.getState().loadMoreThreads();
      await useMail.getState().selectAccount("acc_2");
      const afterSwitch = useMail.getState().threads;

      pagePending.handle.resolve(makePage("t_stale", 50));
      await inFlight;

      expect(useMail.getState().threads).toBe(afterSwitch);
      expect(
        useMail.getState().threads.some((t) => t.id.startsWith("t_stale_")),
      ).toBe(false);
    });

    it("loadMoreThreads discards a page whose mailbox changed mid-flight", async () => {
      vi.mocked(mailListThreads).mockResolvedValue(makePage("t", 50));
      await useMail.getState().loadInitial();

      const pagePending = deferred<MailThreadSummary[]>();
      vi.mocked(mailListThreads).mockImplementation((params) =>
        (params.offset ?? 0) > 0
          ? pagePending.promise
          : Promise.resolve([makeThread("t_archive", "Archive thread")]),
      );

      const inFlight = useMail.getState().loadMoreThreads();
      await useMail.getState().selectMailbox("mb_archive");
      const afterSwitch = useMail.getState().threads;

      pagePending.handle.resolve(makePage("t_stale", 50));
      await inFlight;

      expect(useMail.getState().threads).toBe(afterSwitch);
      expect(
        useMail.getState().threads.some((t) => t.id.startsWith("t_stale_")),
      ).toBe(false);
    });

    it("selectMailbox and setSmartFilter reset paging to page 0", async () => {
      vi.mocked(mailListThreads).mockResolvedValue(makePage("t", 50));
      await useMail.getState().loadInitial();
      await useMail.getState().loadMoreThreads();
      expect(useMail.getState().threads).toHaveLength(100);

      await useMail.getState().selectMailbox("mb_archive");
      expect(useMail.getState().threads).toHaveLength(50);
      expect(useMail.getState().threadOffset).toBe(50);

      await useMail.getState().setSmartFilter("people");
      expect(useMail.getState().threads).toHaveLength(50);
      expect(mailListThreads).toHaveBeenLastCalledWith({
        accountId: "acc_1",
        mailboxId: "mb_archive",
        smartCategory: "people",
        linkedOnly: false,
        limit: 50,
        offset: 0,
      });

      // Switching mailboxes clears any active smartFilter so clicking Inbox
      // never silently hides threads behind a previously selected filter.
      await useMail.getState().selectMailbox("mb_inbox");
      expect(useMail.getState().smartFilter).toBe("all");
      expect(mailListThreads).toHaveBeenLastCalledWith({
        accountId: "acc_1",
        mailboxId: "mb_inbox",
        smartCategory: null,
        linkedOnly: false,
        limit: 50,
        offset: 0,
      });
    });
  });

  it("surfaces ADR 0063 structured IPC errors in error state", async () => {
    vi.mocked(mailConnectApiToken).mockRejectedValueOnce({
      kind: "invalid_input",
      message: "invalid input: API token must not be empty",
    });

    const result = await useMail.getState().connectApiToken("", null);
    expect(result).toBeNull();
    expect(useMail.getState().error).toBe(
      "invalid input: API token must not be empty",
    );
  });
});

/**
 * REGRESSION: Discard did not discard anything.
 *
 * Composer autosave persists to Fastmail, so by the time the user reaches for
 * "Discard" there is a real draft in their Drafts mailbox holding the recipients
 * and the body. `closeComposer` only cleared local state, so the draft stayed
 * there — unreachable from this app, and sendable. `discardDraft` is the delete
 * half; `closeComposer` stays the "keep it" half that the X button uses.
 */
describe("useMail discardDraft", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
  });

  it("deletes the server draft when the composer has a saved draftId", async () => {
    // Two arguments, not one: a draft id is only unique within an account and the
    // provider is selected BY account, so the delete has to name both.
    vi.mocked(mailDeleteDraft).mockResolvedValue(undefined);
    useMail.setState({
      composerDraft: {
        draftId: "draft_9",
        accountId: "acc_1",
        identityId: "id_1",
        inReplyTo: null,
        references: [],
        threadId: "t1",
        to: [{ email: "carol@example.com", name: null }],
        cc: [],
        bcc: [],
        subject: "Gone",
        textBody: "secret body",
        htmlBody: null,
        attachmentBlobIds: [],
      },
      draftAgentNotice: true,
    });

    await useMail.getState().discardDraft();

    expect(mailDeleteDraft).toHaveBeenCalledWith("acc_1", "draft_9");
    expect(useMail.getState().composerDraft).toBeNull();
    expect(useMail.getState().draftAgentNotice).toBe(false);
  });

  it("does NOT call the delete wrapper for an unsaved composer", async () => {
    useMail.getState().openComposer({ subject: "never saved" });
    expect(useMail.getState().composerDraft?.draftId).toBeNull();

    await useMail.getState().discardDraft();

    expect(mailDeleteDraft).not.toHaveBeenCalled();
    expect(useMail.getState().composerDraft).toBeNull();
  });

  it("keeps the composer and reports the error when the server refuses", async () => {
    // A refusal means the draft is STILL in Fastmail. Clearing the composer then
    // would strand it exactly the way the original bug did, silently — and this is
    // the one mail action where a swallowed failure is unrecoverable, because the
    // user has just been told a message is deleted when it is not.
    vi.mocked(mailDeleteDraft).mockRejectedValueOnce(new Error("forbidden"));
    useMail.setState({
      composerDraft: {
        draftId: "draft_9",
        accountId: "acc_1",
        identityId: "id_1",
        inReplyTo: null,
        references: [],
        threadId: "t1",
        to: [],
        cc: [],
        bcc: [],
        subject: "Gone",
        textBody: "body",
        htmlBody: null,
        attachmentBlobIds: [],
      },
    });

    await expect(useMail.getState().discardDraft()).resolves.toBe(false);
    expect(useMail.getState().composerDraft?.draftId).toBe("draft_9");
    expect(useMail.getState().error).toContain("forbidden");
  });
});

/**
 * REGRESSION: a saved draft could never be continued.
 *
 * `openComposer` accepts a `draftId` and `handleSend` uses it, but NO call site
 * in the frontend ever passed one — so pressing Reply on a draft in the Drafts
 * mailbox composed a NEW message whose `save_draft` minted a SECOND draft and
 * orphaned the original. A user who closed the composer, or restarted the app,
 * had no way at all to edit or send the draft they had saved.
 *
 * `editDraft` is the missing switch: it installs the stored draft's own contents
 * with the stored draft's own id, so the next save supersedes that draft in place
 * (`jmap/mutate.rs` destroys `draft_id` once the replacement is created) instead
 * of writing a second copy.
 */
describe("useMail editDraft", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    vi.mocked(mailListAccounts).mockResolvedValue([ACCOUNT_1]);
    vi.mocked(mailGetSettings).mockResolvedValue(DEFAULT_SETTINGS);
    vi.mocked(mailListOutbox).mockResolvedValue([]);
    vi.mocked(mailListIdentities).mockResolvedValue([IDENTITY_1]);
    vi.mocked(mailListMailboxes).mockResolvedValue([ARCHIVE, INBOX]);
    vi.mocked(mailListThreads).mockResolvedValue([THREAD_1]);
    vi.mocked(mailSaveDraft).mockResolvedValue({
      draftEmailId: "draft_1",
      threadId: "t1",
      cleanupWarning: null,
    } satisfies SavedDraft);
    // The read-back FIX-1 added: `editDraft` now loads the stored draft BEFORE the
    // composer is editable, so these cases have to answer that call. Left as a bare
    // `vi.fn()` it returns `undefined`, and `editDraft` would fall through to its
    // "the caller can vouch for the body" branch — the tests would still pass while
    // exercising the FALLBACK, not the read-back they are meant to cover. The values
    // mirror `makeDraftMessage()` so the assertions below are unchanged in meaning.
    vi.mocked(mailGetDraft).mockResolvedValue({
      draftId: "draft_77",
      accountId: "acc_1",
      identityId: "id_1",
      inReplyTo: "<root@example.com>",
      references: ["<root@example.com>"],
      threadId: "t1",
      to: [{ name: "Carol", email: "carol@example.com" }],
      cc: [{ name: "Dan", email: "dan@example.com" }],
      bcc: [{ name: "Eve", email: "eve@example.com" }],
      subject: "Quarterly roadmap (unfinished)",
      textBody: "still writing this",
      htmlBody: "<p>still writing this</p>",
      attachmentBlobIds: ["blob_1"],
    } satisfies DraftInput);
  });

  /** A Drafts-mailbox row: `isDraft`, with a body, recipients and an attachment. */
  function makeDraftMessage() {
    return {
      ...THREAD_DETAIL_1.messages[0]!,
      id: "draft_77",
      threadId: "t1",
      subject: "Quarterly roadmap (unfinished)",
      textBody: "still writing this",
      htmlBodySanitized: "<p>still writing this</p>",
      isDraft: true,
      to: [{ name: "Carol", email: "carol@example.com" }],
      cc: [{ name: "Dan", email: "dan@example.com" }],
      bcc: [{ name: "Eve", email: "eve@example.com" }],
      inReplyTo: ["<root@example.com>"],
      references: ["<root@example.com>"],
      attachments: [
        {
          blobId: "blob_1",
          partId: "a1",
          name: "roadmap.pdf",
          mimeType: "application/pdf",
          size: 1200,
          cid: null,
          isInline: false,
        },
      ],
    };
  }

  it("seeds the composer with the draft's contents and its own draftId", async () => {
    useMail.setState({ activeAccountId: "acc_1", identities: [IDENTITY_1] });

    await useMail.getState().editDraft(draftSeedFromMessage(makeDraftMessage()));

    expect(useMail.getState().composerDraft).toEqual({
      draftId: "draft_77",
      accountId: "acc_1",
      identityId: "id_1",
      // The draft's OWN threading survives a re-save: dropping it would detach
      // the finished message from the conversation it was drafted inside.
      inReplyTo: "<root@example.com>",
      references: ["<root@example.com>"],
      threadId: "t1",
      to: [{ name: "Carol", email: "carol@example.com" }],
      cc: [{ name: "Dan", email: "dan@example.com" }],
      bcc: [{ name: "Eve", email: "eve@example.com" }],
      subject: "Quarterly roadmap (unfinished)",
      textBody: "still writing this",
      htmlBody: "<p>still writing this</p>",
      attachmentBlobIds: ["blob_1"],
    });
    expect(useMail.getState().composerDraft?.draftId).not.toBeNull();
  });

  it("bumps composerSeed, so the composer re-seeds its local fields", async () => {
    // Wave 3 made `composerSeed` the ONLY thing the composer's re-sync effect
    // keys a draft switch on. An `editDraft` that set `composerDraft` directly
    // would show the PREVIOUS draft's text in the boxes while the store held
    // this one — the composer would look like it had ignored the click.
    useMail.setState({ activeAccountId: "acc_1", identities: [IDENTITY_1] });
    useMail.getState().openComposer({ subject: "something else entirely" });
    const before = useMail.getState().composerSeed;

    await useMail.getState().editDraft(draftSeedFromMessage(makeDraftMessage()));

    expect(useMail.getState().composerSeed).toBe(before + 1);
  });

  it("does NOT bump composerSeed when a save merely mints an id", async () => {
    // The other half of the wave 3 invariant, guarded here because `editDraft`
    // now routes THROUGH `openComposer`: an autosave that turns a new draft into
    // a real JMAP id must still not re-seed the fields the user is typing into.
    await useMail.getState().loadInitial();
    useMail.getState().openComposer({ subject: "typing" });
    const before = useMail.getState().composerSeed;

    await useMail.getState().saveDraft(useMail.getState().composerDraft!);

    expect(useMail.getState().composerDraft?.draftId).toBe("draft_1");
    expect(useMail.getState().composerSeed).toBe(before);
  });

  it("leaves the agent notice off for a draft the user is continuing", async () => {
    useMail.setState({ activeAccountId: "acc_1", identities: [IDENTITY_1] });
    useMail.setState({ draftAgentNotice: true });

    await useMail.getState().editDraft(draftSeedFromMessage(makeDraftMessage()));

    // The notice means "an agent wrote this, review it before sending". A draft
    // the user is editing themselves is not that, and leaving it on would train
    // them to ignore the one signal that says a message was auto-composed.
    expect(useMail.getState().draftAgentNotice).toBe(false);
  });

  it("maps a draft row's fields onto the composer seed", () => {
    const seed = draftSeedFromMessage(makeDraftMessage());
    expect(seed).toMatchObject({
      draftId: "draft_77",
      accountId: "acc_1",
      threadId: "t1",
      subject: "Quarterly roadmap (unfinished)",
      textBody: "still writing this",
      htmlBody: "<p>still writing this</p>",
      attachmentBlobIds: ["blob_1"],
    });
  });

  it("falls back to an empty textBody for a draft with no text part", () => {
    // `DraftInput.textBody` is a plain `string` and the Rust side writes it
    // straight into `bodyValues.t`, so a `null` text part has to arrive as ""
    // rather than as the word "null" or a crash.
    const seed = draftSeedFromMessage({ ...makeDraftMessage(), textBody: null });
    expect(seed.textBody).toBe("");
  });
});

/**
 * REGRESSION: a failed send looked exactly like a successful one.
 *
 * The outbox row survives failure (`applyOutboxEvent` removes only sent/cancelled,
 * and `list_active_outbox` selects `status IN ('queued','sending','failed')`), but
 * `UndoSendToast` — the ONLY outbox consumer in the frontend — filtered to
 * `status === "queued"`. A `failed` row therefore vanished the moment it appeared,
 * indistinguishable from a delivered message, and `lastError`, plumbed all the way
 * into `OutboxEntry`, was displayed nowhere. Crash recovery
 * (`recover_stuck_sending_outbox`) produces the same silent disappearance.
 */
describe("draftSeedFromOutboxEntry", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    vi.mocked(mailQueueSend).mockResolvedValue(OUTBOX_1);
  });

  it("maps the entry's own fields onto a composer seed keyed by its draft id", () => {
    const seed = draftSeedFromOutboxEntry(OUTBOX_FAILED);

    expect(seed).toEqual({
      draftId: "draft_1",
      accountId: "acc_1",
      identityId: "id_1",
      subject: "Hello",
      to: [{ name: null, email: "carol@example.com" }],
    });
    // The draft id is the point: it is what makes the composer continue the draft
    // that already exists instead of writing a second one.
    expect(seed.draftId).toBe(OUTBOX_FAILED.draftEmailId);
  });

  it("splits a multi-recipient toSummary back into addresses", () => {
    const seed = draftSeedFromOutboxEntry({
      ...OUTBOX_FAILED,
      toSummary: "carol@example.com, dan@example.com",
    });

    expect(seed.to).toEqual([
      { name: null, email: "carol@example.com" },
      { name: null, email: "dan@example.com" },
    ]);
  });

  it("yields no recipients for an empty or placeholder toSummary", () => {
    // `handleSend` writes the literal "recipients" when a message had no `to`, and
    // that string is not an email address. Seeding the To box with it would put an
    // undeliverable address in the field the user is about to send to.
    expect(
      draftSeedFromOutboxEntry({ ...OUTBOX_FAILED, toSummary: "" }).to,
    ).toEqual([]);
    expect(
      draftSeedFromOutboxEntry({ ...OUTBOX_FAILED, toSummary: "recipients" }).to,
    ).toEqual([]);
  });

  it("re-queues a failed row on the account the ROW belongs to", async () => {
    // `loadInitial`/`mailListOutbox(null)` returns rows for EVERY account, so a
    // failed row can belong to an account the user has since switched away from.
    // Retrying it through the composer's account would look up the draft in the
    // wrong Fastmail account and fail with a not-found nobody would understand.
    useMail.setState({ activeAccountId: "acc_2", composerDraft: null });

    await useMail
      .getState()
      .queueSend({
        accountId: OUTBOX_FAILED.accountId,
        draftEmailId: OUTBOX_FAILED.draftEmailId,
        identityId: OUTBOX_FAILED.identityId,
        subject: OUTBOX_FAILED.subject,
        toSummary: OUTBOX_FAILED.toSummary,
      });

    expect(mailQueueSend).toHaveBeenCalledWith({
      accountId: "acc_1",
      draftEmailId: "draft_1",
      identityId: "id_1",
      subject: "Hello",
      toSummary: "carol@example.com",
    });
  });

  it("leaves an open composer alone when the send did not come from it", async () => {
    // `queueSend` has always closed the composer, which is right for the composer's
    // own Send — the message it was writing is now queued. The Retry button is a
    // second caller and that assumption does not hold for it: a user with an unsaved
    // draft open who clicks Retry on an old failure would watch their draft vanish
    // without asking, and autosave has a 1.2s debounce, so it is often not saved yet.
    useMail.setState({
      activeAccountId: "acc_1",
      composerDraft: {
        draftId: null,
        accountId: "acc_1",
        identityId: "id_1",
        inReplyTo: null,
        references: [],
        threadId: null,
        to: [],
        cc: [],
        bcc: [],
        subject: "work in progress",
        textBody: "do not lose this",
        htmlBody: null,
        attachmentBlobIds: [],
      },
    });

    await useMail.getState().queueSend({
      accountId: "acc_1",
      draftEmailId: "draft_1",
      identityId: "id_1",
      subject: "Hello",
      toSummary: "carol@example.com",
      keepComposerOpen: true,
    });

    expect(useMail.getState().composerDraft?.subject).toBe("work in progress");
  });

  it("still closes the composer for the composer's own Send", async () => {
    // The other half: without `keepComposerOpen` the long-standing behaviour stands.
    useMail.setState({
      activeAccountId: "acc_1",
      composerDraft: {
        draftId: "draft_1",
        accountId: "acc_1",
        identityId: "id_1",
        inReplyTo: null,
        references: [],
        threadId: "t1",
        to: [],
        cc: [],
        bcc: [],
        subject: "Hello",
        textBody: "body",
        htmlBody: null,
        attachmentBlobIds: [],
      },
    });

    await useMail.getState().queueSend({
      draftEmailId: "draft_1",
      identityId: "id_1",
      subject: "Hello",
      toSummary: "carol@example.com",
    });

    expect(useMail.getState().composerDraft).toBeNull();
  });
});
