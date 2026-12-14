/**
 * The TypeScript mirror of the Rust IPC surface: every shape the desktop sends
 * or receives over `invoke` / `listen`, declared ONCE.
 *
 * ONE module rather than a type per command module, deliberately: these
 * interfaces CROSS-CUT. `SessionInfo` is the return of `start_session` AND the
 * row shape of `list_sessions`; `AppSettings` is a `save_settings` argument AND
 * a `test_search_provider` argument; `MessageRow` is what `HistoryPage` carries,
 * and `HistoryPage` belongs to the history commands while `MessageRow` is a
 * storage row. Splitting them by subject would file each type next to ONE of its
 * users and force the other to reach across, so the seam is "wire shape" vs
 * "wire action", not "sessions" vs "settings".
 *
 * The three payload types the `listen*` wrappers used to declare inline
 * (`SessionTitledPayload`, `InteractiveRequestClosePayload`,
 * `WindowFrameState`) came here for the same reason — a consumer that handles an
 * event needs the payload type, not the listener.
 *
 * Case conventions on the wire (inherited from the file this was split out of):
 * - command arguments: camelCase here (Tauri maps them to snake_case Rust
 *   parameters),
 * - `SessionInfo` (the `start_session` return value): camelCase
 *   (`sessionId`, `cwd`),
 * - event payloads: camelCase (`sessionId`, `requestId`),
 * - ACP update discriminators: snake_case (`agent_message_chunk`, …).
 */

import type { InteractiveEventName } from "../ipc/events";
// The palette vocabulary, type-only. See `AppSettings.palette` for why the wire
// shape derives from the registry instead of restating it.
import type { PaletteId } from "../palettes";

// ---------------------------------------------------------------------------
// Types mirroring the Rust side
// ---------------------------------------------------------------------------

/** One entry of a config option's `options` list (camelCase). */
export interface SessionConfigSelectOption {
  value: string;
  name: string;
  description?: string | null;
}


/** A group in a config option's `options` list (camelCase). */
export interface SessionConfigSelectGroup {
  name: string;
  options: SessionConfigSelectOption[];
}


/**
 * A session config option the agent advertises (camelCase wire shape).
 * `category` is snake_case per the ACP spec (`"model"`,
 * `"thought_level"`); `type` discriminates the payload shape.
 */
export interface SessionConfigOption {
  id: string;
  name: string;
  description?: string | null;
  category?: string | null;
  type: "select" | "boolean";
  currentValue: string | boolean;
  options?: (SessionConfigSelectOption | SessionConfigSelectGroup)[]; // select kind only
}


/** Return value of the `start_session` command (camelCase). */
export interface SessionInfo {
  sessionId: string;
  cwd: string;
  capabilities: Record<string, unknown>;
  configOptions?: SessionConfigOption[];
  /** The desktop's archived flag (ADR 0016): `true` hides the session from its Space group into the Archived section (the transcript is kept). Always present over IPC. */
  archived: boolean;
  /** The session's generated title (`null`/`undefined` until the naming pass writes one). Auto-generated only — there is no rename affordance yet. */
  title?: string | null;
  /** The session's last known context usage (the `context_usage_update` frame's values — the provider's `input_tokens` vs the model's window). Persisted on the `sessions` row on every frame, so a CLOSED session's context survives (the store drops the entry on close — the row is the source of truth for the stored session's context bar). `undefined` until the first frame. */
  contextUsage?: { used: number; window: number };
  /**
   * The session's provider-reported running cost in USD (issue #105).
   *
   * `null`/`undefined` means no call ever reported a cost — which is NOT the
   * same as `0`, a call that reported a genuine zero (D5, ADR 0082). The
   * renderer prints nothing for the first and `$0.00` for the second.
   *
   * Persisted on the `sessions` row from every `cost_update` frame, so a CLOSED
   * session keeps its figure: the store drops its entry on close, and the row is
   * the source of truth for a stored session. MONEY ONLY — there are no token
   * fields here on purpose (see the plan's fact 3): `SubagentDelegatingCard`'s
   * context-% chain must keep falling through to its own sources.
   *
   * OPTIONAL TS-side, like `title` / `contextUsage`: a required field would
   * break `tsc` at every fixture that builds a `SessionInfo`. It is optional
   * because a row may carry no figure — NOT because the wire withholds the
   * key: the Rust field is `Option<f64>` with `#[serde(default)]` and no
   * `skip_serializing_if`, so a `None` column arrives as `"costUsd": null`
   * (PRESENT AND NULL). Read the value, never the key's presence: both `null`
   * and a missing key mean "no figure" to `sessionFieldOf`.
   */
  costUsd?: number | null;
}


/** A space bookkeeping row (camelCase over IPC). */
export interface SpaceRow {
  path: string;
  createdAt: number;
  lastOpenedAt: number;
  /** Whether the space is trusted (permission prompts for gated tools are auto-approved). */
  trusted: boolean;
}


/**
 * ONE CARD as the composer's `#` **Task Mention** catalog carries it — the six
 * fields the picker and the `<taskmention>` block need, and NOT a [`TaskRow`].
 *
 * WHY A NARROWED ROW rather than the board's `TaskRow` / `TaskCardView`: the
 * catalog is read out of `useTasks.getState().boardsBySpace[spacePath]`, whose
 * `TaskRow.tags` is the WIRE shape (comma-JOINED, `""` for no tags) while the
 * picker filters a TAG LIST and the block interpolates `tags="a, b"`. Splitting
 * the string is a catalog concern (`hooks/useMentionCatalogs`' `toTaskMentionEntry`)
 * and doing it once, at the catalog boundary, keeps the join/split pair from
 * being re-derived at three call sites — and keeps this type from quietly
 * becoming "TaskRow with one field renamed", which is how a wire type and a view
 * type drift into each other.
 *
 * `body` is nullable exactly as `TaskRow.body` is: a card with no prose has NO
 * body, and the block's empty element body is the truth (the title is not
 * echoed into it — `taskPrompt.taskBlock`'s rule, restated for the mention).
 *
 * DELIBERATELY NOT A WIRE TYPE: no Rust struct mirrors it and `get_board` never
 * answers one, so it enters `lib/tauri.ts`'s type-only list without entering
 * `TAURI_RUNTIME_API`. It is a CLIENT-side shape living beside the wire shapes,
 * on the `SpaceCheck` / `TaskBadge` precedent (a TS-only type in this file is
 * already the norm — see `TaskBadge`, `SessionRecency`).
 */
export interface TaskMentionEntry {
  /** The `tsk_<uuid>` key — resolved globally, never the `number` (ADR 0090). */
  id: string;
  /** The per-Space, 1-based label: `T12` to a person, `t12` as a mention token. */
  number: number;
  title: string;
  /** The card's tags, SPLIT — `TaskRow.tags`' comma-joined form parsed at the
   *  catalog boundary. Empty for a card with no tags. */
  tags: string[];
  /** The card's current Stage slug — the column a mention names. */
  stageSlug: string;
  /** The card's prose, `null` when it has none. */
  body: string | null;
}


/** The folder-check result (camelCase over IPC). */
export interface SpaceCheck {
  canonicalPath: string;
  isSpace: boolean;
}


/**
 * One board column (camelCase over IPC). A slug is unique WITHIN a Space, so two
 * Spaces can both have a `doing` column carrying a different `onEnter`.
 *
 * NAMING: this is the TS half of a deliberately asymmetric mirror (ADR 0115). The Rust struct is
 * `pub struct StageRow` (`src-tauri/src/storage/db.rs`) and KEEPS that name — the type name never
 * crosses the wire (`#[serde(rename_all = "camelCase")]` renames fields only, and there is no
 * bindings generator), so TS `StageDto` ↔ Rust `StageRow` is correct, not a drift to fix. Grep
 * `StageRow` on the Rust side to find it. `StageRow` in `src/components/` is now the COMPONENT.
 */
export interface StageDto {
  spacePath: string;
  slug: string;
  label: string;
  sortOrder: number;
  /**
   * What entering this column does to the card's Session (spec §5): `none` does
   * nothing, `compact` asks for a handoff summary first, `fresh` means the stage
   * expects a new Session (v1 returns the value; nothing acts on `fresh` yet).
   * A STRING union, not a Rust enum — the value is per-Space data in a column,
   * so a Space can be retuned without a schema change.
   */
  onEnter: "none" | "compact" | "fresh";
  /**
   * The Skill a Session started from this column loads — the `$name` the launch
   * prompt carries (ADR 0098). `null` means the column launches nothing, which is
   * the state every pre-#179 column is in.
   *
   * A SECOND column beside `onEnter`, deliberately: `onEnter`'s value is rendered
   * RAW as this column's header chip, so a composite `"fresh:discuss"` would print
   * as a label — and the two are orthogonal, since a column can compact AND carry
   * a Skill. Note `onEnter: "fresh"` stays inert (ADR 0098's Consequence): this is
   * the mechanism that actually starts a Session.
   */
  onEnterSkill: string | null;
  /**
   * The destinations a Task in this column may go to, in button-render order
   * (ADR 0099). `null` means UNCONFIGURED — unconstrained, so the renderer falls
   * back to the column at `sortOrder + 1`. An empty array is a DIFFERENT answer:
   * configured, and leading nowhere. Do not collapse the two.
   *
   * `null` is also what a value that is not a JSON array reads as: the reader is
   * lenient on purpose, so one foreign cell can never blank the board (spec §3).
   * Only `setStageNext` writes this, and it validates every slug first.
   */
  nextSlugs: string[] | null;
  /** The per-column **auto-advance** flag (the workflow-graph work): ON means a card
   *  LAUNCHED on this column advances itself when its Session settles, instead of
   *  waiting for a person to drag it.
   *
   *  REQUIRED and not optional, and the column says so: `stages.auto` is
   *  `INTEGER NOT NULL DEFAULT 0`, so the Rust `StageRow` maps it to a plain `bool`
   *  and EVERY row carries it — there is no third state for absence to mean, and an
   *  optional `auto?:` would compile against a fixture that never sets it and then
   *  render a Switch whose state the wire never agreed to.
   *
   *  The stored default is OFF, and that is the compatibility story rather than a
   *  preference (the `spaces.board_strict` precedent one table over): adding the
   *  capability must not make an existing board advance anything. Nothing acts on it
   *  yet — the runtime that auto-advances is the task after the editor that sets it. */
  auto: boolean;
  /** Extra prompt text prepended **before** this column's Skill launch — the
   *  per-column half of "what this column says when it starts a Session", beside
   *  `onEnterSkill`'s "which Skill it loads" (ADR 0098 makes that column the sole
   *  authority for the Skill; this one says what surrounds it).
   *
   *  `null` means NO extra prompt, and it is the ONLY spelling of that: the column
   *  carries no SQL `DEFAULT`, so an upgraded database gains NULL rather than a
   *  second, equivalent empty-string state. The launcher prepends the text verbatim,
   *  so `null` and `""` both contribute nothing to a launch — but they are NOT the
   *  same stored state, since `set_stage_prompt_prefix` answers `""` back as a VALUE
   *  a person typed and keeps NULL as the only clear. This UI therefore writes
   *  **`null`** on clear, exactly as `onEnterSkill` does (one rule for both nullable
   *  text fields on this row, so a clear is never spelled two ways).
   *
   *  Stored RAW: nothing trims, templates or interprets it. */
  promptPrefix: string | null;
  /** This column's node X on the Workflows canvas, in canvas coordinates — the
   *  **hand-arranged** layout, so a node a person dragged stays where they put it.
   *
   *  `null` means NEVER HAND-ARRANGED and it is the ONLY spelling of that: the
   *  column carries no SQL `DEFAULT`, so an upgraded database gains `null` rather
   *  than a second, equivalent "at the origin" state. `0` is a coordinate someone
   *  **placed**; the canvas must not read it as absence, or every node a person
   *  pinned to the left edge silently returns to dagre's computed layout.
   *
   *  READ AS A PAIR with `positionY`. A node is a BOX, so half a coordinate is a
   *  lie about where a box is — the write takes both together
   *  (`setStagePosition`), the command refuses a half pair, and the storage verb's
   *  type has no spelling for one. A reader that finds half a pair (only possible
   *  via a writer that bypassed both) may treat the node as unpositioned.
   *
   *  **OPTIONAL, and that is a deliberate departure from `auto`'s and
   *  `promptPrefix`'s REQUIRED-ness next door.** The argument beside those two is
   *  right and this field does not inherit it: making a field required is worth
   *  its cost when absence would render something WRONG (`auto?:` compiles against
   *  a fixture that never sets it and then paints a Switch in a state the wire
   *  never agreed to). Here absence and `null` mean the SAME thing to the only
   *  reader — "dagre lays this node out" — so a fixture that omits the field
   *  degrades to the correct behaviour instead of a confident wrong one. The
   *  concrete cost of required-ness was measured at this commit, not argued:
   *  `positionX: number | null` reddens `tsc` in **18 files** (20 sites) that this
   *  change may not touch, because the Workflows canvas and the board's tests are
   *  being edited elsewhere on this branch. Tightening it to required is the
   *  follow-up's to do alongside those fixtures, in one commit that can update all
   *  eighteen. */
  positionX?: number | null;
  /** This column's node Y on the Workflows canvas — see `positionX` for the pair's
   *  semantics, which are identical, and for why both are optional. */
  positionY?: number | null;
  /**
   * The **label of each edge** out of this column, **POSITIONAL to `nextSlugs`**:
   * index `i` of this array names the edge at index `i` of `nextSlugs`, so
   * `nextSlugs: ["research","approved"]` with `nextOutcomes: ["ok","fail"]` means
   * "goes to research on `ok`, to approved on `fail`". A `null` ELEMENT means that
   * one edge carries no label — the position is the meaning, which is why the
   * element type is `(string | null)` and not `string`: a partially-labelled graph
   * is a real configuration and `[null,"ok"]` must not degrade to "unlabelled".
   *
   * A SECOND column beside `nextSlugs` and not a wider `nextSlugs`, and that is the
   * safety argument rather than a style choice. `nextSlugs`'s decoder is lenient and
   * its documented failure mode is `null`, which ADR 0099 defines as
   * **unconfigured, unconstrained** — so an object array parked inside `nextSlugs`
   * would parse as NO GRAPH AT ALL and the Strict move gate would skip on every
   * existing board. Two columns, two decoders, and the two `null`s ("unconstrained"
   * versus "unlabelled") can never merge into one.
   *
   * `null` means no edge out of here carries a label, so selection falls back to the
   * HEAD of `nextSlugs` — exactly the behaviour before this field existed. The column
   * has no SQL `DEFAULT` and is never backfilled, so an upgrade adds the capability
   * and does not use it.
   *
   * **OPTIONAL, on `positionX`'s precedent two fields up and for the same measured
   * reason.** Absence and `null` mean the SAME thing to the only reader — "no edge is
   * labelled, take the head" — so a fixture that omits the field degrades to the
   * correct behaviour instead of a confident wrong one, which is the test `positionX`
   * passes and `auto` fails. And the cost of required-ness here is LARGER than the
   * eighteen files `positionX` measured: **31 files** in `src/` hold a `nextSlugs:`
   * literal that constructs a stage row, so a required `nextOutcomes` is a 31-file
   * `tsc` failure buying nothing this change can use. Tightening it is a follow-up's,
   * in one commit that can update all thirty-one. */
  nextOutcomes?: (string | null)[] | null;
}


