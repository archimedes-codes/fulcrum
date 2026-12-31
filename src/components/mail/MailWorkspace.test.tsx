import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import type {
  MailAccount,
  MailDraftReadyPayload,
  MailIdentity,
  MailOutboxUpdatedPayload,
  MailSettings,
  MailThreadDetail,
  MailThreadSummary,
  Mailbox,
  OutboxEntry,
  SavedDraft,
} from "../../lib/tauri";

const eventCapture: {
  sync?: (payload: unknown) => void;
  accountStatus?: (payload: unknown) => void;
  outbox?: (payload: MailOutboxUpdatedPayload) => void;
  draftReady?: (payload: MailDraftReadyPayload) => void;
  unlistenSync: ReturnType<typeof vi.fn>;
  unlistenStatus: ReturnType<typeof vi.fn>;
  unlistenOutbox: ReturnType<typeof vi.fn>;
  unlistenDraft: ReturnType<typeof vi.fn>;
} = {
  unlistenSync: vi.fn(),
  unlistenStatus: vi.fn(),
  unlistenOutbox: vi.fn(),
  unlistenDraft: vi.fn(),
};

vi.mock("../../lib/tauri", async () => {
  const actual =
    await vi.importActual<typeof import("../../lib/tauri")>("../../lib/tauri");
  return {
    ...actual,
    mailListAccounts: vi.fn(),
    mailListIdentities: vi.fn(),
    mailGetSettings: vi.fn(),
    mailListMailboxes: vi.fn(),
    mailListThreads: vi.fn(),
    mailGetThread: vi.fn(),
    mailSearch: vi.fn(),
    mailMutateMessages: vi.fn(),
    mailSaveDraft: vi.fn(),
    mailQueueSend: vi.fn(),
    mailCancelSend: vi.fn(),
    mailListOutbox: vi.fn(),
    mailListSnoozes: vi.fn().mockResolvedValue([]),
    mailSnoozeThread: vi.fn(),
    mailUnsnoozeThread: vi.fn().mockResolvedValue(undefined),
    mailListSmartViews: vi.fn().mockResolvedValue([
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
      {
        id: "builtin:notifications",
        accountId: null,
        name: "Notifications",
        icon: "bell-ring",
        query: "in:inbox category:notifications",
        sortOrder: 1,
        isBuiltin: true,
        isHidden: false,
        createdAtMs: 1000,
        badgeCount: 1,
      },
    ]),
    mailListSmartViewThreads: vi.fn().mockResolvedValue([]),
    mailDismissThreadReminder: vi.fn().mockResolvedValue(true),
    mailDownloadAttachment: vi.fn(),
    mailSyncNow: vi.fn(),
    externalOpen: vi.fn().mockResolvedValue(undefined),
    listenMailSyncUpdated: vi.fn((cb: (p: unknown) => void) => {
      eventCapture.sync = cb;
      return Promise.resolve(eventCapture.unlistenSync);
    }),
    listenMailAccountStatus: vi.fn((cb: (p: unknown) => void) => {
      eventCapture.accountStatus = cb;
      return Promise.resolve(eventCapture.unlistenStatus);
    }),
    listenMailOutboxUpdated: vi.fn((cb: (p: MailOutboxUpdatedPayload) => void) => {
      eventCapture.outbox = cb;
      return Promise.resolve(eventCapture.unlistenOutbox);
    }),
    listenMailDraftReady: vi.fn((cb: (p: MailDraftReadyPayload) => void) => {
      eventCapture.draftReady = cb;
      return Promise.resolve(eventCapture.unlistenDraft);
    }),
  };
});

import {
  externalOpen,
  listenMailAccountStatus,
  listenMailDraftReady,
  listenMailOutboxUpdated,
  listenMailSyncUpdated,
  mailCancelSend,
  mailDownloadAttachment,
  mailGetSettings,
  mailGetThread,
  mailListAccounts,
  mailListIdentities,
  mailListMailboxes,
  mailListOutbox,
  mailListThreads,
  mailMutateMessages,
  mailQueueSend,
  mailSaveDraft,
  mailSearch,
} from "../../lib/tauri";
import { useAppMode } from "../../store/appMode";
import { useMail } from "../../store/mail";
import { useMailSmartViews } from "../../store/mailSmartViews";
import { resetStores } from "../../test/resetStores";
import MailEventBridge from "./MailEventBridge";
import MailSidebar from "./MailSidebar";
import MailWorkspace from "./MailWorkspace";

const ACCOUNT_1: MailAccount = {
  id: "acc_1",
  provider: "fastmailJmap",
  authKind: "oauth",
  email: "alice@fastmail.com",
  displayName: "Alice",
  jmapAccountId: "u1",
  status: "idle",
  lastError: null,
  lastSyncedAt: Date.now(),
  credentialBackend: "keyring",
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
  totalEmails: 12,
  unreadEmails: 3,
  totalThreads: 8,
  unreadThreads: 2,
};

