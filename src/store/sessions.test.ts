import { afterAll, afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { resetStores } from "../test/resetStores";
import {
  detachedSessions,
  discardSessionMessages,
  INITIAL_HISTORY_PAGE,
  OLDER_HISTORY_PAGE,
  SESSION_KEYED_FIELDS,
  useSessions,
  type Message,
} from "./sessions";
// The reducer helpers and the ACP frame type come from their OWN modules — the
// store's re-export barrel is gone (finding 13b).
import {
  applySessionUpdate,
  finalizeSessionMessages,
  rowToMessages,
} from "../lib/transcript/reducer";
import type { AcpSessionUpdate, CompactionReason } from "../lib/tauri";
import { useInteractive } from "./interactive";
import { useSubagents } from "./subagents";
// Driven (not mocked) by the close-path tests below: the figure has to be read
// off `useInteractive.cost` BEFORE `dismissSession` deletes it, so the test must
// run the real dismiss-then-file ORDER rather than call the reducer directly.
import { onSessionClosed } from "./sessionLifecycle";
import { expandMentions } from "../lib/skills";
import type { AgentDefinitionDto, HistoryPage } from "../lib/tauri";
import {
  loadHistory,
  setSessionArchived,
  closeSession,
  resumeSession,
} from "../lib/tauri";
import type {
  MessageRow,
  SessionInfo,
} from "../lib/tauri";
// The label rule the eviction's salvage writes into `SessionInfo.title` — read
// back through the SAME function the eight labelling surfaces call, so the
// eviction test asserts the label the surface will actually print.

vi.mock("../lib/tauri", async () => {
  const actual = await vi.importActual<Record<string, unknown>>("../lib/tauri");
  return {
    ...actual,
    resumeSession: vi.fn().mockResolvedValue({
      sessionId: "s1",
      cwd: "/x",
      capabilities: {},
      archived: false,
      configOptions: [{ id: "model", name: "Model", type: "select", currentValue: "gpt-4" }],
    }),
    loadHistory: vi.fn().mockResolvedValue({ rows: [], hasMore: false, todos: null }),
    // The store's `archiveSession` / `unarchiveSession` / `deleteSession` call
    // these: mock them (the REAL wrappers would `invoke` and reject in
    // jsdom — no global Tauri mock exists).
    setSessionArchived: vi.fn().mockResolvedValue(true),
    deleteSession: vi.fn().mockResolvedValue(undefined),
    deleteSpace: vi.fn().mockResolvedValue(undefined),
    setSpaceTrusted: vi.fn().mockResolvedValue(undefined),
    // The store's `closeSpace` stops the Space's live sessions with this.
    closeSession: vi.fn().mockResolvedValue(undefined),
    // `stopSession` cancels an in-flight turn with this.
    cancelSession: vi.fn().mockResolvedValue(undefined),
    // `startSessionInActiveSpace` starts the native session with this.
    startSession: vi.fn().mockResolvedValue({
      sessionId: "new1",
      cwd: "/tmp/ws",
      capabilities: {},
      archived: false,
    }),
    // The store's `reorderSessions` / `reorderSpaces` write the manual order with
    // these (ADR 0075). Mock them for the same reason as the commands above: the
    // REAL wrappers would `invoke` and reject in jsdom — no global Tauri mock
    // exists — so an un-mocked reorder failure would look nothing like its cause.
    reorderSessions: vi.fn().mockResolvedValue(undefined),
    reorderSpaces: vi.fn().mockResolvedValue(undefined),
    // The **Task badge** map read, now called by the store's own
    // `refreshTaskNumbers`. It MUST be mocked here for the reason every mock in
    // this factory exists: the factory spreads `importActual`, so an un-mocked
    // `taskNumbers` resolves to the REAL wrapper, which calls `invoke` and rejects
    // outside a webview — AGENTS.md's boot-mock trap in its exact shape.
  };
});

/**
 * A promise that has NOT settled yet, plus its resolvers — the shape an in-flight
 * IPC has. The badge-refresh race tests need TWO reads both in flight at once, so
 * neither can be a `mockResolvedValue` (those settle in call order, which is the
 * very ordering the test is trying to control).
 *
 * Deliberately local rather than imported from `test/chatStreamFixtures`: that
 * module pulls in `@testing-library/react`, and a store test has no component to
 * render.
 */

/**
 * Fixtures use EXACTLY the five `SessionInfo` wire fields — `SessionInfo`
 * over IPC has NO `createdAt` (see the ordering note in `sessions.ts`), so
 * the pure helpers must rely on input order, not invented timestamps.
 */
const info = (sessionId: string, cwd: string): SessionInfo => ({
  sessionId,
  cwd,
  capabilities: {},
  archived: false,
});

/**
 * `SpaceRow` carries `createdAt`/`lastOpenedAt` — these are the bookkeeping
 * timestamps of the `spaces` table itself (not of individual sessions). The
 * helpers never read `createdAt`, only `path`; the timestamps exist on the
 * fixture so the shape is full and it'd be obvious if a helper started
 * sorting on them (it must not — see the ordering note in `sessions.ts`).
 */

/**
 * The recency evidence bag (ADR 0075). Empty by default: these fixtures are about
 * membership and live order, and an empty map makes every id equally unevidenced,
 * which is what the pre-T03 assertions were written against.
 */

/** The boot order map. EMPTY by default, and that default is load-bearing, not lazy:
 *  with no entries every id is unknown, every id ties, and `sortByManualOrder` falls
 *  through to input order — i.e. `[...live, ...stored]`, byte-for-byte the pre-T03
 *  sequence. A pre-existing fixture that did not care about order keeps its expected
 *  answer for the right reason. */

/**
 * `MessageRow` helper: override for `MessageRow` fixtures, to distinguish
 * it from the `SpaceRow` helper `row` above.
 */
const msgRow = (
  overrides: Partial<MessageRow> & { kind: MessageRow["kind"] },
): MessageRow => ({
  id: 1,
  sessionId: "s1",
  messageKey: null,
  payloadJson: "{}",
  createdAt: 1000,
  ...overrides,
});

const chunk = (messageId: string, text: string): AcpSessionUpdate => ({
  sessionUpdate: "agent_message_chunk",
  content: { type: "text", text },
  messageId,
});

describe("applySessionUpdate — agent_message_chunk", () => {
  const thought = (messageId: string, text: string): AcpSessionUpdate => ({
    sessionUpdate: "agent_thought_chunk",
    content: { type: "text", text },
    messageId,
  });

  it("accumulates contiguous agent_thought_chunk chunks into one agent-thought message", () => {
    let messages: Message[] = [];
    messages = applySessionUpdate(messages, thought("m1", "think"), 1);
    messages = applySessionUpdate(messages, thought("m1", "ing"), 2);
    expect(messages).toHaveLength(1);
    expect(messages[0]).toMatchObject({
      kind: "agent-thought",
      messageId: "m1",
      text: "thinking",
    });
  });

  it("starts a new agent-thought message when messageId changes", () => {
    let messages: Message[] = [];
    messages = applySessionUpdate(messages, thought("m1", "think"), 1);
    messages = applySessionUpdate(messages, thought("m2", "ing"), 2);
    expect(messages).toHaveLength(2);
    expect(messages[0]).toMatchObject({ kind: "agent-thought", messageId: "m1", text: "think" });
    expect(messages[1]).toMatchObject({ kind: "agent-thought", messageId: "m2", text: "ing" });
  });

  it("starts a new agent-thought message after an intervening text chunk", () => {
    let messages: Message[] = [];
    messages = applySessionUpdate(messages, thought("m1", "t1"), 1);
    messages = applySessionUpdate(messages, chunk("m1", "text"), 2);
    messages = applySessionUpdate(messages, thought("m1", "t2"), 3);
    const thoughts = messages.filter((m) => m.kind === "agent-thought");
    expect(thoughts).toHaveLength(2);
    expect(thoughts[0]).toMatchObject({ text: "t1" });
    expect(thoughts[1]).toMatchObject({ text: "t2" });
  });

  it("ignores non-text or empty thought chunks", () => {
    let messages: Message[] = [];
    messages = applySessionUpdate(
      messages,
      {
        sessionUpdate: "agent_thought_chunk",
        content: { type: "image", data: "x" },
        messageId: "m1",
      },
      1,
    );
    expect(messages).toHaveLength(0);
    messages = applySessionUpdate(messages, thought("m1", ""), 2);
    expect(messages).toHaveLength(0);
  });
});

describe("rowToMessages — agent-thought", () => {
  it("maps an agent-thought row to an agent-thought message", () => {
    const [msg] = rowToMessages(
      msgRow({
        kind: "agent-thought",
        messageKey: "m9#1",
        payloadJson: JSON.stringify({ text: "recalled" }),
        createdAt: 123,
      }),
    );
    expect(msg).toEqual({
      kind: "agent-thought",
      messageId: "m9#1",
      text: "recalled",
      at: 123,
    });
  });

  it("returns empty for an agent-thought row with a non-string payload.text", () => {
    const messages = rowToMessages(
      msgRow({
        kind: "agent-thought",
        payloadJson: JSON.stringify({ text: 123 }),
      }),
    );
    expect(messages).toHaveLength(0);
  });
});

describe("applySessionUpdate — agent_message_chunk", () => {
  it("appends a chunk to the agent-text message with the same messageId", () => {
    let messages: Message[] = [];
    messages = applySessionUpdate(messages, chunk("m1", "hello"), 1);
    messages = applySessionUpdate(messages, chunk("m1", " world"), 2);
    expect(messages).toHaveLength(1);
    expect(messages[0]).toMatchObject({
      kind: "agent-text",
      messageId: "m1",
      text: "hello world",
    });
  });

  it("starts a new message when the messageId changes", () => {
    let messages: Message[] = [];
    messages = applySessionUpdate(messages, chunk("m1", "hello"), 1);
    messages = applySessionUpdate(messages, chunk("m2", "second"), 2);
    expect(messages).toHaveLength(2);
    expect(messages[0]).toMatchObject({ kind: "agent-text", text: "hello" });
    expect(messages[1]).toMatchObject({
      kind: "agent-text",
      messageId: "m2",
      text: "second",
    });
  });

  it("does not merge chunks across a tool call with the same messageId", () => {
    let messages: Message[] = [];
    messages = applySessionUpdate(messages, chunk("m1", "pre"), 1);
    messages = applySessionUpdate(
      messages,
      { sessionUpdate: "tool_call", toolCallId: "tc1", title: "tool" },
      2,
    );
    messages = applySessionUpdate(messages, chunk("m1", "post"), 3);
    // The tool call in between breaks the run: a new agent-text message is
    // created rather than appending to the earlier one.
    const texts = messages.filter((m) => m.kind === "agent-text");
    expect(texts).toHaveLength(2);
    expect(texts[1]).toMatchObject({ text: "post" });
  });

  it("ignores non-text chunk content", () => {
    const messages = applySessionUpdate(
      [],
      {
        sessionUpdate: "agent_message_chunk",
        content: { type: "image", data: "x" },
        messageId: "m1",
      },
      1,
    );
    expect(messages).toHaveLength(0);
  });
});

describe("applySessionUpdate — tool calls", () => {
  it("creates a tool-call message on tool_call", () => {
    const messages = applySessionUpdate(
      [],
      {
        sessionUpdate: "tool_call",
        toolCallId: "tc1",
        title: "edit file",
        status: "in_progress",
      },
      1,
    );
    expect(messages).toHaveLength(1);
    expect(messages[0]).toMatchObject({
      kind: "tool-call",
      id: "tc1",
      title: "edit file",
      status: "pending",
    });
  });

  it("updates the existing tool call on tool_call_update", () => {
    let messages = applySessionUpdate(
      [],
      { sessionUpdate: "tool_call", toolCallId: "tc1", title: "edit" },
      1,
    );
    messages = applySessionUpdate(
      messages,
      {
        sessionUpdate: "tool_call_update",
        toolCallId: "tc1",
        status: "completed",
      },
      2,
    );
    expect(messages).toHaveLength(1);
    expect(messages[0]).toMatchObject({ kind: "tool-call", status: "completed" });
  });

  it("updates the title when the update carries one", () => {
    let messages = applySessionUpdate(
      [],
      { sessionUpdate: "tool_call", toolCallId: "tc1", title: "edit" },
      1,
    );
    messages = applySessionUpdate(
      messages,
      {
        sessionUpdate: "tool_call_update",
        toolCallId: "tc1",
        title: "edit (done)",
      },
      2,
    );
    expect(messages[0]).toMatchObject({ title: "edit (done)" });
  });

  it("keeps rawInput on the tool-call message", () => {
    const messages = applySessionUpdate(
      [],
      {
        sessionUpdate: "tool_call",
        toolCallId: "tc1",
        title: "manage_todo_list",
        rawInput: { operation: "write", todoList: [{ content: "a", status: "pending" }] },
      },
      1,
    );
    const toolCall = messages.find((m) => m.kind === "tool-call");
    if (toolCall?.kind !== "tool-call") throw new Error("no tool-call message");
    expect(toolCall.rawInput).toEqual({
      operation: "write",
      todoList: [{ content: "a", status: "pending" }],
    });
  });

  it("keeps the rawInput from a tool_call_update when the update carries one", () => {
    let messages = applySessionUpdate(
      [],
      { sessionUpdate: "tool_call", toolCallId: "tc1", title: "manage_todo_list" },
      1,
    );
    messages = applySessionUpdate(
      messages,
      {
        sessionUpdate: "tool_call_update",
        toolCallId: "tc1",
        rawInput: { operation: "write", todoList: [{ content: "b", status: "completed" }] },
      },
      2,
    );
    const toolCall = messages.find((m) => m.kind === "tool-call");
    if (toolCall?.kind !== "tool-call") throw new Error("no tool-call message");
    expect(toolCall.rawInput).toEqual({
      operation: "write",
      todoList: [{ content: "b", status: "completed" }],
    });
  });

  it("preserves an earlier rawInput when a later update carries none", () => {
    let messages = applySessionUpdate(
      [],
      {
        sessionUpdate: "tool_call",
        toolCallId: "tc1",
        title: "manage_todo_list",
        rawInput: { operation: "write", todoList: [{ content: "a", status: "pending" }] },
      },
      1,
    );
    messages = applySessionUpdate(
      messages,
      { sessionUpdate: "tool_call_update", toolCallId: "tc1", status: "completed" },
      2,
    );
    const toolCall = messages.find((m) => m.kind === "tool-call");
    if (toolCall?.kind !== "tool-call") throw new Error("no tool-call message");
    expect(toolCall.rawInput).toEqual({
      operation: "write",
      todoList: [{ content: "a", status: "pending" }],
    });
  });

  it("keeps rawOutput on the tool-call message", () => {
    const messages = applySessionUpdate(
      [],
      {
        sessionUpdate: "tool_call",
        toolCallId: "tc1",
        title: "bash",
        rawOutput: { content: [{ type: "text", text: "hello" }] },
      },
      1,
    );
    const toolCall = messages.find((m) => m.kind === "tool-call");
    if (toolCall?.kind !== "tool-call") throw new Error("no tool-call message");
    expect(toolCall.rawOutput).toEqual({ content: [{ type: "text", text: "hello" }] });
  });

  it("keeps the rawOutput from a tool_call_update", () => {
    let messages = applySessionUpdate(
      [],
      { sessionUpdate: "tool_call", toolCallId: "tc1", title: "bash" },
      1,
    );
    messages = applySessionUpdate(
      messages,
      {
        sessionUpdate: "tool_call_update",
        toolCallId: "tc1",
        rawOutput: { content: [{ type: "text", text: "world" }] },
      },
      2,
    );
    const toolCall = messages.find((m) => m.kind === "tool-call");
    if (toolCall?.kind !== "tool-call") throw new Error("no tool-call message");
    expect(toolCall.rawOutput).toEqual({ content: [{ type: "text", text: "world" }] });
  });

  it("preserves an earlier rawOutput when a later update carries none", () => {
    let messages = applySessionUpdate(
      [],
      {
        sessionUpdate: "tool_call",
        toolCallId: "tc1",
        title: "bash",
        rawOutput: { content: [{ type: "text", text: "hello" }] },
      },
      1,
    );
    messages = applySessionUpdate(
      messages,
      { sessionUpdate: "tool_call_update", toolCallId: "tc1", status: "completed" },
      2,
    );
    const toolCall = messages.find((m) => m.kind === "tool-call");
    if (toolCall?.kind !== "tool-call") throw new Error("no tool-call message");
    expect(toolCall.rawOutput).toEqual({ content: [{ type: "text", text: "hello" }] });
  });

  it("stores rawOutput when a tool_call_update arrives for a tool call we never saw", () => {
    const messages = applySessionUpdate(
      [],
      {
        sessionUpdate: "tool_call_update",
        toolCallId: "tc1",
        rawOutput: { content: [{ type: "text", text: "late" }] },
      },
      1,
    );
    const toolCall = messages.find((m) => m.kind === "tool-call");
    if (toolCall?.kind !== "tool-call") throw new Error("no tool-call message");
    expect(toolCall.rawOutput).toEqual({ content: [{ type: "text", text: "late" }] });
  });

  it("extracts a diff from a tool_call's content into a diff message", () => {
    const messages = applySessionUpdate(
      [],
      {
        sessionUpdate: "tool_call",
        toolCallId: "tc1",
        title: "edit",
        content: [
          {
            type: "diff",
            path: "/tmp/x.txt",
            oldText: "a\nb\n",
            newText: "a\nc\n",
          },
        ],
      },
      1,
    );
    const diff = messages.find((m) => m.kind === "diff");
    expect(diff).toBeDefined();
    if (diff?.kind !== "diff") throw new Error("no diff message");
    expect(diff.path).toBe("/tmp/x.txt");
    expect(diff.patch).toContain("-b");
    expect(diff.patch).toContain("+c");
    const toolCall = messages.find((m) => m.kind === "tool-call");
    if (toolCall?.kind !== "tool-call") throw new Error("no tool-call message");
    expect(toolCall.diff?.path).toBe("/tmp/x.txt");
  });

  it("extracts diffs from tool_call_update content", () => {
    let messages = applySessionUpdate(
      [],
      { sessionUpdate: "tool_call", toolCallId: "tc1", title: "edit" },
      1,
    );
    messages = applySessionUpdate(
      messages,
      {
        sessionUpdate: "tool_call_update",
        toolCallId: "tc1",
        content: [
          { type: "diff", path: "/tmp/y.txt", newText: "new\n" },
        ],
      },
      2,
    );
    const diff = messages.find((m) => m.kind === "diff");
    expect(diff).toBeDefined();
    if (diff?.kind !== "diff") throw new Error("no diff message");
    expect(diff.path).toBe("/tmp/y.txt");
    expect(diff.patch).toContain("+new");
  });

  it("ignores unknown update types", () => {
    const messages = applySessionUpdate(
      [],
      { sessionUpdate: "plan", plan: [] } as unknown as AcpSessionUpdate,
      1,
    );
    expect(messages).toHaveLength(0);
  });
});

// (ADR 0048) An Abandoned attempt's reply is RetRACTED by protocol, so the
// Client must erase it. The live reducer APPENDS same-`messageId` chunks (that
// is the welding hazard), so the Retraction removes instead — and it removes
// thought as well as text, because a live thought message carries the bare
// message id (the `#n` suffix exists only in the persisted row key).
describe("applySessionUpdate — message_retracted (ADR 0048)", () => {
  it("removes every message carrying the retracted messageId", () => {
    const before: Message[] = [
      { kind: "user", text: "go", at: 1 },
      { kind: "agent-thought", messageId: "m1", text: "th", at: 2 },
      { kind: "agent-text", messageId: "m1", text: "parti", at: 3 },
    ];
    expect(
      applySessionUpdate(
        before,
        { sessionUpdate: "message_retracted", messageId: "m1" },
        4,
      ),
    ).toEqual([{ kind: "user", text: "go", at: 1 }]);
  });

  it("is silent when nothing was streamed under that messageId", () => {
    // The common pre-stream retry emits a Retraction that matches nothing.
    // SAME reference back, or the batch reducer's `next !== sessionMessages`
    // changed-sentinel would read silence as a change and re-render.
    const before: Message[] = [
      { kind: "agent-text", messageId: "m1", text: "kept", at: 1 },
    ];
    expect(
      applySessionUpdate(
        before,
        { sessionUpdate: "message_retracted", messageId: "m9" },
        2,
      ),
    ).toBe(before);
  });

  it("leaves the discard line and the tool cards alone", () => {
    // The bookkeeping ids are never the abandoned id: `system` is the harness's
    // own line key, `retract:N` is the discard line's unique id (the Retraction
    // frame and its line are separate frames, so the line survives its own
    // erasure), and a tool card is keyed by `toolCallId`, not `messageId`.
    const before: Message[] = [
      {
        kind: "agent-text",
        messageId: "system",
        text: "Retrying (attempt 1/3…)",
        at: 1,
      },
      {
        kind: "agent-text",
        messageId: "retract:1",
        text: "Discarded an incomplete reply",
        at: 2,
      },
      { kind: "tool-call", id: "tc1", title: "bash", status: "pending", at: 3 },
      { kind: "agent-text", messageId: "m1", text: "parti", at: 4 },
    ];
    expect(
      applySessionUpdate(
        before,
        { sessionUpdate: "message_retracted", messageId: "m1" },
        5,
      ),
    ).toEqual([before[0], before[1], before[2]]);
  });

  it("drops only the reply of the incarnation the Retraction names (two lives, the same counter value — ADR 0049)", () => {
    // WHY THIS EXISTS: every other case in this block uses BARE ids, so none of
    // them could tell an exact comparison from a NORMALISED one. Stripping an
    // id's `{stamp}:` prefix (or its `#seg` suffix) before comparing looks
    // harmless against bare ids and is exactly the defect ADR 0049 removes:
    // two Worker lives of one Session both mint `m1`, so a normalising filter
    // erases the PREVIOUS incarnation's answer along with the abandoned reply.
    // ADR 0050 weighed that normalisation and rejected it for the same reason.
    // So: red for any future change that touches an id before comparing it
    // (verified — stripping the stamp in the comparison reddens THIS test).
    const before: Message[] = [
      { kind: "agent-text", messageId: "a3f9c1:m1", text: "old", at: 1 },
      { kind: "agent-text", messageId: "bbbbbb:m1", text: "new", at: 2 },
    ];
    expect(
      applySessionUpdate(
        before,
        { sessionUpdate: "message_retracted", messageId: "bbbbbb:m1" },
        3,
      ),
    ).toEqual([{ kind: "agent-text", messageId: "a3f9c1:m1", text: "old", at: 1 }]);
  });
});

// A Retraction has no row kind of its own: the display store has no DELETE, so
// it OVERWRITES the abandoned rows with empty text (ADR 0048). History must
// therefore hydrate an empty text row as nothing, or the erased reply returns
// as an empty bubble.
describe("rowToMessages — an empty retraction row (ADR 0048)", () => {
  it("hydrates an empty agent-text row as nothing", () => {
    expect(
      rowToMessages(
        msgRow({ kind: "agent-text", messageKey: "m1", payloadJson: '{"text":""}' }),
      ),
    ).toEqual([]);
  });

  it("hydrates an empty agent-thought row as nothing", () => {
    expect(
      rowToMessages(
        msgRow({
          kind: "agent-thought",
          messageKey: "m1#1",
          payloadJson: '{"text":""}',
        }),
      ),
    ).toEqual([]);
  });
});




describe("finalizeSessionMessages (session-closed cleanup)", () => {
  it("marks pending tool calls failed and leaves finished ones alone", () => {
    let messages = applySessionUpdate(
      [],
      { sessionUpdate: "tool_call", toolCallId: "a", title: "a" },
      1,
    );
    messages = applySessionUpdate(
      messages,
      { sessionUpdate: "tool_call_update", toolCallId: "a", status: "completed" },
      2,
    );
    messages = applySessionUpdate(
      messages,
      { sessionUpdate: "tool_call", toolCallId: "b", title: "b" },
      3,
    );
    const finalized = finalizeSessionMessages(messages);
    const a = finalized.find((m) => m.kind === "tool-call" && m.id === "a");
    const b = finalized.find((m) => m.kind === "tool-call" && m.id === "b");
    if (a?.kind !== "tool-call" || b?.kind !== "tool-call")
      throw new Error("missing tool calls");
    expect(a.status).toBe("completed");
    expect(b.status).toBe("failed");
  });
});

describe("discardSessionMessages (ephemeral subagent cleanup)", () => {
  // The store is global — reset the subagent entries and transcripts the
  // previous test may have left behind.
  beforeEach(() => {
    for (const id of Object.keys(useSubagents.getState().entries)) {
      useSubagents.getState().dismiss(id);
    }
    useSessions.setState({ messages: {} });
  });

  it("deletes a closed subagent session's messages (ephemeral: no history to preserve)", () => {
    useSubagents.getState().addSession({
      sessionId: "sub1",
      parentSessionId: "main1",
      agentName: "reviewer",
      task: "review the diff",
      status: "completed",
    });
    const sub: Message[] = [
      { kind: "agent-text", messageId: "m1", text: "hi", at: 1 },
      {
        kind: "tool-call",
        id: "t1",
        title: "Bash",
        status: "pending",
        at: 1,
      },
    ];
    const main: Message[] = [
      { kind: "agent-text", messageId: "m2", text: "main", at: 1 },
    ];
    useSessions.setState({ messages: { sub1: sub, main1: main } });

    useSessions.getState().handleSessionClosed("sub1", "user");
    discardSessionMessages("sub1");
    expect(useSessions.getState().messages["sub1"]).toBeUndefined();
    // The MAIN session's transcript is kept (finalized by
    // `handleSessionClosed`, NOT deleted — its history survives in the
    // database and the in-memory record stays).
    useSessions.getState().handleSessionClosed("main1", "user");
    discardSessionMessages("main1");
    expect(useSessions.getState().messages["main1"]).toEqual(
      finalizeSessionMessages(main),
    );
  });


  it("is a no-op when the subagent has no transcript yet", () => {
    useSubagents.getState().addSession({
      sessionId: "sub1",
      parentSessionId: "main1",
      agentName: "reviewer",
      task: "review the diff",
      status: "running",
    });
    discardSessionMessages("sub1");
    expect(useSessions.getState().messages).toEqual({});
  });

  it("deletes the transcript when the `subagent-closed` path runs `discardSessionMessages` + `markClosed` (the `listenSubagentClosed` handler's call sequence — the discard-before-eviction guarantee)", () => {
    // WHY this exists: `subagent-closed` is the ONLY frame that ever names the
    // end of a child session, so it is the only thing that can free the
    // transcript that child streamed into `messages[childId]`. No
    // `session-closed` carries a child id — its one emitter,
    // `on_session_exited_expected` (`src-tauri/src/agent/session/router.rs`),
    // returns without a `live` entry, and the only insert into `live` is
    // `establish_worker_session` (`src-tauri/src/agent/session/mod.rs`) on the
    // main-session paths — so the `session-closed` handler's own discard is a
    // guard that never fires here, and `markClosed`'s `evictOldestClosed` drops
    // the `SubagentEntry` alone, never `messages`. Without the discard the
    // transcript would outlive every surface that could show it.
    // (Discard must run BEFORE `markClosed`: `markClosed` can evict this entry
    // synchronously — the oldest of 21+ closed entries — and a discard
    // running after would then no-op its guard.)
    useSubagents.getState().addSession({
      sessionId: "sub2",
      parentSessionId: "main1",
      agentName: "reviewer",
      task: "review the diff",
      status: "running",
    });
    // A transcript the child streamed before it died (the shape the
    // `subagent-closed` handler has to clear):
    useSessions.setState({
      messages: {
        sub2: [{ kind: "agent-text", messageId: "m1", text: "partial", at: 1 }],
      },
    });
    // The `listenSubagentClosed` handler's call sequence (App.tsx) —
    // discard FIRST, then `markClosed`:
    discardSessionMessages("sub2");
    useSubagents.getState().markClosed("sub2", "failed", "died");
    expect(useSessions.getState().messages["sub2"]).toBeUndefined();
  });
});

describe("contextUsage (the context-percentage state)", () => {
  // The store is global — reset the maps the previous test may have left
  // behind (and the `afterAll` cleans up AFTER this block, so the next
  // block's assumption of a fresh store holds).
  beforeEach(() => {
    useSessions.setState({ contextUsage: {}, messages: {} });
  });
  afterAll(() => {
    useSessions.setState({ contextUsage: {}, messages: {} });
  });

  it("applySessionUpdates stores a context_usage_update frame per session", () => {
    useSessions
      .getState()
      .applySessionUpdates([
        {
          sessionId: "s1",
          update: {
            sessionUpdate: "context_usage_update",
            usedTokens: 12000,
            windowTokens: 128000,
          },
        },
      ]);
    expect(useSessions.getState().contextUsage["s1"]).toEqual({
      used: 12000,
      window: 128000,
    });
  });

  it("a later frame replaces the earlier one (last-wins)", () => {
    useSessions.getState().applySessionUpdates([
      {
        sessionId: "s1",
        update: {
          sessionUpdate: "context_usage_update",
          usedTokens: 12000,
          windowTokens: 128000,
        },
      },
      {
        sessionId: "s1",
        update: {
          sessionUpdate: "context_usage_update",
          usedTokens: 9000,
          windowTokens: 128000,
        },
      },
    ]);
    expect(useSessions.getState().contextUsage["s1"]).toEqual({
      used: 9000,
      window: 128000,
    });
  });

  it("one frame per session does not clobber another session's entry", () => {
    useSessions.getState().applySessionUpdates([
      {
        sessionId: "s1",
        update: {
          sessionUpdate: "context_usage_update",
          usedTokens: 12000,
          windowTokens: 128000,
        },
      },
      {
        sessionId: "s2",
        update: {
          sessionUpdate: "context_usage_update",
          usedTokens: 3000,
          windowTokens: 64000,
        },
      },
    ]);
    expect(useSessions.getState().contextUsage["s1"]).toEqual({
      used: 12000,
      window: 128000,
    });
    expect(useSessions.getState().contextUsage["s2"]).toEqual({
      used: 3000,
      window: 64000,
    });
  });

  it("a context_usage_update frame does not touch the session's messages", () => {
    useSessions.setState({
      messages: { s1: [{ kind: "agent-text", messageId: "m1", text: "hi", at: 1 }] },
    });
    const before = useSessions.getState().messages["s1"];
    useSessions.getState().applySessionUpdates([
      {
        sessionId: "s1",
        update: {
          sessionUpdate: "context_usage_update",
          usedTokens: 12000,
          windowTokens: 128000,
        },
      },
    ]);
    expect(useSessions.getState().messages["s1"]).toBe(before);
  });

  it("handleSessionClosed KEEPS the session's config options + context usage (a pause, not a discard)", () => {
    useSessions.getState().applySessionUpdates([
      {
        sessionId: "s1",
        update: {
          sessionUpdate: "config_option_update",
          configOptions: [
            {
              id: "model",
              name: "Model",
              type: "select",
              category: "model",
              currentValue: "tama/m1",
              options: [{ value: "tama/m1", name: "m1" }],
            },
          ],
        },
      },
      {
        sessionId: "s1",
        update: {
          sessionUpdate: "context_usage_update",
          usedTokens: 12000,
          windowTokens: 128000,
        },
      },
    ]);
    useSessions.getState().handleSessionClosed("s1", "user");
    // A close is a PAUSE: the last known values STAY (the stored session's
    // bottom bar is populated — and since #154 its selectors are ENABLED, not
    // disabled, because `set_config_option` persists without a Worker; a
    // resume's `config_option_update` / `context_usage_update` frames
    // refresh them).
    expect(useSessions.getState().contextUsage["s1"]).toEqual({
      used: 12000,
      window: 128000,
    });
    expect(useSessions.getState().configOptions["s1"]?.[0]?.id).toBe("model");
  });
});

/**
 * The cost figure a session accumulated DURING this app run must survive its
 * close — the same retention the two tests above pin for `configOptions` and
 * `contextUsage`, and for the same reason: the row the session is filed into is
 * what `lib/sessionCost.ts`'s `costUsdOf` falls back to once the live
 * accumulator is gone, and `SidePane` keeps rendering the cost line after a
 * close.
 *
 * The two maps above live in THIS store, so `handleSessionClosed` keeps them by
 * simply not touching them. Cost does not: it lives in `useInteractive.cost`,
 * and `store/sessionLifecycle.ts`'s `onSessionClosed` calls `dismissSession`,
 * which DELETES the entry, before `handleSessionClosed` files the row. The
 * figure therefore has to be captured before the dismiss and handed to the
 * reducer — which is what these tests drive, through the real `onSessionClosed`
 * so the dismiss-then-file ORDER is under test and not just the reducer's
 * arithmetic.
 */
describe("closing a session in this app run carries its cost figure onto the filed row (#105)", () => {
  beforeEach(() => resetStores());
  afterEach(() => resetStores());

  const filedRow = (sessionId: string): SessionInfo | undefined =>
    useSessions.getState().historySessions.find((s) => s.sessionId === sessionId);

  it("onSessionClosed files the session into historySessions carrying this run's costUsd", () => {
    // A session STARTED this run: its row carries no `costUsd` at all (the
    // fresh `start_session` reply has none), so the run's figure exists ONLY in
    // `useInteractive.cost` — the map the close dismisses.
    useSessions.setState({ sessions: [info("s1", "/x")] });
    useInteractive.getState().applyCost("s1", { costUsd: 0.42 });

    onSessionClosed("s1", "user");

    expect(filedRow("s1")?.costUsd).toBe(0.42);
  });

  it("a close with NO live cost entry files the row UNCHANGED (no `costUsd: undefined` key appears)", () => {
    // The guard is about the SHAPE THIS SIDE produces: a bare carry would
    // introduce a `costUsd` key holding `undefined`, and nothing else carries
    // that — a missing figure crosses IPC PRESENT and null (`cost_usd` is an
    // `Option<f64>` with `#[serde(default)]` and NO `skip_serializing_if`,
    // pinned in `src-tauri/src/agent/session/mod.rs`), and `makeSessionRow`
    // models no-figure as `null` or as no key, never as `undefined`. Hence the
    // guarded spread rather than a bare `{ ...closedInfo, costUsd: closedCost }`.
    const row = info("s1", "/x");
    useSessions.setState({ sessions: [row] });

    onSessionClosed("s1", "user");

    const filed = filedRow("s1");
    expect(filed).toBeDefined();
    expect("costUsd" in (filed as SessionInfo)).toBe(false);
    expect(filed).toEqual(row);
  });

  it("a close with no live figure KEEPS a resume-time `costUsd` already on the row (an absent run figure is not a wipe)", () => {
    useSessions.setState({
      sessions: [{ ...info("s1", "/x"), costUsd: 0.1 }],
    });

    onSessionClosed("s1", "user");

    expect(filedRow("s1")?.costUsd).toBe(0.1);
  });

  it("a closing ARCHIVED session's row in archivedSessions carries this run's costUsd too", () => {
    // The archived branch has the same staleness, and it is WORSE: the row is
    // never moved at all, so it keeps whatever `costUsd` the boot-time read put
    // on it while the run's figure dies with the dismissed map.
    useSessions.setState({
      sessions: [info("s1", "/x")],
      archivedSessions: [{ ...info("s1", "/x"), archived: true }],
    });
    useInteractive.getState().applyCost("s1", { costUsd: 0.42 });

    onSessionClosed("s1", "user");

    const st = useSessions.getState();
    expect(st.historySessions.map((s) => s.sessionId)).not.toContain("s1");
    expect(
      st.archivedSessions.find((s) => s.sessionId === "s1")?.costUsd,
    ).toBe(0.42);
  });

  it("an archived close with NO live figure leaves archivedSessions byte-for-byte unchanged", () => {
    // No run figure ⇒ no copy, no key: the untouched list keeps its reference,
    // which is what the reducer's `state.historySessions` passthrough already
    // guarantees for the other list.
    const archivedRow = { ...info("s1", "/x"), archived: true };
    useSessions.setState({
      sessions: [info("s1", "/x")],
      archivedSessions: [archivedRow],
    });

    onSessionClosed("s1", "user");

    const st = useSessions.getState();
    expect(st.archivedSessions).toEqual([archivedRow]);
    expect(st.archivedSessions[0]).toBe(archivedRow);
    expect("costUsd" in (st.archivedSessions[0] as SessionInfo)).toBe(false);
  });
});

describe("compacting (the working indicator's compaction state)", () => {
  // The store is global — reset the maps the previous test may have left
  // behind (and the `afterAll` cleans up AFTER this block, so the next
  // block's assumption of a fresh store holds).
  beforeEach(() => {
    useSessions.setState({
      compacting: {},
      contextUsage: {},
      messages: {},
      stalled: {},
    });
  });
  afterAll(() => {
    useSessions.setState({
      compacting: {},
      contextUsage: {},
      messages: {},
      stalled: {},
    });
  });

  const active = (reason: CompactionReason): AcpSessionUpdate => ({
    sessionUpdate: "compaction_update",
    active: true,
    reason,
  });
  const settled = (reason: CompactionReason): AcpSessionUpdate => ({
    sessionUpdate: "compaction_update",
    active: false,
    reason,
  });

  it("applySessionUpdates records the reason on an active frame", () => {
    useSessions
      .getState()
      .applySessionUpdates([{ sessionId: "s1", update: active("manual") }]);
    expect(useSessions.getState().compacting["s1"]).toBe("manual");
  });

  it("all three reasons are stored verbatim (the indicator's label is reason-independent, the state is not)", () => {
    for (const reason of ["manual", "threshold", "overflow"] as const) {
      useSessions
        .getState()
        .applySessionUpdates([{ sessionId: "s1", update: active(reason) }]);
      expect(useSessions.getState().compacting["s1"]).toBe(reason);
    }
  });

  it("an inactive frame clears it (any outcome ends the indicator)", () => {
    useSessions
      .getState()
      .applySessionUpdates([{ sessionId: "s1", update: active("overflow") }]);
    useSessions
      .getState()
      .applySessionUpdates([{ sessionId: "s1", update: settled("overflow") }]);
    expect(useSessions.getState().compacting["s1"]).toBeUndefined();
  });

  it("a batch carrying ONLY a compaction_update still updates the store (the changed sentinel)", () => {
    // The batch reducer ENDS with an early `return state` when nothing
    // changed. A compaction frame carries no message content and touches no
    // config/context, so without its OWN sentinel this update would be
    // silently dropped and the indicator would never appear.
    const before = useSessions.getState();
    useSessions
      .getState()
      .applySessionUpdates([{ sessionId: "s1", update: active("manual") }]);
    expect(useSessions.getState()).not.toBe(before);
    expect(useSessions.getState().compacting["s1"]).toBe("manual");
  });

  it("a coalescing batch (active then inactive in ONE frame) leaves it cleared (last-wins is deliberate)", () => {
    // A `Skipped` compaction emits both frames back-to-back, so they can
    // land in the SAME rAF batch. Last-wins within the batch is what makes
    // the indicator blink out instead of pinning on forever.
    useSessions.getState().applySessionUpdates([
      { sessionId: "s1", update: active("threshold") },
      { sessionId: "s1", update: settled("threshold") },
    ]);
    expect(useSessions.getState().compacting["s1"]).toBeUndefined();
  });

  it("one session's frame does not touch another session's entry", () => {
    useSessions
      .getState()
      .applySessionUpdates([{ sessionId: "s1", update: active("manual") }]);
    useSessions
      .getState()
      .applySessionUpdates([{ sessionId: "s2", update: active("overflow") }]);
    expect(useSessions.getState().compacting["s1"]).toBe("manual");
    expect(useSessions.getState().compacting["s2"]).toBe("overflow");
    useSessions
      .getState()
      .applySessionUpdates([{ sessionId: "s2", update: settled("overflow") }]);
    expect(useSessions.getState().compacting["s1"]).toBe("manual");
    expect(useSessions.getState().compacting["s2"]).toBeUndefined();
  });

  it("the single-frame action sets and clears it too (every frame reaches the frontend through one of the two)", () => {
    useSessions.getState().applySessionUpdate("s1", active("threshold"));
    expect(useSessions.getState().compacting["s1"]).toBe("threshold");
    useSessions.getState().applySessionUpdate("s1", settled("threshold"));
    expect(useSessions.getState().compacting["s1"]).toBeUndefined();
  });

  it("a compaction frame adds no message to the transcript", () => {
    useSessions.setState({
      messages: { s1: [{ kind: "agent-text", messageId: "m1", text: "hi", at: 1 }] },
    });
    const before = useSessions.getState().messages["s1"];
    useSessions
      .getState()
      .applySessionUpdates([{ sessionId: "s1", update: active("manual") }]);
    expect(useSessions.getState().messages["s1"]).toBe(before);
  });

  /**
   * The reducer's weld rule, still load-bearing — and now a rule a compaction
   * does NOT participate in.
   *
   * Every `system_chunk` carries `messageId: "system"`, and this reducer APPENDS
   * same-`messageId` chunks with NO separator, so two one-liners in one batch
   * render as a single bubble. That is why `normalize` has never emitted a pair
   * of them for one event; it is pinned HERE because the frame-level Rust test
   * inspects each frame alone and cannot see the weld.
   *
   * It used to be pinned with the compaction's own two lines. Issue #90 turned a
   * compaction into a tool card, so those lines are gone — and with them the
   * repeated-compaction weld they could not prevent: every compaction of a
   * session shared the `system` key, so a real database read
   * `Compacting context…Compaction finishedCompacting context…Compaction
   * finishedCompaction failed: …` as ONE bubble. The rule below still governs the
   * one-liners that remain (the retry line, the retraction line).
   */
  it("same-messageId one-liners weld, which is why a compaction no longer emits them", () => {
    const failure =
      "Context overflow: not enough older context to compact — try a larger-context model.";
    const systemLine = (text: string): AcpSessionUpdate => ({
      sessionUpdate: "agent_message_chunk",
      messageId: "system",
      content: { type: "text", text },
    });

    // The hazard this reducer-level pin exists for: two `agent_message_chunk`s
    // sharing a `messageId` weld into ONE bubble, no separator. `"system"` is a
    // synthetic id here, reproducing the historical welded row — since
    // `archimedes-codes-harness` 0.5.0 (fulcrum PR #33) each one-liner mints its own
    // `{stamp}:notice:N`, so no two of them share a key any more.
    const welded = applySessionUpdate(
      applySessionUpdate([], systemLine("Retrying (attempt 1/3…)"), 1),
      systemLine(`Compaction failed: ${failure}`),
      1,
    );
    expect(welded).toHaveLength(1);
    expect((welded[0] as Extract<Message, { kind: "agent-text" }>).text).toContain(
      "…)Compaction failed",
    );

    // And the reason the compaction stopped taking part in it: its frames are a
    // card, so a failed compaction lands as ONE tool-call message and never
    // touches the `system` key at all.
    useSessions.getState().applySessionUpdates([
      {
        sessionId: "s1",
        update: {
          sessionUpdate: "tool_call",
          toolCallId: "t:compact:1",
          title: "compaction",
          status: "in_progress",
          rawInput: { reason: "overflow" },
        },
      },
      {
        sessionId: "s1",
        update: {
          sessionUpdate: "tool_call_update",
          toolCallId: "t:compact:1",
          status: "failed",
          rawOutput: { content: [{ type: "text", text: failure }], details: { error: failure } },
        },
      },
      { sessionId: "s1", update: settled("overflow") },
    ]);
    const messages = useSessions.getState().messages["s1"] ?? [];
    const cards = messages.filter(
      (m): m is Extract<Message, { kind: "tool-call" }> => m.kind === "tool-call",
    );
    expect(cards).toHaveLength(1);
    expect(cards[0].status).toBe("failed");
    expect(cards[0].title).toBe("compaction");
    // The failure text survives on the card's output (what the expanded body shows).
    expect(JSON.stringify(cards[0].rawOutput)).toContain(failure);
    // No agent-text bubble was created, and the state frame added nothing.
    expect(messages).toHaveLength(1);
  });

  it("markStalled clears it (a stalled session can no longer end its own compaction)", () => {
    useSessions
      .getState()
      .applySessionUpdates([{ sessionId: "s1", update: active("manual") }]);
    useSessions.getState().markStalled("s1", 123, null);
    expect(useSessions.getState().compacting["s1"]).toBeUndefined();
  });

  it("an active frame that was still in flight when the Worker crashed does NOT re-lock it", () => {
    // The race: `App.tsx` coalesces `session-update` frames into ONE store
    // write per animation frame, while the `session-stalled` event is applied
    // immediately. So a frame that arrived BEFORE the crash is applied AFTER
    // `markStalled` cleared the entry — and with a dead Worker there is no
    // closing frame coming, so the indicator spins on and the composer stays
    // locked on a session that can never compact again. An ACTIVE frame for a
    // stalled session is therefore stale by construction.
    useSessions.getState().markStalled("s1", 123, "boom");
    useSessions
      .getState()
      .applySessionUpdates([{ sessionId: "s1", update: active("manual") }]);
    expect(useSessions.getState().compacting["s1"]).toBeUndefined();
    // The single-frame form takes the same rule (every frame reaches the
    // frontend through one of the two).
    useSessions.getState().applySessionUpdate("s1", active("manual"));
    expect(useSessions.getState().compacting["s1"]).toBeUndefined();
    // Clearing is never harmful, so an INACTIVE frame is still applied.
    useSessions
      .getState()
      .applySessionUpdates([{ sessionId: "s1", update: settled("manual") }]);
    expect(useSessions.getState().compacting["s1"]).toBeUndefined();
    // A RESUMED session (the stall cleared) compacts normally again — the guard
    // is about the crash, not about the reason.
    useSessions.setState({ stalled: { s1: undefined } });
    useSessions
      .getState()
      .applySessionUpdates([{ sessionId: "s1", update: active("manual") }]);
    expect(useSessions.getState().compacting["s1"]).toBe("manual");
  });

  it("handleSessionClosed clears it, but KEEPS the context usage (unchanged invariant)", () => {
    useSessions.getState().applySessionUpdates([
      { sessionId: "s1", update: active("manual") },
      {
        sessionId: "s1",
        update: {
          sessionUpdate: "context_usage_update",
          usedTokens: 12000,
          windowTokens: 128000,
        },
      },
    ]);
    useSessions.getState().handleSessionClosed("s1", "user");
    expect(useSessions.getState().compacting["s1"]).toBeUndefined();
    expect(useSessions.getState().contextUsage["s1"]).toEqual({
      used: 12000,
      window: 128000,
    });
  });
});

describe("addSystemLine (a Client-local line in the transcript, ADR 0044)", () => {
  beforeEach(() => {
    useSessions.setState({ messages: { s1: [] }, inTurn: {} });
  });
  // The store is a module singleton and this file has NO global reset, so a
  // block that leaves rows behind would leak them into whichever describe
  // follows (the next one counts messages from zero). Clean up after.
  afterEach(() => {
    useSessions.setState({ messages: {}, inTurn: {} });
  });

  it("appends ONE agent-text message carrying the text", () => {
    useSessions.getState().addSystemLine("s1", "Nothing to compact — this session is not open.");
    const messages = useSessions.getState().messages["s1"];
    expect(messages).toHaveLength(1);
    expect(messages[0]).toMatchObject({
      kind: "agent-text",
      text: "Nothing to compact — this session is not open.",
    });
  });

  it("gives the line a Client-owned messageId, never the harness's `system` key", () => {
    useSessions.getState().addSystemLine("s1", "one");
    const [msg] = useSessions.getState().messages["s1"];
    expect(msg?.kind).toBe("agent-text");
    // `case "agent_message_chunk"` APPENDS to a trailing agent-text that carries
    // the SAME `messageId`, with NO separator. Reusing the harness's `"system"`
    // id would therefore weld two Client lines — or a Client line onto a real
    // harness system message — into one run-on bubble.
    expect(msg?.kind === "agent-text" ? msg.messageId : "").toMatch(/^client:/);
    expect(msg?.kind === "agent-text" ? msg.messageId : "").not.toBe("system");
  });

  it("two calls are TWO bubbles with DIFFERENT messageIds (no welding)", () => {
    useSessions.getState().addSystemLine("s1", "first");
    useSessions.getState().addSystemLine("s1", "second");
    const messages = useSessions.getState().messages["s1"];
    expect(messages).toHaveLength(2);
    const ids = messages.map((m) => (m.kind === "agent-text" ? m.messageId : ""));
    expect(ids[0]).not.toBe(ids[1]);
    expect(messages.map((m) => (m.kind === "agent-text" ? m.text : ""))).toEqual([
      "first",
      "second",
    ]);
  });

  it("does not weld onto a trailing agent-text the harness itself emitted", () => {
    useSessions
      .getState()
      .applySessionUpdate("s1", chunk("m1", "the agent's own answer"));
    useSessions.getState().addSystemLine("s1", "a client line");
    const messages = useSessions.getState().messages["s1"];
    expect(messages).toHaveLength(2);
    expect(messages[1]).toMatchObject({ kind: "agent-text", text: "a client line" });
  });

  it("adds no user message and starts no turn (a command is not a prompt)", () => {
    useSessions.getState().addSystemLine("s1", "a client line");
    expect(
      useSessions.getState().messages["s1"].some((m) => m.kind === "user"),
    ).toBe(false);
    expect(useSessions.getState().inTurn["s1"]).toBeUndefined();
  });
});

describe("a **Flush** interleaving a streaming answer (the prompt-queue race)", () => {
  const chunk = (messageId: string, text: string): AcpSessionUpdate =>
    ({
      sessionUpdate: "agent_message_chunk",
      messageId,
      content: { type: "text", text },
    }) as AcpSessionUpdate;

  // `useSessions` is a module singleton and this file has no global reset, so
  // the block cleans up AFTER itself as well as before: leaving `s1` populated
  // here leaks into the attachment tests below (each pins `messages.s1` length
  // as its own first assertion).
  const isolated = () => useSessions.setState({ messages: {}, inTurn: {} });
  beforeEach(isolated);
  afterEach(isolated);

  it("keeps the answer in ONE band when the queue's user row lands mid-stream", () => {
    // The exact sequence the queue produces: turn 1 is settling, its last chunk
    // is still in flight, and the settle edge fires a **Flush**, whose
    // `addUserMessage` lands BEFORE that chunk is applied.
    useSessions.setState({ messages: { s1: [] } });
    const s = () => useSessions.getState();
    s().applySessionUpdate("s1", chunk("m1", "Point me at the real thing — "));
    s().beginTurn("s1");
    s().turnCompleted("s1", "end_turn");
    // the **Flush**'s user row:
    s().addUserMessage("s1", "dogs!!!!");
    // …then the tail of the answer that just settled arrives:
    s().applySessionUpdate("s1", chunk("m1", "a file, or the ADR for the film"));

    const rows = s().messages["s1"];
    // ONE agent band, not two. The second one wore `bg-composer` and read as a
    // prompt the user never typed.
    expect(rows.map((m) => m.kind)).toEqual(["agent-text", "user"]);
    expect(rows[0]).toMatchObject({ kind: "agent-text", messageId: "m1" });
    expect((rows[0] as { text: string }).text).toBe(
      "Point me at the real thing — a file, or the ADR for the film",
    );
    // The user's own prompt keeps its place — the transcript never reorders a
    // prompt backwards to accommodate a late chunk.
    expect(rows[1]).toMatchObject({ kind: "user", text: "dogs!!!!" });
  });
});

describe("user message with image attachments", () => {
  it("(a) stores a user message with image attachments", () => {
    useSessions.getState().addUserMessage("s1", "hi", [{ name: "a.png", mimeType: "image/png", sizeBytes: 3, data: "QUJD" }]);
    const messages = useSessions.getState().messages["s1"];
    expect(messages).toHaveLength(1);
    expect(messages[0]).toMatchObject({
      kind: "user",
      text: "hi",
      images: [{ name: "a.png", mimeType: "image/png", sizeBytes: 3, data: "QUJD" }],
    });
  });

  it("(b) stores a user message without images without the key", () => {
    // Reset messages for this test
    useSessions.setState({ messages: { s1: [] } });
    useSessions.getState().addUserMessage("s1", "hi");
    const messages = useSessions.getState().messages["s1"];
    expect(messages).toHaveLength(1);
    expect("images" in messages[0]).toBe(false);
  });

  it("(b2) omits the images key when an empty array is passed", () => {
    useSessions.setState({ messages: { s1: [] } });
    useSessions.getState().addUserMessage("s1", "hi", []);
    const messages = useSessions.getState().messages["s1"];
    expect(messages).toHaveLength(1);
    expect("images" in messages[0]).toBe(false);
  });

  it("(c) hydrates a user row with image attachments (round-trip)", () => {
    const payload = JSON.stringify({
      text: "old",
      images: [{ name: "a.png", mimeType: "image/png", sizeBytes: 3, data: "QUJD" }],
    });
    const [msg] = rowToMessages(msgRow({ kind: "user", payloadJson: payload }));
    expect(msg).toMatchObject({
      kind: "user",
      text: "old",
      images: [{ name: "a.png", mimeType: "image/png", sizeBytes: 3, data: "QUJD" }],
    });
  });

  it("(d) hydrates a user row without images", () => {
    const payload = JSON.stringify({ text: "old" });
    const [msg] = rowToMessages(msgRow({ kind: "user", payloadJson: payload }));
    expect(msg).toMatchObject({ kind: "user", text: "old" });
    expect("images" in msg).toBe(false);
  });

  it("(e) drops malformed image entries during hydration", () => {
    const payload = JSON.stringify({
      text: "x",
      images: [{ data: 42 }, { name: "a.png", mimeType: "image/png", sizeBytes: 3, data: "QUJD" }],
    });
    const [msg] = rowToMessages(msgRow({ kind: "user", payloadJson: payload }));
    expect(msg).toMatchObject({
      kind: "user",
      text: "x",
      images: [{ name: "a.png", mimeType: "image/png", sizeBytes: 3, data: "QUJD" }],
    });
  });
});

describe("rowToMessages (history replay from the database)", () => {
  const row = (
    overrides: Partial<MessageRow> & { kind: MessageRow["kind"] },
  ): MessageRow => ({
    id: 1,
    sessionId: "s1",
    messageKey: null,
    payloadJson: "{}",
    createdAt: 1000,
    ...overrides,
  });

  it("maps a user row to a user message", () => {
    const [msg] = rowToMessages(
      row({ kind: "user", payloadJson: JSON.stringify({ text: "hi" }) }),
    );
    expect(msg).toEqual({ kind: "user", text: "hi", at: 1000 });
  });

  it("maps an agent-text row to an agent-text message with its messageId", () => {
    const [msg] = rowToMessages(
      row({
        kind: "agent-text",
        messageKey: "m1",
        payloadJson: JSON.stringify({ text: "hello world" }),
      }),
    );
    expect(msg).toEqual({
      kind: "agent-text",
      messageId: "m1",
      text: "hello world",
      at: 1000,
    });
  });

  it("maps a tool-call row to a tool-call message plus its diff messages", () => {
    const messages = rowToMessages(
      row({
        kind: "tool-call",
        messageKey: "tc1",
        payloadJson: JSON.stringify({
          toolCallId: "tc1",
          title: "edit file",
          status: "completed",
          content: [
            { type: "diff", path: "/tmp/x.txt", oldText: "a\n", newText: "b\n" },
          ],
        }),
      }),
    );
    expect(messages).toHaveLength(2);
    expect(messages[0]).toMatchObject({
      kind: "tool-call",
      id: "tc1",
      title: "edit file",
      status: "completed",
    });
    const diff = messages.find((m) => m.kind === "diff");
    if (!diff || diff.kind !== "diff") throw new Error("no diff message");
    expect(diff.path).toBe("/tmp/x.txt");
    expect(diff.patch).toContain("+b");
  });

  it("maps a tool-call row's rawInput onto the message", () => {
    const [msg] = rowToMessages(
      row({
        kind: "tool-call",
        messageKey: "tc1",
        payloadJson: JSON.stringify({
          toolCallId: "tc1",
          title: "manage_todo_list",
          status: "completed",
          rawInput: { operation: "write", todoList: [{ content: "a", status: "pending" }] },
        }),
      }),
    );
    if (msg?.kind !== "tool-call") throw new Error("no tool-call message");
    expect(msg.rawInput).toEqual({
      operation: "write",
      todoList: [{ content: "a", status: "pending" }],
    });
  });

  it("maps a tool-call row's rawOutput onto the message", () => {
    const [msg] = rowToMessages(
      row({
        kind: "tool-call",
        messageKey: "tc1",
        payloadJson: JSON.stringify({
          toolCallId: "tc1",
          title: "bash",
          status: "completed",
          rawOutput: { content: [{ type: "text", text: "done" }] },
        }),
      }),
    );
    if (msg?.kind !== "tool-call") throw new Error("no tool-call message");
    expect(msg.rawOutput).toEqual({ content: [{ type: "text", text: "done" }] });
  });

  it("ignores rows with unparseable payloads or unknown kinds", () => {
    expect(
      rowToMessages(row({ kind: "user", payloadJson: "not json" })),
    ).toHaveLength(0);
    expect(rowToMessages(row({ kind: "mystery" }))).toHaveLength(0);
  });
});

describe("configOptions state", () => {
  beforeEach(() => {
    useSessions.setState({
      sessions: [],
      historySessions: [],
      activeSessionId: null,
      messages: {},
      configOptions: {},
    });
  });

  it("seeds configOptions from a started session's SessionInfo (and not when absent)", () => {
    useSessions.getState().addSession({
      sessionId: "s1",
      cwd: "/x",
      capabilities: {},
      archived: false,
      configOptions: [{ id: "model", name: "Model", type: "select", currentValue: "gpt-4" }],
    });
    expect(useSessions.getState().configOptions.s1).toEqual([
      { id: "model", name: "Model", type: "select", currentValue: "gpt-4" },
    ]);

    useSessions.getState().addSession({
      sessionId: "s2",
      cwd: "/x",
      capabilities: {},
      archived: false,
    });
    expect("s2" in useSessions.getState().configOptions).toBe(false);
  });

  it("seeds configOptions from a resumed session's SessionInfo", async () => {
    useSessions.setState({
      historySessions: [
        { sessionId: "s1", cwd: "/x", capabilities: {}, archived: false },
      ],
    });
    await useSessions.getState().resumeSession("s1");
    expect(useSessions.getState().configOptions.s1).toEqual([
      { id: "model", name: "Model", type: "select", currentValue: "gpt-4" },
    ]);
  });

  it("replaces a session's configOptions on a config_option_update update", () => {
    useSessions.getState().applyConfigOptions("s1", [
      { id: "model", name: "Model", type: "select", currentValue: "gpt-3.5" },
    ]);
    useSessions.getState().applySessionUpdate("s1", {
      sessionUpdate: "config_option_update",
      configOptions: [
        { id: "model", name: "Model", type: "select", currentValue: "gpt-4" },
      ],
    });
    expect(useSessions.getState().configOptions.s1).toEqual([
      { id: "model", name: "Model", type: "select", currentValue: "gpt-4" },
    ]);

    // Non-config update should not change it
    useSessions.getState().applySessionUpdate("s1", {
      sessionUpdate: "agent_message_chunk",
      content: { type: "text", text: "hi" },
    });
    expect(useSessions.getState().configOptions.s1).toEqual([
      { id: "model", name: "Model", type: "select", currentValue: "gpt-4" },
    ]);
  });

  it("replaces a session's configOptions via applyConfigOptions", () => {
    useSessions.getState().applyConfigOptions("s1", [
      { id: "model", name: "Model", type: "select", currentValue: "gpt-3.5" },
    ]);
    useSessions.getState().applyConfigOptions("s1", [
      { id: "model", name: "Model", type: "select", currentValue: "gpt-4" },
    ]);
    expect(useSessions.getState().configOptions.s1).toEqual([
      { id: "model", name: "Model", type: "select", currentValue: "gpt-4" },
    ]);
  });

  /**
   * TRAP 3 (#105): the accumulator restarts at zero, the stored row does not.
   *
   * `dismissSession` drops `useInteractive.cost[id]` on close, so a resumed
   * session would otherwise show NOTHING until its next frame arrives.
   * `resumeSession` therefore mirrors the `configOptions` seeding two tests
   * above and hands the row's `costUsd` to `seedCostFromRow`, which writes the
   * key DIRECTLY (never `applyCost`, which also writes the four TOKEN fields —
   * and tokens are never persisted).
   *
   * Fulcrum T2 moved WHERE the arithmetic lives, and this test reads the totals
   * contract now (the same rewrite already made in the owned
   * `interactive.test.ts`'s `seedCostFromRow` block). The store used to be the
   * accumulator, so the frame after a seed had to ADD to it and `0.6` was only
   * reachable by summing `0.5 + 0.1`. The emitter (`AgentLoop::cost_acc`,
   * seeded from the SAME row through `StartEnv.cost_usd`) is the accumulator
   * now and `combineSessionCost` is last-frame-wins, so the frame a resumed
   * session receives ALREADY carries `0.5 + 0.1 = 0.6` — that total is what is
   * applied below, and the entry must read it whole.
   *
   * Both cases `resetStores()` first: this `describe` has no reset of its own, so
   * without it the case below would inherit whatever `cost` a previous test left
   * under `s1` and pass for the wrong reason.
   */
  it("seeds the cost accumulator from a resumed session's SessionInfo (#105)", async () => {
    resetStores();
    vi.mocked(resumeSession).mockResolvedValueOnce({
      sessionId: "s1",
      cwd: "/x",
      capabilities: {},
      archived: false,
      costUsd: 0.5,
    });
    useSessions.setState({
      historySessions: [info("s1", "/x")],
    });

    await useSessions.getState().resumeSession("s1");

    const entry = useInteractive.getState().cost["s1"] as {
      costUsd: number | null;
    };
    // The gap the seed exists to cover: the stored figure is on screen BEFORE
    // the resumed session's first frame arrives.
    expect(entry.costUsd).toBe(0.5);
    // The next frame carries the session's TOTAL — the Rust loop added its own
    // call to the same row this seed came from, so the frame states 0.6 and the
    // store takes its word. Under the retired summing store this frame would
    // have had to carry `0.1`.
    useInteractive.getState().applyCost("s1", { costUsd: 0.6 });
    expect(
      (useInteractive.getState().cost["s1"] as { costUsd: number | null })
        .costUsd,
    ).toBeCloseTo(0.6, 10);
    // The absence pin: `1.1` is `0.5 + 0.6` — what a SUMMING reducer would
    // manufacture by adding a total on top of a seeded total. It is the exact
    // double count Fulcrum T2 exists to make impossible, so it stays asserted
    // alongside the positive value: a reducer that drifts back to addition
    // reddens here, and `pnpm test` fails on this file for it.
    expect(
      (useInteractive.getState().cost["s1"] as { costUsd: number | null })
        .costUsd,
    ).not.toBeCloseTo(1.1, 10);
    resetStores();
  });

  it("seeds NO cost entry for a resumed session whose row never reported one (#105)", async () => {
    resetStores();
    vi.mocked(resumeSession).mockResolvedValueOnce({
      sessionId: "s1",
      cwd: "/x",
      capabilities: {},
      archived: false,
    });
    useSessions.setState({
      historySessions: [info("s1", "/x")],
    });

    await useSessions.getState().resumeSession("s1");

    // No entry at all — and that is load-bearing, not tidiness. An entry holding
    // `costUsd: null` reads as a REPORT ("live, reporting nothing") to
    // `costUsdOf`, which would then suppress a figure the row does hold.
    expect("s1" in useInteractive.getState().cost).toBe(false);
    resetStores();
  });

});

describe("applySessionUpdates (batch)", () => {
  // A local agent at xhigh thinking emits ~1000 `session-update` events/sec.
  // The listener coalesces them into one batch per frame; the batch must
  // apply them in ONE `setState` (one React render per frame, not one per
  // event) or the webview main thread stays saturated and the UI renders
  // at ~1fps.
  const thought = (text: string): AcpSessionUpdate => ({
    sessionUpdate: "agent_thought_chunk",
    content: { type: "text", text },
  });

  it("applies a burst of updates for one session in a single store update", () => {
    useSessions.getState().addSession(info("s1", "/x"));
    let notifications = 0;
    const unsub = useSessions.subscribe(() => {
      notifications += 1;
    });

    useSessions
      .getState()
      .applySessionUpdates([
        { sessionId: "s1", update: thought("a") },
        { sessionId: "s1", update: thought("b") },
        { sessionId: "s1", update: thought("c") },
      ]);
    unsub();

    expect(notifications).toBe(1);
    const messages = useSessions.getState().messages.s1;
    expect(messages).toHaveLength(1);
    expect(messages[0]).toMatchObject({
      kind: "agent-thought",
      text: "abc",
    });
  });

  it("updates several sessions in the same single store update", () => {
    useSessions.getState().addSession(info("s1", "/x"));
    useSessions.getState().addSession(info("s2", "/y"));
    let notifications = 0;
    const unsub = useSessions.subscribe(() => {
      notifications += 1;
    });

    useSessions
      .getState()
      .applySessionUpdates([
        { sessionId: "s1", update: thought("one") },
        { sessionId: "s2", update: thought("two") },
      ]);
    unsub();

    expect(notifications).toBe(1);
    expect((useSessions.getState().messages.s1[0] as { text: string }).text).toBe("one");
    expect((useSessions.getState().messages.s2[0] as { text: string }).text).toBe("two");
  });

  it("keeps the config_option_update side effect inside a batch", () => {
    useSessions.getState().addSession(info("s1", "/x"));
    useSessions
      .getState()
      .applySessionUpdates([
        {
          sessionId: "s1",
          update: {
            sessionUpdate: "config_option_update",
            configOptions: [
              { id: "model", name: "Model", type: "select", currentValue: "m1" },
            ],
          },
        },
        { sessionId: "s1", update: thought("after") },
      ]);

    expect(useSessions.getState().configOptions.s1).toEqual([
      { id: "model", name: "Model", type: "select", currentValue: "m1" },
    ]);
    // A `config_option_update` is ignored by the reducer (no message), but
    // it still updated `configOptions` — the batch applied it in order.
    expect((useSessions.getState().messages.s1[0] as { text: string }).text).toBe("after");
  });

  it("does not notify when the batch is a no-op", () => {
    useSessions.getState().addSession(info("s1", "/x"));
    const before = useSessions.getState();
    let notifications = 0;
    const unsub = useSessions.subscribe(() => {
      notifications += 1;
    });

    // Empty chunks are dropped by the reducer (same reference returned),
    // and unknown types fall through to `default` — the batch must not
    // notify at all (same state object back, no render).
    useSessions
      .getState()
      .applySessionUpdates([
        { sessionId: "s1", update: thought("") },
        { sessionId: "s1", update: { sessionUpdate: "some_future_type" } as unknown as AcpSessionUpdate },
      ]);
    unsub();

    expect(notifications).toBe(0);
    expect(useSessions.getState()).toBe(before);
  });
});

describe("resumeSession (history reload race)", () => {
  beforeEach(() => {
    useSessions.setState({
      sessions: [],
      historySessions: [],
      activeSessionId: null,
      messages: {},
      history: {},
      configOptions: {},
    });
  });

  it("does not wipe a user message added while the history reload is in flight (merge, not overwrite)", async () => {
    useSessions.setState({
      activeSessionId: "s1",
      historySessions: [
        {
          sessionId: "s1",
          cwd: "/x",
          capabilities: { loadSession: true },
          archived: false,
        },
      ],
      messages: {
        s1: [
          { kind: "user", text: "one", at: 1 },
          { kind: "agent-text", messageId: "m1", text: "two", at: 2 },
        ],
      },
    });
    // The history reload is slow (the resume IPC spawns the agent): it is
    // still in flight when `send()` adds the user message — the race the
    // merge exists for.
    let resolveRows: (rows: MessageRow[]) => void = () => {};
    vi.mocked(loadHistory).mockImplementationOnce(
      () =>
        new Promise<HistoryPage>((r) => {
          resolveRows = (rows) => r({ rows, hasMore: false, todos: null });
        }),
    );
    // `resumeSession` resolves once the resume IPC settles — the reload is
    // fire-and-forget (NOT awaited), so it is still in flight.
    await useSessions.getState().resumeSession("s1");
    // The user message is added while the reload is in flight (the
    // `send()` flow: `await resume()` → `addUserMessage` → `sendPrompt`,
    // which is the FIRST `record_message` of the user message — the
    // reloaded rows predate it, so the fresh row is NOT in them).
    useSessions.getState().addUserMessage("s1", "three");
    // The reload settles with the persisted history.
    resolveRows([
      {
        id: 1,
        sessionId: "s1",
        kind: "user",
        messageKey: null,
        payloadJson: JSON.stringify({ text: "one" }),
        createdAt: 1,
      },
      {
        id: 2,
        sessionId: "s1",
        kind: "agent-text",
        messageKey: "m1",
        payloadJson: JSON.stringify({ text: "two" }),
        createdAt: 2,
      },
    ]);
    // Let the fire-and-forget reload's continuation run.
    await new Promise((r) => setTimeout(r, 0));
    // The reloaded history is MERGED with the locally-added message (not
    // wiped): all three are present, the added one appended after.
    const msgs = useSessions.getState().messages.s1;
    expect(msgs).toHaveLength(3);
    expect(msgs[2]).toMatchObject({ kind: "user", text: "three" });
  });

  it("does not render a resumed prompt twice when record_message commits before the history query reads (dedup)", async () => {
    useSessions.setState({
      activeSessionId: "s1",
      historySessions: [
        {
          sessionId: "s1",
          cwd: "/x",
          capabilities: { loadSession: true },
          archived: false,
        },
      ],
      messages: {
        s1: [{ kind: "user", text: "one", at: 1 }],
      },
    });
    // The history reload is slow (the resume IPC spawns the agent): it is
    // still in flight when `send()` adds the user message.
    let resolveRows: (rows: MessageRow[]) => void = () => {};
    vi.mocked(loadHistory).mockImplementationOnce(
      () =>
        new Promise<HistoryPage>((r) => {
          resolveRows = (rows) => r({ rows, hasMore: false, todos: null });
        }),
    );
    await useSessions.getState().resumeSession("s1");
    // `send()` adds the user message while the reload is in flight, then
    // `send_prompt`'s `record_message` COMMITS it BEFORE the history query
    // reads — so the reloaded rows INCLUDE the new user message (the race
    // that made the prompt render twice, attachments included). The reloaded
    // row's `createdAt` is >= the local message's creation time (`at`):
    // the DB commit happens AFTER the client-side `addUserMessage` (which
    // stamps `at = Date.now()`), so the reloaded row is the SAME message
    // committed slightly later — the timestamp rule dedups it (equal or
    // newer timestamps both dedup: the safe direction).
    useSessions.getState().addUserMessage("s1", "two", [
      { name: "shot.png", mimeType: "image/png", sizeBytes: 12, data: "AAAA" },
    ]);
    const added = useSessions.getState().messages.s1;
    const addedAt = added[added.length - 1].at;
    resolveRows([
      {
        id: 1,
        sessionId: "s1",
        kind: "user",
        messageKey: null,
        payloadJson: JSON.stringify({ text: "one" }),
        createdAt: 1,
      },
      {
        id: 2,
        sessionId: "s1",
        kind: "user",
        messageKey: null,
        payloadJson: JSON.stringify({
          text: "two",
          images: [
            { name: "shot.png", mimeType: "image/png", sizeBytes: 12, data: "AAAA" },
          ],
        }),
        createdAt: addedAt,
      },
    ]);
    // Let the fire-and-forget reload's continuation run.
    await new Promise((r) => setTimeout(r, 0));
    // The prompt appears ONCE, not twice: the locally-added copy is
    // deduped against the reloaded row (text + images match AND the
    // reloaded row's timestamp is >= the local creation time).
    const msgs = useSessions.getState().messages.s1;
    expect(msgs).toHaveLength(2);
    expect(msgs.filter((m) => m.kind === "user" && m.text === "two")).toHaveLength(1);
  });

  it("keeps a re-sent identical prompt when the matching reloaded row is OLDER (repeated prompt, not a duplicate)", async () => {
    useSessions.setState({
      activeSessionId: "s1",
      historySessions: [
        {
          sessionId: "s1",
          cwd: "/x",
          capabilities: { loadSession: true },
          archived: false,
        },
      ],
      messages: {
        s1: [{ kind: "user", text: "hi", at: 1 }],
      },
    });
    // The history reload is slow (the resume IPC spawns the agent): it is
    // still in flight when the user re-sends the SAME prompt.
    let resolveRows: (rows: MessageRow[]) => void = () => {};
    vi.mocked(loadHistory).mockImplementationOnce(
      () =>
        new Promise<HistoryPage>((r) => {
          resolveRows = (rows) => r({ rows, hasMore: false, todos: null });
        }),
    );
    await useSessions.getState().resumeSession("s1");
    // The user re-sent the identical prompt while the reload is in flight:
    // the persisted (reloaded) "hi" is the OLDER one (committed long ago,
    // `createdAt = 1`) and the new local "hi" (`at = Date.now()`) is NOT
    // in the snapshot yet. The content match is a false positive for the
    // new turn — it must NOT be deduped.
    useSessions.getState().addUserMessage("s1", "hi");
    resolveRows([
      {
        id: 1,
        sessionId: "s1",
        kind: "user",
        messageKey: null,
        payloadJson: JSON.stringify({ text: "hi" }),
        createdAt: 1,
      },
    ]);
    // Let the fire-and-forget reload's continuation run.
    await new Promise((r) => setTimeout(r, 0));
    // BOTH the older reloaded "hi" AND the new local "hi" survive: the
    // matching reloaded row's timestamp (1) is EARLIER than the new
    // message's creation time, so it is the older prompt, not a duplicate.
    const msgs = useSessions.getState().messages.s1;
    const hi = msgs.filter((m) => m.kind === "user" && m.text === "hi");
    expect(hi).toHaveLength(2);
    // The new local copy (created just now, NOT the reloaded row's `at: 1`)
    // is present.
    expect(hi.some((m) => m.at > 1)).toBe(true);
  });

  it("dedupes a resumed prompt whose text carries <agent>/<mcp> mention blocks (the merge key is byte-identical across a reload)",
    async () => {
      // The `send()` REFINEMENT: the live bubble, the persisted record, and
      // the agent's input all carry the SAME EXPANDED text, so
      // `mergeDedupeKey`'s user case (`user|<text>|<images>`) matches across
      // a resume reload EVEN for the multi-line `<agent>` / `<mcp>` blocks
      // (em dashes, curly quotes, blank lines). Any normalization on either
      // side (a trim, a `splitMentionBlocks` render-then-persist, a
      // re-join) would change the key and render the prompt TWICE.
      const agent: AgentDefinitionDto = {
        name: "scout",
        description: "Fast recon.",
        model: null,
        scope: "user",
      };
      // The REAL expanded shape (built by the production builder, not a
      // hand-written literal).
      const expanded = expandMentions("ping @scout", {
        skills: [],
        agents: [agent],
      });
      // Precondition: the fixture really is the block shape — otherwise this
      // test would degrade to the plain-text case already covered above.
      expect(expanded).toContain('<agent name="scout">');

      useSessions.setState({
        activeSessionId: "s1",
        historySessions: [
          {
            sessionId: "s1",
            cwd: "/x",
            capabilities: { loadSession: true },
            archived: false,
          },
        ],
        messages: { s1: [{ kind: "user", text: "one", at: 1 }] },
      });
      let resolveRows: (rows: MessageRow[]) => void = () => {};
      vi.mocked(loadHistory).mockImplementationOnce(
        () =>
          new Promise<HistoryPage>((r) => {
            resolveRows = (rows) => r({ rows, hasMore: false, todos: null });
          }),
      );
      await useSessions.getState().resumeSession("s1");
      // The live row the send appended (the EXPANDED text — `send()` calls
      // `addUserMessage(id, expandMentions(rawText, …))`).
      useSessions.getState().addUserMessage("s1", expanded);
      const addedAt =
        useSessions.getState().messages.s1[
          useSessions.getState().messages.s1.length - 1
        ].at;
      // The persisted row `record_message` committed for the SAME message
      // (`payloadJson.text` is the sent text verbatim — the persistence path
      // stores what it is handed, no reshaping).
      resolveRows([
        {
          id: 1,
          sessionId: "s1",
          kind: "user",
          messageKey: null,
          payloadJson: JSON.stringify({ text: "one" }),
          createdAt: 1,
        },
        {
          id: 2,
          sessionId: "s1",
          kind: "user",
          messageKey: null,
          payloadJson: JSON.stringify({ text: expanded }),
          createdAt: addedAt,
        },
      ]);
      await new Promise((r) => setTimeout(r, 0));
      const msgs = useSessions.getState().messages.s1;
      // DEDUPED: the locally-added copy is dropped against the reloaded row
      // (same `mergeDedupeKey`, reloaded `createdAt` >= the local `at`), so
      // the mention-expanded prompt renders ONCE.
      expect(msgs).toHaveLength(2);
      const ping = msgs.filter(
        (m) => m.kind === "user" && m.text.startsWith("ping @scout"),
      );
      expect(ping).toHaveLength(1);
      // The surviving row is byte-identical to the expansion (the transcript
      // keeps the blocks — the split is DISPLAY-only).
      expect(ping[0]!.kind === "user" ? ping[0]!.text : null).toBe(expanded);
    });

  it("does NOT dedupe a mention prompt when the reloaded row holds the UNEXPANDED text (the key is byte-exact)",
    async () => {
      // The negative control for the test above (and the reason it is not a
      // tautology): a live row carrying the EXPANDED text and a persisted row
      // carrying the RAW `@`/`#` text are DIFFERENT keys, so both survive.
      // If the dedupe key were normalized (e.g. the blocks stripped by
      // `splitMentionBlocks` before hashing), this pair would collapse and
      // the test above would pass for the wrong reason.
      const agent: AgentDefinitionDto = {
        name: "scout",
        description: "Fast recon.",
        model: null,
        scope: "user",
      };
      const expanded = expandMentions("ping @scout", {
        skills: [],
        agents: [agent],
      });
      useSessions.setState({
        activeSessionId: "s1",
        historySessions: [
          {
            sessionId: "s1",
            cwd: "/x",
            capabilities: { loadSession: true },
            archived: false,
          },
        ],
        messages: { s1: [] },
      });
      let resolveRows: (rows: MessageRow[]) => void = () => {};
      vi.mocked(loadHistory).mockImplementationOnce(
        () =>
          new Promise<HistoryPage>((r) => {
            resolveRows = (rows) => r({ rows, hasMore: false, todos: null });
          }),
      );
      await useSessions.getState().resumeSession("s1");
      useSessions.getState().addUserMessage("s1", expanded);
      const addedAt =
        useSessions.getState().messages.s1[
          useSessions.getState().messages.s1.length - 1
        ].at;
      resolveRows([
        {
          id: 1,
          sessionId: "s1",
          kind: "user",
          messageKey: null,
          // The RAW draft (NOT what `send()` persisted) — a divergence the
          // dedupe must catch.
          payloadJson: JSON.stringify({ text: "ping @scout" }),
          createdAt: addedAt,
        },
      ]);
      await new Promise((r) => setTimeout(r, 0));
      const msgs = useSessions.getState().messages.s1;
      expect(msgs).toHaveLength(2);
      expect(
        msgs.filter((m) => m.kind === "user" && m.text === expanded),
      ).toHaveLength(1);
    });

  it("keeps a user message added while the reload is in flight when a retraction shrinks the transcript (ADR 0050)", async () => {
    useSessions.setState({
      activeSessionId: "s1",
      historySessions: [
        {
          sessionId: "s1",
          cwd: "/x",
          capabilities: { loadSession: true },
          archived: false,
        },
      ],
      messages: {
        s1: [
          { kind: "user", text: "one", at: 1 },
          { kind: "agent-text", messageId: "a3f9c1:m1", text: "two", at: 2 },
        ],
      },
    });
    // The history reload is slow (the resume IPC spawns the agent): it is
    // still in flight while the Retraction AND the new prompt land.
    let resolveRows: (rows: MessageRow[]) => void = () => {};
    vi.mocked(loadHistory).mockImplementationOnce(
      () =>
        new Promise<HistoryPage>((r) => {
          resolveRows = (rows) => r({ rows, hasMore: false, todos: null });
        }),
    );
    await useSessions.getState().resumeSession("s1");
    // The abandoned attempt is retracted (ADR 0048): the transcript SHRINKS
    // 2 → 1, so every index shifts LEFT.
    useSessions.getState().applySessionUpdate("s1", {
      sessionUpdate: "message_retracted",
      messageId: "a3f9c1:m1",
    });
    expect(useSessions.getState().messages.s1).toHaveLength(1);
    // And the user's next prompt arrives in the SAME window: the array is 2
    // again — the length alone says "nothing happened", which is exactly the
    // blind spot of `slice(prior.length)`.
    useSessions.getState().addUserMessage("s1", "three");
    expect(useSessions.getState().messages.s1).toHaveLength(2);
    // The reload settles with ONLY the persisted user row (the retracted
    // reply was never persisted, and the new prompt postdates the query).
    resolveRows([
      {
        id: 1,
        sessionId: "s1",
        kind: "user",
        messageKey: null,
        payloadJson: JSON.stringify({ text: "one" }),
        createdAt: 1,
      },
    ]);
    // Let the fire-and-forget reload's continuation run.
    await new Promise((r) => setTimeout(r, 0));
    // The prompt SURVIVES: the merge selects its additions by identity, so a
    // shrink-then-grow across the await cannot hide the new message (ADR 0050).
    expect(
      useSessions
        .getState()
        .messages.s1.some((m) => m.kind === "user" && m.text === "three"),
    ).toBe(true);
  });

  it("counts an added message that is identical to one already in the snapshot (identity is a COUNTED multiset, not a Set)", async () => {
    useSessions.setState({
      activeSessionId: "s1",
      historySessions: [
        {
          sessionId: "s1",
          cwd: "/x",
          capabilities: { loadSession: true },
          archived: false,
        },
      ],
      messages: {
        s1: [{ kind: "user", text: "again", at: 5 }],
      },
    });
    let resolveRows: (rows: MessageRow[]) => void = () => {};
    vi.mocked(loadHistory).mockImplementationOnce(
      () =>
        new Promise<HistoryPage>((r) => {
          resolveRows = (rows) => r({ rows, hasMore: false, todos: null });
        }),
    );
    await useSessions.getState().resumeSession("s1");
    // A SECOND `again` with the SAME content AND the same `at` — pushed
    // directly into the store so `at` is exact (a real `addUserMessage` would
    // stamp `Date.now()`). Identity (`mergeDedupeKey` + `at`) cannot tell the
    // two apart, so it is COUNTED: the snapshot has one, the second occurrence
    // is the new one. A Set-based identity would treat it as "already in the
    // snapshot" and drop it (verified: degrading the count to a Set reddens
    // THIS test and only this test).
    useSessions.setState((s) => ({
      messages: {
        ...s.messages,
        s1: [...s.messages.s1!, { kind: "user", text: "again", at: 5 }],
      },
    }));
    // The persisted `again` is STRICTLY OLDER (`createdAt: 4`, NOT 5) on
    // purpose: this test is about the IDENTITY selection, and the second gate
    // — the dedupe against the reloaded rows, which is NOT what is under test
    // and is unchanged by ADR 0050 — dedupes a `user` message whenever the
    // matching reloaded row is newer-OR-EQUAL (`reloadedAt < m.at` keeps it).
    // At `createdAt: 5` that gate would legitimately collapse the pair to one
    // and this assertion would say nothing about counting.
    resolveRows([
      {
        id: 1,
        sessionId: "s1",
        kind: "user",
        messageKey: null,
        payloadJson: JSON.stringify({ text: "again" }),
        createdAt: 4,
      },
    ]);
    await new Promise((r) => setTimeout(r, 0));
    // BOTH `again` messages survive: the reloaded older one, and the one the
    // counted identity selected out of the window.
    const again = useSessions
      .getState()
      .messages.s1.filter((m) => m.kind === "user" && m.text === "again");
    expect(again).toHaveLength(2);
  });

  it("merges to exactly the reloaded rows when nothing landed during the load (the O(1) fast path)", async () => {
    // The fast path: `current === prior` proves nothing arrived in the window,
    // so NO addition is selected and `mergeDedupeKey` is never called. That
    // matters because its `user` case concatenates every attachment's full
    // base64 `data` — running it over the WHOLE live snapshot of an
    // attachment-heavy session on every resume allocates a copy of every
    // attachment to conclude nothing changed.
    //
    // Reference equality is a sound change-detector here because every write
    // path that adds or removes a message builds a NEW array (the reducer's
    // arms spread, `addUserMessage` spreads, `finalizeSessionMessages` maps,
    // and the batch reducer stores only what the pure reducer returned) —
    // nothing pushes or pops in place. The no-match Retraction below pins that
    // premise at its source: a store write that changes nothing leaves the
    // SAME array, so it must not trip the fast path.
    //
    // What is pinned: the fast path selects NOTHING. The snapshot holds a live
    // thought (`a3f9c1:m1`) whose persisted key is `a3f9c1:m1#1`, so content
    // can never dedupe it — a fast path that handed back the whole snapshot
    // instead of `[]` would re-append it as a FOURTH message (verified by
    // mutation: `current === prior ? current : …` reddens HERE and only here).
    useSessions.setState({
      activeSessionId: "s1",
      historySessions: [
        {
          sessionId: "s1",
          cwd: "/x",
          capabilities: { loadSession: true },
          archived: false,
        },
      ],
      messages: {
        s1: [
          { kind: "user", text: "one", at: 1 },
          { kind: "agent-text", messageId: "a3f9c1:m1", text: "two", at: 2 },
          { kind: "agent-thought", messageId: "a3f9c1:m1", text: "think", at: 2 },
        ],
      },
    });
    let resolveRows: (rows: MessageRow[]) => void = () => {};
    vi.mocked(loadHistory).mockImplementationOnce(
      () =>
        new Promise<HistoryPage>((r) => {
          resolveRows = (rows) => r({ rows, hasMore: false, todos: null });
        }),
    );
    await useSessions.getState().resumeSession("s1");
    const snapshot = useSessions.getState().messages.s1;
    // Silence in the window: a Retraction that matches nothing changes neither
    // the content NOR the array reference.
    useSessions.getState().applySessionUpdate("s1", {
      sessionUpdate: "message_retracted",
      messageId: "deadbe:m9",
    });
    expect(useSessions.getState().messages.s1).toBe(snapshot);
    // The reload settles with the persisted rows for exactly that transcript —
    // the thought row carries the `#1` segment suffix the live row never had.
    resolveRows([
      {
        id: 1,
        sessionId: "s1",
        kind: "user",
        messageKey: null,
        payloadJson: JSON.stringify({ text: "one" }),
        createdAt: 1,
      },
      {
        id: 2,
        sessionId: "s1",
        kind: "agent-text",
        messageKey: "a3f9c1:m1",
        payloadJson: JSON.stringify({ text: "two" }),
        createdAt: 2,
      },
      {
        id: 3,
        sessionId: "s1",
        kind: "agent-thought",
        messageKey: "a3f9c1:m1#1",
        payloadJson: JSON.stringify({ text: "think" }),
        createdAt: 2,
      },
    ]);
    await new Promise((r) => setTimeout(r, 0));
    // The transcript is the reloaded rows and nothing else — unchanged in
    // content, no snapshot message re-appended behind them.
    expect(useSessions.getState().messages.s1).toEqual([
      { kind: "user", text: "one", at: 1 },
      { kind: "agent-text", messageId: "a3f9c1:m1", text: "two", at: 2 },
      { kind: "agent-thought", messageId: "a3f9c1:m1#1", text: "think", at: 2 },
    ]);
  });

  it("collapses a tool card to ONE failed card when a session close finalizes it inside the load window (the third mutator ADR 0050 accepts)", async () => {
    // The third mutator of the load window (ADR 0050's second consequence):
    // `handleSessionClosed` runs `finalizeSessionMessages`, which maps every
    // still-`pending` tool call to `failed`. Resume and then Pause/Close
    // before `loadHistory` resolves, and that card's `mergeDedupeKey`
    // (`tool-call|<id>|<title>|<status>` — content-inclusive, so `status` IS
    // part of the identity) changes in the window: the card is no longer "in
    // the snapshot", it re-enters `added`, and the `reloadedKeys` gate has to
    // catch it on the reloaded row's key instead.
    //
    // It does, so the duplicate this test used to pin no longer arises. #155
    // split the status mapper and the HYDRATE path (`rowToMessages` →
    // `mapPersistedStatus` in `src/lib/transcript/reducer.ts`) now maps an
    // UNRESOLVED persisted status (`pending`, `in_progress`, or absent) to
    // `failed` — matching `finalizeSessionMessages`, which already rules that
    // an unresolved call is a dead one rather than a spinner that runs
    // forever. The row on disk still carries what the WORKER last wrote
    // (`pending` — the close is a frontend-only map, it never reaches the
    // display store), but hydration reads it as `failed`, so BOTH copies of
    // this call carry the same `mergeDedupeKey` (identity.ts),
    // `reloadedKeys` catches the finalized live copy, and one card survives.
    // This is the better outcome, not a lost pin: ADR 0050's rule — where
    // identity cannot decide, KEEP the message — is untouched, it just no
    // longer triggers here because identity CAN decide.
    //
    // The mutator class is NOT eliminated in general. `mergeDedupeKey` still
    // carries `status`, so a live card whose status differs from the hydrated
    // row's still duplicates: any case that leaves the two paths disagreeing
    // about a settled status (or the title) re-opens the two-card outcome.
    // That residual gap is the dedupe key's content-inclusiveness, not this
    // merge. Pinning the collapsed single card here is what stops a later
    // change from silently re-widening it — or from dropping the finalized
    // card instead of collapsing it.
    useSessions.setState({
      activeSessionId: "s1",
      sessions: [
        {
          sessionId: "s1",
          cwd: "/x",
          capabilities: { loadSession: true },
          archived: false,
        },
      ],
      messages: {
        s1: [
          { kind: "user", text: "one", at: 1 },
          { kind: "agent-text", messageId: "a3f9c1:m1", text: "two", at: 2 },
          {
            kind: "tool-call",
            id: "t1",
            title: "Read file",
            status: "pending",
            at: 2,
          },
        ],
      },
    });
    let resolveRows: (rows: MessageRow[]) => void = () => {};
    vi.mocked(loadHistory).mockImplementationOnce(
      () =>
        new Promise<HistoryPage>((r) => {
          resolveRows = (rows) => r({ rows, hasMore: false, todos: null });
        }),
    );
    await useSessions.getState().resumeSession("s1");
    // Pause/Close INSIDE the window: the pending card becomes a failed one.
    useSessions.getState().handleSessionClosed("s1", "user");
    // The reload settles with the persisted rows — the tool-call row still
    // reads `pending` ON DISK, because nothing about a frontend close is
    // persisted; hydration is what turns it into `failed`.
    resolveRows([
      {
        id: 1,
        sessionId: "s1",
        kind: "user",
        messageKey: null,
        payloadJson: JSON.stringify({ text: "one" }),
        createdAt: 1,
      },
      {
        id: 2,
        sessionId: "s1",
        kind: "agent-text",
        messageKey: "a3f9c1:m1",
        payloadJson: JSON.stringify({ text: "two" }),
        createdAt: 2,
      },
      {
        id: 3,
        sessionId: "s1",
        kind: "tool-call",
        messageKey: "t1",
        payloadJson: JSON.stringify({
          toolCallId: "t1",
          title: "Read file",
          status: "pending",
        }),
        createdAt: 2,
      },
    ]);
    await new Promise((r) => setTimeout(r, 0));
    // ONE card for one tool call — `failed`, hydrated from the reloaded row
    // in its reloaded position; the finalized live copy collapsed into it.
    // Nothing else changed, and nothing was lost.
    const msgs = useSessions.getState().messages.s1;
    expect(msgs).toHaveLength(3);
    expect(msgs).toEqual([
      { kind: "user", text: "one", at: 1 },
      { kind: "agent-text", messageId: "a3f9c1:m1", text: "two", at: 2 },
      { kind: "tool-call", id: "t1", title: "Read file", status: "failed", at: 2 },
    ]);
    // Explicitly: no second card, and no `pending` card left behind.
    expect(msgs.filter((m) => m.kind === "tool-call")).toHaveLength(1);
    expect(msgs.some((m) => m.kind === "tool-call" && m.status === "pending")).toBe(false);
  });

  it("keeps a tool call that ARRIVES in the window exactly once when the close finalizes it (the duplicate needs a lagging row, not the close alone)", async () => {
    // The control for the test above: `finalizeSessionMessages` on its own
    // duplicates nothing. A tool call whose `tool_call` frame arrives DURING
    // the window has no persisted row at all (the query read before it), so
    // there is no reloaded key to mismatch — it is kept once, as the finalized
    // (`failed`) card. The duplicate above is therefore the status change
    // against a row that LAGS it, not a close inside the window per se.
    useSessions.setState({
      activeSessionId: "s1",
      sessions: [
        {
          sessionId: "s1",
          cwd: "/x",
          capabilities: { loadSession: true },
          archived: false,
        },
      ],
      messages: { s1: [{ kind: "user", text: "one", at: 1 }] },
    });
    let resolveRows: (rows: MessageRow[]) => void = () => {};
    vi.mocked(loadHistory).mockImplementationOnce(
      () =>
        new Promise<HistoryPage>((r) => {
          resolveRows = (rows) => r({ rows, hasMore: false, todos: null });
        }),
    );
    await useSessions.getState().resumeSession("s1");
    useSessions.getState().applySessionUpdate("s1", {
      sessionUpdate: "tool_call",
      toolCallId: "t9",
      title: "Run command",
      status: "pending",
    });
    useSessions.getState().handleSessionClosed("s1", "user");
    resolveRows([
      {
        id: 1,
        sessionId: "s1",
        kind: "user",
        messageKey: null,
        payloadJson: JSON.stringify({ text: "one" }),
        createdAt: 1,
      },
    ]);
    await new Promise((r) => setTimeout(r, 0));
    const msgs = useSessions.getState().messages.s1;
    expect(msgs).toHaveLength(2);
    expect(msgs[1]).toMatchObject({
      kind: "tool-call",
      id: "t9",
      status: "failed",
    });
  });
});

describe("archivedSessions (sticky, ADR 0016)", () => {
  beforeEach(() => {
    useSessions.setState({
      sessions: [],
      historySessions: [],
      archivedSessions: [],
      activeSessionId: null,
      closeReasons: {},
      messages: {},
      history: {},
      configOptions: {},
    });
  });

  it("setHistorySessions splits rows by the archived flag (live ids in neither list)", () => {
    useSessions.setState({
      sessions: [info("live-1", "/x")],
    });
    useSessions.getState().setHistorySessions([
      info("live-1", "/x"), // live id → excluded from BOTH lists
      { ...info("arch-1", "/x"), archived: true },
      info("hist-1", "/x"),
    ]);
    const st = useSessions.getState();
    expect(st.historySessions.map((s) => s.sessionId)).toEqual(["hist-1"]);
    expect(st.archivedSessions.map((s) => s.sessionId)).toEqual(["arch-1"]);
  });

  it("mergeRefreshedSessionRows updates contextUsage/configOptions WITHOUT re-splitting the lists (#85)", () => {
    // The boot-time lists, including a sticky live+archived pair — the exact
    // state `setHistorySessions`'s "boot-only, do NOT re-run mid-run" comment
    // forbids re-deriving. The merge must leave membership untouched.
    useSessions.setState({
      sessions: [info("live-arch", "/x")],
      historySessions: [info("hist-1", "/x")],
      archivedSessions: [
        { ...info("live-arch", "/x"), archived: true },
        { ...info("arch-1", "/x"), archived: true },
      ],
      contextUsage: {},
      configOptions: {},
    });
    // A refresh reports a corrected window for the stored session (#85).
    useSessions.getState().mergeRefreshedSessionRows([
      {
        ...info("hist-1", "/x"),
        contextUsage: { used: 53_760, window: 1_000_000 },
      },
      {
        ...info("arch-1", "/x"),
        archived: true,
        contextUsage: { used: 1_000, window: 640_000 },
      },
    ]);
    const st = useSessions.getState();
    // The VALUES arrive.
    expect(st.contextUsage["hist-1"]).toEqual({
      used: 53_760,
      window: 1_000_000,
    });
    expect(st.contextUsage["arch-1"]).toEqual({ used: 1_000, window: 640_000 });
    // Membership is UNTOUCHED — no row moved lists, no sticky entry dropped.
    expect(st.sessions.map((s) => s.sessionId)).toEqual(["live-arch"]);
    expect(st.historySessions.map((s) => s.sessionId)).toEqual(["hist-1"]);
    expect(st.archivedSessions.map((s) => s.sessionId)).toEqual([
      "live-arch",
      "arch-1",
    ]);
  });

  it("mergeRefreshedSessionRows leaves a session that a live frame already updated alone (#85)", () => {
    // The live frame is FRESHER than the `list_sessions` read the refresh ran
    // alongside: the store's map wins over the row (the `contextUsageOf`
    // precedence), so the merge must not clobber a live session's number with a
    // possibly-earlier snapshot.
    useSessions.setState({
      sessions: [info("live-1", "/x")],
      historySessions: [],
      archivedSessions: [],
      contextUsage: { "live-1": { used: 9_000, window: 1_000_000 } },
      configOptions: {},
    });
    useSessions.getState().mergeRefreshedSessionRows([
      {
        ...info("live-1", "/x"),
        contextUsage: { used: 8_000, window: 1_000_000 },
      },
    ]);
    expect(useSessions.getState().contextUsage["live-1"]).toEqual({
      used: 9_000,
      window: 1_000_000,
    });
  });

  it("mergeRefreshedSessionRows carries a refreshed title onto the LIVE row (#143)", () => {
    // The title is the ONE field the live-skip must NOT cover. The skip exists
    // because `contextUsageOf` / `sessionConfigOptionsOf` read the store's map
    // first, so a snapshot row would move a live bar BACKWARDS — but `title` has
    // no map, and for a live Session the `session-titled` push is its only
    // route to the UI (the boot `list_sessions` predates it). A dropped push is
    // therefore stranded until restart unless THIS merge delivers the title.
    useSessions.setState({
      sessions: [info("live-1", "/x")],
      historySessions: [],
      archivedSessions: [],
      contextUsage: {},
      configOptions: {},
    });
    useSessions.getState().mergeRefreshedSessionRows([
      { ...info("live-1", "/x"), title: "Porting the session namer" },
    ]);
    expect(useSessions.getState().sessions[0].title).toBe(
      "Porting the session namer",
    );
  });

  it("mergeRefreshedSessionRows titles BOTH copies of a sticky live+archived pair (#143)", () => {
    // The same sticky membership `titleSession` rewrites every list for: a
    // resumed archived Session sits in `sessions` AND `archivedSessions`, and a
    // refresh that updates one copy would leave the sidebar and the Archived
    // section disagreeing about the same Session's label.
    useSessions.setState({
      sessions: [info("live-arch", "/x")],
      historySessions: [],
      archivedSessions: [{ ...info("live-arch", "/x"), archived: true }],
      contextUsage: {},
      configOptions: {},
    });
    useSessions.getState().mergeRefreshedSessionRows([
      {
        ...info("live-arch", "/x"),
        archived: true,
        title: "Resumed and retitled",
      },
    ]);
    const st = useSessions.getState();
    expect(st.sessions[0].title).toBe("Resumed and retitled");
    expect(st.archivedSessions[0].title).toBe("Resumed and retitled");
  });

  it("mergeRefreshedSessionRows never wipes a LIVE title with a null/empty fetched one (#143)", () => {
    // LOAD-BEARING (R1). `SessionInfo.title` is `string | null | undefined`
    // (`types.ts:73`) and `list_sessions` legitimately answers `title: NULL` —
    // so a null-tolerant merge would turn a STALE label into a LOST one, the
    // worse bug. A fetched row may only ever overwrite a title with another
    // NON-EMPTY title.
    useSessions.setState({
      sessions: [{ ...info("live-1", "/x"), title: "Keep me" }],
      historySessions: [],
      archivedSessions: [],
      contextUsage: {},
      configOptions: {},
    });
    // `null` off the wire.
    useSessions.getState().mergeRefreshedSessionRows([
      { ...info("live-1", "/x"), title: null },
    ]);
    expect(useSessions.getState().sessions[0].title).toBe("Keep me");
    // `undefined` (the field absent from the payload).
    useSessions.getState().mergeRefreshedSessionRows([
      { ...info("live-1", "/x"), title: undefined },
    ]);
    expect(useSessions.getState().sessions[0].title).toBe("Keep me");
    // And the empty string (a title the backend has not filled in).
    useSessions.getState().mergeRefreshedSessionRows([
      { ...info("live-1", "/x"), title: "" },
    ]);
    expect(useSessions.getState().sessions[0].title).toBe("Keep me");
  });

  it("mergeRefreshedSessionRows never wipes a STORED/ARCHIVED title with a null fetched one (#143)", () => {
    // The same rule on the other side of the live boundary: a stored row's own
    // `title` is what the sidebar renders, so a refresh that reads the row
    // before the naming pass committed would blank a correct label.
    useSessions.setState({
      sessions: [],
      historySessions: [{ ...info("hist-1", "/x"), title: "Stored label" }],
      archivedSessions: [
        { ...info("arch-1", "/x"), archived: true, title: "Archived label" },
      ],
      contextUsage: {},
      configOptions: {},
    });
    useSessions.getState().mergeRefreshedSessionRows([
      { ...info("hist-1", "/x"), title: null },
      { ...info("arch-1", "/x"), archived: true, title: "" },
    ]);
    const st = useSessions.getState();
    expect(st.historySessions[0].title).toBe("Stored label");
    expect(st.archivedSessions[0].title).toBe("Archived label");
  });

  it("mergeRefreshedSessionRows keeps the SAME array for a list that holds no titled id (#143)", () => {
    // Reference identity, not equality: `titleSession`'s `renamed` helper is the
    // precedent, and a fresh array per list would re-render every row in the
    // sidebar on every window focus.
    useSessions.setState({
      sessions: [info("live-1", "/x")],
      historySessions: [info("hist-1", "/x")],
      archivedSessions: [{ ...info("arch-1", "/x"), archived: true }],
      contextUsage: {},
      configOptions: {},
    });
    const before = useSessions.getState();
    useSessions.getState().mergeRefreshedSessionRows([
      { ...info("hist-1", "/x"), title: "Only history changes" },
    ]);
    const after = useSessions.getState();
    expect(after.historySessions).not.toBe(before.historySessions);
    expect(after.sessions).toBe(before.sessions);
    expect(after.archivedSessions).toBe(before.archivedSessions);
  });

  it("mergeRefreshedSessionRows changes NO membership when it carries titles (#143)", () => {
    // The #85 contract restated for the title pass: this action never touches
    // membership. A titled id is RETITLED where it already sits, an unknown id
    // is ignored (boot's job to list it), and no row is moved or dropped.
    useSessions.setState({
      sessions: [info("live-arch", "/x")],
      historySessions: [info("hist-1", "/x")],
      archivedSessions: [
        { ...info("live-arch", "/x"), archived: true },
        { ...info("arch-1", "/x"), archived: true },
      ],
      contextUsage: {},
      configOptions: {},
    });
    useSessions.getState().mergeRefreshedSessionRows([
      { ...info("live-arch", "/x"), title: "Titled live" },
      { ...info("hist-1", "/x"), title: "Titled stored" },
      { ...info("arch-1", "/x"), archived: true, title: "Titled archived" },
      { ...info("ghost", "/x"), title: "Never seen before" },
    ]);
    const st = useSessions.getState();
    expect(st.sessions.map((s) => s.sessionId)).toEqual(["live-arch"]);
    expect(st.historySessions.map((s) => s.sessionId)).toEqual(["hist-1"]);
    expect(st.archivedSessions.map((s) => s.sessionId)).toEqual([
      "live-arch",
      "arch-1",
    ]);
    // The unknown id created nothing.
    expect(
      [...st.sessions, ...st.historySessions, ...st.archivedSessions].some(
        (s) => s.sessionId === "ghost",
      ),
    ).toBe(false);
  });

  it("archiveSession moves the entry historySessions → archivedSessions and calls the backend", async () => {
    useSessions.setState({
      historySessions: [info("h1", "/x")],
    });
    await useSessions.getState().archiveSession("h1");
    expect(vi.mocked(setSessionArchived)).toHaveBeenCalledWith("h1", true);
    const st = useSessions.getState();
    expect(st.historySessions).toEqual([]);
    expect(st.archivedSessions).toEqual([info("h1", "/x")]);
  });

  it("archiveSession is a no-op for an unknown id (does not call the backend)", async () => {
    useSessions.setState({ historySessions: [] });
    await useSessions.getState().archiveSession("missing");
    expect(vi.mocked(setSessionArchived)).not.toHaveBeenCalled();
    // And nothing is closed either: an id in NONE of the three lists is not a
    // Session this app run knows anything about, so Stop/Archive may not ask
    // the backend to tear one down.
    expect(vi.mocked(closeSession)).not.toHaveBeenCalled();
  });

  it("archiveSession on a LIVE session sets the flag, moves the row, and closes it — in that order", async () => {
    // The sidebar offers Archive on a live row too (a live Session is not
    // "put away" while its Worker runs, so Archive has to stop it). The id is
    // in `sessions` ONLY — the pre-change guard read `historySessions` and
    // returned early, so nothing reached the backend at all.
    useSessions.setState({ sessions: [info("s1", "/x")] });
    await useSessions.getState().archiveSession("s1");
    expect(vi.mocked(setSessionArchived)).toHaveBeenCalledWith("s1", true);
    expect(vi.mocked(closeSession)).toHaveBeenCalledWith("s1");
    const st = useSessions.getState();
    expect(st.archivedSessions.map((s) => s.sessionId)).toContain("s1");
    // Archive does not itself detach the Session: dropping the row out of the
    // live group is `handleSessionClosed`'s job, when `session-closed` lands.
    expect(st.sessions.map((s) => s.sessionId)).toContain("s1");
    // THE ORDER IS THE DESIGN, not an accident of `await` placement: the flag
    // is committed and the lists moved FIRST, so the closing event is caught by
    // `handleSessionClosed`'s sticky guard. Close-first would race the async
    // event against the store move and flicker the row through the Space group.
    expect(
      vi.mocked(setSessionArchived).mock.invocationCallOrder[0],
    ).toBeLessThan(vi.mocked(closeSession).mock.invocationCallOrder[0]);
    // The second half of that proof: replay the event the close will produce
    // and the sticky guard must land the row in `archivedSessions` ALONE — the
    // pair of assertions below is what makes the ordering load-bearing rather
    // than decorative (a close that beat the move would file it under
    // `historySessions`, i.e. an un-archived-looking row).
    useSessions.getState().handleSessionClosed("s1", "user");
    const after = useSessions.getState();
    expect(after.historySessions.map((s) => s.sessionId)).not.toContain("s1");
    expect(after.archivedSessions.map((s) => s.sessionId)).toContain("s1");
  });


  it("unarchiveSession is the mirror", async () => {
    useSessions.setState({
      archivedSessions: [info("h1", "/x")],
    });
    await useSessions.getState().unarchiveSession("h1");
    expect(vi.mocked(setSessionArchived)).toHaveBeenCalledWith("h1", false);
    const st = useSessions.getState();
    expect(st.archivedSessions).toEqual([]);
    expect(st.historySessions).toEqual([info("h1", "/x")]);
  });

  it("archiveSession is idempotent under concurrent invocation (double-click)", async () => {
    // Two invocations both pass the pre-await membership check; the move
    // must still land the id in `archivedSessions` EXACTLY ONCE.
    useSessions.setState({
      historySessions: [info("h1", "/x")],
    });
    const p1 = useSessions.getState().archiveSession("h1");
    const p2 = useSessions.getState().archiveSession("h1");
    await Promise.all([p1, p2]);
    const st = useSessions.getState();
    expect(st.historySessions.map((s) => s.sessionId)).not.toContain("h1");
    expect(
      st.archivedSessions.map((s) => s.sessionId).filter((id) => id === "h1"),
    ).toHaveLength(1);
  });

  it("unarchiveSession is idempotent under concurrent invocation (double-click)", async () => {
    useSessions.setState({
      archivedSessions: [info("h1", "/x")],
    });
    const p1 = useSessions.getState().unarchiveSession("h1");
    const p2 = useSessions.getState().unarchiveSession("h1");
    await Promise.all([p1, p2]);
    const st = useSessions.getState();
    expect(st.archivedSessions.map((s) => s.sessionId)).not.toContain("h1");
    expect(
      st.historySessions.map((s) => s.sessionId).filter((id) => id === "h1"),
    ).toHaveLength(1);
  });

  it("a delete that completes mid-archive-await leaves no ghost row", async () => {
    useSessions.setState({
      historySessions: [info("h1", "/x")],
    });
    // Manual deferred resolution: the delete's `set` must land BEFORE the
    // archive's `set`. With plain `mockResolvedValue` the mock resolves in
    // call order (archive first — it called the backend first), which would
    // let the delete clear the row and hide the bug.
    let resolveArchived: (v: boolean) => void = () => {};
    vi.mocked(setSessionArchived).mockImplementationOnce(
      () =>
        new Promise<boolean>((resolve) => {
          resolveArchived = resolve;
        }),
    );
    const pArchive = useSessions.getState().archiveSession("h1");
    const pDelete = useSessions.getState().deleteSession("h1");
    await pDelete; // delete's `set` clears both lists first
    resolveArchived(true);
    await pArchive; // archive's `set` must re-check and no-op
    const st = useSessions.getState();
    expect(st.historySessions.map((s) => s.sessionId)).not.toContain("h1");
    expect(st.archivedSessions.map((s) => s.sessionId)).not.toContain("h1");
  });

  it("an archive that lands after a resume of the same session keeps client and DB in agreement (sticky live)", async () => {
    // The mocked `resumeSession` resolves to a FIXED `SessionInfo` with
    // `sessionId: "s1"` — seed the history list with that id.
    useSessions.setState({
      historySessions: [info("s1", "/x")],
    });
    // Manual deferred resolution: the resume's `set` must land BEFORE the
    // archive's `set` (the row's Archive hover button stays clickable
    // until the resume's `set` lands). With plain `mockResolvedValue`
    // the archive's backend resolves first (it was called first) and the
    // race would not be exercised.
    let resolveArchived: (v: boolean) => void = () => {};
    vi.mocked(setSessionArchived).mockImplementationOnce(
      () =>
        new Promise<boolean>((resolve) => {
          resolveArchived = resolve;
        }),
    );
    const pArchive = useSessions.getState().archiveSession("s1");
    const pResume = useSessions.getState().resumeSession("s1");
    await pResume; // resume's `set` removes the id from `historySessions`,
                   // adds it to `sessions`, leaves it OUT of
                   // `archivedSessions` (the pre-sticky state)
    resolveArchived(true);
    await pArchive; // the DB flag is now `true` — the client must land
                    // the id in `archivedSessions` (sticky live), not no-op
    const st = useSessions.getState();
    expect(st.sessions.map((s) => s.sessionId)).toContain("s1");
    expect(st.archivedSessions.map((s) => s.sessionId)).toContain("s1");
    expect(st.historySessions.map((s) => s.sessionId)).not.toContain("s1");
    // The pin for capturing `wasLive` BEFORE the await: the id was STORED at
    // click time and only became live when the resume won the mid-await race,
    // so Archive must NOT close it. Re-reading liveness after the `set` would
    // close a Session nobody clicked Archive on — and nothing else in this suite
    // can tell the two reads apart.
    expect(vi.mocked(closeSession)).not.toHaveBeenCalled();
  });

  it("an unarchive that lands after a resume of the same session does not duplicate the live id into historySessions", async () => {
    useSessions.setState({
      archivedSessions: [info("s1", "/x")],
    });
    // Manual deferred resolution: the resume's `set` must land BEFORE the
    // unarchive's `set` (see the archive race above).
    let resolveArchived: (v: boolean) => void = () => {};
    vi.mocked(setSessionArchived).mockImplementationOnce(
      () =>
        new Promise<boolean>((resolve) => {
          resolveArchived = resolve;
        }),
    );
    const pUnarchive = useSessions.getState().unarchiveSession("s1");
    const pResume = useSessions.getState().resumeSession("s1");
    await pResume; // the id is now live: in `sessions` AND (sticky)
                   // `archivedSessions`
    resolveArchived(false);
    await pUnarchive; // must remove it from `archivedSessions` but NOT
                      // append it to `historySessions` (the close handler
                      // lands it there on close)
    const st = useSessions.getState();
    expect(st.sessions.map((s) => s.sessionId)).toContain("s1");
    expect(st.archivedSessions.map((s) => s.sessionId)).not.toContain("s1");
    expect(st.historySessions.map((s) => s.sessionId)).not.toContain("s1");
  });

  it("resumeSession finds an archived session and keeps it sticky (in BOTH live and archived)", async () => {
    // The mocked `resumeSession` (tauri) resolves to a FIXED `SessionInfo`
    // with `sessionId: "s1"` — seed the archived list with that id.
    useSessions.setState({
      archivedSessions: [info("s1", "/x")],
    });
    await useSessions.getState().resumeSession("s1");
    const st = useSessions.getState();
    expect(st.sessions.map((s) => s.sessionId)).toContain("s1");
    // STICKY: the entry stays in `archivedSessions` while the session is
    // live (the Archived view filters out live ids).
    expect(st.archivedSessions.map((s) => s.sessionId)).toContain("s1");
    expect(st.historySessions.map((s) => s.sessionId)).not.toContain("s1");
  });

  it("a resumed-then-closed archived session stays archived (NOT in historySessions)", async () => {
    useSessions.setState({
      archivedSessions: [info("s1", "/x")],
    });
    await useSessions.getState().resumeSession("s1");
    useSessions.getState().handleSessionClosed("s1", "user");
    const st = useSessions.getState();
    expect(st.archivedSessions.map((s) => s.sessionId)).toContain("s1");
    expect(st.historySessions.map((s) => s.sessionId)).not.toContain("s1");
  });

  it("deleteSession removes the id from all three lists", async () => {
    useSessions.setState({
      sessions: [info("d1", "/x")],
      historySessions: [info("d1", "/x")],
      archivedSessions: [info("d1", "/x")],
      activeSessionId: "d1",
    });
    await useSessions.getState().deleteSession("d1");
    const st = useSessions.getState();
    expect(st.sessions).toEqual([]);
    expect(st.historySessions).toEqual([]);
    expect(st.archivedSessions).toEqual([]);
    expect(st.activeSessionId).toBeNull();
  });
});








describe("titleSession (the `session-titled` push writes the row's title)", () => {
  beforeEach(() => {
    useSessions.setState({
      sessions: [],
      historySessions: [],
      archivedSessions: [],
      activeSessionId: null,
      messages: {},
    });
  });

  it("sets the title on the LIVE entry (the boot `list_sessions` predates a generated title — the push is its only source)", () => {
    useSessions.setState({ sessions: [info("s1", "/x")] });
    useSessions.getState().titleSession("s1", "Porting the session namer");
    expect(useSessions.getState().sessions).toEqual([
      { ...info("s1", "/x"), title: "Porting the session namer" },
    ]);
  });

  it("sets the title on the STORED entry (a session titled in an earlier run lands here, not in `sessions`)", () => {
    useSessions.setState({ historySessions: [info("h1", "/x")] });
    useSessions.getState().titleSession("h1", "Auditing the sidebar rows");
    expect(useSessions.getState().historySessions).toEqual([
      { ...info("h1", "/x"), title: "Auditing the sidebar rows" },
    ]);
  });

  it("sets the title on the ARCHIVED entry", () => {
    useSessions.setState({
      archivedSessions: [{ ...info("a1", "/x"), archived: true }],
    });
    useSessions.getState().titleSession("a1", "Naming an archived session");
    expect(useSessions.getState().archivedSessions).toEqual([
      {
        ...info("a1", "/x"),
        archived: true,
        title: "Naming an archived session",
      },
    ]);
  });

  it("titles a resumed archived session in BOTH lists it belongs to (the sticky membership)", () => {
    // A resumed archived session is STICKY: it sits in `sessions` (live)
    // AND `archivedSessions` at once, and a title that lands mid-run must
    // not leave the two copies disagreeing.
    useSessions.setState({
      sessions: [info("a1", "/x")],
      archivedSessions: [{ ...info("a1", "/x"), archived: true }],
    });
    useSessions.getState().titleSession("a1", "Resumed and renamed");
    const st = useSessions.getState();
    expect(st.sessions[0].title).toBe("Resumed and renamed");
    expect(st.archivedSessions[0].title).toBe("Resumed and renamed");
  });

  it("leaves the list's OTHER entries alone (one title never rewrites its neighbours)", () => {
    useSessions.setState({
      historySessions: [info("h1", "/x"), info("h2", "/x")],
    });
    useSessions.getState().titleSession("h2", "The second session");
    const [first, second] = useSessions.getState().historySessions;
    expect(first.title).toBeUndefined();
    expect(second.title).toBe("The second session");
  });

  it("is a no-op for an id in none of the three lists (does not throw, does not append a ghost row)", () => {
    useSessions.setState({ historySessions: [info("h1", "/x")] });
    expect(() =>
      useSessions.getState().titleSession("ghost", "A deleted session"),
    ).not.toThrow();
    const st = useSessions.getState();
    expect(st.sessions).toEqual([]);
    expect(st.archivedSessions).toEqual([]);
    expect(st.historySessions).toEqual([info("h1", "/x")]);
    expect(st.historySessions).toHaveLength(1);
  });
});




describe("history window and pagination (ADR 0073)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useSessions.setState({
      sessions: [],
      historySessions: [],
      archivedSessions: [],
      activeSessionId: null,
      closeReasons: {},
      messages: {},
      history: {},
      configOptions: {},
    });
    useInteractive.setState({
      requests: {},
      todos: {},
      agentState: {},
      cost: {},
      session: {},
    });
  });

  it("openSession calls loadHistory with { limit: 500 }, populates history, bumps generation", async () => {
    const rows: MessageRow[] = [
      msgRow({ id: 10, kind: "user", payloadJson: JSON.stringify({ text: "first" }) }),
      msgRow({ id: 11, kind: "user", payloadJson: JSON.stringify({ text: "second" }) }),
    ];
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows,
      hasMore: true,
      todos: null,
    });
    useSessions.setState({
      activeSessionId: null,
      historySessions: [info("s1", "/x")],
    });
    useSessions.getState().openSession("s1");
    await new Promise((r) => setTimeout(r, 0));

    expect(loadHistory).toHaveBeenCalledWith("s1", { limit: INITIAL_HISTORY_PAGE });
    const hist = useSessions.getState().history["s1"];
    expect(hist).toEqual({
      oldestRowId: 10,
      hasMore: true,
      loadingMore: false,
      generation: 1,
      epoch: 0,
    });
    expect(useSessions.getState().messages["s1"]).toHaveLength(2);
  });

  it("loadOlderHistory calls loadHistory with { limit: 200, beforeId }, prepends older rows, updates oldestRowId / hasMore", async () => {
    useSessions.setState({
      activeSessionId: "s1",
      history: {
        s1: {
          oldestRowId: 10,
          hasMore: true,
          loadingMore: false,
          generation: 1,
          epoch: 0,
        },
      },
      messages: {
        s1: [{ kind: "user", text: "current", at: 100 }],
      },
    });
    const olderRows: MessageRow[] = [
      msgRow({ id: 5, kind: "user", payloadJson: JSON.stringify({ text: "older" }) }),
    ];
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows: olderRows,
      hasMore: false,
      todos: null,
    });

    await useSessions.getState().loadOlderHistory("s1");

    expect(loadHistory).toHaveBeenCalledWith("s1", {
      limit: OLDER_HISTORY_PAGE,
      beforeId: 10,
    });
    const hist = useSessions.getState().history["s1"];
    expect(hist).toEqual({
      oldestRowId: 5,
      hasMore: false,
      loadingMore: false,
      generation: 1,
      epoch: 0,
    });
    const msgs = useSessions.getState().messages["s1"];
    expect(msgs).toHaveLength(2);
    expect(msgs[0]).toMatchObject({ kind: "user", text: "older" });
    expect(msgs[1]).toMatchObject({ kind: "user", text: "current" });
  });

  it("loadOlderHistory is a no-op if hasMore is false, loadingMore is true, or oldestRowId is null", async () => {
    useSessions.setState({
      history: {
        s1: { oldestRowId: 10, hasMore: false, loadingMore: false, generation: 1, epoch: 0 },
        s2: { oldestRowId: 10, hasMore: true, loadingMore: true, generation: 1, epoch: 0 },
        s3: { oldestRowId: null, hasMore: true, loadingMore: false, generation: 1, epoch: 0 },
      },
    });
    await useSessions.getState().loadOlderHistory("s1");
    await useSessions.getState().loadOlderHistory("s2");
    await useSessions.getState().loadOlderHistory("s3");
    expect(loadHistory).not.toHaveBeenCalled();
  });

  it("loadOlderHistory discards response if generation changed while fetch was in flight", async () => {
    let resolvePage: (page: HistoryPage) => void = () => {};
    vi.mocked(loadHistory).mockImplementationOnce(
      () => new Promise<HistoryPage>((r) => (resolvePage = r)),
    );
    useSessions.setState({
      activeSessionId: "s1",
      history: {
        s1: {
          oldestRowId: 10,
          hasMore: true,
          loadingMore: false,
          generation: 1,
          epoch: 0,
        },
      },
      messages: {
        s1: [{ kind: "user", text: "original", at: 100 }],
      },
    });

    const p = useSessions.getState().loadOlderHistory("s1");
    expect(useSessions.getState().history["s1"]?.loadingMore).toBe(true);

    // Generation bumps (e.g. from resume or reopen)
    useSessions.setState((st) => ({
      history: {
        ...st.history,
        s1: { ...st.history["s1"]!, generation: 2, loadingMore: false },
      },
    }));

    resolvePage({
      rows: [msgRow({ id: 2, kind: "user", payloadJson: JSON.stringify({ text: "stale" }) })],
      hasMore: false,
      todos: null,
    });
    await p;

    expect(useSessions.getState().messages["s1"]).toEqual([
      { kind: "user", text: "original", at: 100 },
    ]);
  });

  it("loadOlderHistory discards response if session was deleted while fetch was in flight", async () => {
    let resolvePage: (page: HistoryPage) => void = () => {};
    vi.mocked(loadHistory).mockImplementationOnce(
      () => new Promise<HistoryPage>((r) => (resolvePage = r)),
    );
    useSessions.setState({
      activeSessionId: "s1",
      history: {
        s1: {
          oldestRowId: 10,
          hasMore: true,
          loadingMore: false,
          generation: 1,
          epoch: 0,
        },
      },
      messages: {
        s1: [{ kind: "user", text: "original", at: 100 }],
      },
    });

    const p = useSessions.getState().loadOlderHistory("s1");

    useSessions.setState((st) => {
      const { s1: _h, ...restH } = st.history;
      const { s1: _m, ...restM } = st.messages;
      return { history: restH, messages: restM };
    });

    resolvePage({
      rows: [msgRow({ id: 2, kind: "user", payloadJson: JSON.stringify({ text: "stale" }) })],
      hasMore: false,
      todos: null,
    });
    await p;

    expect(useSessions.getState().history["s1"]).toBeUndefined();
    expect(useSessions.getState().messages["s1"]).toBeUndefined();
  });

  it("loadOlderHistory discards an older page whose window was released and re-opened while it was in flight", async () => {
    // Greptile finding 2 (P1). The generation/epoch guard alone does not cover
    // this one, because RELEASE deletes the counters along with the window: the
    // re-opened window starts at `generation: 1, epoch: 0`, which is exactly what
    // an in-flight request captured before the release. So the stale reply passes
    // both guards and gets prepended into a window that does not connect to it —
    // a transcript whose head and tail are two disjoint pieces with everything
    // between them missing, and the old reply replaces the fresh cursor.
    //
    // The guard that survives a release is the DATA the request was made against:
    // `beforeId`. A re-opened tail window points at a different oldest row, so the
    // reply is refused without needing any counter to outlive the window.
    let resolveOlder: (page: HistoryPage) => void = () => {};
    vi.mocked(loadHistory).mockImplementationOnce(
      () => new Promise<HistoryPage>((r) => (resolveOlder = r)),
    );
    useSessions.setState({
      activeSessionId: "s1",
      historySessions: [info("s1", "/x"), info("other", "/x")],
      history: {
        s1: {
          oldestRowId: 10,
          hasMore: true,
          loadingMore: false,
          generation: 1,
          epoch: 0,
        },
      },
      messages: {
        s1: [
          { kind: "user", text: "middle-9", at: 9 },
          { kind: "user", text: "tail-500", at: 500 },
        ],
      },
    });

    // The older-page request is in flight, asking for rows before row 10.
    const older = useSessions.getState().loadOlderHistory("s1");

    // Navigate away: this releases BOTH `messages[s1]` and `history[s1]`.
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows: [msgRow({ id: 700, kind: "user", payloadJson: JSON.stringify({ text: "other" }) })],
      hasMore: false,
      todos: null,
    });
    useSessions.getState().openSession("other");
    await new Promise((r) => setTimeout(r, 0));
    expect(useSessions.getState().history).not.toHaveProperty("s1");

    // Re-open before the older page lands: a FRESH tail window, counters restarted.
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows: [
        msgRow({ id: 499, kind: "user", payloadJson: JSON.stringify({ text: "tail-499" }) }),
        msgRow({ id: 500, kind: "user", payloadJson: JSON.stringify({ text: "tail-500" }) }),
      ],
      hasMore: true,
      todos: null,
    });
    useSessions.getState().openSession("s1");
    await new Promise((r) => setTimeout(r, 0));

    const reopened = useSessions.getState().history["s1"]!;
    // The premise that makes this a bug and not a covered case: the re-opened
    // window's counters COLLIDE with the ones the in-flight request captured.
    expect({ generation: reopened.generation, epoch: reopened.epoch }).toEqual({
      generation: 1,
      epoch: 0,
    });
    const beforeRows = useSessions.getState().messages["s1"]!;

    // The stale reply finally lands — rows from BEFORE the release.
    resolveOlder({
      rows: [msgRow({ id: 2, kind: "user", payloadJson: JSON.stringify({ text: "ancient" }) })],
      hasMore: true,
      todos: null,
    });
    await older;

    const st = useSessions.getState();
    expect(st.messages["s1"]).toEqual(beforeRows);
    // And the cursor is the FRESH one, not the stale reply's.
    expect(st.history["s1"]!.oldestRowId).toBe(499);
  });

  it("loadOlderHistory resets loadingMore to false on error while preserving generation and hasMore", async () => {
    vi.mocked(loadHistory).mockRejectedValueOnce(new Error("network error"));
    const consoleError = vi.spyOn(console, "error").mockImplementation(() => {});
    useSessions.setState({
      activeSessionId: "s1",
      history: {
        s1: {
          oldestRowId: 10,
          hasMore: true,
          loadingMore: false,
          generation: 1,
          epoch: 0,
        },
      },
      messages: {
        s1: [{ kind: "user", text: "original", at: 100 }],
      },
    });

    await useSessions.getState().loadOlderHistory("s1");

    const hist = useSessions.getState().history["s1"];
    expect(hist?.loadingMore).toBe(false);
    expect(hist?.hasMore).toBe(true);
    expect(hist?.generation).toBe(1);
    expect(consoleError).toHaveBeenCalled();
    consoleError.mockRestore();
  });

  it("openSession seeds useInteractive.todos if page.todos is present and session not already in todos", async () => {
    const todos = [{ content: "Task 1", status: "pending" as const }];
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows: [],
      hasMore: false,
      todos,
    });
    useSessions.setState({
      activeSessionId: null,
      historySessions: [info("s-todo", "/x")],
    });

    useSessions.getState().openSession("s-todo");
    await new Promise((r) => setTimeout(r, 0));

    expect(useInteractive.getState().todos["s-todo"]).toEqual(todos);
  });

  it("openSession does NOT overwrite useInteractive.todos if session is already in todos", async () => {
    const existing = [{ content: "Existing Task", status: "completed" as const }];
    const fromPage = [{ content: "Stale Task", status: "pending" as const }];
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows: [],
      hasMore: false,
      todos: fromPage,
    });
    useInteractive.setState({ todos: { "s-todo": existing } });
    useSessions.setState({
      activeSessionId: null,
      historySessions: [info("s-todo", "/x")],
    });

    useSessions.getState().openSession("s-todo");
    await new Promise((r) => setTimeout(r, 0));

    expect(useInteractive.getState().todos["s-todo"]).toEqual(existing);
  });

  it("deleteSession cleans up history and clears todos", async () => {
    useSessions.setState({
      sessions: [info("s1", "/x")],
      messages: { s1: [{ kind: "user", text: "hi", at: 1 }] },
      history: {
        s1: { oldestRowId: 1, hasMore: false, loadingMore: false, generation: 1, epoch: 0 },
      },
    });
    useInteractive.setState({
      todos: { s1: [{ content: "do it", status: "pending" }] },
    });

    await useSessions.getState().deleteSession("s1");

    expect(useSessions.getState().history["s1"]).toBeUndefined();
    expect(useSessions.getState().messages["s1"]).toBeUndefined();
    expect(useInteractive.getState().todos["s1"]).toBeUndefined();
  });

  it("resumeSession resets window to tail, bumps generation, and seeds todos", async () => {
    const todos = [{ content: "Resume Task", status: "in_progress" as const }];
    const rows: MessageRow[] = [
      msgRow({ id: 50, kind: "user", payloadJson: JSON.stringify({ text: "tail" }) }),
    ];
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows,
      hasMore: true,
      todos,
    });
    useSessions.setState({
      activeSessionId: "s1",
      historySessions: [info("s1", "/x")],
      history: {
        s1: { oldestRowId: 10, hasMore: false, loadingMore: false, generation: 1, epoch: 0 },
      },
      messages: {
        s1: [
          { kind: "user", text: "prepended-old", at: 1 },
          { kind: "user", text: "tail", at: 50 },
        ],
      },
    });

    await useSessions.getState().resumeSession("s1");
    await new Promise((r) => setTimeout(r, 0));

    const hist = useSessions.getState().history["s1"];
    expect(hist).toEqual({
      oldestRowId: 50,
      hasMore: true,
      loadingMore: false,
      generation: 2,
      epoch: 1,
    });
    expect(useInteractive.getState().todos["s1"]).toEqual(todos);
    // Transcript reset to reloaded rows (deduped)
    expect(useSessions.getState().messages["s1"]).toEqual([
      { kind: "user", text: "tail", at: 1000 },
    ]);
  });

  it("resumeSession invalidates in-flight loadOlderHistory pages", async () => {
    let resolveOlderPage: (page: HistoryPage) => void = () => {};
    let resolveResumePage: (page: HistoryPage) => void = () => {};

    vi.mocked(loadHistory)
      .mockImplementationOnce(
        () => new Promise<HistoryPage>((r) => (resolveOlderPage = r)),
      )
      .mockImplementationOnce(
        () => new Promise<HistoryPage>((r) => (resolveResumePage = r)),
      );

    useSessions.setState({
      activeSessionId: "s1",
      historySessions: [info("s1", "/x")],
      history: {
        s1: {
          oldestRowId: 10,
          hasMore: true,
          loadingMore: false,
          generation: 1,
          epoch: 0,
        },
      },
      messages: {
        s1: [{ kind: "user", text: "initial", at: 100 }],
      },
    });

    const olderPromise = useSessions.getState().loadOlderHistory("s1");
    expect(useSessions.getState().history["s1"]?.loadingMore).toBe(true);

    const resumePromise = useSessions.getState().resumeSession("s1");
    await resumePromise;

    resolveOlderPage({
      rows: [
        msgRow({ id: 5, kind: "user", payloadJson: JSON.stringify({ text: "older-row" }) }),
      ],
      hasMore: false,
      todos: null,
    });
    await olderPromise;

    resolveResumePage({
      rows: [
        msgRow({ id: 20, kind: "user", payloadJson: JSON.stringify({ text: "tail-row" }) }),
      ],
      hasMore: false,
      todos: null,
    });
    await new Promise((r) => setTimeout(r, 0));

    const msgs = useSessions.getState().messages["s1"] ?? [];
    const texts = msgs.map((m) => (m.kind === "user" ? m.text : ""));
    expect(texts).not.toContain("older-row");
    expect(texts).toContain("tail-row");
    expect(useSessions.getState().history["s1"]?.loadingMore).toBe(false);
  });

  it("while resumeSession reload is pending, loadOlderHistory is a no-op", async () => {
    let resolveResumePage: (page: HistoryPage) => void = () => {};
    let resolveOlderPage: (page: HistoryPage) => void = () => {};

    vi.mocked(loadHistory)
      .mockImplementationOnce(
        () => new Promise<HistoryPage>((r) => (resolveResumePage = r)),
      )
      .mockImplementationOnce(
        () => new Promise<HistoryPage>((r) => (resolveOlderPage = r)),
      );

    useSessions.setState({
      activeSessionId: "s1",
      historySessions: [info("s1", "/x")],
      history: {
        s1: {
          oldestRowId: 10,
          hasMore: true,
          loadingMore: false,
          generation: 1,
          epoch: 0,
        },
      },
      messages: {
        s1: [{ kind: "user", text: "initial", at: 100 }],
      },
    });

    const resumePromise = useSessions.getState().resumeSession("s1");
    await resumePromise; // resume IPC returns; history reload is now pending

    // loadingMore must be true during the resume reload
    expect(useSessions.getState().history["s1"]?.loadingMore).toBe(true);

    // loadOlderHistory called while reload is pending should no-op
    await useSessions.getState().loadOlderHistory("s1");
    expect(vi.mocked(loadHistory)).toHaveBeenCalledTimes(1);
    expect(useSessions.getState().messages["s1"]).toEqual([
      { kind: "user", text: "initial", at: 100 },
    ]);

    // Now resolve the resume reload
    resolveResumePage({
      rows: [
        msgRow({ id: 20, kind: "user", payloadJson: JSON.stringify({ text: "tail-row" }) }),
      ],
      hasMore: true,
      todos: null,
    });
    await new Promise((r) => setTimeout(r, 0));

    expect(useSessions.getState().history["s1"]?.loadingMore).toBe(false);
    expect(useSessions.getState().messages["s1"]).toEqual([
      { kind: "user", text: "tail-row", at: 1000 },
    ]);

    // loadOlderHistory works again
    const olderPromise = useSessions.getState().loadOlderHistory("s1");
    expect(vi.mocked(loadHistory)).toHaveBeenCalledTimes(2);
    expect(useSessions.getState().history["s1"]?.loadingMore).toBe(true);

    resolveOlderPage({
      rows: [
        msgRow({ id: 5, kind: "user", payloadJson: JSON.stringify({ text: "older-row" }) }),
      ],
      hasMore: false,
      todos: null,
    });
    await olderPromise;

    expect(useSessions.getState().history["s1"]?.loadingMore).toBe(false);
    const texts = (useSessions.getState().messages["s1"] ?? []).map((m) =>
      m.kind === "user" ? m.text : "",
    );
    expect(texts).toEqual(["older-row", "tail-row"]);
  });

  it("resumeSession creates history entry when session has no history entry yet", async () => {
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows: [
        msgRow({ id: 1, kind: "user", payloadJson: JSON.stringify({ text: "hello" }) }),
      ],
      hasMore: false,
      todos: null,
    });

    useSessions.setState({
      activeSessionId: "s1",
      historySessions: [info("s1", "/x")],
      history: {},
      messages: {},
    });

    await useSessions.getState().resumeSession("s1");
    await new Promise((r) => setTimeout(r, 0));

    const hist = useSessions.getState().history["s1"];
    expect(hist).toEqual({
      oldestRowId: 1,
      hasMore: false,
      loadingMore: false,
      generation: 1,
      epoch: 1,
    });
  });

  it("resumeSession handles loadHistory rejection gracefully", async () => {
    const errorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
    vi.mocked(loadHistory).mockRejectedValueOnce(new Error("network error"));

    useSessions.setState({
      activeSessionId: "s1",
      historySessions: [info("s1", "/x")],
      history: {
        s1: {
          oldestRowId: 42,
          hasMore: true,
          loadingMore: false,
          generation: 1,
          epoch: 5,
        },
      },
      messages: {
        s1: [{ kind: "user", text: "keep-me", at: 100 }],
      },
    });

    await useSessions.getState().resumeSession("s1");
    await new Promise((r) => setTimeout(r, 0));

    const hist = useSessions.getState().history["s1"];
    expect(hist).toEqual({
      oldestRowId: 42,
      hasMore: true,
      loadingMore: false,
      generation: 1,
      epoch: 6,
    });
    expect(useSessions.getState().messages["s1"]).toEqual([
      { kind: "user", text: "keep-me", at: 100 },
    ]);
    expect(errorSpy).toHaveBeenCalled();
    errorSpy.mockRestore();
  });
});


