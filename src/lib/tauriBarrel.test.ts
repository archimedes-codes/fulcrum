import { describe, expect, it } from "vitest";
import { createSourceSweep } from "./sourceSweep";

/**
 * THE `lib/tauri` BARREL GUARD (finding 12a, Task D1) — a source scanner, not a
 * linter, in the shape this repo already runs (`classNameConvention.test.ts`,
 * `themeTokens.test.ts`, `chromeButton.test.ts`).
 *
 * ---------------------------------------------------------------------------
 * WHY THIS FILE IS THE ACCEPTANCE CRITERION, NOT A FORMALITY
 * ---------------------------------------------------------------------------
 *
 * `src/lib/tauri.ts` was split by domain into `src/lib/tauri/*.ts`. It survives
 * as a RE-EXPORT BARREL for one reason: **many test files `vi.mock`
 * `@/lib/tauri` BY MODULE PATH** (most spreading `vi.importActual` — both counts
 * are pinned by the assertion below rather than carried by hand; the header used
 * to also state how many mockers there were and how many named `vi.fn()`
 * overrides sit inside those factories, and both had gone stale, so it no longer
 * does). A `vi.mock` on a module path intercepts only the calls
 * that travel THROUGH that path. So the moment any consumer imports a
 * moved function from `lib/tauri/sessions.ts` directly, every test that mocked
 * it through `@/lib/tauri` **silently stops intercepting — and still passes,
 * against real IPC.** That is the worst possible failure mode of this refactor:
 * green, and lying.
 *
 * A reviewer cannot catch that by reading a diff, and the test suite cannot
 * catch it by running. Only a scanner over the import graph can, and only one
 * that ALSO covers the test files (a test that imports a domain module bypasses
 * its own mock — the exact bug, from the other side). So unlike
 * `classNameConvention.test.ts`, which deliberately excludes tests, THIS scanner
 * includes them.
 *
 * ---------------------------------------------------------------------------
 * THE RULE
 * ---------------------------------------------------------------------------
 *
 * The only files allowed to import from inside `src/lib/tauri/` are:
 *   - the barrel itself (`src/lib/tauri.ts`), and
 *   - the domain modules inside `src/lib/tauri/`.
 *
 * Everything else in `src/` — component, hook, store, or test — imports
 * `@/lib/tauri` (or a relative path that resolves to it). The barrel is not an
 * organizational nicety; it is the mock seam the suite rests on.
 */

// Node's `fs` through a COMPUTED specifier — this app ships no `@types/node`, so
// a bare `import "node:fs"` does not typecheck. The idiom `cssSource.ts`,
// `themeTokens.test.ts` and `classNameConvention.test.ts` use.
const NODE_FS = "node:" + "fs";
const { readdirSync, existsSync } = (await import(NODE_FS)) as {
  readdirSync: (
    path: string,
    options: { recursive: true; encoding: string },
  ) => string[];
  existsSync: (path: string) => boolean;
};
// Reads go through the SWEEP READER, not `readFileSync`: this file lists `src/`
// and then opens every path in a later loop, and vitest runs test files
// concurrently, so a path can be deleted between the two. See `sourceSweep.ts`
// for why skipping a vanished path is the true answer and what stays loud.
const sweep = createSourceSweep();

/** The module, for the non-vacuity probe below — it CREATES and DELETES a scratch
 *  file so the skip branch can be driven on purpose instead of waited for.
 *  Reached through the same COMPUTED specifier (no `@types/node` in this app). */
const NODE_FS_MODULE = (await import(NODE_FS)) as unknown as {
  writeFileSync: (path: string, data: string) => void;
  rmSync: (path: string, options?: { force?: boolean; recursive?: boolean }) => void;
  mkdirSync: (path: string, options?: { recursive?: boolean }) => void;
};

const BARREL = "src/lib/tauri.ts";
const DIR = "src/lib/tauri";

/** Normalise a `readdirSync` result to the `/`-spelled repo-relative paths every
 *  path this file compares is written in. On Windows `readdirSync` returns
 *  BACKSLASH paths, so the bare `src/${p}` mapping produced
 *  `src\lib\tauri.ts` and the vacuity guard's `toContain(BARREL)` reddened on a
 *  tree nothing had changed; `resolve()` also splits importers on `/`, so a
 *  backslash importer resolved to the wrong module and would have made the
 *  bypass guard itself blind. POSIX never emits `\` in a path, so this is a
 *  no-op there. CI caught it; every local run is POSIX. */
const relPath = (dir: string, p: string): string => `${dir}/${p.replace(/\\/g, "/")}`;

/** EVERY `.ts`/`.tsx` under `src/` — tests INCLUDED, see the header. */
const SOURCES = readdirSync("src", { recursive: true, encoding: "utf8" })
  .filter((p) => /\.tsx?$/.test(p))
  .map((p) => relPath("src", p))
  .sort();

/** Strip comments before scanning: a doc-comment that MENTIONS
 *  `lib/tauri/sessions` is prose, not an import — the
 *  `themeTokens.test.ts:697` lesson. */
