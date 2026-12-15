import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { Message } from "../../lib/sessionTypes";
import { rewindTranscriptToUserMessage } from "../../store/transcriptRewind";
import { useAppMode } from "../../store/appMode";
import { useMail } from "../../store/mail";
import { useMailAi } from "../../store/mailAi";
import { useSessions } from "../../store/sessions";
import { resetStores } from "../../test/resetStores";
import MailSessionSidecar from "./MailSessionSidecar";

// The rewind is parked per test (a deferred), so each race case controls when the
// Resend / Edit await settles. This mocks the store helper, not the `lib/tauri`
// barrel, so the barrel mocker census is unaffected.
vi.mock("../../store/transcriptRewind", () => ({
  rewindTranscriptToUserMessage: vi.fn(),
}));

describe("MailSessionSidecar", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
  });

  afterEach(() => {
    cleanup();
  });

  it("renders ADR 0097 bg-popover island, loads sessions on mount, switches/starts sessions, and closes sidecar", () => {
    const loadMailSessions = vi.fn().mockResolvedValue(undefined);
    const startMailSession = vi.fn().mockResolvedValue("mail_sess_new");
    const resumeMailSession = vi.fn().mockResolvedValue(undefined);

    useAppMode.setState({ mailSidecarOpen: true });
    useMail.setState({ activeAccountId: "acc_1", activeThreadId: "t1" });
    useMailAi.setState({
      loadMailSessions,
      startMailSession,
      resumeMailSession,
      mailSessions: [
        {
          sessionId: "mail_sess_1",
          accountId: "acc_1",
          threadId: "t1",
          kind: "mail_sidecar",
          createdAtMs: 1_700_000_000_000,
        },
        {
          sessionId: "mail_sess_2",
          accountId: "acc_1",
          threadId: "t2",
          kind: "mail_sidecar",
          createdAtMs: 1_700_000_050_000,
        },
      ],
    });

    render(<MailSessionSidecar />);

    const island = screen.getByTestId("mail-session-sidecar");
    // OPAQUE SURFACE, NOT `bg-chat`. The island floats OVER a rendered email,
    // and `--color-chat` is a `color-mix(… 60%/70%, transparent)` in the default
    // light and dark themes — so with `bg-chat` the message text showed through
    // the assistant's own body. `bg-popover` is opaque in both modes and is what
    // every other floating surface here already uses (UndoSendToast,
    // EmailLinkSafetyBar).
    //
    // BOTH halves are asserted: the presence of the right token, and the absence
    // of the wrong one. A class list containing both would render whichever wins
    // the cascade, and asserting only the first would pass over it.
    expect(island.className).toContain("bg-popover");
    expect(island.className).not.toContain("bg-chat");
    expect(island.className).toContain("fixed");
    expect(island.className).toContain("bottom-4");
    expect(island.className).toContain("right-4");
    expect(screen.getByText("Mail Assistant")).toBeTruthy();
    expect(loadMailSessions).toHaveBeenCalledTimes(1);

    // Switch session via switcher
    const switcher = screen.getByRole("combobox", { name: /Mail sessions/i });
    fireEvent.click(switcher);
    fireEvent.click(screen.getByRole("option", { name: /mail_sess_2/i }));
    expect(resumeMailSession).toHaveBeenCalledWith("mail_sess_2");

    // Start new session
    fireEvent.click(screen.getByRole("button", { name: /New Session/i }));
    expect(startMailSession).toHaveBeenCalledWith("acc_1", "t1");

    // Minimize floating assistant
    fireEvent.click(screen.getByRole("button", { name: /Minimize Mail Assistant/i }));
    expect(useAppMode.getState().mailSidecarOpen).toBe(false);
  });

  it("offers ONLY resumable mail_sidecar sessions in the picker, and keeps the space_handoff rows on the store", () => {
    // `list_mail_sessions` returns BOTH kinds, but `resume_mail_session`'s
    // `assert_is_mail_session` guard accepts only ids in
    // `mail_sidecar_session_ids()` or rows whose cwd is the mail workspace — and a
    // `space_handoff` row's cwd is the user's Space directory. So an option for a
    // handoff row is an option that ALWAYS errors. The store keeps both, because
    // the handoff rows back the "open in Spaces" handoff and
    // `startMailSession`'s refresh deliberately lists all.
    const loadMailSessions = vi.fn().mockResolvedValue(undefined);
    const resumeMailSession = vi.fn().mockResolvedValue(undefined);

    useMailAi.setState({
      loadMailSessions,
      resumeMailSession,
      mailSessions: [
        {
          sessionId: "mail_sess_1",
          accountId: "acc_1",
          threadId: "t1",
          kind: "mail_sidecar",
          createdAtMs: 1_700_000_000_000,
        },
        {
          sessionId: "handoff_sess_9",
          accountId: "acc_1",
          threadId: "t1",
          kind: "space_handoff",
          createdAtMs: 1_700_000_050_000,
        },
      ],
    });

    render(<MailSessionSidecar />);

    const switcher = screen.getByRole("combobox", { name: /Mail sessions/i });
    fireEvent.click(switcher);
    const options = screen.getAllByRole("option");
    expect(options).toHaveLength(1);
    expect(options[0]!.textContent).toContain("mail_sess_1");
    expect(screen.queryByRole("option", { name: /handoff_sess_9/i })).toBeNull();

    // The store itself is NOT filtered — the picker is.
    expect(useMailAi.getState().mailSessions.map((s) => s.sessionId)).toEqual([
      "mail_sess_1",
      "handoff_sess_9",
    ]);
  });

  it("merges resumedHistory and live useSessions messages (deduped) and renders via MessageBubble", () => {
    const loadMailSessions = vi.fn().mockResolvedValue(undefined);
    useMailAi.setState({
      loadMailSessions,
      activeMailSessionId: "mail_sess_1",
      resumedHistory: {
        mail_sess_1: [
          { kind: "user", text: "Check thread history", at: 100 },
          {
            kind: "agent-text",
            messageId: "m_hist",
            text: "History reply text",
            at: 101,
          },
        ],
      },
    });
    useSessions.setState({
      activeSessionId: "space_sess_1",
      messages: {
        mail_sess_1: [
          // Duplicate of resumed history row
          { kind: "user", text: "Check thread history", at: 100 },
          // New live reasoning + tool call + response
          {
            kind: "agent-thought",
            messageId: "th_1",
            text: "Inspecting JMAP messages",
            at: 200,
          },
          {
            kind: "tool-call",
            id: "tc_1",
            title: "mail_get_thread",
            status: "completed",
            at: 201,
          },
          {
            kind: "agent-text",
            messageId: "m_live",
            text: "Live reply text",
            at: 202,
          },
        ],
      },
    });

    render(<MailSessionSidecar />);

    // Deduped user message appears only once
    expect(screen.getAllByText("Check thread history")).toHaveLength(1);
    expect(screen.getByText("History reply text")).toBeTruthy();
    expect(screen.getByText("Live reply text")).toBeTruthy();
    // ToolCallCard renders title
    expect(screen.getByText("mail_get_thread")).toBeTruthy();
    // The sessions store still holds the selection (a Mail Session IS an agent
    // session, ADR 0132); what is gone is the Space it used to also select.
    expect(useSessions.getState().activeSessionId).toBe("space_sess_1");
  });

  // THE LEAK GUARD. THE SUBAGENT VIEW IS THE ONE SURFACE THAT DELIBERATELY DOES
  // NOT GROUP: `SubagentTranscript` passes `flat` to `groupConsecutiveFileWrites`
  // (Task 1) because it is the only place a child's tool calls are visible at
  // all. THE MAIL SIDECAR IS THE NEGATIVE CONTROL that proves that opt-out did
  // not leak here. Do NOT "simplify" this pin into the subagent view's own: it
  // asserts the collapsed row IS here on purpose. The sidecar calls the grouper
  // with NO argument, so a default that flipped to opt-out would silently ungroup
  // this transcript and nothing else in the suite would notice.
  it("still folds a run of two consecutive tool calls into one collapsed group row", () => {
    useMailAi.setState({
      loadMailSessions: vi.fn().mockResolvedValue(undefined),
      activeMailSessionId: "mail_sess_1",
    });
    useSessions.setState({
      activeSessionId: "space_sess_1",
      messages: {
        mail_sess_1: [
          { kind: "user", text: "check the thread", at: 100 },
          {
            kind: "tool-call",
            id: "tc-group-1",
            title: "mail_get_thread",
            status: "completed",
            at: 101,
          },
          {
            kind: "tool-call",
            id: "tc-group-2",
            title: "mail_get_blob",
            status: "completed",
            at: 102,
          },
        ],
      },
    });

    render(<MailSessionSidecar />);

    // STRUCTURAL first: the group card's OWN root marker, preferred over the
    // word `Worked`, which is also a plausible verb elsewhere in the app.
    expect(document.querySelectorAll("[data-working-group-row]").length).toBe(1);
    // The header's settled verb (`anyPending ? "Working" : "Worked"` — both
    // members are `completed`).
    expect(screen.getByText("Worked")).toBeTruthy();
    // The negative half: a COLLAPSED group mounts zero step toggles (member
    // cards render only inside `{open && …}`, `useState(false)`). Ungrouped,
    // each step's header would emit one.
    expect(screen.queryAllByTestId("tool-call-toggle")).toHaveLength(0);
  });

  it("submits composer prompt on Enter (and Send click) without mutating Spaces active session", () => {
    const loadMailSessions = vi.fn().mockResolvedValue(undefined);
    const sendMailPrompt = vi.fn().mockResolvedValue(undefined);

    useSessions.setState({
      activeSessionId: "space_sess_1",
    });
    useMail.setState({ activeAccountId: "acc_1", activeThreadId: "t1" });
    useMailAi.setState({
      loadMailSessions,
      sendMailPrompt,
      activeMailSessionId: "mail_sess_1",
    });

    render(<MailSessionSidecar />);

    const textarea = screen.getByPlaceholderText(
      /Ask Mail Assistant/i,
    ) as HTMLTextAreaElement;

    // Shift+Enter does NOT submit
    fireEvent.change(textarea, { target: { value: "Line 1" } });
    fireEvent.keyDown(textarea, { key: "Enter", shiftKey: true });
    expect(sendMailPrompt).not.toHaveBeenCalled();

    // Enter submits and clears draft
    fireEvent.keyDown(textarea, { key: "Enter", shiftKey: false });
    expect(sendMailPrompt).toHaveBeenCalledWith("Line 1", {
      accountId: "acc_1",
      threadId: "t1",
    });
    expect(textarea.value).toBe("");

    // Send button also submits
    fireEvent.change(textarea, { target: { value: "Find invoices from Q3" } });
    fireEvent.click(screen.getByRole("button", { name: /Send message/i }));
    expect(sendMailPrompt).toHaveBeenCalledWith("Find invoices from Q3", {
      accountId: "acc_1",
      threadId: "t1",
    });
    expect(useSessions.getState().activeSessionId).toBe("space_sess_1");
  });
});