describe("detachedSessions (EVERY stored session — the Space filter is gone)", () => {
  // THE PREDICATE IS UNCHANGED AND ITS FIRST ARGUMENT IS ALWAYS EMPTY.
  // `detachedSessions` answers "this row's `cwd` matches no Space row", and there
  // is no `spaces` slice to match against any more, so `SessionsSection` passes
  // `[]` and EVERY stored or archived Session comes back. The parameter stays
  // rather than being deleted because the function is pure and its contract is
  // still exactly this — the caller's input is what changed, and the caller is
  // one line.
  const stored = (sessionId: string, cwd: string): SessionInfo => ({
    sessionId,
    cwd,
    capabilities: {},
    archived: false,
  });
  const archived = (sessionId: string, cwd: string): SessionInfo => ({
    sessionId,
    cwd,
    capabilities: {},
    archived: true,
  });

  it("returns every stored row when no Space owns any of them", () => {
    const rows = detachedSessions([], [stored("h1", "/tmp/gamma")], [archived("a1", "/tmp/delta")], []);
    expect(rows.map((r) => r.sessionId)).toEqual(["h1", "a1"]);
    // The rows themselves are returned (not ids) — the Settings section
    // renders cwd/title straight off them.
    expect(rows[0]).toEqual(stored("h1", "/tmp/gamma"));
    expect(rows[1]).toEqual(archived("a1", "/tmp/delta"));
  });

  it("keeps input order: stored rows first, then archived, neither re-sorted", () => {
    // The order IS the store's input order — the user's MANUAL ORDER for the
    // stored rows, then the archived rows in theirs — and that is deliberate:
    // Settings → Detached sessions is a management list, not a recency list
    // (ADR 0075). With the Space filter gone this is the whole of what the section
    // shows, so the ordering rule now decides every row's position rather than a
    // subset of them.
    const rows = detachedSessions(
      [],
      [stored("h2", "/tmp/gamma"), stored("h1", "/tmp/delta")],
      [archived("a2", "/tmp/epsilon"), archived("a1", "/tmp/gamma")],
      [],
    );
    expect(rows.map((r) => r.sessionId)).toEqual(["h2", "h1", "a2", "a1"]);
  });

  it("returns [] for no input at all — the empty Space list is not a wildcard", () => {
    // The degenerate case, pinned because it is what a fresh install now looks
    // like: no rows, no Space rows, empty answer.
    expect(detachedSessions([], [], [], [])).toEqual([]);
  });
});