/**
 * One Space's **auto-chain guards** (camelCase over IPC) — the bound a chain of
 * auto-advancing columns may run to, and spend, before it stops.
 *
 * `null` on either field means NOT CONFIGURED, and not-configured is NOT unlimited:
 * it falls back to a SHIPPED DEFAULT, `DEFAULT_AUTO_MAX_STEPS` and
 * `DEFAULT_AUTO_CEILING_USD` (`src-tauri/src/storage/db/auto_guards.rs`). Their VALUES
 * are deliberately not restated here — a number copied into the mirror is a number
 * that can drift from the one the runtime applies, and the caption that shows the
 * fallback points at the constants instead. A Space whose owner never opened the
 * guard editor is therefore still BOUNDED, which is the whole reason the fallback
 * lives in code rather than as a SQL `DEFAULT`: the column's `NULL` has to stay
 * meaningful, so "unset" and "set to the same number" remain different answers.
 *
 * Which makes `0` a third answer, not a clear: `maxSteps: 0` / `ceilingUsd: 0` mean
 * "this Space's bound is zero" (no auto-chaining / no spend), a value a person chose.
 * `setAutoGuards` takes `null` to clear and `0` to bind, and the two never meet —
 * ADR 0082's `NULL` ≠ `0.0` discipline applied to the thing it exists to bound.
 */
export interface AutoGuards {
  /** How many auto-advances ONE chain may take. `null` = not configured →
   *  `DEFAULT_AUTO_MAX_STEPS`. */
  maxSteps: number | null;
  /** How much ONE chain may spend, in USD. `null` = not configured →
   *  `DEFAULT_AUTO_CEILING_USD`. Counts `sessions.cost_usd`, whose `NULL` means
   *  "no Session ever reported a figure" and not "it was free" (ADR 0082), so a
   *  chain of unreported costs cannot be seen by this bound. */
  ceilingUsd: number | null;
}


/**
 * One auto-advance chain's record (camelCase over IPC) — when it opened, when it
 * stopped, how many steps it took and what it cost. The mirror of the Rust
 * `WorkflowRunRow` (`src-tauri/src/storage/db/workflow_runs.rs`), which serialises
 * EXACTLY these eight keys; the shape is pinned from the Rust side by
 * `commands::tasks::tests::workflows::
 * the_run_row_serialises_with_the_camel_case_keys_the_ts_mirror_declares`.
 *
 * This is RUN BOOKKEEPING, not board state: no store slice holds it and no
 * component renders it today. Its only caller is the auto-advance runtime, which
 * counts a chain against the two guards `AutoGuards` reads by asking this table how
 * far the chain has already gone and what it has already spent.
 *
 * `finishedAt` is the open/closed discriminator and `null` means OPEN — at most ONE
 * row per Task may be in that state, which is what makes "the open run" a definite
 * description rather than a hopeful one.
 *
 * `costUsd` is `number | null` and that `null` is LOAD-BEARING, not a nullable
 * column wearing a type. `null` means NO model call in this chain ever reported a
 * figure. `0.0` means a figure WAS reported and it was zero. The two are not
 * interchangeable and the difference is the whole reason the ceiling can be trusted
 * or must not be: a USD ceiling summed over `null` costs reads as FREE, because
 * there is nothing to add and nothing to compare — so a chain whose Sessions never
 * reported can run to its STEP bound believing it has spent nothing. The Rust side
 * defends the distinction in the write, not just in the type: a naive
 * `cost_usd = cost_usd + x` would freeze the column at `NULL` forever the moment a
 * chain's FIRST step reported nothing (`NULL + x` is `NULL` in SQL), which is why
 * `workflowRunStep`'s `null` delta does not mention the column at all and its
 * numeric delta goes through `COALESCE(cost_usd, 0.0) + x`. That behaviour is pinned
 * by `storage/db/tests/workflow_runs.rs::
 * workflow_run_step_keeps_cost_null_until_the_first_figure_and_adds_after`; what
 * lives here is the consequence for a reader — **a `null` `costUsd` is not evidence
 * a chain was cheap, and a bound that treats it as such is a guard that fails
 * open.** The step bound is what actually stops such a chain, which is the same
 * weakness `AutoChainGuards`' caption states to a person.
 *
 * A missing key would be worse than either value: `undefined > ceilingUsd` is
 * `false` in JavaScript, so a serialisation that dropped `costUsd` instead of
 * writing `null` would read as "under the ceiling" for every chain. That is why the
 * Rust test above asserts the key is PRESENT and `null`, not merely that it is
 * falsy.
 */
export interface WorkflowRunRow {
  /** The minted id (`wfr_…`), the primary key. */
  id: string;
  /** The Space the card lives in — stored so a run is readable without joining
   *  through a `tasks` row a `delete_space` could take with it. */
  spacePath: string;
  /** The card the chain advanced. The GLOBAL key, and the only one the open read
   *  and the close both need. */
  taskId: string;
  /** Unix ms, stamped when the chain opened. */
  startedAt: number;
  /** Unix ms, stamped when it stopped. `null` = the chain is OPEN. */
  finishedAt: number | null;
  /** How many auto-advances this chain has taken. A plain counter, never `null` —
   *  the step bound compares against this figure. */
  steps: number;
  /** The running figure in USD. See the header: `null` is "nothing was ever
   *  reported" and is NOT `0`. */
  costUsd: number | null;
  /** Why the chain stopped, as its writer spelled it — stored verbatim, never
   *  normalised, and never rewritten by a later close. `null` while the run is open.
   *
   *  THE SPELLINGS ARE CITED, NOT ENUMERATED, and that is deliberate: the list that
   *  used to sit here named `"steps"` and `"ceiling"`, and NOTHING emits either one.
   *  A list retyped into prose is a list that drifts, so what the column legitimately
   *  holds is cited to its owning symbol instead: a `ChainStop` spelling (the
   *  `ChainStop` union below mirrors the Rust `ChainStop::as_str()` that owns those
   *  four), the literal `"manual"` (a person's column took the card over), the
   *  literal `"interrupted"` (a chain a process restart orphaned — stamped by Rust's
   *  `Db::open`, never from this side), or a verbatim `StopReason` (`"cancelled"`, …)
   *  for a turn that never finished. `workflowRunClose`'s doc states the same
   *  vocabulary from the call side; cite it, do not re-spell it. */
  stopReason: string | null;
}


/**
 * Why an auto-chain stopped — the mirror of the Rust `ChainStop`
 * (`src-tauri/src/storage/db/workflow_runs.rs`), whose `#[serde(rename_all =
 * "snake_case")]` is what makes these four strings the wire spelling.
 *
 * THE VOCABULARY IS SHARED with `workflowRunClose`'s `stopReason` argument: a run's
 * narrative and the verdict that produced it are spelled from ONE list, so a person
 * reading a closed chain's reason can match it to the bound that produced it. That
 * is the reason this union covers four values while `workflowRunStep` only ever
 * answers two of them:
 *
 *   - `"max_steps"` and `"cost_ceiling"` come FROM the verdict — Rust computed them,
 *     because they are measured against bounds whose fallbacks live in Rust.
 *   - `"no_next_stage"` and `"launch_refused"` are ones the settle-handler PASSES to
 *     `workflowRunClose`. The database cannot see the board slice, so it cannot know
 *     a column had no next column; and it cannot know a launch was refused, because
 *     the launch happens on this side. They are named here so the second half of the
 *     vocabulary is not invented at the call site — a hand-typed `"no_next"` in one
 *     file and `"no_next_stage"` in another is two reasons for one event, and the
 *     board's chain history would read as though chains stopped for more reasons than
 *     they did.
 *
 * The four spellings are frozen on the Rust side by
 * `storage::db::tests::workflow_runs::the_chain_stop_spellings_are_frozen`, and the
 * verdict's wire form (the string, not the Rust variant name) by
 * `commands::tasks::tests::workflows::
 * the_verdict_serialises_with_the_camel_case_keys_the_ts_mirror_declares`.
 */
export type ChainStop =
  | "no_next_stage"
  | "max_steps"
  | "cost_ceiling"
  | "launch_refused";

/**
 * The answer `workflowRunStep` gives: the run after the write, and whether the
 * chain may take another step. The mirror of the Rust `AdvanceVerdict`
 * (`src-tauri/src/storage/db/workflow_runs.rs`), which serialises EXACTLY these five
 * keys — pinned by `commands::tasks::tests::workflows::
 * the_verdict_serialises_with_the_camel_case_keys_the_ts_mirror_declares`.
 *
 * WHY A VERDICT CROSSES THE WIRE INSTEAD OF A ROW. `workflowRunStep` used to answer
 * the `WorkflowRunRow` and leave "is this chain over budget?" to the caller. That
 * question needs four numbers: the Space's configured step bound and ceiling, and the
 * SHIPPED FALLBACKS that apply when the Space configured neither. The fallbacks are
 * Rust-only ON PURPOSE — `AutoGuards`' own doc explains why their values are not
 * restated in this file — so a TypeScript caller could not answer the question
 * without copying a policy number across the wire, and a copied number is one that
 * drifts. The decision is therefore made in Rust, beside the constants it reads, and
 * the settle-handler OBEYS it. `advance` is the only field it must obey.
 *
 * `maxSteps` and `ceilingUsd` are the EFFECTIVE values the decision was measured
 * against, and they are not redundant with `advance`: they are what lets the handler
 * write a true sentence — "this chain hit its 20-step bound", not "this chain hit its
 * bound" — about numbers it does not hold. A caller given only `advance: false` can
 * say a chain stopped and nothing about why, which is the difference between a board
 * that explains itself and one that stalls silently.
 *
 * THE ONE LIMITATION TO STATE RATHER THAN DISCOVER, and the reason `ceilingUsd` is on
 * the verdict at all: the ceiling is compared against the run's `costUsd`, and
 * `WorkflowRunRow`'s doc above explains why a `null` cost cannot be treated as a zero.
 * It cannot be treated as a zero HERE either, so **a chain whose Sessions never
 * reported a figure cannot trip its ceiling — not even a $0.00 one.** That is a real
 * limitation (ADR 0082's caveat, applied at the place it bites), it is pinned by
 * `storage::db::tests::workflow_runs::a_chain_that_never_reports_a_cost_cannot_trip_the_ceiling`,
 * and this field is how the handler can say "the ceiling is $10, but a chain that
 * never reports a cost is only bounded by its steps" instead of implying the money
 * guard did work it cannot do. `ceilingUsd: null` would mean "no ceiling configured",
 * which under the shipped fallback no existing Space means — so treat `null` here as
 * the absence of a bound, and NOT as a zero.
 */
export interface AdvanceVerdict {
  /** The run as it is AFTER this step — the row `workflowRunStep` used to be its
   *  whole answer. The step that trips a bound is still WRITTEN, so `run.steps` is
   *  the chain's real length and not its length minus one. */
  run: WorkflowRunRow;
  /** May the chain take another step? `false` is not a failure: it means close the
   *  run (with `stop` as the reason) and stop launching. */
  advance: boolean;
  /** Why not, when `advance` is `false`; `null` when it is `true`. PRESENT and
   *  `null` on the advancing arm — the handler branches on this key, so an absent
   *  one and a `null` one must not be two different states. */
  stop: ChainStop | null;
  /** The EFFECTIVE step bound: the Space's `maxSteps`, or the shipped fallback.
   *  Never `null` — an unset Space is BOUNDED, not unlimited. */
  maxSteps: number;
  /** The EFFECTIVE ceiling in USD: the Space's `ceilingUsd`, or the shipped
   *  fallback. See the header for what this field is for and for the `null` cost
   *  case it exists to announce. */
  ceilingUsd: number | null;
}


/**
 * What one Session's `markDone` claim ANSWERS with: whether its card advances, where
 * to, and the numbers the decision was measured against. The mirror of the Rust
 * `AdvanceAdvice` (`src-tauri/src/storage/db/advise.rs`), which serialises EXACTLY
 * these ten keys — pinned by
 * `agent::host_tools::tests::shape::every_details_payload_key_set_matches_the_frozen_frontend_fixtures`.
 *
 * TWO DOORS, ONE ANSWER. The same Rust function answers the model's `mark_done` tool
 * call (where the payload rides `rawOutput.details.advanceAdvice`) and the settle
 * fallback's `workflowAdvanceAdvice` call. That is the point: a claim and a fallback
 * that derived the answer separately would eventually disagree about the same card.
 *
 * WHY THE DECISION IS IN RATHER THAN DERIVED HERE, stated once because the whole
 * architecture follows from it: at settle time the renderer CANNOT answer "did this
 * Session claim?". `beginTurn` withdraws the claimant, the ready-mark feed drops
 * anything older than the last clear (a `markDone` that lands MID-turn CAN now be
 * painted before the turn settles — the tick-triggered `refresh` is dispatched AFTER
 * the ready-fence was raised, so its ticket is the current one; `store/interactive.ts`
 * owns that argument and it is not restated here), there is no board slice at all in
 * the chain's primary case, and `ready` is not in `SESSION_COLUMNS` with `SessionRow`
 * crates.io-pinned. Rust answers it because `sessions.ready` is its own column — and it
 * answers it from the DATABASE rather than the slice, which is the defect that left
 * `workflow_runs` holding zero rows against 456 Sessions in a week.
 *
 * `advance` is the only field a caller must obey. `reason` is what it writes its
 * sentence from. `alreadyLaunched` is the discriminator for the close/no-close rule —
 * "close the run only when the chain ends here" — and it CANNOT be folded into
 * `reason`, because `cost_ceiling` and `already_advanced` are mutually exclusive
 * answers from one call and a ceiling stop on a link that already launched must NOT
 * close the run (closing resets `costUsd` to `null` on the next run, and a null cost
 * can never trip a ceiling, so the close would hand the chain a fresh allowance).
 *
 * `maxSteps` and `ceilingUsd` are the EFFECTIVE values, for the same reason
 * {@link AdvanceVerdict} carries them: the fallback bounds are Rust-only on purpose and
 * must not be copied here. They are `null` on exactly ONE arm — `"unlinked"`, where the
 * Session owns no card, so no Space was resolved and there is no bound to quote. A
 * `null` there is NOT a zero and NOT "unlimited": it is "no figure exists to say".
 */
