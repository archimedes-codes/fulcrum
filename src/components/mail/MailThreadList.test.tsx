import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type {
  MailAccount,
  MailMessage,
  MailSettings,
  MailThreadDetail,
  MailThreadSummary,
  Mailbox,
} from "../../lib/tauri";

vi.mock("@/lib/tauri", async () => {
  const actual =
    await vi.importActual<typeof import("@/lib/tauri")>("@/lib/tauri");
  return {
    ...actual,
    mailListThreads: vi.fn(),
    mailGetThread: vi.fn(),
    mailSearch: vi.fn(),
    mailMutateMessages: vi.fn(),
    mailListSpaceLinks: vi.fn(),
  };
});

import { mailListThreads } from "@/lib/tauri";
import { useMail } from "../../store/mail";
import { useMailSmartViews } from "../../store/mailSmartViews";
import { useMailSnooze } from "../../store/mailSnooze";
import { resetStores } from "../../test/resetStores";
import MailThreadList from "./MailThreadList";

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

const MAILBOXES: Mailbox[] = ["inbox", "archive", "trash", "junk"].map(
  (role, index) => ({
    id: `mb_${role}`,
    accountId: "acc_1",
    name: role,
    parentId: null,
    role,
    sortOrder: index,
    totalEmails: 1,
    unreadEmails: 0,
    totalThreads: 1,
    unreadThreads: 0,
  }),
);

