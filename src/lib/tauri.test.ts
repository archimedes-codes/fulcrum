import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";

// Mock the Tauri IPC core (the `version.test.ts` pattern): the wrappers in
// this module are ONE-LINE `invoke` calls, so the only thing worth pinning is
// the WIRE CONTRACT — the command name and the argument keys. Nothing else
// does: the hook tests mock this WRAPPER (so they cannot see a renamed command
// or a re-typed arg key), and no Rust test registers `commands::files`, so a
// drift here — e.g. `spacePath` vs Rust's `space_path`, or
// `list_space_listing` renamed — would pass every test on BOTH sides and fail
// only at runtime, in the desktop app.
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(),
}));

import { invoke } from "@tauri-apps/api/core";
import { listen, type EventCallback } from "@tauri-apps/api/event";
import {
  attentionArm,
  attentionDisarm,
  compactSession,
  editTask,
  externalOpen,
  getSearchProviderKeys,
  getWindowState,
  listenAttentionAlertClicked,
  listenWindowState,
  listAgentDefinitionReports,
  listCompletionEntries,
  listSpaceListing,
  loadHistory,
  raiseAttentionWindow,
  reorderSessions,
  reorderSpaces,
  reorderTasks,
  sessionRecency,
  setSearchProviderKey,
  taskNumbers,
  workflowRunClose,
  workflowRunStep,
  type AgentDefinitionReportDto,
  type AttentionAlertClickedPayload,
  type WindowFrameState,
} from "./tauri";

const mockedInvoke = vi.mocked(invoke);
const mockedListen = vi.mocked(listen);

describe("listSpaceListing (the `?` File-completion IPC boundary, ADR 0033)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("invokes `list_space_listing` with the `spacePath` argument key", async () => {
    mockedInvoke.mockResolvedValue({ entries: [], truncated: false });
    await listSpaceListing("/x");
    // The command NAME and the arg KEY are both load-bearing: Tauri maps the
    // camelCase `spacePath` here to the snake_case `space_path` Rust
    // parameter, and a typo in either is a runtime-only failure.
    expect(mockedInvoke).toHaveBeenCalledWith("list_space_listing", {
      spacePath: "/x",
    });
  });

  it("passes null through as `{ spacePath: null }` (no Space: the empty listing, not an error)", async () => {
    mockedInvoke.mockResolvedValue({ entries: [], truncated: false });
    await listSpaceListing(null);
    expect(mockedInvoke).toHaveBeenCalledWith("list_space_listing", {
      spacePath: null,
    });
  });

  it("returns the `{ entries, truncated }` payload UNCHANGED (no reshaping)", async () => {
    // `truncated` is the flag the picker's note is built from, so a wrapper
    // that dropped or renamed it would silently kill the note.
    const payload = {
      entries: ["README.md", "src/main.rs"],
      truncated: true,
    };
    mockedInvoke.mockResolvedValue(payload);
    await expect(listSpaceListing("/x")).resolves.toEqual(payload);
    await expect(listSpaceListing("/x")).resolves.toEqual({
      entries: ["README.md", "src/main.rs"],
      truncated: true,
    });
  });
});

describe("listCompletionEntries (the out-of-Space `?` IPC boundary, ADR 0035)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("invokes `list_completion_entries` with the `query` argument key", async () => {
    mockedInvoke.mockResolvedValue({ entries: [], truncated: false });
    await listCompletionEntries("~/.config/ht");
    // Same trap as above: Tauri maps the camelCase arg KEY to the snake_case
    // Rust parameter, and a typo in the name or the key is a runtime-only
    // failure in the desktop app that no Rust test and no hook test can see.
    expect(mockedInvoke).toHaveBeenCalledWith("list_completion_entries", {
      query: "~/.config/ht",
    });
  });

  it("passes null through as `{ query: null }` (no token: the empty listing, no error)", async () => {
    // PASSED THROUGH, not short-circuited client-side — the Rust `None` arm is
    // the one place that guarantees "no token costs no filesystem access", and a
    // wrapper-level early return would move that guarantee somewhere no Rust
    // test covers. This is the `listSpaceListing` shape, kept deliberately.
    mockedInvoke.mockResolvedValue({ entries: [], truncated: false });
    await listCompletionEntries(null);
    expect(mockedInvoke).toHaveBeenCalledWith("list_completion_entries", {
      query: null,
    });
  });

  it("returns the `{ entries, truncated }` payload UNCHANGED (no reshaping)", async () => {
    // The row shape is pinned here rather than left to Task 4, because the DTO
    // crosses IPC as camelCase (`isDir` for Rust's `is_dir`): a rename on either
    // side is invisible to both test suites and shows up as every row looking
    // like a file.
    const payload = {
      entries: [
        {
          name: "htop",
          insert: "/home/u/.config/htop",
          display: "~/.config/htop",
          isDir: true,
        },
        {
          name: "config",
          insert: "/home/u/.config/htop/config",
          display: "~/.config/htop/config",
          isDir: false,
        },
      ],
      truncated: true,
    };
    mockedInvoke.mockResolvedValue(payload);
    await expect(listCompletionEntries("~/.config/")).resolves.toEqual(payload);
  });
});

describe("compactSession (the `/compact` Composer-command IPC boundary, ADR 0044)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("invokes `compact_session` with the `sessionId`/`instructions` argument keys", async () => {
    mockedInvoke.mockResolvedValue(true);
    await compactSession("s1", "keep the tests");
    // Same trap as `list_space_listing` above: Tauri maps the camelCase arg KEY
    // to the snake_case Rust parameter (`sessionId` → `session_id`,
    // `instructions` → `instructions` in `commands::sessions::compact_session`),
    // and a typo in the command NAME or in either KEY is a runtime-only failure
    // no Rust test and no component test (which mocks THIS wrapper) can see.
    expect(mockedInvoke).toHaveBeenCalledWith("compact_session", {
      sessionId: "s1",
      instructions: "keep the tests",
    });
  });

  it("passes a null `instructions` through as null (no args is not an empty string)", async () => {
    // `/compact` with no args means "no extra instructions", which the Rust side
    // models as `Option<String> = None`. A wrapper that normalized `null` the way
    // `sendPrompt` normalizes `images` (`?? []`) would send `""` and make the
    // harness summarize against an empty instruction string instead of its own
    // default — a quiet behaviour change inside the harness's prompt.
    mockedInvoke.mockResolvedValue(true);
    await compactSession("s1", null);
    expect(mockedInvoke).toHaveBeenCalledWith("compact_session", {
      sessionId: "s1",
      instructions: null,
    });
  });

  it("returns the command's bool UNCHANGED (false is the not-live answer)", async () => {
    // `false` is NOT an error — a stored (non-live) session is a NO-OP, and the
    // composer's one-line "Nothing to compact" message is built from exactly
    // this value, so a wrapper that swallowed or reshaped it would silence the
    // only feedback the no-op path has.
    mockedInvoke.mockResolvedValue(false);
    await expect(compactSession("s1", null)).resolves.toBe(false);
    mockedInvoke.mockResolvedValue(true);
    await expect(compactSession("s1", "x")).resolves.toBe(true);
  });
});

