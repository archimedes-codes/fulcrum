/**
 * Typed wrappers over the Tauri IPC surface (commands + events) implemented
 * in Rust (Tasks 2–3).
 *
 * Case conventions on the wire:
 * - command arguments: camelCase here (Tauri maps them to snake_case Rust
 *   parameters),
 * - `SessionInfo` (the `start_session` return value): camelCase
 *   (`sessionId`, `cwd`),
 * - event payloads: camelCase (`sessionId`, `requestId`),
 * - ACP update discriminators: snake_case (`agent_message_chunk`, …).
 *
 * ---------------------------------------------------------------------------
 * THIS FILE IS A RE-EXPORT BARREL. IT IS LOAD-BEARING — DO NOT "SIMPLIFY" IT.
 * ---------------------------------------------------------------------------
 *
 * The implementation is split by domain under `./tauri/` (the wire shapes, the
 * `invoke` commands, the `listen` events). This module re-exports all of it, and
 * it is the ONLY path anything outside `src/lib/tauri/` may import:
 *
 *     import { startSession } from "@/lib/tauri";                    // correct
 *     import { startSession } from "@/lib/tauri/commands/sessions";  // WRONG
 *
 * The reason is a TEST SEAM, not taste. Many test files `vi.mock` `@/lib/tauri`
 * BY MODULE PATH (the exact count is pinned in `src/lib/tauriBarrel.test.ts` and
 * deliberately stated nowhere else — every prose copy of it has gone stale at
 * least once), and `vi.mock` intercepts only the calls that travel THROUGH the
 * path it was given. So a single direct import of a domain module makes the tests
 * that mocked that function stop intercepting it.
 *
 * HOW BADLY THAT SHOWS UP, measured rather than assumed, because the claim this
 * comment used to make ("invisible in a green suite") was too strong: importing
 * `saveSettings` from `tauri/commands/settings.ts` reddened **37 tests**, and
 * bypassing `shellSandboxAvailable` — a function no test asserts on directly —
 * still reddened one, through a render dependency. So when the bypassed function
 * is mocked, the suite usually does catch it. The case the suite CANNOT see is a
 * hand-rolled `invoke("…")` in a component, which touches no mock at all: that
 * passed the whole suite and `tsc`. Both are gated mechanically anyway, because
 * "usually caught" is not a property to build on —
 * `src/lib/tauriBarrel.test.ts` scans the import graph (test files included,
 * because a test that imports a domain module bypasses its own mock) and reddens
 * on the first direct import, and `src/lib/tauriBoundary.test.ts` reddens on any
 * Tauri wire import outside the IPC modules. The first file also pins this
 * module's export set to the names measured before the split, so a forgotten
 * re-export cannot hide either.
 *
 * It is a PURE surface — no logic lives here. A function the split failed to
 * place belongs in a domain module, not back in this file.
 */