describe("sessionRecency (the recency + order side-channel, ADR 0075)", () => {
  // This file resets by hand-written key lists elsewhere; this describe uses the
  // shared `resetStores()` because the assertions below are about the store's
  // INITIAL shape, which is exactly what that helper installs (from zustand's own
  // `getInitialState()` capture, so a newly added field is covered for free).
  beforeEach(() => resetStores());
  afterEach(() => resetStores());

  it("the store starts with empty sessionRecency and sessionOrder maps (the closeReasons side-channel shape)", () => {
    // Both boot maps are `{}` before the boot fetch lands — the same shape
    // `closeReasons` starts with, and the reason `recencyOf` must answer `null`
    // rather than invent `0` for an id the map has never seen.
    expect(useSessions.getState().sessionRecency).toEqual({});
    expect(useSessions.getState().sessionOrder).toEqual({});
  });

  it("setSessionRecency reduces one row set into BOTH the per-id recency map and the per-id order map", () => {
    // ONE payload, TWO readings. The two maps are seeded from the SAME array on
    // purpose, so a setter that fills one and forgets the other is red here —
    // the single most likely way to ship ADR 0075 broken (a recency map with no
    // order map loses the one sequence; an order map with no recency map puts
    // position back in charge of the Landing Session).
    useSessions.getState().setSessionRecency([
      { sessionId: "s1", lastActiveAt: 9_000_000_000_000, sortOrder: 4 },
      { sessionId: "s2", lastActiveAt: 8_000_000_000_000, sortOrder: 1 },
    ]);
    expect(useSessions.getState().sessionRecency).toEqual({
      s1: 9_000_000_000_000,
      s2: 8_000_000_000_000,
    });
    expect(useSessions.getState().sessionOrder).toEqual({ s1: 4, s2: 1 });

    // A later row for a known id WINS in both maps: unlike the merge-only
    // `closeReasons` neighbour, these maps are a SNAPSHOT of the newest read
    // (D13), so a stale entry must not outlive the row it described.
    useSessions.getState().setSessionRecency([
      { sessionId: "s1", lastActiveAt: 9_500_000_000_000, sortOrder: 0 },
    ]);
    expect(useSessions.getState().sessionRecency).toEqual({
      s1: 9_500_000_000_000,
    });
    expect(useSessions.getState().sessionOrder).toEqual({ s1: 0 });
  });
});




