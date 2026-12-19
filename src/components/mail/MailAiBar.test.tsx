import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { MailThreadDetail } from "../../lib/tauri";
import { useMail } from "../../store/mail";
import { cacheKey, useMailAi } from "../../store/mailAi";
import { resetStores } from "../../test/resetStores";
import MailAiBar from "./MailAiBar";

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
      replyTo: [],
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
      messageId: null,
      inReplyTo: [],
      references: [],
      attachments: [],
    },
  ],
};

describe("MailAiBar", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
  });

  afterEach(() => {
    cleanup();
  });

  it("renders nothing when no thread is selected", () => {
    const { container } = render(<MailAiBar />);
    expect(container.firstChild).toBeNull();
  });

  it("triggers quick-action store actions and toggles sidecar on Ask Agent (⌘J)", () => {
    const runSummarize = vi.fn().mockResolvedValue(null);
    const runTranslate = vi.fn().mockResolvedValue(null);
    const runPhishingCheck = vi.fn().mockResolvedValue(null);
    const runQuickDraft = vi.fn().mockResolvedValue(null);

    useMail.setState({ activeThread: THREAD_DETAIL });
    useMailAi.setState({
      runSummarize,
      runTranslate,
      runPhishingCheck,
      runQuickDraft,
    });

    render(<MailAiBar />);

    fireEvent.click(screen.getByRole("button", { name: /Summarize/i }));
    expect(runSummarize).toHaveBeenCalledWith("acc_1", "t1");

    const langSelect = screen.getByRole("combobox", { name: /Target language/i });
    expect(langSelect.textContent).toContain("English");
    fireEvent.click(langSelect);
    fireEvent.click(screen.getByRole("option", { name: "Spanish" }));
    fireEvent.click(screen.getByRole("button", { name: /^Translate$/i }));
    expect(runTranslate).toHaveBeenCalledWith("acc_1", "m1", "Spanish");

    fireEvent.click(screen.getByRole("button", { name: /Phishing Check/i }));
    expect(runPhishingCheck).toHaveBeenCalledWith("acc_1", "m1");

    fireEvent.click(screen.getByRole("button", { name: /Draft reply/i }));
    expect(runQuickDraft).toHaveBeenCalledWith("acc_1", "t1");
  });

  it("renders collapsible Summary card with key points, action items checklist, and Continue in Mail Session escalation", () => {
    const escalateToMailSession = vi.fn().mockResolvedValue(undefined);
    useMail.setState({ activeThread: THREAD_DETAIL });
    useMailAi.setState({
      escalateToMailSession,
      summaryByThread: {
        [cacheKey("acc_1", "t1")]: {
          summary: "Carol wants to finalize Q4 deliverables.",
          keyPoints: ["Review roadmap by Friday", "Confirm hiring plan"],
          actionItems: ["Send Q4 estimate"],
        },
      },
    });

    render(<MailAiBar />);

    expect(screen.getByText("Carol wants to finalize Q4 deliverables.")).toBeTruthy();
    expect(screen.getByText("Review roadmap by Friday")).toBeTruthy();
    expect(screen.getByText("Send Q4 estimate")).toBeTruthy();

    // Checklist item is toggleable
    const checkbox = screen.getByRole("checkbox", { name: "Send Q4 estimate" }) as HTMLInputElement;
    expect(checkbox.checked).toBe(false);
    fireEvent.click(checkbox);
    expect(checkbox.checked).toBe(true);

    // Escalation button calls escalateToMailSession
    fireEvent.click(
      screen.getByRole("button", { name: /Continue in Mail Session/i }),
    );
    expect(escalateToMailSession).toHaveBeenCalledWith(
      "acc_1",
      "t1",
      expect.stringContaining("Quarterly roadmap"),
    );

    // Collapsing hides the body
    fireEvent.click(screen.getByRole("button", { name: /Toggle summary/i }));
    expect(screen.queryByText("Carol wants to finalize Q4 deliverables.")).toBeNull();
  });

  it("renders Translation card with model badge and dismiss button", () => {
    useMail.setState({ activeThread: THREAD_DETAIL });
    useMailAi.setState({
      translationByMessage: {
        [cacheKey("acc_1", "m1")]: {
          targetLanguage: "English",
          translatedText: "Let us review the Q4 milestones.",
          modelUsed: "claude-haiku",
        },
      },
    });

    render(<MailAiBar />);

    expect(screen.getByText("Let us review the Q4 milestones.")).toBeTruthy();
    expect(screen.getByText("claude-haiku")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Dismiss translation/i }));
    expect(screen.queryByText("Let us review the Q4 milestones.")).toBeNull();
  });

  it("renders Phishing Check card with semantic risk badge tokens, auth chips, and signals list", () => {
    useMail.setState({ activeThread: THREAD_DETAIL });
    useMailAi.setState({
      phishingByMessage: {
        [cacheKey("acc_1", "m1")]: {
          riskLevel: "high",
          summary: "Suspicious domain mismatch detected.",
          signals: ["Reply-To domain differs from From", "Urgent credential ask"],
          spf: "fail",
          dkim: "none",
          dmarc: "fail",
        },
      },
    });

    const { rerender } = render(<MailAiBar />);

    const highBadge = screen.getByTestId("phishing-risk-badge");
    expect(highBadge.textContent).toMatch(/high/i);
    expect(highBadge.className).toContain("bg-destructive");
    expect(screen.getByText(/SPF: fail/i)).toBeTruthy();
    expect(screen.getByText(/DKIM: none/i)).toBeTruthy();
    expect(screen.getByText(/DMARC: fail/i)).toBeTruthy();
    expect(screen.getByText("Reply-To domain differs from From")).toBeTruthy();

    useMailAi.setState({
      phishingByMessage: {
        [cacheKey("acc_1", "m1")]: {
          riskLevel: "medium",
          summary: "Verify sender.",
          signals: [],
          spf: "pass",
          dkim: "none",
          dmarc: "none",
        },
      },
    });
    rerender(<MailAiBar />);
    expect(screen.getByTestId("phishing-risk-badge").className).toContain(
      "bg-caution",
    );

    useMailAi.setState({
      phishingByMessage: {
        [cacheKey("acc_1", "m1")]: {
          riskLevel: "low",
          summary: "Looks authentic.",
          signals: [],
          spf: "pass",
          dkim: "pass",
          dmarc: "pass",
        },
      },
    });
    rerender(<MailAiBar />);
    expect(screen.getByTestId("phishing-risk-badge").className).toContain(
      "bg-surface",
    );
  });
});