export type {
  SessionConfigSelectOption,
  SessionConfigSelectGroup,
  SessionConfigOption,
  SessionInfo,
  SpaceRow,
  SpaceCheck,
  // (Task 4) The composer's `#` Task Mention catalog row — a CLIENT-side shape
  // (no Rust struct mirrors it; `get_board` answers `StageWithTasks`), so it is
  // TYPE-ONLY like every entry in this list and does not enter
  // `TAURI_RUNTIME_API`. It sits beside `SpaceCheck`/`TaskBadge` on the
  // "a TS-only type lives in `types.ts`" precedent.
  TaskMentionEntry,
  CloseReasonStr,
  // (task07a / finding 4) The compaction trigger vocabulary. TYPE-ONLY — it
  // vanishes at runtime, so `TAURI_RUNTIME_API` does NOT gain it (the
  // `AccessRule`/`AccessDirection` precedent). The `compaction_update` frame's
  // `reason` field and the store's `compacting` value are both this union.
  CompactionReason,
  StopReason,
  PermissionOutcome,
  PermissionOption,
  PermissionRequest,
  AcpToolCallStatus,
  ContentBlock,
  ToolCallContent,
  AcpSessionUpdate,
  SessionUpdatePayload,
  SessionClosedPayload,
  StalledPayload,
  PermissionRequestPayload,
  AskQuestionDto,
  AskResponsePayload,
  InteractiveRequestPayload,
  InteractiveEventPayload,
  InteractiveResponseDto,
  AgentNameResolution,
  SubagentMetrics,
  SubagentSessionStartedPayload,
  SubagentClosedPayload,
  SubagentFailureReason,
  MessageRow,
  WireApi,
  ProviderConfig,
  KnownProvider,
  McpServerEntry,
  FontSettings,
  AccessPolicy,
  AccessDirection,
  AccessRule,
  FilePolicy,
  ChatFilePolicy,
  ChatSettings,
  ExternalHarnessConfig,
  ExternalHarnessUsageDto,
  ExternalUsageBucketDto,
  ExternalUsageGroupDto,
  LinuxSettings,
  WebSettings,
  AppSettings,
  ModelDto,
  AgentDefinitionDto,
  AgentOverride,
  AgentOverrides,
  OverrideSource,
  AgentOverrideFields,
  AgentOverrideSources,
  AgentDefinitionReportDto,
  // (issue #101) The declared-`permission:` wire types. TYPE-ONLY — they vanish
  // at runtime, so `TAURI_RUNTIME_API` does NOT gain them (the
  // `AccessRule`/`AccessDirection` precedent).
  AgentFrontmatterNote,
  AgentPermissionAction,
  AgentPermissionBlock,
  AgentPermissionRule,
  AgentPermissionRules,
  AgentToolKey,
  AgentUnsupportedReason,
  ShadowedSkill,
  ShadowedAgent,
  SkillInfo,
  SkillRemoteDto,
  ListingDto,
  CompletionEntryDto,
  CompletionDirDto,
  HistoryPage,
  SessionRecency,
  SessionTitledPayload,
  InteractiveRequestClosePayload,
  WindowFrameState,
  // (attention-alert click route, T2) The `attention-alert-clicked` payload.
  // TYPE-ONLY — it vanishes at runtime, so `TAURI_RUNTIME_API` does NOT gain it
  // (the `AccessRule`/`AccessDirection` precedent); its wrapper
  // `listenAttentionAlertClicked` below DOES.
  AttentionAlertClickedPayload,
  // (attention-alert cue, ADR 0133) The `attention-alert-sound` payload.
  // TYPE-ONLY — it vanishes at runtime, so `TAURI_RUNTIME_API` does NOT gain it
  // (the same precedent as the line above); its wrapper
  // `listenAttentionAlertSound` below DOES.
  AttentionAlertSoundPayload,
  // (issue #126 / #127 / #132) The provider-auth wire types. TYPE-ONLY — they
  // vanish at runtime, so `TAURI_RUNTIME_API` does NOT gain them (the
  // `AccessRule`/`AccessDirection` precedent); they enter `TAURI_PUBLIC_API`
  // only. `ProviderLoginStep`/`TeamDto` are the landed Rust `Serialize` DTOs,
  // `ProviderBudgetRowDto`/`ProviderBudgetDto` the landed budget ledger rows,
  // and `ProviderAuthMode`/`ProviderOidcConfig` the settings-document types the
  // provider row's editors name.
  ProviderAuthMode,
  ProviderOidcConfig,
  ProviderLoginStep,
  TeamDto,
  ProviderBudgetRowDto,
  ProviderBudgetDto,
  // (ADR 0121, Task 5) The desktop-owned Search-provider key's STATE — the shape
  // `getSearchProviderKeys` answers. TYPE-ONLY — it vanishes at runtime, so
  // `TAURI_RUNTIME_API` does NOT gain it (the `AccessRule`/`AccessDirection`
  // precedent) while its two wrappers enter BOTH lists. Named for the Rust
  // `Serialize` DTO it mirrors, on the `SpaceRow` rule the board block below states.
  // It is NOT an `AppSettings` field: the value is queried from SQLite, not carried in
  // the settings document, so no settings fixture gains a copy of it.
  SearchProviderKeyDto,
  // The Task board wire shapes (spec §2, ADR 0090). TYPE-ONLY — they vanish at
  // runtime, so `TAURI_RUNTIME_API` does NOT gain them (the
  // `AccessRule`/`AccessDirection` precedent); the board's command wrappers do
  // enter it, each in the commit that added its wrapper. Named to match the Rust
  // `Serialize` types one-for-one rather than with a `Dto` suffix, because
  // `SpaceRow` and `MessageRow` — the two storage-row types already on this list —
  // carry no suffix either, and the board's consumers (the task store, the board
  // components) were planned against `TaskRow`/`StageDto`/`StageWithTasks`.
  StageDto,
  StageWithTasks,
  TaskCardView,
  TaskRow,
  TaskSessionRow,
  // (spec D3/D12) The **Task badge** pair. TYPE-ONLY — they vanish at runtime, so
  // `TAURI_RUNTIME_API` does NOT gain them (the `AccessRule`/`AccessDirection`
  // precedent, and the `SessionRecency` precedent for a boot-map row type); the
  // `taskNumbers` wrapper below enters BOTH lists. `TaskNumberRow` is the wire
  // shape; `TaskBadge` is the frontend view type the store map holds — it lives
  // HERE because it leaves through this barrel, so the pin and the import site
  // agree about where the name lives.
  TaskNumberRow,
  TaskBadge,
  TaskAssistantSessionRecord,
  // (ADR 0135) The Chat tenant's marker row. TYPE-ONLY — it vanishes at runtime, so
  // `TAURI_RUNTIME_API` does NOT gain it (the `AccessRule`/`AccessDirection`
  // precedent, and the `TaskAssistantSessionRecord` line immediately above it, whose
  // shape this one copies MINUS `spacePath` for the reason the type's own doc gives).
  // Its three wrappers enter BOTH lists below.
  ChatSessionRecord,
  MoveTaskOutcome,
  // (issue #180 D1, spec §1, ADR 0100) The two Task-artifact wire shapes.
  // TYPE-ONLY — they vanish at runtime, so `TAURI_RUNTIME_API` does NOT gain them
  // (the `AccessRule`/`AccessDirection` precedent), while the two command wrappers
  // below DO enter both lists. `Artifact` is the only shape that carries artifact
  // CONTENT; `ArtifactMeta` is what a write answers with, deliberately without it.
  Artifact,
  ArtifactMeta,
  // (the workflow graph) The per-Space auto-chain guard row — the shape
  // `getAutoGuards` answers and `setAutoGuards` writes. TYPE-ONLY: it vanishes at
  // runtime, so `TAURI_RUNTIME_API` does NOT gain it (the
  // `AccessRule`/`AccessDirection` precedent, and `Artifact`/`ArtifactMeta`
  // immediately above) while its two wrappers enter both lists. Named for the Rust
  // `Serialize` type it mirrors rather than as `AutoGuardsDto`, on the `SpaceRow` /
  // `StageDto`-adjacent rule the block above states.
  AutoGuards,
  // The auto-advance chain's record — the shape nested inside the `AdvanceVerdict`
  // that `workflowRunStep` returns.
  // TYPE-ONLY: it vanishes at runtime, so
  // `TAURI_RUNTIME_API` does NOT gain it (the `AccessRule`/`AccessDirection`
  // precedent, and `AutoGuards` immediately above) while its two wrappers enter
  // both lists. Named for the Rust `Serialize` type it mirrors rather than as
  // `WorkflowRunRowDto`, on the `SpaceRow` rule the block above states.
  WorkflowRunRow,
  // (T6a) The chain's GUARD VERDICT — what `workflowRunStep` answers with now, and
  // the reason-vocabulary it carries. TYPE-ONLY like the two above (they vanish at
  // runtime, so `TAURI_RUNTIME_API` does NOT gain them), and named for the Rust
  // types they mirror rather than as `…Dto`s, on the same rule.
  //
  // WHY THE VERDICT CROSSES THE WIRE AT ALL: its two bounds fall back to shipped
  // defaults that live in Rust and are deliberately NOT mirrored in `types.ts` (the
  // `AutoGuards` block above gives the reason — a policy number copied across the
  // wire is one that drifts), so TypeScript cannot decide "is this chain over
  // budget" for itself. The decision is made in `storage/db/workflow_runs.rs` beside
  // the constants it reads (declared in `auto_guards.rs`, imported by the file that
  // judges against them), and the settle-handler obeys it. `maxSteps` / `ceilingUsd`
  // ride along because the handler must be able to NAME the bound it hit, and it
  // cannot derive either one.
  AdvanceAdvice,
  AdvanceVerdict,
  ChainStop,
} from "./tauri/types";