describe("clearSessionState write-set contract (the session-keyed maps, finding 13/B4)", () => {
  // This file is ORDER-DEPENDENT (its blocks hand-reset the fields they happen
  // to remember), so this block owns the store wholesale on both sides of every
  // case — `resetStores` replaces each store with zustand's captured initial
  // state rather than merging, so no neighbour's leftovers can reach these
  // residue assertions and nothing here leaks forward. (`resetStores` cannot
  // reach the four module-`let`s of `sessions.ts`; nothing here needs them.)
  beforeEach(() => resetStores());
  afterEach(() => resetStores());

  /**
   * Every session-keyed map seeded for one surrogate id, plus all three row
   * lists and the active pointer holding the same id — so a retirement path
   * cannot pass by having cleared the easy field only. Two of the seeds are
   * DELIBERATELY at odds with what the close writes, to make a dropped merge
   * observable: `closeReasons` starts at `"error"` while the close closes with
   * `"user"` (a dropped merge leaves `"error"`), and `messages` holds a
   * PENDING tool-call so the close's `finalizeSessionMessages` shows up as a
   * `status: "failed"` flip.
   */
  const seed = {
    closeReasons: { s1: "error" as const },
    sessionRecency: { s1: 7 },
    sessionOrder: { s1: 3 },
    // The 12th map (spec D3): seeded so the `deleteSession` residue loop below
    // proves the KEY goes — an unseeded map would pass the loop for the wrong
    // reason (a key that was never there).
    messages: {
      s1: [
        {
          kind: "tool-call" as const,
          id: "t1",
          title: "T",
          status: "pending" as const,
          at: 1,
        },
      ],
    },
    configOptions: { s1: [] },
    contextUsage: { s1: { used: 1, window: 128000 } },
    compacting: { s1: "manual" as const },
    history: {
      s1: {
        oldestRowId: 1,
        hasMore: false,
        loadingMore: false,
        generation: 1,
        epoch: 0,
      },
    },
    inTurn: { s1: true },
    stopReasons: { s1: "end_turn" as const },
    stalled: { s1: { at: 1, crashLog: null } },
    sessions: [info("s1", "/x")],
    historySessions: [info("s1", "/x")],
    archivedSessions: [info("s1", "/x")],
    activeSessionId: "s1",
  };

  it("deleteSession clears ALL 12 session-keyed maps (failing-first: residue pin)", async () => {
    useSessions.setState(seed);
    await useSessions.getState().deleteSession("s1");
    const st = useSessions.getState();
    for (const field of SESSION_KEYED_FIELDS) {
      // ONE-ARG matcher, message on `expect`: `not.toHaveProperty("s1")` fails
      // iff the key survived (or holds a non-undefined value — for the widened
      // clear both are residue). The two-arg `not.toHaveProperty("s1", msg)`
      // would compare the value to a message STRING and pass vacuously.
      expect(st[field], `${field} left a stale key`).not.toHaveProperty("s1");
    }
    expect(st.sessions).toEqual([]);
    expect(st.historySessions).toEqual([]);
    expect(st.archivedSessions).toEqual([]);
    expect(st.activeSessionId).toBeNull();
  });


});

