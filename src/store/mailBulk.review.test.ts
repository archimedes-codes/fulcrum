import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MailMessage, MailThreadDetail, MailThreadSummary, Mailbox } from "../lib/tauri";
import { markThreadReadOnView } from "./mailOptimistic";

vi.mock("./mailOptimistic", async () => {
  const actual = await vi.importActual<typeof import("./mailOptimistic")>("./mailOptimistic");
  return { ...actual, markThreadReadOnView: vi.fn() };
});
import { mutateThreads, type BulkMailIO } from "./mailBulk";
import { createActionNotice, defaultMailSettings } from "./mailDefaults";
import { useMail } from "./mail";
import { useMailUndo } from "./mailUndo";
import { resetStores } from "../test/resetStores";

function thread(id: string): MailThreadSummary {
  return {
    id, accountId: "acc_1", subject: id, snippet: id, participants: [],
    lastReceivedAt: 1, messageCount: 1, unreadCount: 0, isFlagged: false,
    hasAttachments: false, smartCategory: "people", mailboxIds: ["mb_inbox"], spaceLinks: [],
  };
}

function message(id: string, threadId: string): MailMessage {
  return {
    id, accountId: "acc_1", threadId, mailboxIds: ["mb_inbox"], from: [], to: [],
    cc: [], bcc: [], replyTo: [], subject: threadId, receivedAt: 1, sentAt: 1,
    preview: "", textBody: "", htmlBodySanitized: null, hasRemoteImages: false,
    isSeen: true, isFlagged: false, isDraft: false, isJunk: false,
    smartCategory: "people", authResults: null, listUnsubscribe: null,
    messageId: null, inReplyTo: [], references: [], attachments: [],
  };
}

function detail(id: string): MailThreadDetail {
  return { summary: thread(id), messages: [message(`m_${id}`, id)] };
}

const INBOX: Mailbox = {
  id: "mb_inbox", accountId: "acc_1", name: "Inbox", parentId: null, role: "inbox",
  sortOrder: 0, totalEmails: 1, unreadEmails: 0, totalThreads: 1, unreadThreads: 0,
};

const JUNK: Mailbox = {
  id: "mb_junk", accountId: "acc_1", name: "Junk", parentId: null, role: "junk",
  sortOrder: 1, totalEmails: 1, unreadEmails: 0, totalThreads: 1, unreadThreads: 0,
};

function client(overrides: Partial<BulkMailIO> = {}): BulkMailIO {
  return {
    getThread: vi.fn(async (_account, id) => detail(id)),
    listMailboxes: vi.fn().mockResolvedValue([INBOX]),
    listThreads: vi.fn().mockResolvedValue([thread("t1"), thread("t2")]),
    search: vi.fn().mockResolvedValue([]),
    mutateMessages: vi.fn().mockResolvedValue(undefined),
    ...overrides,
  };
}