describe("attention arm/disarm (the ADR 0039 IPC boundary)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("invokes `attention_arm` with the `delaySecs`/`title`/`body`/`clickToken`/`sound` argument keys", async () => {
    mockedInvoke.mockResolvedValue(undefined);
    await attentionArm(15, "Fulcrum", "b", "tok", "pop");
    // Same trap as `list_space_listing` above: Tauri maps the camelCase arg KEY
    // to the snake_case Rust parameter (`delaySecs` here → `delay_secs`,
    // `clickToken` → `click_token`, both in
    // `commands::attention::attention_arm`), and a typo in the command NAME or
    // in any KEY is a runtime-only failure the hook tests cannot see.
    expect(mockedInvoke).toHaveBeenCalledWith("attention_arm", {
      delaySecs: 15,
      title: "Fulcrum",
      body: "b",
      clickToken: "tok",
      sound: "pop",
    });
  });

  it("passes a `0` delay through as `delaySecs: 0` (meaning 'fire immediately', not 'never')", async () => {
    // Rust's `countdown(0)` is `Duration::ZERO` — the deadline is REAL and
    // `min`-capped, never defaulted — so a falsy-guarded wrapper (`delaySecs ||
    // undefined`) would turn the shortest possible alert into no alert.
    mockedInvoke.mockResolvedValue(undefined);
    await attentionArm(0, "Fulcrum", "b", "tok", "pop");
    expect(mockedInvoke).toHaveBeenCalledWith("attention_arm", {
      delaySecs: 0,
      title: "Fulcrum",
      body: "b",
      clickToken: "tok",
      sound: "pop",
    });
  });

  it("forwards an unrecognisable or empty `sound` verbatim (no defaulting here)", async () => {
    // The refusal for an unknown id and any clamp live in Rust and in the
    // renderer's cue table, NOT in this wrapper — `attentionArm` passes the id
    // through exactly as it arrived, so `"PoP"` and `""` must reach `invoke`
    // unchanged (the same no-mutation rule the `delaySecs: 0` case pins for
    // the delay).
    mockedInvoke.mockResolvedValue(undefined);
    await attentionArm(15, "Fulcrum", "b", "tok", "PoP");
    await attentionArm(15, "Fulcrum", "b", "tok", "");
    expect(mockedInvoke).toHaveBeenNthCalledWith(1, "attention_arm", {
      delaySecs: 15,
      title: "Fulcrum",
      body: "b",
      clickToken: "tok",
      sound: "PoP",
    });
    expect(mockedInvoke).toHaveBeenNthCalledWith(2, "attention_arm", {
      delaySecs: 15,
      title: "Fulcrum",
      body: "b",
      clickToken: "tok",
      sound: "",
    });
  });

  it("invokes `attention_disarm` with NO payload (the exact no-args form)", async () => {
    mockedInvoke.mockResolvedValue(undefined);
    await attentionDisarm();
    // Pinned to the ZERO-arg call on purpose: `attention_disarm` takes only
    // `State<Arc<AttentionTimer>>` on the Rust side, so there is no expected
    // args object — `{}` would be a different call to `invoke` and this is the
    // one place that drift could be caught.
    expect(mockedInvoke).toHaveBeenCalledWith("attention_disarm");
    expect(mockedInvoke).toHaveBeenCalledTimes(1);
  });
});

describe("externalOpen (the External-open IPC boundary, ADR 0051)", () => {
  let warn: ReturnType<typeof vi.spyOn>;

  beforeEach(() => {
    mockedInvoke.mockReset();
    // The refusal path logs; a test that left the spy in place would print a
    // wall of warnings for every later case in this file.
    warn = vi.spyOn(console, "warn").mockImplementation(() => {});
  });

  afterEach(() => {
    warn.mockRestore();
  });

  it("invokes `external_open` with the `href`/`cwd` argument keys", async () => {
    mockedInvoke.mockResolvedValue(undefined);
    await externalOpen("https://x.test", "/home/u/proj");
    // Same trap as `list_space_listing` above: Tauri maps these arg KEYS to the
    // `commands::open::external_open` parameters (`href`, `cwd` — both single
    // words, so no casing alias is involved and a typo is pure silence), and a
    // typo in the command NAME or in either KEY is a runtime-only failure no
    // Rust test can see (the Rust tests call `external_open` DIRECTLY — nothing
    // in this repo goes over IPC in a test) and no component test can see
    // (Task 4+ mock THIS wrapper, so they cannot observe the wire at all).
    expect(mockedInvoke).toHaveBeenCalledWith("external_open", {
      href: "https://x.test",
      cwd: "/home/u/proj",
    });
  });

  it("sends `cwd: null` for an omitted/undefined/null cwd — NEVER an absent key or undefined", async () => {
    mockedInvoke.mockResolvedValue(undefined);
    await externalOpen("README.md");
    await externalOpen("README.md", undefined);
    await externalOpen("README.md", null);
    // `cwd` is `Option<String>` on the Rust side, so an ABSENT key would also
    // deserialize to `None` — which is exactly why `null` is asserted here as
    // a CONTRACT rather than as a necessity: the wrapper promises one explicit
    // shape on the wire, and a future `cwd ? { cwd } : {}`-style conditional
    // spread (or dropping `?? null`) is a silent change of shape. `toHaveBeenCalledWith`
    // already distinguishes `null` from `undefined`/absent; the `in` check below
    // says the same thing out loud.
    for (const call of mockedInvoke.mock.calls) {
      const args = call[1] as Record<string, unknown>;
      expect(call[0]).toBe("external_open");
      expect("cwd" in args).toBe(true);
      expect(args.cwd).toBeNull();
    }
    expect(mockedInvoke).toHaveBeenLastCalledWith("external_open", {
      href: "README.md",
      cwd: null,
    });
  });

  it("RESOLVES and warns when the command rejects (a refusal is not an unhandled rejection)", async () => {
    // The Rust side returns the typed refusal code (`Refusal::code()`, e.g.
    // `denied-scheme:javascript`) or `os-error:…`. Neither may become a
    // rejected promise: every caller is a click handler with no `catch`, so a
    // rejection here is an unhandled rejection in the webview console and zero
    // diagnostics for the user-visible "nothing happened".
    mockedInvoke.mockRejectedValue("denied-scheme:javascript");
    await expect(
      externalOpen("javascript:alert(1)", "/home/u/proj"),
    ).resolves.toBeUndefined();
    expect(warn).toHaveBeenCalledTimes(1);
    // The refusal reason travels in the first argument (the wire string), the
    // href the user clicked in the second — both are needed to tell "refused by
    // policy" apart from "the OS handler failed" when reading a bug report.
    expect(warn.mock.calls[0][0]).toContain("denied-scheme:javascript");
    expect(warn.mock.calls[0][1]).toBe("javascript:alert(1)");
  });

  it("RESOLVES when the OS handler fails (`os-error:…` is a warn too)", async () => {
    mockedInvoke.mockRejectedValue(new Error("os-error:no handler"));
    await expect(externalOpen("/home/u/proj/notes.md", null)).resolves.toBeUndefined();
    expect(warn).toHaveBeenCalledTimes(1);
    expect(warn.mock.calls[0][0]).toContain("os-error:no handler");
  });
});

