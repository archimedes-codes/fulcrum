import { beforeEach, describe, expect, it, vi } from "vitest";
import type {
  MailMessage,
  MailThreadDetail,
  MailThreadSummary,
  Mailbox,
} from "../lib/tauri";

vi.mock("@/lib/tauri", async () => {
  const actual =
    await vi.importActual<typeof import("@/lib/tauri")>("@/lib/tauri");
  return {
    ...actual,
    mailListThreads: vi.fn(),
    mailGetThread: vi.fn(),
    mailListMailboxes: vi.fn(),
    mailMutateMessages: vi.fn(),
  };
});

import {
  mailGetThread,
  mailListMailboxes,
  mailListThreads,
  mailMutateMessages,
} from "../lib/tauri";
import { resetStores } from "../test/resetStores";
import { useMail } from "./mail";
import {
  applyOptimisticMutation,
  defaultMailSettings,
  normalizeDomain,
  senderDomainOf,
} from "./mailOptimistic";
import { updateSearchSummary } from "./mailSearchSummary";

const INBOX: Mailbox = {
  id: "mb_inbox",
  accountId: "acc_1",
  name: "Inbox",
  parentId: null,
  role: "inbox",
  sortOrder: 0,
  totalEmails: 2,
  unreadEmails: 1,
  totalThreads: 2,
  unreadThreads: 1,
};

const ARCHIVE: Mailbox = {
  id: "mb_archive",
  accountId: "acc_1",
  name: "Archive",
  parentId: null,
  role: "archive",
  sortOrder: 1,
  totalEmails: 0,
  unreadEmails: 0,
  totalThreads: 0,
  unreadThreads: 0,
};

function thread(
  id: string,
  overrides: Partial<MailThreadSummary> = {},
): MailThreadSummary {
  return {
    id,
    accountId: "acc_1",
    subject: `Subject ${id}`,
    snippet: "Snippet",
    participants: [{ name: "Alice", email: "alice@example.com" }],
    lastReceivedAt: 1_700_000_000_000,
    messageCount: 1,
    unreadCount: 1,
    isFlagged: false,
    hasAttachments: false,
    smartCategory: "people",
    mailboxIds: ["mb_inbox"],
    spaceLinks: [],
    ...overrides,
  };
}

const JUNK: Mailbox = {
  id: "mb_junk",
  accountId: "acc_1",
  name: "Junk",
  parentId: null,
  role: "junk",
  sortOrder: 2,
  totalEmails: 0,
  unreadEmails: 0,
  totalThreads: 0,
  unreadThreads: 0,
};