export type {
  ProviderKind,
  AuthKind,
  AccountSyncStatus,
  MailAccount,
  EmailAddress,
  MailIdentity,
  Mailbox,
  SmartCategory,
  AuthHeaderResult,
  MailAttachment,
  MailMessage,
  MailSpaceLinkState,
  MailSpaceLinkSource,
  MailSpaceLink,
  SpaceMailRule,
  MailThreadSummary,
  MailThreadDetail,
  DraftAttachment,
  DraftInput,
  SavedDraft,
  OutboxStatus,
  OutboxEntry,
  MailMutation,
  MailPreviewAction,
  MailNotificationAction,
  MailSwipeAction,
  MailMarkReadMode,
  MailSearchSort,
  MailSignature,
  MailThreadMessageOrder,
  MailSnoozeEntry,
  MailSettings,
  DownloadedAttachment,
  MailNewMailPayload,
  MailSyncUpdatedPayload,
  MailAccountStatusPayload,
  MailOutboxUpdatedPayload,
  MailDraftReadyPayload,
  MailSessionRecord,
  ThreadSummaryResult,
  TranslationResult,
  PhishingCheckResult,
  QuickDraftResult,
  OpenSpaceSessionResult,
  ComposeTone,
  ComposeAssistAction,
  ComposeAssistRequest,
  ComposeAssistEvent,
  TestAiWritingResult,
  SmartView,
  SmartViewWithCount,
  SmartViewInput,
  ClassificationRule,
  ClassificationRuleInput,
  ThreadReminderInfo,
  SmartViewThreadItem,
  SmartViewQueryPreview,
  GeneratedSmartView,
  RuleSuggestion,
} from "./tauri/mailTypes";