describe("getWindowState / listenWindowState (the Linux window tiling IPC boundary)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
    mockedListen.mockReset();
  });

  it("invokes `get_window_state` with no payload", async () => {
    const payload = {
      isTiled: true,
      isMaximized: false,
      isFullscreen: false,
      native: true,
    };
    mockedInvoke.mockResolvedValue(payload);

    const result = await getWindowState();
    expect(mockedInvoke).toHaveBeenCalledWith("get_window_state");
    expect(result).toEqual(payload);
  });

  it("registers `listenWindowState` on the `window-state-changed` event and forwards payload", async () => {
    const unlisten = vi.fn();
    let eventCallback: EventCallback<WindowFrameState> | undefined;
    mockedListen.mockImplementation((_event, cb) => {
      eventCallback = cb as EventCallback<WindowFrameState>;
      return Promise.resolve(unlisten);
    });

    const handler = vi.fn();
    const resultUnlisten = await listenWindowState(handler);

    expect(mockedListen).toHaveBeenCalledWith(
      "window-state-changed",
      expect.any(Function),
    );
    expect(resultUnlisten).toBe(unlisten);

    const payload: WindowFrameState = {
      isTiled: true,
      isMaximized: false,
      isFullscreen: false,
      native: true,
    };
    eventCallback?.({
      event: "window-state-changed",
      id: 1,
      payload,
    });
    expect(handler).toHaveBeenCalledWith(payload);
  });
});

describe("raiseAttentionWindow / listenAttentionAlertClicked (the alert-click IPC boundary)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
    mockedListen.mockReset();
  });

  it("invokes `raise_attention_window` with NO payload (the exact no-args form)", async () => {
    mockedInvoke.mockResolvedValue(undefined);
    await raiseAttentionWindow();
    // Pinned to the ZERO-arg call like `attention_disarm` above: the Rust
    // command takes only its window state, so `{}` would be a DIFFERENT call to
    // `invoke` and this is the one place that drift could be caught.
    expect(mockedInvoke).toHaveBeenCalledWith("raise_attention_window");
    expect(mockedInvoke).toHaveBeenCalledTimes(1);
  });

  it("registers `listenAttentionAlertClicked` on the `attention-alert-clicked` event and forwards payload", async () => {
    const unlisten = vi.fn();
    let eventCallback: EventCallback<AttentionAlertClickedPayload> | undefined;
    mockedListen.mockImplementation((_event, cb) => {
      eventCallback = cb as EventCallback<AttentionAlertClickedPayload>;
      return Promise.resolve(unlisten);
    });

    const handler = vi.fn();
    const resultUnlisten = await listenAttentionAlertClicked(handler);

    // The wire NAME, spelled literally here: `IPC_EVENTS` is the owner, but a
    // key rename inside that const is exactly the drift this file exists to
    // catch (the component tests mock this wrapper wholesale).
    expect(mockedListen).toHaveBeenCalledWith(
      "attention-alert-clicked",
      expect.any(Function),
    );
    expect(resultUnlisten).toBe(unlisten);

    const payload: AttentionAlertClickedPayload = { token: "main1" };
    eventCallback?.({
      event: "attention-alert-clicked",
      id: 1,
      payload,
    });
    expect(handler).toHaveBeenCalledWith(payload);
  });
});

describe("loadHistory (the paged history IPC boundary, ADR 0073)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("invokes load_history with nulls when opts are omitted", async () => {
    const payload = { rows: [], hasMore: false, todos: null };
    mockedInvoke.mockResolvedValue(payload);

    const result = await loadHistory("sess-1");
    expect(mockedInvoke).toHaveBeenCalledWith("load_history", {
      sessionId: "sess-1",
      limit: null,
      beforeId: null,
    });
    expect(result).toEqual(payload);
  });

  it("passes limit and beforeId when provided", async () => {
    const payload = { rows: [], hasMore: true, todos: null };
    mockedInvoke.mockResolvedValue(payload);

    const result = await loadHistory("sess-1", { limit: 500, beforeId: 42 });
    expect(mockedInvoke).toHaveBeenCalledWith("load_history", {
      sessionId: "sess-1",
      limit: 500,
      beforeId: 42,
    });
    expect(result).toEqual(payload);
  });
});

