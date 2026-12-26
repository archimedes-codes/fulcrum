import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type {
  MailAccount,
  MailSnoozeEntry,
  MailThreadDetail,
  MailThreadSummary,
  Mailbox,
} from "@/lib/tauri";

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

import {
  mailListSnoozes,
  mailSnoozeThread,
  mailUnsnoozeThread,
} from "@/lib/tauri";
import { useMail } from "../../store/mail";
import { defaultMailSettings } from "../../store/mailOptimistic";
import { useMailSnooze } from "../../store/mailSnooze";
import { useMailUndo } from "../../store/mailUndo";
import { resetStores } from "../../test/resetStores";
import MailReadingPane from "./MailReadingPane";
import MailSidebar from "./MailSidebar";
import MailSnoozeMenu, { buildSnoozePresets } from "./MailSnoozeMenu";
import MailThreadList from "./MailThreadList";

const ACCOUNT: MailAccount = {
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
};

const INBOX: Mailbox = {
  id: "mb-inbox",
  accountId: "acc-1",
  name: "Inbox",
  parentId: null,
  role: "inbox",
  sortOrder: 0,
  totalEmails: 2,
  unreadEmails: 1,
  totalThreads: 2,
  unreadThreads: 1,
};

function makeThread(id: string, subject: string): MailThreadSummary {
  return {
    id,
    accountId: "acc-1",
    subject,
    snippet: "Snippet",
    participants: [{ name: "Bob", email: "bob@example.com" }],
    lastReceivedAt: Date.now() - 120_000,
    messageCount: 1,
    unreadCount: 0,
    isFlagged: false,
    hasAttachments: false,
    smartCategory: "people",
    mailboxIds: ["mb-inbox"],
    spaceLinks: [],
  };
}

function makeDetail(thread: MailThreadSummary): MailThreadDetail {
  return {
    summary: thread,
    messages: [
      {
        id: `m-${thread.id}`,
        accountId: thread.accountId,
        threadId: thread.id,
        mailboxIds: thread.mailboxIds,
        from: thread.participants,
        to: [{ name: "Me", email: "me@example.com" }],
        cc: [],
        bcc: [],
        replyTo: [],
        subject: thread.subject,
        receivedAt: thread.lastReceivedAt,
        sentAt: null,
        preview: thread.snippet,
        textBody: "Hello",
        htmlBodySanitized: null,
        hasRemoteImages: false,
        isSeen: true,
        isFlagged: false,
        isDraft: false,
        isJunk: false,
        smartCategory: "people",
        authResults: null,
        listUnsubscribe: null,
        messageId: `<m-${thread.id}@example.com>`,
        inReplyTo: [],
        references: [],
        attachments: [],
      },
    ],
  };
}

