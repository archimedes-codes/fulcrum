import { describe, it, expect } from "vitest";
import {
  toolVerb,
  toolIcon,
  fileSummaries,
  editChangeStat,
  failureText,
  readLineRange,
  normalizeToolOutput,
  searchProviderOf,
  summarizeSubagentFor,
  summarizeToolCall,
  cleanModelName,
  extractThinkingFromModel,
  formatCost,
  formatDuration,
  formatThinkingIndicator,
  formatTokens,
  getModelContextWindow,
  subagentActivityLine,
} from "./toolOutput";
import {
  SquareTerminalIcon,
  PencilIcon,
  WrenchIcon,
  ArchiveIcon,
} from "lucide-react";

describe("toolVerb", () => {
  it("returns the past-tense verb for completed calls", () => {
    expect(toolVerb("bash", "completed")).toBe("Ran");
    expect(toolVerb("read", "completed")).toBe("Read");
    expect(toolVerb("edit", "completed")).toBe("Edited");
    expect(toolVerb("ls", "completed")).toBe("Listed");
    expect(toolVerb("web_search", "completed")).toBe("Searched");
    expect(toolVerb("ask", "completed")).toBe("Asked");
    expect(toolVerb("manage_todo_list", "completed")).toBe("Todos");
    expect(toolVerb("get_search_content", "completed")).toBe("Read");
  });
  it("returns the present-tense verb for pending calls", () => {
    expect(toolVerb("bash", "pending")).toBe("Running");
    expect(toolVerb("write", "pending")).toBe("Writing");
    expect(toolVerb("grep", "pending")).toBe("Searching");
    expect(toolVerb("fetch_content", "pending")).toBe("Fetching");
    expect(toolVerb("get_search_content", "pending")).toBe("Reading");
    expect(toolVerb("subagent", "pending")).toBe("Delegating");
  });
  it("returns the past tense for failed calls (the Failed word is the signal)", () => {
    expect(toolVerb("bash", "failed")).toBe("Ran");
  });
  it("returns the same word for `mcp` on any status", () => {
    expect(toolVerb("mcp", "pending")).toBe("MCP");
    expect(toolVerb("mcp", "completed")).toBe("MCP");
    expect(toolVerb("mcp", "failed")).toBe("MCP");
  });
  it("returns undefined for unknown tools", () => {
    expect(toolVerb("mystery_tool", "completed")).toBeUndefined();
  });
  // The harness's compaction card (issue #90) is not a dispatched tool, but the
  // header renders `verb ?? title` — without these two entries the row would
  // read the raw title `compaction` instead of the transcript's voice.
  it("verbs the compaction card like a tool", () => {
    expect(toolVerb("compaction", "pending")).toBe("Compacting");
    expect(toolVerb("compaction", "completed")).toBe("Compacted");
    expect(toolVerb("compaction", "failed")).toBe("Compacted");
  });
  // `specstream_search` is the one DESKTOP host verb that carries a provider badge
  // (the `specstream` id rides `details.provider`). Un-housed, its row read
  // `WrenchIcon · specstream_search · {"query":"…","num_results":3} · specstream` —
  // raw JSON in the summary slot and the engine name twice. The other eight host
  // verbs have no badge, so nothing about them looked wrong; this one did.
  it("verbs the desktop-owned search verb like its sibling web_search", () => {
    expect(toolVerb("specstream_search", "completed")).toBe("Searched");
    expect(toolVerb("specstream_search", "pending")).toBe("Searching");
    // A failed call takes the past tense too (the `Failed` word is the signal).
    expect(toolVerb("specstream_search", "failed")).toBe("Searched");
  });
});

describe("toolIcon", () => {
  it("returns the per-tool icon", () => {
    expect(toolIcon("bash")).toBe(SquareTerminalIcon);
    expect(toolIcon("edit")).toBe(PencilIcon);
    expect(toolIcon("get_search_content")).toBe(ArchiveIcon);
  });
  it("gives the skill tools an icon (not the unknown-tool wrench)", () => {
    expect(toolIcon("list_skills")).not.toBe(WrenchIcon);
    expect(toolIcon("read_skill")).not.toBe(WrenchIcon);
  });
  it("falls back to the wrench icon for unknown tools", () => {
    expect(toolIcon("mystery_tool")).toBe(WrenchIcon);
  });
  it("gives the compaction card an icon (not the unknown-tool wrench)", () => {
    expect(toolIcon("compaction")).not.toBe(WrenchIcon);
  });
  it("gives the desktop-owned search verb web_search's icon", () => {
    // The same Globe the crate's `web_search` wears: this verb answers the same
    // question through the same hardened fetch path, and the row now reads
    // `GlobeIcon · Searched · <query> · specstream`.
    expect(toolIcon("specstream_search")).toBe(toolIcon("web_search"));
    expect(toolIcon("specstream_search")).not.toBe(WrenchIcon);
  });
});