describe("listAgentDefinitionReports (the sidebar Agents modal's IPC boundary, ADR 0068)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("invokes `list_agent_definition_reports` with the `cwd` argument key", async () => {
    mockedInvoke.mockResolvedValue([]);
    await listAgentDefinitionReports("/p/space");
    // Same trap as `list_space_listing` above: Tauri maps a camelCase arg KEY to
    // the snake_case Rust parameter, and `listSkills` proves the rule costs a
    // rename (its Rust `space_path` is sent as `spacePath`). `cwd` is ONE word,
    // so it must stay `cwd` — `cwdPath`/`spacePath` here is a runtime-only
    // failure no Rust test can see (the Rust tests call `agent_definition_reports`
    // directly, never over IPC) and no hook test can see (Task 5 mocks THIS
    // wrapper). `listAgentDefinitionsForSpace` is the neighbouring precedent
    // for the exact same key on the same-shaped command.
    expect(mockedInvoke).toHaveBeenCalledWith("list_agent_definition_reports", {
      cwd: "/p/space",
    });
  });

  it("sends `cwd: null` for the app-scope call — NEVER an omitted key", async () => {
    mockedInvoke.mockResolvedValue([]);
    await listAgentDefinitionReports(null);
    // `cwd` is `Option<String>` on the Rust side, so an ABSENT key would also
    // deserialize to `None` — which is exactly why the explicit `null` is
    // asserted as a CONTRACT and not as a necessity: it is what the
    // neighbouring wrappers do (`{ cwd: spacePath ?? null }`), and a future
    // `cwd ? { cwd } : {}` would silently change the wire shape.
    // `toHaveBeenCalledWith` already distinguishes `null` from absent; the `in`
    // check says it out loud, as the `externalOpen` pin above does.
    const args = mockedInvoke.mock.calls[0][1] as Record<string, unknown>;
    expect(mockedInvoke.mock.calls[0][0]).toBe("list_agent_definition_reports");
    expect("cwd" in args).toBe(true);
    expect(args.cwd).toBeNull();
    expect(mockedInvoke).toHaveBeenCalledWith("list_agent_definition_reports", {
      cwd: null,
    });
  });

  it("returns the rows UNCHANGED (no reshaping of the report)", async () => {
    // The row shape is pinned here rather than left to the modal's tests,
    // because every name below crosses IPC: `override_` in Rust (a keyword)
    // ships as `override`, and the three column structs serialize their
    // `Option`s ALWAYS PRESENT as `null` (no `skip_serializing_if`) — which is
    // why the TypeScript fields are `string | null` and not optional. A rename
    // on either side is invisible to both suites and shows up as a modal that
    // renders "Inherits parent" for a value the file actually set. The payload
    // is a REAL serialized row (ADR 0068's `shadowed` included, required and
    // empty-as-`[]`).
    //
    // issue #101 added TWO more fields and this pin GAINED them as ASSERTIONS,
    // not as quiet fixture edits. The block below is written in the exact
    // spelling `definition_permission.rs` produces — `tools` is an ORDERED ARRAY
    // OF PAIRS (Rust serializes `Vec<(ToolKey, Rules)>` as a 2-element JSON
    // array, never an object), `whole_tool` is SNAKE_CASE (`Rules` carries no
    // `rename_all`, and a rename on the parent DTO never reaches a nested type),
    // `action` is the lowercase verb, and a note is ONE TAGGED OBJECT
    // (`{"unknownKey":"mode"}`) because `FrontmatterNote` is EXTERNALLY tagged.
    // The assertions beneath pin those SERIALISED ELEMENTS rather than a bare
    // `contains`, so a renamed field or a re-tagged enum reddens THIS test —
    // which matters more here than anywhere, because this repo has no Rust↔TS
    // wire-contract test and both suites would otherwise stay green on a drift.
    const row: AgentDefinitionReportDto = {
      name: "scout",
      description: "Fast recon.",
      scope: "space",
      path: "/p/scout.md",
      file: {
        model: "fake/m1",
        thinking: null,
        tools: null,
        permission: {
          tools: [
            ["bash", { patterns: [{ pattern: "*", action: "deny" }], whole_tool: true }],
            [{ unrecognized: "glob" }, { patterns: [{ pattern: "*.json", action: "ask" }], whole_tool: false }],
          ],
        },
      },
      override: { model: null, thinking: null, tools: null, permission: null },
      effective: { model: "fake/m1", thinking: null, tools: null, permission: null },
      source: { model: "file", thinking: "parent", tools: "parent", permission: "file" },
      shadowed: [{ name: "scout", path: "/u/scout.md", scope: "user" }],
      // The row-level declared block, the SAME block the `file` column carries
      // (Rust clones it from the definition twice — `file_permission` and
      // `file_fields(def).permission` are one value).
      filePermission: {
        tools: [
          ["bash", { patterns: [{ pattern: "*", action: "deny" }], whole_tool: true }],
          [{ unrecognized: "glob" }, { patterns: [{ pattern: "*.json", action: "ask" }], whole_tool: false }],
        ],
      },
      // REQUIRED like `shadowed`: a clean file's empty `Vec` is `[]`, never
      // `null` and never an absent key.
      frontmatterNotes: [{ unknownKey: "mode" }, { unrecognizedToolKey: "glob" }],
      // (ADR 0126) REQUIRED like `frontmatterNotes` for the same reason: Rust
      // fills it with `unwrap_or_default()`, so the key always arrives. A
      // refusal is non-empty only when the gate emptied a `tools:` list, and
      // this fixture's row is not that shape.
      toolsRefused: [],
    };
    mockedInvoke.mockResolvedValue([row]);
    await expect(listAgentDefinitionReports("/p/space")).resolves.toEqual([row]);

    // And the column is read as `override`, never Rust's `override_` (a
    // keyword): this compile-time field access IS the pin — a TS type that
    // declared `override_` would not type-check here, and the modal's editor
    // would read a column that never arrives.
    const [out] = await listAgentDefinitionReports("/p/space");
    expect(out.override).toEqual({
      model: null,
      thinking: null,
      tools: null,
      // The stored entry has NO `permission` key at all (ADR 0066's shape is
      // model/thinking/tools), so this column is `null` by construction — never
      // a block, and never `override` in the source column either.
      permission: null,
    });
    expect(out.source.model).toBe("file");
    expect(out.shadowed).toHaveLength(1);

    // ---- issue #101: the permission wire spellings, asserted as ELEMENTS ----

    // The block is the ORDERED PAIR ARRAY, in file order — `bash` first because
    // the file wrote it first, and an assertion that read it as an object could
    // not observe that order at all.
    expect(out.filePermission).toEqual({
      tools: [
        ["bash", { patterns: [{ pattern: "*", action: "deny" }], whole_tool: true }],
        [{ unrecognized: "glob" }, { patterns: [{ pattern: "*.json", action: "ask" }], whole_tool: false }],
      ],
    });
    // THE snake_case key, asserted by name: `whole_tool` and NOT `wholeTool`.
    // A TS mirror that guessed camelCase would read `undefined` here and the
    // row would render a tool-wide deny as a pattern rule — the exact silent
    // drift no other test in either suite can see.
    expect(out.filePermission!.tools[0]![1]).toHaveProperty("whole_tool", true);
    expect(out.filePermission!.tools[0]![1]).not.toHaveProperty("wholeTool");
    // The lowercase verb, and the externally-tagged `ToolKey::Unrecognized`
    // object that keeps an unpoliced key's verbatim name.
    expect(out.filePermission!.tools[0]![1].patterns[0]!.action).toBe("deny");
    expect(out.filePermission!.tools[1]![0]).toEqual({ unrecognized: "glob" });
    // The notes, one TAGGED OBJECT per note, in order. `toEqual` on the whole
    // array is the rot-proof form: a `{kind, value}` mirror of these objects
    // fails it, where `JSON.stringify(...).includes("mode")` would pass.
    expect(out.frontmatterNotes).toEqual([
      { unknownKey: "mode" },
      { unrecognizedToolKey: "glob" },
    ]);
    // `source.permission` is `file` here — Rust reports the FILE layer exactly
    // when the block exists, and there is no fourth `OverrideSource` variant.
    expect(out.source.permission).toBe("file");
  });

  it("a file that says nothing about permissions still sends both fields", async () => {
    // The empty-case wire shape, pinned separately because it is the shape
    // EVERY row in the ordinary install arrives as, and because the two fields
    // are empty in two DIFFERENT ways: `filePermission` is Rust `Option` so it
    // is `null`, while `frontmatterNotes` is a REQUIRED `Vec` so it is `[]`.
    // A mirror that declared the notes `null`-able, or the block optional,
    // would read fine here and lie about the wire.
    const row: AgentDefinitionReportDto = {
      name: "scout",
      description: "Fast recon.",
      scope: "space",
      path: "/p/scout.md",
      file: { model: null, thinking: null, tools: null, permission: null },
      override: { model: null, thinking: null, tools: null, permission: null },
      effective: { model: null, thinking: null, tools: null, permission: null },
      source: { model: "parent", thinking: "parent", tools: "parent", permission: "parent" },
      shadowed: [],
      filePermission: null,
      frontmatterNotes: [],
      // (ADR 0126) The third always-present `Vec`, at the same empty value.
      toolsRefused: [],
    };
    mockedInvoke.mockResolvedValue([row]);
    const [out] = await listAgentDefinitionReports("/p/space");
    expect(out.filePermission).toBeNull();
    expect(out.frontmatterNotes).toEqual([]);
    // No block ⇒ no file layer: Rust reports `parent`, never a fourth word.
    expect(out.source.permission).toBe("parent");
  });
});


