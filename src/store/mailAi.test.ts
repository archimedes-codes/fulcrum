import { beforeEach, describe, expect, it, vi } from "vitest";
import type {
  HistoryPage,
  MailSessionRecord,
  MailThreadDetail,
  PhishingCheckResult,
  QuickDraftResult,
  SessionInfo,
  StopReason,
  ThreadSummaryResult,
  TranslationResult,
} from "../lib/tauri";

vi.mock("../lib/tauri", async () => {
  const actual = await vi.importActual<typeof import("../lib/tauri")>("../lib/tauri");
  return {
    ...actual,
    mailStartSession: vi.fn(),
    mailResumeSession: vi.fn(),
    mailListSessions: vi.fn(),
    mailSummarizeThread: vi.fn(),
    mailTranslateMessage: vi.fn(),
    mailCheckPhishing: vi.fn(),
    mailQuickDraftReply: vi.fn(),
    loadHistory: vi.fn(),
    sendPrompt: vi.fn(),
  };
});

import {
  loadHistory,
  mailCheckPhishing,
  mailListSessions,
  mailQuickDraftReply,
  mailResumeSession,
  mailStartSession,
  mailSummarizeThread,
  mailTranslateMessage,
  sendPrompt,
} from "../lib/tauri";
import { resetStores } from "../test/resetStores";
import { useAppMode } from "./appMode";
import { useMail } from "./mail";
import { useSessions } from "./sessions";
import { cacheKey, mergeMailTranscript, useMailAi } from "./mailAi";

const SESSION_INFO_1: SessionInfo = {
  sessionId: "mail_sess_1",
  cwd: "/tmp/mail",
  capabilities: {},
  archived: false,
  title: "Mail session",
};

const MAIL_SESSION_1: MailSessionRecord = {
  sessionId: "mail_sess_1",
  accountId: "acc_1",
  threadId: "t1",
  kind: "mail_sidecar",
  createdAtMs: 1_700_000_000_000,
};

const MAIL_SESSION_2: MailSessionRecord = {
  sessionId: "mail_sess_2",
  accountId: "acc_1",
  threadId: "t2",
  kind: "mail_sidecar",
  createdAtMs: 1_700_000_100_000,
};

const HISTORY_PAGE: HistoryPage = {
  rows: [
    {
      id: 1,
      sessionId: "mail_sess_1",
      kind: "user",
      messageKey: null,
      payloadJson: JSON.stringify({ text: "Summarize this thread" }),
      createdAt: 1_700_000_001_000,
    },
    {
      id: 2,
      sessionId: "mail_sess_1",
      kind: "agent-text",
      messageKey: "msg_1",
      payloadJson: JSON.stringify({ text: "Here is the summary." }),
      createdAt: 1_700_000_002_000,
    },
  ],
  hasMore: false,
  todos: null,
};

const THREAD_DETAIL: MailThreadDetail = {
  summary: {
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
  },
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
      replyTo: [{ name: "Carol Reply", email: "reply-carol@example.com" }],
      subject: "Quarterly roadmap",
      receivedAt: 1_700_000_000_000,
      sentAt: 1_700_000_000_000,
      preview: "Let us review Q4 milestones",
      textBody: "Let us review Q4 milestones",
      htmlBodySanitized: null,
      hasRemoteImages: false,
      isSeen: false,
      isFlagged: false,
      isDraft: false,
      isJunk: false,
      smartCategory: "people",
      authResults: null,
      listUnsubscribe: null,
      messageId: "<m1-carol@example.com>",
      inReplyTo: [],
      references: ["<thread-root@example.com>"],
      attachments: [],
    },
  ],
};

const SUMMARY_RESULT: ThreadSummaryResult = {
  summary: "Carol wants to review Q4 milestones.",
  keyPoints: ["Q4 roadmap review requested", "Deadline is Friday"],
  actionItems: ["Send feedback before Thursday"],
};