export {
  startSession,
  sendPrompt,
  compactSession,
  closeSession,
  resumeSession,
  rewindSession,
  cancelSession,
  setSessionConfigOption,
  listSessions,
  loadHistory,
  deleteSession,
  setSessionArchived,
  sessionRecency,
  reorderSessions,
} from "./tauri/commands/sessions";

export {
  readClipboardImage,
  readFileBytes,
} from "./tauri/commands/files";

export {
  getSettings,
  saveSettings,
  listModels,
  listTools,
  listKnownProviders,
  shellSandboxAvailable,
  testMcpServer,
  authMcpServer,
  testSearchProvider,
  // (issue #126 / #127 / #132) The provider-auth suite: the five interactive
  // login commands + the spend/budget read. SIX new RUNTIME names — they enter
  // `TAURI_RUNTIME_API` in the same commit as this line (the guard's
  // runtime-pin assertion imports the real barrel).
  providerLoginOauth,
  providerLoginOidc,
  providerLoginSsoPoll,
  providerLoginSsoChooseTeam,
  providerLoginPasteToken,
  getProviderBudget,
  getExternalHarnessUsage,
} from "./tauri/commands/settings";

export {
  // (ADR 0121, Task 5) The desktop-owned Search-provider key — the read that answers
  // its STATE and the write that stores or clears it. BOTH enter `TAURI_RUNTIME_API`
  // and `TAURI_PUBLIC_API` in this commit, and exactly ONE TYPE name enters with them
  // (`SearchProviderKeyDto`, `TAURI_PUBLIC_API` only — the `AutoGuards`/`Artifact`
  // precedent). They land in the same commit that registers the two commands in
  // `src-tauri/src/lib.rs`, because `scripts/check-commands.sh` reddens a registration
  // with no consumer and a consumer with no registration. The consumer evidence it counts
  // is the two literal `invoke("…")` calls in `./tauri/commands/searchProviders.ts` —
  // never anything here, since this barrel holds no `invoke` at all (the pure-surface
  // assertion in `tauriBarrel.test.ts` is what keeps that true).
  getSearchProviderKeys,
  setSearchProviderKey,
} from "./tauri/commands/searchProviders";