export interface AdvanceAdvice {
  /** May the card advance to {@link AdvanceAdvice.destination}? `false` is not a
   *  failure — it says nothing moved, and `reason` says why. */
  advance: boolean;
  /** The bound that stopped the chain, when one did. Shares {@link ChainStop}'s
   *  vocabulary with `workflowRunClose`'s `stopReason`.
   *
   *  PRESENT and `null` on every other arm — and unlike `AdvanceVerdict`, a `null`
   *  HERE does NOT mean `advance: true`: the Session-shaped refusals (`unlinked`,
   *  `unclaimed`, `not_automatic`, `already_advanced`) have no spelling in the chain-stop
   *  vocabulary and are told by `reason` alone. Branch on `reason`, not on this. */
  stop: ChainStop | null;
  /** The destination column, WHOLE — `slug`, `label`, `onEnterSkill` and
   *  `promptPrefix` all from this ONE row, which is ADR 0098's rule that the Skill a
   *  Session loads, the label a sentence names and the prompt it prepends cannot
   *  disagree about which column was meant. `null` exactly when `advance` is `false`.
   *
   *  This is what lets the launch work with NO board mounted: the row carries everything
   *  `launchTaskSession` needs, so the advice-driven arm never has to resolve a slug
   *  against `boardsBySpace`. */
  destination: StageDto | null;
  /** What happened. One of: `"advanced"`, `"advanced_unnamed_edge"` (the caller named
   *  an edge this board does not have, so the head fired instead), `"not_automatic"`,
   *  `"already_advanced"`, `"unclaimed"`, `"unlinked"`, `"no_next_stage"`,
   *  `"max_steps"`, `"cost_ceiling"`.
   *
   *  FROZEN, and Task 4 branches on it: `"already_advanced"` is a SILENT no-op (no
   *  `stopChain`, no close, no transcript line) while every other refusal closes and
   *  speaks. A spelling that drifts is a spend bound failing open. */
  reason: string;
  /** The EFFECTIVE step bound. `null` ONLY on `"unlinked"` — see the header. */
  maxSteps: number | null;
  /** The EFFECTIVE ceiling in USD. `null` means "no ceiling figure exists to quote":
   *  either none is configured, or `"unlinked"` resolved no Space. Do NOT render it as
   *  `$0.00` and do NOT treat it as unlimited. */
  ceilingUsd: number | null;
  /** The card this Session owns — an input to the launch, which the claim path cannot
   *  derive because it holds only a `sessionId`. `null` on `"unlinked"`. */
  taskId: string | null;
  /** The Space that card lives in, for the same reason. `null` on `"unlinked"`. */
  spacePath: string | null;
  /** Has a link row already been written for this card at the destination this claim
   *  resolves to? Read-only, and computed BEFORE the ceiling comparison, so a
   *  ceiling-tripped answer still carries it.
   *
   *  The mechanical test for "close the run only when the chain ends here": a `true`
   *  here means the link is owned by someone else's launch and the run must stay OPEN. */
  alreadyLaunched: boolean;
  /** Does arriving at {@link AdvanceAdvice.destination} start a Session? `false` for
   *  exactly ONE destination — the **Archive stage** (`ARCHIVE_STAGE_SLUG`,
   *  `src/lib/archiveStage.ts`, ADR 0124): a card can land there through the Auto-chain,
   *  but a column whose whole meaning is "this is finished" must not answer by starting
   *  work on it. `true` for every other column, so this changes nothing for a board with
   *  no Archive edge.
   *
   *  DERIVED IN RUST from the destination row (`is_archive_slug(&dest.slug)`, arm 7 — the
   *  only arm that HAS a destination) and NOT re-derived here by comparing slugs:
   *  `advise.rs`'s header records what a second decider costs — `workflow_runs` held 0
   *  rows against 456 Sessions created in a week.
   *
   *  READ IT ALONGSIDE `advance`, NEVER AS A CHAIN-STOP SIGNAL. It is `false` on every
   *  refusal, because a refusal has no destination to arrive at, and it stays `false`
   *  even when the column the Session was LAUNCHED in is the Archive — the field answers
   *  only about the destination. `advance` remains the only field a caller obeys.
   *
   *  REQUIRED, never optional, for the reason every sibling here carries it: an optional
   *  field compiles against every fixture in the repo and then does the wrong thing when
   *  real data arrives — and here the wrong thing is launching a Session inside the
   *  Archive. Rust twin: `pub starts_nothing: bool` in the `AdvanceAdvice` of
   *  `src-tauri/src/storage/db/rows.rs`. */
  startsNothing: boolean;
}

/**
 * One board card (camelCase over IPC).
 *
 * `id` (`tsk_<uuid>`) is the KEY and resolves globally; `number` is the label a
 * person says out loud ("move T3 to doing") and is per-Space — so a bare integer
 * is meaningless without the Space (ADR 0090). They are never interchangeable.
 */
export interface TaskRow {
  id: string;
  spacePath: string;
  /** The per-Space, 1-based label. Never reused after a delete. */
  number: number;
  title: string;
  body: string | null;
  /** The spec document this card cites — a nullable path, NOT the card itself (ADR 0090). */
  specPath: string | null;
  stageSlug: string;
  /** Within-column position. A human concern: no tool verb writes it (spec §3). */
  sortOrder: number;
  createdAt: number;
  updatedAt: number;
  /** Is this card in the **Archive stage** (ADR 0124)?
   *
   *  DERIVED IN THE READ, never stored and never written: it is the SQL expression
   *  `(stage_slug = 'archive') AS archived` — the eleventh entry of `TASK_COLUMNS` in
   *  `src-tauri/src/storage/db/rows.rs`, whose own twin test
   *  (`the_derived_archived_expression_and_the_slug_const_agree`) compares it against
   *  `ARCHIVE_SLUG` by VALUE. That is why it needs no column, no migration and no
   *  `include_archived` argument: the answer is already in the row, so EVERY card
   *  answer carries it and a model reading the board tells an archived card from a live
   *  one without asking for the card.
   *
   *  REQUIRED, never optional, and this is the field where the rule bites hardest: an
   *  absent `archived` on a card sitting in the Archive renders a LIVE card — the
   *  silent-green shape `types.ts` documents at its `positionX`/`nextOutcomes`
   *  precedent, where optionality was chosen only because absence and `null` mean the
   *  same thing to the only reader. Here they do not.
   *
   *  LAST, in both languages: it matches the Rust field order and the SQL expression
   *  appended last, and `the task card view wire keys are frozen (mirror of the Rust
   *  pin)` in `src/store/tasks.test.ts` pins DECLARATION order, so a name added anywhere
   *  but the end reddens that file. Rust twin: `pub archived: bool`. */
  archived: boolean;
  /** The card's tags, comma-joined in insertion order — the PARSED form of the
   *  nullable `tasks.tags` column, possibly EMPTY (`""` for a card with no tags).
   *
   *  A plain `string` and NOT `string | null`, and that is deliberate: the column
   *  is NULL for an empty list, but the storage layer publishes the PARSED form as a
   *  plain `String`, so the TS side needs no null check. An optional field here would
   *  compile against every fixture and render nothing when real data arrives — the
   *  silent-green shape `archived`'s doc above names.
   *
   *  LAST, for the same reason `archived` is: the Rust field order and the
   *  `TASK_COLUMNS` column both append it, and the declaration-order pin in
   *  `src/store/tasks.test.ts` reddens on a name added anywhere but the end. Rust
   *  twin: `pub tags: String` in `src-tauri/src/storage/db/rows.rs`. Grammar and
   *  encoding live in `src-tauri/src/storage/db/tags.rs` — a tag is a KEY, so
   *  writes refuse and never clean. */
  tags: string;
}

/** One recorded per-Space Task Assistant sidecar session. */
export interface TaskAssistantSessionRecord {
  sessionId: string;
  spacePath: string;
  createdAt: number;
  title: string | null;
}

/** One recorded **Chat** session (ADR 0135) — the third narrowed session tenant's
 *  marker row, joined with any generated title.
 *
 *  Deliberately WITHOUT a `spacePath`, and that absence is the shape of the answer: a
 *  Task Assistant session runs IN a Space, so the Space is what lists it, while a Chat
 *  session runs in its own private `chat-workspace/` directory and belongs to no Space.
 *  `chat_list_sessions` is therefore app-wide, like `taskNumbers`, and takes no argument.
 *
 *  Rust twin: `pub struct ChatSessionRecord` (`storage/db/chat_sessions.rs`),
 *  `#[serde(rename_all = "camelCase")]`, declaration order `session_id`, `created_at`,
 *  `title`, `archived` — mirrored here in the same order. `title` is nullable because
 *  the read LEFT JOINs `sessions` (the marker is the durable fact, the title the
 *  decoration). */
export interface ChatSessionRecord {
  sessionId: string;
  createdAt: number;
  title: string | null;
  archived: boolean;
}


/** A card's Session link: which Session the card owns, and the stage it was in
 *  when linked (so a later drag knows which stage to compact from). */
export interface TaskSessionRow {
  taskId: string;
  sessionId: string;
  stageSlug: string | null;
}


/** One **Session**'s **Task badge** (camelCase over IPC): the per-Space `tasks.number` of
 *  the most recently LINKED Task that still resolves, plus the **Stage** it was in when
 *  that link was made. ONE row per Session at most.
 *
 *  ABSENT — not `null` — when the Session has no link or its Task is gone: the Rust read
 *  INNER JOINs `tasks`, so there is no row to send. That is why the frontend map is a
 *  `Record` whose missing key is the whole negative answer, and why nothing here spells
 *  `number | null`: an absent key and a real number must never be collapsible, the same
 *  rule ADR 0082 holds for cost. */
export interface TaskNumberRow {
  sessionId: string;
  /** `tasks.number` — the per-Space label a person says out loud, NEVER the `tsk_` key. */
  taskNumber: number;
  /** The FROZEN lane: `task_sessions.stage_slug`, the **Stage** the card was in when this
   *  Session was linked — NOT where the card sits now (spec D12). Nullable because the
   *  column is. A later drag does not change it, and that is the point. */
  stageSlug: string | null;
}

/** What a **Task badge** renders: the number and the frozen lane, already paired. The
 *  badge takes ONE prop so a caller cannot pass a number and forget the lane, and the
 *  store map is `Record<string, TaskBadge>` rather than two parallel maps. */
export interface TaskBadge {
  number: number;
  stageSlug: string | null;
}


/** One named **Task artifact** (spec §1, ADR 0100): a markdown document owned by
 *  a Task, stored as a row of `task_artifacts`. The TS mirror of Rust's
 *  `Artifact` (`src-tauri/src/storage/db.rs`).
 *
 *  `PRIMARY KEY (task_id, key)` — ONE row per key, ever, so a Task can never hold
 *  two `spec`s and there is no "find and replace" path. The content lives IN the
 *  database because the alternative dies on ship: `docs/roadmap/` is gitignored,
 *  its untracked files are unrecoverable, and the `finish` skill deletes the plan
 *  family when the work succeeds (ADR 0100).
 *
 *  This is the ONLY shape that carries artifact content across the wire, and it
 *  arrives from a single-artifact read (`getArtifact`) — never from the board,
 *  which carries [`TaskCardView.artifactKeys`] alone. */
export interface Artifact {
  /** The owning card — one half of the composite primary key. */
  taskId: string;
  /** The other half. A free-form slug, `[a-z0-9][a-z0-9-]{0,39}`, enforced in
   *  `Db::write_artifact` on the Rust side ("THE ONE OWNER") for every door to
   *  `task_artifacts` — not in the command layer, and never in the schema. */
  key: string;
  /** The document. */
  markdown: string;
  /** Unix ms. Set by the FIRST write and never touched again. */
  createdAt: number;
  /** Unix ms. Set by EVERY write — the artifact's last touch. */
  updatedAt: number;
}


/** What `writeArtifact` answers with: identity + the fresh stamp + the byte size,
 *  and NEVER the markdown (the caller just sent it). The TS mirror of Rust's
 *  `ArtifactMeta`.
 *
 *  Refusals write NOTHING and carry their own wire kinds: `bad_artifact_key`
 *  (a key outside the grammar, naming the key and the rule), `artifact_too_large`
 *  (over 256 KB, naming the limit AND the size, plus `size`/`max` envelope keys)
 *  and `not_found` (a Task that does not exist — there is no FK to catch a
 *  dangling id, so this layer refuses it). */
export interface ArtifactMeta {
  key: string;
  updatedAt: number;
  /** The UTF-8 BYTE length stored, so a caller near the cap can see how close. */
  bytes: number;
}


/** One board card plus what the board read knows about its Sessions (issue #174).
 *
 * The TS mirror of Rust's `TaskCardView` (`src-tauri/src/storage/db/rows.rs`), which
 * is what `get_board` puts in `StageWithTasks.tasks`. The SIX keys
 * (`task`/`sessions`/`costUsd`/`artifactKeys`/`ready`/`readySessions`) and the eleven
 * inside `task` are frozen TWICE: by `the_task_card_view_wire_keys_are_frozen` in
 * `src-tauri/src/storage/db/tests/rows.rs`, and by its mirror
 * `the task card view wire keys are frozen (mirror of the Rust pin)` in
 * `src/store/tasks.test.ts`. Both spell the same list, so a rename in either
 * language reddens one of them — this repo holds no automated Rust↔TS shape check.
 *
 * (This paragraph used to say FIVE keys and cite `storage/db.rs` and
 * `db/tests/mod.rs`; both paths moved in the `db` split and nobody re-read the
 * prose. The key COUNT is the one that was load-bearing and it was stale by
 * `readySessions`, which is precisely how a drift pin stops being a drift pin. The
 * eleven inside `task` is that same count, and `archived` is what aged it from ten.)
 *
 * A WRAPPER, deliberately NOT a field on [`TaskRow`]: `get_task`, `create_task`
 * and `edit_task` all answer a plain `TaskRow`, and had `TaskRow` grown a
 * `sessions` field those three would have to either join on every single-row read
 * or return an empty `sessions` for a card that HAS links — a confident,
 * well-formed lie on the wire no test would catch. Decoration lives only on the
 * board payload, so the single-row commands keep telling the truth and the store's
 * `createTask` has to build this wrapper by hand from the `TaskRow` it gets back.
 *
 * Every field is REQUIRED, never optional: an optional `sessions` compiles against
 * every fixture in the repo and then renders nothing when real data arrives.
 */
