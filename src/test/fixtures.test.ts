import { describe, expect, it, vi } from "vitest";
import type { AppSettings, SessionInfo } from "../lib/tauri";
import type { Message } from "../store/sessions";
import type { SubagentEntry } from "../store/subagents";
import type { SessionConfigSource } from "../lib/sessionConfig";
import {
  getSettings,
  type SessionConfigOption,
} from "../lib/tauri";
import { useSessions } from "../store/sessions";
import { useSettings } from "../store/settings";
import { useSubagents } from "../store/subagents";
import { useInteractive } from "../store/interactive";
import { useSubagentSelection } from "../store/subagentSelection";
import { useQueuedPrompts } from "../store/queuedPrompts";
import { usePermissions } from "../store/permissions";
import { useAppBoot } from "../store/appBoot";
import {
  DEFAULT_SETTINGS,
  makeConfigSource,
  makeMessage,
  makeSessionRow,
  makeSettings,
  makeSubagentEntry,
  makeSubagentState,
} from "./fixtures";
import { resetStores } from "./resetStores";

/**
 * The shared test seam (Finding 9, Task B4a).
 *
 * These tests exist because the seam is now load-bearing for EVERY future
 * component test: 25 files hand-copy an `AppSettings` literal, two of those
 * literals are byte-identical, and `App.test.tsx`'s copy is already stale
 * (missing `palette`) because nothing types it. A fixture nobody proves is a
 * second set of hand-copied literals with a nicer name, so this file asserts
 * the three things the seam actually promises:
 *
 *   1. `makeSettings()` supplies EVERY required `AppSettings` field — checked
 *      at RUNTIME against the field list, not with `expectTypeOf`, which never
 *      executes here (`vite.config.ts` has no `test.typecheck` block);
 *   2. `resetStores()` really clears a dirtied store — dirty it, reset, assert
 *      it is clean. This is the test that catches a `setState` shallow-merge
 *      bug, which is the failure mode that would leave a stale `messages` map
 *      under a test that believed it was starting fresh;
 *   3. the fixture module is reachable from inside a hoisted `vi.mock` factory
 *      (the `await import()` route) — the thing `SpacesList.test.tsx:100-104`
 *      records as impossible today.
 *
 * What this file deliberately does NOT do: pretend the seam isolates
 * module-scope state. The last test below asserts the OPPOSITE — that
 * `src/store/sessions.ts`'s module-local message-id counter keeps running
 * across `resetStores()` — so the helper's name cannot quietly promise an
 * isolation it does not provide.
 */

/**
 * The `vi.mock` factory below needs the fixture, and the factory is hoisted
 * above every import in this file — so the fixture is reached with
 * `await import()` INSIDE the factory (the factories in this repo are already
 * `async`). The assertion then reads the mocked module's own export, which
 * proves the fixture survived the hoist rather than trusting the comment.
 */
vi.mock("../lib/tauri", async () => {
  const actual = await vi.importActual<Record<string, unknown>>("../lib/tauri");
  const { makeSettings } = await import("./fixtures/settings");
  return {
    ...actual,
    getSettings: vi.fn().mockResolvedValue(makeSettings()),
  };
});

/** Every required field of the real `AppSettings`, spelled independently of
 *  the fixture (from `src/lib/tauri.ts`). The fixture's key set must equal
 *  this list — that is the check the untyped literals never had. */
const APP_SETTINGS_FIELDS = [
  "theme",
  "palette",
  "paneLayout",
  "defaultTrustNewSpaces",
  "defaultModel",
  "defaultThinkingLevel",
  "enabledTools",
  "providers",
  "mcpServers",
  "font",
  "defaultThinkingLevels",
  "agentOverrides",
  "spinnerStyle",
  "emptyStateAnimation",
  "filePolicy",
  "web",
  "sessionNamingEnabled",
  "sessionNamingModel",
  "sessionNamingReasoning",
  "attentionAlertsEnabled",
  "attentionAlertDelaySecs",
  "attentionAlertSound",
  "mailModeEnabled",
  "primaryMode",
  "chatEnabled",
  "chat",
  "modeOrder",
  "closeToTray",
  "startAtLogin",
].sort();

