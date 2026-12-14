import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import {
  TRANSCRIPT_ROW_GAP_CLASS,
  TRANSCRIPT_ROW_TOP_CLASS,
  TranscriptUnitList,
  TranscriptUnitRow,
} from "./TranscriptUnitList";
import type { RenderUnit } from "../lib/toolGroups";
import type { Message } from "../store/sessions";
import type { InteractiveRequestData } from "../store/interactive";
import { useInteractive } from "../store/interactive";
import { useSessions } from "../store/sessions";
import { resetStores } from "../test/resetStores";

const userMsg = (text = "hi"): Message => ({ kind: "user", text, at: 1 });
const textMsg = (id: string, text = "hello"): Message => ({
  kind: "agent-text",
  messageId: id,
  text,
  at: 2,
});
const thoughtMsg = (id: string, text = "pondering"): Message => ({
  kind: "agent-thought",
  messageId: id,
  text,
  at: 3,
});
const toolMsg = (id: string, title = "bash"): Message => ({
  kind: "tool-call",
  id,
  title,
  status: "completed",
  at: 4,
});
const diffMsg = (path = "src/a.ts"): Message => ({
  kind: "diff",
  path,
  patch: "@@ -1 +1 @@\n-old\n+new\n",
  at: 5,
});

const single = (message: Message): RenderUnit => ({ kind: "single", message });

describe("TranscriptUnitList & TranscriptUnitRow", () => {
  beforeEach(() => {
    resetStores();
  });

  afterEach(() => {
    resetStores();
  });

  it("shares the uniform 12px vertical rhythm tokens between non-virtualized and virtualized lists", () => {
    expect(TRANSCRIPT_ROW_GAP_CLASS).toBe("gap-3");
    expect(TRANSCRIPT_ROW_TOP_CLASS).toBe("pt-3");
  });

  it("renders all unit kinds inside uniform gap-3 flex-col rows", () => {
    const changesGroup: RenderUnit = {
      kind: "changes-group",
      messages: [toolMsg("e1", "edit"), toolMsg("e2", "write")] as never,
    };
    const toolGroup: RenderUnit = {
      kind: "tool-group",
      messages: [toolMsg("w1", "bash"), toolMsg("w2", "read")] as never,
    };
    const { container } = render(
      <TranscriptUnitList
        units={[
          single(userMsg("Please check this")),
          single(thoughtMsg("th1", "analyzing")),
          single(toolMsg("t1", "bash")),
          changesGroup,
          toolGroup,
          single(diffMsg("src/app.ts")),
          single(textMsg("m1", "All done")),
        ]}
        inTurn={false}
        sessionId="s1"
      />,
    );

    const list = screen.getByTestId("transcript-unit-list");
    expect(list.className.split(/\s+/)).toEqual(
      expect.arrayContaining(["flex", "flex-col", "min-w-0", "max-w-full", "gap-3"]),
    );

    const rows = [
      ...(container.querySelectorAll('[data-testid="message-row"]') as NodeListOf<HTMLElement>),
    ];
    expect(rows).toHaveLength(7);
    for (const row of rows) {
      expect(row.className.split(/\s+/)).toEqual(
        expect.arrayContaining(["flex", "flex-col", "min-w-0", "max-w-full"]),
      );
    }

    expect(screen.getByText("Please check this")).toBeTruthy();
    expect(screen.getByText("Thought")).toBeTruthy();
    expect(screen.getByText("Ran")).toBeTruthy();
    expect(screen.getByText("Changes")).toBeTruthy();
    expect(screen.getByText("Worked")).toBeTruthy();
    expect(screen.getByText("src/app.ts")).toBeTruthy();
    expect(screen.getByText("All done")).toBeTruthy();
  });

  it("streams only the trailing agent-thought while inTurn is true", () => {
    render(
      <TranscriptUnitList
        units={[
          single(thoughtMsg("th1", "earlier thought")),
          single(thoughtMsg("th2", "live thought")),
        ]}
        inTurn={true}
        sessionId="s1"
      />,
    );

    // Earlier thought collapsed (not streaming), trailing thought expanded (streaming)
    expect(screen.queryByText("earlier thought")).toBeNull();
    expect(screen.getByText("Thinking")).toBeTruthy();
    expect(screen.getByText("live thought")).toBeTruthy();
  });

  it("swaps an anchored ask tool call for AskQuestionCard when askRequests are passed, and emits null when dismissed", () => {
    useSessions.setState({ messages: { s1: [toolMsg("call_ask")] } });
    const askReq: InteractiveRequestData = {
      requestId: "req-1",
      method: "ask",
      source: "main",
      toolCallId: "call_ask",
      params: {
        questions: [{ id: "q1", question: "Continue?", options: [{ label: "Yes" }] }],
      },
    };
    useInteractive.getState().addRequest("s1", askReq);

    const { rerender } = render(
      <TranscriptUnitRow
        unit={single(toolMsg("call_ask"))}
        isLast={true}
        inTurn={false}
        sessionId="s1"
        askRequests={[askReq]}
        className="px-4 pt-3"
      />,
    );
    expect(screen.getByText("Continue?")).toBeTruthy();
    expect(screen.getByTestId("message-row").className.split(/\s+/)).toEqual(
      expect.arrayContaining(["px-4", "pt-3"]),
    );

    // Once dismissed from the store, the anchored row renders null (no empty padded wrapper).
    useInteractive.getState().removeRequest("s1", "req-1");
    rerender(
      <TranscriptUnitRow
        unit={single(toolMsg("call_ask"))}
        isLast={true}
        inTurn={false}
        sessionId="s1"
        askRequests={[askReq]}
        className="px-4 pt-3"
      />,
    );
    expect(screen.queryByTestId("message-row")).toBeNull();
  });

  it("never renders an inline ask card when askRequests is omitted (e.g. SubagentTranscript)", () => {
    useSessions.setState({ messages: { sub1: [toolMsg("call_ask")] } });
    useInteractive.getState().addRequest("sub1", {
      requestId: "req-sub",
      method: "ask",
      source: "main",
      toolCallId: "call_ask",
      params: {
        questions: [{ id: "q1", question: "Hidden in subagent?", options: [{ label: "Yes" }] }],
      },
    });

    render(
      <TranscriptUnitList
        units={[single(toolMsg("call_ask"))]}
        inTurn={false}
        sessionId="sub1"
      />,
    );

    expect(screen.queryByText("Hidden in subagent?")).toBeNull();
    expect(screen.getByText("Ran")).toBeTruthy();
  });

  it("threads user-message Resend and Edit callbacks down to MessageBubble", () => {
    const onResend = vi.fn();
    const onEdit = vi.fn();
    const msg = userMsg("rewind this");

    render(
      <TranscriptUnitList
        units={[single(msg)]}
        inTurn={false}
        sessionId="s1"
        onResendUserMessage={onResend}
        onEditUserMessage={onEdit}
      />,
    );

    fireEvent.click(screen.getByTestId("resend-user-message"));
    expect(onResend).toHaveBeenCalledWith(msg);
    fireEvent.click(screen.getByTestId("edit-user-message"));
    expect(onEdit).toHaveBeenCalledWith(msg);
  });
});