export interface TaskCardView {
  /** The card — the ELEVEN-field [`TaskRow`], `archived` included. */
  task: TaskRow;
  /** Linked Sessions, OLDEST FIRST (what `Db::task_sessions` publishes), so the
   *  card's "newest" is `sessions[sessions.length - 1]`. */
  sessions: TaskSessionRow[];
  /** The summed cost of the linked Sessions, computed in RUST (one number, so the
   *  null rule has one owner). ADR 0082 verbatim: `null` means "no linked Session
   *  ever reported a cost" and renders NOTHING; `0` means "a real zero" and renders
   *  `$0.00`. They are never interchangeable, and `moneyOf`
   *  (`src/components/SessionCostLine.tsx`) is the rule's only implementation — a
   *  card that wrote `costUsd != null ? … : ""` over a raw `toFixed` reintroduces the
   *  phantom `$0.00` for the never-reported case. A card with NO links gets
   *  `sessions: []` and `costUsd: null`, never `0`. */
  costUsd: number | null;
  /** The artifact KEYS ALONE — names only, never the markdown (issue #180, spec
   *  §1). The split's whole point is that the board never holds a document: the
   *  board read runs for EVERY card on EVERY mount, so one `markdown` column on
   *  this payload would put every Task's every document on the wire just to render
   *  a chip. The detail dialog fetches content with `getArtifact` when a key is
   *  selected.
   *
   *  REQUIRED, never optional, for the same reason `sessions` is: an optional
   *  field compiles against every fixture in the repo and then renders nothing
   *  when real data arrives. A card with NO artifacts is `[]` — present and empty,
   *  never absent (`Vec<String>` has no `None`, and no `skip_serializing_if` runs,
   *  which `the_task_card_view_wire_keys_are_frozen` pins). */
  artifactKeys: string[];
  /** Whether ANY linked Session claims readiness — the board's bell, and the ONLY
   *  way a mark reaches a card whose Session has never been opened.
   *
   *  Computed in RUST as an `OR` over the card's linked Sessions, so a card with
   *  NO links is `false` (an empty OR), never `null` and never absent.
   *
   *  A `boolean` and NOT `boolean | null`, so its null rule DIFFERS from the
   *  `costUsd` field above — and that is deliberate, not an inconsistency.
   *  `costUsd` renders a FIGURE, so ADR 0082's "never reported" (`null`, renders
   *  nothing) must stay distinguishable from "a real zero" (`0`, renders
   *  `$0.00`). A bell renders NOTHING when the answer is no, so the column's
   *  `NULL` ("never claimed") and `0` ("explicitly not ready") are the SAME answer
   *  to the question this field answers. The tri-state is a storage fact; the
   *  card's question is binary.
   *
   *  REQUIRED, never optional, for the same reason every sibling is: an optional
   *  field compiles against every fixture in the repo and then renders nothing
   *  when real data arrives. It is present-and-`false` for a card that is not
   *  ready (`the_task_card_view_wire_keys_are_frozen` pins that against
   *  `serde_json`), so a consumer may test `card.ready === false` honestly. */
  ready: boolean;
  /** WHICH of the card's linked Sessions claim readiness — the ids whose
   *  `sessions.ready` column is `1`, in `sessions`' own oldest-link-first order.
   *
   *  THE INVARIANT IS TOTAL: `ready === readySessions.length > 0` on every card.
   *  Rust derives the `boolean` FROM this list (`!ready_sessions.is_empty()`), so
   *  the two cannot disagree by construction rather than by discipline, and a
   *  consumer may rely on the empty list being the ONLY spelling of "not ready".
   *
   *  WHY A LIST WHEN `ready` ALREADY SAYS YES: `ready` answers "does ANY link
   *  claim", which is the right answer for a BELL and the wrong one for a CLEAR.
   *  The optimistic clears (`beginTurn`, `dismissSession`) are handed a SESSION id
   *  and must withdraw a card's mark only when that Session is what carried it.
   *  With a `bool` the only question the frontend can ask is "does this card link
   *  B", and clearing on that unlights a card whose claim (A's) is still set in
   *  the column — Greptile's first P1 on PR #222, which this field closes.
   *
   *  `string[]` and NOT `string[] | null`: "nobody claims" is an ANSWER, and `[]`
   *  says it without handing the caller a second state. Required and present even
   *  when empty, pinned by `the_task_card_view_wire_keys_are_frozen` — a
   *  `skip_serializing_if = "Vec::is_empty"` would make this `undefined` on
   *  exactly the empty cards and `undefined.length` throws. */
  readySessions: string[];
}




/** What `moveTask` reports.
 *
 * `boostNote` is a WARNING about the stage's `onEnter` boost, never a failed
 * move: the card moved. It is present when a `compact` stage had no live Session
 * to compact — the silent-green case spec §5's caveat 2 exists to surface.
 *
 * `boostError` is the OTHER arm and the one the two fields must not be confused
 * for: the boost could not be REQUESTED at all (no live Session to reach, the
 * launch refused), so the side effect the column promised did not happen because
 * of a failure rather than because there was nothing to do. Both fields ride the
 * SAME successful move — the card moved either way, and a failed boost is still
 * not a failed move — which is exactly why they travel as two fields and render
 * in two inks: a note is advice, an error is a refusal. `null` when the boost ran
 * or there was no boost to run.
 *
 * REQUIRED like `boostNote`, and unlike `archived` this one is not free: every
 * hand-written `MoveTaskOutcome` fixture in the tests must carry it, which is the
 * point — an optional field compiles against every fixture and then renders
 * nothing when real data arrives, the silent-green shape again. Rust twin:
 * `pub boost_error: Option<String>` with `#[serde(rename_all = "camelCase")]`. */
export interface MoveTaskOutcome {
  onEnter: "none" | "compact" | "fresh";
  boostNote: string | null;
  boostError: string | null;
  /** Did this move ARRIVE in the **Archive stage** (ADR 0124)?
   *
   *  THE ARRIVAL FACT, and nothing else. It records that the card landed on the
   *  Archive's slug, so the cascade ran: it archived every Session linked to the card
   *  and closed the live ones **when there were any**. A card that arrives with no
   *  linked Session answers `true` and closed nothing — the ordinary case for a column
   *  nobody has run a Session from.
   *
   *  A RECORD of an act Rust already performed, never an offer: the cascade is not the
   *  caller's to opt out of. `false` on a move that merely LEFT the Archive is the arm
   *  that touches no Session at all.
   *
   *  Deliberately NOT read off the cascade's count: that is `0` for a card that did
   *  arrive with nothing linked (`task_sessions` has no FK on `task_id`), which would
   *  make this field deny a card sitting in the Archive against its own name. The count
   *  is a diagnostic and reaches the Rust debug log.
   *
   *  The one TS reader sees the consequence: `taskMove.ts`'s
   *  `if (outcome.archived) refreshArchivedRows()` fires on a zero-link arrival too —
   *  one extra history read of rows that are already correct, which is cheaper than a
   *  flag that means something other than its name.
   *
   *  INDEPENDENT of `onEnter`, exactly as Rust's `MoveOutcome::archives` is independent
   *  of `MoveOutcome::on_enter`: a column can be `auto` AND named `archive` by a person
   *  who drew the edge, and then both effects fire.
   *
   *  REQUIRED like every sibling here, and it costs no fixture at all: every
   *  construction site of this DTO is in Rust, so the TypeScript side never builds one
   *  (measured — `npx tsc --noEmit` reports zero errors for this field). Rust twin:
   *  `pub archived: bool` in `MoveTaskOutcome`, `src-tauri/src/commands/tasks.rs`. */
  archived: boolean;
}


/** One session's recency, decoupled from its list position (ADR 0075). camelCase over IPC. */
export interface SessionRecency {
  sessionId: string;
  /** Unix ms — the newest transcript stamp, or the row's own `created_at` when it has no messages. Never null. */
  lastActiveAt: number;
  /** The row's position in the user's Manual order (bigger = lower). Boot order map input; no component reads it. */
  sortOrder: number;
}


/**
 * Why a session was closed (snake_case strings over the `session-closed`
 * event). The UI renders close reasons in the paused banner copy.
 * Recorded per session id in the store's `closeReasons`.
 */
export type CloseReasonStr = "user" | "agent-exited" | "error";


/** Why a compaction was triggered (ADR 0045's vocabulary; wire strings
 * exactly as Rust emits them — `CompactionRan` is the sibling result
 * type). A fourth reason is a compile error at every frame-construction
 * site and falls through every exhaustive switch (see
 * `src/lib/toolOutput.ts` and the `details` registry guard in
 * `src/lib/toolDetailsRegistry.test.ts`). */
export type CompactionReason = "manual" | "threshold" | "overflow";


/** Why the agent stopped a prompt turn (snake_case strings). */
export type StopReason =
  | "end_turn"
  | "max_tokens"
  | "refusal"
  | "max_turn_requests"
  | "cancelled"
  | "error";


/**
 * The user's decision on a permission prompt. Mirrors the Rust
 * `PermissionOutcome` serde shape: the unit variant serializes to the bare
 * string `"cancelled"`, the struct variant to
 * `{"selected": {"option_id": …, "value": …}}`.
 *
 * `selected` is the struct-variant wire KEY; `option_id` and `value` are the
 * fields inside it (the Rust enum carries `#[serde(rename_all = "snake_case")]`,
 * so there is NO top-level `option_id`). `value` echoes the chosen option's
 * `path` (the guard prompt's `allow-directory` option). It is **absent, not
 * `null`**, when the option carries no `path` — the Rust field is
 * `Option<String>` and serde-defaulted, and the UI omits the key entirely, so a
 * boundary prompt's payload stays byte-identical to the pre-feature shape.
 */
export type PermissionOutcome =
  | { selected: { option_id: string; value?: string } }
  | "cancelled";


export interface PermissionOption {
  optionId: string;
  name: string;
  kind?: string;
  /** The guard prompt's echoed value: the emitted option carries `path`, the UI
   * sends it back as `value` on the selected outcome. Absent for boundary
   * options (posture-`Ask` prompts), which is what keeps those payloads
   * unchanged. */
  path?: string;
}


/** The agent's `session/request_permission` request (camelCase). */
export interface PermissionRequest {
  sessionId: string;
  toolCall: { toolCallId?: string; title: string };
  options: PermissionOption[];
}


export type AcpToolCallStatus =
  | "pending"
  | "in_progress"
  | "completed"
  | "failed";


export interface ContentBlock {
  type: string;
  text?: string;
  [key: string]: unknown;
}


export type ToolCallContent =
  | { type: "content"; content: ContentBlock }
  | { type: "diff"; path: string; oldText?: string | null; newText: string };


/**
 * A `session/update` notification body. The eight update types the desktop
 * handles are modelled; anything else (unknown/future types) falls through
 * to the reducer's `default` branch and is ignored (forward-compat).
 *
 * `rawOutput` is the tool's result (the RPC `AgentToolResult`), live-partial
 * while the tool runs, final on `tool_execution_end`.
 */
export type AcpSessionUpdate =
  | {
      sessionUpdate: "agent_message_chunk";

      content?: ContentBlock;
      messageId?: string;
    }
  | {
      sessionUpdate: "agent_thought_chunk";
      content?: ContentBlock;
      messageId?: string;
    }
  | {
      sessionUpdate: "tool_call";
      toolCallId: string;
      title?: string;
      status?: AcpToolCallStatus;
      rawInput?: unknown;
      rawOutput?: unknown;
      content?: ToolCallContent[];
      /**
       * The instant this call was ANNOUNCED, unix ms — stamped by the engine's `normalize` on the
       * announce frame only. Absent on a row written before that release, and absent on an orphan
       * whose announce never arrived. `undefined` means "no START", never "zero".
       */
      tool_started_at?: number;
    }
  | {
      sessionUpdate: "tool_call_update";
      toolCallId: string;
      title?: string;
      status?: AcpToolCallStatus;
      rawInput?: unknown;
      rawOutput?: unknown;
      content?: ToolCallContent[];
      /**
       * The instant this call was ANNOUNCED, unix ms — stamped by the engine's `normalize` on the
       * announce frame only. Absent on a row written before that release, and absent on an orphan
       * whose announce never arrived. `undefined` means "no START", never "zero".
       *
       * Present on this variant only because the engine's `merge_json` carries the announce's key
       * into the merged row; the settle frame itself carries none today.
       */
      tool_started_at?: number;
    }
  | { sessionUpdate: "config_option_update"; configOptions: SessionConfigOption[] }
  | {
      sessionUpdate: "context_usage_update";
      /** The session's current context size (tokens — the provider-reported prompt size, or the post-compaction / resume re-estimate). */
      usedTokens: number;
      /** The session model's context window (tokens). */
      windowTokens: number;
    }
  | {
      sessionUpdate: "compaction_update";
      /** True while a compaction runs; false when it ends (any outcome). */
      active: boolean;
      /** The reason a compaction was triggered — see `CompactionReason`. */
      reason: CompactionReason;
    }
  | {
      /** (ADR 0048) An Abandoned attempt's reply is RetRACTED: every
       * agent-text / agent-thought message with this `messageId` is dropped.
       * Silent when nothing was streamed under it. The discard line arrives
       * separately as a `{stamp}:retract:N` chunk (ADR 0049 stamps it), so it
       * survives. */
      sessionUpdate: "message_retracted";
      messageId: string;
    };

export interface SessionUpdatePayload {
  sessionId: string;
  update: AcpSessionUpdate;
}


export interface SessionClosedPayload {
  sessionId: string;
  reason: CloseReasonStr;
}


export interface StalledPayload {
  sessionId: string;
  at: number;
  crashLog: string | null;
}


export interface PermissionRequestPayload {
  sessionId: string;
  requestId: string;
  request: PermissionRequest;
}


// ---------------------------------------------------------------------------
// Interactive (the delegated interactive UI — the listener emits these)
// ---------------------------------------------------------------------------

/**
 * One question of the ask schema (the `ask` tool's `params.questions` entry,
 * mirrored structurally — the ask package owns the concrete type).
 *
 * The Rust `ask` flow normalizes every payload it emits to THIS shape (a bare
 * string option becomes `{ label }`, and a question with no `id` gets a unique
 * positional one), so a LIVE request satisfies it. A `tool-call` row persisted
 * BEFORE that normalization landed replays the model's raw arguments instead —
 * `id` absent, `options` bare strings — so readers stay defensive (`?? ""`)
 * rather than trusting the declaration for stored history.
 */
export interface AskQuestionDto {
  id: string;
  question: string;
  description?: string;
  options: Array<{ label: string }>;
  multi?: boolean;
  recommended?: number;
}


/**
 * The user's answer to an `ask` interactive request — the `result` of the
 * response frame, verbatim (one result per question).
 */
