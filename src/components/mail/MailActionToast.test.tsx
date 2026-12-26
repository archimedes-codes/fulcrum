import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { MailThreadDetail, MailThreadSummary, Mailbox } from "@/lib/tauri";

vi.mock("@/lib/tauri", async () => {
  const actual =
    await vi.importActual<typeof import("@/lib/tauri")>("@/lib/tauri");
  return {
    ...actual,
    mailListAccounts: vi.fn().mockResolvedValue([]),
    mailListIdentities: vi.fn().mockResolvedValue([]),
    mailGetSettings: vi.fn(),
    mailListMailboxes: vi.fn().mockResolvedValue([]),
    mailListThreads: vi.fn().mockResolvedValue([]),
    mailGetThread: vi.fn().mockResolvedValue(null),
    mailSearch: vi.fn().mockResolvedValue([]),
    mailMutateMessages: vi.fn().mockResolvedValue(undefined),
    mailListOutbox: vi.fn().mockResolvedValue([]),
    mailListSnoozes: vi.fn().mockResolvedValue([]),
    mailSnoozeThread: vi.fn(),
    mailUnsnoozeThread: vi.fn().mockResolvedValue(undefined),
  };
});

import { mailMutateMessages } from "@/lib/tauri";
import { useMail } from "../../store/mail";
import {
  createActionNotice,
  defaultMailSettings,
  markThreadReadOnView,
} from "../../store/mailOptimistic";
import { useMailUndo } from "../../store/mailUndo";
import { resetStores } from "../../test/resetStores";
import MailActionToast from "./MailActionToast";
import MailSearchModal from "./MailSearchModal";
import MailThreadList from "./MailThreadList";

const INBOX: Mailbox = {
  id: "mb-inbox",
  accountId: "acc-1",
  name: "Inbox",
  parentId: null,
  role: "inbox",
  sortOrder: 0,
  totalEmails: 1,
  unreadEmails: 1,
  totalThreads: 1,
  unreadThreads: 1,
};

function makeThreadSummary(id = "t-1", unreadCount = 1): MailThreadSummary {
  return {
    id,
    accountId: "acc-1",
    subject: "Quarterly plan",
    snippet: "Let us review",
    participants: [{ name: "Alice", email: "alice@example.com" }],
    lastReceivedAt: Date.now() - 60_000,
    messageCount: 1,
    unreadCount,
    isFlagged: false,
    hasAttachments: false,
    smartCategory: "people",
    mailboxIds: ["mb-inbox"],
    spaceLinks: [],
  };
}

function makeThreadDetail(id = "t-1", isSeen = false): MailThreadDetail {
  const summary = makeThreadSummary(id, isSeen ? 0 : 1);
  return {
    summary,
    messages: [
      {
        id: `m-${id}`,
        accountId: "acc-1",
        threadId: id,
        mailboxIds: ["mb-inbox"],
        from: [{ name: "Alice", email: "alice@example.com" }],
        to: [{ name: "Me", email: "me@example.com" }],
        cc: [],
        bcc: [],
        replyTo: [],
        subject: summary.subject,
        receivedAt: summary.lastReceivedAt,
        sentAt: null,
        preview: summary.snippet,
        textBody: "Body",
        htmlBodySanitized: null,
        hasRemoteImages: false,
        isSeen,
        isFlagged: false,
        isDraft: false,
        isJunk: false,
        smartCategory: "people",
        authResults: null,
        listUnsubscribe: null,
        messageId: `<m-${id}@example.com>`,
        inReplyTo: [],
        references: [],
        attachments: [],
      },
    ],
  };
}