const SENT: Mailbox = {
  id: "mb_sent",
  accountId: "acc_1",
  name: "Sent",
  parentId: null,
  role: "sent",
  sortOrder: 1,
  totalEmails: 4,
  unreadEmails: 0,
  totalThreads: 4,
  unreadThreads: 0,
};

const THREAD_1: MailThreadSummary = {
  id: "t1",
  accountId: "acc_1",
  subject: "Quarterly roadmap",
  snippet: "Let us review Q4 milestones",
  participants: [{ name: "Carol", email: "carol@example.com" }],
  lastReceivedAt: Date.now() - 120_000,
  messageCount: 2,
  unreadCount: 1,
  isFlagged: false,
  hasAttachments: true,
  smartCategory: "people",
  mailboxIds: ["mb_inbox"],
  spaceLinks: [],
};

const THREAD_2: MailThreadSummary = {
  id: "t2",
  accountId: "acc_1",
  subject: "Deploy notification",
  snippet: "Build #42 succeeded",
  participants: [{ name: "CI Bot", email: "ci@example.com" }],
  lastReceivedAt: Date.now() - 3_600_000,
  messageCount: 1,
  unreadCount: 0,
  isFlagged: true,
  hasAttachments: false,
  smartCategory: "notifications",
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
      receivedAt: Date.now() - 600_000,
      sentAt: Date.now() - 600_000,
      preview: "First message in thread",
      textBody: "First message body\n> Earlier quote line",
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
    },
    {
      id: "m2",
      accountId: "acc_1",
      threadId: "t1",
      mailboxIds: ["mb_inbox"],
      from: [{ name: "Carol", email: "carol@example.com" }],
      to: [{ name: "Alice", email: "alice@fastmail.com" }],
      cc: [{ name: "Dave", email: "dave@example.com" }],
      bcc: [],
      replyTo: [],
      subject: "Quarterly roadmap",
      receivedAt: Date.now() - 120_000,
      sentAt: Date.now() - 120_000,
      preview: "Let us review Q4 milestones",
      textBody: "Let us review Q4 milestones",
      htmlBodySanitized: "<p>Let us review Q4 milestones</p>",
      hasRemoteImages: false,
      isSeen: false,
      isFlagged: false,
      isDraft: false,
      isJunk: false,
      smartCategory: "people",
      authResults: {
        spf: "pass",
        dkim: "pass",
        dmarc: "pass",
        raw: "spf=pass dkim=pass dmarc=pass",
      },
      listUnsubscribe: null,
      messageId: null,
      inReplyTo: [],
      references: [],
      attachments: [
        {
          blobId: "blob_1",
          partId: "2",
          name: "roadmap.pdf",
          mimeType: "application/pdf",
          size: 4096,
          cid: null,
          isInline: false,
        },
      ],
    },
  ],
};

const THREAD_3: MailThreadSummary = {
  id: "t3",
  accountId: "acc_1",
  subject: "Nightly index rebuild",
  snippet: "Rebuilt 4,112 rows",
  participants: [{ name: "CI Bot", email: "ci@example.com" }],
  lastReceivedAt: Date.now() - 60_000,
  messageCount: 1,
  unreadCount: 1,
  isFlagged: false,
  hasAttachments: false,
  smartCategory: "notifications",
  mailboxIds: ["mb_inbox"],
  spaceLinks: [],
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
  subject: "Re: Quarterly roadmap",
  toSummary: "carol@example.com",
  sendAtMs: Date.now() + 8_000,
  status: "queued",
  attempts: 0,
  lastError: null,
  createdAtMs: Date.now(),
};

beforeEach(() => {
  vi.clearAllMocks();
  resetStores();
  eventCapture.sync = undefined;
  eventCapture.accountStatus = undefined;
  eventCapture.outbox = undefined;
  eventCapture.draftReady = undefined;

  vi.mocked(mailListAccounts).mockResolvedValue([ACCOUNT_1]);
  vi.mocked(mailListIdentities).mockResolvedValue([IDENTITY_1]);
  vi.mocked(mailGetSettings).mockResolvedValue(DEFAULT_SETTINGS);
  vi.mocked(mailListMailboxes).mockResolvedValue([INBOX, SENT]);
  vi.mocked(mailListThreads).mockResolvedValue([THREAD_1, THREAD_2]);
  vi.mocked(mailGetThread).mockResolvedValue(THREAD_DETAIL_1);
  vi.mocked(mailSearch).mockResolvedValue([THREAD_2]);
  vi.mocked(mailMutateMessages).mockResolvedValue(undefined);
  vi.mocked(mailSaveDraft).mockResolvedValue({
    draftEmailId: "draft_1",
    threadId: "t1",
    cleanupWarning: null,
  } satisfies SavedDraft);
  vi.mocked(mailQueueSend).mockResolvedValue(OUTBOX_1);
  vi.mocked(mailCancelSend).mockResolvedValue(true);
  vi.mocked(mailListOutbox).mockResolvedValue([]);
  vi.mocked(mailDownloadAttachment).mockResolvedValue({
    filePath: "/tmp/roadmap.pdf",
    bytes: [1, 2, 3],
  });
});