export interface AskResponsePayload {
  cancelled: boolean;
  results: Array<{ id: string; selectedOptions: string[]; customInput?: string }>;
}


/**
 * An `interactive-request` event payload (camelCase over the wire — the Rust
 * loop builds it). `sessionId` is the ACP session id (the native `AgentLoop`
 * is constructed with it, so the events always carry it). `params` = the
 * method's params: the ask schema (`{ questions }`) for `ask`, `{ command,
 * reason }` for `confirm`/`password`.
 */
export interface InteractiveRequestPayload {
  sessionId: string;
  requestId: string;
  method: "ask" | "confirm" | "password";
  source: string;
  toolCallId?: string;
  params: Record<string, unknown>;
}


/**
 * An `interactive-event` push (camelCase over the wire). `event` is the wire
 * name, typed as [`InteractiveEventName`](./ipc/events.ts) so a handler that
 * forgets one discriminant is a compile error rather than a silently-dropped
 * frame; `payload` is the bus payload verbatim.
 */
export interface InteractiveEventPayload {
  sessionId: string;
  seq: number;
  event: InteractiveEventName;
  payload: unknown;
}


/**
 * The `result` to send back via `respond_interactive_request` — for `ask`, the
 * `AskResponsePayload` verbatim; for `confirm`, `{ confirmed }`; for
 * `password`, `{ password }` (or `{ password: "" }` for a cancel).
 */
export type InteractiveResponseDto =
  | AskResponsePayload
  | { confirmed: boolean }
  | { password: string };


/**
 * The `metrics` of the `subagent-closed` payload / the `dispatch_subagent`
 * response (same shape over the wire) — the usage the Supervisor accumulated
 * for the child plus its wall-clock duration, i.e. what `SubagentClosedPayload`
 * calls the sole hand-off of a child's usage: no other frame carries a child's
 * usage to the client, so the subagents-store snapshot is built from this object
 * and from nothing else.
 *
 * `inputTokens` / `outputTokens` are REAL on a completed child: the Supervisor's
 * `SubagentCapture` (`src-tauri/src/agent/worker/manager.rs`) reads the child's
 * `message_update` `usage` frames and keeps the MAX of each field across them
 * (a turn's usage is cumulative per message, so the last is the largest) —
 * `the_subagent_capture_captures_the_final_text_from_the_sink_frames` pins that
 * accumulation. `durationMs` is the drive task's wall clock.
 *
 * `cost` is the child's summed per-call cost in USD, and it is NULLABLE
 * (issue #107): `null` means "no call reported a cost" — a preflight failure, a
 * child that never started, or a child whose every call came back unpriced —
 * and `0` means a call reported a REAL zero, which IS a figure. The two are
 * never collapsed, which is the same rule `SessionInfo.costUsd` /
 * `SessionCostLine` keep: the renderer prints nothing for the first and `$0.00`
 * for the second (D5, ADR 0082). The Rust field is `Option<f64>` with NO
 * `skip_serializing_if` on this field, so a `None` arrives as `"cost": null`
 * (PRESENT AND NULL — read the value, never the key's presence). The earlier
 * text here claimed `cost` was "`0.0` literally, because nothing prices a
 * child's usage"; that has been false since issue #87 made the mechanism real.
 *
 * On a FAILED child these fields are REAL TOO (ADR 0055): `drive_subagent`'s
 * non-settled arms read the same `SubagentCapture` the completed arm does, so a
 * reaped / crashed / cancelled child reports the tokens it actually burned
 * before it died, and `finish_subagent` forwards that payload instead of a
 * `SubagentMetrics::default()`. Tokens are 0 on a failed child only when it
 * genuinely produced nothing (a preflight failure — the child never started).
 */
export interface SubagentMetrics {
  inputTokens: number;
  outputTokens: number;
  cost: number | null;
  durationMs: number;
}


/**
 * The Rust `AgentNameResolution` (`src-tauri/src/agent/subagent.rs`) over the
 * wire — whether a `subagent` call's `agentName` matched a discovered Agent
 * definition. `resolve_launch` returns the SAME verbatim launch for `no_name`
 * and `unmatched` (ADR 0020: an unknown or omitted name is a config-less
 * dispatch, never an error), so this is the ONLY thing that separates the
 * deliberate case from the typo, and the surfaces that print a child's name
 * render the marker in exactly one of the three states.
 *
 * Serialised by serde `#[serde(rename_all = "snake_case")]`, so `no_name` is
 * the one two-word value (unlike `SubagentFailureReason`, whose four values are
 * single words and so coincide in every case).
 */
export type AgentNameResolution = "no_name" | "matched" | "unmatched";

/**
 * A `subagent-session-started` event payload (camelCase over the wire).
 *
 * Emitted by `dispatch_subagent` (`src-tauri/src/agent/worker/manager.rs`) on
 * the PARENT session's sink — the `WorkerManager`'s Supervisor-side flow, which
 * `SubagentSessionManager::dispatch_native` only delegates to. There is no
 * session to "establish" first (ADR 0022 removed the ACP layer): the child id is
 * minted (`mint_session_id`, or handed in already minted by the in-process
 * `dispatch_native`) BEFORE this frame is emitted and never changes after, so
 * `sessionId` is that final id — never a stand-in for a later one.
 *
 * The ordering is load-bearing and is what `App`'s `listenSubagentClosed`
 * handler relies on: the frame fires BEFORE the flow spawns the drive task that
 * spawns the child's Worker and reaches `finish_subagent`, so a
 * `subagent-closed` can never precede its own `started` — not even when the
 * Worker spawn fails, which short-circuits straight into that teardown.
 */
export interface SubagentSessionStartedPayload {
  sessionId: string;
  parentSessionId: string;
  agentName: string;
  /**
   * (issue #47) Whether `agentName` resolved. OPTIONAL for the same reason
   * `SubagentClosedPayload.reason` is: a payload from a backend that predates
   * the field omits it, and the UI then renders exactly what it rendered
   * before. `undefined` and `"matched"` and `"no_name"` all render NOTHING
   * extra — only `"unmatched"` says anything, because only it means "this
   * child loaded no persona, no tool allowlist and no model from the name it
   * was given". NON-BLOCKING by design: the child still runs and its output is
   * real (the same reasoning ADR 0055 applies to a failed child's metrics).
   */
  nameResolution?: AgentNameResolution;
  task: string;
  model?: string;
  thinkingLevel?: string;
  enabledTools?: string[];
}


/**
 * A `subagent-closed` event payload (camelCase over the wire). `error` is
 * present only for `failed`; `metrics` = the usage the Supervisor accumulated
 * for the child plus its wall-clock duration (see `SubagentMetrics`). This is
 * the ONLY frame that names the end of a child session: `session-closed` never
 * carries a child id — its one emitter, `on_session_exited_expected`
 * (`src-tauri/src/agent/session/router.rs`), returns without a `live` entry and
 * the only insert into `live` is `establish_worker_session`
 * (`src-tauri/src/agent/session/mod.rs`) on the main-session start / resume
 * paths — while a child's teardown, `finish_subagent`
 * (`src-tauri/src/agent/worker/manager.rs`), emits this event and nothing else.
 * Hence the snapshot the frontend keeps in the subagents store: it is the sole
 * hand-off of a child's usage, not a race-covering copy of one.
 */
export interface SubagentClosedPayload {
  sessionId: string;
  status: "completed" | "failed";
  error?: string;
  metrics?: SubagentMetrics;
  /**
   * WHY a `failed` child failed — the machine-readable code, NOT prose. It
   * exists because the card under the `subagent` tool call renders ONE short
   * line, while `error` is the SALVAGE TEXT the parent model reads (ADR 0055:
   * every failure path carries the partial output and a sentence like
   * "subagent worker exited unexpectedly (code 137)"). Rendering `error` in
   * that row put parent-facing prose in the user's compact view, so the row
   * reads this code and maps it to a label.
   *
   * The values are `SubagentFailureReason`
   * (`src-tauri/src/agent/subagent.rs`) serialised by serde
   * (`#[serde(rename_all = "snake_case")]`) — all four variants are single
   * words, so snake_case and camelCase and bare lowercase coincide.
   *
   * OPTIONAL, not because it is incidental but because a payload written by a
   * backend predating it omits the field; the card then falls back to `error`
   * rather than showing nothing. Absent on a `completed` payload.
   */
  reason?: SubagentFailureReason;
}


/**
 * The Rust `SubagentFailureReason` (ADR 0055) over the wire: `unresponsive` =
 * the **Dead bound** won (silent, nothing in flight), `crashed` = the Worker
 * process exited, `cancelled` = a Stop on the parent, `other` = anything else
 * (a preflight failure — the child never started). Nothing may infer these by
 * string-matching `error`.
 */
export type SubagentFailureReason =
  | "unresponsive"
  | "crashed"
  | "cancelled"
  | "other";


/** A row from the app's SQLite `messages` table (camelCase over IPC). */
export interface MessageRow {
  id: number;
  sessionId: string;
  kind: "user" | "agent-text" | "agent-thought" | "tool-call" | "diff" | (string & {});
  /** ContentChunk.messageId for agent-text; the tool call id for tool-call. */
  messageKey: string | null;
  /** The message body, serialized (camelCase). */
  payloadJson: string;
  /** Unix milliseconds. */
  createdAt: number;
}


/** The provider wire vocabulary (ADR 0024 + 0026): the three wires the harness speaks + the `litellm` DISCOVERY MODE (its wire is `openai-completions` — ADR 0026). */
export type WireApi =
  | "openai-completions"
  | "anthropic-messages"
  | "openai-responses"
  | "litellm";


/**
 * The provider's authentication mode (the LiteLLM connection suite, #125–#132):
 * `"api_key"` (the default — a pre-feature file parses to it) | `"oauth"` |
 * `"oidc"` | `"gcloud_adc"`.
 *
 * A STRING on the wire, not an enum: the Rust field is `auth_mode: String` with
 * `#[serde(default = "default_provider_auth_mode")]` (`config.rs`), i.e. the
 * same permissive-boundary style as `api` — the backend validates at USE
 * (resolve time), never at parse. This TS union is therefore the CLOSED
 * VOCABULARY the Settings select offers, not a parse-time guarantee; a
 * hand-edited file can carry anything, and `closedSelectValue` renders an
 * unreadable value as `"api_key"` without ever writing back.
 */
export type ProviderAuthMode = "api_key" | "oauth" | "oidc" | "gcloud_adc";

/**
 * The provider's OIDC block (`oidc` — issue #127, T6): the issuer, a
 * PRE-REGISTERED client id (T6 does no dynamic client registration), an
 * optional scope, and the ordered `redirectPorts` the loopback callback tries
 * for corporate IdPs that pin redirect URIs to a fixed port allowlist (an empty
 * list = ONE ephemeral port).
 *
 * All fields are OPTIONAL on the TS side (a pre-feature provider has no `oidc`
 * key at all). The LANDED Rust struct (`config.rs` `OidcConfig`,
 * `rename_all = "camelCase"`) REQUIRES `issuer` and `client_id` at PARSE time —
 * a present block omitting them fails the whole `Settings` document parse and
 * lands in `load_settings`'s corrupt-file fallback — while `scope` and
 * `redirect_ports` carry `#[serde(default)]` (absent → `None` / the empty list,
 * and the flow then asks for `openid` alone on one ephemeral port). The TS type
 * mirrors the WIRE (a document may legitimately omit the whole block); the
 * Settings dialog requiring an issuer is the client-side contract, matching the
 * suite's "validate at use, not at parse" boundary.
 */
export interface ProviderOidcConfig {
  issuer: string;
  clientId?: string;
  scope?: string;
  redirectPorts?: number[];
}

/** A user-configured model provider (`settings.json` `providers` entry). */
export interface ProviderConfig {
  id: string;
  name: string;
  baseUrl: string;
  apiKey: string;
  /** The wire API (ADR 0024): `"openai-completions"` (default) / `"anthropic-messages"` / `"openai-responses"` / `"litellm"` (discovery via `GET /model/info`, wire = openai-completions — ADR 0026). */
  api: WireApi;
  /** The key-management page URL (set by the known-providers picker — the row's "Get key" link; `null` / absent for a hand-typed provider). */
  keyUrl?: string | null;
  /**
   * The auth mode (LiteLLM suite, #125): `"api_key"` (default) | `"oauth"` |
   * `"oidc"` | `"gcloud_adc"` — see {@link ProviderAuthMode}.
   *
   * OPTIONAL on purpose, on the `keyUrl` precedent: the backend emits the key
   * on every round trip (`#[serde(default)]`, no `skip_serializing_if`), BUT the
   * frontend also CONSTRUCTS providers itself (`addProvider`), and a required
   * field would force every provider fixture in the suite to grow the key.
   * Presence is therefore never asserted — the row renders the absence
   * (`closedSelectValue(provider.authMode, …, "api_key")`).
   */
  authMode?: ProviderAuthMode;
  /**
   * Custom headers sent on the provider's requests (#129, T2): values may
   * contain `$VAR` / `${VAR}`, expanded against the process environment
   * SINGLE-PASS at resolve time (never recursively) — e.g.
   * `"CF-Access-Client-Id": "$CLOUDFLARE_SERVICE_TOKEN_ID"`. `undefined` = no
   * custom headers (the Rust `Option<HashMap<String, String>>` with
   * `#[serde(default)]`). The Settings editor shows one `KEY=VALUE` line per
   * entry and documents the `$VAR` form; the expansion itself is the backend's
   * job.
   */
  headers?: Record<string, string>;
  /**
   * Allow plain-`http://` base URLs (#129's insecure-HTTP gate): `false` (the
   * default — any non-loopback `http://` base is refused with a descriptive
   * error) | `true`. Loopback (`127.0.0.0/8`, `::1`) is ALWAYS allowed (ADR
   * 0057). A bare boolean under `#[serde(default)]`; read nullishly as `false`.
   */
  allowInsecureHttp?: boolean;
  /**
   * Enable Google ADC resolution (#128, T4) even when `authMode` is not
   * `"gcloud_adc"`; the `LITELLM_GCLOUD_TOKEN_AUTH` env var overrides both (the
   * RESOLVE arm reads the env, never this module). `#[serde(default)]` → a
   * pre-feature file parses to `false`, so no existing row starts reading the
   * user's ADC file on upgrade. Read nullishly as `false`.
   */
  useGcloudTokenAuth?: boolean;
  /** The OIDC block (#127, T6) — see {@link ProviderOidcConfig}. */
  oidc?: ProviderOidcConfig;
}


/** A known provider template (the built-in catalog — the Settings' known-providers picker's data source; the Rust `KnownProviderDto`'s camelCase wire shape, ADR 0024). */
export interface KnownProvider {
  id: string;
  name: string;
  baseUrl: string;
  api: WireApi;
  keyUrl: string;
}