describe("fileSummaries", () => {
  it("returns the file for `read` with a path", () => {
    expect(fileSummaries("read", { path: "/a/b/c.ts" })).toEqual([
      { path: "/a/b/c.ts", fileName: "c.ts" },
    ]);
  });
  it("returns the file for `write` with a path (basename = full name)", () => {
    expect(fileSummaries("write", { path: "x.md" })).toEqual([
      { path: "x.md", fileName: "x.md" },
    ]);
  });
  it("returns one entry for `edit` with a path", () => {
    const out = fileSummaries("edit", { path: "/a/b/c.ts", edits: [] });
    expect(out).toHaveLength(1);
    expect(out[0]).toEqual({ path: "/a/b/c.ts", fileName: "c.ts" });
  });
  it("returns [] for tools that do not carry a path", () => {
    expect(fileSummaries("bash", { command: "ls" })).toEqual([]);
  });
  it("returns [] for `read` without a path", () => {
    expect(fileSummaries("read", {})).toEqual([]);
  });
});

describe("editChangeStat", () => {
  it("sums line counts of newText / oldText over one edit", () => {
    expect(
      editChangeStat("edit", {
        path: "/a/b/c.ts",
        edits: [{ oldText: "a\nb", newText: "x\ny\nz" }],
      }),
    ).toEqual({ added: 3, removed: 2 });
  });
  it("sums across multiple edits", () => {
    expect(
      editChangeStat("edit", {
        path: "/a/b/c.ts",
        edits: [
          { oldText: "a", newText: "x" },
          { oldText: "b\nc", newText: "y\nz" },
        ],
      }),
    ).toEqual({ added: 3, removed: 3 });
  });
  it("returns undefined for an empty edits array", () => {
    expect(editChangeStat("edit", { path: "/a/b/c.ts", edits: [] })).toBeUndefined();
  });
  it("returns undefined when all texts are empty", () => {
    expect(
      editChangeStat("edit", {
        path: "/a/b/c.ts",
        edits: [{ oldText: "", newText: "" }],
      }),
    ).toBeUndefined();
  });
  it("returns undefined for other tools", () => {
    expect(
      editChangeStat("write", { path: "/a/b/c.ts", edits: [{ oldText: "a", newText: "x" }] }),
    ).toBeUndefined();
  });
  it("returns undefined for input without edits", () => {
    expect(editChangeStat("edit", {})).toBeUndefined();
  });
});

describe("readLineRange", () => {
  it("returns the inclusive range when both offset and limit are numbers", () => {
    expect(readLineRange({ offset: 5, limit: 50 })).toBe("L5–54");
    expect(readLineRange({ offset: 1, limit: 10 })).toBe("L1–10");
  });
  it("returns undefined when either is missing or not a number", () => {
    expect(readLineRange({})).toBeUndefined();
    expect(readLineRange({ offset: 5 })).toBeUndefined();
    expect(readLineRange({ limit: 5 })).toBeUndefined();
    expect(readLineRange({ offset: "5", limit: 50 })).toBeUndefined();
    expect(readLineRange("x")).toBeUndefined();
  });
});

describe("failureText", () => {
  it("prefers details.error over content text", () => {
    expect(
      failureText({
        details: { error: "boom" },
        content: [{ type: "text", text: "t" }],
      }),
    ).toBe("boom");
  });
  it("falls back to the first NON-EMPTY content text item", () => {
    expect(
      failureText({
        content: [
          { type: "text", text: "" },
          { type: "text", text: "reason" },
        ],
      }),
    ).toBe("reason");
  });
  it("returns a bare-string result as-is", () => {
    expect(failureText("bare error")).toBe("bare error");
  });
  it("returns undefined for an empty string", () => {
    expect(failureText("")).toBeUndefined();
  });
  it("returns undefined for an object with nothing usable", () => {
    expect(failureText({})).toBeUndefined();
  });
  it("returns undefined for undefined", () => {
    expect(failureText(undefined)).toBeUndefined();
  });
});