describe("sessionRecency (the ADR 0075 recency IPC boundary)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("invokes `session_recency` with no payload", async () => {
    // Same trap as `list_space_listing` above: the Rust command is
    // `commands::history::session_recency` and NOTHING in this repo drives it
    // over IPC in a test (the Rust tests call `Db::session_recency` directly),
    // so a renamed command or a stray argument object is a runtime-only failure
    // in the desktop app. Pinned to the ZERO-arg call, as `attention_disarm` is:
    // the command takes only `State<Arc<Db>>`, so `{}` would be a different call
    // to `invoke` and this is the one place that drift can be caught.
    const payload = [{ sessionId: "s1", lastActiveAt: 9_999_999_999_999 }];
    mockedInvoke.mockResolvedValue(payload);
    await expect(sessionRecency()).resolves.toEqual(payload);
    // The rows come back UNCHANGED (the store keys them by `sessionId` itself).
    // The stamp is the far-future one, per the fixture rule: a mocked payload
    // must not be able to look like a `now_ms()` value, so a wrapper that
    // invented or defaulted `lastActiveAt` cannot pass this green.
    expect(mockedInvoke).toHaveBeenCalledWith("session_recency");
    expect(mockedInvoke).toHaveBeenCalledTimes(1);
  });
});


describe("taskNumbers (the Task badge IPC boundary, spec D3/D12)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("invokes `task_numbers` with no payload", async () => {
    // Same trap as `session_recency` above: the Rust command is
    // `commands::tasks::task_numbers` and NOTHING in this repo drives it over IPC
    // in a test (the Rust tests call `Db::task_numbers` directly), so a renamed
    // command or a stray argument object is a runtime-only failure in the desktop
    // app. Pinned to the ZERO-arg call: the command takes only
    // `State<Arc<Db>>`, so `{}` would be a DIFFERENT call to `invoke`.
    // The rows are the real wire shape — camelCase, and `stageSlug` carrying an
    // explicit `null` for the nullable column, because a fixture that omitted it
    // could not tell a `null` lane from an absent one.
    const payload = [
      { sessionId: "s1", taskNumber: 7, stageSlug: "implement" },
      { sessionId: "s2", taskNumber: 3, stageSlug: null },
    ];
    mockedInvoke.mockResolvedValue(payload);
    await expect(taskNumbers()).resolves.toEqual(payload);
    // UNCHANGED: the store keys them by `sessionId` itself and pairs the number
    // with the lane in `setTaskNumbers` — a wrapper that tidied or pre-keyed the
    // rows would be red here.
    expect(mockedInvoke).toHaveBeenCalledWith("task_numbers");
    expect(mockedInvoke).toHaveBeenCalledTimes(1);
  });
});

describe("reorderSessions (the sidebar drag write path, ADR 0075)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("invokes `reorder_sessions` with the `ids` argument key", async () => {
    mockedInvoke.mockResolvedValue(undefined);
    await reorderSessions(["s2", "s1", "s3"]);
    // The ORDER is asserted exactly as given: the argument is the sidebar's
    // whole visible slice of ONE Space in its new order, and
    // `Db::reorder_sessions` writes the slice index as each row's stored order
    // number. A wrapper that sorted, deduped or
    // otherwise tidied the list would silently corrupt the drag and stay green
    // on every other surface.
    expect(mockedInvoke).toHaveBeenCalledWith("reorder_sessions", {
      ids: ["s2", "s1", "s3"],
    });
  });
});

describe("reorderSpaces (the tab-strip drag write path, ADR 0075)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("invokes `reorder_spaces` with the `paths` argument key", async () => {
    mockedInvoke.mockResolvedValue(undefined);
    await reorderSpaces(["/b", "/a"]);
    // `paths`, NOT `ids`: the `spaces` table is keyed by the canonical path
    // (`space_key`), and the command layer passes it through RAW (no
    // re-canonicalizing — a folder that vanished mid-drag would otherwise be
    // skipped and leave a PARTIAL renumber). The KEY name is the whole contract:
    // `{ ids: [...] }` against Rust's `paths` parameter is a runtime-only failure
    // no Rust test and no component test can see.
    expect(mockedInvoke).toHaveBeenCalledWith("reorder_spaces", {
      paths: ["/b", "/a"],
    });
  });
});

