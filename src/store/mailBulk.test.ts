import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MailMessage, MailThreadDetail, MailThreadSummary, Mailbox } from "../lib/tauri";
import { mutateThreads, type BulkMailIO } from "./mailBulk";
import { createActionNotice } from "./mailDefaults";
import { useMail } from "./mail";
import { useMailUndo } from "./mailUndo";
import { resetStores } from "../test/resetStores";

function thread(id: string): MailThreadSummary {
  return {
    id, accountId: "acc_1", subject: id, snippet: id, participants: [],
    lastReceivedAt: 1, messageCount: 2, unreadCount: 0, isFlagged: false,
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
  return { summary: thread(id), messages: [message(`m_${id}_0`, id), message(`m_${id}_1`, id)] };
}

const INBOX: Mailbox = {
  id: "mb_inbox", accountId: "acc_1", name: "Inbox", parentId: null, role: "inbox",
  sortOrder: 0, totalEmails: 2, unreadEmails: 0, totalThreads: 2, unreadThreads: 0,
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

describe("mutateThreads", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    useMail.setState({
      activeAccountId: "acc_1", activeMailboxId: "mb_inbox", mailboxes: [INBOX],
      threads: [thread("t1"), thread("t2")], threadOffset: 2,
      applySyncEvent: vi.fn().mockResolvedValue(undefined),
    });
  });

  it("mutates every selected conversation and installs one batch Undo", async () => {
    const io = client();
    const result = await mutateThreads([thread("t1"), thread("t2")], { kind: "archive" }, io);
    expect(result).toEqual({ succeeded: 2, failed: 0 });
    expect(io.mutateMessages).toHaveBeenCalledTimes(4);
    expect(io.mutateMessages).toHaveBeenCalledWith("acc_1", ["m_t1_0"], { kind: "archive" });
    expect(io.mutateMessages).toHaveBeenCalledWith("acc_1", ["m_t2_1"], { kind: "archive" });
    expect(useMailUndo.getState().pending).not.toBeNull();
    await useMailUndo.getState().runUndo();
    expect(io.mutateMessages).toHaveBeenCalledWith("acc_1", ["m_t1_0"], { kind: "restoreToInbox" });
    expect(io.mutateMessages).toHaveBeenCalledWith("acc_1", ["m_t2_1"], { kind: "restoreToInbox" });
  });

  it("includes successful messages and excludes failed messages from Undo", async () => {
    const io = client({
      mutateMessages: vi.fn(async (_account, ids) => {
        if (ids[0] === "m_t1_1") throw new Error("provider rejected");
      }),
    });
    const result = await mutateThreads([thread("t1")], { kind: "setFlagged", flagged: true }, io);
    expect(result).toEqual({ succeeded: 1, failed: 1 });
    expect(useMail.getState().actionNotice?.message).toContain("could not be updated");
    await useMailUndo.getState().runUndo();
    expect(io.mutateMessages).toHaveBeenCalledWith("acc_1", ["m_t1_0"], { kind: "setFlagged", flagged: false });
    expect(io.mutateMessages).not.toHaveBeenCalledWith("acc_1", ["m_t1_1"], { kind: "setFlagged", flagged: false });
  });

  it("preserves mixed prior Star and Read states during batch Undo", async () => {
    const mixed = detail("t1");
    mixed.messages[0]!.isFlagged = true;
    mixed.messages[0]!.isSeen = true;
    mixed.messages[1]!.isFlagged = false;
    mixed.messages[1]!.isSeen = false;
    const io = client({ getThread: vi.fn(async () => mixed) });

    await mutateThreads([thread("t1")], { kind: "setFlagged", flagged: true }, io);
    expect(io.mutateMessages).toHaveBeenCalledTimes(1);
    await useMailUndo.getState().runUndo();
    expect(io.mutateMessages).toHaveBeenCalledWith("acc_1", ["m_t1_1"], { kind: "setFlagged", flagged: false });
    expect(io.mutateMessages).not.toHaveBeenCalledWith("acc_1", ["m_t1_0"], { kind: "setFlagged", flagged: false });

    await mutateThreads([thread("t1")], { kind: "markSeen", seen: true }, io);
    await useMailUndo.getState().runUndo();
    expect(io.mutateMessages).toHaveBeenCalledWith("acc_1", ["m_t1_1"], { kind: "markSeen", seen: false });
    expect(io.mutateMessages).not.toHaveBeenCalledWith("acc_1", ["m_t1_0"], { kind: "markSeen", seen: false });
  });

  it("preserves mixed prior Junk states during batch Undo", async () => {
    const mixed = detail("t1");
    mixed.messages[0]!.isJunk = true;
    mixed.messages[1]!.isJunk = false;
    const io = client({ getThread: vi.fn(async () => mixed) });

    await mutateThreads([thread("t1")], { kind: "junk", junk: true }, io);
    await useMailUndo.getState().runUndo();
    expect(io.mutateMessages).toHaveBeenCalledWith("acc_1", ["m_t1_1"], { kind: "junk", junk: false });
    expect(io.mutateMessages).not.toHaveBeenCalledWith("acc_1", ["m_t1_0"], { kind: "junk", junk: false });
  });

  it("refreshes the active search results after a bulk mutation", async () => {
    useMail.setState({ searchQuery: "roadmap", searchSort: "oldest", searchResults: [thread("t1")] });
    const io = client();
    await mutateThreads([thread("t1")], { kind: "archive" }, io);
    expect(io.search).toHaveBeenCalledWith({
      accountId: "acc_1", query: "roadmap", mailboxId: "mb_inbox", remote: false, sort: "oldest",
    });
    expect(useMail.getState().searchResults).toEqual([]);
  });

  it("uses the original active-thread messages for Star and Read Undo", async () => {
    const active = detail("t1");
    active.messages[1]!.isFlagged = true;
    active.messages[1]!.isSeen = false;
    useMail.setState({ activeThreadId: "t1", activeThread: active });
    const io = client({ getThread: vi.fn(async () => active) });

    await mutateThreads([thread("t1")], { kind: "setFlagged", flagged: true }, io);
    await useMailUndo.getState().runUndo();
    expect(io.mutateMessages).toHaveBeenCalledWith("acc_1", ["m_t1_0"], { kind: "setFlagged", flagged: false });
    expect(io.mutateMessages).not.toHaveBeenCalledWith("acc_1", ["m_t1_1"], { kind: "setFlagged", flagged: false });

    await mutateThreads([thread("t1")], { kind: "markSeen", seen: true }, io);
    await useMailUndo.getState().runUndo();
    expect(io.mutateMessages).toHaveBeenCalledWith("acc_1", ["m_t1_1"], { kind: "markSeen", seen: false });
    expect(io.mutateMessages).not.toHaveBeenCalledWith("acc_1", ["m_t1_0"], { kind: "markSeen", seen: false });
  });

  it("updates rows before provider mutations resolve and reconciles partial failures", async () => {
    let releaseMutation!: () => void;
    const mutationPending = new Promise<void>((resolve) => { releaseMutation = resolve; });
    const io = client({
      listThreads: vi.fn().mockResolvedValue([
        { ...thread("t1"), isFlagged: true },
        thread("t2"),
      ]),
      mutateMessages: vi.fn(async (_account, ids) => {
        if (ids[0] === "m_t1_0") await mutationPending;
      }),
    });

    const pending = mutateThreads([thread("t1")], { kind: "setFlagged", flagged: true }, io);
    expect(useMail.getState().threads[0]?.isFlagged).toBe(true);
    expect(useMail.getState().threads[1]?.isFlagged).toBe(false);

    releaseMutation();
    await pending;
    expect(useMail.getState().threads[0]?.isFlagged).toBe(true);
    expect(useMail.getState().threads[1]?.isFlagged).toBe(false);
  });

  it("preserves the remote-search mode when refreshing search results", async () => {
    let resolveSearch!: (results: MailThreadSummary[]) => void;
    const io = client({
      search: vi.fn(() => new Promise<MailThreadSummary[]>((resolve) => { resolveSearch = resolve; })),
    });
    useMail.setState({ searchQuery: "roadmap", searchResults: [thread("t1")] });
    await useMail.getState().runSearch("roadmap", true);

    const pending = mutateThreads([thread("t1")], { kind: "archive" }, io);
    await vi.waitFor(() => expect(io.search).toHaveBeenCalled());
    expect(io.search).toHaveBeenCalledWith(expect.objectContaining({ remote: true }));
    resolveSearch([]);
    await pending;
  });

  it("does not overwrite a newer list refresh with an older bulk refresh", async () => {
    let resolveRefresh!: (threads: MailThreadSummary[]) => void;
    const io = client({
      listThreads: vi.fn(() => new Promise<MailThreadSummary[]>((resolve) => { resolveRefresh = resolve; })),
    });
    const pending = mutateThreads([thread("t1")], { kind: "archive" }, io);
    await vi.waitFor(() => expect(io.listThreads).toHaveBeenCalled());

    useMail.setState({ threads: [thread("newer")], listVersion: useMail.getState().listVersion + 1 });
    resolveRefresh([thread("stale")]);
    await pending;
    expect(useMail.getState().threads.map((item) => item.id)).toEqual(["newer"]);
  });

  it("does not replace a newer single-row Undo when a bulk operation finishes", async () => {
    let releaseMutation!: () => void;
    const mutationPending = new Promise<void>((resolve) => { releaseMutation = resolve; });
    const io = client({
      mutateMessages: vi.fn(() => mutationPending),
    });
    const pending = mutateThreads([thread("t1")], { kind: "archive" }, io);
    const newerNotice = createActionNotice("Newer action");
    const newerUndo = vi.fn().mockResolvedValue(undefined);
    useMail.setState({ actionNotice: newerNotice });
    useMailUndo.getState().setPending({ noticeId: newerNotice.id, label: newerNotice.message, run: newerUndo });

    await vi.waitFor(() => expect(io.mutateMessages).toHaveBeenCalled());
    releaseMutation();
    await pending;
    expect(useMail.getState().actionNotice).toEqual(newerNotice);
    expect(useMailUndo.getState().pending?.noticeId).toBe(newerNotice.id);
    expect(useMailUndo.getState().pending?.run).toBe(newerUndo);
  });

  it("refreshes the list when navigation or a new search changes during the operation", async () => {
    let resolveRefresh!: (threads: MailThreadSummary[]) => void;
    const io = client({
      listThreads: vi.fn(() => new Promise<MailThreadSummary[]>((resolve) => { resolveRefresh = resolve; })),
    });
    const pending = mutateThreads([thread("t1")], { kind: "archive" }, io);
    await vi.waitFor(() => expect(io.listThreads).toHaveBeenCalled());

    useMail.setState({ activeThreadId: "t2", searchQuery: "new query", searchResults: [thread("t2")] });
    resolveRefresh([thread("refreshed")]);
    await pending;
    expect(useMail.getState().threads.map((item) => item.id)).toEqual(["refreshed"]);
    expect(useMail.getState().searchResults?.map((item) => item.id)).toEqual(["t2"]);
  });

  it("does not re-run a search after its results were cleared by navigation", async () => {
    useMail.setState({ searchQuery: "roadmap", searchResults: null });
    const io = client();
    await mutateThreads([thread("t1")], { kind: "setFlagged", flagged: true }, io);
    expect(io.search).not.toHaveBeenCalled();
    expect(useMail.getState().searchResults).toBeNull();
  });

  it("reconciles an older operation after a newer operation finishes first", async () => {
    let releaseOlderMutation!: () => void;
    const olderMutation = new Promise<void>((resolve) => { releaseOlderMutation = resolve; });
    let resolveOlderRefresh!: (threads: MailThreadSummary[]) => void;
    let refreshCount = 0;
    const io = client({
      mutateMessages: vi.fn(async (_account, _ids, mutation) => {
        if (mutation.kind === "archive") await olderMutation;
      }),
      listThreads: vi.fn(() => {
        refreshCount += 1;
        if (refreshCount === 1) {
          return new Promise<MailThreadSummary[]>((resolve) => { resolveOlderRefresh = resolve; });
        }
        return Promise.resolve([thread("reconciled")]);
      }),
    });

    const older = mutateThreads([thread("t1")], { kind: "archive" }, io);
    const newer = mutateThreads([thread("t1")], { kind: "trash" }, io);
    await newer;
    expect(refreshCount).toBe(0);

    releaseOlderMutation();
    await vi.waitFor(() => expect(refreshCount).toBe(1));
    resolveOlderRefresh([thread("reconciled")]);
    await older;
    expect(useMail.getState().threads.map((item) => item.id)).toEqual(["reconciled"]);
  });

  it("does not report a wholly failed batch as successful", async () => {
    const io = client({ mutateMessages: vi.fn().mockRejectedValue(new Error("offline")) });
    const result = await mutateThreads([thread("t1")], { kind: "trash" }, io);
    expect(result).toEqual({ succeeded: 0, failed: 2 });
    expect(useMailUndo.getState().pending).toBeNull();
  });
});