describe("searchProviderOf (which Search engine answered)", () => {
  it("returns the provider id off the tool-result frame's details", () => {
    // The six shipped ids plus the id a later task adds — the reader is a
    // reader, it does not know or care which ids exist (a display-name map
    // here would be a second provider list to drift).
    for (const id of ["brave", "duckduckgo", "keenable", "specstream"]) {
      expect(searchProviderOf({ details: { provider: id } })).toBe(id);
    }
    // The real web_search envelope: the reader ignores the sibling keys.
    expect(
      searchProviderOf({
        content: [{ type: "text", text: "1. [Title](https://x.test/a)" }],
        details: {
          responseId: "resp_1",
          provider: "brave",
          resultCount: 1,
          results: [{ title: "Title", url: "https://x.test/a" }],
        },
      }),
    ).toBe("brave");
  });
  it("answers undefined for the TWO REAL failure envelopes (no producer badges a failed search)", () => {
    // Measured, not assumed, at the pinned crate: `web/tools.rs` emits
    // `"provider":` TWICE and both emissions sit in the `is_error: false` arm (the
    // cache payload and `details`); the error arm is
    // `details: Some(json!({ "error": err }))` — no provider key. And the
    // desktop host verb's failure crosses `Result<ToolResult, String>` as prose,
    // so `details` is `None`. A test feeding `details: { error, provider }` here
    // would pin a frame NO producer writes and pass against a broken
    // implementation — precisely what `toolDetailsRegistry.test.ts` exists to
    // catch — so the pins below are the two envelopes that actually arrive.
    //  1. The crate's `web_search` failure arm.
    expect(
      searchProviderOf({ details: { error: "[brave] error: HTTP 429" } }),
    ).toBeUndefined();
    //  2. The host verb's failure, prose-only with `details: null`.
    expect(
      searchProviderOf({
        content: [{ type: "text", text: "no SpecStream API key configured" }],
        details: null,
      }),
    ).toBeUndefined();
  });
  it("returns undefined when details carries no provider", () => {
    expect(searchProviderOf({ details: {} })).toBeUndefined();
    expect(searchProviderOf({ details: { resultCount: 5 } })).toBeUndefined();
  });
  it("returns undefined for a non-object or absent details (never throws)", () => {
    expect(searchProviderOf({ details: null })).toBeUndefined();
    expect(searchProviderOf({ details: "brave" })).toBeUndefined();
    expect(searchProviderOf({ details: 7 })).toBeUndefined();
    expect(searchProviderOf({})).toBeUndefined();
    expect(searchProviderOf(null)).toBeUndefined();
    expect(searchProviderOf(undefined)).toBeUndefined();
    expect(searchProviderOf("a string")).toBeUndefined();
    expect(searchProviderOf(7)).toBeUndefined();
    expect(searchProviderOf([])).toBeUndefined();
  });
  it("returns undefined for an empty provider and never coerces a non-string", () => {
    expect(searchProviderOf({ details: { provider: "" } })).toBeUndefined();
    expect(searchProviderOf({ details: { provider: 1 } })).toBeUndefined();
    expect(searchProviderOf({ details: { provider: true } })).toBeUndefined();
    expect(searchProviderOf({ details: { provider: null } })).toBeUndefined();
    expect(searchProviderOf({ details: { provider: ["brave"] } })).toBeUndefined();
    expect(
      searchProviderOf({ details: { provider: { id: "brave" } } }),
    ).toBeUndefined();
  });
});