export {
  scratchpadEnsureSession,
  scratchpadClearSession,
  scratchpadPromoteSession,
} from "./tauri/commands/scratchpad";

export {
  listSkills,
  listAgentDefinitionsForSpace,
  listAgentDefinitionReports,
  listSpaceListing,
  listCompletionEntries,
} from "./tauri/commands/catalogs";

export {
  listSkillRemotes,
  installSkillRemote,
  updateSkillRemote,
  removeSkillRemote,
} from "./tauri/commands/skillRemotes";

export {
  respondPermission,
  respondInteractiveRequest,
} from "./tauri/commands/gates";

export {
  attentionArm,
  attentionDisarm,
  playAlertSound,
} from "./tauri/commands/attention";

export {
  externalOpen,
} from "./tauri/commands/external";

export {
  getWindowState,
  // (attention-alert click route, T2) The window raise the alert's body click
  // asks for. No payload, so no arg-key contract to pin beyond the command NAME
  // — which `src/lib/tauri.test.ts` pins to the zero-arg `invoke` form.
  raiseAttentionWindow,
} from "./tauri/commands/window";


export {
  mailListAccounts,
  mailListIdentities,
  mailConnectFastmailOauth,
  mailConnectApiToken,
  mailDisconnectAccount,
  mailSyncNow,
  mailGetSettings,
  mailSaveSettings,
  mailListMailboxes,
  mailListThreads,
  mailGetThread,
  mailSearch,
  mailMutateMessages,
  mailSaveDraft,
  mailGetDraft,
  mailDeleteDraft,
  mailQueueSend,
  mailCancelSend,
  mailListOutbox,
  mailDownloadAttachment,
  mailUploadAttachment,
  mailStartSession,
  mailResumeSession,
  mailListSessions,
  mailSummarizeThread,
  mailTranslateMessage,
  mailCheckPhishing,
  mailQuickDraftReply,
  mailComposeAssist,
  mailCancelComposeAssist,
  mailTestAiWriting,
  mailSnoozeThread,
  mailUnsnoozeThread,
  mailListSnoozes,
  mailListSmartViews,
  mailSaveSmartView,
  mailDeleteSmartView,
  mailListSmartViewThreads,
  mailListClassificationRules,
  mailSaveClassificationRule,
  mailDeleteClassificationRule,
  mailReclassifyThread,
  mailDismissThreadReminder,
  mailPreviewSmartViewQuery,
  mailGenerateSmartView,
  mailSuggestClassificationRules,
  mailReapplyClassificationRules,
} from "./tauri/commands/mail";

export { getGitSummary } from "./tauri/commands/git";
export type { GitDiffStat, GitSummary } from "./tauri/commands/git";

export {
  listenSessionUpdate,
  listenSessionClosed,
  listenSessionStalled,
  listenSessionTitled,
  listenPermissionRequest,
  listenInteractiveRequest,
  listenInteractiveRequestClose,
  listenInteractiveEvent,
  listenSubagentSessionStarted,
  listenSubagentClosed,
  listenWindowState,
  // (attention-alert click route, T2) The alert's body click — the twelfth
  // wrapper in this file, and the reason `ipc/events.ts` now counts twelve
  // Tauri names from here rather than eleven.
  listenAttentionAlertClicked,
  // (attention-alert cue, ADR 0133) The alert's audible cue: Rust emits this
  // when the alert survived the focus drop, and the renderer plays the chosen
  // clip. A RUNTIME value, so it enters both pinned API lists in
  // `tauriBarrel.test.ts`, as the wrapper above does.
  listenAttentionAlertSound,
  listenMailNewMail,
  listenMailSyncUpdated,
  listenMailAccountStatus,
  listenMailOutboxUpdated,
  listenMailDraftReady,
} from "./tauri/events";