/**
 * Greptile #255 P1: a Mail Resend or Edit that straddles a session switch must not
 * write into the session the user moved to, and a send must not overlap a rewind.
 */
describe("MailSessionSidecar — the rewind race (Greptile #255 P1)", () => {
  const rewind = vi.mocked(rewindTranscriptToUserMessage);

  function parkRewind(result: unknown): { settle: () => void } {
    let settle!: () => void;
    rewind.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          settle = () => resolve(result as never);
        }),
    );
    return { settle: () => settle() };
  }

  function seedUserTurn(sessionId: string, text: string) {
    const user: Message = { kind: "user", text, at: 500 };
    useSessions.setState({
      messages: { [sessionId]: [user, { kind: "agent-text", messageId: "m", text: "ok", at: 501 }] },
      inTurn: {},
    });
    return user;
  }

  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
  });

  afterEach(() => {
    cleanup();
  });

  it("does not resend chat A's prompt into the session the user switched to mid-rewind", async () => {
    seedUserTurn("mail_A", "resend me");
    const sendMailPrompt = vi.fn().mockResolvedValue(undefined);
    useMail.setState({ activeAccountId: "acc_1", activeThreadId: "t1" });
    useMailAi.setState({
      loadMailSessions: vi.fn().mockResolvedValue(undefined),
      sendMailPrompt,
      activeMailSessionId: "mail_A",
    });
    const parked = parkRewind({ rawText: "resend me", editableText: "resend me", resendText: "resend me", taskBlockRaw: null, images: undefined });

    render(<MailSessionSidecar />);
    fireEvent.click(screen.getByTestId("resend-user-message"));
    // The user switches to session B while A's rewind is parked.
    await act(async () => {
      useMailAi.setState({ activeMailSessionId: "mail_B" });
    });
    await act(async () => {
      parked.settle();
      await Promise.resolve();
    });

    expect(sendMailPrompt).not.toHaveBeenCalled();
  });

  it("does not put chat A's edited prose into the composer after the user switched sessions", async () => {
    seedUserTurn("mail_A", "edit me");
    useMail.setState({ activeAccountId: "acc_1", activeThreadId: "t1" });
    useMailAi.setState({
      loadMailSessions: vi.fn().mockResolvedValue(undefined),
      activeMailSessionId: "mail_A",
    });
    const parked = parkRewind({ rawText: "edit me", editableText: "edit me", resendText: "edit me", taskBlockRaw: null, images: undefined });

    render(<MailSessionSidecar />);
    fireEvent.click(screen.getByTestId("edit-user-message"));
    await act(async () => {
      useMailAi.setState({ activeMailSessionId: "mail_B" });
    });
    await act(async () => {
      parked.settle();
      await Promise.resolve();
    });

    const textarea = screen.getByPlaceholderText(/Ask Mail Assistant/i) as HTMLTextAreaElement;
    expect(textarea.value).toBe("");
  });

  it("refuses a submit and disables Send while a rewind is in flight", async () => {
    seedUserTurn("mail_A", "resend me");
    const sendMailPrompt = vi.fn().mockResolvedValue(undefined);
    useMail.setState({ activeAccountId: "acc_1", activeThreadId: "t1" });
    useMailAi.setState({
      loadMailSessions: vi.fn().mockResolvedValue(undefined),
      sendMailPrompt,
      activeMailSessionId: "mail_A",
    });
    const parked = parkRewind({ rawText: "resend me", editableText: "resend me", resendText: "resend me", taskBlockRaw: null, images: undefined });

    render(<MailSessionSidecar />);
    fireEvent.click(screen.getByTestId("resend-user-message"));
    const textarea = screen.getByPlaceholderText(/Ask Mail Assistant/i) as HTMLTextAreaElement;
    fireEvent.change(textarea, { target: { value: "follow-up" } });
    const send = screen.getByRole("button", { name: "Send message" }) as HTMLButtonElement;
    expect(send.disabled).toBe(true);
    fireEvent.keyDown(textarea, { key: "Enter", shiftKey: false });
    expect(sendMailPrompt).not.toHaveBeenCalled();

    await act(async () => {
      parked.settle();
      await Promise.resolve();
    });
  });
});