describe("reorderTasks (the within-column drag write path, spec §3)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("invokes `reorder_tasks` with `spacePath`, `stageSlug` and `taskIds`", async () => {
    mockedInvoke.mockResolvedValue(undefined);
    await reorderTasks("/space/x", "doing", ["tsk_c", "tsk_a", "tsk_b"]);
    // All THREE keys are load-bearing and none of them is the shape
    // `reorderSpaces`/`reorderSessions` use: this slice is scoped to one column
    // of one Space, so Rust's `space_path` + `stage_slug` travel with it and the
    // command refuses an id that is not in that pair. Tauri maps each camelCase
    // key to its snake_case Rust parameter, so a typo in any one of them is a
    // runtime-only failure in the desktop app that no Rust test and no component
    // test can see.
    expect(mockedInvoke).toHaveBeenCalledWith("reorder_tasks", {
      spacePath: "/space/x",
      stageSlug: "doing",
      taskIds: ["tsk_c", "tsk_a", "tsk_b"],
    });
  });

  it("passes the id list through UNTOUCHED — the given order IS the stored order", async () => {
    mockedInvoke.mockResolvedValue(undefined);
    const ids = ["tsk_z", "tsk_m", "tsk_a"];
    await reorderTasks("/space/x", "backlog", ids);
    // `Db::reorder_tasks` writes the SLICE INDEX as each card's `sort_order`, so a
    // wrapper that sorted, deduped, reversed or otherwise tidied the list would
    // silently corrupt the drag and stay green on every other surface. The exact
    // array is asserted, in the exact order.
    const [, args] = mockedInvoke.mock.calls[0]!;
    expect(args).toEqual({
      spacePath: "/space/x",
      stageSlug: "backlog",
      taskIds: ["tsk_z", "tsk_m", "tsk_a"],
    });
    expect((args as { taskIds: string[] }).taskIds).toEqual(ids);
    expect(mockedInvoke).toHaveBeenCalledTimes(1);
  });

  it("resolves void (no row back) — a reorder is a write, not a read", async () => {
    mockedInvoke.mockResolvedValue(undefined);
    // The wrapper's contract is `Promise<void>`: unlike `editTask`/`moveTask` it
    // returns NO row, so a caller cannot read the new positions off the result
    // and must not expect `sortOrder` to arrive. Pinned so a future "return the
    // re-read board for convenience" change is a deliberate one.
    const result = await reorderTasks("/space/x", "done", []);
    expect(result).toBeUndefined();
    // An EMPTY slice is passed through, not skipped client-side: Rust's
    // `stage_slug` check still runs, so a bad slug on an empty column is refused
    // rather than silently accepted here.
    expect(mockedInvoke).toHaveBeenCalledWith("reorder_tasks", {
      spacePath: "/space/x",
      stageSlug: "done",
      taskIds: [],
    });
  });

  it("propagates the `not_found` rejection naming the foreign card", async () => {
    // The Rust side refuses an id that is not in this (Space, stage) pair with
    // the ADR 0063 envelope. The wrapper must NOT swallow it into a resolved
    // promise: a reorder that silently failed leaves the board showing an order
    // the store invented, which is the silent-green shape this repo keeps
    // refusing. A caller that reverts its optimistic reorder does so from this
    // rejection.
    mockedInvoke.mockRejectedValue({
      kind: "not_found",
      message: "no task with id tsk_foreign",
    });
    await expect(
      reorderTasks("/space/x", "backlog", ["tsk_local", "tsk_foreign"]),
    ).rejects.toMatchObject({ kind: "not_found" });
  });
});