describe("mailBulk review regressions", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    useMail.setState({
      activeAccountId: "acc_1", activeMailboxId: "mb_inbox", mailboxes: [INBOX],
      threads: [thread("t1"), thread("t2")], threadOffset: 2,
    });
  });

  it("clears loading when the bulk refresh retires a pending page", async () => {
    let resolveList!: (threads: MailThreadSummary[]) => void;
    const io = client({
      listThreads: vi.fn(() => new Promise<MailThreadSummary[]>((resolve) => { resolveList = resolve; })),
    });
    const pending = mutateThreads([thread("t1")], { kind: "setFlagged", flagged: true }, io);
    await vi.waitFor(() => expect(io.listThreads).toHaveBeenCalled());
    useMail.setState({ loading: true });
    resolveList([thread("t1")]);
    await pending;
    expect(useMail.getState().loading).toBe(false);
  });

  it("sends Not junk when Junk membership exists without the junk keyword", async () => {
    const junkMessage = { ...message("m_t1", "t1"), mailboxIds: ["mb_junk"], isJunk: false };
    const io = client({
      getThread: vi.fn(async () => ({ summary: { ...thread("t1"), mailboxIds: ["mb_junk"] }, messages: [junkMessage] })),
      listMailboxes: vi.fn().mockResolvedValue([INBOX, JUNK]),
    });
    useMail.setState({ mailboxes: [INBOX, JUNK] });
    const result = await mutateThreads([{ ...thread("t1"), mailboxIds: ["mb_junk"] }], { kind: "junk", junk: false }, io);
    expect(result).toEqual({ succeeded: 1, failed: 0 });
    expect(io.mutateMessages).toHaveBeenCalledWith("acc_1", ["m_t1"], { kind: "junk", junk: false });
    const pendingUndo = useMailUndo.getState().pending;
    expect(pendingUndo).not.toBeNull();
    await pendingUndo!.run();
    expect(io.mutateMessages).toHaveBeenLastCalledWith("acc_1", ["m_t1"], { kind: "junk", junk: true });
  });

  it("preserves the original keyword state when undoing an ordinary mixed Junk batch", async () => {
    const detailWithMixedJunk = detail("t1");
    detailWithMixedJunk.messages[0]!.isJunk = true;
    const io = client({ getThread: vi.fn(async () => detailWithMixedJunk) });
    await mutateThreads([thread("t1")], { kind: "junk", junk: false }, io);
    const pendingUndo = useMailUndo.getState().pending;
    expect(pendingUndo).not.toBeNull();
    await pendingUndo!.run();
    expect(io.mutateMessages).toHaveBeenLastCalledWith("acc_1", ["m_t1"], { kind: "junk", junk: true });
  });

  it("keeps a newer action when this operation's original toast expires", async () => {
    const previousNotice = createActionNotice("Previous action");
    useMail.setState({ actionNotice: previousNotice });
    const io = client({
      getThread: vi.fn(async () => {
        await Promise.resolve();
        useMail.setState({ actionNotice: createActionNotice("Newer single-row action") });
        return detail("t1");
      }),
    });
    await mutateThreads([thread("t1")], { kind: "setFlagged", flagged: true }, io);
    expect(useMail.getState().actionNotice?.message).toBe("Newer single-row action");
  });

  it("keeps fetched search results when only the list generation changed", async () => {
    let resolveList!: (threads: MailThreadSummary[]) => void;
    const io = client({
      listThreads: vi.fn(() => new Promise<MailThreadSummary[]>((resolve) => { resolveList = resolve; })),
      search: vi.fn().mockResolvedValue([thread("search-result")]),
    });
    useMail.setState({ searchQuery: "roadmap", searchResults: [thread("old-result")] });
    const pending = mutateThreads([thread("t1")], { kind: "setFlagged", flagged: true }, io);
    await vi.waitFor(() => expect(io.search).toHaveBeenCalled());
    useMail.setState({ listVersion: useMail.getState().listVersion + 1 });
    resolveList([thread("t1")]);
    await pending;
    expect(useMail.getState().searchResults?.map((item) => item.id)).toEqual(["search-result"]);
  });

  it("restores optimistic rows when all writes and reconciliation fail", async () => {
    const io = client({
      mutateMessages: vi.fn().mockRejectedValue(new Error("provider rejected")),
      listThreads: vi.fn().mockRejectedValue(new Error("refresh failed")),
    });
    const result = await mutateThreads([thread("t1")], { kind: "archive" }, io);
    expect(result).toEqual({ succeeded: 0, failed: 1 });
    expect(useMail.getState().threads.map((item) => item.id)).toContain("t1");
    expect(useMail.getState().error).toContain("refresh failed");
  });

  it("installs its notice and Undo after the previous toast expires", async () => {
    let releaseMutation!: () => void;
    const mutationPending = new Promise<void>((resolve) => { releaseMutation = resolve; });
    const previousNotice = createActionNotice("Previous action");
    useMail.setState({ actionNotice: previousNotice });
    useMailUndo.getState().setPending({ noticeId: previousNotice.id, label: previousNotice.message, run: vi.fn() });
    const io = client({ mutateMessages: vi.fn(() => mutationPending) });
    const pending = mutateThreads([thread("t1")], { kind: "archive" }, io);
    await vi.waitFor(() => expect(io.mutateMessages).toHaveBeenCalled());
    useMail.getState().clearActionNotice();
    useMailUndo.getState().clear();
    releaseMutation();
    await pending;
    expect(useMail.getState().actionNotice?.message).toBe("Archived conversation");
    expect(useMailUndo.getState().pending?.noticeId).toBe(useMail.getState().actionNotice?.id);
  });

  it("marks a replacement conversation read when a bulk action reveals it", async () => {
    const replacement = detail("t2");
    replacement.messages[0]!.isSeen = false;
    replacement.summary.unreadCount = 1;
    useMail.setState({
      activeThreadId: "t1",
      activeThread: detail("t1"),
      settings: defaultMailSettings(),
    });
    const io = client({
      getThread: vi.fn(async (_account, id) => id === "t2" ? replacement : detail(id)),
      listThreads: vi.fn().mockResolvedValue([thread("t2")]),
    });
    await mutateThreads([thread("t1")], { kind: "archive" }, io);
    expect(markThreadReadOnView).toHaveBeenCalledWith(
      useMail.getState,
      useMail.setState,
      "acc_1",
      "t2",
      replacement,
    );
  });

  it("does not reuse another operation's optimistic flags", async () => {
    let releaseFirst!: () => void;
    const firstMutation = new Promise<void>((resolve) => { releaseFirst = resolve; });
    let starCalls = 0;
    const single = { ...detail("t1"), messages: [message("m_t1", "t1")] };
    const io = client({
      getThread: vi.fn(async () => single),
      mutateMessages: vi.fn(async (_account, _ids, mutation) => {
        if (mutation.kind === "setFlagged") {
          starCalls += 1;
          if (starCalls === 1) {
            await firstMutation;
            throw new Error("first failed");
          }
        }
      }),
      listThreads: vi.fn().mockResolvedValue([{ ...thread("t1"), isFlagged: true }]),
    });
    useMail.setState({ activeThreadId: "t1", activeThread: single });
    const first = mutateThreads([thread("t1")], { kind: "setFlagged", flagged: true }, io);
    const second = mutateThreads([thread("t1")], { kind: "setFlagged", flagged: true }, io);
    await vi.waitFor(() => expect(starCalls).toBe(2));
    releaseFirst();
    await Promise.all([first, second]);
    expect(starCalls).toBe(2);
    expect(useMail.getState().threads.find((item) => item.id === "t1")?.isFlagged).toBe(true);
  });
});