describe("Mail Snooze UI & Store", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    vi.mocked(mailListSnoozes).mockResolvedValue([]);
    vi.mocked(mailUnsnoozeThread).mockResolvedValue(undefined);
  });

  afterEach(() => {
    cleanup();
  });

  it("builds smart snooze presets for morning vs evening and weekday vs weekend", () => {
    // Wednesday 10:00 AM
    const wedMorning = new Date(2026, 3, 8, 10, 0, 0);
    const morningPresets = buildSnoozePresets(wedMorning);
    expect(morningPresets.map((p) => p.id)).toEqual([
      "later-today",
      "tomorrow",
      "tomorrow-evening",
      "this-weekend",
      "next-week",
    ]);

    // Wednesday 18:30 (after 17:00)
    const wedEvening = new Date(2026, 3, 8, 18, 30, 0);
    const eveningPresets = buildSnoozePresets(wedEvening);
    expect(eveningPresets[0]?.id).toBe("in-3-hours");

    // Saturday 10:00 AM (omits "this-weekend")
    const saturday = new Date(2026, 3, 11, 10, 0, 0);
    const satPresets = buildSnoozePresets(saturday);
    expect(satPresets.some((p) => p.id === "this-weekend")).toBe(false);
  });

  it("snoozes a thread, removes it from Inbox, and records a working Undo entry", async () => {
    const t1 = makeThread("t-1", "Follow up");
    const t2 = makeThread("t-2", "Other");
    const untilMs = Date.now() + 3_600_000;
    const entry: MailSnoozeEntry = {
      accountId: "acc-1",
      threadId: "t-1",
      untilMs,
      sinceMs: Date.now(),
      noReply: true,
      createdAt: Date.now(),
      thread: t1,
    };
    vi.mocked(mailSnoozeThread).mockResolvedValue(entry);

    useMail.setState({
      accounts: [ACCOUNT],
      activeAccountId: "acc-1",
      mailboxes: [INBOX],
      activeMailboxId: "mb-inbox",
      threads: [t1, t2],
      activeThreadId: "t-1",
      activeThread: makeDetail(t1),
      settings: defaultMailSettings(),
    });

    await useMailSnooze.getState().snoozeThread("acc-1", t1, untilMs, true);

    expect(mailSnoozeThread).toHaveBeenCalledWith("acc-1", "t-1", untilMs, true);
    expect(useMailSnooze.getState().snoozes).toHaveLength(1);
    expect(useMail.getState().threads.map((t) => t.id)).toEqual(["t-2"]);
    expect(useMail.getState().actionNotice?.message).toMatch(/^Snoozed until /);
    expect(useMailUndo.getState().pending).not.toBeNull();

    // Run undo -> unsnoozes the thread.
    await useMailUndo.getState().runUndo();
    expect(mailUnsnoozeThread).toHaveBeenCalledWith("acc-1", "t-1", true);
    expect(useMailSnooze.getState().snoozes).toHaveLength(0);
  });

  it("renders Snoozed sidebar row with badge and Snoozed thread list with Until pill & Unsnooze", async () => {
    const t1 = makeThread("t-1", "Snoozed thread");
    const entry: MailSnoozeEntry = {
      accountId: "acc-1",
      threadId: "t-1",
      untilMs: Date.now() + 7_200_000,
      sinceMs: Date.now(),
      noReply: false,
      createdAt: Date.now(),
      thread: t1,
    };
    vi.mocked(mailListSnoozes).mockResolvedValue([entry]);

    useMail.setState({
      accounts: [ACCOUNT],
      activeAccountId: "acc-1",
      mailboxes: [INBOX],
      activeMailboxId: "mb-inbox",
      threads: [],
      settings: defaultMailSettings(),
    });
    useMailSnooze.setState({ snoozes: [entry] });

    render(
      <>
        <MailSidebar />
        <MailThreadList />
      </>,
    );

    expect(screen.getByTestId("mail-sidebar-snoozed-count").textContent).toBe(
      "1",
    );

    fireEvent.click(screen.getByTestId("mail-sidebar-snoozed"));
    expect(useMailSnooze.getState().snoozedViewActive).toBe(true);
    expect(screen.getByTestId("mail-snooze-pill-t-1").textContent).toMatch(
      /^Until /,
    );

    await act(async () => {
      fireEvent.click(screen.getByTestId("mail-unsnooze-row-t-1"));
    });
    expect(mailUnsnoozeThread).toHaveBeenCalledWith("acc-1", "t-1", true);
  });

  it("opens MailSnoozeMenu on 'h' shortcut and passes noReply toggle state", () => {
    const t1 = makeThread("t-1", "Shortcut target");
    const onSelect = vi.fn();
    useMail.setState({
      accounts: [ACCOUNT],
      activeAccountId: "acc-1",
      mailboxes: [INBOX],
      activeMailboxId: "mb-inbox",
      threads: [t1],
      activeThreadId: "t-1",
      activeThread: makeDetail(t1),
      settings: defaultMailSettings(),
    });

    const { unmount } = render(<MailThreadList />);
    fireEvent.keyDown(window, { key: "h" });
    expect(screen.getByTestId("mail-snooze-menu")).toBeTruthy();
    unmount();

    // Verify MailSnoozeMenu noReply toggle + preset click directly.
    render(
      <MailSnoozeMenu
        open={true}
        onSelect={onSelect}
        anchor={<span />}
      />,
    );
    const toggle = screen.getByRole("switch", { name: "Only if no reply" });
    fireEvent.click(toggle);
    fireEvent.click(screen.getByTestId("mail-snooze-preset-tomorrow"));
    expect(onSelect).toHaveBeenCalledWith(expect.any(Number), true);
  });

  it("shows Snooze or Unsnooze button in MailReadingPane toolbar", () => {
    const t1 = makeThread("t-1", "Reading pane thread");
    useMail.setState({
      accounts: [ACCOUNT],
      activeAccountId: "acc-1",
      mailboxes: [INBOX],
      activeMailboxId: "mb-inbox",
      activeThreadId: "t-1",
      activeThread: makeDetail(t1),
      settings: defaultMailSettings(),
    });

    const { rerender } = render(<MailReadingPane />);
    expect(screen.getByTestId("mail-reading-snooze")).toBeTruthy();

    useMailSnooze.setState({
      snoozes: [
        {
          accountId: "acc-1",
          threadId: "t-1",
          untilMs: Date.now() + 3_600_000,
          sinceMs: Date.now(),
          noReply: false,
          createdAt: Date.now(),
          thread: t1,
        },
      ],
    });
    rerender(<MailReadingPane />);
    expect(screen.getByTestId("mail-reading-unsnooze")).toBeTruthy();
  });
});