describe("normalizeToolOutput (the subagent progress envelope)", () => {
  const runningDetails = {
    mode: "single",
    results: [],
    progress: [
      {
        agent: "explore",
        status: "running",
        task: "Read the markdown documentation",
        currentTool: "read",
        currentToolArgs: "docs/decisions/0001-foo.md",
        currentToolStartedAt: Date.now() - 5000,
      },
    ],
  };
  it("renders a human-readable summary for the subagent details (not raw JSON)", () => {
    const out = normalizeToolOutput(
      { content: [], details: runningDetails },
      false,
      "subagent",
    );
    expect(out).toContain("explore");
    expect(out).toContain("Read the markdown documentation");
    expect(out).toContain("read");
    // Not a raw JSON dump (no `{"mode"` envelope marker).
    expect(out).not.toContain('{"mode"');
  });
  // `normalizeToolOutput` walks the WHOLE `content[]` array and joins every
  // text item with "\n", so no item renders unless the tool result carries it.
  // Pinned so a later "simplification" to `content[0]` cannot silently drop the
  // other text items.
  it("joins every content text item in order with a newline separator", () => {
    const out = normalizeToolOutput(
      {
        content: [
          { type: "text", text: "the child's answer" },
          {
            type: "text",
            text: "subagent returned: 3 tool calls",
          },
        ],
        details: runningDetails,
      },
      false,
      "subagent",
    );
    expect(out).toBe(
      "the child's answer\nsubagent returned: 3 tool calls",
    );
  });
  it("renders the LAST line of the subagent's streamed output when no current tool", () => {
    const out = normalizeToolOutput(
      {
        content: [],
        details: {
          mode: "single",
          progress: [
            {
              agent: "explore",
              status: "running",
              task: "Read the docs",
              recentOutput: ["line one", "line two"],
            },
          ],
        },
      },
      false,
      "subagent",
    );
    expect(out).toContain("line two");
    expect(out).not.toContain("line one");
  });
  it("returns the content text when present (not the details summary)", () => {
    const out = normalizeToolOutput(
      {
        content: [{ type: "text", text: "final output" }],
        details: runningDetails,
      },
      false,
      "subagent",
    );
    expect(out).toBe("final output");
  });
  it("still JSON-dumps a non-subagent details", () => {
    const out = normalizeToolOutput(
      { content: [], details: { foo: "bar" } },
      false,
      "some_other_tool",
    );
    expect(out).toBe('{"foo":"bar"}');
  });
});

describe("summarizeSubagentFor (one subagent's summary)", () => {
  it("filters to the matching subagent by childSessionId (results)", () => {
    const out = summarizeSubagentFor(
      {
        mode: "single",
        results: [
          {
            agent: "a",
            task: "task-a",
            childSessionId: "sub-a",
            exitCode: 0,
            finalOutput: "done-a",
          },
          {
            agent: "b",
            task: "task-b",
            childSessionId: "sub-b",
            exitCode: 0,
            finalOutput: "done-b",
          },
        ],
      },
      "sub-a",
      "task-a",
    );
    expect(out).toContain("task-a");
    expect(out).not.toContain("task-b");
  });
  it("filters to the matching subagent by task (progress)", () => {
    const out = summarizeSubagentFor(
      {
        mode: "parallel",
        progress: [
          { agent: "a", task: "task-a", status: "running" },
          { agent: "b", task: "task-b", status: "running" },
        ],
      },
      "sub-a",
      "task-a",
    );
    expect(out).toContain("task-a");
    expect(out).not.toContain("task-b");
  });
  it("returns undefined when no entry matches", () => {
    const out = summarizeSubagentFor(
      {
        mode: "single",
        results: [
          { agent: "a", task: "task-a", childSessionId: "sub-a" },
        ],
      },
      "sub-unknown",
      "task-unknown",
    );
    expect(out).toBeUndefined();
  });
});