function makeThread(id: string): MailThreadSummary {
  return {
    id,
    accountId: "acc_1",
    subject: `Thread ${id}`,
    snippet: `Snippet for ${id}`,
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

/**
 * The paging affordance. `mailListThreads` returns one 50-thread page and the
 * list used to render that array with no way forward, so thread 51 of an
 * 800-thread mailbox was unreachable except by guessing search terms.
 */
describe("MailThreadList paging", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    useMail.setState({
      accounts: [ACCOUNT_1],
      activeAccountId: "acc_1",
      activeMailboxId: "mb_inbox",
      threads: [makeThread("t1")],
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("shows Load more while more pages remain and nothing is loading", () => {
    useMail.setState({ threadsHasMore: true, loading: false });
    render(<MailThreadList />);

    fireEvent.click(screen.getByTestId("mail-load-more"));
    expect(mailListThreads).toHaveBeenCalledTimes(1);
  });

  it("hides Load more while a page is in flight", () => {
    useMail.setState({ threadsHasMore: true, loading: true });
    render(<MailThreadList />);
    expect(screen.queryByTestId("mail-load-more")).toBeNull();
  });

  it("hides Load more once the last page has arrived", () => {
    useMail.setState({ threadsHasMore: false, loading: false });
    render(<MailThreadList />);
    expect(screen.queryByTestId("mail-load-more")).toBeNull();
  });

  it("hides Load more in search mode, where the list is not a paged mailbox", () => {
    useMail.setState({
      threadsHasMore: true,
      loading: false,
      searchResults: [makeThread("t_search")],
    });
    render(<MailThreadList />);
    expect(screen.queryByTestId("mail-load-more")).toBeNull();
  });

  it("appends the fetched page to the rows already on screen", async () => {
    vi.mocked(mailListThreads).mockResolvedValue([
      makeThread("t51"),
      makeThread("t52"),
    ]);
    useMail.setState({
      threads: Array.from({ length: 50 }, (_, i) => makeThread(`t${i}`)),
      threadOffset: 50,
      threadsHasMore: true,
      loading: false,
    });
    render(<MailThreadList />);

    await act(async () => {
      fireEvent.click(screen.getByTestId("mail-load-more"));
    });

    expect(mailListThreads).toHaveBeenCalledWith({
      accountId: "acc_1",
      mailboxId: "mb_inbox",
      smartCategory: null,
      linkedOnly: false,
      limit: 50,
      offset: 50,
    });
    expect(screen.getByTestId("mail-thread-row-t51")).toBeTruthy();
    expect(useMail.getState().threads).toHaveLength(52);
  });
});

/**
 * The `r` shortcut is the SECOND reply path in the app (the reading pane's buttons
 * are the first) and it had the same draft bug: it called `openComposer` with no
 * `draftId`, so pressing `r` on a draft in the Drafts mailbox composed a duplicate
 * instead of continuing it. Fixing only the buttons would have left the keyboard
 * path minting a second draft, which is the path the Drafts mailbox is navigated by.
 */
describe("MailThreadList r shortcut on a draft", () => {
  function makeMessage(over: Partial<MailMessage> = {}): MailMessage {
    return {
      id: "M_DRAFT",
      accountId: "acc_1",
      threadId: "t1",
      mailboxIds: ["mb_drafts"],
      from: [{ name: "Alice", email: "alice@fastmail.com" }],
      to: [{ name: "Carol", email: "carol@example.com" }],
      cc: [],
      bcc: [],
      replyTo: [],
      subject: "Quarterly roadmap (unfinished)",
      receivedAt: 1_700_000_000_000,
      sentAt: 1_700_000_000_000,
      preview: "still writing this",
      textBody: "still writing this",
      htmlBodySanitized: null,
      hasRemoteImages: false,
      isSeen: true,
      isFlagged: false,
      isDraft: true,
      isJunk: false,
      smartCategory: "people",
      authResults: null,
      listUnsubscribe: null,
      messageId: null,
      inReplyTo: [],
      references: [],
      attachments: [],
      ...over,
    };
  }

  function makeDetail(messages: MailMessage[]): MailThreadDetail {
    return { summary: makeThread("t1"), messages };
  }

  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    useMail.setState({
      accounts: [ACCOUNT_1],
      activeAccountId: "acc_1",
      activeMailboxId: "mb_drafts",
      threads: [makeThread("t1")],
      activeThreadId: "t1",
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("edits the draft instead of composing a duplicate", () => {
    const openComposer = vi.fn();
    const editDraft = vi.fn();
    useMail.setState({
      openComposer,
      editDraft,
      activeThread: makeDetail([makeMessage()]),
    });
    render(<MailThreadList />);

    fireEvent.keyDown(window, { key: "r" });

    expect(editDraft).toHaveBeenCalledTimes(1);
    expect(editDraft.mock.calls[0]![0]).toMatchObject({
      draftId: "M_DRAFT",
      subject: "Quarterly roadmap (unfinished)",
      textBody: "still writing this",
    });
    expect(openComposer).not.toHaveBeenCalled();
  });

  it("still composes a normal reply for a received message (regression guard)", () => {
    const openComposer = vi.fn();
    const editDraft = vi.fn();
    useMail.setState({
      openComposer,
      editDraft,
      activeThread: makeDetail([makeMessage({ isDraft: false })]),
    });
    render(<MailThreadList />);

    fireEvent.keyDown(window, { key: "r" });

    expect(openComposer).toHaveBeenCalledTimes(1);
    expect(editDraft).not.toHaveBeenCalled();
    expect(openComposer.mock.calls[0]![0]).not.toHaveProperty("draftId");
  });

  it("renders configurable right-side quick actions on preview rows and invokes mutateThread without selecting", () => {
    const mutateThread = vi.fn().mockResolvedValue(undefined);
    const selectThread = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      accounts: [ACCOUNT_1],
      activeAccountId: "acc_1",
      activeMailboxId: "mb_inbox",
      threads: [makeThread("t1")],
      mutateThread,
      selectThread,
      settings: {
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
        previewActions: ["archive", "trash", "star", "markRead"],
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
      },
    });
    render(<MailThreadList />);

    const actions = screen.getByTestId("mail-thread-actions-t1");
    expect(actions.className).toContain("group-hover:opacity-100");
    // Star is always visible next to the timestamp; hover bar holds the other 3 actions.
    expect(actions.querySelectorAll("button")).toHaveLength(3);
    expect(screen.getByRole("button", { name: "Star" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Archive" }));
    expect(mutateThread).toHaveBeenCalledWith(
      expect.objectContaining({ id: "t1" }),
      { kind: "archive" },
    );
    expect(selectThread).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Trash" }));
    expect(mutateThread).toHaveBeenCalledWith(
      expect.objectContaining({ id: "t1" }),
      { kind: "trash" },
    );
  });

  /**
   * THE KEYBOARD PATH OF THE QUICK ACTIONS.
   *
   * A row is `role="button" tabIndex={0}` with an `Enter`/`" "` handler, and the
   * quick-action buttons sit INSIDE it. Their `onClick` calls `stopPropagation`,
   * but a key is not a click — keydown bubbles, the row's handler saw it, and its
   * `preventDefault()` is exactly what cancels a button's activation: Space on a
   * focused button does nothing at all, and Enter opened the row instead of
   * pressing the button. `stopPropagation` in `onClick` cannot help, because the
   * keydown never reaches `onClick`.
   *
   * jsdom does NOT implement the activation behaviour HTML specifies (a Space
   * keydown on a focused button fires a click), so a plain `fireEvent.keyDown`
   * would pass against the broken handler for the wrong reason — nothing would
   * have called anything. These cases therefore read the keydown's `cancelable`
   * return value (`false` means a handler called `preventDefault()`, i.e. the
   * activation was cancelled) and then perform the click the browser WOULD have
   * sent, which is what pins the division of labour: the row's handler must leave
   * the button's key alone, and the button must then do its own job without
   * selecting the row.
   */
  it("restores an archived active conversation with the e shortcut", () => {
    const mutateSelected = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      mailboxes: MAILBOXES,
      activeMailboxId: "mb_archive",
      mutateSelected,
      activeThreadId: "t1",
      activeThread: {
        summary: { ...makeThread("t1"), mailboxIds: ["mb_archive"] },
        messages: [
          {
            ...makeMessage({ id: "M_ARCHIVE" }),
            mailboxIds: ["mb_archive"],
          },
        ],
      },
    });
    render(<MailThreadList />);

    fireEvent.keyDown(window, { key: "e" });

    expect(mutateSelected).toHaveBeenCalledWith(["M_ARCHIVE"], {
      kind: "restoreToInbox",
    });
  });

  it("lets the keyboard activate the Archive quick action without selecting the row", () => {
    const mutateThread = vi.fn().mockResolvedValue(undefined);
    const selectThread = vi.fn().mockResolvedValue(undefined);
    useMail.setState({ mutateThread, selectThread });
    render(<MailThreadList />);

    const archive = screen.getByRole("button", { name: "Archive" });
    archive.focus();
    // `false` here would mean the row swallowed the key and cancelled the
    // button's activation.
    expect(fireEvent.keyDown(archive, { key: " " })).toBe(true);
    // The click a browser sends on keyUP for a Space-activated button.
    fireEvent.click(archive);

    expect(mutateThread).toHaveBeenCalledWith(
      expect.objectContaining({ id: "t1" }),
      { kind: "archive" },
    );
    expect(selectThread).not.toHaveBeenCalled();
  });

  it("does not swallow the row's own Space and Enter, which still select it", () => {
    const mutateThread = vi.fn().mockResolvedValue(undefined);
    const selectThread = vi.fn().mockResolvedValue(undefined);
    useMail.setState({ mutateThread, selectThread });
    render(<MailThreadList />);

    const row = screen.getByTestId("mail-thread-row-t1");
    row.focus();
    // The row is the activation target, so its handler still owns these keys and
    // still suppresses the page scroll Space would otherwise cause.
    expect(fireEvent.keyDown(row, { key: " " })).toBe(false);
    expect(fireEvent.keyDown(row, { key: "Enter" })).toBe(false);
    expect(selectThread).toHaveBeenCalledWith("t1");
    expect(mutateThread).not.toHaveBeenCalled();
  });

  it("shows a dismissible active smart-filter pill and clears back to all", () => {

    const setSmartFilter = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      accounts: [ACCOUNT_1],
      activeAccountId: "acc_1",
      activeMailboxId: "mb_inbox",
      smartFilter: "people",
      threads: [makeThread("t1")],
      setSmartFilter,
    });
    render(<MailThreadList />);

    const pill = screen.getByTestId("mail-active-smart-filter");
    expect(pill.textContent).toContain("People");

    fireEvent.click(pill);
    expect(setSmartFilter).toHaveBeenCalledWith("all");
  });
});

/**
 * THE JUNK SURFACES IN THIS COMPONENT: the hover-bar button and the `n`/`u`
 * keyboard shortcuts. `j` is TAKEN (next-thread navigation), so the junk keys
 * are `n` (report junk) and `u` (report not junk) — both measured free against
 * every other listener in the app (`f` needs Cmd/Ctrl, `/`, `j`, `k`, `c`, `e`,
 * `s`, `r` are `MailThreadList`'s own; `useAppShortcuts` claims Cmd/Ctrl+J only,
 * which the handler's modifier guard already excludes).
 */
describe("MailThreadList junk actions", () => {
  function makeMessage(over: Partial<MailMessage> = {}): MailMessage {
    return {
      id: "M_JUNK",
      accountId: "acc_1",
      threadId: "t1",
      mailboxIds: ["mb_inbox"],
      from: [{ name: "Carol", email: "carol@example.com" }],
      to: [{ name: "Alice", email: "alice@fastmail.com" }],
      cc: [],
      bcc: [],
      replyTo: [],
      subject: "Win a prize now",
      receivedAt: 1_700_000_000_000,
      sentAt: 1_700_000_000_000,
      preview: "preview",
      textBody: "the body",
      htmlBodySanitized: null,
      hasRemoteImages: false,
      isSeen: true,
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
      ...over,
    };
  }

  const JUNK_SETTINGS: MailSettings = {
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
    previewActions: ["archive", "trash", "star", "markRead", "junk"],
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

  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    useMail.setState({
      accounts: [ACCOUNT_1],
      activeAccountId: "acc_1",
      activeMailboxId: "mb_inbox",
      threads: [makeThread("t1")],
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("offers Inbox for an archived row and restores it", () => {
    const mutateThread = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      mailboxes: MAILBOXES,
      activeMailboxId: "mb_archive",
      threads: [{ ...makeThread("t1"), mailboxIds: ["mb_archive"] }],
      mutateThread,
    });
    render(<MailThreadList />);

    fireEvent.click(
      within(screen.getByTestId("mail-thread-actions-t1")).getByRole("button", {
        name: "Inbox",
      }),
    );
    expect(mutateThread).toHaveBeenCalledWith(
      expect.objectContaining({ id: "t1" }),
      { kind: "restoreToInbox" },
    );
  });

  it("offers Not junk for a junk row", () => {
    const mutateThread = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      mailboxes: MAILBOXES,
      activeMailboxId: "mb_junk",
      threads: [{ ...makeThread("t1"), mailboxIds: ["mb_junk"] }],
      mutateThread,
      settings: {
        ...useMail.getState().settings!,
        previewActions: ["archive", "junk"],
      },
    });
    render(<MailThreadList />);

    const hoverActions = within(screen.getByTestId("mail-thread-actions-t1"));
    expect(hoverActions.queryByRole("button", { name: "Report as junk" })).toBeNull();
    const notJunk = hoverActions.getByRole("button", { name: "Not junk" });
    expect(notJunk).toBeTruthy();
    fireEvent.click(notJunk);
    expect(mutateThread).toHaveBeenCalledWith(
      expect.objectContaining({ id: "t1" }),
      { kind: "junk", junk: false },
    );
  });

  it("keeps Archive and Trash available in an opened custom label view", () => {
    const customMailboxes = MAILBOXES.map((mailbox) =>
      mailbox.id === "mb_inbox"
        ? { ...mailbox, id: "mb_label", name: "Receipts", role: null }
        : mailbox,
    );
    const mutateThread = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      mailboxes: customMailboxes,
      activeAccountId: "acc_1",
      activeMailboxId: "mb_label",
      threads: [
        {
          ...makeThread("t1"),
          mailboxIds: ["mb_label", "mb_archive", "mb_trash"],
        },
      ],
      mutateThread,
      settings: {
        ...useMail.getState().settings!,
        previewActions: ["archive", "trash", "junk"],
      },
    });
    render(<MailThreadList />);

    const hoverActions = within(screen.getByTestId("mail-thread-actions-t1"));
    expect(hoverActions.getByRole("button", { name: "Archive" })).toBeTruthy();
    expect(hoverActions.getByRole("button", { name: "Trash" })).toBeTruthy();
    expect(hoverActions.getByRole("button", { name: "Junk" })).toBeTruthy();

    fireEvent.click(hoverActions.getByRole("button", { name: "Archive" }));
    expect(mutateThread).toHaveBeenCalledWith(
      expect.objectContaining({ id: "t1" }),
      { kind: "archive" },
    );

    fireEvent.click(hoverActions.getByRole("button", { name: "Trash" }));
    expect(mutateThread).toHaveBeenCalledWith(
      expect.objectContaining({ id: "t1" }),
      { kind: "trash" },
    );
  });

  it("uses a search result's own folder instead of the sidebar folder", () => {
    const mutateThread = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      mailboxes: MAILBOXES,
      activeMailboxId: "mb_inbox",
      searchResults: [{ ...makeThread("t_archive"), mailboxIds: ["mb_archive"] }],
      mutateThread,
    });
    render(<MailThreadList />);

    fireEvent.click(
      within(screen.getByTestId("mail-thread-actions-t_archive")).getByRole("button", {
        name: "Inbox",
      }),
    );
    expect(mutateThread).toHaveBeenCalledWith(
      expect.objectContaining({ id: "t_archive" }),
      { kind: "restoreToInbox" },
    );
  });

  it("omits Trash for a row already in Trash", () => {
    useMail.setState({
      mailboxes: MAILBOXES,
      activeMailboxId: "mb_trash",
      threads: [{ ...makeThread("t1"), mailboxIds: ["mb_trash"] }],
      settings: {
        ...useMail.getState().settings!,
        previewActions: ["archive", "trash"],
      },
    });
    render(<MailThreadList />);

    const hoverActions = within(screen.getByTestId("mail-thread-actions-t1"));
    expect(hoverActions.queryByRole("button", { name: "Trash" })).toBeNull();
    expect(hoverActions.getByRole("button", { name: "Inbox" })).toBeTruthy();
  });

  it("uses the open folder for a mixed-role scoped search result", () => {
    useMail.setState({
      mailboxes: MAILBOXES,
      activeAccountId: "acc_1",
      activeMailboxId: "mb_inbox",
      searchResults: [
        {
          ...makeThread("t_mixed_search"),
          mailboxIds: ["mb_inbox", "mb_trash"],
        },
      ],
      settings: {
        ...useMail.getState().settings!,
        previewActions: ["archive", "trash", "junk"],
      },
    });
    render(<MailThreadList />);

    const hoverActions = within(
      screen.getByTestId("mail-thread-actions-t_mixed_search"),
    );
    expect(hoverActions.getByRole("button", { name: "Archive" })).toBeTruthy();
    expect(hoverActions.getByRole("button", { name: "Trash" })).toBeTruthy();
    expect(hoverActions.getByRole("button", { name: "Junk" })).toBeTruthy();
  });

  it("omits the entire hover container for a mixed-role search result", () => {
    useMail.setState({
      mailboxes: MAILBOXES,
      activeAccountId: "acc_1",
      activeMailboxId: null,
      searchResults: [
        {
          ...makeThread("t_mixed"),
          mailboxIds: ["mb_inbox", "mb_archive"],
        },
      ],
      settings: {
        ...useMail.getState().settings!,
        previewActions: ["archive", "trash", "junk"],
      },
    });
    render(<MailThreadList />);

    expect(
      screen.queryByTestId("mail-thread-actions-t_mixed"),
    ).toBeNull();
  });

  it("omits the entire hover container when every configured action resolves to null", () => {
    useMail.setState({
      mailboxes: MAILBOXES,
      activeAccountId: "acc_1",
      activeMailboxId: null,
      threads: [
        {
          ...makeThread("t_custom"),
          mailboxIds: ["mb_inbox", "mb_archive"],
        },
      ],
      settings: {
        ...useMail.getState().settings!,
        previewActions: ["archive", "trash", "junk", "star"],
      },
    });
    render(<MailThreadList />);

    expect(
      screen.queryByTestId("mail-thread-actions-t_custom"),
    ).toBeNull();
    expect(screen.getByRole("button", { name: "Star" })).toBeTruthy();
  });

  it("keeps the e shortcut scoped to the open folder in a mixed-role search", () => {
    const mutateSelected = vi.fn().mockResolvedValue(undefined);
    const thread = {
      ...makeThread("t1"),
      mailboxIds: ["mb_inbox", "mb_trash"],
    };
    useMail.setState({
      mailboxes: MAILBOXES,
      activeAccountId: "acc_1",
      activeMailboxId: "mb_inbox",
      searchResults: [thread],
      mutateSelected,
      activeThreadId: "t1",
      activeThread: { summary: thread, messages: [makeMessage()] },
    });
    render(<MailThreadList />);

    fireEvent.keyDown(window, { key: "e" });

    expect(mutateSelected).toHaveBeenCalledWith(["M_JUNK"], {
      kind: "archive",
    });
  });

  it("does not use the stale mailbox context for the e shortcut in the snoozed view", () => {
    const mutateSelected = vi.fn().mockResolvedValue(undefined);
    const thread = makeThread("t1");
    useMail.setState({
      mailboxes: MAILBOXES,
      activeMailboxId: "mb_inbox",
      mutateSelected,
      activeThreadId: "t1",
      activeThread: { summary: thread, messages: [makeMessage()] },
    });
    useMailSnooze.setState({
      snoozedViewActive: true,
      snoozes: [
        {
          accountId: "acc_1",
          threadId: "t1",
          untilMs: 1_700_000_000_000,
          sinceMs: 1_700_000_000_000,
          noReply: false,
          createdAt: 1_700_000_000_000,
          thread,
        },
      ],
    });
    render(<MailThreadList />);

    fireEvent.keyDown(window, { key: "e" });

    expect(mutateSelected).not.toHaveBeenCalled();
  });

  it("renders only the dedicated Unsnooze control in the snoozed view", () => {
    const thread = makeThread("t1");
    useMail.setState({
      mailboxes: MAILBOXES,
      activeMailboxId: "mb_inbox",
      settings: {
        ...useMail.getState().settings!,
        previewActions: ["archive", "trash", "junk"],
      },
    });
    useMailSnooze.setState({
      snoozedViewActive: true,
      snoozes: [
        {
          accountId: "acc_1",
          threadId: "t1",
          untilMs: 1_700_000_000_000,
          sinceMs: 1_700_000_000_000,
          noReply: false,
          createdAt: 1_700_000_000_000,
          thread,
        },
      ],
    });
    render(<MailThreadList />);

    expect(screen.getByTestId("mail-unsnooze-row-t1")).toBeTruthy();
    expect(screen.queryByTestId("mail-thread-actions-t1")).toBeNull();
  });

  it("renders a Junk hover button that mutates without selecting the thread", () => {
    const mutateThread = vi.fn().mockResolvedValue(undefined);
    const selectThread = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      mutateThread,
      selectThread,
      settings: JUNK_SETTINGS,
    });
    render(<MailThreadList />);

    const junk = screen.getByRole("button", { name: "Junk" });
    expect(junk).toBeTruthy();

    fireEvent.click(junk);
    expect(mutateThread).toHaveBeenCalledWith(
      expect.objectContaining({ id: "t1" }),
      { kind: "junk", junk: true },
    );
    expect(selectThread).not.toHaveBeenCalled();
  });

  it("n dispatches { kind: junk, junk: true } for the active thread's messages", () => {
    const mutateSelected = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      mutateSelected,
      activeThreadId: "t1",
      activeThread: { summary: makeThread("t1"), messages: [makeMessage()] },
    });
    render(<MailThreadList />);

    fireEvent.keyDown(window, { key: "n" });

    expect(mutateSelected).toHaveBeenCalledWith(["M_JUNK"], {
      kind: "junk",
      junk: true,
    });
  });

  it("u dispatches { kind: junk, junk: false } for the active thread's messages", () => {
    const mutateSelected = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      mutateSelected,
      activeThreadId: "t1",
      activeThread: { summary: makeThread("t1"), messages: [makeMessage()] },
    });
    render(<MailThreadList />);

    fireEvent.keyDown(window, { key: "u" });

    expect(mutateSelected).toHaveBeenCalledWith(["M_JUNK"], {
      kind: "junk",
      junk: false,
    });
  });
});