describe("the workflow_run wrappers (the auto-advance chain's bookkeeping IPC)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  /** An OPEN `WorkflowRunRow`: the eight camelCase keys the type serialises. It
   *  rides as the `run` field of every verdict fixture below, and it used to be
   *  what `commands::tasks::workflow_run_open` answered directly — that command and
   *  its wrapper are deleted (dead IPC), so this is now a nested fixture rather than
   *  a command's own answer, and the two tests that pinned the wrapper went with it.
   *  The stamps are the far-future fixture
   *  values the repo's rule requires (a mocked payload must not be able to look
   *  like a real `now_ms()`), and `costUsd: null` is deliberate — it is the state
   *  a USD ceiling cannot see, so it must be a value these tests carry rather than
   *  one they avoid. */
  const openRun = {
    id: "wfr_00000000-0000-4000-8000-000000000001",
    spacePath: "/space/chain",
    taskId: "tsk_1",
    startedAt: 1_700_000_000_001,
    finishedAt: null,
    steps: 2,
    costUsd: null,
    stopReason: null,
  };

  /** The VERDICT `commands::tasks::workflow_run_step` answers: the five camelCase
   *  keys `AdvanceVerdict` serialises, with the row above nested in `run`. The
   *  command used to answer the bare row, and these fixtures are how the shape
   *  change is pinned from this side — a wrapper that still typed its answer
   *  `WorkflowRunRow` would compile against nothing (the wire sends a verdict) and
   *  the settle-handler written against it would read `undefined` for `advance`.
   *  `maxSteps: 20` / `ceilingUsd: 10` are the SHIPPED FALLBACKS; they are spelled
   *  as fixture values here and nowhere in `src/lib/tauri/**`, because the
   *  constants are Rust-only on purpose and a copy in the wrapper layer is the
   *  drift this verdict exists to remove. */
  const verdict = {
    run: openRun,
    advance: true,
    stop: null,
    maxSteps: 20,
    ceilingUsd: 10,
  };

  it("workflowRunStep invokes `workflow_run_step` with all three argument keys", async () => {
    mockedInvoke.mockResolvedValue({
      ...verdict,
      run: { ...openRun, steps: 3 },
    });
    await expect(
      workflowRunStep("/space/chain", "tsk_1", 0.25),
    ).resolves.toEqual({ ...verdict, run: { ...openRun, steps: 3 } });
    expect(mockedInvoke).toHaveBeenCalledWith("workflow_run_step", {
      spacePath: "/space/chain",
      taskId: "tsk_1",
      costDeltaUsd: 0.25,
    });
  });

  it("workflowRunStep sends `costDeltaUsd: null` for a step with no figure — never `0`", async () => {
    // THE assertion of this cluster. `null` and a number are different writes on
    // the Rust side: `null` leaves `cost_usd` untouched, a number does
    // `COALESCE(cost_usd, 0.0) + x`. Send `0` for "unknown" and a chain whose
    // Sessions never reported a figure accumulates a real `0.0`, which is ADR 0082's
    // phantom zero — and a ceiling compared against a figure that is a lie reads as
    // "under budget" forever. Asserted through `JSON.stringify` (the encoder the
    // real `invoke` uses) because an `undefined` here would encode as an ABSENT key,
    // which is a third thing the command does not accept.
    mockedInvoke.mockResolvedValue(verdict);
    await workflowRunStep("/space/chain", "tsk_1", null);
    const [, args] = mockedInvoke.mock.calls[0]!;
    expect(JSON.parse(JSON.stringify(args))).toEqual({
      spacePath: "/space/chain",
      taskId: "tsk_1",
      costDeltaUsd: null,
    });
  });

  it("workflowRunStep passes a REAL `0` through as `0` (a free step is not an unknown one)", async () => {
    // The other half of the boundary above, and the reason `?? 0` or `|| null` in
    // the wrapper would both be bugs: `0` is a figure a Session reported, and it
    // must reach the `COALESCE` arm rather than the "say nothing" arm.
    mockedInvoke.mockResolvedValue({
      ...verdict,
      run: { ...openRun, costUsd: 0 },
    });
    await workflowRunStep("/space/chain", "tsk_1", 0);
    expect(mockedInvoke).toHaveBeenCalledWith("workflow_run_step", {
      spacePath: "/space/chain",
      taskId: "tsk_1",
      costDeltaUsd: 0,
    });
  });

  it("workflowRunStep returns the verdict AS-IS (the guard's decision, unedited)", async () => {
    // TWO things this forwards untouched, and both are load-bearing. The ROW: the
    // Rust command reads it back AFTER the write precisely so the caller compares
    // the STORED counter against its bound, and a wrapper that re-counted it here
    // would put a second copy of the increment rule on this side of the wire. The
    // VERDICT: `advance` / `stop` / `maxSteps` / `ceilingUsd` are the guard's
    // decision and its EFFECTIVE bounds, computed in Rust because the fallback
    // constants are Rust-only — a wrapper that defaulted, coerced or "simplified"
    // any of them (say `stop: verdict.stop ?? "max_steps"`) would put the policy
    // back on this side of the wire, which is the thing the verdict was introduced
    // to remove. Hence `toBe`: identity, not equality.
    mockedInvoke.mockResolvedValue(verdict);
    await expect(workflowRunStep("/space/chain", "tsk_1", null)).resolves.toBe(
      verdict,
    );
  });

  it("workflowRunStep delivers a stopped chain's verdict with its reason and both bounds", async () => {
    // The shape T6b's settle-handler is written against, and the one the wrapper must
    // not touch: `advance: false` arrives WITH the snake_case `stop` and the two
    // EFFECTIVE bounds, because the handler has to close the run using the same
    // vocabulary the record stores (`workflowRunClose`'s `stopReason`) and has to say
    // out loud what the bound WAS — a number it cannot derive, since the fallback is
    // Rust-side. A wrapper that dropped `maxSteps` when it equalled the row's `steps`
    // (a plausible "tidy-up") would leave the handler able to report only that a chain
    // stopped.
    const stopped = {
      run: { ...openRun, steps: 20, costUsd: 4.5 },
      advance: false,
      stop: "max_steps" as const,
      maxSteps: 20,
      ceilingUsd: 10,
    };
    mockedInvoke.mockResolvedValue(stopped);
    const answered = await workflowRunStep("/space/chain", "tsk_1", 0.5);
    expect(answered).toEqual(stopped);
    expect(answered.stop).toBe("max_steps");
    expect(answered.maxSteps).toBe(20);
    expect(answered.ceilingUsd).toBe(10);
    expect(answered.run.steps).toBe(20);
  });

  it("workflowRunClose invokes `workflow_run_close` with `taskId` and `stopReason`", async () => {
    mockedInvoke.mockResolvedValue(undefined);
    await expect(workflowRunClose("tsk_1", "cost_ceiling")).resolves.toBeUndefined();
    // `stopReason` is the record's only narrative field and it is stored VERBATIM,
    // so no normalizing, lowercasing or defaulting belongs in this wrapper. The
    // spelling is a real one from the shared vocabulary — `ChainStop::as_str()`'s
    // four (`max_steps`, `cost_ceiling`, `no_next_stage`, `launch_refused`), plus
    // `"manual"`, plus `"interrupted"` (written by Rust's `Db::open`), plus a
    // verbatim `StopReason` — cited rather than retyped, because the enumeration
    // that used to sit here named `"steps"` and `"ceiling"`, which nothing emits.
    expect(mockedInvoke).toHaveBeenCalledWith("workflow_run_close", {
      taskId: "tsk_1",
      stopReason: "cost_ceiling",
    });
  });

  it("workflowRunClose takes NO spacePath (the Db verb scopes on the card alone)", async () => {
    // `Db::workflow_run_close` updates `WHERE task_id = ?1 AND finished_at IS NULL`.
    // A `spacePath` here would be an argument with no parameter behind it, and the
    // failure mode is the quiet one: Tauri drops it, the close still succeeds, and
    // the wrapper's signature has become a lie about what binds the write.
    mockedInvoke.mockResolvedValue(undefined);
    await workflowRunClose("tsk_1", "manual");
    const [, args] = mockedInvoke.mock.calls[0]!;
    expect(Object.keys(args as Record<string, unknown>)).toEqual([
      "taskId",
      "stopReason",
    ]);
  });
});