describe("summarizeToolCall", () => {
  it("shows the bash / sudo command", () => {
    expect(summarizeToolCall("bash", { command: "ls -la" })).toBe("ls -la");
    expect(summarizeToolCall("sudo_exec", { command: "apt install x" })).toBe(
      "apt install x",
    );
  });
  it("shows the read path (+ line range when offset + limit)", () => {
    expect(summarizeToolCall("read", { path: "/foo/bar.ts" })).toBe("/foo/bar.ts");
    expect(summarizeToolCall("read", { path: "/foo", offset: 1, limit: 10 })).toBe(
      "/foo (L1–10)",
    );
  });
  it("shows the grep / find pattern", () => {
    expect(summarizeToolCall("grep", { pattern: "foo" })).toBe("foo");
    expect(summarizeToolCall("grep", { pattern: "foo", path: "/bar" })).toBe(
      "foo in /bar",
    );
  });
  // The compaction card (issue #90): the trigger reason is the only thing the
  // header has to show, and the raw wire value must not reach the user.
  it("shows the compaction trigger as prose, never the raw reason", () => {
    for (const reason of ["manual", "threshold", "overflow"] as const) {
      let label: string;
      switch (reason) {
        case "manual":
          label = "requested with /compact";
          break;
        case "threshold":
          label = "context over threshold";
          break;
        case "overflow":
          label = "provider context overflow";
          break;
      }
      expect(summarizeToolCall("compaction", { reason })).toBe(label);
    }
    // An unknown/absent reason shows nothing rather than a JSON dump — the
    // default branch would otherwise print `{"reason":"…"}`.
    expect(summarizeToolCall("compaction", {})).toBeUndefined();
    expect(summarizeToolCall("compaction", { reason: "weird" })).toBeUndefined();
  });
  it("shows the web_search query and fetch_content url", () => {
    expect(summarizeToolCall("web_search", { query: "fulcrum" })).toBe("fulcrum");
    expect(summarizeToolCall("fetch_content", { url: "https://example.com" })).toBe("https://example.com");
  });
  // The desktop-owned search verb. Without this arm the summary slot held the
  // default arm's `JSON.stringify(rawInput)` — the row read
  // `specstream_search · {"query":"best rag reranker","num_results":3} · specstream`,
  // raw JSON next to a provider badge that repeats the engine name. The `query`
  // argument is the same argument `web_search`'s arm reads, so both search rows now
  // read `Searched · <query> · <engine>`.
  it("shows the specstream_search query, not the JSON blob", () => {
    expect(
      summarizeToolCall("specstream_search", {
        query: "best rag reranker",
        num_results: 3,
      }),
    ).toBe("best rag reranker");
    // The `undefined` arm matters as much as the happy path: a missing `query`
    // shows NOTHING rather than the JSON dump the default arm would print.
    expect(summarizeToolCall("specstream_search", { num_results: 3 })).toBeUndefined();
    expect(summarizeToolCall("specstream_search", { query: "" })).toBe("");
  });
  it("shows get_search_content with bare response_id, find_text, or offset/limit", () => {
    expect(summarizeToolCall("get_search_content", { response_id: "resp-123" })).toBe("resp-123");
    expect(summarizeToolCall("get_search_content", { responseId: "resp-123" })).toBe("resp-123");
    expect(
      summarizeToolCall("get_search_content", {
        response_id: "resp-123",
        find_text: "needle in haystack",
      }),
    ).toBe("resp-123 (needle in haystack)");
    expect(
      summarizeToolCall("get_search_content", {
        response_id: "resp-123",
        offset: 100,
        limit: 50,
      }),
    ).toBe("resp-123 (100–150)");
    expect(
      summarizeToolCall("get_search_content", {
        response_id: "a".repeat(50),
      }),
    ).toBe("a".repeat(40) + "…");
    // THE BOUND, and the LAST raw-value arm to get one. `find_text` is a
    // model-supplied string exactly like `bash`'s command, and a cached response
    // can be fetched with a `find_text` that is a whole document section:
    // measured at 27,522 chars, which is LONGER than the 27,478-char command that
    // motivated `SUMMARY_BUDGET` in the first place — so leaving it unbounded made
    // the row the budget exists to protect the largest row on the board.
    //
    // The COMPOSITION is what is bounded, not `find_text` alone (the rule the
    // `mcp` arm's comment records): cutting only the suffix would leave the id
    // amputated mid-token, which is strictly worse than an unbounded string. So
    // the ellipsis lands at char 120 OF THE WHOLE STRING and the response id
    // survives intact at the front. `resp-123 (` is 10 chars, so 110 of the raw
    // value fit before the cut.
    const bounded = summarizeToolCall("get_search_content", {
      response_id: "resp-123",
      find_text: "x".repeat(27_000),
    }) as string;
    expect(bounded).toBe("resp-123 (" + "x".repeat(110) + "…");
    expect(bounded.startsWith("resp-123 (")).toBe(true); // the id is NOT amputated
    expect(bounded.endsWith("…")).toBe(true); // it was cut, not passed through
    expect(summarizeToolCall("get_search_content", {})).toBeUndefined();
  });
  it("shows the subagent task (truncated)", () => {
    expect(summarizeToolCall("subagent", { task: "a".repeat(80) })).toBe(
      "a".repeat(60) + "…",
    );
  });
  it("returns undefined for an empty object (unknown tool)", () => {
    expect(summarizeToolCall("some_tool", {})).toBeUndefined();
  });
  it("falls back to a truncated JSON dump for unknown tools", () => {
    expect(summarizeToolCall("some_tool", { a: 1, b: 2 })).toBe('{"a":1,"b":2}');
  });
  it("bounds every raw-value arm at SUMMARY_BUDGET, so no row can carry a 27k-char command", () => {
    // A pathological multi-KB command. The longest `command` measured in the
    // operator's real database was 27,478 chars; the exact figure does not
    // matter, only that it is far past the budget.
    const long = "x".repeat(27_478);
    const cut = "x".repeat(120) + "…";
    expect(summarizeToolCall("bash", { command: long })).toBe(cut);
    expect(summarizeToolCall("sudo_exec", { command: long })).toBe(cut);
    expect(summarizeToolCall("powershell", { command: long })).toBe(cut);
    expect(summarizeToolCall("read", { path: long })).toBe(cut);
    expect(summarizeToolCall("write", { path: long })).toBe(cut);
    expect(summarizeToolCall("ls", { path: long })).toBe(cut);
    expect(summarizeToolCall("web_search", { query: long })).toBe(cut);
    expect(summarizeToolCall("specstream_search", { query: long })).toBe(cut);
    expect(summarizeToolCall("fetch_content", { url: long })).toBe(cut);
    expect(summarizeToolCall("get_artifact", { key: long })).toBe(cut);
    expect(summarizeToolCall("mark_done", { outcome: long })).toBe(cut);
    expect(summarizeToolCall("read_skill", { name: long })).toBe(cut);
    expect(summarizeToolCall("manage_todo_list", { operation: long })).toBe(cut);
    expect(summarizeToolCall("grep", { pattern: long })).toBe(cut);

    // THE ASSEMBLED ARMS. Assert the EXACT string, never `toHaveLength(121)`:
    // a length assertion is satisfied by wrapping only the first fragment and
    // leaving the suffix unbounded, which is the precise bug these are here to
    // catch. `toBe(long.slice(0, 120) + "…")` passes only if the ellipsis lands
    // at char 120 of the WHOLE string and the suffix is gone with it.
    //
    // NOTE THE WIRE KEY NAMES — they are snake_case, and two of these arms name
    // a DIFFERENT camelCase thing elsewhere:
    //  - `move_task` reads `to_stage` (its local is `toStage`;
    //    `details.moveOutcome.toStage` in `toolHeaderSummary.ts` is a different
    //    frame and IS camelCase).
    //  - `read`'s range arm needs BOTH `offset` AND `limit` as numbers.
    expect(summarizeToolCall("read", { path: long, offset: 1, limit: 10 })).toBe(cut);
    expect(
      summarizeToolCall("edit", { path: long, edits: [{ old_string: "a", new_string: "b" }] }),
    ).toBe(cut);
    expect(summarizeToolCall("move_task", { to_stage: long })).toBe(`→ ${"x".repeat(118)}…`);
    // ^ NOT `cut`, and deliberately so. `move_task` PREPENDS the literal `→ `
    // before the value the model supplied, so the budget is spent on the whole
    // assembly and the ellipsis lands at char 120 OF THE COMPOSITION — leaving
    // 118 of the raw value, not 120. `cut` is the shape of the 19 PREFIX-FREE
    // arms, where the raw value starts at char 0. Same for `search: ` below.
    // Lowering SUMMARY_BUDGET to 112 would satisfy these two and break those
    // 19, so no single budget satisfies both shapes; this is the only
    // self-consistent expectation set.

    // THE `mcp` COMPOSITION — the case a whole-arm wrap would get wrong. The
    // server must NOT be amputated: assert the tool is cut and the composition
    // is what is bounded, and separately that a SHORT tool keeps its server.
    expect(summarizeToolCall("mcp", { tool: long })).toBe(cut);
    expect(summarizeToolCall("mcp", { tool: long, server: "postgres" })).toBe(cut);
    expect(summarizeToolCall("mcp", { tool: "echo", server: "postgres" })).toBe("echo (postgres)");
    expect(summarizeToolCall("mcp", { server: long })).toBe(cut);
    expect(summarizeToolCall("mcp", { search: long })).toBe(`search: ${"x".repeat(112)}…`);

    // A short value is UNTOUCHED — no ellipsis is appended when nothing was cut.
    expect(summarizeToolCall("bash", { command: "ls -la" })).toBe("ls -la");
  });
});