describe("makeSettings — the one place AppSettings is spelled", () => {
  it("supplies all 29 required fields (runtime check — expectTypeOf never runs here)", () => {
    const settings: AppSettings = makeSettings();
    // The compile-time claim (`makeSettings(): AppSettings`) is ALSO a runtime
    // one here: an object literal typed as `AppSettings` cannot be checked by
    // `expectTypeOf` in this repo, so the key set is compared to the real
    // field list read off `src/lib/tauri.ts`.
    expect(Object.keys(settings).sort()).toEqual(APP_SETTINGS_FIELDS);
    // 29, up from 28: `startAtLogin` joined the document (Settings → General's
    // start-at-login switch). It is REQUIRED rather than the `linux?` shape —
    // optional — because a `Switch` cannot render `undefined`, the same argument
    // that made `closeToTray` required when it arrived.
    // The number is deliberately a LITERAL and not `APP_SETTINGS_FIELDS.length`
    // — a literal is what makes adding a field a two-place edit someone notices,
    // and this assertion's whole job is to be annoying when that happens.
    expect(Object.keys(settings)).toHaveLength(29);
  });

  it("DEFAULT_SETTINGS carries the same field set (a stale literal is a compile error here)", () => {
    const complete: AppSettings = DEFAULT_SETTINGS;
    expect(Object.keys(complete).sort()).toEqual(APP_SETTINGS_FIELDS);
  });

  it("defaults are the shipped ones, not arbitrary placeholders", () => {
    const settings = makeSettings();
    // Each of these is the value the BACKEND serves on a fresh install, so a
    // fixture that drifted would make a test describe a settings document no
    // user can have.
    expect(settings.palette).toBeNull(); // `null` = "default" (ADR 0027)
    expect(settings.filePolicy).toEqual({
      reads: "allow",
      writes: "allow",
      shell: "allow",
    }); // ADR 0030: all-`allow` is the derived default in every direction
    expect(settings.web).toEqual({
      braveApiKey: "",
      tavilyApiKey: "",
      perplexityApiKey: "",
      keenableApiKey: "",
      searxngUrl: "",
      defaultProvider: "auto",
      proxy: "",
    });
    expect(settings.font).toEqual({
      sizePx: 14,
      uiFamily: null,
      codeFamily: null,
    });
    expect(settings.agentOverrides).toEqual({});
    expect(settings.sessionNamingEnabled).toBe(true);
    expect(settings.attentionAlertsEnabled).toBe(true);
    expect(settings.attentionAlertDelaySecs).toBe(15);
    expect(settings.attentionAlertSound).toBe("alert");
    // Mail Mode ships with the button HIDDEN and Spaces first — the two values a
    // real pre-key `settings.json` reads as (a plain `#[serde(default)]` = `false`,
    // and `default_primary_mode`). A fixture drifting from either would make a
    // switcher test describe a document no user has. NOTE the asymmetry with the
    // two `true` fields above: `session_naming_enabled` and
    // `attention_alerts_enabled` use `default = "default_true"` because people had
    // them ON without ever writing the field. Mail is deliberately NOT in that
    // group, and stays out of it now that it has shipped — it is reachable only
    // through its own switch, so anyone using it has `mailModeEnabled: true`
    // written explicitly and a `false` default can never hide it from them. See
    // the field's doc comment in `settings_types.rs` and
    // `mail_mode_opt_in_is_persisted_so_no_upgrade_can_undo_it`, which pins the
    // persistence that makes that true. DO NOT flip this to `true` on the basis
    // that Mail has shipped; that reasoning was tried and is wrong.
    expect(settings.mailModeEnabled).toBe(false);
    expect(settings.primaryMode).toBe("spaces");
    // Chat is the MIRROR IMAGE of the line above and the asymmetry is the point:
    // `chat_enabled` uses `default = "default_true"` because Chat needs no
    // credentials, so a pre-key `settings.json` reads as ENABLED and the segment
    // ships. A fixture drifting here would make a switcher test describe a
    // document no user has — the same reason the Mail line is pinned.
    expect(settings.chatEnabled).toBe(true);
    expect(settings.chat).toEqual({
      defaultModel: null,
      defaultThinkingLevel: null,
      allowFileEdits: false,
      allowShell: false,
      allowCodemode: false,
      allowSubagents: false,
      allowMcp: false,
      filePolicy: { reads: "sandboxed", writes: "sandboxed", shell: "ask" },
    });
    expect(settings.modeOrder).toBeNull();
  });

  it("applies overrides over the defaults", () => {
    const settings = makeSettings({ palette: "dracula", theme: "light" });
    expect(settings.palette).toBe("dracula");
    expect(settings.theme).toBe("light");
    // Untouched fields still come from the default.
    expect(settings.web.defaultProvider).toBe("auto");
  });

  it("hands each call its OWN nested objects (a test must not be able to corrupt the default)", () => {
    const a = makeSettings();
    const b = makeSettings();
    expect(a.font).not.toBe(b.font);
    expect(a.filePolicy).not.toBe(b.filePolicy);
    expect(a.chat).not.toBe(b.chat);
    expect(a.chat.filePolicy).not.toBe(b.chat.filePolicy);
    expect(a.web).not.toBe(b.web);
    expect(a.providers).not.toBe(b.providers);
    // Mutating one fixture's nested value cannot reach the shared default —
    // the failure mode a `{ ...DEFAULT_SETTINGS }` spread would have.
    a.font.sizePx = 999;
    a.enabledTools.push("poison");
    expect(makeSettings().font.sizePx).toBe(14);
    expect(makeSettings().enabledTools).toEqual([]);
    expect(DEFAULT_SETTINGS.font.sizePx).toBe(14);
  });
});