const stripJsComments = (source: string): string =>
  source
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .split("\n")
    .filter((line) => !/^\s*\/\//.test(line))
    .join("\n");

/** Any module specifier: `from "…"`, `import("…")`, `import type … from "…"`. */
const SPECIFIER =
  /(?:\bfrom|\bimport)\s*\(?\s*(["'])((?:[^"'\\]|\\.)+)\1/g;

/** Resolve a specifier the way the bundler's `@` alias + Node resolution do.
 *  Returns the repo-relative path it points at, or `null` for a bare package. */
const resolve = (importer: string, spec: string): string | null => {
  let base: string;
  if (spec.startsWith("@/")) base = `src/${spec.slice(2)}`;
  else if (spec.startsWith("./") || spec.startsWith("../")) {
    const parts = importer.split("/").slice(0, -1);
    for (const seg of spec.split("/")) {
      if (seg === ".") continue;
      else if (seg === "..") parts.pop();
      else parts.push(seg);
    }
    base = parts.join("/");
  } else return null;
  // Extension candidates BEFORE the bare path, and before a directory: that is
  // Vite/`bundler` resolution order, and it matters here — once the split
  // lands, BOTH `src/lib/tauri.ts` and the directory `src/lib/tauri/` exist, and
  // resolving `./tauri` to the directory would hide every real edge.
  for (const cand of [`${base}.ts`, `${base}.tsx`, `${base}/index.ts`, base]) {
    if (existsSync(cand)) return cand;
  }
  return `${base} (unresolved)`;
};

/** Every edge that reaches INTO `src/lib/tauri/` from outside the allowed set.
 *  A path that vanished between the `SOURCES` listing and this read is skipped
 *  and recorded (see `sourceSweep.ts`); it is not an offender, it is gone.
 *
 *  `files` is a parameter rather than a read of `SOURCES` inside the loop, so the
 *  non-vacuity test below can drive THIS predicate — the one the guard runs, not
 *  a copy of it — over a listing it controls. Defaulting to `SOURCES` keeps every
 *  real call site unchanged. */
const directDomainImports = (files: readonly string[] = SOURCES): string[] => {
  const offenders: string[] = [];
  for (const file of files) {
    if (file === BARREL || file.startsWith(`${DIR}/`)) continue;
    const text = sweep.listed(file);
    if (text === null) continue;
    const src = stripJsComments(text);
    for (const match of src.matchAll(SPECIFIER)) {
      const resolved = resolve(file, match[2]!);
      if (resolved && resolved.startsWith(`${DIR}/`)) {
        const line = src.slice(0, match.index ?? 0).split("\n").length;
        offenders.push(`${file}:${line} → ${resolved}`);
      }
    }
  }
  return offenders.sort();
};

/** How a name-scan helper reads: `sweep.named` for a path a literal names,
 *  `sweep.listed` for one that came out of `domainModules()`. */
type SweepRead = (file: string) => string | null;

/** The names a file declares as exports (the scanner's view of a module's API).
 *  Returns `[]` for a listed file that vanished — see `sourceSweep.ts`. */
const exportedNames = (file: string, read: SweepRead = (f) => sweep.named(f)): string[] => {
  const text = read(file);
  if (text === null) return [];
  return text
    .split("\n")
    .flatMap((line) => {
      const m = line.match(
        /^export (?:declare )?(?:async function|function|interface|type|const|let|class) ([A-Za-z0-9_]+)/,
      );
      return m ? [m[1]!] : [];
    });
};

/** The names a file RE-EXPORTS: `export { a, b as c } from "…"` and
 *  `export type { a } from "…"` and `export * from "…"`. */
const reexportedNames = (
  file: string,
  read: SweepRead = (f) => sweep.named(f),
): string[] => {
  const text = read(file);
  if (text === null) return [];
  const src = stripJsComments(text);
  const names: string[] = [];
  for (const m of src.matchAll(
    /\bexport\s+(?:type\s+)?\{([^}]*)\}\s*from/g,
  )) {
    for (const part of m[1]!.split(",")) {
      const token = part.trim();
      if (!token) continue;
      const as = token.split(/\s+as\s+/);
      names.push((as[1] ?? as[0]!).trim());
    }
  }
  return names.sort();
};

/** The domain modules that exist right now (tests excluded — they declare
 *  nothing the barrel forwards). */
const domainModules = (): string[] =>
  existsSync(DIR)
    ? readdirSync(DIR, { recursive: true, encoding: "utf8" })
        .filter((p) => /\.tsx?$/.test(p) && !/\.test\.tsx?$/.test(p))
        .map((p) => relPath(DIR, p))
        .sort()
    : [];

/** --------------------------------------------------------------------------
 * THE PINNED PUBLIC API.
 *
 * The list below is the export set of `src/lib/tauri.ts` — a LITERAL on
 * purpose, for the same reason `tauri.test.ts` pins command names as literals
 * and `ipc/events.test.ts` refuses to read `IPC_EVENTS` back: recomputing the
 * expectation from the file under test makes the guard green on any change. A
 * name may only enter or leave this list on purpose, in a commit that says so.
 *
 * It measures 178 names, re-measured at the mark-done node signal (the advance
 * advice: `AdvanceAdvice`, TYPE-ONLY, plus its `workflowAdvanceAdvice` wrapper, so
 * `TAURI_RUNTIME_API` — which measures 87 on the same tree — gains the wrapper and
 * not the type). An earlier version of this
 * sentence said "133 names as of issue #126/#127/#132" and an earlier one before
 * that said "107 names: 58 types + 49 functions"; both were prose no assertion
 * reads and both went stale. THE ARRAY IS THE EXPECTATION. The two figures above
 * are stamped once, at this commit, for the reader who wants to know how big the
 * surface is without running the file — they are not maintained, and the next
 * commit that moves either list should re-measure rather than increment.
 * -------------------------------------------------------------------------- */
const TAURI_PUBLIC_API = [
  "AccessDirection",
  "AccessPolicy",
  "AccessRule",
  "AccountSyncStatus",
  "AcpSessionUpdate",
  "AcpToolCallStatus",
  "AdvanceAdvice",
  "AdvanceVerdict",
  "AgentDefinitionDto",
  "AgentDefinitionReportDto",
  "AgentFrontmatterNote",
  "AgentNameResolution",
  "AgentOverride",
  "AgentOverrideFields",
  "AgentOverrideSources",
  "AgentOverrides",
  "AgentPermissionAction",
  "AgentPermissionBlock",
  "AgentPermissionRule",
  "AgentPermissionRules",
  "AgentToolKey",
  "AgentUnsupportedReason",
  "AppSettings",
  "Artifact",
  "ArtifactMeta",
  "AskQuestionDto",
  "AskResponsePayload",
  "AttentionAlertClickedPayload",
  "AttentionAlertSoundPayload",
  "AuthHeaderResult",
  "AuthKind",
  "AutoGuards",
  "ChainStop",
  "ChatFilePolicy",
  "ChatSessionRecord",
  "ChatSettings",
  "ClassificationRule",
  "ClassificationRuleInput",
  "CloseReasonStr",
  "CompactionReason",
  "CompletionDirDto",
  "CompletionEntryDto",
  "ComposeAssistAction",
  "ComposeAssistEvent",
  "ComposeAssistRequest",
  "ComposeTone",
  "ContentBlock",
  "DownloadedAttachment",
  "DraftAttachment",
  "DraftInput",
  "EmailAddress",
  "ExternalHarnessConfig",
  "ExternalHarnessUsageDto",
  "ExternalUsageBucketDto",
  "ExternalUsageGroupDto",
  "FilePolicy",
  "FontSettings",
  "GeneratedSmartView",
  "GitDiffStat",
  "GitSummary",
  "HistoryPage",
  "InteractiveEventPayload",
  "InteractiveRequestClosePayload",
  "InteractiveRequestPayload",
  "InteractiveResponseDto",
  "KnownProvider",
  "LinuxSettings",
  "ListingDto",
  "MailAccount",
  "MailAccountStatusPayload",
  "MailAttachment",
  "MailDraftReadyPayload",
  "MailIdentity",
  "MailMarkReadMode",
  "MailMessage",
  "MailMutation",
  "MailNewMailPayload",
  "MailNotificationAction",
  "MailOutboxUpdatedPayload",
  "MailPreviewAction",
  "MailSearchSort",
  "MailSessionRecord",
  "MailSettings",
  "MailSignature",
  "MailSnoozeEntry",
  "MailSpaceLink",
  "MailSpaceLinkSource",
  "MailSpaceLinkState",
  "MailSwipeAction",
  "MailSyncUpdatedPayload",
  "MailThreadDetail",
  "MailThreadMessageOrder",
  "MailThreadSummary",
  "Mailbox",
  "McpServerEntry",
  "MessageRow",
  "ModelDto",
  "MoveTaskOutcome",
  "OpenSpaceSessionResult",
  "OutboxEntry",
  "OutboxStatus",
  "OverrideSource",
  "PermissionOption",
  "PermissionOutcome",
  "PermissionRequest",
  "PermissionRequestPayload",
  "PhishingCheckResult",
  "ProviderAuthMode",
  "ProviderBudgetDto",
  "ProviderBudgetRowDto",
  "ProviderConfig",
  "ProviderKind",
  "ProviderLoginStep",
  "ProviderOidcConfig",
  "QuickDraftResult",
  "RuleSuggestion",
  "SavedDraft",
  "SearchProviderKeyDto",
  "SessionClosedPayload",
  "SessionConfigOption",
  "SessionConfigSelectGroup",
  "SessionConfigSelectOption",
  "SessionInfo",
  "SessionRecency",
  "SessionTitledPayload",
  "SessionUpdatePayload",
  "ShadowedAgent",
  "ShadowedSkill",
  "SkillInfo",
  "SkillRemoteDto",
  "SmartCategory",
  "SmartView",
  "SmartViewInput",
  "SmartViewQueryPreview",
  "SmartViewThreadItem",
  "SmartViewWithCount",
  "SpaceCheck",
  "SpaceMailRule",
  "SpaceRow",
  "StageDto",
  "StageWithTasks",
  "StalledPayload",
  "StopReason",
  "SubagentClosedPayload",
  "SubagentFailureReason",
  "SubagentMetrics",
  "SubagentSessionStartedPayload",
  "TaskAssistantSessionRecord",
  "TaskBadge",
  "TaskCardView",
  "TaskMentionEntry",
  "TaskNumberRow",
  "TaskRow",
  "TaskSessionRow",
  "TeamDto",
  "TestAiWritingResult",
  "ThreadReminderInfo",
  "ThreadSummaryResult",
  "ToolCallContent",
  "TranslationResult",
  "WebSettings",
  "WindowFrameState",
  "WireApi",
  "WorkflowRunRow",
  "attentionArm",
  "attentionDisarm",
  "authMcpServer",
  "cancelSession",
  "closeSession",
  "compactSession",
  "deleteSession",
  "externalOpen",
  "getExternalHarnessUsage",
  "getGitSummary",
  "getProviderBudget",
  "getSearchProviderKeys",
  "getSettings",
  "getWindowState",
  "installSkillRemote",
  "listAgentDefinitionReports",
  "listAgentDefinitionsForSpace",
  "listCompletionEntries",
  "listKnownProviders",
  "listModels",
  "listSessions",
  "listSkillRemotes",
  "listSkills",
  "listSpaceListing",
  "listTools",
  "listenAttentionAlertClicked",
  "listenAttentionAlertSound",
  "listenInteractiveEvent",
  "listenInteractiveRequest",
  "listenInteractiveRequestClose",
  "listenMailAccountStatus",
  "listenMailDraftReady",
  "listenMailOutboxUpdated",
  "listenMailNewMail",
  "listenMailSyncUpdated",
  "listenPermissionRequest",
  "listenSessionClosed",
  "listenSessionStalled",
  "listenSessionTitled",
  "listenSessionUpdate",
  "listenSubagentClosed",
  "listenSubagentSessionStarted",
  "listenWindowState",
  "loadHistory",
  "mailCancelComposeAssist",
  "mailCancelSend",
  "mailCheckPhishing",
  "mailComposeAssist",
  "mailConnectApiToken",
  "mailConnectFastmailOauth",
  "mailDeleteClassificationRule",
  "mailDeleteDraft",
  "mailDeleteSmartView",
  "mailDisconnectAccount",
  "mailDismissThreadReminder",
  "mailDownloadAttachment",
  "mailGenerateSmartView",
  "mailGetDraft",
  "mailGetSettings",
  "mailGetThread",
  "mailListAccounts",
  "mailListClassificationRules",
  "mailListIdentities",
  "mailListMailboxes",
  "mailListOutbox",
  "mailListSessions",
  "mailListSmartViewThreads",
  "mailListSmartViews",
  "mailListSnoozes",
  "mailListThreads",
  "mailMutateMessages",
  "mailPreviewSmartViewQuery",
  "mailQueueSend",
  "mailQuickDraftReply",
  "mailReapplyClassificationRules",
  "mailReclassifyThread",
  "mailResumeSession",
  "mailSaveClassificationRule",
  "mailSaveDraft",
  "mailSaveSettings",
  "mailSaveSmartView",
  "mailSearch",
  "mailSnoozeThread",
  "mailStartSession",
  "mailSuggestClassificationRules",
  "mailSummarizeThread",
  "mailSyncNow",
  "mailTestAiWriting",
  "mailTranslateMessage",
  "mailUnsnoozeThread",
  "mailUploadAttachment",
  "playAlertSound",
  "providerLoginOauth",
  "providerLoginOidc",
  "providerLoginPasteToken",
  "providerLoginSsoChooseTeam",
  "providerLoginSsoPoll",
  "raiseAttentionWindow",
  "readClipboardImage",
  "readFileBytes",
  "removeSkillRemote",
  "reorderSessions",
  "respondInteractiveRequest",
  "respondPermission",
  "resumeSession",
  "rewindSession",
  "saveSettings",
  "scratchpadClearSession",
  "scratchpadEnsureSession",
  "scratchpadPromoteSession",
  "sendPrompt",
  "sessionRecency",
  "setSearchProviderKey",
  "setSessionArchived",
  "setSessionConfigOption",
  "shellSandboxAvailable",
  "startSession",
  "testMcpServer",
  "testSearchProvider",
  "updateSkillRemote",
]

/** The RUNTIME values of the surface above (the rest are type-only and vanish
 *  at runtime — `Object.keys` of the real module equals this list). NO COUNT IS
 *  STATED HERE, on purpose, per this file's own header: the two numbers this
 *  comment carried ("pinned 49", then "58 as of issue #126/#127/#132") were both
 *  prose no assertion read, and the second was already wrong at the commit that
 *  wrote it — the array measures 66 today (A4's `startTaskSession` is the 66th).
 *  The array IS the expectation. */
const TAURI_RUNTIME_API = [
  "attentionArm",
  "attentionDisarm",
  "authMcpServer",
  "cancelSession",
  "closeSession",
  "compactSession",
  "deleteSession",
  "externalOpen",
  "getExternalHarnessUsage",
  "getGitSummary",
  "getProviderBudget",
  "getSearchProviderKeys",
  "getSettings",
  "getWindowState",
  "installSkillRemote",
  "listAgentDefinitionReports",
  "listAgentDefinitionsForSpace",
  "listCompletionEntries",
  "listKnownProviders",
  "listModels",
  "listSessions",
  "listSkillRemotes",
  "listSkills",
  "listSpaceListing",
  "listTools",
  "listenAttentionAlertClicked",
  "listenAttentionAlertSound",
  "listenInteractiveEvent",
  "listenInteractiveRequest",
  "listenInteractiveRequestClose",
  "listenMailAccountStatus",
  "listenMailDraftReady",
  "listenMailOutboxUpdated",
  "listenMailNewMail",
  "listenMailSyncUpdated",
  "listenPermissionRequest",
  "listenSessionClosed",
  "listenSessionStalled",
  "listenSessionTitled",
  "listenSessionUpdate",
  "listenSubagentClosed",
  "listenSubagentSessionStarted",
  "listenWindowState",
  "loadHistory",
  "mailCancelComposeAssist",
  "mailCancelSend",
  "mailCheckPhishing",
  "mailComposeAssist",
  "mailConnectApiToken",
  "mailConnectFastmailOauth",
  "mailDeleteClassificationRule",
  "mailDeleteDraft",
  "mailDeleteSmartView",
  "mailDisconnectAccount",
  "mailDismissThreadReminder",
  "mailDownloadAttachment",
  "mailGenerateSmartView",
  "mailGetDraft",
  "mailGetSettings",
  "mailGetThread",
  "mailListAccounts",
  "mailListClassificationRules",
  "mailListIdentities",
  "mailListMailboxes",
  "mailListOutbox",
  "mailListSessions",
  "mailListSmartViewThreads",
  "mailListSmartViews",
  "mailListSnoozes",
  "mailListThreads",
  "mailMutateMessages",
  "mailPreviewSmartViewQuery",
  "mailQueueSend",
  "mailQuickDraftReply",
  "mailReapplyClassificationRules",
  "mailReclassifyThread",
  "mailResumeSession",
  "mailSaveClassificationRule",
  "mailSaveDraft",
  "mailSaveSettings",
  "mailSaveSmartView",
  "mailSearch",
  "mailSnoozeThread",
  "mailStartSession",
  "mailSuggestClassificationRules",
  "mailSummarizeThread",
  "mailSyncNow",
  "mailTestAiWriting",
  "mailTranslateMessage",
  "mailUnsnoozeThread",
  "mailUploadAttachment",
  "playAlertSound",
  "providerLoginOauth",
  "providerLoginOidc",
  "providerLoginPasteToken",
  "providerLoginSsoChooseTeam",
  "providerLoginSsoPoll",
  "raiseAttentionWindow",
  "readClipboardImage",
  "readFileBytes",
  "removeSkillRemote",
  "reorderSessions",
  "respondInteractiveRequest",
  "respondPermission",
  "resumeSession",
  "rewindSession",
  "saveSettings",
  "scratchpadClearSession",
  "scratchpadEnsureSession",
  "scratchpadPromoteSession",
  "sendPrompt",
  "sessionRecency",
  "setSearchProviderKey",
  "setSessionArchived",
  "setSessionConfigOption",
  "shellSandboxAvailable",
  "startSession",
  "testMcpServer",
  "testSearchProvider",
  "updateSkillRemote",
]

describe("the scanner actually reads the tree", () => {
  it("walks every source file including tests, and can resolve an import", () => {
    // Vacuity guard: a broken walk would leave every rule below green for the
    // wrong reason — the failure `themeTokens.test.ts` records being bitten by.
    expect(SOURCES.length).toBeGreaterThan(120);
    expect(SOURCES).toContain(BARREL);
    expect(SOURCES.some((f) => f.endsWith(".test.tsx"))).toBe(true);
    // Resolution is exercised on a REAL edge, not a synthetic one.
    expect(resolve("src/components/OpenAnchor.tsx", "../lib/tauri")).toBe(
      BARREL,
    );
    expect(resolve("src/components/OpenAnchor.tsx", "@tauri-apps/api/core")).toBe(
      null,
    );
    // And the alias form used across `src/components/settings/`.
    expect(resolve("src/components/settings/WebSearchSection.tsx", "@/lib/tauri")).toBe(
      BARREL,
    );
  });

  it("the scanner sees the mock seam it exists to protect", () => {
    // If this ever reads 0, the `vi.mock("@/lib/tauri")` factories were rewritten
    // and this whole file's premise is gone — a decision to record, not a silent
    // one. Comment-stripped, because THIS file names the idiom in prose and would
    // otherwise count itself: the first version of this assertion did exactly that
    // and reported 35 where the tree then had 33.
    const mockers = SOURCES.filter(
      (f) =>
        /\.test\.tsx?$/.test(f) &&
        /^\s*vi\.mock\(\s*["'][^"']*lib\/tauri["']/m.test(
          stripJsComments(sweep.listed(f) ?? ""),
        ),
    );
    // SET SIZE, pinned: 51 files mock the barrel by path (50 of them spreading
    // `vi.importActual`). The number may only move when a test file is added or
    // removed, in a commit that says so. The mail-only cut moved it 107 -> 51,
    // and the reason is the one this comment has been recording all along: every
    // deleted test file was a mocker, and ~56 of them belonged to the Spaces/Chat
    // surfaces (`SpacesList*`, `TasksBoard*`, `TaskCard*`, `WorkflowsCanvas*`,
    // `ChatStream*`, `store/{chat,tasks,workflows,taskAssistant,scratchpad,
    // boardWriteSignal,mailLinks}.test.ts`, `hooks/useDragCard.test.tsx`, …).
    // The number is a COUNT of what the tree holds, never a target — the earlier
    // prose here listed each move and went stale at least once, which is why the
    // assertions read `SOURCES`/`mockers` and not a comment.
    //
    // THE HISTORY, kept because the shape of each move is the useful part: this
    // one moved 34 -> 35 when D2 wired `useAgentOverridesWrites` into `SpacesList`
    // and landed its test file, which mocks the barrel the documented way, and
    // 35 -> 36 when #85 added `store/modelCatalog.test.ts` (the catalog store the
    // subagent card's context % reads), and 36 -> 37 when the Permissions section
    // landed `components/settings/PermissionsSection.test.tsx`, which mocks the
    // barrel the documented way, and 37 -> 38 when task14b landed
    // `components/settings/McpSection.test.tsx` (the MCP badge's contract + the
    // parked needs-auth red), which mocks the barrel the documented way, and
    // 38 -> 39 when the chatstream decomposition moved `ChatStream`'s attachment
    // tests into `src/hooks/useChatAttachments.test.tsx`, which mocks the barrel
    // the documented way, and 39 -> 41 when the chatstream decomposition moved
    // the dispatch/queue/flush tests into `src/hooks/useChatPromptDispatch.test.tsx`
    // and `src/hooks/usePromptQueueFlusher.test.tsx`, which mock the barrel the
    // documented way, and 41 -> 43 when task06 (issue #135 §5) split the residual
    // `ChatStream.test.tsx` into `src/components/ChatStreamDirectoryCompletion.test.tsx`
    // and `src/components/ChatStreamChildGates.test.tsx`, which mock the barrel
    // the documented way, and 43 -> 44 when issue #126/#127/#132 landed
    // `components/settings/ProviderAuthSection.test.tsx` (the provider sign-in /
    // device-flow / paste-token surface), which mocks the barrel the documented
    // way, and 44 -> 45 when #143 added `hooks/useSessionTitleRecovery.test.ts`
    // (the focus-driven title re-read), which mocks the barrel the documented
    // way — it needs `listSessions` mocked, and this file's own rule is that a
    // mocker must spread, so an unlisted export still resolves — and 45 -> 46
    // when FE3 split `ChatStream.test.tsx`'s mention / file-completion picker
    // cluster into `src/components/ChatStreamMentionPicker.test.tsx`, which
    // mocks the barrel the documented way. The residual `ChatStream.test.tsx`
    // keeps its own barrel mock, so this is ONE new mocker and not two: the
    // other half of that split dissolved the residual `describe("ChatStream")`
    // into subject-named sibling describes inside the same file, and a
    // `describe` is not a module — dissolving a block costs no mocks at all.
    // The same arithmetic holds for 46 -> 47 when FE4 split `SpacesList.test.tsx`'s
    // Agents-modal cluster into `src/components/SpacesList.agents.test.tsx`, which
    // mocks the barrel the documented way (the Agents modal's own three catalog
    // sources plus the `saveSettings` write path, and the `getSettings` re-read its
    // read-modify-write pins); `SpacesList.test.tsx` keeps its mock for the 74 tests
    // that stayed (93 before the split, 19 moved out, none lost), so again ONE new
    // mocker and not two — and the dissolve half (the 2 Skills-button tests into a
    // sibling `describe` in the file that already mocks) costs nothing, exactly as
    // above: those 2 are inside the 74, because a `describe` that moves within its
    // own file changes no mock at all.

    //
    // And 47 -> 48 when FE2 moved
    // `src/lib/sessionLifecycle.ts` to `src/store/sessionLifecycle.ts`. That move
    // adds NO file — but the module had to re-spell its own mock from
    // `vi.mock("./tauri")` to `vi.mock("../lib/tauri")`, and it is the PATH this
    // assertion counts, so the file crossed from "not a barrel mocker by path" to
    // "one". This is the pin working, not drifting: from `store/` there is no
    // spelling of the barrel that does not name `lib/tauri`, and a barrel mocker
    // is exactly what the seam needs. It is NOT a new mock — the same factory,
    // the same `importActual` spread, one directory deeper.
    //
    // And 48 -> 50 when the task board's frontend surface (A3) landed
    // `src/store/tasks.test.ts` (the per-Space board store, driving
    // `getBoard`/`moveTask`/`reorderTasks`/`createTask`/`linkSession` — the
    // camelCase WRAPPER names, because the store imports the wrappers and mocking
    // the snake_case Rust command names would leave the real wrapper live and
    // rejecting in jsdom) and `src/components/TasksBoard.test.tsx` (the board
    // surface, which reaches the same wrappers THROUGH that store on mount). TWO new
    // mockers, not one: the store and the component each need the seam, and neither
    // can borrow the other's mock across a module boundary. The board's other two
    // test files are NOT mockers and do not move this count — `TaskCard.test.tsx`
    // renders a card from a `TaskRow` prop and `useDragCard.test.tsx` drives a hook
    // from a `stages` prop, so neither touches IPC at all, which is the shape the
    // seam prefers.
    // And 50 -> 52 when the New Task modal (A5) landed two test files, both of
    // which drive the barrel through the documented seam:
    // `components/NewTaskDialog.test.tsx` (the create-Task-then-Session send
    // path: `createTask` / `startTaskSession` / `sendPrompt` /
    // `setSessionConfigOption`, plus the composer's four catalog fetches) and
    // `components/SessionConfigBlock.test.tsx` (the new `sessionId` prop's write
    // path — `setSessionConfigOption`, which MUST be a mock or the isolation test
    // would be pinning a jsdom `invoke` rejection instead of WHICH SESSION ID was
    // written). Neither is a re-spelling of an existing mock: `SessionConfigBlock`
    // had NO test file before A5 (its behaviour was pinned from the outside,
    // through `SidePane.test.tsx`), and a prop no call site passes cannot be
    // pinned from a call-site test.
    //
    // THIS IS THE CENSUS MOVING FOR THE ONE REASON THE PIN ALLOWS — a test file
    // added, in a commit that says so. The barrel's OWN surface was NOT touched:
    // the two API pins below (`TAURI_PUBLIC_API`, `TAURI_RUNTIME_API`) are
    // untouched and green, because A5 adds no IPC wrapper — `startTaskSession`
    // and the four board commands shipped in A1/A4.
    // And 52 -> 54 when Task interaction (PR #178) landed TWO mockers, each
    // needing the seam for its own reason:
    //  - `src/store/taskLaunch.test.ts` — the launch orchestrator, which asserts on
    //    WHICH arguments reached the wire and in WHAT ORDER (create-before-start and
    //    move-before-start are load-bearing per ADR 0090's missing foreign key), and
    //    an assertion about an argument needs a spy rather than a real `invoke`.
    //  - `src/components/TaskDetailDialog.test.tsx` — the detail modal, which drives
    //    the same launch through its two buttons AND reads the skill catalog to decide
    //    whether those buttons are enabled at all. `listSkills` un-mocked would make
    //    every button permanently disabled in jsdom and the file would assert on a
    //    refusal rather than on the launch.
    // Neither re-spells an existing mock, and `src/lib/taskPrompt.test.ts` is NOT a
    // mocker — it asserts on a returned string and touches no IPC, which is the shape
    // the seam prefers.
    // And 54 -> 55 when T3 (issue #179 §8) landed ONE new mocker:
    // the board's stage dialog's own test file (since deleted, its cases re-homed to
    // the settings panel's suite), which mocked the barrel the
    // documented way (it drives the seven Stage verbs, the Strict pair and the
    // artifact pair through the store, and it counts `listSkills` calls to pin the
    // "the Skill Select shares the board's one catalog fetch" rule — an assertion
    // about a call count needs a spy rather than a real `invoke`). It spreads
    // `importActual` too, so the spread half moved 53 -> 54 and the one wholesale
    // replacement is still `hooks/useWindowMaximized.test.ts`.
    //
    // T3 touches NO other file of this one's: the barrel's OWN surface was already
    // widened by T1 (the eight Stage/Strict wrappers) and T4 (the two artifact
    // wrappers), so both pinned API lists below are untouched — this is the census
    // moving for the one reason the pin allows, a TS test file added, in a commit
    // that says so.
    //
    // (attention-alert click route, T2) This census did NOT move — 55 stayed 55 and
    // the `importActual` half stayed 54. The census counts test FILES that
    // `vi.mock` the barrel by path, and T2 adds none: its new wrapper lives in an
    // existing module (`tauri/events.ts`) and the `attention_arm` change only adds
    // an argument. A later reader must not "fix" this number — the census may only
    // move when a test file is added or removed, in a commit that says so.
    //
    // And 55 -> 56 for the SAME feature's other half (attention-alert click
    // NAVIGATION, T3), which is the addition this pin exists to record: ONE new
    // test file, `src/hooks/useAttentionAlertClick.ts`'s own, which mocks the
    // barrel the documented way because the listener's whole job is calling four
    // barrel exports in a fixed order and asserting an ORDER needs a spy rather
    // than a real `invoke`. It spreads `importActual` too, so the spread half moved
    // 54 -> 55 and the one wholesale replacement is STILL
    // `hooks/useWindowMaximized.test.ts`. The feature's other new test file,
    // `src/lib/attentionFocusSignal.test.ts`, is NOT a mocker — the signal module
    // holds no IPC, so that file imports it directly, which is the shape the seam
    // prefers. T2's paragraph above stays as written: it describes the commit that
    // left this number alone, and it was correct then.
    // And 56 -> 58 for the workflow-graph surface (T3's TypeScript half), which is the
    // addition this pin exists to record: TWO new test files, each mocking the barrel
    // the documented way because each asserts on something only a spy can show.
    //  - `src/store/tasks.workflows.test.ts` — the four new store actions, which assert
    //    WHICH arguments reached the wire and what the slice looks like before the
    //    command resolves (the optimistic half is only observable against a promise the
    //    case controls). It is a NEW FILE rather than more cases in
    //    `src/store/tasks.test.ts` because that file is BASELINED at its exact
    //    code-line count and the size ratchet refuses a baselined file growing by one
    //    line — the sibling file is the honest route, not a dodge.
    //  - that dialog's `.workflows` sibling test file — the row's Auto switch and
    //    extra-prompt field and the footer's guard fields, which drive the same four
    //    wrappers through the store from a real mount. `getAutoGuards` un-mocked would
    //    reject in jsdom and land its sentence in the store's `error` cell that the
    //    file's own error-line assertions read — the noisy-green case this file's
    //    premise is about, and the reason the dialog's shape file's own factory had to
    //    gain the same four names in this commit.
    // Neither re-spells an existing mock: the dialog's shape file pinned the dialog's
    // SHAPE and the Strict/add-field footers, and `tasks.test.ts` pins the board and
    // the #179/#180 actions. Both new files spread `vi.importActual` too, so the spread
    // half moved 55 -> 57 and the one wholesale replacement is STILL
    // `hooks/useWindowMaximized.test.ts`. The barrel's OWN surface moved in the same
    // commit (four runtime names + one type), which is a separate fact from this census
    // and is pinned by the two API lists below.
    // And 58 -> 59 for the auto-advance chain's runtime (T6b), which is the addition
    // this pin exists to record: ONE new test file,
    // `src/store/workflowChain.test.ts`, mocking the barrel the documented way because
    // the runtime's whole contract is WHICH arguments reach the three run-record
    // wrappers and what it does with the verdict — a `costDeltaUsd: null` versus `0`
    // assertion and a "the step that trips a bound does not move the card" assertion
    // both need a spy, not a real `invoke`. It spreads `vi.importActual` too, so the
    // spread half moved 57 -> 58 and the one wholesale replacement is STILL
    // `hooks/useWindowMaximized.test.ts`.
    // The feature's other new test file, `src/lib/workflowGraph.test.ts`, is NOT a
    // mocker: the extracted next-step derivation is a pure function over columns the
    // caller hands it and touches no IPC, so that file imports it directly — the shape
    // the seam prefers. The barrel's OWN surface is UNCHANGED by this commit: T6b adds
    // no wrapper and no type, it consumes the three `workflowRun*` verbs and the
    // `AdvanceVerdict` / `ChainStop` pair that T6a landed, so both pinned API lists
    // below are untouched.
    //
    // And 59 -> 62 for the Workflows canvas (the read-only graph view), which is the
    // addition this pin exists to record: THREE new test files, each mocking the barrel
    // the documented way because each mounts a surface that reaches the wire.
    //  - `src/components/workflows/WorkflowsCanvas.test.tsx` — the canvas itself, which
    //    LOADS `store/tasks` on mount (that store's `load` had exactly one call site
    //    before this view) and whose node click mounted the real stage dialog (the
    //    panel owns those fields now). An
    //    un-mocked `getAutoGuards` rejects in jsdom and writes its sentence into the
    //    store's `error` cell that this file's own error-line case reads — the exact
    //    noisy-green shape the seam exists to refuse.
    //  - `src/App.workflows.test.tsx` — `App`'s fourth view arm. It renders the whole
    //    `App` tree, so it needs the boot mocks, and it is a NEW FILE rather than cases
    //    in `App.test.tsx` because that file is BASELINED at its exact code-line count
    //    and the size ratchet refuses a baselined file growing by one line. The route
    //    `tasks.workflows.test.ts` took, for the reason stated there.
    //  - `src/components/SpacesList.workflows.test.tsx` — the third view door, for the
    //    same baselined-file reason (`SpacesList.test.tsx` is at its own recorded figure;
    //    the one assertion that change made STALE was rewritten in place there).
    // The feature's FOURTH new test file,
    // `src/components/workflows/workflowGraphLayout.test.ts`, is NOT a mocker: the
    // dagre layout is a pure function over the columns it is handed and imports
    // `StageDto` as a TYPE only, so it touches no IPC — the shape the seam prefers, and
    // the same reading `workflowGraph.test.ts` carries above. All THREE mockers spread
    // `vi.importActual` too, so the spread half moved 58 -> 61 and the one wholesale
    // replacement is STILL `hooks/useWindowMaximized.test.ts`. The barrel's OWN surface
    // is UNCHANGED by this commit: the canvas adds no IPC wrapper and no wire type, it
    // consumes the board read and the Stage verbs T1/T3/T4 landed, so both pinned API
    // lists below are untouched.
    // And 62 -> 65 for the workflow **settings panel** (the node-mode / workflow-mode
    // form the canvas will mount beside the graph), which is the addition this pin
    // exists to record: THREE new test files, each mocking the barrel the documented
    // way because each mounts a surface that reaches the wire through `store/tasks`.
    //  - `src/components/workflows/NodeSettingsBody.test.tsx` — the eight per-column
    //    fields, which are the dialog's `StageRow` controls re-homed. Every one of them
    //    is a Stage verb (`renameStage`, `setStageSkill`, `setStageNext`, `setStageAuto`,
    //    `setStagePromptPrefix`, `reorderStages`, `deleteStage`) and the file asserts on
    //    the ARGUMENTS that reach the wire — the "one keystroke is not one write" and
    //    "`[]` is not `null`" pins cannot be made against a real `invoke`.
    //  - `src/components/workflows/WorkflowSettingsBody.test.tsx` — the per-Space
    //    subjects (`getBoardStrict` / `setBoardStrict`, `getAutoGuards` /
    //    `setAutoGuards`, `createStage`). This is where the dialog's `.workflows` suite's
    //    guard and Strict cases live now, and they need the same in-flight / rejecting /
    //    echo-the-arguments control the dialog's suite had: `NULL` versus `0`, a failed
    //    read that leaves a control INERT, and a write that must be re-read.
    //  - `src/components/workflows/NodeSettingsPanel.test.tsx` — the shell, which pins
    //    that the per-Space reads fire in workflow mode and DO NOT fire in node mode.
    //    That assertion is only observable with the two readers spied.
    // The feature's FOURTH new test file,
    // `src/components/workflows/NodeDestinations.test.tsx`, is NOT a mocker: the
    // destination block takes its list and its two writes as props and reads no store,
    // so the file mounts it directly and touches no IPC — the shape the seam prefers, and
    // the same reading `workflowGraphLayout.test.ts` and `workflowGraph.test.ts` carry
    // above. All THREE mockers spread `vi.importActual` too, so the spread half moved
    // 61 -> 64 and the one wholesale replacement is STILL
    // `hooks/useWindowMaximized.test.ts`. The barrel's OWN surface is UNCHANGED by this
    // commit: the panel adds no IPC wrapper and no wire type, it consumes the Stage verbs
    // and the per-Space pairs that T1/T3/T4 and the workflow-graph work landed, so both
    // pinned API lists below are untouched.
    //
    // 65 -> 66 for `src/store/tasks.position.test.ts`, the store suite for the
    // canvas's `setStagePosition` action. It mocks the barrel the documented way
    // because the action it pins IS a barrel call — an un-mocked wrapper rejects in
    // jsdom and writes its sentence into the store's `error` cell that this file's
    // own revert cases read, which is the noisy-green shape the seam exists to
    // refuse. It spreads `vi.importActual` too, so the spread half moves 64 -> 65 and
    // the one wholesale replacement is STILL `hooks/useWindowMaximized.test.ts`.
    // THIS commit is the first of the two that also moves both pinned API lists
    // below: the canvas work adds one RUNTIME wrapper (`setStagePosition`), and the
    // already-pinned `StageDto` gains two FIELDS (`positionX`/`positionY`), which
    // widens an existing interface and so moves neither list on its own.
    //
    // And 66 -> 67 for the Workflows canvas EDITOR (drag-to-connect, drag-to-position,
    // Tidy up), which is the addition this pin exists to record: ONE new test file,
    // `src/components/workflows/WorkflowsCanvas.editor.test.tsx`, mocking the barrel the
    // documented way because the file's whole subject is WHICH arguments reach the wire
    // and what the slice looks like when they come back. Two things make the mock
    // load-bearing rather than convenient: `setStagePosition` and `setStageNext` are
    // stubbed to ANSWER THE STORED ROW built from their own arguments, because the
    // anti-snap-back round trip is a round trip only if the echo carries the pair (a
    // `mockResolvedValue([])` there would let the case assert on a fiction), and an
    // un-mocked `getAutoGuards` rejects in jsdom and writes its sentence into the store's
    // `error` cell that this file's own refused-write case reads — the noisy-green shape
    // the seam exists to refuse. It spreads `vi.importActual` too, so the spread half
    // moves 65 -> 66 and the one wholesale replacement is STILL
    // `hooks/useWindowMaximized.test.ts`.
    // The feature's OTHER new test file, `src/lib/workflowEdgeWrite.test.ts`, is NOT a
    // mocker: the edge-write rule is a pure function over the columns the caller hands it
    // and imports `StageWithTasks` as a TYPE only, so it touches no IPC — the shape the
    // seam prefers, and the same reading `workflowEdgeWrite.ts`'s own header and
    // `workflowGraphLayout.test.ts` and `workflowGraph.test.ts` carry above. The barrel's
    // OWN surface is UNCHANGED by this commit: the editor adds no IPC wrapper and no wire
    // type, it consumes the `setStagePosition` / `setStageNext` pair the previous two
    // commits landed, so both pinned API lists below are untouched.
    // 67 -> 65 for the RETIREMENT of the board's stage dialog, which is the removal
    // this pin exists to record: TWO test files deleted, both of them mockers, both of
    // them the dialog's own two suites, in `src/components/` — the dialog's shape file
    // (46 cases: the dialog's shape and its Strict/add-field footers) and its
    // `.workflows` sibling (29 cases: the row's Auto switch and extra-prompt field and
    // the footer's guard fields). Neither was deleted
    // before its cases moved: 49 of the 75 are re-pinned under the settings panel by
    // NAME (`NodeSettingsBody` / `NodeDestinations` / `NodeSettingsPanel` /
    // `WorkflowSettingsBody` test files, 97 cases between them), 16 more are the same
    // assertion under the panel's column vocabulary ("row" → "column", "Stage" →
    // "column"), and the remaining 10 are obsolete because the surface they pinned is
    // gone — the dialog's filter (2 cases), the dialog's Close button (1), the row's
    // `role="button"` nesting guards (4, the panel is a plain `<div>` with no row
    // affordance to bubble INTO), the dialog's footer Switch mount (1) and the dialog's
    // one-row-per-Stage title (1). The board's `Configure` door navigates to the canvas
    // now instead of mounting a dialog, so `TasksBoard.test.tsx` lost its three
    // dialog-mount cases and gained two navigation cases; it was already a mocker and
    // its count does not move, and neither does `App.workflows.test.tsx`'s, whose new
    // case pins the seam this commit wires.
    // Both DELETED files spread `vi.importActual`, so the spread half moves 66 -> 64
    // and the one wholesale replacement is STILL `hooks/useWindowMaximized.test.ts`.
    // The barrel's OWN surface is UNCHANGED by this commit: retiring a dialog removes no
    // IPC wrapper and no wire type — every verb the dialog drove is driven by the panel
    // instead — so both pinned API lists below are untouched. NO new test file is added
    // here either (the new cases go in the two existing files above, one of which is
    // baselined and one of which has room), so this is the census moving for the only
    // reason the pin allows: test files removed, in a commit that says so.
    // 65 -> 69 for the **session `ready` mark and the board's silent refresh**, FOUR
    // new mockers. All FOUR mock the barrel the documented way and all FOUR spread
    // `vi.importActual`, so the spread half moves 64 -> 68 and the one wholesale
    // replacement is STILL `hooks/useWindowMaximized.test.ts`.
    // WHY each one needs the seam rather than taking the cheaper no-mock shape:
    // `src/store/tasksRefresh.test.ts` pins `useTasks.refresh()`, whose entire subject
    // is that it re-runs the board read WITHOUT writing `loading` — the assertion is
    // about the call and about what the store does not do, so it needs a spy on the
    // wrapper, not a real `invoke`. `src/components/TasksBoardAutoRefresh.test.tsx`
    // pins the debounced settle-triggered refresh, which is unobservable unless the
    // board read is countable. `src/components/TasksBoardReady.test.tsx` mounts the
    // board, and an un-mocked `getBoard` rejects in jsdom and writes its sentence into
    // the store's `error` cell the render then paints — the noisy-green shape the seam
    // exists to refuse. `src/store/sessionReadyMark.test.ts` drives the history seed
    // that restores a `ready` mark after a restart, and that seed IS a barrel call.
    // The feature's FIFTH new test file, `src/components/TaskCardReady.test.tsx`, is
    // NOT a mocker: `TaskCard` is presentational and subscribes to no store, so the
    // glyph is pinned by handing the card a prop and mounting it directly — the shape
    // the seam prefers, and the same reading `workflowEdgeWrite.test.ts` and
    // `workflowGraphLayout.test.ts` carry above. That asymmetry is the point: the one
    // file testing the MARK itself needs no IPC at all, and the four testing the
    // plumbing around it do.
    // The barrel's OWN surface is UNCHANGED by this commit: the `ready` mark is a
    // convention read off todos that already cross the wire, and the refresh reuses the
    // existing `get_board` wrapper — so no IPC wrapper and no wire type is added or
    // removed, and both pinned API lists below are untouched. NO migration and NO
    // `src-tauri/` change: a model-facing verb would need one, which is exactly why the
    // mark is a convention (ADR 0102 / #183 is the real fix). See
    // `docs/features/session-ready-marker.md`.
    // 69 -> 70 for `src/store/tasks.edit.test.ts`, the store suite for the card-text
    // write `useTasks.editTask`: ONE new mocker, mocking the barrel the documented way
    // because the action it pins IS a barrel call and its whole subject is WHICH
    // positional arguments reach the wire (`undefined` keep / `null` clear / string
    // write). It spreads `vi.importActual`, so the spread half moves 68 -> 69 and the
    // one wholesale replacement is STILL `hooks/useWindowMaximized.test.ts`. The
    // barrel's OWN surface is UNCHANGED: `editTask` was already exported and is
    // already in both pinned API lists below.
    // 70 -> 71 for the Task detail modal redesign: `components/TaskDetailDialog.edit.test.tsx`, which mocks the barrel the documented way and spreads `vi.importActual` (the spread half moves 69 -> 70); the four `components/tasks/*` child tests are presentational and NOT mockers.
    // 71 -> 72 for the ready mark moving onto the board read: ONE new mocker,
    // `src/store/boardReadyMarks.test.ts`, the store suite for the board feed that
    // writes the `ready` slot from `TaskCardView.ready`. It needs the seam for the
    // same reason `tasksRefresh.test.ts` does — its subject IS the `get_board` call,
    // and a case that says "a `refresh` feeds the marks too, not only a `load`" or "a
    // failed read leaves the marks as they were" is unobservable without a spy on the
    // wrapper (a real `invoke` rejects in jsdom and lands its sentence in `error`).
    // It spreads `vi.importActual`, so the spread half moves 70 -> 71 and the one
    // wholesale replacement is STILL `hooks/useWindowMaximized.test.ts`.
    // NO mocker is REMOVED by this commit: `sessionReadyMark.test.ts`,
    // `TasksBoardReady.test.tsx` and `taskPrompt.test.ts` are all edited in place and
    // the first two keep mocking. The two `src/lib` files this commit DELETES (the
    // retired marker's vocabulary module and its test) are neither a mocker — the
    // module owned two STRINGS and read no store — so removing them cannot move this
    // count. The barrel's OWN surface is UNCHANGED: no
    // IPC wrapper and no wire type is added or removed (`TaskCardView.ready` landed in
    // an earlier commit of this line of work), so both pinned API lists below are
    // untouched.
    // 72 -> 73 for the move verb's own test sibling: `src/store/taskMove.test.ts`, the
    // mirror file ADR 0113 requires and `taskMove.ts`'s header already cited. It needs
    // the seam for the same reason every other store mocker does — its subject IS the
    // `move_task` wrapper, and the arm under test is the one that ANSWERS `null` when that
    // wrapper rejects, which is unobservable without a spy (a real `invoke` rejects in
    // jsdom for the wrong reason). It spreads `vi.importActual`, so the spread half moves
    // 71 -> 72 and the one wholesale replacement is STILL
    // `hooks/useWindowMaximized.test.ts`. The barrel's OWN surface is UNCHANGED: no IPC
    // wrapper and no wire type is added or removed by this commit, so both pinned API
    // lists below are untouched.
    // 73 -> 74 for the claim path's own test sibling: `src/store/taskLaunch.claim.test.ts`,
    // the ADR 0113 mirror file `taskLaunch.test.ts` needed once the parent reached 998
    // code lines against ADR 0112's 1,000-line test gate. It is a SPLIT, not an addition of
    // coverage: `consumeAdvanceAdvice — the claim path` moved out of the parent verbatim
    // (6 tests out, 6 tests in, leaf-name diff reports loss = 0), so the tree gained a FILE
    // and no test. It needs the seam for the same reason every other store mocker does — its
    // subject IS the `get_task` / `list_skills` / `move_task` / `start_task_session` wrappers,
    // and the arms under test are the ones that REJECT, which is unobservable without a spy
    // (a real `invoke` rejects in jsdom for the wrong reason). It spreads
    // `vi.importActual`, so the spread half moves 72 -> 73 and the one wholesale replacement
    // is STILL `hooks/useWindowMaximized.test.ts`. The parent `taskLaunch.test.ts` REMAINS a
    // mocker — it keeps mocking, so no mocker is removed by this commit. The barrel's OWN
    // surface is UNCHANGED: no IPC wrapper and no wire type is added or removed, so both
    // pinned API lists below are untouched.
    // 74 -> 78 for ProviderSection extraction (`components/settings/ProviderSection.test.tsx`)
    // and the **automatic update check and the update dot** (ADR 0121), FOUR
    // new mockers: `components/settings/ProviderSection.test.tsx`,
    // `components/settings/SettingsPage.updateDot.test.tsx`,
    // `components/SpacesList.updateDot.test.tsx` and `App.updateCheck.test.tsx`. Each one
    // mocks `@/lib/tauri` the documented way and SPREADS `vi.importActual`, so the spread
    // half moves 73 -> 77 and the one wholesale replacement is STILL
    // `hooks/useWindowMaximized.test.ts`. The updater's own wrappers are a separate seam
    // (`@/lib/update`, mocked wholesale, see `tauriBoundary.test.ts`'s `PARALLEL_IPC_MODULES`),
    // so none of the four adds a barrel IPC wrapper or a wire type: the barrel's public
    // surface is UNCHANGED and both pinned API lists below are untouched.
    // 78 -> 79 for the ink pin's own subject file: `components/TasksBoardNoteInk.test.tsx`,
    // added because `TasksBoard.test.tsx` sits at 998 code lines against the 1,000-line test
    // gate, so a case costing more than two lines has to live next door (the precedent is
    // `TasksBoardReady.test.tsx`, which split off the same production file for the same
    // ratchet). It needs the seam for the reason every other board mocker does — mounting the
    // real `TasksBoard` over the real stores fires the mount `get_board` read, and a real
    // `invoke` rejects in jsdom and would paint an error line over the surface under test. It
    // SPREADS `vi.importActual`, so the spread half moves 77 -> 78 and the one wholesale
    // replacement is STILL `hooks/useWindowMaximized.test.ts`. NO mocker is REMOVED. The
    // barrel's OWN surface is UNCHANGED: this commit adds no IPC wrapper and no wire type
    // (`MoveTaskOutcome.boostError` is Task 1's, already in the pinned lists), so both pinned
    // API lists below are untouched.
    // 79 -> 80 for `components/SpacesList.stageDividers.test.tsx` (stage
    // separators in the permanent sidebar, added as a sibling because
    // `SpacesList.test.tsx` is baselined against the 1,000-line test ratchet).
    // Spreads `vi.importActual`, so the spread half moves 78 -> 79.
    // 80 -> 79 after removing `SpacesList.agents.test.tsx` (the Agents editor
    // moved from the sidebar modal into Settings → Agents, tested by
    // `AgentsSection.test.tsx` without mocking the barrel).
    // 79 -> 80 for `store/workflows.test.ts` (workflow preset library & apply).
    // 80 -> 81 for `components/onboarding/OnboardingFlow.test.tsx`.
    // 81 -> 82 for `components/settings/SkillsSection.test.tsx`.
    // 82 -> 83 for `components/SubagentWorkspace.test.tsx`.
    // 83 -> 83 (net 0): added `App.mail.test.tsx` (+1/+1) and dropped the unused
    // barrel mock from `components/SpacesList.updateDot.test.tsx` (-1/-1) when the
    // update dot moved onto `ModeSwitcher`.
    // 83 -> 84 for `src/store/mail.test.ts` (+1/+1, spreads `vi.importActual`).
    // 84 -> 85 for `src/components/mail/MailWorkspace.test.tsx` (+1/+1, spreads `vi.importActual`).
    // 85 -> 86 for `src/store/mailAi.test.ts` (+1/+1, spreads `vi.importActual`).
    // 86 -> 87 for `src/store/mailLinks.test.ts` (+1/+1, spreads `vi.importActual`).
    // 87 -> 89 for `src/components/mail/MailComposer.test.tsx` and
    // `src/components/mail/MailThreadList.test.tsx` (+2/+2, both spread
    // `vi.importActual`). Both mount a real mail component over the real stores:
    // the composer to hold a debounced `mailSaveDraft` open past its timer, the
    // list to drive the paged `mailListThreads` fetch from a click. Neither adds
    // a barrel IPC wrapper or a wire type, so both pinned API lists below are
    // untouched. NO mocker is REMOVED.
    // 89 -> 90 for `src/components/mail/MailReadingPane.test.tsx` (+1/+1, spreads
    // `vi.importActual`): it mounts the reading pane to hold the Reply seed, which
    // is an IPC-shaped payload assertion and cannot be made against the store
    // alone. Unlike the two above, THIS commit does add a barrel IPC wrapper
    // (`mailDeleteDraft`) and three wire types on `MailMessage`, so both pinned API
    // lists below DO move — the wrapper is a RUNTIME value and enters both, and the
    // three fields are members of an already-pinned interface rather than new names,
    // so no TYPE name moves. NO mocker is REMOVED.
    // 90 -> 91 for `src/components/mail/UndoSendToast.test.tsx` (+1/+1, spreads
    // `vi.importActual`): the outbox toast had no test file at all — it was covered
    // only through `MailWorkspace.test.tsx`, which is exactly why its
    // `status === "queued"` filter could swallow a `failed` row unnoticed, since the
    // workspace test only ever queues. It mounts the toast to render a `failed` and
    // a `sending` entry, and it mocks the barrel because the toast's Retry reaches
    // the wire through the store's `mailQueueSend`. It adds NO barrel IPC wrapper
    // and NO wire type (`editDraft`, `draftSeedFromMessage` and
    // `draftSeedFromOutboxEntry` are `store/mail` exports, not barrel ones, and
    // `QueueSendParams` lives in the store too), so BOTH pinned API lists below are
    // untouched. NO mocker is REMOVED.
    // 91 -> 92 for `src/store/mailDraftRepair.test.ts` (+1/+1, spreads
    // `vi.importActual`): a NEW store test file, added because `store/mail.test.ts`
    // sits 56 code lines under the 1,000-line test ratchet and draft REPAIR is its own
    // subject. It mocks the barrel the documented way because repairing a draft is a
    // `mailGetDraft` read. THIS commit also adds a barrel IPC wrapper
    // (`mailGetDraft`, round-2 FIX-1), so BOTH pinned API lists above DO move — the
    // wrapper is a RUNTIME value and enters both. No new TYPE name moves:
    // `DraftInput` is already pinned, and `SavedDraft.cleanupWarning` (FIX-5) is a
    // MEMBER of an already-pinned interface. NO mocker is REMOVED.
    // 92 -> 93 for `src/store/mailComposerIdentity.test.ts` (+1/+1, spreads
    // `vi.importActual`): a NEW store test file for the composer identity invariant
    // (PR #245 wave 8b — `saveDraft` / `discardDraft` / `editDraft` / `queueSend`
    // each writing the composer they RESUMED into instead of the one they started
    // for). It is a separate file for the same reason `mailDraftRepair.test.ts` is:
    // `store/mail.test.ts` sits 37 code lines under the 1,000-line test gate and
    // composer identity is its own subject. It needs the seam because every case
    // DEFERS the awaited wrapper — `mailSaveDraft`, `mailDeleteDraft`,
    // `mailGetDraft`, `mailQueueSend` — opens a different composer while it is
    // pending, and resolves it; a test that cannot hold a wrapper open cannot
    // interleave, and a guard test that does not interleave proves nothing. THIS
    // commit adds NO barrel IPC wrapper and NO wire type (the guard lives in
    // `store/mailComposerIdentity.ts`, the third draft mapper moved to
    // `lib/mailDraftSeeds.ts`, and both are store/lib exports, not barrel ones), so
    // BOTH pinned API lists above are untouched. NO mocker is REMOVED.
    // 93 -> 95 for TWO new `src/store` test files (+2/+2, both spread
    // `vi.importActual`), PR #245 wave 9: `mailListPaging.test.ts` (the thread-list
    // request identity — a page may only append to the list it was fetched for, and a
    // refresh re-fetches the loaded range) and `mailAccountSwitch.test.ts` (account
    // loss has ONE owner, so the `disconnected` event and the disconnect command can
    // arrive in either order). Separate files for the standing reason:
    // `store/mail.test.ts` sits 37 code lines under the 1,000-line test gate, and
    // these are two subjects of their own. Both need the seam because every case
    // DEFERS the awaited wrapper — `mailListThreads`, `mailListMailboxes`,
    // `mailDisconnectAccount` — moves the view while it is pending, then resolves it;
    // a test that cannot hold a wrapper open cannot interleave, and a guard test that
    // does not interleave proves nothing. THIS commit adds NO barrel IPC wrapper and
    // NO wire type (the list token lives in `lib/mailPaging.ts` and the account-loss
    // decision in `store/mailAccountLoss.ts`, and `listVersion` / `settleAccountLoss`
    // are STORE fields, not barrel ones), so BOTH pinned API lists above are
    // untouched. NO mocker is REMOVED.
    // 96 -> 97 for `src/App.boardWrite.test.tsx` (+1/+1, spreads `vi.importActual`):
    // the mid-turn board-write raiser's wiring file. It mounts `App`, walks into the
    // Tasks view and pushes a real `tool_call` / `tool_call_update` pair through the
    // callback `App` handed `listenSessionUpdate`, because the seam that raises
    // `store/boardWriteSignal` is `App`'s own `createBatchedSessionUpdate` callback and
    // no component test can see it. It carries `App.workflows.test.tsx`'s WHOLE boot
    // mock list for the reason that file's header gives: this factory spreads
    // `importActual`, so an un-mocked boot fetch or `listen*` reaches the real
    // `invoke`/`listen()` and rejects in jsdom. It adds NO new `listen*` registration
    // to `App.tsx` and NO barrel IPC wrapper and NO wire type (the raiser is a
    // `store/boardWriteSignal` export, not a barrel one), so BOTH pinned API lists
    // above are untouched. NO mocker is REMOVED.
    // 97 -> 98 and 96 -> 97 for `src/hooks/useAttentionAlertSound.ts`'s test file
    // (+1/+1, spreads `vi.importActual`), ADR 0133 (2026-12-05): the new
    // app-scoped Attention-alert CUE listener (`useAttentionAlertSound`), which
    // registers `listenAttentionAlertSound` and hands the payload's preset id to
    // `lib/alertSound.ts`'s `playAlertCue`. It mocks the barrel the documented way
    // because its registration IS a barrel wrapper, and it spreads `importActual`
    // like every sibling hook test. BOTH census numbers move for the ONE reason
    // this pin allows — a new test file — and nothing else moves here: the wrapper
    // and the payload type this commit adds to the barrel are pinned in the two
    // API lists above (the wrapper is a RUNTIME value and enters both; the payload
    // is TYPE-ONLY and enters `TAURI_PUBLIC_API` alone), and `lib/alertSound.ts` is
    // deliberately NOT a barrel export (the `attentionFocusSignal.ts` precedent), so
    // it adds no name to either list. NO mocker is REMOVED.
    // (ADR 0135 — the Chat Client Mode's IPC surface) This commit lands the three
    // `chat_*` commands, their three wrappers and their `generate_handler!` entries,
    // and it adds NO test file at all: the wrappers' tests ARE the two pinned API
    // lists above plus `scripts/check-commands.sh`, so the census stays 96 and the
    // `vi.importActual` half stays 95. Both API lists DO move — the three wrappers are
    // RUNTIME values and enter both, while the one wire type, `ChatSessionRecord`, is
    // TYPE-ONLY and enters `TAURI_PUBLIC_API` alone.
    // 96 -> 98 for the Chat surface (the store and the workspace), TWO new mockers:
    // `src/store/chat.test.ts` and `src/components/chat/ChatWorkspace.test.tsx`. Each
    // needs the seam for its own reason and neither can borrow the other's mock
    // across a module boundary. The store's whole subject is WHICH wrapper is called
    // with WHAT (`chat_start_session` takes no argument at all, and the optimistic
    // `sendPrompt` must be observable while the command is STILL in flight), which is
    // an assertion about a call and needs a spy rather than a real `invoke`. The
    // workspace mounts the real surface over the real stores, so an un-mocked
    // `chat_list_sessions` rejects in jsdom and writes its sentence into the store's
    // `error` cell that the render then paints — the noisy-green shape the seam exists
    // to refuse. BOTH spread `vi.importActual`, so the spread half moves 95 -> 97 and
    // the one wholesale replacement is STILL `hooks/useWindowMaximized.test.ts`.
    // The feature's THIRD new test file, `src/components/chat/ChatSidebar.test.tsx`,
    // is NOT a mocker: the rail reads its list from `useChat` and dispatches two store
    // actions, so every case is a store/prop assertion and the actions are replaced
    // with `vi.fn()`s on the store instead — the shape `MailSessionSidecar.test.tsx`
    // uses for the same kind of component, and the same reading
    // `workflowEdgeWrite.test.ts` and `TaskCardReady.test.tsx` carry above. The
    // barrel's OWN surface is UNCHANGED by this commit: the surface adds no IPC
    // wrapper and no wire type, it consumes the three `chat_*` wrappers Task 3 landed,
    // so both pinned API lists below are untouched.
    // 98 -> 99 (2026-12-05, "feat: mount the Chat mode in App") for
    // `src/App.chat.test.tsx`, ONE new mocker: the file that pins `App`'s three
    // `mode === "chat"` arms. It needs the seam for the reason every `App*.test.tsx`
    // mocker does — its factory spreads `vi.importActual`, so a boot fetch or `listen*`
    // left un-mocked reaches the real `invoke`, and the boot `Promise.all` rejection is
    // swallowed by `App`'s own `.catch`, which reddens EVERY case in the file looking
    // unrelated (the trap that file's header records, and the reason its factory is
    // `App.mail.test.tsx`'s wholesale rather than a narrowed list). Its three `chat_*`
    // wrappers are the only additions to that list: `ChatWorkspace`'s mount effect calls
    // `chat_list_sessions`, and an un-mocked one rejects and paints its sentence over
    // the surface under test. It SPREADS `vi.importActual`. NO mocker is REMOVED.
    //
    // ---- merge with `main` (PRs #249 and #250), resolved at the merge ----
    // The clause block above this line and the one below it were written
    // INDEPENDENTLY off the same 96/95 base. `main`'s reasons "96 + 1 + 1 = 98",
    // which counted ONE mocker from this branch; this branch actually added THREE,
    // so that arithmetic is wrong here even though its reasoning was sound when
    // written. Taking either side's number would pin a false count — the exact
    // failure this pin exists to catch — so BOTH clause blocks are kept verbatim
    // (each is the record of a different file's reason to exist) and only the two
    // numbers below move. `main` added TWO mockers (`App.boardWrite.test.tsx`,
    // `hooks/useAttentionAlertSound.ts`'s test file); THIS branch added THREE
    // (`store/chat.test.ts`, `components/chat/ChatWorkspace.test.tsx`,
    // `App.chat.test.tsx`). All FIVE survive the merge, so the 96 base moves by
    // five — and all five SPREAD `vi.importActual`, so the spread half moves by
    // five too. The one wholesale replacement is STILL
    // `hooks/useWindowMaximized.test.ts`, and NO mocker is REMOVED.
    //
    // THE TWO NUMBERS ARE A MEASUREMENT, NOT ARITHMETIC: the walk was RUN after the
    // merge and these are what it reported. That is this pin's own rule — a census
    // computed from a clause rather than from the sweep is a green build asserting a
    // count nobody counted.
    // `src/store/mailOptimistic.test.ts` now mocks `@/lib/tauri` (spreading
    // `vi.importActual`) to exercise `executeOptimisticMutation` rollback and
    // overlapping-mutation behavior directly through `useMail`: 101 → 102
    // mockers, 100 → 101 spreading `vi.importActual`.
    // And 102 → 103 for the Greptile #255 rewind fix: ONE new test file,
    // `src/components/ChatStream.rewind.test.tsx`, which mocks the barrel the
    // documented way because the Resend / Edit paths reach `rewindSession` and
    // `sendPrompt` through it, and the race and turn-settle assertions need to park
    // those calls on a deferred. It spreads `vi.importActual` too, so the spread half
    // moves with it.
    // And 104 → 105 (spread 102 → 103) for PR #256: `src/store/scratchpad.test.ts`,
    // which mocks the barrel with `vi.importActual` to test overlapping per-Space
    // starts and image-bearing sends directly through `useScratchpad`.
    // And 105 → 107 (spread 103 → 105) for "a failed boot renders a labelled error
    // and a retry": TWO new test files, both spreading `vi.importActual`, both
    // mocking the barrel because the SUBJECT IS THE BOOT FETCH ITSELF — the trio
    // moved out of `App`'s mount effect into `store/appBoot.retryBoot`, and a
    // `vi.mock` of a subpath would not reach it (ADR 0074, and the reason the store
    // imports `../lib/tauri` rather than `lib/tauri/commands/sessions`).
    // `src/store/appBoot.test.ts` needs the three wrappers to drive `retryBoot`
    // and to pin that a rejection leaves the four store writes un-run;
    // `src/components/BootErrorBanner.test.tsx` needs them to drive the Retry
    // button through the real action. NO mocker is REMOVED, and neither file adds a
    // name to the barrel's pinned API list — it consumes three wrappers that have
    // existed since the split.
    // And 51 → 52 for new-mail alerts: `src/hooks/useMailNewMailAlert.test.ts`
    // mocks the barrel for the same reason the boot files above do — the SUBJECT
    // IS THE BARREL CONSUMER. It drives `listenMailNewMail` (to emit an arrival)
    // and `mailNotifyNewMail` (to pin that a failed banner still plays the cue),
    // and a `vi.mock` of a subpath would not reach either.
    // And 52 → 54 for Mail Snooze + Undo Toast / 3-way Mark-as-Read:
    // `src/components/mail/MailActionToast.test.tsx` and
    // `src/components/mail/MailSnooze.test.tsx` both mock `@/lib/tauri` with
    // `vi.importActual` to exercise the real stores over stubbed mail IPC.
    // And 54 → 56 for Composer AI flyout & Mail AI settings:
    // `src/components/mail/MailComposeAi.test.tsx` and
    // `src/components/settings/MailAiSettingsCard.test.tsx` both mock
    // `@/lib/tauri` with `vi.importActual` to drive streaming compose assist
    // and the Mail AI writing settings card over stubbed IPC.
    // And 56 → 57 for Smart Views & Learned Rules:
    // `src/store/mailSmartViews.test.ts` mocks `@/lib/tauri` with
    // `vi.importActual` to exercise Smart View store transitions,
    // reclassification, and reminder dismissal over stubbed IPC.
    // 57 -> 58 for PR #95: the new `src/store/mailSettingsWrite.test.ts` mocks the
    // barrel through `vi.mock("@/lib/tauri")` so the settings-write assertions use
    // the same IPC seam as the rest of the store suite. It spreads importActual too,
    // so the importActual subset moves 55 -> 56; it adds no IPC wrapper or wire type,
    // and both pinned API lists below stay unchanged.
    // 58 -> 59 for signatures & search sort: the new
    // `src/components/settings/ComposingSection.test.tsx` mocks `@/lib/tauri`
    // with `vi.importActual`, moving the importActual subset 56 -> 57.
    // 59 -> 60 for attachment selection and downloads: the new
    // `src/components/mail/MailAttachments.test.tsx` mocks `@/lib/tauri` with
    // `vi.importActual` to pin single and bulk downloads over stubbed IPC.
    // Its importActual subset moves 57 -> 58; the barrel API is unchanged.
    expect(mockers).toHaveLength(60);
    expect(
      mockers.filter((f) =>
        /vi\.importActual/.test(sweep.listed(f) ?? ""),
      ).length,
    ).toBe(58);
  });
});

describe("nothing bypasses the lib/tauri barrel (D1's mock seam)", () => {
  it("no file outside src/lib/tauri/ imports a domain module directly", () => {
    // THE guard. See the header for why a violation is green-but-broken.
    expect(directDomainImports()).toEqual([]);
  });

  it("the barrel re-exports the exact pinned public API", () => {
    const through = reexportedNames(BARREL);
    const declared = exportedNames(BARREL);
    // Before the split the names are DECLARED in the barrel; after, they are
    // re-exported. Either way the barrel's surface is the pinned set.
    const surface = [...new Set([...through, ...declared])].sort();
    expect(surface).toEqual([...TAURI_PUBLIC_API].sort());
  });

  it("the runtime export set of the barrel is exactly the pinned runtime list", async () => {
    // The strongest form: what the module ACTUALLY exposes at runtime, which is
    // what `vi.importActual` spreads into the barrel-mocking test factories (the
    // count is pinned by the assertion below rather than stated here — every
    // prose copy of it has gone stale at least once). A forgotten
    // `export { fn }` here is a `undefined is not a function` in the app and a
    // silently-unmocked IPC call in a test — this catches it at the seam.
    const mod = await import("./tauri");
    expect(Object.keys(mod).sort()).toEqual([...TAURI_RUNTIME_API].sort());
  });

  it("domain modules never export the same name twice (a duplicate would silently shadow)", () => {
    const seen = new Map<string, string>();
    const clashes: string[] = [];
    for (const mod of domainModules()) {
      // `domainModules()` is a LISTING, so these reads are `listed` reads.
      for (const name of [
        ...exportedNames(mod, (f) => sweep.listed(f)),
        ...reexportedNames(mod, (f) => sweep.listed(f)),
      ]) {
        if (seen.has(name)) clashes.push(`${name}: ${seen.get(name)} / ${mod}`);
        else seen.set(name, mod);
      }
    }
    expect(clashes).toEqual([]);
  });

  it("the barrel holds NO implementation — it is a pure re-export surface", () => {
    // This assertion was RED before the split (this file WAS the implementation)
    // and went green with the last module's move. It stays because a function the
    // split failed to place would otherwise drift back here silently, and because
    // a barrel holding logic is a barrel that can no longer be read as a list of
    // the domains it forwards.
    const src = stripJsComments(sweep.named(BARREL));
    expect(src).not.toMatch(/\binvoke\s*[<(]/);
    expect(src).not.toMatch(/\blisten\s*[<(]/);
    // A DECLARED function / interface / const. `export { … } from` and
    // `export type { … } from` are re-exports — the only thing that belongs here.
    expect(src).not.toMatch(/^export (async function|function|interface|const)\b/m);
    expect(src).not.toMatch(/^export type\s+[A-Za-z_]/m);
    // `export *` is banned outright: it would make the pinned-surface assertion
    // above blind, and the pinned list would stop being the contract.
    expect(src).not.toMatch(/^export \*/m);
  });

  it("no name is declared in the barrel AND re-exported from a domain module", () => {
    // The duplication guard, and it is migration-aware on purpose: while the
    // split is in progress the barrel legitimately still DECLARES the modules
    // that have not moved yet. What must never happen is a name living in BOTH
    // places — the barrel's own copy would be what `vi.importActual` spreads, so
    // the domain module (and any state or fix in it) would be dead code.
    const declared = new Set(exportedNames(BARREL));
    const dupes: string[] = [];
    for (const mod of domainModules()) {
      // `domainModules()` is a LISTING, so these reads are `listed` reads.
      for (const name of [
        ...exportedNames(mod, (f) => sweep.listed(f)),
        ...reexportedNames(mod, (f) => sweep.listed(f)),
      ]) {
        if (declared.has(name)) dupes.push(`${name} (also declared in ${BARREL})`);
      }
    }
    expect(dupes).toEqual([]);
  });
});

describe("the sweep survives a file that vanishes between listing and reading", () => {
  // THE SKIP BRANCH, PROVEN REACHABLE — not a race attempt. The full suite is the
  // only thing that reproduces the original ENOENT (the palette guard deletes
  // `src/lib/palettes/guardprobe.ts` from another worker), and a test that "hopes
  // for" a scheduling accident is not a test. So this drives the REAL predicate
  // over a listing this file controls: a path that is present when listed and
  // gone when read. `.tmp/` is gitignored and outside `src/`, so the probe cannot
  // become a fake source file in the tree the other sweeps grade.
  const probe = ".tmp/tauriBarrelSweep";
  const fs = NODE_FS_MODULE;

  /** THE PROBE'S IMPORT, BUILT BY CONCATENATION — and the one thing in this
   *  describe block that is not decoration. This file's own rule is that TESTS
   *  are in scope, so the moment a probe spells `from "@/lib/tauri/…"` as a
   *  literal, THIS FILE becomes an offender to its own guard and the header's
   *  documented trap (it once reported 35 mockers where the tree held 33, for
   *  exactly this reason) springs on the new test. Same remedy
   *  `themeTokens.test.ts` uses for the dead row-kind family it gates: split the
   *  word so the scanner cannot read prose as a consumer. `stripJsComments` drops
   *  the comment lines below, but NOT the string literals inside the planted
   *  source, so the split is what keeps the probe invisible here. */
  const PROBE_SPEC = "@/lib/" + "tauri/" + "events";
  const PROBE_TARGET = "src/lib/" + "tauri/" + "events.ts";
  const bypassSource = (): string =>
    `import { listSessions } from "${PROBE_SPEC}";\n`;

  it("skips a listed file that disappears mid-sweep, and says it did", () => {
    fs.mkdirSync(probe, { recursive: true });
    // A real bypass, planted so the predicate has something to convict, and a
    // second path that is deleted before the sweep reaches it. If the skip branch
    // were a plain `catch { continue }` this test could not tell the two apart —
    // so the offender is asserted to SURVIVE the skip.
    const real = `${probe}/bypass.ts`;
    const doomed = `${probe}/doomed.ts`;
    fs.writeFileSync(real, bypassSource());
    fs.writeFileSync(doomed, bypassSource());
    sweep.resetSkipped();
    try {
      // Pass 1 proves the listing sees both, and the predicate convicts both —
      // which is what makes pass 2 a measurement of the SKIP and not of a
      // predicate that never found anything.
      expect(directDomainImports([real, doomed])).toEqual([
        `${real}:1 → ${PROBE_TARGET}`,
        `${doomed}:1 → ${PROBE_TARGET}`,
      ]);
      expect(sweep.skipped(), "nothing has vanished yet").toEqual([]);

      // Pass 2: the file is deleted, then the SAME listing is swept again — the
      // exact sequence the guard produces from another worker.
      fs.rmSync(`${probe}/doomed.ts`, { force: true });
      const offenders = directDomainImports([real, doomed]);
      expect(offenders, "the vanished file is gone, the real one is still convicted").toEqual([
        `${real}:1 → ${PROBE_TARGET}`,
      ]);
      // And the skip is RECORDED, so the branch can never be silently
      // always-empty: this is the assertion that separates a correct skip from a
      // swallowed error.
      expect(sweep.skipped()).toEqual([{ file: doomed, code: "ENOENT" }]);
      expect(sweep.skipped()[0]!.code).toBe("ENOENT");
    } finally {
      fs.rmSync(probe, { force: true, recursive: true });
      sweep.resetSkipped();
    }
  });

  it("does NOT skip a listed file that is present (the leaked-artifact case)", () => {
    // The failure mode the guard exists for: a `guardprobe.ts` LEFT behind is
    // present, so it must be opened and graded. Tolerance for a vanishing file
    // must not become tolerance for a stray one.
    fs.mkdirSync(probe, { recursive: true });
    const leaked = `${probe}/leaked.ts`;
    fs.writeFileSync(leaked, bypassSource());
    sweep.resetSkipped();
    try {
      expect(directDomainImports([leaked])).toEqual([
        `${leaked}:1 → ${PROBE_TARGET}`,
      ]);
      expect(sweep.skipped(), "a present file is never skipped").toEqual([]);
    } finally {
      fs.rmSync(leaked, { force: true });
      fs.rmSync(probe, { force: true, recursive: true });
    }
  });

  it("still throws on a named path that is missing (tolerance does not leak to literals)", () => {
    // `src/lib/tauri.ts` and `src/lib/ipcError.ts` are named by literals. If the
    // sweep grew tolerant of THOSE, the pinned-API and ipcError-contract guards
    // below would go green while reading nothing.
    expect(() => sweep.named("src/lib/not-a-real-barrel.ts")).toThrow(/ENOENT|no such file/);
    expect(sweep.named(BARREL), "the real barrel still reads").toContain("export");
  });
});

describe("lib/ipcError.ts stays free of lib/tauri (its documented contract)", () => {
  it("ipcError imports nothing", () => {
    // `ipcError.ts:21` states the rule in prose: it is used by Settings
    // components that never touch `lib/tauri`, and a formatting helper must not
    // drag `@tauri-apps/api` in. The split must not become the reason it does.
    const src = stripJsComments(sweep.named("src/lib/ipcError.ts"));
    expect(src).not.toMatch(/\bfrom\s+["']/);
    expect(src).not.toMatch(/\bimport\s*\(/);
  });
});