describe("summarizeToolCall (skill tools — the name is the handle)", () => {
  it("shows nothing for the bare list_skills call", () => {
    expect(summarizeToolCall("list_skills", {})).toBeUndefined();
  });
  it("shows the skill name", () => {
    expect(summarizeToolCall("read_skill", { name: "discuss" })).toBe("discuss");
  });
  it("shows the skill name with the bundled file", () => {
    expect(
      summarizeToolCall("read_skill", { name: "discuss", path: "./adr-format.md" }),
    ).toBe("discuss → adr-format.md");
  });
});

describe("summarizeToolCall (mcp — the server name on the side)", () => {
  it("shows the tool being called", () => {
    expect(summarizeToolCall("mcp", { tool: "echo" })).toBe("echo");
  });
  it("shows the tool + the server it is called on", () => {
    expect(summarizeToolCall("mcp", { tool: "echo", server: "postgres" })).toBe(
      "echo (postgres)",
    );
  });
  it("shows the server for a server-scoped action (list / auth)", () => {
    expect(summarizeToolCall("mcp", { server: "postgres" })).toBe("postgres");
    expect(summarizeToolCall("mcp", { action: "auth", server: "postgres" })).toBe(
      "postgres",
    );
  });
  it("shows the search / describe / connect queries", () => {
    expect(summarizeToolCall("mcp", { search: "echo" })).toBe("search: echo");
    expect(summarizeToolCall("mcp", { describe: "echo" })).toBe(
      "describe: echo",
    );
    expect(summarizeToolCall("mcp", { connect: "postgres" })).toBe(
      "connect postgres",
    );
  });
  it("shows the action when no server / tool is named (status)", () => {
    expect(summarizeToolCall("mcp", { action: "status" })).toBe("status");
  });
  it("returns undefined for the bare status call (mcp({}))", () => {
    expect(summarizeToolCall("mcp", {})).toBeUndefined();
  });
});