describe("mailOptimistic", () => {
  it("extracts and normalizes sender domains", () => {
    expect(senderDomainOf("NoReply@GitHub.COM")).toBe("github.com");
    expect(senderDomainOf("invalid")).toBeNull();
    expect(normalizeDomain(" @Example.ORG ")).toBe("example.org");
  });

  it("removes archived thread immediately from Inbox, decrements unread count, and advances selection", () => {
    const t1 = thread("t1", { unreadCount: 1 });
    const t2 = thread("t2", { unreadCount: 0 });
    const detail1: MailThreadDetail = { summary: t1, messages: [] };

    const patch = applyOptimisticMutation(
      {
        threads: [t1, t2],
        searchResults: null,
        mailboxes: [INBOX, ARCHIVE],
        activeMailboxId: "mb_inbox",
        activeThreadId: "t1",
        activeThread: detail1,
      },
      "t1",
      { kind: "archive" },
    );

    expect(patch.threads.map((t) => t.id)).toEqual(["t2"]);
    expect(patch.activeThreadId).toBe("t2");
    expect(patch.activeThread).toBeNull();
    expect(patch.mailboxes[0]!.unreadThreads).toBe(0);
    expect(patch.noticeMessage).toBe("Archived conversation");
  });

  it("keeps archived thread visible when already viewing the Archive mailbox", () => {
    const t1 = thread("t1", { mailboxIds: ["mb_archive"], unreadCount: 0 });
    const patch = applyOptimisticMutation(
      {
        threads: [t1],
        searchResults: null,
        mailboxes: [INBOX, ARCHIVE],
        activeMailboxId: "mb_archive",
        activeThreadId: "t1",
        activeThread: { summary: t1, messages: [] },
      },
      "t1",
      { kind: "archive" },
    );

    expect(patch.threads.map((t) => t.id)).toEqual(["t1"]);
    expect(patch.activeThreadId).toBe("t1");
  });

  it("updates starred and read state optimistically in place", () => {
    const t1 = thread("t1", { unreadCount: 1, isFlagged: false });

    const starred = applyOptimisticMutation(
      {
        threads: [t1],
        searchResults: null,
        mailboxes: [INBOX],
        activeMailboxId: "mb_inbox",
        activeThreadId: "t1",
        activeThread: { summary: t1, messages: [] },
      },
      "t1",
      { kind: "setFlagged", flagged: true },
    );
    expect(starred.threads[0]!.isFlagged).toBe(true);
    expect(starred.noticeMessage).toBe("Starred");

    const read = applyOptimisticMutation(
      {
        threads: [t1],
        searchResults: null,
        mailboxes: [INBOX],
        activeMailboxId: "mb_inbox",
        activeThreadId: "t1",
        activeThread: { summary: t1, messages: [] },
      },
      "t1",
      { kind: "markSeen", seen: true },
    );
    expect(read.threads[0]!.unreadCount).toBe(0);
    expect(read.mailboxes[0]!.unreadThreads).toBe(0);
    expect(read.noticeMessage).toBe("Marked as read");
  });

  it("updates search-result membership after restore without changing the message-level patch", () => {
    const trash: Mailbox = {
      ...ARCHIVE,
      id: "mb_trash",
      name: "Trash",
      role: "trash",
    };
    const sent: Mailbox = {
      ...INBOX,
      id: "mb_sent",
      name: "Sent",
      role: "sent",
    };
    const result = thread("t1", {
      mailboxIds: ["mb_archive", "mb_trash", "mb_sent"],
      unreadCount: 0,
    });
    const active = {
      summary: result,
      messages: [
        makeMessage({
          id: "m_t1",
          threadId: "t1",
          mailboxIds: ["mb_archive", "mb_trash"],
        }),
      ],
    };

    const patch = applyOptimisticMutation(
      {
        threads: [],
        searchResults: [result],
        mailboxes: [INBOX, ARCHIVE, trash, sent],
        activeMailboxId: "mb_inbox",
        activeThreadId: "t1",
        activeThread: active,
      },
      "t1",
      { kind: "restoreToInbox" },
    );

    expect(patch.searchResults?.[0]?.mailboxIds).toEqual([
      "mb_sent",
      "mb_inbox",
    ]);
    expect(patch.activeThread?.summary.mailboxIds).toEqual([
      "mb_sent",
      "mb_inbox",
    ]);
    // This fix is intentionally summary-only; the existing message mapper and
    // Undo behavior are unchanged.
    expect(patch.activeThread?.messages[0]?.mailboxIds).toEqual([
      "mb_archive",
      "mb_trash",
    ]);
  });

  it("preserves other memberships when archiving or trashing a mixed-folder result", () => {
    const trash: Mailbox = {
      ...ARCHIVE,
      id: "mb_trash",
      name: "Trash",
      role: "trash",
    };
    const custom: Mailbox = {
      ...INBOX,
      id: "mb_custom",
      name: "Receipts",
      role: null,
    };
    const result = thread("t1", {
      mailboxIds: ["mb_inbox", "mb_custom"],
      unreadCount: 0,
    });
    const mailboxes = [INBOX, ARCHIVE, trash, custom];

    const archived = applyOptimisticMutation(
      {
        threads: [],
        searchResults: [result],
        mailboxes,
        activeMailboxId: "mb_archive",
        activeThreadId: null,
        activeThread: null,
      },
      "t1",
      { kind: "archive" },
    );
    expect(archived.searchResults?.[0]?.mailboxIds).toEqual([
      "mb_custom",
      "mb_archive",
    ]);

    const trashed = applyOptimisticMutation(
      {
        threads: [],
        searchResults: [result],
        mailboxes,
        activeMailboxId: "mb_trash",
        activeThreadId: null,
        activeThread: null,
      },
      "t1",
      { kind: "trash" },
    );
    expect(trashed.searchResults?.[0]?.mailboxIds).toEqual([
      "mb_custom",
      "mb_trash",
    ]);
  });

  it("updates search-result membership after Not junk and preserves other folders", () => {
    const custom: Mailbox = {
      ...INBOX,
      id: "mb_custom",
      name: "Receipts",
      role: null,
    };
    const result = thread("t1", {
      mailboxIds: ["mb_junk", "mb_custom"],
      unreadCount: 0,
    });

    const patch = applyOptimisticMutation(
      {
        threads: [],
        searchResults: [result],
        mailboxes: [INBOX, ARCHIVE, JUNK, custom],
        activeMailboxId: "mb_inbox",
        activeThreadId: null,
        activeThread: null,
      },
      "t1",
      { kind: "junk", junk: false },
    );

    expect(patch.searchResults?.[0]?.mailboxIds).toEqual([
      "mb_custom",
      "mb_inbox",
    ]);
  });

  it("does not use another account's mailbox IDs for summary membership", () => {
    const foreignArchive = { ...ARCHIVE, accountId: "acc_2" };
    const foreignInbox = { ...INBOX, accountId: "acc_2" };
    const result = thread("t1", {
      mailboxIds: ["mb_archive", "mb_custom"],
      unreadCount: 0,
    });

    const patch = applyOptimisticMutation(
      {
        threads: [],
        searchResults: [result],
        mailboxes: [foreignArchive, foreignInbox],
        activeMailboxId: null,
        activeThreadId: null,
        activeThread: null,
      },
      "t1",
      { kind: "restoreToInbox" },
    );

    expect(patch.searchResults?.[0]?.mailboxIds).toEqual([
      "mb_archive",
      "mb_custom",
    ]);
  });

  it("leaves membership unchanged when no same-account mailbox metadata is available", () => {
    const result = thread("t1", {
      mailboxIds: ["mb_custom", "mb_archive"],
      unreadCount: 0,
    });

    const updated = updateSearchSummary(result, { kind: "trash" }, []);

    expect(updated.mailboxIds).toEqual(["mb_custom", "mb_archive"]);
  });

  it("reports junk optimistically: the notice names the action and the active thread's messages flip in place", () => {
    const t1 = thread("t1", { unreadCount: 0, mailboxIds: ["mb_junk"] });

    // Active role is Junk, so junking does NOT remove the row (mirrors how
    // archiving from the Archive keeps it); the row stays and the message
    // mapper is what flips the flag.
    const junked = applyOptimisticMutation(
      {
        threads: [t1],
        searchResults: null,
        mailboxes: [JUNK],
        activeMailboxId: "mb_junk",
        activeThreadId: "t1",
        activeThread: {
          summary: t1,
          messages: [makeMessage({ id: "m1", threadId: "t1", isJunk: false })],
        },
      },
      "t1",
      { kind: "junk", junk: true },
    );

    // `describeMutationAction` has no test that calls it by name; every notice
    // case asserts it indirectly, and this one continues that pattern.
    expect(junked.noticeMessage).toBe("Reported as junk");
    // The SILENT hole: the message mapper is not an exhaustive switch, so a new
    // union member compiles cleanly against it. This assertion is the only thing
    // that catches a missing `junk` branch — without it the reading pane's
    // button label never flips and nothing reddens.
    expect(junked.activeThread!.messages[0]!.isJunk).toBe(true);

    // Un-junking while the active role is Junk is now the REMOVAL direction
    // (the destination is INBOX, not this view) — asserted in the polarity
    // case below; only the "stays" half remains here.
  });

  it("removes junk rows when the mutation removes the row's membership in the current mailbox", () => {
    // Membership table for `removesFromCurrentView`'s junk arm: junking removes
    // only INBOX membership, un-junking removes only Junk membership, so the row
    // leaves the view exactly when the current mailbox is the SOURCE and the
    // thread no longer holds that membership.
    const junkedFromInbox = applyOptimisticMutation(
      {
        // Default `mailboxIds: ["mb_inbox"]`: the thread's INBOX membership is
        // exactly what the junk wire patch removes, so the row must go.
        threads: [thread("t1", { unreadCount: 1 })],
        searchResults: null,
        mailboxes: [INBOX, JUNK],
        activeMailboxId: "mb_inbox",
        activeThreadId: "t1",
        activeThread: detail("t1"),
      },
      "t1",
      { kind: "junk", junk: true },
    );
    expect(junkedFromInbox.threads).toEqual([]);
    expect(junkedFromInbox.activeThread).toBeNull();
    expect(junkedFromInbox.removedActive).toBe(true);
    expect(junkedFromInbox.noticeMessage).toBe("Reported as junk");

    const junkedInJunk = applyOptimisticMutation(
      {
        threads: [thread("t1", { mailboxIds: ["mb_junk"], unreadCount: 0 })],
        searchResults: null,
        mailboxes: [INBOX, JUNK],
        activeMailboxId: "mb_junk",
        activeThreadId: "t1",
        activeThread: {
          summary: thread("t1", { mailboxIds: ["mb_junk"], unreadCount: 0 }),
          messages: [makeMessage({ id: "m1", threadId: "t1", isJunk: false })],
        },
      },
      "t1",
      { kind: "junk", junk: true },
    );
    expect(junkedInJunk.threads).toHaveLength(1);
    expect(junkedInJunk.activeThread!.messages[0]!.isJunk).toBe(true);

    const unjunkedFromJunk = applyOptimisticMutation(
      {
        threads: [
          thread("t1", { mailboxIds: ["mb_junk"], unreadCount: 1 }),
          thread("t2", { mailboxIds: ["mb_junk"], unreadCount: 0 }),
        ],
        searchResults: null,
        // Non-zero unread counts so the badge-decrement assertion cannot pass
        // vacuously at 0.
        mailboxes: [INBOX, { ...JUNK, totalThreads: 2, unreadThreads: 2 }],
        activeMailboxId: "mb_junk",
        activeThreadId: "t1",
        activeThread: {
          summary: thread("t1", { mailboxIds: ["mb_junk"], unreadCount: 1 }),
          messages: [makeMessage({ id: "m1", threadId: "t1", isJunk: true })],
        },
      },
      "t1",
      { kind: "junk", junk: false },
    );
    expect(unjunkedFromJunk.threads.map((t) => t.id)).toEqual(["t2"]);
    expect(unjunkedFromJunk.activeThreadId).toBe("t2");
    expect(unjunkedFromJunk.activeThread).toBeNull();
    expect(unjunkedFromJunk.removedActive).toBe(true);
    // The Junk badge drops: unread decrement fires on the removal path.
    expect(
      unjunkedFromJunk.mailboxes.find((mb) => mb.id === "mb_junk")!.unreadThreads,
    ).toBe(1);
    expect(unjunkedFromJunk.noticeMessage).toBe("Reported as not junk");

    const unjunkedInInbox = applyOptimisticMutation(
      {
        threads: [thread("t1", { unreadCount: 0 })],
        searchResults: null,
        mailboxes: [INBOX, JUNK],
        activeMailboxId: "mb_inbox",
        activeThreadId: "t1",
        activeThread: {
          summary: thread("t1", { unreadCount: 0 }),
          messages: [makeMessage({ id: "m1", threadId: "t1", isJunk: true })],
        },
      },
      "t1",
      { kind: "junk", junk: false },
    );
    expect(unjunkedInInbox.threads).toHaveLength(1);
    expect(unjunkedInInbox.activeThread!.messages[0]!.isJunk).toBe(false);
  });

  it("keys removal off the membership the source role holds, in BOTH directions", () => {
    // The membership clause in `removesFromCurrentView` is the one thing this
    // suite could not otherwise prove: the two cases above all short-circuit on
    // `activeRole !== sourceRole`, so their threads never reach the
    // `summary.mailboxIds.some(...)` line. Replacing that line with an
    // unconditional `true` kept the whole file green, which is exactly the
    // "a pin that passes on the broken thing" shape.
    //
    // Junking from the INBOX view: the thread DOES hold INBOX, so the wire patch
    // really does remove it from this list and the row must leave.
    const holdsInbox = thread("t1", { mailboxIds: ["mb_inbox"], unreadCount: 0 });
    const removed = applyOptimisticMutation(
      {
        threads: [holdsInbox],
        searchResults: null,
        mailboxes: [INBOX, ARCHIVE, JUNK],
        activeMailboxId: "mb_inbox",
        activeThreadId: "t1",
        activeThread: {
          summary: holdsInbox,
          messages: [makeMessage({ id: "m1", threadId: "t1", isJunk: false })],
        },
      },
      "t1",
      { kind: "junk", junk: true },
    );
    expect(removed.removedActive).toBe(true);

    // Junking from the INBOX view, but the thread has ALREADY lost its INBOX
    // membership (it was archived server-side). Nothing is removed from this
    // list, so the row stays and the refresh reconciles.
    const lacksInbox = thread("t1", { mailboxIds: ["mb_archive"], unreadCount: 0 });
    const kept = applyOptimisticMutation(
      {
        threads: [lacksInbox],
        searchResults: null,
        mailboxes: [INBOX, ARCHIVE, JUNK],
        activeMailboxId: "mb_inbox",
        activeThreadId: "t1",
        activeThread: {
          summary: lacksInbox,
          messages: [makeMessage({ id: "m1", threadId: "t1", isJunk: false })],
        },
      },
      "t1",
      { kind: "junk", junk: true },
    );
    expect(kept.removedActive).toBe(false);
    expect(kept.threads.map((t) => t.id)).toEqual(["t1"]);
  });

  it("keeps a conversation visible when junking leaves its membership in the current mailbox intact", () => {
    // The P2 finding: junking removes only INBOX membership, so a conversation
    // that also holds an Archive membership still belongs in the Archive list.
    // The old destination-based test dropped it and selected a neighbour;
    // removal must key off the membership actually removed.
    const t1 = thread("t1", { mailboxIds: ["mb_archive", "mb_junk"], unreadCount: 0 });
    const patch = applyOptimisticMutation(
      {
        threads: [t1],
        searchResults: null,
        mailboxes: [INBOX, ARCHIVE, JUNK],
        activeMailboxId: "mb_archive",
        activeThreadId: "t1",
        activeThread: {
          summary: t1,
          messages: [
            makeMessage({ id: "m1", threadId: "t1", isJunk: false }),
            makeMessage({ id: "m2", threadId: "t1", isJunk: true }),
          ],
        },
      },
      "t1",
      { kind: "junk", junk: true },
    );
    // The row stays (not a removal), so the selection is untouched and no
    // neighbour can be marked read on its behalf.
    expect(patch.threads.map((t) => t.id)).toEqual(["t1"]);
    expect(patch.activeThreadId).toBe("t1");
    expect(patch.activeThread).not.toBeNull();
    expect(patch.removedActive).toBe(false);
    expect(patch.noticeMessage).toBe("Reported as junk");
  });

  it("keeps a conversation visible when un-junking removes only its Junk membership", () => {
    // Mirror image: un-junking removes only the Junk membership, so a thread
    // that also holds an Archive membership still belongs in the Archive list.
    const t1 = thread("t1", { mailboxIds: ["mb_archive"], unreadCount: 0 });
    const patch = applyOptimisticMutation(
      {
        threads: [t1],
        searchResults: null,
        mailboxes: [INBOX, ARCHIVE, JUNK],
        activeMailboxId: "mb_archive",
        activeThreadId: "t1",
        activeThread: {
          summary: t1,
          messages: [makeMessage({ id: "m1", threadId: "t1", isJunk: true })],
        },
      },
      "t1",
      { kind: "junk", junk: false },
    );
    expect(patch.threads.map((t) => t.id)).toEqual(["t1"]);
    expect(patch.activeThreadId).toBe("t1");
    expect(patch.removedActive).toBe(false);
    expect(patch.activeThread!.messages[0]!.isJunk).toBe(false);
    expect(patch.noticeMessage).toBe("Reported as not junk");
  });
});