describe("MailThreadList Smart View & Reminders", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    useMail.setState({
      accounts: [ACCOUNT_1],
      activeAccountId: "acc_1",
      activeMailboxId: "mb_inbox",
      mailboxes: MAILBOXES,
      threads: [],
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("renders reminder pills (Needs reply / Waiting Xd) and 1-click Dismiss button", () => {
    const dismissReminder = vi.fn().mockResolvedValue(true);
    useMailSmartViews.setState({
      views: [
        {
          id: "builtin:reminders",
          accountId: null,
          name: "Reminders",
          icon: "bell",
          query: "needs:action OR is:waiting",
          sortOrder: 0,
          isBuiltin: true,
          isHidden: false,
          createdAtMs: 1000,
          badgeCount: 2,
        },
      ],
      activeSmartViewId: "builtin:reminders",
      threads: [
        {
          thread: makeThread("t_need"),
          reminder: {
            kind: "needs_action",
            summary: "Confirm Thursday meeting time",
            dueAtMs: null,
            lastMessageId: "m1",
            updatedAtMs: 1000,
            waitingDays: null,
          },
        },
        {
          thread: makeThread("t_wait"),
          reminder: {
            kind: "waiting_for_reply",
            summary: null,
            dueAtMs: null,
            lastMessageId: "m2",
            updatedAtMs: 1000,
            waitingDays: 4,
          },
        },
      ],
      dismissReminder,
    });

    render(<MailThreadList />);

    expect(screen.getByTestId("mail-reminder-pill-t_need").textContent).toContain(
      "Needs reply",
    );
    expect(
      screen.getByTestId("mail-reminder-summary-t_need").textContent,
    ).toContain("Confirm Thursday meeting time");
    expect(screen.getByTestId("mail-reminder-pill-t_wait").textContent).toContain(
      "Waiting 4d",
    );

    fireEvent.click(screen.getByTestId("mail-dismiss-reminder-t_need"));
    expect(dismissReminder).toHaveBeenCalledWith("acc_1", "t_need");
  });
});