describe("the eviction keep-set's ONE gap: the two statements between addUserMessage and beginTurn (#155 review, Finding 6)", () => {
  // WHAT THIS IS, and what it deliberately is NOT. `releaseUnseenTranscripts`'
  // keep-set is `keepSessionId` ∪ live ids ∪ `inTurn` ids ∪ Subagent child/parent
  // ids. Every Session the user is typing into is covered by one of those EXCEPT
  // in ONE window: `useChatPromptDispatch`'s send tail runs
  //
  //     addUserMessage(sessionId, text, imageRefs);   // ← the bubble is in the store
  //     beginTurn(sessionId);                        // ← only NOW is the id `inTurn`
  //
  // so between those two statements the id is neither live (a stored/resumed
  // Session that has closed is not in `sessions`), nor `inTurn`, nor a Subagent
  // relation. A navigation landing in that gap evicts the transcript holding the
  // prompt the user just typed.
  //
  // THE BEHAVIOUR IS ACCEPTED, AND THIS TEST DOES NOT TRY TO CHANGE IT. The
  // window carries no `await` (the two calls are adjacent, with nothing between
  // them that can yield), so on the shipped path nothing can interleave there —
  // the exposure is a store subscriber reacting synchronously to the new message,
  // which is exactly what this test drives, because that is the only shape the
  // gap can actually take. And the loss is the BUBBLE, not the prompt: the row is
  // written by `send_prompt` on the Rust side, which goes straight through
  // `self.driver.db` and is NOT batched (see `storage/batching.rs`'s "three honest
  // limits" — the `send_prompt` user row bypasses the persister entirely), so it
  // is on disk before the next paint and comes back on re-open.
  //
  // SO WHAT IS PINNED is the RECOVERY, which is the half that could silently
  // rot: re-open has to actually re-fetch, and it re-fetches only because
  // `releaseUnseenTranscripts` deletes the pagination window and its cursor
  // TOGETHER (the stale-cursor trap). If a future change kept `history[id]`
  // alive across a release, `openSession`'s loaded test would read "already
  // loaded", the re-fetch would be skipped, and the prompt would be gone from the
  // screen for good. That is the regression this test goes red for.
  beforeEach(() => resetStores());
  afterEach(() => resetStores());

  it("a navigation inside the addUserMessage→beginTurn window drops the bubble, and re-opening brings the row back", async () => {
    const PROMPT = "the prompt typed inside the window";
    // A STORED session, not a live one — the only shape the gap can bite. A live
    // id is in `sessions` and the keep-set never releases it.
    useSessions.setState({
      sessions: [],
      historySessions: [info("gap", "/a")],
      activeSessionId: "gap",
      inTurn: {},
      // The transcript the session already had, hydrated from its rows.
      messages: {
        gap: [{ kind: "agent-text", messageId: "m1", text: "an earlier answer", at: 1 }],
      },
      history: {
        gap: {
          oldestRowId: 7,
          hasMore: false,
          loadingMore: false,
          generation: 0,
          epoch: 0,
        },
      },
    });

    // The interleaving itself, and the only honest way to produce it: zustand
    // notifies subscribers SYNCHRONOUSLY at the end of `setState`, so a subscriber
    // that navigates runs between `addUserMessage` and `beginTurn` — inside the
    // window, with `inTurn` still unset for `gap`. That is the premise, and it is
    // asserted below rather than assumed.
    let navigations = 0;
    const unsub = useSessions.subscribe(() => {
      if (navigations > 0) return; // fire ONCE, on the first `set` it sees
      if (useSessions.getState().messages.gap === undefined) return;
      navigations += 1;
      useSessions.getState().openSession("other");
    });

    // ── Statement 1 of the send tail ────────────────────────────────────────
    useSessions.getState().addUserMessage("gap", PROMPT);
    unsub();
    expect(navigations).toBe(1);

    // THE PREMISE, pinned: the navigation really did land inside the window, and
    // `gap` was in no arm of the keep-set when it ran.
    expect(useSessions.getState().inTurn.gap).toBeUndefined();
    expect(useSessions.getState().messages.gap).toBeUndefined();
    // …and the cursor went WITH the transcript, which is what makes the recovery
    // below possible at all.
    expect(useSessions.getState().history.gap).toBeUndefined();

    // ── Statement 2 of the send tail ────────────────────────────────────────
    useSessions.getState().beginTurn("gap");
    expect(useSessions.getState().inTurn.gap).toBe(true);
    // Setting the flag afterwards does NOT undo the release — `inTurn` keeps an id
    // from being evicted NEXT time, it does not resurrect rows already dropped.
    expect(useSessions.getState().messages.gap).toBeUndefined();

    // ── The recovery ────────────────────────────────────────────────────────
    // `sendPrompt` now runs and the Rust command writes the user row DIRECTLY
    // (unbatched, `agent/session/mod.rs` → `self.driver.db`), so by the time the
    // user navigates back the row is in the database. The mock returns what the
    // command would have persisted: the earlier answer, plus the prompt.
    vi.mocked(loadHistory).mockImplementationOnce(() =>
      Promise.resolve<HistoryPage>({
        rows: [
          msgRow({
            id: 7,
            sessionId: "gap",
            kind: "agent-text",
            messageKey: "m1",
            payloadJson: JSON.stringify({ text: "an earlier answer" }),
            createdAt: 1,
          }),
          msgRow({
            id: 8,
            sessionId: "gap",
            kind: "user",
            payloadJson: JSON.stringify({ text: PROMPT }),
            createdAt: 2,
          }),
        ],
        hasMore: false,
        todos: null,
      }),
    );

    useSessions.getState().openSession("gap");
    await vi.waitFor(() => {
      const transcript = useSessions.getState().messages.gap;
      expect(transcript?.map((m) => (m.kind === "user" ? m.text : m.kind))).toEqual([
        "agent-text",
        PROMPT,
      ]);
    });

    // The prompt is back, and the whole transcript with it — not the one-row
    // transcript `addUserMessage` alone would have left behind.
    const recovered = useSessions.getState().messages.gap ?? [];
    expect(recovered).toHaveLength(2);
    expect(recovered[1]).toMatchObject({ kind: "user", text: PROMPT });
    expect(loadHistory).toHaveBeenCalledWith("gap", {
      limit: INITIAL_HISTORY_PAGE,
    });
  });
});