/**
 * A promise plus a handle to settle it from the test, so a case can hold an IPC
 * call open while it moves the selection underneath it — the shape of the
 * rollback bug pinned below. The `let resolve: ((v: T) => void) | null` form does
 * not compile under `tsc` (an assignment inside the executor contributes nothing
 * to narrowing); a mutable handle object sidesteps that entirely.
 */
function deferred<T>() {
  const handle = { resolve: (_value: T): void => {}, reject: (_e: unknown): void => {} };
  const promise = new Promise<T>((resolve, reject) => {
    handle.resolve = resolve;
    handle.reject = reject;
  });
  return { promise, handle };
}

/** Let every queued microtask run, so an in-flight mutation resumes past its await. */
async function flush(): Promise<void> {
  for (let i = 0; i < 12; i += 1) await Promise.resolve();
}

function makeMessage(over: Partial<MailMessage> = {}): MailMessage {
  return {
    id: "m1",
    accountId: "acc_1",
    threadId: "t1",
    mailboxIds: ["mb_inbox"],
    from: [{ name: "Carol", email: "carol@example.com" }],
    to: [{ name: "Alice", email: "alice@fastmail.com" }],
    cc: [],
    bcc: [],
    replyTo: [],
    subject: "Subject",
    receivedAt: 1_700_000_000_000,
    sentAt: 1_700_000_000_000,
    preview: "Snippet",
    textBody: "Snippet",
    htmlBodySanitized: null,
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
    ...over,
  };
}