describe("editTask (the per-field patch IPC boundary)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("sends NO title/body/specPath key when they are omitted (absent is not null)", async () => {
    // THE assertion this plan exists to make. An omitted argument arrives at Rust
    // as an ABSENT key, while an explicit `null` arrives as a key holding `null` —
    // and Rust's `Option<String>` cannot tell those apart (both deserialize to
    // `None`), which is why the command reads presence off the raw body
    // (`tauri::ipc::Request`) instead of its own arguments.
    //
    // Asserted on the ENCODED payload, not on the object the mock recorded, and
    // that distinction is measured rather than assumed: the mock sees the
    // wrapper's literal `{ taskId, title, body, specPath }`, which DOES carry all
    // four keys with the value `undefined`, so `expect(args).not.toHaveProperty
    // ("title")` is RED against a correct wrapper. `JSON.stringify` — the encoder
    // the real `invoke` hands the payload to — drops every `undefined` property,
    // and THAT is the boundary where "absent" becomes representable. So the
    // round-trip below is the honest instrument: it fails the moment anyone
    // normalizes `undefined` to `null` (the `sendPrompt` `?? []` habit), which
    // would turn every keep-it into a clear-it and blank a card's body and spec
    // path on a rename.
    mockedInvoke.mockResolvedValue(null);
    await editTask("tsk_1");
    const [, args] = mockedInvoke.mock.calls[0]!;
    const wire = JSON.parse(JSON.stringify(args));
    expect(Object.keys(wire)).toEqual(["taskId"]);
    expect(wire).not.toHaveProperty("title");
    expect(wire).not.toHaveProperty("body");
    expect(wire).not.toHaveProperty("specPath");
  });

  it("sends three explicit nulls for `editTask(id, null, null, null)` (the clear)", async () => {
    // The other half of the boundary: `null` survives UNNORMALIZED, because a
    // wrapper that folded it away would leave no way to say "clear this field" at
    // all — and `""` is not the answer (Task 2: an empty spec path renders nothing,
    // so a `""` written into `spec_path` is a field that is neither set nor null).
    // The `compactSession` "null is not an empty string" shape, one layer over.
    //
    // This pins the ENCODING only. On the wire a `title: null` is then REFUSED by
    // the command (`tasks.title` is `NOT NULL`) — see the wrapper's doc — so this
    // call shape is the payload the wrapper produces, not a call that lands.
    mockedInvoke.mockResolvedValue(null);
    await editTask("tsk_1", null, null, null);
    const [, args] = mockedInvoke.mock.calls[0]!;
    expect(args).toEqual({
      taskId: "tsk_1",
      title: null,
      body: null,
      specPath: null,
    });
    // And it survives the encoder: `JSON.stringify` keeps a `null` property it
    // would DROP if it were `undefined`, so the three nulls really do arrive as
    // three keys holding null. That difference — one edge of the encoder, two
    // answers — is the whole mechanism, so both halves are pinned.
    expect(JSON.parse(JSON.stringify(args))).toEqual({
      taskId: "tsk_1",
      title: null,
      body: null,
      specPath: null,
    });
  });

  it("passes string arguments through UNCHANGED (no trim, no normalize)", async () => {
    // A patch writes WHAT WAS PASSED. A wrapper that trimmed or defaulted a
    // whitespace-only title would make the Rust side's `empty_title` refusal
    // unreachable from the UI, so the two title writers would disagree about what
    // a title is — the exact reason `createTask` does the same no-cleaning here.
    mockedInvoke.mockResolvedValue(null);
    await editTask("tsk_1", "  Renamed  ", "", "docs/spec.md");
    const [, args] = mockedInvoke.mock.calls[0]!;
    expect(args).toEqual({
      taskId: "tsk_1",
      title: "  Renamed  ",
      body: "",
      specPath: "docs/spec.md",
    });
  });

  it("returns the resolved `TaskRow` AS-IS (the row the write landed in)", async () => {
    // The caller re-renders the card from this row — `specPath: null` after a
    // clear is what removes the `spec` chip (Task 2's render guard). A wrapper that
    // reshaped or dropped it would leave the chip on screen over a cleared column,
    // and `undefined` in place of the row would break every caller that reads
    // `updatedAt` off it.
    const row = {
      id: "tsk_1",
      spacePath: "/space/x",
      number: 3,
      title: "Renamed",
      body: null,
      specPath: null,
      stageSlug: "doing",
      sortOrder: 0,
      createdAt: 1,
      updatedAt: 2,
    };
    mockedInvoke.mockResolvedValue(row);
    await expect(editTask("tsk_1", null, null, null)).resolves.toBe(row);
  });
});

describe("the desktop-owned Search-provider key IPC boundary (ADR 0121, Task 5)", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("invokes `get_search_provider_keys` with NO payload", async () => {
    mockedInvoke.mockResolvedValue([]);
    await getSearchProviderKeys();
    // Pinned to the ZERO-arg form like `raise_attention_window` above: the Rust
    // command takes only its managed `Arc<Db>`, so `{}` would be a DIFFERENT call
    // on the wire — and this is the only place that drift can be caught, because no
    // Rust test registers this command over IPC.
    expect(mockedInvoke).toHaveBeenCalledWith("get_search_provider_keys");
    expect(mockedInvoke).toHaveBeenCalledTimes(1);
  });

  it("invokes `set_search_provider_key` with the `providerId`/`apiKey` argument keys", async () => {
    mockedInvoke.mockResolvedValue(undefined);
    await setSearchProviderKey("specstream", "ssk_typed");
    // The command NAME and BOTH arg KEYS: Tauri maps the camelCase keys to the
    // snake_case Rust parameters (`provider_id`, `api_key`) and a typo in the name or
    // either key fails only at runtime, in the desktop app, with every suite green.
    expect(mockedInvoke).toHaveBeenCalledWith("set_search_provider_key", {
      providerId: "specstream",
      apiKey: "ssk_typed",
    });
  });

  it("sends the EMPTY string for a clear — no separate verb, no absent key", async () => {
    // `""` IS the clear (the backend trims and an empty result deletes the row), so
    // the wrapper must send it rather than dropping the key or short-circuiting
    // client-side: an absent `apiKey` would fail to deserialize on the Rust side
    // (the parameter is a `String`, not an `Option<String>`) and a wrapper-level
    // early return would leave the stored key in place while the UI showed it gone.
    mockedInvoke.mockResolvedValue(undefined);
    await setSearchProviderKey("specstream", "");
    expect(mockedInvoke).toHaveBeenCalledWith("set_search_provider_key", {
      providerId: "specstream",
      apiKey: "",
    });
    expect(mockedInvoke).toHaveBeenCalledTimes(1);
  });

  it("returns the DTO array UNCHANGED (no reshaping, no key field invented)", async () => {
    // The row renders `configured` and `hasEnvOverride` off these objects, and the
    // wire carries NO secret — a wrapper that reshaped, defaulted, or invented a
    // `apiKey: ""` field would be a lie about a value the backend refuses to send.
    const rows = [
      { providerId: "specstream", configured: true, hasEnvOverride: false },
    ];
    mockedInvoke.mockResolvedValue(rows);
    await expect(getSearchProviderKeys()).resolves.toEqual(rows);
  });
});