describe("MailActionToast & Undo + 3-way Mark-as-Read", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.clearAllMocks();
    resetStores();
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("auto-dismisses after 6s, pauses on hover, and applies 4s grace on leave", () => {
    const notice = createActionNotice("Archived conversation");
    useMail.setState({ actionNotice: notice });

    render(<MailActionToast />);
    expect(screen.getByTestId("mail-action-toast")).toBeTruthy();

    act(() => {
      vi.advanceTimersByTime(5900);
    });
    expect(screen.getByTestId("mail-action-toast")).toBeTruthy();

    // Hover pauses the timer.
    fireEvent.mouseEnter(screen.getByTestId("mail-action-toast"));
    act(() => {
      vi.advanceTimersByTime(10_000);
    });
    expect(screen.getByTestId("mail-action-toast")).toBeTruthy();

    // Leave starts 4s grace period.
    fireEvent.mouseLeave(screen.getByTestId("mail-action-toast"));
    act(() => {
      vi.advanceTimersByTime(3900);
    });
    expect(screen.getByTestId("mail-action-toast")).toBeTruthy();

    act(() => {
      vi.advanceTimersByTime(200);
    });
    expect(screen.queryByTestId("mail-action-toast")).toBeNull();
  });

  it("renders Undo button and invokes pending undo action on click", async () => {
    const run = vi.fn().mockResolvedValue(undefined);
    const notice = createActionNotice("Archived conversation");
    useMail.setState({ actionNotice: notice });
    useMailUndo.getState().setPending({
      noticeId: notice.id,
      label: notice.message,
      run,
    });

    render(<MailActionToast />);
    const undoBtn = screen.getByTestId("mail-action-toast-undo");
    await act(async () => {
      fireEvent.click(undoBtn);
    });

    expect(run).toHaveBeenCalledTimes(1);
    expect(useMailUndo.getState().pending).toBeNull();
    expect(useMail.getState().actionNotice).toBeNull();
  });

  it("triggers undo via z and Meta+z in MailThreadList, yielding to editable inputs", async () => {
    const run = vi.fn().mockResolvedValue(undefined);
    const notice = createActionNotice("Moved to Trash");
    useMail.setState({
      accounts: [
        {
          id: "acc-1",
          provider: "fastmailJmap",
          authKind: "oauth",
          email: "me@example.com",
          displayName: "Me",
          jmapAccountId: "j-1",
          status: "idle",
          lastError: null,
          lastSyncedAt: null,
          credentialBackend: "keyring",
        },
      ],
      activeAccountId: "acc-1",
      actionNotice: notice,
    });
    useMailUndo.getState().setPending({
      noticeId: notice.id,
      label: notice.message,
      run,
    });

    render(
      <>
        <MailSearchModal />
        <MailThreadList />
      </>,
    );

    // Open search modal via `/` — focused search input should NOT trigger undo.
    fireEvent.keyDown(window, { key: "/" });
    const searchInput = screen.getByTestId("mail-search-input");
    fireEvent.keyDown(searchInput, { key: "z" });
    expect(run).not.toHaveBeenCalled();

    // Close modal so window keydown z triggers undo.
    fireEvent.keyDown(screen.getByTestId("mail-search-modal"), { key: "Escape" });

    // Window keydown z triggers undo.
    await act(async () => {
      fireEvent.keyDown(window, { key: "z" });
    });
    expect(run).toHaveBeenCalledTimes(1);

    // Re-arm and test Meta+Z.
    const run2 = vi.fn().mockResolvedValue(undefined);
    useMailUndo.getState().setPending({
      noticeId: notice.id + 1,
      label: "Archived conversation",
      run: run2,
    });
    await act(async () => {
      fireEvent.keyDown(window, { key: "z", metaKey: true });
    });
    expect(run2).toHaveBeenCalledTimes(1);
  });

  it("supports 3-way markReadMode: immediately, after2s (cancellable), and manually", () => {
    const detail = makeThreadDetail("t-1", false);

    // 1. manually: never marks read.
    useMail.setState({
      activeAccountId: "acc-1",
      activeMailboxId: "mb-inbox",
      activeThreadId: "t-1",
      mailboxes: [INBOX],
      threads: [detail.summary],
      settings: { ...defaultMailSettings(), markReadMode: "manually" },
    });
    markThreadReadOnView(
      useMail.getState,
      useMail.setState,
      "acc-1",
      "t-1",
      detail,
    );
    vi.advanceTimersByTime(5000);
    expect(mailMutateMessages).not.toHaveBeenCalled();
    expect(useMail.getState().activeThread?.summary.unreadCount).toBe(1);

    // 2. after2s: stays unread initially, marks read at 2000ms.
    useMail.setState({
      settings: { ...defaultMailSettings(), markReadMode: "after2s" },
    });
    markThreadReadOnView(
      useMail.getState,
      useMail.setState,
      "acc-1",
      "t-1",
      detail,
    );
    expect(mailMutateMessages).not.toHaveBeenCalled();
    expect(useMail.getState().activeThread?.summary.unreadCount).toBe(1);

    act(() => {
      vi.advanceTimersByTime(1900);
    });
    expect(mailMutateMessages).not.toHaveBeenCalled();

    act(() => {
      vi.advanceTimersByTime(150);
    });
    expect(mailMutateMessages).toHaveBeenCalledWith("acc-1", ["m-t-1"], {
      kind: "markSeen",
      seen: true,
    });
    expect(useMail.getState().activeThread?.summary.unreadCount).toBe(0);

    // 3. after2s cancelled when switching thread before 2000ms.
    vi.mocked(mailMutateMessages).mockClear();
    const detail2 = makeThreadDetail("t-2", false);
    useMail.setState({
      activeThreadId: "t-2",
      threads: [detail2.summary],
    });
    markThreadReadOnView(
      useMail.getState,
      useMail.setState,
      "acc-1",
      "t-2",
      detail2,
    );
    useMail.setState({ activeThreadId: "t-other" });
    act(() => {
      vi.advanceTimersByTime(3000);
    });
    expect(mailMutateMessages).not.toHaveBeenCalled();
  });

  it("does not fire inverse mutation when Undo is clicked while forward mutation fails", async () => {
    const detail = makeThreadDetail("t-fail", false);
    useMail.setState({
      activeAccountId: "acc-1",
      activeMailboxId: "mb-inbox",
      activeThreadId: "t-fail",
      activeThread: detail,
      mailboxes: [INBOX],
      threads: [detail.summary],
    });

    let rejectForward!: (err: Error) => void;
    vi.mocked(mailMutateMessages).mockImplementationOnce(
      () =>
        new Promise<void>((_resolve, reject) => {
          rejectForward = reject;
        }),
    );

    const forwardPromise = useMail
      .getState()
      .mutateThread(detail.summary, { kind: "archive" });

    // Trigger Undo while the forward archive mutation is still in flight.
    const undoPromise = useMailUndo.getState().runUndo();

    // Flush microtasks so resolveEmailIds completes and mailMutateMessages is invoked.
    await Promise.resolve();
    await Promise.resolve();

    rejectForward(new Error("offline"));
    await Promise.all([forwardPromise, undoPromise]);

    // Only the failed forward archive call was made; no inverse restoreToInbox was sent.
    expect(mailMutateMessages).toHaveBeenCalledTimes(1);
    expect(mailMutateMessages).toHaveBeenCalledWith("acc-1", ["m-t-fail"], {
      kind: "archive",
    });
  });
});