function detail(id: string, messageOver: Partial<MailMessage> = {}): MailThreadDetail {
  const summary = thread(id);
  return { summary, messages: [makeMessage({ id: `m_${id}`, threadId: id, ...messageOver })] };
}

/**
 * `executeOptimisticMutation` is the shared engine behind `mutateSelected` and
 * `mutateThread`, and it had NO test of its own — every case here drives it
 * through the real store, because the defect lives in the interaction between the
 * snapshot it takes and what the user does while the IPC call is open.
 */
describe("executeOptimisticMutation rollback", () => {
  const T1 = thread("t1", { unreadCount: 1 });
  const T2 = thread("t2", { unreadCount: 1 });
  const T9 = thread("t9", { unreadCount: 1 });

  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    vi.mocked(mailListThreads).mockResolvedValue([T1, T2, T9]);
    vi.mocked(mailListMailboxes).mockResolvedValue([INBOX]);
    // Keyed by id, so `selectThread("t9")` and the replacement-thread fetch each
    // get a detail whose own summary names the thread it stands for.
    vi.mocked(mailGetThread).mockImplementation(async (_accountId, threadId) =>
      detail(threadId),
    );
    vi.mocked(mailMutateMessages).mockResolvedValue(undefined);
    useMail.setState({
      accounts: [
        {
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
        },
      ],
      activeAccountId: "acc_1",
      activeMailboxId: "mb_inbox",
      mailboxes: [INBOX],
      threads: [T1, T2, T9],
      threadOffset: 3,
      settings: defaultMailSettings(),
      activeThreadId: "t1",
      activeThread: detail("t1"),
    });
  });

  it("does not yank the reader back to the old selection when a late failure rolls back", async () => {
    // THE BUG. The `catch` restored the whole snapshot, `activeThreadId` and
    // `activeThread` included. `selectThread` changes the selection WITHOUT
    // bumping `listVersion`, so `listIsCurrent` still answered "current" after the
    // user navigated, and a mutation that failed ten seconds late silently dragged
    // the reader back onto the thread they had already left — undoing a click the
    // user had already acted on. The list half must still roll back; the SELECTION
    // half must not.
    const gate = deferred<void>();
    vi.mocked(mailMutateMessages).mockImplementation(async () => {
      await gate.promise;
      throw new Error("provider offline");
    });

    const inflight = useMail.getState().mutateThread(T1, { kind: "archive" });
    await flush();
    // The optimistic patch has landed: t1 is gone and selection advanced to t2.
    expect(useMail.getState().activeThreadId).toBe("t2");

    // The user navigates elsewhere while the call is still open.
    await useMail.getState().selectThread("t9");
    expect(useMail.getState().activeThreadId).toBe("t9");

    gate.handle.resolve(undefined);
    await inflight;

    expect(useMail.getState().activeThreadId).toBe("t9");
    expect(useMail.getState().activeThread?.summary.id).toBe("t9");
    // The failure is still surfaced, and the list half still rolls back.
    expect(useMail.getState().error).toContain("provider offline");
    expect(useMail.getState().threads.map((t) => t.id)).toContain("t1");
    expect(useMail.getState().actionNotice).toBeNull();
  });

  it("still rolls the list half back when the user never moved", async () => {
    vi.mocked(mailMutateMessages).mockRejectedValue(new Error("provider offline"));

    await useMail.getState().mutateThread(T1, { kind: "setFlagged", flagged: true });

    expect(useMail.getState().threads.find((t) => t.id === "t1")?.isFlagged).toBe(
      false,
    );
    expect(useMail.getState().activeThreadId).toBe("t1");
    expect(useMail.getState().error).toContain("provider offline");
    expect(useMail.getState().actionNotice).toBeNull();
  });

  it("marks the replacement conversation read when markReadOnView is on", async () => {
    // Archiving the open thread displays its NEIGHBOUR, and the reading pane shows
    // it — so it is "viewed" exactly as much as one reached through `selectThread`.
    // `markReadOnView` lived only in `selectThread`, so this path showed an unread
    // conversation and left it unread (bold in the list, badge never clearing).
    vi.mocked(mailGetThread).mockResolvedValue(detail("t2"));

    await useMail.getState().mutateThread(T1, { kind: "archive" });

    expect(mailGetThread).toHaveBeenCalledWith("acc_1", "t2");
    expect(mailMutateMessages).toHaveBeenCalledWith("acc_1", ["m_t2"], {
      kind: "markSeen",
      seen: true,
    });
    expect(useMail.getState().activeThread?.summary.unreadCount).toBe(0);
    expect(useMail.getState().activeThread?.messages[0]?.isSeen).toBe(true);
    expect(useMail.getState().error).toBeNull();
  });

  it("leaves the replacement conversation unread when markReadOnView is off", async () => {
    useMail.setState({
      settings: { ...defaultMailSettings(), markReadOnView: false },
    });
    vi.mocked(mailGetThread).mockResolvedValue(detail("t2"));

    await useMail.getState().mutateThread(T1, { kind: "archive" });

    expect(mailGetThread).toHaveBeenCalledWith("acc_1", "t2");
    // The archive itself still goes to the provider; only the mark-read is skipped.
    expect(mailMutateMessages).toHaveBeenCalledWith("acc_1", ["m_t1"], {
      kind: "archive",
    });
    expect(mailMutateMessages).not.toHaveBeenCalledWith("acc_1", ["m_t2"], {
      kind: "markSeen",
      seen: true,
    });
    expect(useMail.getState().activeThread).toEqual(detail("t2"));
  });

  it("keeps the active thread unread when marking it unread with markReadOnView on", async () => {
    const readT1 = thread("t1", { unreadCount: 0 });
    const readDetail1: MailThreadDetail = {
      summary: readT1,
      messages: [makeMessage({ id: "m_t1", threadId: "t1", isSeen: true })],
    };
    const unreadDetail1: MailThreadDetail = {
      summary: thread("t1", { unreadCount: 1 }),
      messages: [makeMessage({ id: "m_t1", threadId: "t1", isSeen: false })],
    };
    useMail.setState({
      threads: [readT1, T2, T9],
      activeThreadId: "t1",
      activeThread: readDetail1,
      settings: { ...defaultMailSettings(), markReadOnView: true },
    });
    vi.mocked(mailListThreads).mockResolvedValue([T1, T2, T9]);
    vi.mocked(mailGetThread).mockResolvedValue(unreadDetail1);

    await useMail.getState().mutateSelected(["m_t1"], {
      kind: "markSeen",
      seen: false,
    });

    expect(mailMutateMessages).toHaveBeenCalledTimes(1);
    expect(mailMutateMessages).toHaveBeenCalledWith("acc_1", ["m_t1"], {
      kind: "markSeen",
      seen: false,
    });
    expect(mailMutateMessages).not.toHaveBeenCalledWith("acc_1", ["m_t1"], {
      kind: "markSeen",
      seen: true,
    });
    expect(useMail.getState().activeThread?.summary.unreadCount).toBe(1);
    expect(useMail.getState().activeThread?.messages[0]?.isSeen).toBe(false);
  });

  it("rolls back only the failed op when overlapping mutations run and the sibling succeeds", async () => {
    const gateA = deferred<void>();
    const gateB = deferred<void>();
    vi.mocked(mailMutateMessages).mockImplementation(async (_acc, ids) => {
      if (ids.includes("m_t1")) {
        await gateA.promise;
        throw new Error("archive failed");
      }
      await gateB.promise;
    });
    const flaggedT2 = thread("t2", { unreadCount: 1, isFlagged: true });
    vi.mocked(mailListThreads).mockResolvedValue([T1, flaggedT2, T9]);

    const opA = useMail.getState().mutateThread(T1, { kind: "archive" });
    const opB = useMail
      .getState()
      .mutateThread(T2, { kind: "setFlagged", flagged: true });
    await flush();

    // Both optimistic updates are visible while in flight.
    expect(useMail.getState().threads.map((t) => t.id)).toEqual(["t2", "t9"]);
    expect(useMail.getState().threads.find((t) => t.id === "t2")?.isFlagged).toBe(
      true,
    );

    // A fails while B is still in flight: T1 comes back, B's star on T2 survives.
    gateA.handle.resolve(undefined);
    await opA;
    expect(useMail.getState().threads.map((t) => t.id)).toEqual(["t1", "t2", "t9"]);
    expect(useMail.getState().threads.find((t) => t.id === "t2")?.isFlagged).toBe(
      true,
    );
    expect(useMail.getState().error).toContain("archive failed");

    // B then succeeds and reconciles cleanly with the server.
    gateB.handle.resolve(undefined);
    await opB;
    expect(useMail.getState().threads.map((t) => t.id)).toEqual(["t1", "t2", "t9"]);
    expect(useMail.getState().threads.find((t) => t.id === "t2")?.isFlagged).toBe(
      true,
    );
  });

  it("rolls back both overlapping mutations cleanly when both fail", async () => {
    const gateA = deferred<void>();
    const gateB = deferred<void>();
    vi.mocked(mailMutateMessages).mockImplementation(async (_acc, ids) => {
      if (ids.includes("m_t1")) {
        await gateA.promise;
        throw new Error("archive failed");
      }
      await gateB.promise;
      throw new Error("star failed");
    });

    const opA = useMail.getState().mutateThread(T1, { kind: "archive" });
    const opB = useMail
      .getState()
      .mutateThread(T2, { kind: "setFlagged", flagged: true });
    await flush();

    gateA.handle.resolve(undefined);
    await opA;
    // After A fails, T1 is back while B's in-flight star remains.
    expect(useMail.getState().threads.map((t) => t.id)).toEqual(["t1", "t2", "t9"]);
    expect(useMail.getState().threads.find((t) => t.id === "t2")?.isFlagged).toBe(
      true,
    );

    gateB.handle.resolve(undefined);
    await opB;
    // After B also fails, both changes are rolled back cleanly.
    expect(useMail.getState().threads.map((t) => t.id)).toEqual(["t1", "t2", "t9"]);
    expect(useMail.getState().threads.find((t) => t.id === "t2")?.isFlagged).toBe(
      false,
    );
    expect(useMail.getState().error).toContain("star failed");
  });

  it("keeps a sibling op that succeeded first when an earlier overlapping op fails later", async () => {
    const gateA = deferred<void>();
    const gateB = deferred<void>();
    vi.mocked(mailMutateMessages).mockImplementation(async (_acc, ids) => {
      if (ids.includes("m_t1")) {
        await gateA.promise;
        throw new Error("archive failed");
      }
      await gateB.promise;
    });
    const flaggedT2 = thread("t2", { unreadCount: 1, isFlagged: true });
    vi.mocked(mailListThreads).mockResolvedValue([T1, flaggedT2, T9]);

    const opA = useMail.getState().mutateThread(T1, { kind: "archive" });
    const opB = useMail
      .getState()
      .mutateThread(T2, { kind: "setFlagged", flagged: true });
    await flush();

    // B succeeds first while A is still in flight.
    gateB.handle.resolve(undefined);
    await opB;

    // A then fails: T1 is restored, while B's committed star on T2 is preserved.
    gateA.handle.resolve(undefined);
    await opA;
    expect(useMail.getState().threads.map((t) => t.id)).toEqual(["t1", "t2", "t9"]);
    expect(useMail.getState().threads.find((t) => t.id === "t2")?.isFlagged).toBe(
      true,
    );
    expect(useMail.getState().error).toContain("archive failed");
  });
});