/**
 * An MCP server entry (the `settings.json` `mcpServers` value — ADR 0019):
 * pi's `mcpServers` entry shape VERBATIM, so an entry copy-pastes between
 * the desktop's `settings.json` and pi's `mcp.json` files. An entry is an
 * HTTP server (`url` + optional `headers` / `auth` / `bearerTokenEnv`) or
 * a stdio server (`command` + optional `args` / `env` / `cwd`).
 */
export interface McpServerEntry {
  // HTTP:
  url?: string;
  headers?: Record<string, string>;
  /** `"oauth"` (the interactive flow) or the OAuth config object's fields. */
  auth?: string | Record<string, string>;
  bearerTokenEnv?: string;
  // stdio:
  command?: string;
  args?: string[];
  env?: Record<string, string>;
  cwd?: string;
  // common:
  disabled?: boolean;
}


/** The font settings (the settings UI's size slider + optional family overrides). */
export interface FontSettings {
  sizePx: number;
  uiFamily: string | null;
  codeFamily: string | null;
}


/**
 * (ADR 0030) What happens to a file access that goes BEYOND the boundary.
 * The wire values are the Rust `AccessPolicy`'s serde renames — the UI
 * label for `"allow"` is "Don't ask me" (the label never rides the wire).
 */
export type AccessPolicy =
  /** Refuse it (a tool-result error, never a prompt). */
  | "sandboxed"
  /** Prompt the user. */
  | "ask"
  /** Allow it silently — THE derived default in every direction. */
  | "allow";


/** A rule's direction (the Rust `AccessDirection` serde renames). Required —
 * "`/` has read" is direction-specific, so a direction-less rule is an error. */
export type AccessDirection = "read" | "write" | "readWrite";

/** One `{path, direction, decision}` exception in `FilePolicy.rules` (mirror of
 * the Rust `AccessRule`, T01). `decision` is exactly `"allow" | "deny"` — there
 * is NO `ask` rule value: an ask is what happens when no rule matches and the
 * guard applies. `path` may carry a leading `~` and may name a directory that
 * does not exist yet (ADR 0081 leniency is load-bearing for rules). */
export interface AccessRule {
  path: string;
  direction: AccessDirection;
  decision: "allow" | "deny";
}

/**
 * (ADR 0030) The per-direction file-access policies (the Settings UI's
 * three selects). Every direction defaults to `"allow"`: a pre-feature
 * `settings.json` has no `filePolicy` key and the backend serves
 * all-`allow`, so the UI renders "Don't ask me" everywhere on a fresh
 * install (the UI reads the field nullishly, so a document that predates
 * the field — or a bare mock — still renders the honest default rather than
 * an empty select).
 */
export interface FilePolicy {
  reads: AccessPolicy;
  writes: AccessPolicy;
  /** `bash`. */
  shell: AccessPolicy;
  /** (permissions-section) `{path, direction, decision}` exceptions, evaluated
   * by longest canonical prefix. OPTIONAL on purpose: a pre-feature
   * `settings.json` has no `rules` key and the backend defaults it to empty, so
   * read it nullishly. Rules NEVER apply to `bash`. */
  rules?: AccessRule[];
}


/**
 * Configuration for the web tools (`web_search` and `fetch_content`).
 * Mirrors the Rust `WebSettings` struct's camelCase shape.
 */
export interface WebSettings {
  braveApiKey: string;
  tavilyApiKey: string;
  perplexityApiKey: string;
  /** API key for the Keenable Search API. */
  keenableApiKey: string;
  /** The self-hosted SearXNG instance base URL. */
  searxngUrl: string;
  /** "auto" (default) or one of brave|tavily|perplexity|searxng|keenable|duckduckgo. */
  defaultProvider: string;
  /** An explicit proxy URL. Empty = fall back to HTTPS_PROXY/HTTP_PROXY. */
  proxy: string;
}


/**
 * The persisted app settings (`settings.json` in the config dir).
 * Mirrors the Rust `Settings` struct's camelCase shape exactly (a
 * `saveSettings` round-trip loses no field).
 */
/** Dedicated file & shell access policy for Chat Sessions (Settings → Chat). */
export interface ChatFilePolicy {
  reads: AccessPolicy;
  writes: AccessPolicy;
  shell: AccessPolicy;
}

/** Per-mode Chat configuration (`Settings::chat` in Rust). */
export interface ChatSettings {
  /** Default model for fresh Chat Sessions (`"provider/id"`), or `null` for the app default. */
  defaultModel: string | null;
  /** Default thinking level for fresh Chat Sessions, or `null` for the standard default. */
  defaultThinkingLevel: string | null;
  /** Opt-in: include `write` and `edit` in Chat Sessions' allowlist. */
  allowFileEdits: boolean;
  /** Opt-in: include `bash` in Chat Sessions' allowlist. */
  allowShell: boolean;
  /** Opt-in: include `codemode` in Chat Sessions' allowlist. */
  allowCodemode: boolean;
  /** Opt-in: include `subagent` in Chat Sessions' allowlist and enable subagent dispatch. */
  allowSubagents: boolean;
  /** Opt-in: include `mcp` in Chat Sessions' allowlist and expose configured MCP servers. */
  allowMcp: boolean;
  /** Dedicated Chat file & shell access policy (independent of coding Spaces). */
  filePolicy: ChatFilePolicy;
}

export interface AppSettings {
  /** "system" follows the OS scheme live (the `matchMedia` listener in theme.ts). */
  theme: "system" | "dark" | "light";
  /** (ADR 0027) The color scheme; `null` = the Default palette (a pre-feature file). Orthogonal to `theme` — `"dracula"` is the one scheme that is dark-only and PINS dark, so the mode is ignored under it.
   *
   *  DERIVED FROM THE REGISTRY rather than spelled out. It used to read
   *  `"default" | "dracula" | null` — a hand-maintained third copy of the palette
   *  vocabulary, and the last one left standing after `AppPalette` was retired. It
   *  stayed green through three widenings because nothing assigns a new palette
   *  literal to an `AppSettings` in production code (the picker casts at the Radix
   *  boundary), which is exactly the shape of a type that cannot fail: it looked
   *  like a constraint and enforced nothing, and a reader comparing it to the
   *  registry would have concluded the app shipped two palettes.
   *
   *  A TYPE-ONLY EDGE, so this costs the barrel no runtime dependency — `palettes.ts`
   *  is already in the shipped graph and imports no Node (see its header). */
  palette: PaletteId | null;
  paneLayout: Record<string, unknown>;
  defaultTrustNewSpaces: boolean;
  defaultModel: string | null;
  /** The per-app thinking-level seed (`null` = the model's own default — the session start's last rung: remembered > stored > this > `None`). */
  defaultThinkingLevel: string | null;
  /** The harness-level tool filter: `[]` = all tools enabled. */
  enabledTools: string[];
  providers: ProviderConfig[];
  /** (ADR 0019) The user-managed MCP servers: `name → entry` (pi's entry shape). */
  mcpServers: Record<string, McpServerEntry>;
  font: FontSettings;
  /** Per-model remembered thinking level (ADR 0015): `"<provider>/<id>"` → the last level the user set for that model. */
  defaultThinkingLevels: Record<string, string>;
  /**
   * (ADR 0066) Global Agent overrides: agent name → override. Replaces
   * `subagentModels`, whose legacy values the backend folds in on read.
   *
   * REQUIRED, not optional — and that is backed by the store, not by hope:
   * `agent_overrides` carries `#[serde(default)]` WITHOUT `skip_serializing_if`,
   * deliberately matching every other map field in `config.rs` (`mcpServers`,
   * `defaultThinkingLevels`), so the backend always answers
   * `"agentOverrides": {}` instead of omitting the key. Dropping the key when
   * empty would hand the renderer `undefined` for a required field and make the
   * Agents modal throw for every user who has never pinned anything.
   */
  agentOverrides: AgentOverrides;
  /** The working-indicator spinner style (a `braille-loader` variant name, e.g. `"typing"` / `"pendulum"`, or the `"random"` sentinel); `null` = the `random` default, i.e. the same as `"random"` (resolved by `useSpinnerStyle`). */
  spinnerStyle: string | null;
  /** The empty-state animation (`"off"` / `"static"` / `"animated"`); `null` = the `"animated"` default. `prefers-reduced-motion` may pin `"animated"` to `"static"`, never un-`off` a deliberate `"off"` (ADR 0070). */
  emptyStateAnimation: string | null;
  /** (ADR 0030) The per-direction file-access policies. The backend ALWAYS emits it (`#[serde(default)]` fills all-`allow` for a pre-feature file), so it is required here; the UI still falls back to all-`allow` if the key is ever absent. */
  filePolicy: FilePolicy;
  /** The web tools' configuration (search API keys, proxy, default Search provider). */
  web: WebSettings;
  /**
   * Session naming (ported from pi-archimedes' `session-name`): the master
   * switch for the title request the desktop fires after a session's first
   * exchange. ON by default — pi ships naming on, so the backend's serde
   * default is `true` and a pre-feature `settings.json` reads as enabled. The
   * required modifier is safe for the same reason: the backend always emits it
   * via `#[serde(default)]`.
   */
  sessionNamingEnabled: boolean;
  /** The model used to write session names: the composed key `"provider/id"` (a hand-edited `"provider/id:<level>"` is tolerated); `null` = the session's own model. */
  sessionNamingModel: string | null;
  /** The thinking level for the title request, honoured only when the chosen model advertises it; `null` = no reasoning effort on the request. JSON-only — there is no Settings row for it. */
  sessionNamingReasoning: string | null;
  /** Attention alerts (ADR 0038/0039): master switch for the OS notification raised when a session has been paused on you longer than `attentionAlertDelaySecs`. ON by default, so a pre-feature `settings.json` reads as enabled. */
  attentionAlertsEnabled: boolean;
  /** Seconds between an attention trigger and the alert (default 15). Read at arm time: changing it does not re-time a countdown already running. */
  attentionAlertDelaySecs: number;
  /** Attention alert sound: `"system" | "none" | "pop" | "chime" | "alert"`, plus any other string a hand-edited `settings.json` holds (read verbatim; anything unrecognisable plays nothing). Default `"pop"`. */
  attentionAlertSound: string;
  /**
   * Whether the **Mail** segment is offered in the mode switcher at the top of the sidebar.
   * ON by default (`default = "default_true"`), so a `settings.json` written
   * before this key existed keeps showing the button the person is already
   * using — Mail Mode shipped in this release, and a plain `#[serde(default)]`
   * would read that same file as `false` and hide it on an upgrade nobody asked
   * for.
   *
   * This is the ONE gate on entering Mail Mode: off, the segment is not
   * rendered, the launch-mode effect cannot select it, and a **Space**'s
   * linked-mail handoff is refused. Accounts and mail data are untouched, so
   * this is a visibility switch, not a disable.
   */
  mailModeEnabled: boolean;
  /**
   * Which mode the switcher renders FIRST and the app OPENS in. `"spaces"` is
   * the default because that is what every launch has done since before Mail
   * Mode existed, and `appMode` does not persist `mode` — without this key a
   * Mail-first person would still land on Spaces every time.
   *
   * **Settings is always LAST** and is not a valid value here: this chooses
   * between the three workspace modes only.
   *
   * An inline union, the `theme` precedent in this same interface (a permissive
   * string on the wire, read verbatim, no clamping layer). Anything OUTSIDE the
   * three known values means Spaces, and that judgement lives at the use site,
   * so a hand-edited typo cannot fail the settings load.
   */
  primaryMode: "spaces" | "mail" | "chat";
  /**
   * Whether the **Chat** segment is offered in the mode switcher at the top of
   * the sidebar. ON by default (`default = "default_true"`), the OPPOSITE of
   * `mailModeEnabled`'s `false` — Mail is unusable without live JMAP
   * credentials, so its button ships hidden, while Chat needs nothing (its
   * workspace directory is created on first use and its tool allowlist is
   * fixed). A feature that ships switched off is a feature that did not ship.
   *
   * A `settings.json` written before this key existed reads as `true`, and that
   * is safe for the same reason Mail's `false` is: a serde default is consulted
   * ONLY for a missing key, so anyone who turns Chat off has `"chatEnabled":
   * false` on disk — the field carries no `skip_serializing_if`.
   *
   * The TypeScript mirror of the Rust `Settings::chat_enabled`
   * (`src-tauri/src/config/settings_types.rs`).
   */
  chatEnabled: boolean;
  /** Per-mode Chat configuration (model/thinking defaults, opt-in capabilities,
   *  and dedicated file/shell access policy). Mirror of Rust `Settings::chat`. */
  chat: ChatSettings;
  /** Explicit ordering of workspace modes in the switcher (Settings → Modes).
   *  `null` falls back to `primaryMode`-first ordering. */
  modeOrder: ("spaces" | "mail" | "chat")[] | null;
  /** Linux-only compatibility env vars (Settings → General, Linux only). Mirror of
   *  Rust `Settings::linux`; applied at startup, so a change needs a restart.
   *  OPTIONAL here (the backend always serialises it) so the many hand-written
   *  settings literals in tests need no edit. */
  linux?: LinuxSettings;
  /**
   * Whether pressing the window's Close button HIDES the app to the system tray
   * instead of quitting it (Settings → General). Mirror of Rust
   * `Settings::close_to_tray`.
   *
   * REQUIRED, not optional like `linux?`, and that asymmetry is deliberate:
   * `linux?` exists only to avoid editing the hand-written settings literals in
   * tests, at the cost of letting a consumer read `undefined` for a field the UI
   * renders a switch from. This one is read by a `Switch` whose `checked` must be
   * a boolean, so `undefined` would be a switch that cannot tell you which way it
   * is. The backend always emits the key (`#[serde(default)]`, no
   * `skip_serializing_if`), so `makeSettings` and every literal fed by it carry
   * it; the literals that are hand-written rather than built through
   * `makeSettings` are the compile errors this choice buys, and they are the
   * point of it.
   *
   * `false` by default, on both sides: close-to-tray changes an interaction every
   * user already has, so Microsoft's Notification Area guidance ("no longer
   * recommended", "optional and users must opt in", use Minimize rather than
   * Close) decides it, and a serde default is consulted only for a MISSING key so
   * it can never override a stored `true`. LAST key, matching the Rust struct's
   * LAST field — the order is contractual between the two files.
   */
  closeToTray: boolean;
  /**
   * Whether the app registers itself to launch at login and — on macOS and Windows —
   * comes up in the system tray instead of on screen (Settings → General). Mirror of
   * Rust `Settings::start_at_login`.
   *
   * `false` by default on BOTH sides: enabling writes an entry into the user's login
   * items — a LaunchAgent plist on macOS, a Run key on Windows, an autostart desktop
   * entry on Linux — and that entry outlives the app, which no other setting here
   * does. It is also the first change whose rollback leaves an artefact on the user's
   * disk that this app can no longer see, and there is no uninstall path to clean it.
   * A serde default is consulted only for a MISSING key, so it can never override a
   * stored `true`: no upgrade can unregister someone who opted in.
   *
   * REQUIRED, not optional like `linux?`, for the reason `closeToTray`'s doc gives:
   * this one is read by a `Switch` whose `checked` cannot be `undefined`. The backend
   * always emits the key (`#[serde(default)]`, no `skip_serializing_if`), so
   * `makeSettings` and every literal fed by it carry it.
   *
   * LAST key, matching the Rust struct's LAST field — the order is contractual
   * between the two files, and `closeToTray` above records what happens when they
   * drift.
   */
  startAtLogin: boolean;
  /** Configured external ACP harnesses (e.g. Antigravity via `agy acp`). */
  externalHarnesses?: ExternalHarnessConfig[];
}