describe("the truncated-turn disposition survives a restart (ADR 0108)", () => {
  // `stopReasons` is an in-memory map with NO `persist` middleware and it is a
  // member of `SESSION_KEYED_FIELDS`, so it is CLEARED by a restart and never
  // restored — after which `TranscriptFooter`'s `!stopReason` short-circuit
  // renders nothing for EVERY session, truncated or not. The disposition is
  // already durable (the engine persists the notice as a `kind='agent-text'`
  // row on the fresh key `{stamp}:truncate:N` whose payload carries
  // `disposition: "length"`), so the fix is a READ: `dispositionFromRows` maps
  // the last row of the history page and `openSession` / `resumeSession` seed
  // the EXISTING map from it. No thirteenth session-keyed field (the pin below),
  // no `stopReason` column on `sessions`.
  beforeEach(() => {
    resetStores();
    vi.mocked(loadHistory).mockClear();
    vi.mocked(loadHistory).mockResolvedValue({ rows: [], hasMore: false, todos: null });
  });
  afterEach(() => resetStores());

  const tick = () => new Promise((r) => setTimeout(r, 0));

  /** The persisted truncation notice — the LAST row of the page. */
  const truncateRow = (id: number): MessageRow =>
    msgRow({
      id,
      kind: "agent-text",
      messageKey: "a3f9c1:truncate:0",
      payloadJson: JSON.stringify({
        text: "Response was truncated before completion",
        disposition: "length",
      }),
      createdAt: 2000,
    });

  it("openSession seeds stopReasons from a truncation notice on the last row", async () => {
    // A STORED (closed) session — a live id returns before the fetch, because a
    // live transcript is owned by its frames, not by a history page.
    useSessions.setState({
      activeSessionId: null,
      historySessions: [info("s1", "/x")],
      stopReasons: {},
    });
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows: [
        msgRow({ id: 7, kind: "user", payloadJson: JSON.stringify({ text: "go" }) }),
        truncateRow(8),
      ],
      hasMore: false,
      todos: null,
    });

    useSessions.getState().openSession("s1");
    await tick();

    expect(useSessions.getState().stopReasons["s1"]).toBe("max_tokens");
  });

  it("resumeSession seeds stopReasons from a truncation notice on the last row", async () => {
    useSessions.setState({
      activeSessionId: "s1",
      historySessions: [info("s1", "/x")],
      stopReasons: {},
    });
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows: [truncateRow(9)],
      hasMore: false,
      todos: null,
    });

    await useSessions.getState().resumeSession("s1");
    await tick();

    expect(useSessions.getState().stopReasons["s1"]).toBe("max_tokens");
  });

  // (issue #193) The capped notice is the SAME row shape with a different
  // `disposition` value, and it needs the SAME hydration. Without the
  // `dispositionFromRows` mapping the footer silently disappears after a restart
  // for a turn the engine stopped — the exact regression class ADR 0108's
  // amendment exists to prevent, arriving for the second disposition. Both doors
  // are pinned because both seed independently.
  //
  // The fixture rides its OWN message key (`{stamp}:cap:N`, engine `normalize.rs`'s
  // `cap_id()`), NOT #190's `{stamp}:truncate:N`. Hydration reads only `kind` +
  // `payloadJson` and would pass either way, so the key is spelled correctly only
  // to keep this a faithful recipe for what the engine actually writes.
  const cappedRow = (id: number): MessageRow =>
    msgRow({
      id,
      kind: "agent-text",
      messageKey: "a3f9c1:cap:0",
      payloadJson: JSON.stringify({
        text: "Turn stopped by the agent's own turn limit",
        disposition: "max_turn_requests",
      }),
      createdAt: 2000,
    });

  it("openSession seeds stopReasons from a CAPPED notice on the last row", async () => {
    useSessions.setState({
      activeSessionId: null,
      historySessions: [info("s1", "/x")],
      stopReasons: {},
    });
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows: [
        msgRow({ id: 7, kind: "user", payloadJson: JSON.stringify({ text: "go" }) }),
        cappedRow(8),
      ],
      hasMore: false,
      todos: null,
    });

    useSessions.getState().openSession("s1");
    await tick();

    expect(useSessions.getState().stopReasons["s1"]).toBe("max_turn_requests");
  });

  it("resumeSession seeds stopReasons from a CAPPED notice on the last row", async () => {
    useSessions.setState({
      activeSessionId: "s1",
      historySessions: [info("s1", "/x")],
      stopReasons: {},
    });
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows: [cappedRow(9)],
      hasMore: false,
      todos: null,
    });

    await useSessions.getState().resumeSession("s1");
    await tick();

    expect(useSessions.getState().stopReasons["s1"]).toBe("max_turn_requests");
  });

  it("openSession writes NOTHING when the last row carries no disposition", async () => {
    // Two failure modes this pins at once. Writing `undefined` for "no row"
    // would CLOBBER the value the pin `a Flush whose attachment READ fails
    // settles NO turn and keeps the previous stop reason` protects; writing
    // `"end_turn"` would RESURRECT a reason for a turn that never reported one
    // (and `TranscriptFooter` renders for anything but `end_turn`/absent, so a
    // fabricated value is a fabricated footer).
    useSessions.setState({
      activeSessionId: null,
      historySessions: [info("s1", "/x")],
      stopReasons: { s1: "end_turn" as const },
    });
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows: [
        truncateRow(8),
        msgRow({
          id: 9,
          kind: "agent-text",
          messageKey: "b7d2e0:m1",
          payloadJson: JSON.stringify({ text: "A complete reply." }),
        }),
      ],
      hasMore: false,
      todos: null,
    });

    useSessions.getState().openSession("s1");
    await tick();

    expect(useSessions.getState().stopReasons["s1"]).toBe("end_turn");
  });

  it("openSession leaves the key ABSENT (not undefined, not end_turn) when nothing was seeded", async () => {
    useSessions.setState({
      activeSessionId: null,
      historySessions: [info("s1", "/x")],
      stopReasons: {},
    });
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows: [
        msgRow({ id: 9, kind: "user", payloadJson: JSON.stringify({ text: "go" }) }),
      ],
      hasMore: false,
      todos: null,
    });

    useSessions.getState().openSession("s1");
    await tick();

    expect(useSessions.getState().stopReasons, "a no-disposition page wrote a key").not.toHaveProperty("s1");
  });

  it("resumeSession writes NOTHING when the last row carries no disposition", async () => {
    useSessions.setState({
      activeSessionId: "s1",
      historySessions: [info("s1", "/x")],
      stopReasons: { s1: "refusal" as const },
    });
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows: [
        msgRow({
          id: 9,
          kind: "agent-text",
          messageKey: "b7d2e0:m1",
          payloadJson: JSON.stringify({ text: "A complete reply." }),
        }),
      ],
      hasMore: false,
      todos: null,
    });

    await useSessions.getState().resumeSession("s1");
    await tick();

    expect(useSessions.getState().stopReasons["s1"]).toBe("refusal");
  });

  it("seeds UNCONDITIONALLY when a disposition is found, overwriting a stale map entry", async () => {
    // THE DELIBERATE DEVIATION from the `todos` / `seedCostFromRow` precedent
    // above, which seeds only when NO entry exists so a live value is never
    // clobbered. Here the direction is reversed on purpose: after a crash or a
    // restart the ROW is the record of what actually ended the newest turn and
    // it is FRESHER than whatever the in-memory map survived with. Harmonising
    // this back to `!(sessionId in …)` restores the bug this block exists to
    // fix — a stale `end_turn` (or a stale reason for a different turn) would
    // outlive the truncation the row says happened.
    useSessions.setState({
      activeSessionId: null,
      historySessions: [info("s1", "/x")],
      stopReasons: { s1: "end_turn" as const },
    });
    vi.mocked(loadHistory).mockResolvedValueOnce({
      rows: [truncateRow(9)],
      hasMore: false,
      todos: null,
    });

    useSessions.getState().openSession("s1");
    await tick();

    expect(useSessions.getState().stopReasons["s1"]).toBe("max_tokens");
  });
});