describe("subagent metadata and activity formatting helpers", () => {
  it("formats tokens into human-readable strings", () => {
    expect(formatTokens(450)).toBe("450");
    expect(formatTokens(12400)).toBe("12.4k");
    expect(formatTokens(12000)).toBe("12k");
    expect(formatTokens(1500000)).toBe("1.5M");
  });

  it("formats durations into human-readable spans", () => {
    expect(formatDuration(50)).toBe("<0.1s");
    expect(formatDuration(800)).toBe("0.8s");
    expect(formatDuration(4000)).toBe("4s");
    expect(formatDuration(75000)).toBe("1m15s");
    expect(formatDuration(120000)).toBe("2m");
  });

  it("formats costs into clean dollar strings", () => {
    expect(formatCost(0)).toBe("");
    expect(formatCost(0.0042)).toBe("$0.0042");
    expect(formatCost(0.15)).toBe("$0.15");
  });

  /**
   * The sub-cliff band (issue #87). `toFixed(4)` rounds EVERY non-zero figure
   * below `$0.00005` to the literal `"$0.0000"`, and both consumers print a
   * truthy string — so a subagent whose four calls cost `≈$0.0000341` showed
   * `$0.0000`: money spent, displayed as free. Every input below is a REAL
   * measured per-call figure from the live proxy, all of which sit inside the
   * band — that is why the two assertions this helper used to carry (`$0.0042`,
   * `$0.15`) never caught it.
   */
  it("never renders a real non-zero sub-cliff figure as $0.0000", () => {
    expect(formatCost(0.000011662)).toBe("$0.000012");
    expect(formatCost(0.0000047597)).toBe("$0.0000048");
    expect(formatCost(0.00001243)).toBe("$0.000012");
    expect(formatCost(0.00002122)).toBe("$0.000021");
    // A child's four priced calls summed — the roll-up's realistic figure.
    expect(formatCost(0.000034115)).toBe("$0.000034");
    // The band's upper edge, just below where `toFixed(4)` becomes truthful.
    expect(formatCost(0.000049999)).toBe("$0.000050");
  });

  it("is byte-identical to its old output at and above the sub-cliff ceiling", () => {
    // The ceiling is exactly where `toFixed(4)` stops rounding to zero, so at or
    // above it NOTHING may change: two surfaces must not print two strings for
    // the same money, and every existing consumer lives in this band.
    expect(formatCost(0.00005)).toBe("$0.0001");
    expect(formatCost(0.00009999)).toBe("$0.0001");
    expect(formatCost(0.0001)).toBe("$0.0001");
    expect(formatCost(0.0042)).toBe("$0.0042");
    expect(formatCost(0.0099)).toBe("$0.0099");
    expect(formatCost(0.01)).toBe("$0.01");
    expect(formatCost(0.02)).toBe("$0.02");
    expect(formatCost(0.035)).toBe("$0.04");
    expect(formatCost(0.15)).toBe("$0.15");
    // The zero rule is UNTOUCHED and it is not part of the fix: a non-positive
    // figure renders the empty string, which is how the card's chip and the
    // transcript's metrics line print nothing at all. `SessionCostLine` prints
    // `$0.00` for a real zero — a different rule, on a surface that can tell a
    // real zero from an unknown figure.
    expect(formatCost(0)).toBe("");
    expect(formatCost(-1)).toBe("");
  });

  it("formats thinking indicators with glyphs", () => {
    expect(formatThinkingIndicator("high")).toBe("◕ high");
    expect(formatThinkingIndicator("medium")).toBe("◑ medium");
    expect(formatThinkingIndicator("low")).toBe("◔ low");
    expect(formatThinkingIndicator("off")).toBe("○ off");
    expect(formatThinkingIndicator("minimal")).toBe("○ minimal");
    expect(formatThinkingIndicator("xhigh")).toBe("● xhigh");
    expect(formatThinkingIndicator("max")).toBe("● max");
    // `none` (the LiteLLM verbatim vocabulary) is a thinking-OFF level —
    // the same glyph as `off` / `minimal`, not the mid fallback.
    expect(formatThinkingIndicator("none")).toBe("○ none");
    expect(formatThinkingIndicator(undefined)).toBeUndefined();
  });

  it("cleans model names and extracts thinking suffix", () => {
    expect(cleanModelName("claude-3-7-sonnet")).toBe("claude-3-7-sonnet");
    expect(cleanModelName("anthropic/claude-3-7-sonnet:high")).toBe("anthropic/claude-3-7-sonnet");
    expect(cleanModelName(undefined)).toBeUndefined();
    // A model id may contain a colon — the level is the trailing
    // segment after the LAST colon (mirrors Rust's `ModelRef::parse`).
    expect(cleanModelName("tama/m:1:high")).toBe("tama/m:1");

    expect(extractThinkingFromModel("claude-3-7-sonnet:high")).toBe("high");
    expect(extractThinkingFromModel("claude-3-7-sonnet")).toBeUndefined();
    expect(extractThinkingFromModel("tama/m:1:high")).toBe("high");
  });

  it("subagentActivityLine formats recent tool calls when no active tool is running", () => {
    const out = subagentActivityLine({
      status: "running",
      toolCalls: [
        { name: "read", argsPreview: "src/dao.rs", error: false },
      ],
    });
    expect(out).toBe("✓ read: src/dao.rs");
  });

  it("subagentActivityLine formats failed tool calls", () => {
    const out = subagentActivityLine({
      status: "running",
      toolCalls: [
        { name: "bash", argsPreview: "cargo test", error: true },
      ],
    });
    expect(out).toBe("✗ bash: cargo test");
  });

  it("resolves model context windows", () => {
    expect(getModelContextWindow("protector/gemini-3.8-flash")).toBe(1_000_000);
    expect(getModelContextWindow("anthropic/claude-3-7-sonnet")).toBe(200_000);
    expect(getModelContextWindow("openai/gpt-4o")).toBe(128_000);
    expect(getModelContextWindow("deepseek/deepseek-chat")).toBe(64_000);
    expect(getModelContextWindow(undefined)).toBe(200_000);
  });

  it("prefers the live catalog's window over the hardcoded table (#85)", () => {
    // The reported bug: the table answers 64k for ANY deepseek, so a session on
    // a 1M-window deepseek model read a % three orders of magnitude wrong.
    // The catalog is the authority when it knows the model.
    const catalog = [
      { id: "deepseek-v4.1-flash", provider: "litellm", contextWindow: 1_000_000 },
    ];
    expect(
      getModelContextWindow("litellm/deepseek-v4.1-flash", catalog),
    ).toBe(1_000_000);
    // A model the catalog does NOT know still gets the table's best guess (the
    // catalog is the authority only for what it actually carries).
    expect(getModelContextWindow("deepseek/deepseek-chat", catalog)).toBe(64_000);
    // No catalog at all (every existing caller) is the table, unchanged.
    expect(getModelContextWindow("deepseek/deepseek-chat")).toBe(64_000);
  });

  it("matches the catalog on the composed key, not a substring (#85)", () => {
    // `ModelKey`'s rule: the provider id never contains `/`, the MODEL id may,
    // so the FIRST `/` is the boundary. A catalog entry for a DIFFERENT provider
    // holding the same bare id must not answer for this one.
    const catalog = [
      { id: "m/1", provider: "other", contextWindow: 999 },
      { id: "m/1", provider: "mine", contextWindow: 4242 },
    ];
    expect(getModelContextWindow("mine/m/1", catalog)).toBe(4242);
  });
});