afterEach(() => {
  cleanup();
});

async function flushMicrotasks() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
}

describe("MailWorkspace + MailSidebar", () => {
  it("loads initial mail state lazily on mount and leaves the event wiring to MailEventBridge", async () => {
    const { unmount } = render(
      <div className="flex">
        <MailSidebar />
        <MailWorkspace />
      </div>,
    );
    await flushMicrotasks();

    expect(mailListAccounts).toHaveBeenCalledTimes(1);
    // The four listeners belong to `MailEventBridge`, mounted at the `App` root
    // OUTSIDE the mode/view ternary. `MailWorkspace` sits INSIDE the
    // `mode === "mail"` arm, so wiring them here meant a switch to Spaces or
    // Settings unlistened all four and returning to Mail never re-subscribed —
    // `loadedOnce` was already true, so `loadInitial()` was skipped too.
    expect(listenMailSyncUpdated).not.toHaveBeenCalled();
    expect(listenMailAccountStatus).not.toHaveBeenCalled();
    expect(listenMailOutboxUpdated).not.toHaveBeenCalled();
    expect(listenMailDraftReady).not.toHaveBeenCalled();

    expect(screen.getByText("Quarterly roadmap")).toBeTruthy();
    expect(screen.getByText("Deploy notification")).toBeTruthy();
    expect(screen.getByText("Inbox")).toBeTruthy();

    unmount();
    await flushMicrotasks();

    expect(eventCapture.unlistenSync).not.toHaveBeenCalled();
    expect(eventCapture.unlistenStatus).not.toHaveBeenCalled();
    expect(eventCapture.unlistenOutbox).not.toHaveBeenCalled();
    expect(eventCapture.unlistenDraft).not.toHaveBeenCalled();
  });

  it("MailEventBridge subscribes to all 4 mail events once and unlistens on unmount", async () => {
    const { unmount } = render(<MailEventBridge />);
    await flushMicrotasks();

    expect(listenMailSyncUpdated).toHaveBeenCalledTimes(1);
    expect(listenMailAccountStatus).toHaveBeenCalledTimes(1);
    expect(listenMailOutboxUpdated).toHaveBeenCalledTimes(1);
    expect(listenMailDraftReady).toHaveBeenCalledTimes(1);

    unmount();
    await flushMicrotasks();

    expect(eventCapture.unlistenSync).toHaveBeenCalledTimes(1);
    expect(eventCapture.unlistenStatus).toHaveBeenCalledTimes(1);
    expect(eventCapture.unlistenOutbox).toHaveBeenCalledTimes(1);
    expect(eventCapture.unlistenDraft).toHaveBeenCalledTimes(1);
  });

  it("MailEventBridge does not double-subscribe while Mail is mounted beside it", async () => {
    // The bridge lives at the app root and `MailWorkspace` mounts inside the mode
    // arm, so the pair is on screen together for the whole Mail session. If the
    // workspace re-registered the same four events every test would still pass and
    // every event would be applied twice.
    render(
      <>
        <MailEventBridge />
        <div className="flex">
          <MailSidebar />
          <MailWorkspace />
        </div>
      </>,
    );
    await flushMicrotasks();

    expect(listenMailSyncUpdated).toHaveBeenCalledTimes(1);
    expect(listenMailAccountStatus).toHaveBeenCalledTimes(1);
    expect(listenMailOutboxUpdated).toHaveBeenCalledTimes(1);
    expect(listenMailDraftReady).toHaveBeenCalledTimes(1);
  });

  it("delivers mail:sync-updated while Mail is UNMOUNTED, so the store is current before Mail returns", async () => {
    vi.mocked(mailListThreads).mockResolvedValue([THREAD_1, THREAD_2]);

    function ModeHarness() {
      const [mode, setMode] = useState<"mail" | "spaces">("mail");
      return (
        <>
          <MailEventBridge />
          <button
            type="button"
            onClick={() =>
              setMode((current) => (current === "mail" ? "spaces" : "mail"))
            }
          >
            toggle mode
          </button>
          {mode === "mail" ? (
            <div className="flex">
              <MailSidebar />
              <MailWorkspace />
            </div>
          ) : (
            <div>spaces view</div>
          )}
        </>
      );
    }

    render(<ModeHarness />);
    await flushMicrotasks();
    expect(screen.getByText("Quarterly roadmap")).toBeTruthy();

    // Leave Mail — the workspace unmounts, the bridge does not.
    fireEvent.click(screen.getByRole("button", { name: /toggle mode/i }));
    await flushMicrotasks();
    expect(screen.queryByTestId("mail-workspace")).toBeNull();

    // New mail arrives while nothing mail-shaped is on screen.
    vi.mocked(mailListThreads).mockResolvedValue([THREAD_3]);
    act(() => {
      eventCapture.sync?.({ accountId: "acc_1", syncedAt: Date.now() });
    });
    await flushMicrotasks();

    // The store took the update even though Mail was away — the listeners survived.
    expect(useMail.getState().threads.map((t) => t.id)).toEqual(["t3"]);
    expect(eventCapture.unlistenSync).not.toHaveBeenCalled();

    // Back to Mail: the refreshed thread is on screen.
    fireEvent.click(screen.getByRole("button", { name: /toggle mode/i }));
    await flushMicrotasks();
    expect(screen.getByText("Nightly index rebuild")).toBeTruthy();
    expect(listenMailSyncUpdated).toHaveBeenCalledTimes(1);
  });

  it("re-reads the mailbox on remount even when no event arrived while Mail was away", async () => {
    // `loadedOnce` alone is not a valid reason to skip the read: the events the
    // bridge now catches cover what the backend PUSHED, but a thread that changed
    // while the Mail view was unmounted and produced no push for the active
    // account (or a push dropped between the two `listen` promises resolving)
    // would otherwise stay invisible until an app restart.
    vi.mocked(mailListThreads).mockResolvedValue([THREAD_1, THREAD_2]);

    function ModeHarness() {
      const [mode, setMode] = useState<"mail" | "spaces">("mail");
      return (
        <>
          <MailEventBridge />
          <button
            type="button"
            onClick={() =>
              setMode((current) => (current === "mail" ? "spaces" : "mail"))
            }
          >
            toggle mode
          </button>
          {mode === "mail" ? (
            <div className="flex">
              <MailSidebar />
              <MailWorkspace />
            </div>
          ) : (
            <div>spaces view</div>
          )}
        </>
      );
    }

    render(<ModeHarness />);
    await flushMicrotasks();
    const readsBefore = vi.mocked(mailListThreads).mock.calls.length;

    fireEvent.click(screen.getByRole("button", { name: /toggle mode/i }));
    await flushMicrotasks();

    // NO event fired: the mailbox changed server-side and nothing pushed it.
    vi.mocked(mailListThreads).mockResolvedValue([THREAD_3]);

    fireEvent.click(screen.getByRole("button", { name: /toggle mode/i }));
    await flushMicrotasks();

    expect(vi.mocked(mailListThreads).mock.calls.length).toBeGreaterThan(
      readsBefore,
    );
    expect(screen.getByText("Nightly index rebuild")).toBeTruthy();
  });

  it("renders empty state in MailSidebar when no account is connected and opens Email settings on click", async () => {
    vi.mocked(mailListAccounts).mockResolvedValueOnce([]);

    render(
      <div className="flex">
        <MailSidebar />
        <MailWorkspace />
      </div>,
    );
    await flushMicrotasks();

    const btn = screen.getByRole("button", { name: /Open Email Settings/i });
    fireEvent.click(btn);
    expect(useAppMode.getState().pendingSettingsSection).toBe("email");
  });

  it("opens thread detail, folds older messages, expands headers with auth badge, and downloads attachments", async () => {
    render(
      <div className="flex">
        <MailSidebar />
        <MailWorkspace />
      </div>,
    );
    await flushMicrotasks();

    fireEvent.click(screen.getByText("Quarterly roadmap"));
    await flushMicrotasks();

    expect(mailGetThread).toHaveBeenCalledWith("acc_1", "t1");
    // Latest message expanded (renders iframe), older message folded initially
    expect(screen.getByTitle("Email message")).toBeTruthy();
    expect(screen.queryByText(/Earlier quote line/)).toBeNull();

    // Expand folded older message
    fireEvent.click(screen.getByText("First message in thread"));
    expect(screen.getByText(/Earlier quote line/)).toBeTruthy();

    // Expand full headers on m2 to see SPF/DKIM/DMARC badge & Cc
    const latestCard = screen.getByTestId("mail-message-expanded-m2");
    fireEvent.click(within(latestCard).getByRole("button", { name: /Details/i }));
    expect(within(latestCard).getByText(/dave@example\.com/i)).toBeTruthy();
    expect(within(latestCard).getByText(/SPF.*pass/i)).toBeTruthy();

    // The explicit right-side download button calls mailDownloadAttachment and externalOpen
    fireEvent.click(
      screen.getByRole("button", { name: "Download roadmap.pdf" }),
    );
    await flushMicrotasks();
    expect(mailDownloadAttachment).toHaveBeenCalledWith(
      "acc_1",
      "blob_1",
      "roadmap.pdf",
    );
    expect(externalOpen).toHaveBeenCalledWith("/tmp/roadmap.pdf");
  });

  it("supports local + remote search toggle and keyboard navigation (j/k/e/s/c) while standing aside in inputs", async () => {
    render(
      <div className="flex">
        <MailSidebar />
        <MailWorkspace />
      </div>,
    );
    await flushMicrotasks();

    // Keyboard `j` selects first thread
    fireEvent.keyDown(window, { key: "j" });
    await flushMicrotasks();
    expect(useMail.getState().activeThreadId).toBe("t1");

    // Keyboard `e` archives active thread
    fireEvent.keyDown(window, { key: "e" });
    await flushMicrotasks();
    expect(mailMutateMessages).toHaveBeenCalledWith("acc_1", ["m1", "m2"], {
      kind: "archive",
    });

    // Press `/` to open the Spotlight search modal; input stands aside for shortcuts
    fireEvent.keyDown(window, { key: "/" });
    const searchInput = screen.getByTestId("mail-search-input");
    fireEvent.focus(searchInput);
    fireEvent.keyDown(searchInput, { key: "c" });
    expect(useMail.getState().composerDraft).toBeNull();

    // Toggle "Search server" and submit search
    fireEvent.click(screen.getByRole("button", { name: /Search server/i }));
    fireEvent.change(searchInput, { target: { value: "deploy" } });
    fireEvent.submit(searchInput.closest("form")!);
    await flushMicrotasks();

    expect(mailSearch).toHaveBeenCalledWith({
      accountId: "acc_1",
      query: "deploy",
      mailboxId: null,
      remote: true,
      includeTrashAndSpam: false,
      sort: "newest",
      limit: 25,
    });

    // Re-sorting active store search re-runs mailSearch with the selected sort.
    await useMail.getState().runSearch("deploy", true);
    await useMail.getState().setSearchSort("oldest");
    expect(useMail.getState().searchSort).toBe("oldest");
    expect(mailSearch).toHaveBeenLastCalledWith({
      accountId: "acc_1",
      query: "deploy",
      mailboxId: "mb_inbox",
      remote: true,
      sort: "oldest",
    });
  });

  it("composes, saves draft, queues send, shows UndoSendToast, and cancels send on Undo", async () => {
    render(
      <div className="flex">
        <MailSidebar />
        <MailWorkspace />
      </div>,
    );
    await flushMicrotasks();

    fireEvent.click(screen.getByRole("button", { name: /Compose/i }));
    expect(screen.getByTestId("mail-composer")).toBeTruthy();

    fireEvent.change(screen.getByLabelText(/^To$/i), {
      target: { value: "carol@example.com" },
    });
    fireEvent.change(screen.getByLabelText(/^Subject$/i), {
      target: { value: "Re: Quarterly roadmap" },
    });
    fireEvent.change(screen.getByLabelText(/^Message$/i), {
      target: { value: "Looks great!" },
    });

    fireEvent.click(screen.getByRole("button", { name: /^Send$/i }));
    await flushMicrotasks();

    expect(mailSaveDraft).toHaveBeenCalledTimes(1);
    expect(mailQueueSend).toHaveBeenCalledWith({
      accountId: "acc_1",
      draftEmailId: "draft_1",
      identityId: "id_1",
      subject: "Re: Quarterly roadmap",
      toSummary: "carol@example.com",
    });

    // UndoSendToast appears
    expect(screen.getByTestId("undo-send-toast")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /^Undo$/i }));
    await flushMicrotasks();

    expect(mailCancelSend).toHaveBeenCalledWith("outbox_1");
    expect(screen.queryByTestId("undo-send-toast")).toBeNull();
  });

  it("opens composer with agent notice when mail:draft-ready event fires", async () => {
    render(
      <>
        <MailEventBridge />
        <div className="flex">
          <MailSidebar />
          <MailWorkspace />
        </div>
      </>,
    );
    await flushMicrotasks();

    act(() => {
      eventCapture.draftReady?.({
        accountId: "acc_1",
        draftEmailId: "draft_agent",
        threadId: "t1",
        subject: "Re: Quarterly roadmap",
        to: [{ name: "Carol", email: "carol@example.com" }],
        cc: [],
        bcc: [],
        textBody: "Suggested reply from agent",
        htmlBody: null,
        identityId: "id_1",
      });
    });

    expect(screen.getByTestId("mail-composer")).toBeTruthy();
    expect(screen.getByText(/Draft prepared by agent/i)).toBeTruthy();
  });

  it("opens the agent's draft even when it arrives while Mail is UNMOUNTED (the push is never replayed)", async () => {
    // The consequence the finding names: `mail:draft-ready` is a one-shot push
    // with no pull behind it, so when the workspace owned the listener an agent's
    // prepared draft vanished if the user had stepped over to Spaces. The composer
    // is STORE state, so the bridge can land it with nothing mail-shaped mounted
    // and the draft is on screen the moment Mail returns.
    function ModeHarness() {
      const [mode, setMode] = useState<"mail" | "spaces">("mail");
      return (
        <>
          <MailEventBridge />
          <button
            type="button"
            onClick={() =>
              setMode((current) => (current === "mail" ? "spaces" : "mail"))
            }
          >
            toggle mode
          </button>
          {mode === "mail" ? (
            <div className="flex">
              <MailSidebar />
              <MailWorkspace />
            </div>
          ) : (
            <div>spaces view</div>
          )}
        </>
      );
    }

    render(<ModeHarness />);
    await flushMicrotasks();

    fireEvent.click(screen.getByRole("button", { name: /toggle mode/i }));
    await flushMicrotasks();
    expect(screen.queryByTestId("mail-workspace")).toBeNull();

    act(() => {
      eventCapture.draftReady?.({
        accountId: "acc_1",
        draftEmailId: "draft_agent",
        threadId: "t1",
        subject: "Re: Quarterly roadmap",
        to: [{ name: "Carol", email: "carol@example.com" }],
        cc: [],
        bcc: [],
        textBody: "Suggested reply from agent",
        htmlBody: null,
        identityId: "id_1",
      });
    });

    fireEvent.click(screen.getByRole("button", { name: /toggle mode/i }));
    await flushMicrotasks();

    expect(screen.getByTestId("mail-composer")).toBeTruthy();
    expect(screen.getByText(/Draft prepared by agent/i)).toBeTruthy();
    expect(screen.getByDisplayValue("Suggested reply from agent")).toBeTruthy();
  });

  /**
   * Compose AND Sync live in the sidebar; the chrome bar holds neither.
   *
   * Both halves are pinned because both were true of the previous layout and the
   * change was deliberate: the bar held the word "Mail", Search, Compose and
   * Sync, and all of it moved or went. Compose keeps its primary weight and Sync
   * sits beside it as an icon-only ghost — the two read as one action and its
   * refresh, not as two competing calls to attention.
   *
   * Sync's disabled rule is the one that matters: no active account means nothing
   * to sync, and a button that looks clickable while doing nothing is how a sync
   * that never ran gets reported as one that did.
   */
  it("puts Compose and Sync in the sidebar, and leaves neither in the chrome bar", async () => {
    const syncSpy = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      loadedOnce: true,
      accounts: [ACCOUNT_1],
      activeAccountId: ACCOUNT_1.id,
      syncNow: syncSpy,
    });
    render(
      <div className="flex">
        <MailSidebar />
        <MailWorkspace />
      </div>,
    );
    await flushMicrotasks();

    const compose = screen.getByRole("button", { name: /^Compose$/i });
    const sync = screen.getByRole("button", { name: /Sync now/i });

    // BOTH are in the sidebar, and they are siblings — Sync beside Compose.
    const sidebar = screen.getByTestId("mail-sidebar");
    expect(sidebar.contains(compose)).toBe(true);
    expect(sidebar.contains(sync)).toBe(true);
    expect(sync.parentElement).toBe(compose.parentElement);

    // THE STORE'S OWN ACTION, REPLACED BEFORE RENDER — see the setState above.
    // `MailSidebar` reads `syncNow` through a selector at render time, so a spy
    // installed after the render is not the function the button holds.
    fireEvent.click(sync);
    expect(syncSpy).toHaveBeenCalled();
  });

  /**
   * Sync's disabled rule, tested on the SIDEBAR ALONE.
   *
   * The previous version rendered `MailWorkspace` beside it and asserted on the
   * empty state, which cannot work: `MailWorkspace` calls `loadInitial()` on
   * mount, that resolves from the mocked IPC and sets `activeAccountId`, so the
   * `null` the test seeded is gone before the assertion runs — observed, not
   * assumed, by the first version of this case failing with "expected false to be
   * true". Rendering only `MailSidebar` removes the competing writer, and the
   * rule under test — no active account, nothing to sync — is the sidebar's.
   */
  it("disables Sync while no mail account is active", async () => {
    useMail.setState({
      loadedOnce: true,
      accounts: [ACCOUNT_1],
      activeAccountId: null,
    });
    render(<MailSidebar />);
    await flushMicrotasks();

    const sync = screen.getByRole("button", { name: /Sync now/i });
    expect(sync.hasAttribute("disabled")).toBe(true);

    // And it enables the moment an account IS active — the rule is about the
    // ACTIVE account, not merely about accounts existing.
    useMail.setState({ activeAccountId: ACCOUNT_1.id });
    await flushMicrotasks();
    expect(
      screen.getByRole("button", { name: /Sync now/i }).hasAttribute("disabled"),
    ).toBe(false);
  });

  it("docks Mail Assistant as a responsive side sheet, separates narrow overlays, and lets either surface come forward", async () => {
    render(
      <>
        <MailEventBridge />
        <div className="flex">
          <MailSidebar />
          <MailWorkspace />
        </div>
      </>,
    );
    await flushMicrotasks();

    // Open the Mail Composer first, then open the Mail Assistant side sheet
    // (the toggle button now lives in the top chrome bar in App.tsx).
    fireEvent.click(screen.getByRole("button", { name: /^Compose$/i }));
    act(() => {
      useAppMode.getState().setMailSidecarOpen(true);
    });
    await flushMicrotasks();

    const sidecar = screen.getByTestId("mail-session-sidecar");
    const composer = screen.getByTestId("mail-composer");

    // Below `xl:`, sidecar overlays on the right (`fixed inset-y-2 right-2`)
    // while composer anchors on the opposite edge (`left-4`) so neither hides
    // the other on narrow windows; at `xl:` (>= 1280px), sidecar docks as a
    // co-planar Standard Side Sheet and composer shifts beside it.
    expect(sidecar.className).toContain("fixed");
    expect(sidecar.className).toContain("xl:static");
    expect(sidecar.className).toContain("xl:max-w-[400px]");
    expect(composer.className).toContain("left-4");
    expect(composer.className).toContain("xl:left-auto");
    expect(composer.className).toContain("xl:right-[412px]");

    // Opening Mail Assistant while a draft is open raises the assistant (`z-40`)
    // above the non-expanded composer (`z-30`) so its input is immediately usable.
    expect(sidecar.className).toContain("z-40");
    expect(composer.className).toContain("z-30");
    expect(composer.className).not.toContain("z-40");

    // Clicking the composer brings it forward (`z-40`) and drops sidecar to `z-30`.
    fireEvent.pointerDown(composer);
    expect(composer.className).toContain("z-40");
    expect(sidecar.className).toContain("z-30");
    expect(sidecar.className).not.toContain("z-40");

    // Clicking the Mail Assistant brings it back to the front (`z-40`).
    fireEvent.pointerDown(sidecar);
    expect(sidecar.className).toContain("z-40");
    expect(composer.className).toContain("z-30");

    // An autosave write that updates `composerDraft` without bumping `composerSeed`
    // must NOT yank the composer in front of Mail Assistant.
    act(() => {
      const current = useMail.getState().composerDraft!;
      useMail.setState({ composerDraft: { ...current, draftId: "draft_saved" } });
    });
    expect(sidecar.className).toContain("z-40");
    expect(composer.className).toContain("z-30");

    // A genuinely new draft from `mail:draft-ready` (bumps `composerSeed`) raises
    // the composer so the user sees the prepared draft immediately.
    act(() => {
      eventCapture.draftReady?.({
        accountId: "acc_1",
        draftEmailId: "draft_agent",
        threadId: "t1",
        subject: "Re: Quarterly roadmap",
        to: [{ name: "Carol", email: "carol@example.com" }],
        cc: [],
        bcc: [],
        textBody: "Draft from assistant",
        htmlBody: null,
        identityId: "id_1",
      });
    });
    expect(composer.className).toContain("z-40");
    expect(sidecar.className).toContain("z-30");

    // Minimizing composer anchors the pill cleanly on narrow windows (`left-4`),
    // and restoring it raises the composer back to the front.
    fireEvent.pointerDown(sidecar);
    expect(sidecar.className).toContain("z-40");
    fireEvent.click(screen.getByRole("button", { name: /Minimize composer/i }));
    const minimized = screen.getByTestId("mail-composer");
    expect(minimized.getAttribute("data-minimized")).toBe("true");
    expect(minimized.className).toContain("left-4");
    expect(minimized.className).toContain("xl:right-[412px]");

    fireEvent.click(screen.getByRole("button", { name: /Restore composer/i }));
    expect(screen.getByTestId("mail-composer").className).toContain("z-40");
    expect(screen.getByTestId("mail-session-sidecar").className).toContain("z-30");
  });

  it("omits redundant All Mail, toggles smart filters, separates custom folders into Labels, and hosts search in MailSidebar", async () => {
    const billsLabel: Mailbox = {
      id: "mb_bills",
      accountId: "acc_1",
      name: "Bills",
      parentId: null,
      role: null,
      sortOrder: 10,
      totalEmails: 34,
      unreadEmails: 34,
      totalThreads: 34,
      unreadThreads: 34,
    };
    const strataLabel: Mailbox = {
      id: "mb_strata",
      accountId: "acc_1",
      name: "Strata",
      parentId: null,
      role: null,
      sortOrder: 11,
      totalEmails: 5,
      unreadEmails: 0,
      totalThreads: 5,
      unreadThreads: 0,
    };
    vi.mocked(mailListMailboxes).mockResolvedValue([
      INBOX,
      SENT,
      billsLabel,
      strataLabel,
    ]);

    render(
      <div className="flex">
        <MailSidebar />
        <MailWorkspace />
      </div>,
    );
    await flushMicrotasks();

    const sidebar = screen.getByTestId("mail-sidebar");

    // Search trigger lives in the sidebar, and `/` opens the search modal with tips.
    const searchTrigger = screen.getByTestId("mail-search-trigger");
    expect(sidebar.contains(searchTrigger)).toBe(true);
    fireEvent.keyDown(window, { key: "/" });
    const modal = screen.getByTestId("mail-search-modal");
    expect(modal).toBeTruthy();
    expect(within(modal).getByText("from:")).toBeTruthy();
    expect(screen.getByTestId("mail-search-trash-spam")).toBeTruthy();
    // Clicking a tip inserts its operator into the modal input.
    fireEvent.click(within(modal).getByText("from:"));
    expect(
      (screen.getByTestId("mail-search-input") as HTMLInputElement).value,
    ).toBe("from:");
    // Alt+T toggles Trash and Spam; Esc closes the modal.
    const trashToggle = screen.getByTestId("mail-search-trash-spam");
    expect(trashToggle.getAttribute("aria-pressed")).toBe("false");
    fireEvent.keyDown(modal, { key: "t", altKey: true });
    expect(trashToggle.getAttribute("aria-pressed")).toBe("true");
    fireEvent.keyDown(modal, { key: "Escape" });
    expect(screen.queryByTestId("mail-search-modal")).toBeNull();

    // Smart Views replaces Smart Inbox with standalone dynamic views + badges.
    const smartNav = within(sidebar).getByRole("navigation", {
      name: "Smart views",
    });
    expect(within(smartNav).queryByText("All Mail")).toBeNull();
    const remindersBtn = within(smartNav).getByTestId(
      "mail-smart-view-builtin:reminders",
    );
    expect(
      within(smartNav).getByTestId("mail-smart-view-count-builtin:reminders")
        .textContent,
    ).toBe("2");
    fireEvent.click(remindersBtn);
    await flushMicrotasks();
    expect(useMailSmartViews.getState().activeSmartViewId).toBe(
      "builtin:reminders",
    );

    // Selecting a Mailbox clears the active Smart View.
    const mailboxesNav = within(sidebar).getByRole("navigation", {
      name: "Mailboxes",
    });
    fireEvent.click(within(mailboxesNav).getByRole("button", { name: /Inbox/ }));
    await flushMicrotasks();
    expect(useMailSmartViews.getState().activeSmartViewId).toBeNull();

    // System mailboxes stay in Mailboxes (with Snoozed after Inbox), custom folders move to Labels.
    const labelsNav = within(sidebar).getByRole("navigation", {
      name: "Labels",
    });
    const mailboxButtons = within(mailboxesNav).getAllByRole("button");
    expect(mailboxButtons.map((b) => b.textContent)).toEqual([
      expect.stringContaining("Inbox"),
      expect.stringContaining("Snoozed"),
      expect.stringContaining("Sent"),
    ]);
    expect(within(mailboxesNav).queryByText("Bills")).toBeNull();
    expect(within(labelsNav).getByRole("button", { name: /Bills/ })).toBeTruthy();
    expect(within(labelsNav).getByRole("button", { name: /Strata/ })).toBeTruthy();

    // Sync button animates while syncing and turns red on sync error.
    const syncBtn = screen.getByTestId("mail-sync-button");
    expect(syncBtn.getAttribute("data-sync-state")).toBe("idle");
    act(() => {
      useMail.setState({
        accounts: [{ ...ACCOUNT_1, status: "syncing" }],
      });
    });
    expect(syncBtn.getAttribute("data-sync-state")).toBe("syncing");
    expect(syncBtn.querySelector("svg")?.getAttribute("class")).toContain(
      "animate-spin",
    );
    act(() => {
      useMail.setState({
        accounts: [
          { ...ACCOUNT_1, status: "error", lastError: "Connection timed out" },
        ],
      });
    });
    expect(syncBtn.getAttribute("data-sync-state")).toBe("error");
    expect(syncBtn.className).toContain("text-destructive");
    expect(syncBtn.getAttribute("title")).toContain("Connection timed out");
  });

});
