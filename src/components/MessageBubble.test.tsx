import { act, fireEvent, render, screen } from "@testing-library/react";
import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import ReactMarkdown from "react-markdown";
import MessageBubble from "./MessageBubble";
import type { Message } from "../store/sessions";
import { expandMentions, expandSkillMentions } from "../lib/skills";
import type {
  AgentDefinitionDto,
  SkillInfo,
} from "../lib/tauri";
import { useSubagents } from "../store/subagents";
import { resetStores } from "../test/resetStores";

/** A full `SkillInfo` fixture (mirrors the `skills.test.ts` factory). */
function makeSkill(overrides: Partial<SkillInfo> = {}): SkillInfo {
  return {
    name: "debug",
    description: "A debug skill",
    path: "/s/.agents/skills/debug/SKILL.md",
    dir: "/s/.agents/skills/debug",
    scope: "space",
    body: "Step 1. Step 2.",
    disableModelInvocation: false,
    shadowed: [],
    ...overrides,
  };
}

/** An `AgentDefinitionDto` fixture (the `@`-mention catalog row). */
function makeAgent(overrides: Partial<AgentDefinitionDto> = {}): AgentDefinitionDto {
  return {
    name: "scout",
    description: "Fast recon.",
    model: null,
    scope: "user",
    ...overrides,
  };
}

// Spy on the markdown renderer: the streaming-perf test below counts how
// often it runs when a bubble re-renders with an UNCHANGED message
// reference (what happens to every non-touched bubble when a new thought
// chunk arrives — the reducer only replaces the last message object).
vi.mock("react-markdown", () => ({ default: vi.fn() }));
const markdownSpy = ReactMarkdown as unknown as ReturnType<typeof vi.fn>;

afterEach(() => {
  vi.useRealTimers();
  markdownSpy.mockClear();
});