const TRANSLATION_RESULT: TranslationResult = {
  targetLanguage: "French",
  translatedText: "Passons en revue les jalons du T4.",
  modelUsed: "claude-3-5-haiku",
};

const PHISHING_RESULT: PhishingCheckResult = {
  riskLevel: "low",
  summary: "Sender authentication passed all checks.",
  signals: ["SPF/DKIM/DMARC aligned"],
  spf: "pass",
  dkim: "pass",
  dmarc: "pass",
};

const QUICK_DRAFT_RESULT: QuickDraftResult = {
  subject: "Re: Quarterly roadmap",
  textBody: "Hi Carol,\n\nHappy to review the Q4 milestones tomorrow.",
};

async function flushMicrotasks() {
  await Promise.resolve();
  await Promise.resolve();
}

describe("useMailAi store", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();

    vi.mocked(mailStartSession).mockResolvedValue(SESSION_INFO_1);
    vi.mocked(mailResumeSession).mockResolvedValue(SESSION_INFO_1);
    vi.mocked(mailListSessions).mockResolvedValue([MAIL_SESSION_1, MAIL_SESSION_2]);
    vi.mocked(loadHistory).mockResolvedValue(HISTORY_PAGE);
    vi.mocked(sendPrompt).mockResolvedValue("end_turn");
    vi.mocked(mailSummarizeThread).mockResolvedValue(SUMMARY_RESULT);
    vi.mocked(mailTranslateMessage).mockResolvedValue(TRANSLATION_RESULT);
    vi.mocked(mailCheckPhishing).mockResolvedValue(PHISHING_RESULT);
    vi.mocked(mailQuickDraftReply).mockResolvedValue(QUICK_DRAFT_RESULT);
  });

  it("loadMailSessions populates mailSessions", async () => {
    await useMailAi.getState().loadMailSessions();

    expect(mailListSessions).toHaveBeenCalledWith(null, null);
    expect(useMailAi.getState().mailSessions).toEqual([
      MAIL_SESSION_1,
      MAIL_SESSION_2,
    ]);
  });

  it("startMailSession sets activeMailSessionId, refreshes mailSessions, and does not touch Spaces session state", async () => {
    useSessions.setState({
      activeSessionId: "space_sess_1",
    });

    const id = await useMailAi.getState().startMailSession("acc_1", "t1");

    expect(id).toBe("mail_sess_1");
    expect(mailStartSession).toHaveBeenCalledWith("acc_1", "t1");
    expect(mailListSessions).toHaveBeenCalledTimes(1);
    expect(useMailAi.getState().activeMailSessionId).toBe("mail_sess_1");
    expect(useMailAi.getState().mailSessions).toEqual([
      MAIL_SESSION_1,
      MAIL_SESSION_2,
    ]);
    expect(useSessions.getState().activeSessionId).toBe("space_sess_1");
  });

  it("resumeMailSession calls mailResumeSession + loadHistory and hydrates resumedHistory without disturbing the agent session's own selection", async () => {
    useSessions.setState({
      activeSessionId: "space_sess_1",
    });

    await useMailAi.getState().resumeMailSession("mail_sess_1");

    expect(mailResumeSession).toHaveBeenCalledWith("mail_sess_1");
    expect(loadHistory).toHaveBeenCalledWith("mail_sess_1");
    expect(useMailAi.getState().activeMailSessionId).toBe("mail_sess_1");
    const hydrated = useMailAi.getState().resumedHistory["mail_sess_1"];
    expect(hydrated).toHaveLength(2);
    expect(hydrated?.[0]).toMatchObject({
      kind: "user",
      text: "Summarize this thread",
    });
    expect(hydrated?.[1]).toMatchObject({
      kind: "agent-text",
      messageId: "msg_1",
      text: "Here is the summary.",
    });
    expect(useSessions.getState().activeSessionId).toBe("space_sess_1");
  });

  it("sendMailPrompt auto-starts a Mail Session, records addUserMessage + beginTurn, dispatches unawaited sendPrompt, and calls turnCompleted on settle", async () => {
    let resolveTurn!: (reason: StopReason) => void;
    vi.mocked(sendPrompt).mockImplementationOnce(
      () =>
        new Promise<StopReason>((resolve) => {
          resolveTurn = resolve;
        }),
    );

    const addUserSpy = vi.spyOn(useSessions.getState(), "addUserMessage");
    const beginTurnSpy = vi.spyOn(useSessions.getState(), "beginTurn");
    const turnCompletedSpy = vi.spyOn(useSessions.getState(), "turnCompleted");

    await useMailAi
      .getState()
      .sendMailPrompt("Draft a reply declining politely", {
        accountId: "acc_1",
        threadId: "t1",
      });

    // sendMailPrompt returned immediately while sendPrompt is still pending!
    expect(mailStartSession).toHaveBeenCalledWith("acc_1", "t1");
    expect(addUserSpy).toHaveBeenCalledWith(
      "mail_sess_1",
      "Draft a reply declining politely",
    );
    expect(beginTurnSpy).toHaveBeenCalledWith("mail_sess_1");
    expect(sendPrompt).toHaveBeenCalledWith(
      "mail_sess_1",
      "Draft a reply declining politely",
    );
    expect(useSessions.getState().inTurn["mail_sess_1"]).toBe(true);
    expect(turnCompletedSpy).not.toHaveBeenCalled();

    // Now settle the turn
    resolveTurn("end_turn");
    await flushMicrotasks();

    expect(turnCompletedSpy).toHaveBeenCalledWith("mail_sess_1", "end_turn");
    expect(useSessions.getState().inTurn["mail_sess_1"]).toBe(false);
  });

  it("sendMailPrompt settles inTurn and records aiError when sendPrompt rejects", async () => {
    useMailAi.setState({ activeMailSessionId: "mail_sess_1" });
    vi.mocked(sendPrompt).mockRejectedValueOnce(new Error("worker disconnected"));

    await useMailAi.getState().sendMailPrompt("Hello agent");
    await flushMicrotasks();

    expect(mailStartSession).not.toHaveBeenCalled();
    expect(useSessions.getState().inTurn["mail_sess_1"]).toBe(false);
    expect(useMailAi.getState().aiError).toContain("worker disconnected");
  });

  it("runSummarize, runTranslate, and runPhishingCheck store results under an ACCOUNT-SCOPED key and clear loading state", async () => {
    const sum = await useMailAi.getState().runSummarize("acc_1", "t1");
    expect(sum).toEqual(SUMMARY_RESULT);
    // JMAP ids are short opaque strings (`M7293`, `Q41`) that two Fastmail
    // accounts routinely mint for DIFFERENT objects, so every cache key is
    // `accountId + object id` — see `cacheKey`.
    expect(useMailAi.getState().summaryByThread[cacheKey("acc_1", "t1")]).toEqual(
      SUMMARY_RESULT,
    );
    expect(useMailAi.getState().summaryByThread["t1"]).toBeUndefined();
    expect(
      useMailAi.getState().aiLoading[cacheKey("acc_1", "summarize:t1")],
    ).toBeFalsy();

    const tr = await useMailAi.getState().runTranslate("acc_1", "m1", "French");
    expect(tr).toEqual(TRANSLATION_RESULT);
    expect(mailTranslateMessage).toHaveBeenCalledWith("acc_1", "m1", "French");
    expect(
      useMailAi.getState().translationByMessage[cacheKey("acc_1", "m1")],
    ).toEqual(TRANSLATION_RESULT);
    expect(
      useMailAi.getState().aiLoading[cacheKey("acc_1", "translate:m1")],
    ).toBeFalsy();

    const ph = await useMailAi.getState().runPhishingCheck("acc_1", "m1");
    expect(ph).toEqual(PHISHING_RESULT);
    expect(mailCheckPhishing).toHaveBeenCalledWith("acc_1", "m1");
    expect(
      useMailAi.getState().phishingByMessage[cacheKey("acc_1", "m1")],
    ).toEqual(PHISHING_RESULT);
    expect(
      useMailAi.getState().aiLoading[cacheKey("acc_1", "phishing:m1")],
    ).toBeFalsy();
  });

  it("does not show account A's summary for account B when both accounts mint the same thread id", async () => {
    // The defect this pins: two different Fastmail accounts routinely produce the
    // SAME short JMAP id, and the cache was keyed by the bare id. `runSummarize`
    // for `acc_a`/`t1` must leave `acc_b`/`t1` with NOTHING — otherwise the AI bar
    // for B's thread renders A's summary text.
    await useMailAi.getState().runSummarize("acc_a", "t1");
    expect(useMailAi.getState().summaryByThread[cacheKey("acc_a", "t1")]).toEqual(
      SUMMARY_RESULT,
    );

    // Switch the active account. Nothing in the AI caches is account-tagged on the
    // object id alone, so a bare-`t1` reader must find no entry for the new account.
    useMail.setState({ activeAccountId: "acc_b", activeThreadId: "t1" });

    expect(useMailAi.getState().summaryByThread[cacheKey("acc_b", "t1")]).toBeUndefined();
    expect(useMailAi.getState().summaryByThread["t1"]).toBeUndefined();
    // Only the ONE key the first account wrote is in the cache at all.
    expect(Object.keys(useMailAi.getState().summaryByThread)).toEqual([
      cacheKey("acc_a", "t1"),
    ]);

    // And the same for the per-message caches.
    await useMailAi.getState().runTranslate("acc_a", "M1", "French");
    await useMailAi.getState().runPhishingCheck("acc_a", "M1");
    expect(
      useMailAi.getState().translationByMessage[cacheKey("acc_b", "M1")],
    ).toBeUndefined();
    expect(
      useMailAi.getState().phishingByMessage[cacheKey("acc_b", "M1")],
    ).toBeUndefined();

    // The loading keys are account-scoped too, so B's bar cannot render A's spinner.
    expect(
      Object.keys(useMailAi.getState().aiLoading).every(
        (key) => !key.startsWith("summarize:") && !key.startsWith("translate:"),
      ),
    ).toBe(true);
  });

  it("clearing account A's AI results leaves account B's identical-id entries intact", async () => {
    await useMailAi.getState().runSummarize("acc_a", "t1");
    await useMailAi.getState().runTranslate("acc_a", "M1", "French");
    await useMailAi.getState().runPhishingCheck("acc_a", "M1");
    await useMailAi.getState().runSummarize("acc_b", "t1");
    await useMailAi.getState().runTranslate("acc_b", "M1", "Spanish");
    await useMailAi.getState().runPhishingCheck("acc_b", "M1");

    // Sanity: both accounts really do hold the SAME bare ids.
    expect(useMailAi.getState().summaryByThread[cacheKey("acc_a", "t1")]).toEqual(
      SUMMARY_RESULT,
    );
    expect(useMailAi.getState().summaryByThread[cacheKey("acc_b", "t1")]).toEqual(
      SUMMARY_RESULT,
    );

    useMailAi.getState().clearSummary("acc_a", "t1");
    useMailAi.getState().clearTranslation("acc_a", "M1");
    useMailAi.getState().clearPhishing("acc_a", "M1");

    expect(useMailAi.getState().summaryByThread[cacheKey("acc_a", "t1")]).toBeUndefined();
    expect(
      useMailAi.getState().translationByMessage[cacheKey("acc_a", "M1")],
    ).toBeUndefined();
    expect(
      useMailAi.getState().phishingByMessage[cacheKey("acc_a", "M1")],
    ).toBeUndefined();

    // Account B's rows survive — a dismiss on A's card must not blank B's.
    expect(useMailAi.getState().summaryByThread[cacheKey("acc_b", "t1")]).toEqual(
      SUMMARY_RESULT,
    );
    expect(
      useMailAi.getState().translationByMessage[cacheKey("acc_b", "M1")],
    ).toEqual(TRANSLATION_RESULT);
    expect(
      useMailAi.getState().phishingByMessage[cacheKey("acc_b", "M1")],
    ).toEqual(PHISHING_RESULT);
  });

  it("runQuickDraft calls mailQuickDraftReply and opens MailComposer pre-filled with subject, body, and reply headers", async () => {
    useMail.setState({
      activeAccountId: "acc_1",
      activeThreadId: "t1",
      activeThread: THREAD_DETAIL,
      identities: [
        {
          id: "id_1",
          accountId: "acc_1",
          name: "Alice",
          email: "alice@fastmail.com",
          replyTo: [],
          textSignature: "",
          htmlSignature: "",
          mayDelete: false,
        },
      ],
    });

    const result = await useMailAi.getState().runQuickDraft("acc_1", "t1");

    expect(result).toEqual(QUICK_DRAFT_RESULT);
    expect(mailQuickDraftReply).toHaveBeenCalledWith(
      "acc_1",
      "t1",
      expect.any(String),
    );
    const draft = useMail.getState().composerDraft;
    expect(draft).not.toBeNull();
    expect(draft?.accountId).toBe("acc_1");
    expect(draft?.threadId).toBe("t1");
    // The RFC 5322 Message-ID, NOT the JMAP email id `m1` — see
    // `lib/replyThreadHeaders.ts`. The quick-draft path is the third place a
    // reply gets seeded and it had the same wrong value as the other two.
    expect(draft?.inReplyTo).toBe("<m1-carol@example.com>");
    expect(draft?.references).toEqual([
      "<thread-root@example.com>",
      "<m1-carol@example.com>",
    ]);
    expect(draft?.to).toEqual([
      { name: "Carol Reply", email: "reply-carol@example.com" },
    ]);
    expect(draft?.subject).toBe("Re: Quarterly roadmap");
    expect(draft?.textBody).toBe(
      "Hi Carol,\n\nHappy to review the Q4 milestones tomorrow.",
    );
  });

  it("escalateToMailSession opens the sidecar and dispatches prompt with thread context", async () => {
    expect(useAppMode.getState().mailSidecarOpen).toBe(false);

    await useMailAi
      .getState()
      .escalateToMailSession("acc_1", "t1", "Continue analyzing Q4 milestones");

    expect(useAppMode.getState().mailSidecarOpen).toBe(true);
    expect(mailStartSession).toHaveBeenCalledWith("acc_1", "t1");
    expect(sendPrompt).toHaveBeenCalledWith(
      "mail_sess_1",
      "Continue analyzing Q4 milestones",
    );
  });

  it("mergeMailTranscript deduplicates replayed history rows while preserving new live turns", () => {
    const merged = mergeMailTranscript(
      [
        { kind: "user", text: "Hi", at: 100 },
        { kind: "agent-text", messageId: "a1", text: "Hello!", at: 101 },
        {
          kind: "tool-call",
          id: "tc1",
          title: "mail_search",
          status: "completed",
          at: 102,
        },
      ],
      [
        { kind: "user", text: "Hi", at: 100 },
        { kind: "agent-text", messageId: "a1", text: "Hello!", at: 101 },
        {
          kind: "tool-call",
          id: "tc1",
          title: "mail_search",
          status: "completed",
          at: 102,
        },
        { kind: "user", text: "Hi", at: 500 },
        { kind: "agent-text", messageId: "a2", text: "Second reply", at: 501 },
      ],
    );

    expect(merged).toHaveLength(5);
    expect(merged[0]).toMatchObject({ kind: "user", text: "Hi", at: 100 });
    expect(merged[3]).toMatchObject({ kind: "user", text: "Hi", at: 500 });
    expect(merged[4]).toMatchObject({
      kind: "agent-text",
      messageId: "a2",
      text: "Second reply",
    });
  });
});