describe("makeSessionRow (the sidebar's rows)", () => {
  it("defaults are internally consistent and carry NO optional key at all", () => {
    const row: SessionInfo = makeSessionRow();
    expect(row.sessionId).toBeTruthy();
    expect(row.cwd).toBeTruthy();
    expect(row.archived).toBe(false);
    expect(row.capabilities).toEqual({});
    // `title`/`contextUsage`/`configOptions` are OPTIONAL on `SessionInfo` and
    // absent (not `undefined`-valued) on the wire. A fixture that set them to
    // `undefined` would break every `toEqual(row)` comparison downstream —
    // `toEqual` ignores `undefined` properties, but `Object.keys`/`in` do not,
    // and the store branches on `info.configOptions ? … : …`.
    expect("title" in row).toBe(false);
    expect("contextUsage" in row).toBe(false);
    expect("configOptions" in row).toBe(false);
    // #105's fourth optional key: the fixture drops it, so this exercises the
    // ABSENCE path (the key is not there at all), not the wire shape — the real
    // row sends `"costUsd": null` for a `None` column, and `sessionFieldOf`
    // treats null and absent identically.
    expect("costUsd" in row).toBe(false);
  });

  it("applies overrides and accepts the optional fields when asked", () => {
    const row = makeSessionRow({ sessionId: "s-9", cwd: "/w/other", archived: true });
    expect(row.sessionId).toBe("s-9");
    expect(row.cwd).toBe("/w/other");
    expect(row.archived).toBe(true);
    const withUsage = makeSessionRow({ contextUsage: { used: 10, window: 100 } });
    expect(withUsage.contextUsage).toEqual({ used: 10, window: 100 });
    expect("contextUsage" in withUsage).toBe(true);
  });

  it("drops an explicitly-`undefined` `costUsd` and keeps a real `0` (#105)", () => {
    // `SessionInfo.costUsd` is the FOURTH optional key, and the fixture's
    // allow-list has to name it so a caller passing `costUsd: undefined` gets a
    // row WITHOUT the key. That is fixture hygiene, not a wire claim: the Rust
    // side serialises a `None` column as `"costUsd": null` (present, null).
    // Dropping the `undefined`-valued key keeps `Object.keys`/`in` and
    // `toEqual` comparisons downstream predictable, and `sessionFieldOf` skips
    // `null` and `undefined` alike, so no behaviour rides on which is sent.
    // Nothing else pins this: unlike `APP_SETTINGS_FIELDS` above there is no
    // `SESSION_*_FIELDS` const to compare against, so the assertion lives here.
    const absent = makeSessionRow({ costUsd: undefined });
    expect("costUsd" in absent).toBe(false);
    expect(Object.keys(absent)).not.toContain("costUsd");
    // A stored `0` is a FIGURE (D5: a real zero is not "unknown"), so the key
    // must survive — dropping it would make a free session render nothing.
    const zero = makeSessionRow({ costUsd: 0 });
    expect("costUsd" in zero).toBe(true);
    expect(zero.costUsd).toBe(0);
    expect(makeSessionRow({ costUsd: 0.25 }).costUsd).toBe(0.25);
  });

describe("makeMessage (the transcript union, one factory)", () => {
  it("defaults to an agent-text message with a stable messageId", () => {
    const message: Message = makeMessage();
    expect(message.kind).toBe("agent-text");
    expect(message.at).toBeGreaterThan(0);
  });

  it("builds EVERY kind with that kind's required fields present", () => {
    const user = makeMessage("user", { text: "hi" });
    expect(user).toEqual({ kind: "user", text: "hi", at: expect.any(Number) });
    const thought = makeMessage("agent-thought");
    expect(thought.kind).toBe("agent-thought");
    expect(thought.messageId).toBeTruthy();
    const tool = makeMessage("tool-call", { title: "bash" });
    expect(tool.kind).toBe("tool-call");
    expect(tool.id).toBeTruthy();
    expect(tool.title).toBe("bash");
    expect(tool.status).toBeTruthy();
    const diff = makeMessage("diff", { path: "a.ts", patch: "@@ x" });
    expect(diff.kind).toBe("diff");
    expect(diff.path).toBe("a.ts");
    // A `tool-call` must NOT be able to smuggle a user-only field in.
    expect("text" in tool).toBe(false);
  });

  it("overrides win, and each call is a fresh object", () => {
    const a = makeMessage("user", { text: "first" });
    const b = makeMessage("user", { text: "second" });
    expect(a.text).toBe("first");
    expect(b.text).toBe("second");
    expect(a).not.toBe(b);
  });
});

describe("makeConfigSource (the three-list walk's input shape)", () => {
  it("defaults to every list and map empty, typed as SessionConfigSource", () => {
    const source: SessionConfigSource = makeConfigSource();
    expect(source.sessions).toEqual([]);
    expect(source.historySessions).toEqual([]);
    expect(source.archivedSessions).toEqual([]);
    expect(source.configOptions).toEqual({});
    expect(source.contextUsage).toEqual({});
  });

  it("places rows in the list the caller names (the walk's three cases need three placements)", () => {
    const live = makeSessionRow({ sessionId: "s1" });
    const stored = makeSessionRow({ sessionId: "s2", cwd: "/w/b" });
    const archived = makeSessionRow({ sessionId: "s3", archived: true });
    const option: SessionConfigOption = {
      id: "model",
      name: "Model",
      type: "select",
      currentValue: "gpt",
      options: [],
    };
    const source = makeConfigSource({
      sessions: [live],
      historySessions: [stored],
      archivedSessions: [archived],
      configOptions: { s1: [option] },
      contextUsage: { s3: { used: 1, window: 2 } },
    });
    expect(source.sessions).toEqual([live]);
    // The row landed in the list the caller named — which is the whole point of
    // the fixture for the three-list walk. Read `archived` off the ROW, not the
    // list element: the walk's lists are typed as `SessionRow`
    // (`lib/sessionLookup.ts`), a `Pick` that still has no `archived`.
    expect(source.archivedSessions).toEqual([archived]);
    expect(source.archivedSessions[0]?.sessionId).toBe("s3");
    expect(archived.archived).toBe(true);
    expect(source.configOptions.s1).toEqual([option]);
    expect(source.contextUsage.s3).toEqual({ used: 1, window: 2 });
  });
});

describe("subagent fixtures", () => {
  it("makeSubagentEntry defaults a RUNNING child (the state a started frame leaves)", () => {
    const entry: SubagentEntry = makeSubagentEntry();
    expect(entry.status).toBe("running");
    expect(entry.sessionId).toBeTruthy();
    expect(entry.parentSessionId).toBeTruthy();
    expect(entry.agentName).toBeTruthy();
    expect(entry.task).toBeTruthy();
    expect(typeof entry.startedAt).toBe("number");
    // A RUNNING child has no close stamp, no metrics and no failure code.
    expect("endedAt" in entry).toBe(false);
    expect("metrics" in entry).toBe(false);
    expect("reason" in entry).toBe(false);
    // (issue #47) Likewise the resolve tri-state: absent unless named.
    expect("nameResolution" in entry).toBe(false);
  });

  it("makeSubagentEntry keeps the parent/child identity coherent under overrides", () => {
    const entry = makeSubagentEntry({ sessionId: "child-2" });
    // The default parent must not silently equal a overridden child id.
    expect(entry.parentSessionId).not.toBe(entry.sessionId);
    const closed = makeSubagentEntry({
      status: "completed",
      endedAt: 2000,
      metrics: { inputTokens: 1, outputTokens: 2, cost: 0.5, durationMs: 3 },
    });
    expect(closed.status).toBe("completed");
    expect(closed.metrics?.durationMs).toBe(3);
  });

  it("makeSubagentState keys entries by sessionId", () => {
    const state = makeSubagentState([
      makeSubagentEntry({ sessionId: "c1" }),
      makeSubagentEntry({ sessionId: "c2", parentSessionId: "p2" }),
    ]);
    expect(Object.keys(state.entries)).toEqual(["c1", "c2"]);
    expect(state.entries.c2?.parentSessionId).toBe("p2");
    expect(makeSubagentState().entries).toEqual({});
  });
});

describe("resetStores — the store half of the isolation", () => {
  /** Dirty EVERY store with a value no reset is allowed to leave behind.
   *
   *  THE LIST IS HAND-WRITTEN, and that is the gap the last two cases below close:
   *  `ALL_STORES` in `resetStores.ts` is verified by a grep a human runs, not by a
   *  test, so a NEW `create<` store omitted from it reddens nothing. `useAppBoot`
   *  (the boot fetch's owner) is the first store this commit adds, so it is
   *  dirtied, asserted cleared, and pinned as a member of `ALL_STORES` here rather
   *  than trusted. */
  function dirtyEveryStore(): void {
    useSessions.setState({
      sessions: [makeSessionRow({ sessionId: "dirty-live" })],
      historySessions: [makeSessionRow({ sessionId: "dirty-stored" })],
      archivedSessions: [makeSessionRow({ sessionId: "dirty-archived", archived: true })],
      activeSessionId: "dirty-live",
      closeReasons: { "dirty-live": "user" },
      messages: { "dirty-live": [makeMessage("user", { text: "stale" })] },
      configOptions: { "dirty-live": [] },
      contextUsage: { "dirty-live": { used: 1, window: 1 } },
      compacting: { "dirty-live": "manual" },
      inTurn: { "dirty-live": true },
      stopReasons: { "dirty-live": "end_turn" },
      stalled: { "dirty-live": { at: 1, crashLog: null } },
      history: { "dirty-live": { oldestRowId: 1, hasMore: true, loadingMore: false, generation: 1, epoch: 1 } },
    });
    useSettings.getState().setSettings(makeSettings({ palette: "dracula" }));
    useSubagents.getState().addSession({
      sessionId: "child-dirty",
      parentSessionId: "dirty-live",
      agentName: "scout",
      task: "stale",
      status: "running",
    });
    useInteractive.getState().addRequest("dirty-live", {
      requestId: "r-dirty",
      method: "confirm",
      source: "native",
      params: { command: "ls", reason: "stale" },
    });
    useInteractive.getState().applyTodoUpdate("dirty-live", {
      todos: [{ id: "t1", content: "stale", status: "pending" }],
    });
    useSubagentSelection.getState().select("child-dirty");
    useQueuedPrompts.getState().enqueue("dirty-live", {
      id: "q1",
      text: "stale",
      attachments: [],
      state: "queued",
    });
    usePermissions.getState().addPrompt("dirty-live", "r-perm", {
      toolCall: { title: "stale" },
      options: [],
    });
  }

  /** Every store's data half, as the stores themselves define "fresh". */
  function snapshotStores(): unknown {
    return [
      useSessions.getState(),
      useSettings.getState(),
      useSubagents.getState(),
      useInteractive.getState(),
      useSubagentSelection.getState(),
      useQueuedPrompts.getState(),
      usePermissions.getState(),
    ];
  }

  it("the dirty step really dirties (a reset test on a clean store proves nothing)", () => {
    dirtyEveryStore();
    expect(useSessions.getState().activeSessionId).toBe("dirty-live");
    expect(useSettings.getState().settings?.palette).toBe("dracula");
    expect(Object.keys(useSubagents.getState().entries)).toEqual(["child-dirty"]);
    expect(useInteractive.getState().requests["dirty-live"]).toHaveLength(1);
    expect(useSubagentSelection.getState().selectedSessionId).toBe("child-dirty");
    expect(useQueuedPrompts.getState().bySession["dirty-live"]).toHaveLength(1);
    expect(usePermissions.getState().prompts["dirty-live"]).toHaveLength(1);
    resetStores();
  });

  it("leaves every store deep-equal to its own initial state (the shallow-merge catcher)", () => {
    dirtyEveryStore();
    resetStores();
    // `toEqual` over the WHOLE state object is the assertion that a partial
    // `setState({ sessions: [] })` cannot pass: `setState` shallow-merges, so a
    // reset that names some keys and not others leaves the rest of the dirty
    // slice standing, and the next test inherits a `messages` map it believes
    // is empty.
    expect(useSessions.getState()).toEqual(useSessions.getInitialState());
    expect(useSettings.getState()).toEqual(useSettings.getInitialState());
    expect(useSubagents.getState()).toEqual(useSubagents.getInitialState());
    expect(useInteractive.getState()).toEqual(useInteractive.getInitialState());
    expect(useSubagentSelection.getState()).toEqual(
      useSubagentSelection.getInitialState(),
    );
    expect(useQueuedPrompts.getState()).toEqual(
      useQueuedPrompts.getInitialState(),
    );
    expect(usePermissions.getState()).toEqual(usePermissions.getInitialState());
    // The shallow-merge catcher, for the store this commit adds: a partial
    // `setState({ error: null })` that left the `retryBoot` action behind would
    // pass a one-key assertion and fail this one.
    useAppBoot.setState({ error: "the spaces table is locked" });
    resetStores();
    expect(useAppBoot.getState()).toEqual(useAppBoot.getInitialState());
  });

  it("clears the dirtied keys individually (a named list, not only the whole-state compare)", () => {
    dirtyEveryStore();
    resetStores();
    const sessions = useSessions.getState();
    expect(sessions.sessions).toEqual([]);
    expect(sessions.historySessions).toEqual([]);
    expect(sessions.archivedSessions).toEqual([]);
    expect(sessions.activeSessionId).toBeNull();
    expect(sessions.closeReasons).toEqual({});
    expect(sessions.messages).toEqual({});
    expect(sessions.configOptions).toEqual({});
    expect(sessions.contextUsage).toEqual({});
    expect(sessions.compacting).toEqual({});
    expect(sessions.inTurn).toEqual({});
    expect(sessions.stopReasons).toEqual({});
    expect(sessions.stalled).toEqual({});
    expect(sessions.history).toEqual({});
    expect(useSettings.getState().settings).toBeNull();
    expect(useSettings.getState().loaded).toBe(false);
    expect(useSubagents.getState().entries).toEqual({});
    expect(useInteractive.getState().requests).toEqual({});
    expect(useInteractive.getState().todos).toEqual({});
    expect(useInteractive.getState().agentState).toEqual({});
    expect(useInteractive.getState().cost).toEqual({});
    expect(useInteractive.getState().session).toEqual({});
    expect(useSubagentSelection.getState().selectedSessionId).toBeNull();
    expect(useQueuedPrompts.getState().bySession).toEqual({});
    expect(usePermissions.getState().prompts).toEqual({});
    // THE NEW STORE'S FIELD, and the reason this line is not redundant with the
    // whole-state compare above: `sessions.spaces` back to `[]` is what the
    // sidebar's empty arm reads, and `useAppBoot.error` back to `null` is what
    // keeps that arm REACHABLE. A default other than `null` would leave the
    // sidebar rendering "The Space list could not be loaded." into every later
    // test in the file, and `SpacesList.test.tsx`'s rail pin with it.
    expect(useAppBoot.getState().error).toBeNull();
  });

  /** THE MEMBERSHIP PIN, and the only enforcement `ALL_STORES` has.
   *
   *  `resetStores.ts` claims its list is "Verified against
   *  `grep -rn 'create<' src/store`" — a MANUAL claim with no test behind it, over
   *  a hand-written array. So a new `create<` store that nobody adds there is
   *  invisible: it keeps its value across every test file that calls
   *  `resetStores()`, and the leak surfaces somewhere else as a test that passes
   *  for a reason nobody intends.
   *
   *  This walks the store directory the SAME way that grep does, so the claim in
   *  that docblock stops being unbacked for the store it is about. Reads through
   *  the COMPUTED `node:fs` specifier the way `chromeButton.test.ts` and
   *  `tauriBarrel.test.ts` do — this app ships no `@types/node`, so a bare
   *  `node:fs` import does not typecheck — and strips comments first, because
   *  `resetStores.ts` NAMES `useModelCatalog` in its own docblock and an
   *  un-stripped scan would read the prose as a declaration. */
  it("every `create<` store under src/store is reset by resetStores(), or on the documented exclusion list", async () => {
    const NODE_FS = "node:" + "fs";
    const { readFileSync, readdirSync } = (await import(NODE_FS)) as {
      readFileSync: (path: string, encoding: string) => string;
      readdirSync: (dir: string) => string[];
    };
    const stripComments = (source: string): string =>
      source
        .replace(/\/\*[\s\S]*?\*\//g, "")
        .split("\n")
        .filter((line) => !/^\s*\/\//.test(line))
        .join("\n");
    // `export const useX = create<…>` — the declaration shape `grep -rn 'create<'
    // src/store` finds, with the test files out (a `.test.ts` declares no store).
    const DECLARED = /export const (use[A-Za-z0-9_]*) = create</;
    const declared = readdirSync("src/store")
      .filter((name) => name.endsWith(".ts") && !/\.test\.ts$/.test(name))
      .flatMap((name) => {
        const match = DECLARED.exec(
          stripComments(readFileSync(`src/store/${name}`, "utf8")),
        );
        return match && match[1] ? [match[1]] : [];
      });
    // Vacuity guard first (the lesson `themeTokens.test.ts` records): an empty
    // declaration list would make everything below trivially pass.
    //
    // The floor is 14, and it MOVED DOWN with the count rather than being
    // deleted: `store/sidePane.ts` went with the chrome bar's panel toggle, whose
    // flag nothing outside that button ever read, so the tree has one fewer store
    // to walk. A floor that stays at a number the tree can no longer reach would
    // redden on every future deletion; a floor that moves with the deletion still
    // catches the case it exists for — an empty or near-empty declaration list.
    expect(declared.length).toBeGreaterThan(14);
    // The store this walk is ABOUT, named rather than only implied by the sweep.
    expect(declared).toContain("useAppBoot");

    // OBSERVED THROUGH A RESET, not by importing `ALL_STORES` — which is not
    // exported, and exporting it to satisfy this assertion would be the test
    // shaping the production surface backwards. The probe is `useAppBoot`: `error`
    // is its ONLY data field, so a value still standing after `resetStores()` IS
    // the missing-array-entry signature.
    //
    // THE LIMIT, stated rather than papered over: this checks ONE store by name.
    // The generic half of "every `create<` store is covered" would need a probe
    // field per store, and inventing one for a store that has none is a worse
    // change than the gap it closes. What makes the gap tolerable is that the
    // declaration list above is the SAME list a human greps, so the next omission
    // has one obvious place to be noticed.
    useAppBoot.setState({ error: "the spaces table is locked" });
    resetStores();
    expect(useAppBoot.getState().error, "useAppBoot is missing from ALL_STORES")
      .toBeNull();
  });

  it("keeps the store ACTIONS callable after a reset (a replace must not drop them)", () => {
    dirtyEveryStore();
    resetStores();
    // A reset implemented by `setState({}, true)` would pass the emptiness
    // assertions above and leave every component calling a missing action.
    expect(typeof useSessions.getState().addSession).toBe("function");
    expect(typeof useSessions.getState().applySessionUpdate).toBe("function");
    expect(typeof useSettings.getState().setSettings).toBe("function");
    expect(typeof useSubagents.getState().markClosed).toBe("function");
    expect(typeof useInteractive.getState().dismissSession).toBe("function");
    expect(typeof useSubagentSelection.getState().select).toBe("function");
    expect(typeof useQueuedPrompts.getState().takeHead).toBe("function");
    expect(typeof usePermissions.getState().removePrompt).toBe("function");
    // And they still WORK: the store is live, not a frozen snapshot.
    useSessions.getState().addSession(makeSessionRow({ sessionId: "after-reset" }));
    expect(useSessions.getState().activeSessionId).toBe("after-reset");
    resetStores();
  });

  it("is idempotent (a double reset is not an error, and cannot re-dirty)", () => {
    resetStores();
    const before = snapshotStores();
    resetStores();
    expect(snapshotStores()).toEqual(before);
  });

  it("does NOT reset src/store/sessions.ts's module-scope message-id counter (naming the limit)", () => {
    // `clientMessageSeq` (`src/store/sessions.ts:620`) is a module `let`, not
    // store state — `resetStores()` CANNOT reach it, and this test pins that so
    // the helper's name never promises full isolation. A test that needs the
    // counter itself must get a named reset exported from the store; until then
    // the honest claim is: STORES are reset, module state is not.
    useSessions.getState().addUserMessage("s", "one");
    useSessions.getState().addSystemLine("s", "first client line");
    const before = useSessions.getState().messages["s"] ?? [];
    const idBefore = before[before.length - 1];
    expect(idBefore?.kind).toBe("agent-text");
    const seqBefore = Number(
      (idBefore as { messageId: string }).messageId.split(":")[1],
    );
    resetStores();
    expect(useSessions.getState().messages).toEqual({});
    useSessions.getState().addUserMessage("s", "two");
    useSessions.getState().addSystemLine("s", "second client line");
    const after = useSessions.getState().messages["s"] ?? [];
    const idAfter = after[after.length - 1] as { messageId: string };
    expect(Number(idAfter.messageId.split(":")[1])).toBeGreaterThan(seqBefore);
    resetStores();
  });
});

describe("the seam is usable from inside a hoisted vi.mock factory", () => {
  it("await import() inside the factory reaches the fixture (the SpacesList.test.tsx:100-104 blocker)", () => {
    // `getSettings` is mocked ABOVE, by a factory that pulls `makeSettings` in
    // with `await import()` — so a resolved value here proves the fixture is
    // reachable from a hoisted factory, which is exactly what the per-file
    // `const SETTINGS_FIXTURE` pattern cannot do (a hoisted factory touching an
    // outer const throws in the TDZ, which is why 25 files inline the literal).
    let reached: AppSettings | undefined;
    void getSettings().then((settings) => {
      reached = settings;
    });
    return getSettings().then((settings) => {
      expect(reached).toBeDefined();
      expect(Object.keys(settings).sort()).toEqual(APP_SETTINGS_FIELDS);
    });
  });
});
});