/** Configuration for an external Agent Client Protocol (ACP) harness. */
export interface ExternalHarnessConfig {
  id: string;
  name: string;
  command: string;
  args: string[];
  env: Record<string, string>;
  enabled: boolean;
  autoApprove: boolean;
  models: string[];
}

export interface ExternalUsageBucketDto {
  id: string;
  name: string;
  window: string;
  remainingFraction: number;
  resetTime?: string;
  description?: string;
}

export interface ExternalUsageGroupDto {
  name: string;
  description?: string;
  buckets: ExternalUsageBucketDto[];
}

export interface ExternalHarnessUsageDto {
  harnessId: string;
  groups: ExternalUsageGroupDto[];
}

/** Mirror of Rust `LinuxSettings`. Strings are read verbatim by the backend;
 *  anything unrecognised means the default. */
export interface LinuxSettings {
  displayBackend: "auto" | "x11";
  webkitRenderer: "default" | "shm" | "disable-dmabuf";
  disableCompositing: boolean;
}


/** The effective catalog's model (the Default-model select + provider discovery status). */
export interface ModelDto {
  id: string;
  provider: string;
  contextWindow: number;
  supportsThinking: boolean;
  thinkingLevels: string[];
  supportsTools: boolean;
  selectable: boolean;
}


/** One discovered agent definition (camelCase over IPC — the Rust `AgentDefinitionDto`). */
export interface AgentDefinitionDto {
  name: string;
  description: string;
  model: string | null;
  scope: "space" | "user";
}


/** One agent's override (ADR 0066: `settings.json`'s `agentOverrides[<name>]`). An ABSENT field means "this override does not speak" (ADR 0067) — never send `null` to mean inherit. */
export interface AgentOverride {
  model?: string;
  thinking?: string;
  /** An EMPTY list speaks NOTHING (ADR 0067) — no override can zero out a child's tools. */
  tools?: string[];
}


/** `settings.json`'s `agentOverrides` (ADR 0066): agent name → override. One global map — there is NO per-Space map, and keys are matched case-insensitively by the backend. */
export type AgentOverrides = Record<string, AgentOverride>;


/** Which layer supplied a field. `parent` = nothing below the explicit `subagent` param spoke (ADR 0068) — a dispatch that passes the param still overrides it. */
export type OverrideSource = "override" | "file" | "parent";


// ═══════════════════════════════════════════════════════════════════════════
// The declared `permission:` block (issue #101). Every shape below is a
// BYTE-FOR-BYTE mirror of `src-tauri/src/agent/definition_permission.rs`, and
// the mixed casing is NOT an accident — it is what the Rust serde attributes
// actually produce, and this repo has NO wire-contract test linking the two
// sides (the frontend mocks `invoke`, the Rust tests never emit IPC), so a
// drift here is invisible to BOTH suites. The per-type attribute, restated so a
// future editor cannot "tidy" a snake_case key into camelCase:
//
//   `Action`               `rename_all = "lowercase"`  → `allow` / `ask` / `deny`
//   `Rule`                 NO rename                   → `pattern`, `action`
//   `Rules`                NO rename                   → `patterns`, **`whole_tool`**
//   `PermissionBlock`      NO rename                   → `tools`
//   `ToolKey`              `rename_all = "camelCase"`  → `readSkill`, `webSearch`,
//                                                        `fetchContent`
//   `UnsupportedReason`    `rename_all = "camelCase"`  → `bashPatternRules`,
//                                                        `pathPatternRules`,
//                                                        `nonPathToolPatternRules`
//   `FrontmatterNote`      `rename_all = "camelCase"`, EXTERNALLY tagged
//
// A `rename_all` on a struct does NOT reach a nested type, which is why
// `whole_tool` stays snake_case inside a camelCase `AgentDefinitionReportDto`. Do not
// "fix" it here: the fix, if it ever happens, is a `rename_all` on the Rust
// `Rules`, landed in the same change that re-pins `a_permission_block_serializes_in_file_order`.
//
// The narrowing-only invariant the Rust module pins, and which these types must
// keep un-widenable: *"No shape in this module can express 'allow beyond the
// user's policy' — the actions are exactly `allow | ask | deny` and a per-agent
// `allow` is at most a no-op on the outside of the user's boundary."* Widening
// `AgentPermissionAction` past those three verbs turns the type into a grant.
// ═══════════════════════════════════════════════════════════════════════════

/** One of the three verdicts a declared rule can carry (the Rust `Action`,
 *  `rename_all = "lowercase"`). EXACTLY three — see the narrowing-only note
 *  above the block. */
export type AgentPermissionAction = "allow" | "ask" | "deny";

/** Why a rule could not be used (the Rust `UnsupportedReason`,
 *  `rename_all = "camelCase"`). Three variants, one per pattern CLASS:
 *  `bashPatternRules` for opencode `bash`-style patterns over command text,
 *  `pathPatternRules` for a pattern map on a recognised path-taking tool, and
 *  `nonPathToolPatternRules` for a pattern map on a tool with no path parameter
 *  at all, so no path resolution could ever apply to it. All three are parsed
 *  and ANNOUNCED, never enforced — by a matcher (command text) or by a path
 *  resolution (path map) that this layer deliberately does not do. A
 *  `ToolKey::Unrecognized` key gets NEITHER variant. */
export type AgentUnsupportedReason =
  | "bashPatternRules"
  | "pathPatternRules"
  | "nonPathToolPatternRules";

/** One rule of a path-taking tool's ORDERED pattern→action map (the Rust
 *  `Rule`; no `rename_all`, so both keys are already lowercase).
 *  ORDERED: opencode resolves a tool's pattern object in file order and the
 *  LAST matching rule wins — which is why the `"*"` catch-all is written FIRST
 *  and the specifics after it carve out exceptions. Nothing sorts this list. */
export interface AgentPermissionRule {
  pattern: string;
  action: AgentPermissionAction;
}

/** One tool's ruleset (the Rust `Rules`; no `rename_all`).
 *
 *  `whole_tool` is **snake_case** — a struct-level `rename_all` on the parent
 *  DTO never reaches this nested type, and this is the one key in the whole
 *  mirror a camelCase guess would get wrong in silence. */
export interface AgentPermissionRules {
  patterns: AgentPermissionRule[];
  /** True when the file wrote a BARE verdict (`bash: deny`), so the action
   *  applies to ANY argument. Rust stores that as the catch-all `"*"` row PLUS
   *  this flag; an explicit `{"*": deny}` map is the same row with this `false`.
   *  The distinction is why the field exists — "the file said tool-wide" is not
   *  the same claim as "the file said star", and the row renders them
   *  differently. */
  whole_tool: boolean;
}

/** The per-tool discriminant (the Rust `ToolKey`, `rename_all = "camelCase"`,
 *  EXTERNALLY tagged).
 *
 *  The two arms are NOT one string union: the eleven recognised keys arrive as
 *  their camelCase verb, and `ToolKey::Unrecognized(String)` arrives as the
 *  tagged OBJECT `{"unrecognized":"glob"}` — serde wraps a tuple element that is
 *  an enum, so its verbatim name survives. An unrecognised key is a FIRST-CLASS
 *  case, never a drop: the silent-drop class #101 exists to fix has no path
 *  through this type. Note this is deliberately NOT widened with `(string & {})`
 *  — the wire never sends a bare unknown string, and admitting one would let a
 *  typo of a recognised key type-check. */
export type AgentToolKey =
  | "edit"
  | "read"
  | "bash"
  | "write"
  | "find"
  | "grep"
  | "ls"
  /** The frontmatter key is `read_skill`. */
  | "readSkill"
  /** The `permission:`-block `ask:` KEY — the SAME spelling as the advertised
   *  `ask` tool, not a different word. A whole-tool `ask: deny` removes the
   *  child's `ask` tool by the advertisement-drop route (no gate verdict —
   *  `policy_verdict` answers `None`), but ONLY where some rung produced a tool
   *  list that names it — the definition's `tools:`, a settings
   *  `agentOverrides[].tools`, or an explicit `subagent({tools: […]})` param.
   *  With no such list there is nothing to drop and the deny does nothing.
   *  See ADR 0136. */
  | "ask"
  | "webSearch"
  | "fetchContent"
  /** Any other tool name (opencode has `glob`, `task`, `lsp`, …), kept verbatim
   *  so the ruleset stays REPRESENTABLE. */
  | { unrecognized: string };

/** The FULL declared block, IN FILE ORDER (the Rust `PermissionBlock`; no
 *  `rename_all`).
 *
 *  `tools` is an ORDERED ARRAY OF PAIRS, because Rust serializes
 *  `Vec<(ToolKey, Rules)>` as a 2-element JSON array — `[["edit", {…}], …]` —
 *  NOT as an object. A `{ edit: {…} }` literal here would not type-check, and
 *  that is the point: a map cannot hold two tools in an order, and last-match-
 *  wins ordering is the whole semantics of the block. */
export interface AgentPermissionBlock {
  tools: [AgentToolKey, AgentPermissionRules][];
}

/** One "the file said something the reader does not understand" note (the Rust
 *  `FrontmatterNote`) — the ANNOUNCE half of #101: a report, never an error.
 *
 *  EXTERNALLY tagged: one object keyed by the camelCase variant name, e.g.
 *  `{"unknownKey":"mode"}`. It is NOT `{kind:"unknownKey", value:"mode"}` —
 *  `#[serde(tag = "kind")]` was tried and REJECTED, because serde's
 *  internally-tagged representation can only tag payloads that serialize as a
 *  MAP and every payload here is a bare `String`/unit, so it would compile and
 *  then fail at RUNTIME on the first wire send. Pinned in Rust by
 *  `frontmatter_notes_serialize_as_a_tagged_object_per_note`; read here by
 *  discriminating on the KEY, which is the only thing the wire carries. */
export type AgentFrontmatterNote =
  /** A top-level frontmatter key the desktop does not read (`mode:`,
   *  `temperature:`). `{"unknownKey":"permission"}` means the `permission:` line
   *  yielded NOTHING readable — the key itself is known. */
  | { unknownKey: string }
  /** A recognised-but-unpoliced tool name, kept verbatim. */
  | { unrecognizedToolKey: string }
  /** A pattern block this desktop does not police (either reason class — see
   *  [`AgentUnsupportedReason`]): parsed, announced unsupported, never enforced. */
  | { unsupportedUnvalidatedMatcher: AgentUnsupportedReason }
  /** A verdict the parser does not recognise — the unknown spelling, verbatim. */
  | { unknownAction: string };


/**
 * One field-triple of the Agents modal's report (the Rust `OverrideFields`).
 * The four `Option`s are serialized ALWAYS PRESENT — no `skip_serializing_if`
 * — so "this column has no value" arrives as `null` and the fields are
 * `… | null`, NOT optional. That is the deliberate opposite of `AgentOverride`,
 * where absence is the only meaning of "does not speak": these are ROWS of a
 * report the modal renders (as `Inherits parent`), not the stored document.
 */
export interface AgentOverrideFields {
  model: string | null;
  thinking: string | null;
  tools: string[] | null;
  /** The declared `permission:` ruleset as THIS layer sees it (issue #101).
   *  Only the `file` column can ever be non-`null`: the stored entry has no
   *  `permission` key at all (ADR 0066's shape is `model`/`thinking`/`tools`,
   *  and absence is its ONLY meaning), so `override.permission` is `null` by
   *  construction. The column exists anyway so the three columns stay ONE
   *  shape, which is what lets the wire pin iterate the same four keys over
   *  each of them. */
  permission: AgentPermissionBlock | null;
}


/** Which layer supplied each of the report's four fields (the Rust
 *  `SourceFields`). */
export interface AgentOverrideSources {
  model: OverrideSource;
  thinking: OverrideSource;
  tools: OverrideSource;
  /** Which layer supplied `permission` (issue #101). There is NO settings.json
   *  permission layer, so Rust reports `file` exactly when the definition
   *  declared a block and `parent` when it did not — NEVER `override`, and NO
   *  fourth `OverrideSource` variant exists for it. Verified against the actual
   *  enum (`launch.rs`): `OverrideSource` is `Override | File | Parent`, three
   *  variants, and the permission layer REUSES it rather than inventing a word. */
  permission: OverrideSource;
}