describe("MessageBubble", () => {
  it("renders agent-thought as collapsed Reasoning block", () => {
    const message: Message = { kind: "agent-thought", messageId: "m1", text: "pondering", at: 1 };
    render(<MessageBubble message={message} />);
    
    // Check for "Thought" label and "a few seconds"
    expect(screen.getByText("Thought")).toBeTruthy();
    expect(screen.getByText("a few seconds")).toBeTruthy();
    
    // Content should be absent (Reasoning component behavior)
    expect(screen.queryByText("pondering")).toBeNull();
  });

  it("renders agent-thought as streaming with isStreaming", () => {
    const message: Message = { kind: "agent-thought", messageId: "m1", text: "pondering", at: 1 };
    render(<MessageBubble message={message} isStreaming={true} />);
    
    // Trigger should show "Thinking"
    expect(screen.getByText("Thinking")).toBeTruthy();
    expect(screen.getByText("pondering")).toBeTruthy(); // streaming content is visible
  });

  it("renders existing kinds unaffected", () => {
    const userMsg: Message = { kind: "user", text: "hello", at: 1 };
    render(<MessageBubble message={userMsg} />);
    expect(screen.getByText("hello")).toBeTruthy();
  });

  // --- User-message images: read-only thumbnail grid (the transcript is
  // history — no remove buttons). ---

  it("renders a user message's images as a read-only thumbnail grid", () => {
    const message: Message = {
      kind: "user",
      text: "look",
      at: 1,
      images: [{ name: "a.png", mimeType: "image/png", sizeBytes: 3, data: "AQID" }],
    };
    render(<MessageBubble message={message} />);
    const img = screen.getByAltText("a.png");
    expect(img.getAttribute("src")).toBe("data:image/png;base64,AQID");
  });

  it("renders an image-only user message (empty text)", () => {
    const message: Message = {
      kind: "user",
      text: "",
      at: 1,
      images: [{ name: "a.png", mimeType: "image/png", sizeBytes: 3, data: "AQID" }],
    };
    render(<MessageBubble message={message} />);
    expect(screen.getByAltText("a.png")).toBeTruthy();
  });

  it("renders a plain user message (no images) without an <img>", () => {
    const message: Message = { kind: "user", text: "hello", at: 1 };
    render(<MessageBubble message={message} />);
    expect(screen.getByText("hello")).toBeTruthy();
    expect(screen.queryByRole("img")).toBeNull();
    // The wrapping lives on the BAND, not on the unit wrapper (`firstElementChild`
    // is now the wrapper, so reaching by position would assert nothing).
    const userContainer = screen.getByTestId("user-band");
    expect(userContainer.className).toContain("[overflow-wrap:anywhere]");
    expect(userContainer.className).not.toContain("break-words");
  });

  // --- The user's text sits on the composer's own surface, right-aligned and
  // content-width (capped at 85%). ---

  it("paints the user's text on the COMPOSER's fill, right-aligned and shrink-wrapped (not full width)", () => {
    const message: Message = { kind: "user", text: "hello", at: 1 };
    render(<MessageBubble message={message} />);
    const unit = screen.getByTestId("user-message");
    const unitTokens = unit.className.split(/\s+/);
    expect(unitTokens).toContain("flex");
    expect(unitTokens).toContain("flex-col");
    expect(unitTokens).toContain("items-end");

    const band = screen.getByTestId("user-band");
    const bandTokens = band.className.split(/\s+/);
    expect(bandTokens).toContain("bg-composer");
    expect(bandTokens).toContain("w-fit");
    expect(bandTokens).toContain("max-w-[85%]");
    expect(bandTokens).toContain("rounded-xl");
    expect(band.className).not.toContain("border");
  });

  it("renders Resend and Edit icons under a user message when callbacks are provided and respects disabled state", () => {
    const onResend = vi.fn();
    const onEdit = vi.fn();
    const message: Message = { kind: "user", text: "retry me", at: 42 };
    const { rerender } = render(
      <MessageBubble
        message={message}
        onResendUserMessage={onResend}
        onEditUserMessage={onEdit}
      />,
    );

    const actions = screen.getByTestId("user-message-actions");
    const actionTokens = actions.className.split(/\s+/);
    expect(actionTokens).toContain("self-end");
    expect(actionTokens).toContain("pr-3");
    const resendBtn = screen.getByTestId("resend-user-message");
    const editBtn = screen.getByTestId("edit-user-message");
    expect(actions.contains(resendBtn)).toBe(true);
    expect(actions.contains(editBtn)).toBe(true);

    fireEvent.click(resendBtn);
    expect(onResend).toHaveBeenCalledWith(message);
    fireEvent.click(editBtn);
    expect(onEdit).toHaveBeenCalledWith(message);

    // Disabled state prevents firing while a turn/rewind is in flight.
    onResend.mockClear();
    onEdit.mockClear();
    rerender(
      <MessageBubble
        message={message}
        onResendUserMessage={onResend}
        onEditUserMessage={onEdit}
        userActionsDisabled={true}
      />,
    );
    expect((screen.getByTestId("resend-user-message") as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByTestId("edit-user-message") as HTMLButtonElement).disabled).toBe(true);

    // Omitting both callbacks renders no action bar (e.g. read-only subagent view).
    rerender(<MessageBubble message={message} />);
    expect(screen.queryByTestId("user-message-actions")).toBeNull();
  });

  it("puts the 20px on the USER MESSAGE, not on the band", () => {
    // `my-5` = 20px on this scale (`--spacing` is `.25rem`; the root font-size
    // is never overridden, and `--ui-font-size` drives only the text tokens).
    // The margin belongs on the UNIT because the mention rows and the image
    // grid are SIBLINGS of the band — 8px below it via `mt-2` — so a margin on
    // the band would push a sentence away from its OWN annotations while
    // leaving those annotations 12px from the next message. Measured both ways
    // in a browser: on the band, band→annotation = 28px and annotation→next =
    // 12px (the association inverts); on the unit, band→annotation = 8px and
    // the whole message stands 32px from a plain neighbour (48px beside a tool
    // row, where the breathing `mt-4` stacks).
    const message: Message = {
      kind: "user",
      text: expandMentions("ping @scout", {
        skills: [],
        agents: [makeAgent()] }),
      at: 1,
    };
    render(<MessageBubble message={message} />);
    expect(screen.getByTestId("user-message").className).toContain("my-5");
    // The band itself carries NO margin, so the annotation row keeps its 8px.
    expect(screen.getByTestId("user-band").className).not.toContain("my-");
  });

  it("keeps the mention rows OUT of the band (they paint bg-input, which would vanish in it)", () => {
    const message: Message = {
      kind: "user",
      text: expandMentions("ping @scout", {
        skills: [],
        agents: [makeAgent()] }),
      at: 1,
    };
    const { container } = render(<MessageBubble message={message} />);
    const band = screen.getByTestId("user-band");
    expect(screen.getByText("Agent")).toBeTruthy();
    // The chip row is a SIBLING of the band, never a descendant: in the default
    // palettes `--color-input` == `--color-composer`, so a `bg-input` card
    // inside the band would have an edge of exactly the band's colour.
    expect(band.textContent).toBe("ping @scout");
    expect(container.querySelector(".bg-input")!.closest('[data-testid="user-band"]')).toBeNull();
  });

  // --- The agent's reply rides a BAND (the mirror of the user band) + the
  // copy button that lives OUTSIDE it. ---

  it("paints the agent's reply on the COMPOSER's fill (the user band's token, not a copy of its hex)", () => {
    // Same reasoning as the user band: `--color-composer` is the TOKEN the
    // palette owns, so a theme that moves it moves BOTH bands together. A
    // hardcoded hex here would drift the moment a palette moves the token.
    const message: Message = {
      kind: "agent-text",
      messageId: "m1",
      text: "the reply",
      at: 1,
    };
    render(<MessageBubble message={message} />);
    const band = screen.getByTestId("agent-band");
    expect(band.className).toContain("bg-composer");
    expect(band.className).toContain("rounded-xl");
    expect(band.className).toContain("px-3");
    expect(band.className).toContain("py-2");
    expect(band.className).toContain("text-ui-base");
    expect(band.className).toContain("text-foreground");
    // `[overflow-wrap:anywhere]` stays OFF: the user band needs it because it
    // renders the raw sentence (a long URL must break), while `AgentMarkdown`
    // renders block elements that prose already wraps.
    expect(band.className).not.toContain("[overflow-wrap:anywhere]");
    // And the reply's text rides the band: `AgentMarkdown`'s root is the band's
    // own child (`react-markdown` is mocked in this file, so the root is the
    // deepest node available here — the markdown scale itself is pinned by
    // `MessageBubble.markdown.test.tsx`).
    const root = screen.getByTestId("agent-band").firstElementChild;
    expect(root).toBeTruthy();
    expect(root!.className).toContain("leading-[1.75]");
  });

  it("shrink-wraps short replies and keeps symmetric transcript spacing (no -mt-2 or mb-5)", () => {
    const message: Message = {
      kind: "agent-text",
      messageId: "m1",
      text: "the reply",
      at: 1,
    };
    render(<MessageBubble message={message} />);
    const tokens = screen.getByTestId("agent-band").className.split(/\s+/);
    expect(tokens).toContain("w-fit");
    expect(tokens).toContain("max-w-full");
    expect(tokens).toContain("bg-composer");
    expect(tokens).toContain("rounded-xl");
    expect(tokens).not.toContain("-mt-2");
    expect(tokens).not.toContain("my-5");

    const actionTokens = screen.getByTestId("message-actions").className.split(/\s+/);
    expect(actionTokens).toContain("mt-1.5");
    expect(actionTokens).not.toContain("mb-5");
  });

  it("returns a fragment (band + message-actions), so the markdown root keeps its DOM path", () => {
    // `MessageBubble.markdown.test.tsx` walks
    // `container.firstElementChild.firstElementChild` to reach the markdown
    // root; wrapping the two nodes in a `<div>` would shift that path by one.
    const message: Message = {
      kind: "agent-text",
      messageId: "m1",
      text: "the reply",
      at: 1,
    };
    const { container } = render(<MessageBubble message={message} />);
    expect(container.firstElementChild).toBe(screen.getByTestId("agent-band"));
    // The action bar is the band's SIBLING — not inside the band.
    const actions = screen.getByTestId("message-actions");
    const button = screen.getByTestId("copy-response");
    expect(screen.getByTestId("agent-band").contains(actions)).toBe(false);
    expect(actions.parentElement).toBe(container);
    expect(actions.contains(button)).toBe(true);
  });

  it("renders the copy response button WITHOUT any hover or focus (it is always visible)", () => {
    const message: Message = {
      kind: "agent-text",
      messageId: "m1",
      text: "the reply",
      at: 1,
    };
    render(<MessageBubble message={message} />);
    // No `fireEvent.mouseOver`, no `focus()` — the node is simply there.
    expect(screen.getByTestId("copy-response")).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Copy response" }),
    ).toBeTruthy();
  });

  it("sits the action bar (copy + relative timestamp with hover date/time) at the bottom-left edge of the row", () => {
    const sentAt = Date.now() - 10 * 60_000;
    const message: Message = {
      kind: "agent-text",
      messageId: "m1",
      text: "the reply",
      at: sentAt,
    };
    render(<MessageBubble message={message} />);
    const actions = screen.getByTestId("message-actions");
    const actionTokens = actions.className.split(/\s+/);
    expect(actionTokens).toContain("self-start");
    expect(actionTokens).toContain("pl-3");
    expect(actionTokens).not.toContain("self-end");
    const timestamp = screen.getByTestId("message-timestamp");
    expect(actions.contains(timestamp)).toBe(true);
    expect(timestamp.textContent).toBe("10m");
    expect(timestamp.getAttribute("title")).toBeTruthy();
  });

  it("copies the reply's RAW markdown (not the rendered output) and confirms visibly", async () => {
    const raw = "Use `npm test`:\n\n| a | b |\n| - | - |\n| 1 | 2 |\n";
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    const message: Message = {
      kind: "agent-text",
      messageId: "m1",
      text: raw,
      at: 1,
    };
    render(<MessageBubble message={message} />);
    fireEvent.click(screen.getByTestId("copy-response"));
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });
    // Byte-for-byte the PROP: backticks and table pipes intact (a rendered-DOM
    // read-back would lose both).
    expect(writeText).toHaveBeenCalledWith(raw);
    expect(
      screen.getByRole("button", { name: "Copied" }),
    ).toBeTruthy();
    expect(
      screen.queryByRole("button", { name: "Copy response" }),
    ).toBeNull();
  });

  it("resets the response copy button from Copied back to Copy response after 1.5s", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    const message: Message = {
      kind: "agent-text",
      messageId: "m1",
      text: "the reply",
      at: 1,
    };
    const { unmount } = render(<MessageBubble message={message} />);
    fireEvent.click(screen.getByTestId("copy-response"));
    vi.useFakeTimers();
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(screen.queryByRole("button", { name: "Copied" })).toBeTruthy();
    expect(vi.getTimerCount()).toBe(1);
    await act(async () => {
      vi.advanceTimersByTime(1500);
      await Promise.resolve();
    });
    expect(
      screen.queryByRole("button", { name: "Copy response" }),
    ).toBeTruthy();
    expect(vi.getTimerCount()).toBe(0);
    // The unmount cleanup clears the pending timer (no `setState` on a dead tree).
    fireEvent.click(screen.getByTestId("copy-response"));
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(vi.getTimerCount()).toBe(1);
    act(() => {
      unmount();
    });
    expect(vi.getTimerCount()).toBe(0);
  });

  it("excludes thinking from the copy button (thoughts are a different render unit)", () => {
    const message: Message = {
      kind: "agent-text",
      messageId: "m1",
      text: "the reply",
      at: 1,
    };
    render(<MessageBubble message={message} />);
    // No thought text anywhere in the bubble, and the ONE button it owns is the
    // response copy — the `Thought` row is a separate `agent-thought` unit.
    expect(screen.getByTestId("copy-response")).toBeTruthy();
    expect(screen.queryByText("Thought")).toBeNull();
  });

  it("skips re-rendering when the message reference is unchanged (streaming perf)", () => {
    // A live thought chunk replaces ONLY the trailing message object in the
    // reducer; every other bubble gets the SAME reference. Re-rendering all
    // of them (incl. a full ReactMarkdown re-parse per agent-text bubble)
    // on every chunk is what made the app render real slow — the bubble
    // must be memoized so only the changed bubble re-renders.
    const message: Message = { kind: "agent-text", messageId: "m1", text: "hello world", at: 1 };
    const { rerender } = render(<MessageBubble message={message} />);
    const first = markdownSpy.mock.calls.length;
    expect(first).toBe(1);
    rerender(<MessageBubble message={message} />);
    expect(markdownSpy.mock.calls.length).toBe(first);
  });

  // --- `subagent` tool call: render the `SubagentDelegatingCard` (not the
  // plain `ToolCallCard`); every other tool is unchanged. ---

  beforeEach(() => resetStores());

  it("renders a subagent tool call as SubagentDelegatingCard (not the plain ToolCallCard)", () => {
    const message: Message = {
      kind: "tool-call",
      id: "t1",
      title: "subagent",
      status: "pending",
      at: 1,
    };
    render(<MessageBubble message={message} sessionId="main1" />);
    // The card ships COLLAPSED, so the empty-state marker is not on the first
    // paint: expand via the header toggle or this asserts against a body that
    // was never rendered.
    fireEvent.click(screen.getByTestId("tool-call-toggle"));
    // No seeded entries → the empty-state marker, unique to the nested
    // `SubagentDelegatingCard`, is visible.
    expect(screen.getByText("No subagents yet.")).toBeTruthy();
    // The plain `ToolCallCard` is collapsed by default and shows "No
    // output." when expanded — toggling here must NOT surface a plain-card
    // body (the nested card's empty state just hides).
    act(() => {
      fireEvent.click(screen.getByRole("button"));
    });
    expect(screen.queryByText("No subagents yet.")).toBeNull();
    expect(screen.queryByText("No output.")).toBeNull();
  });

  it("renders a non-subagent tool call as the plain ToolCallCard (unchanged)", () => {
    const message: Message = {
      kind: "tool-call",
      id: "t1",
      title: "bash",
      status: "completed",
      rawInput: { command: "ls -la" },
      at: 1,
    };
    render(<MessageBubble message={message} />);
    expect(screen.getByText("Ran")).toBeTruthy();
    expect(screen.getByText("ls -la")).toBeTruthy();
    // No `SubagentDelegatingCard` for a plain tool.
    expect(screen.queryByText("No subagents yet.")).toBeNull();
  });

  it("renders the session's subagent rows nested under the subagent tool call", () => {
    useSubagents.getState().addSession({
      sessionId: "sub1",
      parentSessionId: "main1",
      agentName: "reviewer",
      task: "review the diff",
      status: "running",
    });
    const message: Message = {
      kind: "tool-call",
      id: "t1",
      title: "subagent",
      status: "pending",
      at: 1,
    };
    render(<MessageBubble message={message} sessionId="main1" />);
    // The card ships COLLAPSED; the header toggle reveals the nested rows.
    fireEvent.click(screen.getByTestId("tool-call-toggle"));
    // SCOPED, and the scoping is load-bearing rather than cosmetic. The collapsed
    // header now prints an AGGREGATE whose segment 1 is the child's AGENT NAME, so
    // the header's summary span holds `"reviewer · <clock>"` — and RTL matches a
    // node whose OWN normalised text equals the needle, so the collision needs the
    // clock segment to be ABSENT, leaving the span reading bare `"reviewer"`.
    //
    // WHICH SPANS ARE EXPOSED IS NOT OBVIOUS, and it was measured rather than
    // assumed (a throwaway dump of every `<span>` in the rendered tree):
    //  - the summary span's `textContent` is `"reviewer · <0.1s"` — untrimmed, so
    //    an EXACT dump-match on `"reviewer"` misses it, while RTL's NORMALISED
    //    comparison (`n.trim() === needle`) would hit it if the clock were absent;
    //  - the directory row's name span is `textContent === "reviewer"` exactly.
    // So the summary span enters `getByText`'s candidate set ONLY in the
    // clock-omitted state, which is the `durationMs > 0` guard's zero arm: the
    // card's `now` comes from `useState(() => Date.now())` at mount and
    // `addSession` stamps `startedAt` a moment earlier, so whether the span is
    // sub-millisecond (omits the segment → bare `"reviewer"`) or a few ms
    // (`"<0.1s"` → no match) is SCHEDULING, not contract.
    //
    // Observed on CI at `db134d92`: `Found multiple elements with the text:
    // reviewer`, the two spans named `text-foreground-subtlest` (header) and
    // `text-foreground` (directory row). NOT reproduced locally in 4 probe runs,
    // all of which rendered the `"<0.1s"` form — consistent with a fast runner
    // collapsing the gap to zero.
    //
    // CSS class tokens are exact, so `span.text-foreground` matches the directory
    // row's name and never the header's `text-foreground-subtlest` — the scoping
    // `SubagentDelegatingCard.test.tsx` already uses for this identical collision.
    // THE SUBJECT IS UNCHANGED: the row still renders the agent name.
    expect(
      screen.getByText("reviewer", { selector: "span.text-foreground" }),
    ).toBeTruthy();
    expect(screen.getByText("review the diff")).toBeTruthy();
    expect(screen.queryByText("No subagents yet.")).toBeNull();
  });

  // --- `codemode` tool call: render the `CodemodeCard` (not the plain
  // `ToolCallCard`, not the `SubagentDelegatingCard`); the nested calls come
  // from the parent result's `details.calls` (the frozen contract's ONE key). ---

  it("renders a codemode tool call as the CodemodeCard (not the plain ToolCallCard)", async () => {
    const message: Message = {
      kind: "tool-call",
      id: "t1",
      title: "codemode",
      status: "pending",
      rawInput: { code: 'tools.bash({ command: "ls" })' },
      rawOutput: {
        details: {
          calls: [
            {
              toolCallId: "call_ab12/c0",
              toolName: "bash",
              args: {},
              status: "ok",
              text: "ls",
              isError: false,
              details: {},
            },
          ],
        },
      },
      at: 1,
    };
    render(<MessageBubble message={message} sessionId="s1" isStreaming={true} />);
    // The card starts collapsed; the header toggle (always first in DOM order —
    // after expanding this bubble has three buttons) reveals the body.
    fireEvent.click(screen.getAllByRole("button")[0]);

    // The nested row is the card's own marker (the plain card would dump the
    // result as JSON text, and the subagent card would list subagents).
    expect(screen.getByTestId("codemode-call-row").textContent).toContain("bash");
    // The script block's header is unique to `CodemodeCard`; it renders on the
    // first paint, while the Shiki highlight itself resolves asynchronously out
    // of a `useEffect` — hence the awaited query for the highlighted body.
    await screen.findByTestId("codemode-script-header");
    // (Parenthesised on purpose: `await a.b` would await the PROPERTY of the
    // pending Promise, which is `undefined`.)
    expect((await screen.findByTestId("codemode-script-lang")).textContent).toBe(
      "javascript",
    );

    // Neither sibling card's body marker is present.
    expect(screen.queryByText("No output.")).toBeNull();
    expect(screen.queryByText("No subagents yet.")).toBeNull();
  });

  it("renders a codemode tool call with NO result as the CodemodeCard empty state", () => {
    const message: Message = {
      kind: "tool-call",
      id: "t1",
      title: "codemode",
      status: "pending",
      at: 1,
    };
    render(<MessageBubble message={message} sessionId="s1" isStreaming={true} />);
    fireEvent.click(screen.getAllByRole("button")[0]);
    // The card starts collapsed; the header toggle reveals the empty state —
    // the branch is taken regardless of result shape.
    expect(screen.getByText("No nested calls yet.")).toBeTruthy();
    expect(screen.queryByText("No output.")).toBeNull();
    expect(screen.queryByText("No subagents yet.")).toBeNull();
  });

  it("the non-codemode tool call still renders the plain ToolCallCard (unchanged)", () => {
    const message: Message = {
      kind: "tool-call",
      id: "t1",
      title: "bash",
      status: "completed",
      rawInput: { command: "ls -la" },
      at: 1,
    };
    render(<MessageBubble message={message} />);
    expect(screen.getByText("Ran")).toBeTruthy();
    expect(screen.getByText("ls -la")).toBeTruthy();
    // No `CodemodeCard` for any other title.
    expect(screen.queryByTestId("codemode-script-header")).toBeNull();
    expect(screen.queryByText("No nested calls yet.")).toBeNull();
  });

  // --- User-message skill blocks: collapsible cards (collapsed by default —
  // ZCode's `ToolLayout` defaults `isOpen` to `false`). ---

  it("a_user_message_with_no_skills_renders_verbatim", () => {
    const message: Message = { kind: "user", text: "hello world", at: 1 };
    render(<MessageBubble message={message} />);
    expect(screen.getByText("hello world")).toBeTruthy();
    // No skill card: no toggle button at all.
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("a_skill_block_renders_collapsed_by_default", () => {
    const message: Message = {
      kind: "user",
      text: expandSkillMentions("fix $debug", [makeSkill()]),
      at: 1,
    };
    render(<MessageBubble message={message} />);
    // The user's text renders verbatim and the card header (the skill name)
    // is visible ... 
    expect(screen.getByTestId("user-band").textContent).toBe("fix $debug");
    expect(screen.getByText("debug")).toBeTruthy();
    // ... but the card's BODY is NOT (collapsed default), `aria-expanded`
    // is `false`.
    expect(screen.queryByText("Step 1. Step 2.")).toBeNull();
    expect(screen.getByRole("button").getAttribute("aria-expanded")).toBe(
      "false",
    );
  });

  it("clicking_the_header_expands_the_body", () => {
    const message: Message = {
      kind: "user",
      text: expandSkillMentions("fix $debug", [makeSkill()]),
      at: 1,
    };
    render(<MessageBubble message={message} />);
    const header = screen.getByRole("button");
    act(() => {
      fireEvent.click(header);
    });
    expect(screen.getByText("Step 1. Step 2.")).toBeTruthy();
    expect(header.getAttribute("aria-expanded")).toBe("true");
    // Click again → collapsed again.
    act(() => {
      fireEvent.click(header);
    });
    expect(screen.queryByText("Step 1. Step 2.")).toBeNull();
    expect(header.getAttribute("aria-expanded")).toBe("false");
  });

  it("multiple_skill_blocks_render_in_order", () => {
    const a = makeSkill({
      name: "alpha",
      path: "/s/.agents/skills/alpha/SKILL.md",
      dir: "/s/.agents/skills/alpha",
      body: "A body",
    });
    const b = makeSkill({
      name: "beta",
      path: "/s/.agents/skills/beta/SKILL.md",
      dir: "/s/.agents/skills/beta",
      body: "B body",
    });
    const message: Message = {
      kind: "user",
      text: expandSkillMentions("x $alpha y $beta", [a, b]),
      at: 1,
    };
    render(<MessageBubble message={message} />);
    const headers = screen.getAllByRole("button");
    expect(headers).toHaveLength(2);
    // Both headers visible in first-mention order ... 
    expect(headers[0].textContent).toContain("alpha");
    expect(headers[1].textContent).toContain("beta");
    // ... and both collapsed by default (bodies absent).
    expect(
      headers.every((h) => h.getAttribute("aria-expanded") === "false"),
    ).toBe(true);
    expect(screen.queryByText("A body")).toBeNull();
    expect(screen.queryByText("B body")).toBeNull();
  });

  // --- Task 6 (composer-mentions): the `@` agent / `#` MCP soft-hint chip.
  // These blocks are SHORT hints (unlike a skill body), so they render as a
  // compact SINGLE-LINE chip — no collapse affordance at all.

  it("an_agent_block_renders_the_named_by_the_user_chip",
    () => {
      const message: Message = {
        kind: "user",
        text: expandMentions("ping @scout", {
          skills: [],
          agents: [makeAgent()] }),
        at: 1,
      };
      const { container } = render(<MessageBubble message={message} />);
      // The user's text renders verbatim (the `@scout` token stays in it).
      expect(screen.getByTestId("user-band").textContent).toBe("ping @scout");
      // The chip: the kind label + the name + the soft-hint suffix.
      expect(screen.getByText("Agent")).toBeTruthy();
      expect(screen.getByText("scout")).toBeTruthy();
      expect(screen.getByText("named by the user")).toBeTruthy();
      // NO collapse affordance: the chip is not a button (no chevron, no
      // expand) …
      expect(screen.queryByRole("button")).toBeNull();
      // … and the block's HINT BODY is not rendered anywhere.
      expect(
        screen.queryByText(/Dispatch a subagent with agentName/),
      ).toBeNull();
      // Exactly one chip row.
      expect(container.querySelectorAll(".bg-input")).toHaveLength(1);
    });

  it("a_skill_block_still_renders_the_collapsible_card",
    () => {
      // Regression: the skill card (icon / collapse behaviour) is UNCHANGED
      // by the generalization — only the block SPLITTER is new.
      const message: Message = {
        kind: "user",
        text: expandMentions("fix $debug", {
          skills: [makeSkill()],
          agents: [] }),
        at: 1,
      };
      render(<MessageBubble message={message} />);
      expect(screen.getByText("Skill")).toBeTruthy();
      expect(screen.getByText("debug")).toBeTruthy();
      // NO soft-hint suffix on a skill card (the skill is a HARD
      // instruction, not a hint).
      expect(screen.queryByText("named by the user")).toBeNull();
      // Collapsed by default; the header toggles it.
      const header = screen.getByRole("button");
      expect(header.getAttribute("aria-expanded")).toBe("false");
      expect(screen.queryByText("Step 1. Step 2.")).toBeNull();
      act(() => {
        fireEvent.click(header);
      });
      expect(screen.getByText("Step 1. Step 2.")).toBeTruthy();
    });

  it("a_mixed_message_renders_the_card_and_the_chip_in_order",
    () => {
      const message: Message = {
        kind: "user",
        text: expandMentions("x $debug @scout", {
          skills: [makeSkill()],
          agents: [makeAgent()] }),
        at: 1,
      };
      const { container } = render(<MessageBubble message={message} />);
      expect(screen.getByTestId("user-band").textContent).toBe(
        "x $debug @scout",
      );
      // First-mention order: the skill card, then the agent chip (the block
      // rows are the `.bg-input` elements).
      const rows = [...container.querySelectorAll(".bg-input")];
      expect(rows).toHaveLength(2);
      expect(rows[0]!.textContent).toContain("Skill");
      expect(rows[0]!.textContent).toContain("debug");
      expect(rows[1]!.textContent).toContain("Agent");
      expect(rows[1]!.textContent).toContain("scout");
      // The chip carries the soft-hint suffix; the card does not collapse
      // anything but the skill body (collapsed by default).
      expect(screen.getAllByText("named by the user")).toHaveLength(1);
      expect(screen.queryByText("Step 1. Step 2.")).toBeNull();
      // Only the skill card is a button (the chip has no affordance).
      expect(screen.getAllByRole("button")).toHaveLength(1);
    });

  it("a_message_with_no_mention_blocks_renders_verbatim",
    () => {
      // Regression for the `mergeDedupeKey` display invariant: no blocks →
      // the text renders byte-identically and no chip/card shows up.
      const message: Message = { kind: "user", text: "just text @not-an-agent", at: 1 };
      render(<MessageBubble message={message} />);
      expect(screen.getByTestId("user-band").textContent).toBe(
        "just text @not-an-agent",
      );
      expect(screen.queryByText("named by the user")).toBeNull();
      expect(screen.queryByRole("button")).toBeNull();
    });


  // --- ADR 0033: a `?` File-completion path renders VERBATIM (no chip, no
  // card, nothing stripped). The pin for the OTHER half of the split — the
  // picker shares `MentionRow`/`selectMention` with the two Mentions, so the
  // risk is drift into the DISPLAY path as much as into `expandMentions`. The
  // block-rendering tests above are deliberately left untouched: they are the
  // positive control that the chip/card path still works, and this one is the
  // negative control that `?` never enters it.

  it("a user message containing a ? path renders VERBATIM with no chip and no card", () => {
    // The persisted text is what `send()` wrote — i.e. `expandMentions` output.
    // Fed through the REAL expander with every catalog populated (a `readme`
    // entry in both, so a `?`-aware expansion would have produced a block to
    // render here), so this pins the END-TO-END display consequence rather
    // than a hand-written string.
    const drafts = [
      "read ?README.md",
      "~/.bashrc",
      "/etc/hosts",
      "?? file",
      "a?.b",
      "x ? y : z",
    ];
    for (const draft of drafts) {
      const message: Message = {
        kind: "user",
        text: expandMentions(draft, {
          skills: [makeSkill({ name: "readme" }), makeSkill({ name: "file" })],
          agents: [makeAgent({ name: "readme" }), makeAgent({ name: "file" })] }),
        at: 1,
      };
      const { container, unmount } = render(<MessageBubble message={message} />);
      // The text is the draft byte-for-byte — no chip replaced it, no path was
      // stripped or rewritten (compare with the chip tests above, where the
      // token stays in the text AND a row appears beside it).
      expect(screen.getByTestId("user-band").textContent).toBe(draft);
      // No chip, no collapsible card, no soft-hint suffix, no button at all.
      expect(screen.queryByText("named by the user")).toBeNull();
      expect(screen.queryByText("Skill")).toBeNull();
      expect(screen.queryByText("Agent")).toBeNull();
      expect(screen.queryByText("MCP")).toBeNull();
      expect(screen.queryByRole("button")).toBeNull();
      expect(container.querySelectorAll(".bg-input")).toHaveLength(0);
      // And no file CONTENTS leaked into the bubble — the security half of the
      // invariant: the composer inserts a path, the agent opens it.
      expect(container.textContent).toBe(draft);
      unmount();
    }
  });

  it("a ? path alongside a real Mention renders the chip AND the untouched path", () => {
    // The split, on the display side: the `@` chip appears while the `?` path
    // stays in the user's text exactly as typed.
    const message: Message = {
      kind: "user",
      text: expandMentions("ask @scout about ?README.md", {
        skills: [makeSkill()],
        agents: [makeAgent()] }),
      at: 1,
    };
    const { container } = render(<MessageBubble message={message} />);
    expect(screen.getByTestId("user-band").textContent).toBe(
      "ask @scout about ?README.md",
    );
    expect(screen.getByText("Agent")).toBeTruthy();
    expect(screen.getByText("named by the user")).toBeTruthy();
    // ONE row — the agent chip. The `?` path produced no row of its own.
    expect(container.querySelectorAll(".bg-input")).toHaveLength(1);
    expect(screen.queryByText("readme")).toBeNull();
  });
});