/** One row of `list_agent_definition_reports` (camelCase over IPC — the Rust `AgentDefinitionReportDto`). */
export interface AgentDefinitionReportDto {
  name: string;
  description: string;
  scope: "space" | "user";
  /** The DEFINITION FILE's path. */
  path: string;
  /** The frontmatter VERBATIM — before any filtering, so the row can say what the file actually said. */
  file: AgentOverrideFields;
  /** The STORED entry VERBATIM (not the resolver's output), so a stale pin stays visible. Rust spells this `override_` (a keyword); the wire name is `override`. */
  override: AgentOverrideFields;
  /** What the dispatch will launch with — produced by the resolver itself. */
  effective: AgentOverrideFields;
  /** Which layer supplied each of those three values. */
  source: AgentOverrideSources;
  /** The entries this name EXCLUDED by shadowing (ADR 0065) — a REPORT
   *  rendered on this row, never a row of its own. REQUIRED, not optional:
   *  the Rust DTO always serializes the Vec (empty as `[]`), exactly like
   *  `SkillInfo.shadowed`, and `SkillsDialog`'s `?? []` tolerance is a
   *  defence for old rows, not a licence to omit it here. */
  shadowed: ShadowedAgent[];
  /** The definition file's declared `permission:` block, VERBATIM (issue #101),
   *  or `null` when the file does not speak about permissions.
   *
   *  The wire name is `filePermission` — the Rust field is `file_permission`
   *  under the DTO's `rename_all = "camelCase"`, and it is NOT `permission`:
   *  `permission` is the name of the three COLUMN structs' fourth field
   *  (`AgentOverrideFields.permission`), which carries the same block from one
   *  layer's point of view. This one is the row-level "what the file declared"
   *  copy, and it is deliberately NOT an effective verdict — the gate's
   *  strict-of-two merge against the user's policy is a RUNTIME decision, so no
   *  static row can report it.
   *
   *  `Option` on the Rust side and therefore `| null` here (NOT `?`): the DTO
   *  has no `skip_serializing_if`, so the key always arrives. */
  filePermission: AgentPermissionBlock | null;
  /** The file-READ announce notes (issue #101): unknown top-level keys,
   *  unrecognised tool keys, unsupported bash-pattern rows, unknown verdicts.
   *  REQUIRED, not optional, on the `shadowed` precedent — Rust always
   *  serializes the `Vec` (empty as `[]`, never `null`), and a clean file's `[]`
   *  renders nothing. */
  frontmatterNotes: AgentFrontmatterNote[];
  /** (ADR 0126) The tool names the app-wide enabled-tools gate REMOVED, when it
   *  emptied the winning layer's list entirely — the same names the `subagent`
   *  dispatch refuses with. `[]` means nothing was refused.
   *
   *  REQUIRED, not `?` and not `| null`, on the `shadowed` / `frontmatterNotes`
   *  precedent: Rust fills it with `unwrap_or_default()`, so it always
   *  serializes the `Vec` and the key always arrives (empty as `[]`).
   *
   *  The row needs it because the two columns cannot say it: a definition whose
   *  whole `tools:` list is unchecked leaves `file` verbatim (ADR 0068) and
   *  `effective` empty, and an empty `effective` is indistinguishable from
   *  "this layer named no tool" — which the row would render as `runs: —` and
   *  read as inheritance. That is the lie ADR 0126 exists to stop. */
  toolsRefused: string[];
}


/** One Skill excluded by **shadowing** (camelCase over IPC — Rust `skills::Shadowed`).
 *  It has NO `$` mention route and no `read_skill` route in this Space: another
 *  root contributed the same name first, and name is a Skill's identity (ADR 0065).
 *  Rendered as a report, never as a row. */
export interface ShadowedSkill {
  name: string;
  /** Canonical path to the shadowed SKILL.md. */
  path: string;
  scope: "space" | "user";
}


/** One Agent definition excluded by **shadowing** (camelCase over IPC — the same
 *  Rust `skills::Shadowed<T>` the Skill row above is). A DELIBERATE two-line NAME
 *  duplicate of `ShadowedSkill`, not a shape duplicate: Rust ships ONE generic
 *  `Shadowed<T>` for both surfaces, but this file names its wire types per
 *  surface (`SkillInfo` / `AgentDefinitionDto`), and reusing `ShadowedSkill` on
 *  an Agent row would make that interface's own doc-comment ("One Skill excluded
 *  by shadowing") a lie. Two lines of structural duplicate is the cheaper lie. */
export interface ShadowedAgent {
  name: string;
  /** Canonical path to the shadowed agent definition file. */
  path: string;
  scope: "space" | "user";
}


/** One discovered skill (camelCase over IPC — the Rust `SkillInfo`). */
export interface SkillInfo {
  name: string;
  description: string;
  path: string;
  dir: string;
  scope: "space" | "user";
  /** The SKILL.md content minus the frontmatter (the injected block's BODY). */
  body: string;
  /** Frontmatter `disable-model-invocation: true` — the Agent is not OFFERED
   *  this skill: the live skill tools drop it (sooner than the session's frozen
   *  `<skills>` prompt section does — ADR 0036), and a `$name` Mention reaches
   *  it WHENEVER the mention grammar can carry the name (`isMentionableSkillName`). */
  disableModelInvocation: boolean;
  /** The entries this row EXCLUDED by shadowing (ADR 0065 — name is a Skill's
   *  identity, so the later root's same-named `SKILL.md` never becomes a route).
   *  REQUIRED because the Rust DTO always serializes the `Vec` (empty as `[]`).
   *  UI-only, never sent to the model. */
  shadowed: ShadowedSkill[];
}


/** One installed Git skill remote (camelCase over IPC — the Rust `SkillRemoteDto`). */
export interface SkillRemoteDto {
  id: string;
  name: string;
  url: string;
  branch: string | null;
  commit: string | null;
  installedSkills: string[];
  installedAgents: string[];
  installedAt: number;
  updatedAt: number;
}


/** One Listing (the file completion's) — camelCase over IPC, the Rust `ListingDto`. */
export interface ListingDto {
  /** Paths RELATIVE to the Space root, `/`-separated, sorted. */
  entries: string[];
  /** The walk hit `MAX_PICKER_ENTRIES` — the picker says so instead of lying. */
  truncated: boolean;
}


/**
 * One row of an out-of-Space **Directory completion** (ADR 0035 — the Rust
 * `CompletionEntryDto`). The three strings differ on purpose: `name` is what the
 * renderer filters, `display` is what it shows (`~/…` when under the home
 * directory), and `insert` is the ABSOLUTE path that lands in the draft —
 * NOTHING in this app expands a tilde, so the abbreviation is display-only and
 * must never be inserted.
 */
export interface CompletionEntryDto {
  /** The entry's own name, no trailing separator (what the filter matches). */
  name: string;
  /** ABSOLUTE, `/`-separated — this is what lands in the draft. */
  insert: string;
  /** `~/…` when under the home directory, else the same as `insert`. */
  display: string;
  /** A directory: the row descends (and keeps the `?`) instead of finishing. */
  isDir: boolean;
}


/**
 * ONE directory's worth of completion rows (ADR 0035 — the Rust
 * `CompletionDirDto`). The whole directory comes back UNFILTERED so the renderer
 * keeps filtering synchronously and a fetch happens only when the token's
 * DIRECTORY part changes.
 */
/** One board column WITH its cards.
 *
 * THE CARD LIST IS THE ONE FIELD WITH NO READER ANY MORE. `StageWithTasks` is what
 * `get_board` answers and what `store/tasks`'s `boardsBySpace` held, so both are
 * gone with the Task board — but the TYPE is kept because the two workflow-pure
 * test files (`workflowEdgeWrite.test.ts`, `workflowGraph.test.ts`) build columns
 * out of it, and the shape it pins is still the shape the Rust command answers.
 * Deleting it would have meant rewriting those fixtures to a type that does not
 * exist, which is a worse outcome than one unreferenced interface. */
export interface StageWithTasks {
  stage: StageDto;
  tasks: TaskCardView[];
}

export interface CompletionDirDto {
  entries: CompletionEntryDto[];
  /** The cap trimmed the directory — the picker says so instead of lying. */
  truncated: boolean;
}


export interface HistoryPage {
  rows: MessageRow[];
  hasMore: boolean;
  todos?: unknown[] | null;
}


/** The `session-titled` payload: a generated session title. */
export interface SessionTitledPayload {
  sessionId: string;
  title: string;
}


/**
 * An `interactive-request-close` event payload (the Rust `SudoPromptCleanup` drop
 * guard emits it when a `sudo_exec` sub-prompt is DROPPED — a turn cancel
 * skips the flow's exit-path cleanup, so the modal must be closed here). The
 * `requestId` is the sub-prompt's derived id (`"{id}:confirm"` /
 * `"{id}:password"`).
 */
export interface InteractiveRequestClosePayload {
  sessionId: string;
  requestId: string;
}


// ---------------------------------------------------------------------------
// Window state (Linux tiling / snap detection)
// ---------------------------------------------------------------------------

export interface WindowFrameState {
  isTiled: boolean;
  isMaximized: boolean;
  isFullscreen: boolean;
  native: boolean;
}


/** The `attention-alert-clicked` payload: the session the alert names — the
 *  already-resolved PARENT id the click token carries, so a click on a child's
 *  question lands on the parent. Lives beside `WindowFrameState` because the
 *  click route is the PUSH half of a window interaction (the notification's
 *  click raises the window, then names the Session to open). */
export interface AttentionAlertClickedPayload {
  token: string;
}

/** The `attention-alert-sound` payload: the logical preset id, verbatim from `settings.json`. Not text — nothing here trims, caps, or validates it (ADR 0135). */
export interface AttentionAlertSoundPayload {
  sound: string;
}


// ---------------------------------------------------------------------------
// Provider auth + budget (the LiteLLM connection suite, #126 / #127 / #132)
// ---------------------------------------------------------------------------

/**
 * The interactive login's wire steps (T5/T6 — the landed `ProviderLoginStep`,
 * declared in `agent/provider_auth/litellm_oauth.rs` and re-exported by
 * `commands/settings.rs`, so the IPC surface and the Rust flow share ONE type).
 *
 * Tagged `status` on the wire. The enum carries `rename_all = "camelCase"` (the
 * VARIANTS: `devicePending` / `chooseTeam` / `authenticated`) AND
 * `rename_all_fields = "camelCase"` (the FIELDS: `loginId`, `pollSecret`,
 * `userCode`, `verificationUrl`) — serde's `rename_all` on an enum renames the
 * variants ONLY, so without the second attribute the struct variants would ship
 * snake_case to the renderer; `provider_login_step_serializes_camelcase_with_a_status_tag`
 * pins both. `Serialize`-only — the renderer never sends a step back.
 *
 * The snake_case FastAPI wire never crosses into TS: it lives entirely inside
 * the Rust half (`cli_sso.rs` / `litellm_oauth.rs` parse the proxy's snake_case
 * documents and this DTO is what the IPC layer answers with).
 *
 * The UI drives a state machine off this: `devicePending` → poll
 * `providerLoginSsoPoll` every 2 s (the cadence `cli_sso::SSO_POLL_INTERVAL`
 * pins); `chooseTeam` → render the team list and call
 * `providerLoginSsoChooseTeam`; `authenticated` → done. NOTE there is NO
 * `expired` variant: expiry arrives as the POLL's error (the HTTP-400
 * `SettingsError` sentence), which the UI treats as terminal.
 */
export type ProviderLoginStep =
  /** A credential is stored for the provider (PKCE success, device-flow success, or a paste). */
  | { status: "authenticated" }
  /** The legacy CLI-SSO device flow: show `userCode`, open `verificationUrl`, poll. */
  | {
      status: "devicePending";
      loginId: string;
      pollSecret: string;
      userCode: string;
      verificationUrl: string;
    }
  /** The device flow needs a team choice: render `teams`, then re-poll with the pick. */
  | {
      status: "chooseTeam";
      loginId: string;
      pollSecret: string;
      teams: TeamDto[];
    };

/** One team row for the `chooseTeam` step (the landed `TeamDto` — `rename_all = "camelCase"`: `teamId`, `teamAlias`; `Serialize`-only). */
export interface TeamDto {
  teamId: string;
  teamAlias: string;
}

/**
 * One budget row for one entitlement hop (the landed `ProviderBudgetDto`,
 * `commands/settings.rs` — `rename_all = "camelCase"`, `Serialize`-only).
 *
 * `level` is `"key"` | `"user"` | `"team"` — which endpoint the row describes.
 * `entitled` is `true` for EVERY row the ledger emits: a hop the key may not
 * read contributes NO row at all, so "not offered" is the ABSENCE of a row (the
 * frontend's existing empty-state pattern) rather than an `entitled: false`
 * row — the UI never renders the false arm because the wire never ships it
 * (`provider_budget_rows_are_camelcase_and_only_cover_entitled_hops` pins it).
 *
 * Every figure is `Option` on the Rust side (`#[serde(default)]`-free `Option`
 * fields under the struct's `rename_all`, so the key ALWAYS arrives and holds
 * `null` when the endpoint reported no figure). A `null` renders as NOTHING —
 * NEVER as `0` — which is exactly `moneyOf`'s rule. `remaining` is present only
 * when BOTH `spend` and `maxBudget` are known and the budget is positive (an
 * unlimited key has no remaining to show).
 */
export interface ProviderBudgetRowDto {
  level: "key" | "user" | "team";
  entitled: boolean;
  /** The user id or the team alias (`null` for the key row — the proxy does not name it here). */
  label: string | null;
  spend: number | null;
  maxBudget: number | null;
  /** `maxBudget - spend`, only when both are known and the budget is positive. */
  remaining: number | null;
  /** The ISO8601 budget-reset instant as the proxy reported it. */
  budgetResetAt: string | null;
}

/**
 * One provider's budget rows (the landed `ProviderBudgetDtoResponse`,
 * `commands/settings.rs` — `rename_all = "camelCase"`).
 *
 * `getProviderBudget` returns an ARRAY of these — EVERY provider's rows in one
 * call, not one provider's nullable figure — so the Settings page selects the
 * row set it needs by `providerId`.
 */
export interface ProviderBudgetDto {
  providerId: string;
  rows: ProviderBudgetRowDto[];
}

// ---------------------------------------------------------------------------
// The desktop-owned Search provider (ADR 0121, Task 5)
// ---------------------------------------------------------------------------

/**
 * The STATE of one desktop-owned Search provider's API key (the landed
 * `SearchProviderKeyDto`, `commands/search_providers.rs` — `rename_all =
 * "camelCase"`, `Serialize`-only).
 *
 * NO KEY FIELD, and that is the shape rather than an omission: the read is a
 * projection of whether a row EXISTS, so a stored secret cannot cross IPC to be
 * rendered in a text field. The Settings row this feeds is therefore WRITE-ONLY — an
 * empty field, a "Not configured" placeholder, and a badge for the state. The
 * model-provider rows echo their stored key; this one cannot.
 *
 * `hasEnvOverride` is why the DTO is not just a boolean: credential resolution is
 * env-first, then the stored row (`agent/host_tools/exec/search.rs`, matching the
 * crate's `web/config.rs` layering), so with `SPECSTREAM_API_KEY` exported the stored
 * value is IGNORED. Precedence a person cannot see reads as a broken app — editing the
 * field changes nothing — so the row states it.
 *
 * The value is QUERIED, not carried in the settings document, which is why there is no
 * `AppSettings` field for it and no copy of it in the settings fixtures (the 13-file
 * cascade a real settings field costs does not fire here; `subagent_dead_bound_secs` is
 * the precedent for a setting with no TS mirror at all — this has a mirror, just not a
 * settings-document field).
 */
export interface SearchProviderKeyDto {
  /** The storage key this row describes (`"specstream"` today). */
  providerId: string;
  /** A key IS stored for this provider. `false` is an answer, not a failure. */
  configured: boolean;
  /** `SPECSTREAM_API_KEY` is set and non-blank, so the stored value is not in force. */
  hasEnvOverride: boolean;
}
