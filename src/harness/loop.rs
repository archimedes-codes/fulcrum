//! The native agent loop (native-agent-harness Task 6 — the core of
//! Phase 2): one in-process `AgentLoop` (a tokio task) per native session
//! owns the conversation's control flow: it receives prompts, runs the
//! model → tool → retry/compaction loop, emits the normalized events
//! (the SAME `RpcEvent` shapes an external session emits — the loop runs
//! them through the existing `normalize` + `compute_display_rows` +
//! `Store::persist_display` pipeline, so the frontend is unchanged), and
//! persists the provider transcript through the `Store` seam (the
//! `native_messages` table).
//!
//! Tools are dispatched IN-PROCESS (the native `ToolRegistry`): the
//! built-ins (Task 1's `execute_tool`) + the suite tools (the in-process
//! cores of the interactive channel — `todo_apply` /
//! `sudo_run_flow` / the in-process `ask` waiter) + `subagent` (the
//! parent's `SubagentDispatcher` — the `WorkerManager`'s `dispatch_subagent`
//! flow spawns a WORKER child process (the ADR 0025 re-plumb: the
//! in-process `AgentLoop` child is GONE — the child's transcript persists
//! as an ephemeral `is_subagent` `sessions` row). A permission gate precedes
//! every tool call the file-access policy (ADR 0030) sends to `Ask`: a
//! trusted Space is auto-approved (ADR 0010), a deny is a tool-result
//! error `"permission denied"`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex as StdMutex};

use serde_json::{json, Value};
use tokio::sync::{mpsc, watch, Mutex as TokioMutex};
use tokio_util::sync::CancellationToken;

use crate::events::CompactionReason;
use crate::events::EventSink;
use crate::events::RpcEvent;
use crate::harness::catalog::{Model, ModelCatalog};
use crate::harness::compact::{self, Compactor};
use crate::harness::dispatch::SubagentDispatcher;
use crate::harness::model_key::ModelKey;
use crate::harness::provider::{
    ChatMessage, ChatRole, FinishReason, MessageContent, ModelOptions, ModelRequest, Provider,
    ProviderError, ToolSpec,
};
use crate::harness::retry::RetryPolicy;
use crate::harness::store::Store;
use crate::interactive::{
    CachedPassword, PendingInteractive, PendingSudo, RealSudoRunner, SudoRunner,
};
use crate::mcp::{McpManager, OpenRequester};
use crate::normalize::{ThoughtState, TurnState};
use crate::permission::PendingPermissions;
use crate::policy::FilePolicy;
use crate::todo::TodoStore;
use crate::tools::ImageRef;
#[cfg(test)]
use crate::tools::{ContentBlock, ToolResult};
use crate::trust::TrustSource;

/// A prompt to the loop (the `prompt_queue` item): the text + the image
/// attachments (`ImageRef` — the pi `ImageContent` shape; the manager
/// maps the wire `ImagePayload` onto it). An empty `images` is a
/// text-only prompt (the common case).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptTurn {
    pub text: String,
    pub images: Vec<ImageRef>,
}

/// Disambiguation alias for `PromptTurn` (see CONTEXT.md: bare `prompt`
/// refers to permission prompts). Kept for backward compatibility.
pub type Prompt = PromptTurn;

/// A control command to the loop (the `control_queue` item — the
/// `set_config_option` native branch routes the model / thinking-level
/// changes here; the loop applies them via `set_model` /
/// `set_thinking_level` when idle).
#[derive(Debug, Clone)]
pub enum ControlCmd {
    /// Switch the model (the `Compactor` is rebuilt — the context window
    /// is per-model).
    SetModel(Model),
    /// Set the thinking level (`None` = the model's default).
    SetThinkingLevel(Option<String>),
    /// Compact NOW (the `/compact` Composer command — ADR 0044). Applied when
    /// IDLE — a command sent mid-turn queues behind the turn, the same rule as
    /// `SetModel`. `instructions` are the user's extra summary instructions.
    Compact { instructions: Option<String> },
    /// (Fulcrum T3) Replace the loop's PACKAGED desktop config — the
    /// `config-update` push's landing point.
    ///
    /// Each field is an `Option` and `None` means "leave that one alone", so a
    /// partial push cannot wipe a knob the Supervisor did not intend to change.
    /// `file_policy` / `web` are applied to the permission cluster immediately
    /// (so a mid-turn push is seen by the NEXT tool call's `to_tool_ctx`, and
    /// certainly by the next turn's `refresh`); `agent_overrides` is the
    /// dispatch-time layer and is simply stored for the next
    /// `resolve_launch`.
    ConfigUpdate {
        file_policy: Option<crate::policy::FilePolicy>,
        web: Option<crate::web::config::WebSettings>,
        agent_overrides:
            Option<std::collections::HashMap<String, crate::config_types::AgentOverrideFields>>,
        // (ADR 0140) The tool allowlist and the rendered prompt, the two
        // Settings knobs a running session must see without a restart.
        enabled_tools: Option<Vec<String>>,
        system_prompt: Option<String>,
    },
}

/// A compaction the loop must run before its next model call, and what to
/// report it as (`reason` is a UI contract — ADR 0045, and [`CompactionReason`]
/// is its vocabulary; `will_retry` is true only for overflow recovery, where
/// the turn continues on the other side of the indicator with the SAME model
/// call).
///
/// This replaced the `force_compact: bool` flag, which could carry the
/// instruction "compact" but not the reason the mid-turn caller needed to
/// report: an overflow recovery and a threshold check looked identical on the
/// wire (and the flag never had a production caller until the overflow).
#[derive(Debug, Clone, Copy)]
pub(crate) struct CompactionTrigger {
    pub reason: CompactionReason,
    pub will_retry: bool,
}

/// What [`AgentLoop::run_compaction`] decided, and therefore what the turn does
/// next. The three-way shape exists because the two ways a compaction shrinks
/// nothing are NOT the same fact: `Skipped` proves the kept tail alone is over
/// the window (a second request cannot succeed), while `Failed` proves only
/// that the summary call did not — a transient mechanism failure that says
/// nothing about the turn's own request. Collapsing both into one boolean is
/// what made an overflow recovery abandon a turn it should have re-issued
/// (issue #90).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CompactionRan {
    /// The older messages were replaced by a summary: the transcript shrank.
    Compacted,
    /// Nothing old enough to summarize (`older` empty) — the transcript is
    /// unchanged and, for an overflow, a second request is provably doomed.
    Skipped,
    /// The summary call errored: the transcript is intact and the failure is
    /// the SUMMARY's, not the turn's.
    Failed,
}

/// The "compact before the next model call" state of ONE turn (finding 6).
/// Its lifetime is ONE TURN, and [`TurnControl::enter_turn`] is the ONLY way
/// to clear it — called from `begin_turn`, so a trigger a PREVIOUS turn
/// queued can never survive into the next prompt.
///
/// Both producers set it and `continue` straight to the loop top, where the
/// cancellation check runs FIRST, so a Stop that lands as the overflow is
/// handled settles the turn (`settle_cancelled`) without ever taking the
/// trigger — leaving it armed would make the NEXT prompt run the canceled
/// turn's overflow recovery (and, when that compaction shrinks nothing, end
/// the new turn as an error before its own model call). That used to be a
/// `pub` field with a clear the turn had to remember to perform; it is now a
/// private latch behind a method, so the invariant is enforced by the type
/// instead of by a comment — the pin is
/// `a_stale_overflow_trigger_does_not_hijack_the_next_turn`.
///
/// `CompactionRan` deliberately does NOT live here: it is a FUNCTION RESULT
/// (returned by [`AgentLoop::run_compaction`], consumed by the overflow
/// caller), not one-turn state that needs clearing — bending it into a field
/// would change the live by-value flow for no invariant gained. This bundle
/// owns the TRIGGER; the verdict stays the return value.
#[derive(Default)]
pub(crate) struct TurnControl {
    force_compact: Option<CompactionTrigger>,
}

impl TurnControl {
    /// The ONE clear: called at the top of every turn, dropping whatever a
    /// previous turn left behind (see the struct doc — a Stop racing an
    /// overflow recovery exits BEFORE the trigger is consumed).
    fn enter_turn(&mut self) {
        self.force_compact = None;
    }

    /// Queue a compaction for the next model call of THIS turn. The typed
    /// entry point for every producer (both overflow sites — and the tests
    /// that pre-arm a trigger), so a malformed trigger cannot be built.
    fn arm(&mut self, reason: CompactionReason, will_retry: bool) {
        self.force_compact = Some(CompactionTrigger { reason, will_retry });
    }

    /// Take the queued trigger, if any (the compaction check at the top of
    /// the model-call loop; taking it is what makes it one-shot).
    fn take(&mut self) -> Option<CompactionTrigger> {
        self.force_compact.take()
    }
}

/// The suite's `sudo_exec` state (the frame-free core's dependencies —
/// `runner` / `pending_sudo` / `sudo_password`, mirroring the
/// `SessionDriver` fields).
#[derive(Clone)]
pub struct SudoDeps {
    pub runner: Arc<dyn SudoRunner>,
    pub pending_sudo: PendingSudo,
    pub sudo_password: Arc<TokioMutex<HashMap<String, CachedPassword>>>,
}

impl Default for SudoDeps {
    fn default() -> Self {
        Self {
            runner: Arc::new(RealSudoRunner),
            pending_sudo: Arc::new(TokioMutex::new(HashMap::new())),
            sudo_password: Arc::new(TokioMutex::new(HashMap::new())),
        }
    }
}

/// (finding 6) The permission cluster: the state the file-access policy
/// (ADR 0030) judges a tool call with, and the state every `ToolCtx` carries
/// so the executor enforces the SAME decision the gate made. The eight
/// fields moved out of [`AgentLoop`] verbatim (four frozen at construction,
/// three refreshed once per turn, one per-agent narrowing) plus `web` and
/// `render_requester` — the two that share the per-turn refresh cadence AND
/// ride the same single `ToolCtx` construction, so splitting them off would
/// re-open the construction this bundle exists to own.
///
/// Lifetime is the SESSION (the loop task owns it): `new` computes the
/// frozen half from the ONE `$HOME` read, `refresh` re-reads the per-turn
/// half at the top of every `handle_prompt`, and `to_tool_ctx` is the ONE
/// place a `ToolCtx` is built. `space_cwd` deliberately STAYS an `AgentLoop`
/// field — it is the `ToolCtx`'s `cwd` but also the write-boundary root, the
/// trust lookup key, and the subagent parent's cwd, none of which is
/// permission state — so it arrives as `to_tool_ctx`'s argument, as does the
/// turn's cancel token (a per-CALL value, never loop state).
///
/// Fields are `pub(super)`: the gate (`loop::gate`), the dispatcher
/// (`loop::tools`), the turn (`loop::turn`) and the loop's own tests read
/// them the way they read the flat fields before — `self.permissions.<field>`
/// — with no accessor explosion.
pub(crate) struct PermissionContext {
    // ── frozen at construction (ADR 0030) — the ONE `$HOME` read ──
    /// (ADR 0030) The session's READ boundary — `cwd` + the discovery roots
    /// (user + space level), computed ONCE at construction (the boundary is
    /// frozen for the session's life: a skill dir created mid-session must
    /// not silently widen it). Handed to every `ToolCtx`.
    pub(super) read_boundary: Vec<PathBuf>,
    /// (ADR 0030) The write GUARD-MEMBERSHIP list (`boundary::protected_dirs()`
    /// — the four user-level agent-definition dirs), frozen with the boundary.
    /// Since the permissions spec's round-3 correction this is NOT a rule set:
    /// a write under one of these with no rule matching is the guard's ROW-3
    /// ASK, not a deny. It is also the list the Landlock subtraction consumes,
    /// which is why it is a plain four-path list and never rule-derived.
    pub(super) protected: Vec<PathBuf>,
    /// (T03) The DEFAULT rule set (`policy::default_rules()` — EMPTY since the
    /// round-3 correction: the four agent dirs are the guard-membership set on
    /// [`PermissionContext::protected`], not default deny rules, so the spec's
    /// single behavioural change — "today's hardcoded deny becomes an ask" — is
    /// reachable), computed ONCE at construction exactly like `protected` (the
    /// same `$HOME` read: `skills::home_dir()`), frozen for the session's life.
    /// The USER half lives in `file_policy.rules` (per-turn by Deviation 4);
    /// the two halves are concatenated per turn into [`PermissionContext::rules`].
    /// The defaults-first concat shape stays even with the default half empty:
    /// it is the contract, and it protects whatever the defaults become next.
    pub(super) default_rules: Vec<crate::policy::AccessRule>,
    /// (T03) The home `rule_for` expands a leading `~` against — the SAME
    /// value `default_rules()`/`protected_dirs()` go through, captured in
    /// `new` so no per-call `$HOME` read happens. `None` = no home: a `~`
    /// rule matches NOTHING (silently — `rule_for`'s `expand_rule_path`
    /// expands nothing against `None`; the CONSEQUENCE is pinned by
    /// `a_tilde_rule_with_home_none_matches_nothing_and_with_a_real_home_matches_and_decides`).
    pub(super) rules_home: Option<std::path::PathBuf>,
    // ── refreshed once per turn (ADR 0030 Deviation 4) ──
    /// (ADR 0030 Task 3) The file-access policy IN FORCE for the current
    /// turn — refreshed from `settings.json` at the top of every
    /// `handle_prompt` (Deviation 4: one read per turn, so every tool call
    /// in a turn agrees and a mid-turn hand-edit is observed at the NEXT
    /// prompt; the same in-process read `launch.rs` does per dispatch).
    /// `config_dir: None` → all-`Allow` (no settings layer to read).
    /// Handed to every `ToolCtx` so the executor enforces the SAME tier the
    /// gate decided, and read by the gate itself.
    pub(super) file_policy: FilePolicy,
    /// (T03) The rule list IN FORCE for the current turn:
    /// `default_rules() ++ file_policy.rules` — defaults FIRST, the
    /// CONCATENATION CONTRACT of [`crate::policy::default_rules`] (an
    /// exact-tie user `allow` must beat a rule listed before it; concatenated
    /// the other way round the allow-directory action silently no-ops),
    /// reassembled at the top of every `handle_prompt` next to the
    /// `file_policy` re-read (ONE concat per turn, so every tool call in a
    /// turn agrees). Handed to every `ToolCtx` so the gate and the
    /// executors' rule check judge the SAME list.
    ///
    /// The default half is EMPTY today ([`PermissionContext::default_rules`]),
    /// so in practice this is the user rules — but the concat keeps the
    /// contract's SHAPE so a rule the user set (or a default reintroduced)
    /// lands in the documented order rather than by accident of there being
    /// one list.
    ///
    /// INITIAL VALUE (before the first `handle_prompt`): `Vec::new()` — the
    /// same construction-time stance as `file_policy` (`FilePolicy::default()`
    /// until the first prompt; there are no tool calls before a prompt, so
    /// the empty value is inert). The concat first runs at the top of the
    /// FIRST `handle_prompt`, so the first turn's calls always see
    /// `default_rules() ++ user rules` — never `vec![]` once a prompt was
    /// handled, which is why the concat site needs no "was a turn handled
    /// yet?" branch.
    pub(super) rules: Vec<crate::policy::AccessRule>,
    /// The web tools' configuration IN FORCE for the current turn —
    /// refreshed from `settings.json` + env at the top of every
    /// `handle_prompt` alongside `file_policy` (one read per turn).
    pub(super) web: crate::web::config::WebConfig,
    // ── setter-driven (never re-read by `refresh`) ──
    /// (finding 13b) The enabled tools (`None` = ALL tools; `Some(v)` =
    /// exactly `v` — `Some(vec![])` = NO tools). A disabled tool is a
    /// tool-result error, NOT executed.
    pub(super) enabled_tools: Option<Vec<String>>,
    /// (issue #101) The per-agent permission ruleset — `None` until set, the
    /// same construction-time stance as `file_policy`. Wired via
    /// [`AgentLoop::set_permission`] by the child Worker's `core.rs` (the line
    /// that makes the gate LIVE); gate tests set it before the first prompt.
    ///
    /// A NARROWING layer only: the gate's strict-of-two merge
    /// (`gate::stricter_of_two`) can only make a call MORE restricted than
    /// `file_policy` would, never less — ADR 0030's "trust suppresses prompts
    /// but never widens a deny" applied to definitions.
    pub(super) permission_block: Option<crate::definition_permission::PermissionBlock>,
    /// Render requester for escalated web fetches (Task 7). Travels with the
    /// cluster into the ONE `ToolCtx` construction.
    pub(super) render_requester: Option<Arc<dyn crate::web::RenderRequester>>,
    /// (B1) The event sink attached by `AgentLoop::new` (via
    /// `PermissionContext::attach_tool_event_sink`, defined in `loop/emit.rs`)
    /// and copied into EVERY `ToolCtx` so the codemode bridge streams live
    /// nested-call rows. `None` until attached (and in every harness-free
    /// fixture, where emitting is a silent no-op).
    pub(super) tool_event_sink: Option<Arc<dyn crate::tools::ToolEventSink>>,
}

impl PermissionContext {
    /// Compute the frozen half from the ONE `$HOME` read the construction is
    /// allowed (the Worker process already reads `$HOME` for MCP and skill
    /// discovery — reading it per tool call is what this binding replaced),
    /// and init the per-turn half to the same inert values the flat fields
    /// carried before the first prompt.
    fn new(config_dir: Option<&Path>, space_cwd: &Path) -> Self {
        // The construction NEVER reads `settings.json` (the per-turn half
        // starts inert, exactly as the flat fields did) — `config_dir` is the
        // settings root only `refresh` consumes, carried here so the bundle's
        // two entry points share one shape.
        let _ = config_dir;
        // (ADR 0030) The boundary is computed ONCE here, not per tool call
        // (it is frozen for the session, and `read_roots` walks the tree +
        // canonicalizes). Reading `$HOME` is legitimate HERE — the Worker
        // process already does it for MCP and for skill discovery.
        let read_boundary = crate::boundary::read_roots(space_cwd);
        let protected = crate::boundary::protected_dirs();
        // (T03) The rule layer's frozen half. `default_rules()` goes through
        // the SAME `skills::home_dir()` chain `protected_dirs()` just walked,
        // so ONE binding serves both the rule set and the `~`-expansion home
        // `rule_for` needs — no second `$HOME` read after construction.
        let rules_home = crate::skills::home_dir();
        let default_rules = crate::policy::default_rules();
        Self {
            read_boundary,
            protected,
            default_rules,
            rules_home,
            // Refreshed per turn by `handle_prompt` (Deviation 4); the
            // construction value only covers a tool call made BEFORE the
            // first prompt, of which there are none.
            file_policy: FilePolicy::default(),
            // (T03) The per-turn rule list. `Vec::new()` mirrors the
            // `file_policy` default above: the concat first runs at the top
            // of `handle_prompt`, and there is no tool call before a prompt.
            rules: Vec::new(),
            web: crate::web::config::WebConfig::default(),
            enabled_tools: None,
            // (issue #101) `None` = "the file does not speak about permissions"
            // — no narrowing. Set before the first prompt by `core.rs` via
            // [`AgentLoop::set_permission`] (the child Worker) or by a gate test.
            permission_block: None,
            render_requester: None,
            // (B1) `None` until `AgentLoop::new` attaches the loop's sink
            // (this constructor cannot see the loop's sink/store/events).
            tool_event_sink: None,
        }
    }

    /// Re-apply the PACKAGED per-turn half (Fulcrum T3; was: the per-turn
    /// `settings.json` read — ADR 0030 Deviation 4).
    ///
    /// Called at the top of every `handle_prompt`, so every tool call in a turn
    /// agrees and a push that lands mid-turn is observed at the NEXT prompt —
    /// the same agreement guarantee Deviation 4 bought with its "one read per
    /// turn" rule, now without the read.
    ///
    /// `None` for either argument means "no packaged value" and produces the
    /// all-`Allow` policy + the env-only web config — BYTE-IDENTICAL to what
    /// today's `config_dir: None` case produced (ADR 0030 Deviation 2's
    /// out-of-the-box posture). That identity is what makes the additive wire
    /// safe: an old envelope decodes to `None`s and gates exactly as it does now.
    fn refresh(
        &mut self,
        file_policy: Option<&crate::policy::FilePolicy>,
        web: Option<&crate::web::config::WebSettings>,
    ) {
        self.file_policy = file_policy.cloned().unwrap_or_default();
        // (T03) The rules IN FORCE for this turn: the frozen defaults FIRST,
        // the user rules SECOND — the CONCATENATION CONTRACT of
        // `policy::default_rules()` (an exact-tie appended `allow` must beat a
        // rule listed before it; inverted, the allow-directory action silently
        // no-ops). The default half is EMPTY today (the four agent dirs are the
        // guard-membership set, not rules), so this is the user rules — but the
        // shape stays, because it is the contract and it is what protects the
        // order of whatever the defaults become. ONE concat per turn, next to
        // the `file_policy` re-apply, so the gate and the executors judge the
        // SAME list for the whole turn.
        // UNCONDITIONAL — `self.rules` starts as `Vec::new()` and is
        // overwritten here on every prompt, so it is never the empty init
        // again once a prompt has been handled.
        self.rules = {
            let mut rules = self.default_rules.clone();
            rules.extend(self.file_policy.rules.iter().cloned());
            rules
        };
        self.web = crate::web::config::WebConfig::from_web_settings(web);
    }

    /// The ONE `ToolCtx` construction (moved verbatim from `tools.rs`): the
    /// frozen boundary + guard list, the per-turn rule list and policy, the
    /// web config, and the render requester — the exact set the gate judged
    /// with, so an executor can never re-decide differently from its gate.
    ///
    /// `cwd` is the loop's `space_cwd` (an `AgentLoop` field, not permission
    /// state — see the struct doc) and `cancel` is the TURN token (a per-call
    /// value; a Stop must kill the tool child). `skill_roots: None` = the real
    /// discovery roots (the same `discover_skills` the prompt builder used) —
    /// the test seam that pins them never goes through here.
    fn to_tool_ctx(&self, cwd: PathBuf, cancel: CancellationToken) -> crate::tools::ToolCtx {
        crate::tools::ToolCtx {
            cwd,
            cancel,
            // `None` = the real discovery roots (the same
            // `discover_skills` the prompt builder used).
            skill_roots: None,
            // (ADR 0030) The frozen boundary + deny-list.
            boundary: self.read_boundary.clone(),
            protected: self.protected.clone(),
            // (T03) The rule list IN FORCE for this turn — the
            // SAME concatenated list the gate judged with (one
            // concat per turn, so gate and executor agree).
            rules: self.rules.clone(),
            // (T03) The home `rule_for` expands a `~` rule
            // against (frozen at construction — no per-call
            // `$HOME` read).
            home: self.rules_home.clone(),
            // (ADR 0030 Task 3) The policy the gate decided with
            // — the SAME per-turn value, so the executor cannot
            // re-decide differently from the gate (it enforces
            // the `Sandboxed` floor and confines `bash`).
            file_policy: self.file_policy.clone(),
            web: self.web.clone(),
            render_requester: self.render_requester.clone(),
            // (B1) The loop's event sink (attached in `AgentLoop::new`): the
            // Arc handle is COPIED so every ctx — and every clone of one —
            // streams through the SAME sink.
            event_sink: self.tool_event_sink.clone(),
        }
    }
}

/// The ceiling on CONSECUTIVE tool batches refused with an identical signature
/// (the sole producer of `RpcEvent::turn_capped`).
///
/// **3 is the consecutive RUN, not a total.** `state.identical_refusal_runs`
/// resets to 0 on any batch that is not an exact repeat of the one before it —
/// including a batch where a single call was accepted — so an agent that fixes
/// one key per turn is never bounded, however many rejections it accumulates
/// over a long prompt.
///
/// **And it is a bound on the TURN, not a budget for the prompt.**
/// `TurnLoopState` — which owns this counter — is built fresh at the top of
/// `handle_turn`, so the counter resets on the next prompt. A capped turn
/// therefore ends ONE turn; it does not stop the session from doing it again. A
/// model that repeats the pathological call across prompts gets
/// `MAX_IDENTICAL_REFUSAL_RUNS + 1` rounds PER PROMPT, forever, one user message
/// at a time — but only for a call in one of the three classes below. A repeat
/// in an UNDER-count class (that list's own examples: `ls {}`,
/// `bash {"command": 42}`, the excluded `sudo_exec` shape) is bounded by nothing
/// at all, per prompt or otherwise. Neither is the alternation run the update
/// site describes — not because a call there escapes the predicate, but because
/// the counter compares against the previous batch only, so `A, B, A, B` resets
/// it every time. The unbounded surface is wider than this paragraph can
/// enumerate; this guard's reach is what it is. So "the loop is bounded" is
/// true exactly where this guard reaches, and "the user must intervene" is
/// true even there;
/// the distinction is worth stating because the frame the user sees says only
/// the first. Nothing here escalates, disables the tool, or surfaces a
/// persistent flag — the cap is a per-turn circuit breaker, and the only
/// cross-prompt memory in this loop is the transcript itself.
///
/// # The trigger classes it catches, and the one it deliberately does not
///
/// A batch counts as a refusal run when `refused_before_the_model_could_act` (`turn.rs`)
/// answers true for EVERY call in it, and that predicate recognizes exactly
/// three shapes — all of them "the engine refused this call and told the model to
/// re-send it with correct arguments":
///
/// 1. **An extraneous top-level key** — `unknown_param_error`'s schema rule,
///    refused BEFORE dispatch. Pinned by
///    `a_run_of_identical_refused_batches_stops_the_turn_as_capped`.
/// 2. **A parse `defect`** — the payload never became a value (issue #193), so
///    `unknown_param_error`'s head arm refuses it before any spec lookup.
/// 3. **A dispatched call the EXECUTOR refused for omitting an advertised
///    `required` parameter** — the call carries neither the `required` key nor an
///    advertised alias of it, the result came back `is_error`, the call was not
///    DENIED by the permission gate, no executor attested that it ACCEPTED the
///    arguments and RAN them, and the turn was not cancelled. The
///    executor's ``missing `command` parameter`` family. Pinned by
///    `a_run_of_identical_empty_argument_batches_stops_the_turn_as_capped`.
///
///    Read the two negations as one rule with a name: class 3 means **"the executor
///    rejected the arguments"**, not "it errored and a key happened to be missing".
///    See "The general weakness class 3 cannot shake" below for what that still
///    cannot see.
///
/// Class 3 is the one the shape of the field report actually needs, and it is
/// the reason the guard is not simply "the pre-dispatch checker said no". The
/// report is one subagent making **303** `{}`-argument `bash` calls in 19
/// minutes, and `{}` carries NO keys at all — so `unknown_param_error`, which
/// reports only EXTRANEOUS keys, answers `None` (`items.is_empty()`), the call is
/// DISPATCHED, and `exec_bash` refuses with a tool-RESULT error the checker knows
/// nothing about. At classes 1–2 alone the run reset to 0 every round and this
/// guard never fired, so the burst ran on: it is exactly the shape class 3 exists
/// to catch, and it now ends at 4 rounds because of this guard and nothing else.
/// (The research also says the burst's assistant rows averaged 118 bytes — too
/// small to be a truncation — so class 2, which is Task 4's `defect` arm, is NOT
/// what catches it. The old text here claimed each of the 303 was "refused BEFORE
/// dispatch". That was false of the burst and it is why class 3 exists.)
///
/// **What it is NOT is "the tool returned `is_error`".** That reading was
/// rejected when the guard was designed and it is still rejected: a `bash`
/// command that fails twice is progress, not a stuck loop, and a false positive
/// here ends the user's prompt. Hence the `required` conjunct beside `is_error`,
/// and hence the pins on both sides of the line
/// (`a_repeated_batch_of_failing_well_formed_calls_is_never_a_refusal_run`).
///
/// # Class 3's four exclusions, all load-bearing
///
/// `is_error` + a missing advertised `required` key is NECESSARY but not
/// SUFFICIENT, and four real shapes satisfy both halves without being "the
/// engine told the model to re-send this with correct arguments". All four were
/// live false positives, and all four are excluded STRUCTURALLY — no result text
/// is matched, so rewording a sentence cannot silently disarm the guard or
/// silently re-arm it:
///
/// * **A permission DENIAL** — the gate's refusal arms in `run_tool_batch` build
///   `is_error: true` results, so an `edit` omitting `old_text`/`new_text` and
///   DENIED by the user satisfied class 3, and three identical re-sends after a
///   user said **no** settled the turn as `turn_capped`. A denial is a user
///   decision, not a mistake to correct — the claim this paragraph has always
///   made and which the code now implements. The gate's outcome is threaded to
///   the predicate as a `denied` flag from the two arms that construct it (the
///   `Ask`-answered-no arm and `Decision::Deny`), the same shape `codemode`'s
///   `run_nested` uses for its row status. Pinned by
///   `a_permission_denial_is_never_a_refusal_run`.
/// * **A `sudo_exec` sub-prompt refusal — an OVER-count, and the one that ended
///   prompts.** `sudo_exec {"command": "x"}` with `reason` OMITTED (so the
///   advertised `required: ["command", "reason"]` half holds), a DECLINED
///   confirm, and three identical re-sends: measured at **4 provider calls and
///   one `turn_capped`** before this exclusion, i.e. a user who clicked "no"
///   three times had their prompt ended as `turn_capped`. The refusal is built
///   inside `sudo_run_flow`, which the gate's two arms never reach, so the flag
///   now rides out of the flow itself: `sudo_run_flow` returns
///   `(ToolResult, bool, bool)` and `dispatch_tool` propagates it, the same shape
///   `run_nested` already returned with two. Measured after: the same shape now
///   runs unbounded, because nothing refused it any more — which is precisely why
///   class 3 exists. Pinned by
///   `a_sudo_exec_confirm_refusal_is_never_a_refusal_run`.
/// * **A call that satisfies a `required` key through an advertised ALIAS the
///   executor accepts** — `get_search_content` advertises
///   `required: ["response_id"]` while `properties` also carries `responseId`,
///   and the handler reads both spellings. A model calling with `{"responseId":
///   …}` omits the `required` spelling; when the cache evicts the handle the tool
///   answers `"Response not found"` and the guard fired — measured at 4 provider
///   calls and one `turn_capped` for a normal, recoverable step. Pinned by
///   `a_call_using_an_advertised_alias_is_never_a_refusal_run`.
/// * **A call whose command the executor ACCEPTED and RAN — the mirror of the
///   second bullet, and the one that ended prompts mid-authentication.** The same
///   `sudo_exec {"command": "x"}` with `reason` OMITTED, but this time the confirm
///   is GRANTED, the credential is supplied, the elevated command RUNS and fails on
///   a wrong password. Nothing refused anything and no argument was rejected, yet
///   `is_error` + the absent `reason` still satisfied class 3: measured at **4
///   provider calls and one `turn_capped`**. It is the worst instance in this tree
///   because the auth-failure arm's own sentence reads "the user will be re-prompted
///   on the next attempt" — the engine invites the retry, the model obeys, and four
///   obeyed invitations cut the user's prompt off in the middle of authenticating.
///   Excluded the same way as the others: `sudo_run_flow` now returns
///   `(ToolResult, bool, bool)` and its four post-run arms carry a `ran` flag, which
///   is the one place that can know. `dispatch_tool` forwards it and never decides
///   it. Pinned by `a_confirmed_sudo_exec_that_fails_is_never_a_refusal_run`.
///
///   THE CONSERVATISM THAT KEEPS THE HEADLINE PIN: `ran` means "an executor
///   ATTESTED that it accepted these arguments and ran them", and only
///   `sudo_run_flow` can attest it. `execute_tool` returns a plain `ToolResult`
///   that cannot distinguish a rejected argument list from a failed command, so
///   `dispatch_tool`'s built-in arm answers `false` and an unattested call STAYS
///   inside class 3. That is what keeps `bash {}` capping at 4 calls
///   (`a_run_of_identical_empty_argument_batches_stops_the_turn_as_capped`); marking
///   that arm `true` would silence the guard on the exact 303-call shape the whole
///   card is about.
///
/// # The general weakness class 3 cannot shake
///
/// Class 3 is an INFERENCE from two things that do not entail it: the ADVERTISED
/// shape (a `required` key the call omits) and the executor's VERDICT (`is_error`).
/// Neither requires the omission to be the CAUSE of the error. The inference is
/// wrong whenever an executor DEFAULTS a key the schema advertises as `required` —
/// the schema and the executor disagree about what is mandatory, and class 3 reads
/// the schema. Two such disagreements live in this tree:
///
/// * **`sudo_exec`'s `reason`** — `tool_specs.rs` says `required`, `sudo_run_flow`
///   reads `.unwrap_or("")`. This one was live, and the `ran` flag above overrules
///   it.
/// * **`ls`'s `path`** — advertised `required`, and `exec_ls` defaults it. Excluded
///   ONLY because the defaulted call succeeds, so `is_error` answers `false` before
///   the inference is ever drawn. Nothing here understands the disagreement: give
///   `exec_ls` one more error arm and `ls {}` becomes this same false positive with
///   no flag available to exclude it, because the built-in arm cannot attest a run.
///
/// The full fix is a "the arguments were rejected" signal threaded out of every
/// executor — `execute_tool` and its arms, the web executors, the seven board
/// verbs — which is a materially larger change than this false positive warranted,
/// and one that would have to be built so `bash {}` still counts. See
/// `refused_before_the_model_could_act` in `loop/turn.rs` for the same statement
/// beside the predicate itself.
///
/// # The known UNDER-counts (the accepted direction)
///
/// Narrower than the truth on purpose, and the trade-off is now unsoftened: a
/// stuck run that escapes these ends is bounded by NOTHING ELSE in the engine,
/// so biasing toward a MISS is a heavier decision than it used to be; a false
/// positive ends the user's prompt, which is a worse bug, and that is why the
/// classes stay at three. Named so nobody has to rediscover them:
///
/// * **`ls {}`** — `path` is advertised `required` and IS absent, but `exec_ls`
///   defaults it to the `cwd` and the call SUCCEEDS, so the `is_error` half
///   excludes it. The case that proves `required` alone is not enough, pinned by
///   the `ls` row of
///   `the_refusal_predicate_is_the_required_key_and_the_error_together`.
/// * **A `required` key present with the wrong TYPE or an empty value**
///   (`bash {"command": 42}`) — membership is what is tested, not validity.
/// * **The `sudo_exec` shape, now that its refusal is excluded.** The exclusion
///   marks the CALL as refused, so a `sudo_exec` that omits `reason` and gets a
///   confirm it ACCEPTS is no longer counted either, even though the executor
///   did refuse it. The residual for that shape is NO BOUND AT ALL — the accepted
///   gap, stated here rather than pointed at a guard that no longer exists.
///
/// NOT an under-count, and listed here only so the heading is not misread: a
/// reworded ALIAS declaration runs the OTHER way. The alias is only DESCRIBED
/// (`"Alias for response_id"`), never marked, so the rule reads that wording and
/// rewording one description makes the rule stop seeing it — the call is counted
/// again and the guard fires at 4 calls with a `turn_capped`, which is an
/// OVER-count. The pin that catches it is the BEHAVIOURAL
/// `a_call_using_an_advertised_alias_is_never_a_refusal_run`; the declaration
/// census `the_alias_rule_reads_the_wording_tool_specs_actually_uses` walks only
/// the declarations that still start `Alias for `, so rewording one of the six
/// leaves it green (measured). Its floor catches the opposite case: every
/// declaration gone, which is what would make the alias half dead code.
///
/// # What a FIFTH corridor needs, and why the `bool`s are not the guard for it
///
/// The flags say only "a person refused this call" and "an executor attested it
/// ran this call". Neither can enumerate the prompts or executors that exist, and
/// a new site that forgets to mark itself is invisible to every behavioural pin
/// above — each one scripts the shape it already knows about. A non-exhaustive
/// enum would not help either: an unhandled variant still compiles at a `matches!`.
///
/// What does survive a corridor nobody thought of is
/// [`crate::source_lints::every_denial_marking_site_in_the_batch_is_accounted`],
/// which counts the denial-marking sites AND every flag answer in
/// `run_tool_batch`'s region and reddens on a count nobody chose.
///
/// 3 is a STARTING value and is NOT a measurement of our
/// traffic. The upstream band ("stop after 2–3 identical consecutive failures")
/// is where it comes from, and whether that band transfers to this engine's model
/// mix is unverified here. The arithmetic, exactly: the initial refusal plus
/// THREE identical re-sends all run, which is `MAX_IDENTICAL_REFUSAL_RUNS + 1`
/// = 4 provider calls and 4 refused batches; the guard is consulted at the top of
/// the next iteration, so the FOURTH re-send — the fifth call — is never made. A
/// model that legitimately re-sends one refused call twice before it reads the
/// sentence is therefore well inside the bound, and one that re-sends it three
/// times is at its last tolerated round. It is a bare `const`, not a setting: not
/// on `ModelOptions`, not in `settings.json`, nothing reads it from disk. Changing
/// it is a commit, and the value that needs changing is argued for by the two
/// pins named above, not by taste.
///
/// And note WHERE it can fire: at the TOP of a loop iteration, never mid-batch.
/// `run_tool_batch`'s `join_all` is awaited without a bound of its own, so a
/// batch already in flight — including a `subagent` batch whose children are
/// themselves looping — runs to completion before the guard is consulted again.
/// The bound is on the number of consecutive refused RUNS, not on the wall-clock
/// cost of one batch and not on a total across a turn.
const MAX_IDENTICAL_REFUSAL_RUNS: u32 = 3;

/// The native agent loop (one tokio task per native session — spawned
/// via `tokio::spawn(loop.run())`).
pub struct AgentLoop {
    pub session_id: String,
    pub space_cwd: PathBuf,
    pub model: Model,
    pub provider: Box<dyn Provider>,
    pub catalog: ModelCatalog,
    /// The settings dir. HISTORICALLY this was the `settings.json` home the
    /// loop read on every turn and every dispatch; (Fulcrum T3) it reads
    /// NOTHING there any more — the five desktop-config fields ride the
    /// `StartEnv` and the `config-update` push.
    ///
    /// The field and the `new` parameter are RETAINED for signature stability
    /// (two integration fixtures outside this task's owned file set call
    /// `AgentLoop::new` positionally and pass it), and NOTHING reads it — hence
    /// the `_`-prefixed accessor below. The follow-up that widens that set
    /// should delete the parameter outright.
    #[allow(dead_code)]
    config_dir: Option<PathBuf>,
    // ── (Fulcrum T3) The PACKAGED desktop config ──
    // The five fields `settings.json` used to supply. `Option` rather than a
    // bare value because `None` is a real state with a pinned meaning: it is
    // the old envelope / the no-settings-layer case, and it must behave
    // byte-identically to today's `config_dir: None` (all-`Allow` policy,
    // env-only web, no override layer, no custom headers) — NOT to an empty
    // value that happens to look the same.
    /// The file-access policy IN FORCE (was: the per-turn `settings.json` read
    /// inside `PermissionContext::refresh`).
    packaged_file_policy: Option<crate::policy::FilePolicy>,
    /// The web tools' configuration IN FORCE (same per-turn read).
    packaged_web: Option<crate::web::config::WebSettings>,
    /// The ADR 0066 override layer, POST-FOLD (ADR 0066) — read per subagent
    /// dispatch by `resolve_launch`, never re-read from disk. `None` = a layer
    /// that cannot speak; `Some(empty)` = a live layer that says nothing
    /// (ADR 0067: both silent, one cause apart).
    packaged_agent_overrides:
        Option<std::collections::HashMap<String, crate::config_types::AgentOverrideFields>>,
    /// The user's provider rows (issue #129's fifth field). A plain `Vec`
    /// because `set_model` must treat "no rows" exactly like the old
    /// `config_dir: None` case (no headers), and an empty vec says that
    /// directly. A construction snapshot: a model switch re-resolves from here,
    /// which is today's behaviour (`config-update` deliberately does not carry
    /// it — the recorded residual hole).
    packaged_providers: Vec<crate::config_types::ProviderConfig>,
    pub store: Arc<dyn Store>,
    /// The `RpcEvent`-shaped values (the SAME vocabulary an external
    /// session emits — the driver / tests consume it). UNBOUNDED (ADR
    /// 0025: the event stream drives the Supervisor's internal
    /// bookkeeping — settle detection, the `SubagentCapture`'s
    /// `agent_settled`-adjacent signals, the debug log — a full bounded
    /// channel dropping those frames is unacceptable; the unbounded
    /// `send` never fails, so nothing is dropped).
    pub events: mpsc::UnboundedSender<RpcEvent>,
    /// The SESSION teardown token (`close_session` — `run()` exits on it;
    /// the driver tears the session down when the loop task ends).
    pub cancel: CancellationToken,
    /// The current TURN's cancel token (`cancel_session` Stop — finding
    /// 8c): SHARED with the `NativeHandle` (the handle cancels the
    /// CURRENT turn; the loop arms a fresh token per prompt — a stale
    /// cancel does not settle the next turn, and a Stop keeps the
    /// session ALIVE, matching the external `abort`). `pub` (the Worker's
    /// `build_loop` seam keeps the handle — ADR 0025 Task 2).
    pub turn_cancel: Arc<StdMutex<CancellationToken>>,
    /// The RELIABLE settle signal (finding 3): `emit` writes it on every
    /// `agent_settled` (a watch send is NEVER dropped — the settle watch
    /// fires regardless of the `events` delivery). The counter forces
    /// `changed()` to fire on every settle (a watch coalesces equal
    /// values). `pub` (the Worker's `build_loop` seam — ADR 0025 Task 2).
    pub settle_tx: watch::Sender<u64>,
    settle_count: AtomicU64,
    /// The prompt queue (the `pub` sender — `pub` so the Worker's
    /// `build_loop` seam can clone it before `tokio::spawn` (ADR 0025
    /// Task 2); the bounded channel's backpressure is the intended
    /// `send().await` stall).
    pub prompt_tx: mpsc::Sender<PromptTurn>,
    prompt_queue: mpsc::Receiver<PromptTurn>,
    /// The control channel (the `set_config_option` native branch — the
    /// sender is `pub` so the session's `NativeHandle` can clone it; the
    /// receiver is consumed by `run()`). Created here (NOT a `new`
    /// parameter — the `new` signature is unchanged).
    pub control_tx: mpsc::Sender<ControlCmd>,
    control_queue: mpsc::Receiver<ControlCmd>,
    pub pending_permissions: PendingPermissions,
    pub pending_bridge: PendingInteractive,
    /// The trust lookup source (ADR 0010 — the permission gate's
    /// `space_trusted` lookup; `None` = fail-closed: the gate prompts).
    pub trust: Option<Arc<dyn TrustSource>>,
    /// The Tauri event sink (the `permission-request` / `interactive-request`
    /// / `session-update` frames).
    pub sink: Arc<dyn EventSink>,
    pub todo_store: Arc<TodoStore>,
    /// The MCP server manager (ADR 0018 — the `mcp` tool's machinery;
    /// `pub` so a test can swap in a temp-config manager; constructed in
    /// `new` with `home_dir` = `dirs::home_dir` + `project_cwd` =
    /// `space_cwd`).
    ///
    /// `Arc` — shared, so nested codemode calls can drive parallel MCP
    /// `call_tool`s through it (every manager receiver is `&self`); a test
    /// swaps in a temp-config manager.
    pub mcp: Arc<McpManager>,
    /// (T5/S5a, SEAM 2) The opener the MCP managers are built with — INJECTED
    /// at construction, not constructed here.
    ///
    /// Why this is a field and not a call to `crate::open::desktop_open_requester()`
    /// at each manager construction site: `harness` moves into `fulcrum-harness` in
    /// S5b, and `open.rs` cannot follow it (`tauri::Url` at `open.rs:26`,
    /// `tauri_plugin_opener` at `:218,221`). S3 landed the `OpenRequester` seam in
    /// the right place — the manager holds a trait object — but wired it from the
    /// wrong side: the CALLER of the manager was the desktop's own `harness`, so
    /// the crate would have named `crate::open` the moment `harness` moved. It
    /// compiles today only because `harness` is still desktop, which is exactly
    /// the class of breakage a boundary check cannot see until the boundary
    /// crosses it. So the loop now CARRIES the opener its two manager
    /// constructions need, and the desktop's one production caller
    /// (`worker/core.rs`'s `default_build_loop`) supplies it.
    ///
    /// Not `pub`: the opener is wiring, not a knob. A test that wants to observe
    /// an open injects its own requester onto the manager it swaps into
    /// [`AgentLoop::mcp`] — which is what the crate's own
    /// `the_auth_action_opens_the_browser_through_the_seam` does.
    open_requester: Arc<dyn OpenRequester>,
    /// The subagent dispatch handle (a native parent spawns a native
    /// child — `SubagentDispatcher::dispatch`; `None` when the manager is
    /// absent).
    pub subagent: Option<Arc<dyn SubagentDispatcher>>,
    pub sudo: SudoDeps,
    retry: RetryPolicy,
    /// (finding 6) The permission cluster — the 8-field cluster + `web` +
    /// `render_requester` — owned by ONE bundle (see [`PermissionContext`]):
    /// the frozen half computed once at construction, the per-turn half
    /// refreshed at the top of every `handle_prompt`, and the ONE `ToolCtx`
    /// construction. `space_cwd` STAYS a field of this loop (it is the
    /// write-boundary root, the trust key and the subagent parent's cwd, not
    /// permission state) and arrives as `to_tool_ctx`'s `cwd` argument.
    permissions: PermissionContext,
    /// (ADR 0102 / issue #183 F1) The tool registry — the engine's sole dispatch
    /// authority for every tool whose executor is a `ToolCtx`.
    ///
    /// Built in [`AgentLoop::new`] from [`crate::tools::exec::builtins`], and NOT
    /// behind a `LazyLock`: `exec_codemode` and its `Bridge` hold a SHARED borrow
    /// of the loop, so a field built on first use would need `&mut` exactly where
    /// the bridge cannot get it. It also takes no `new` parameter — the set is a
    /// closed default at F1, and `new` is already 23 positional args with a
    /// source-lint counting the production call site's shape.
    ///
    /// (F2 LANDED THIS.) A loop that is never given a registry keeps this
    /// initialiser, and that is the additive default: a pre-F2 Supervisor sends no
    /// `hostTools`, so `default_build_loop` composes `builtins() ++ []` and the
    /// session sees exactly F1's surface. A session that IS given host specs gets
    /// `builtins() ++ host_entries_attached(env.host_tools, …)` through
    /// [`AgentLoop::set_tool_registry`], from the one call site that has a Worker
    /// channel to attach them to. That is why this is a field and not a call: an
    /// engine that advertises a spec no Rust code in fulcrum has ever named has to
    /// be HOLDING that spec somewhere, and both dispatch paths (`dispatch_tool`'s
    /// built-in arm and the codemode bridge's `dispatch_nested`) read it from here,
    /// as does `advertised_tool_specs` — the one value four consumers share.
    ///
    /// The bound on what it governs: registry set ⊎ loop-internal set = advertised
    /// set, disjoint. The seven loop-internal tools are NOT entries here — their
    /// executor is `&mut AgentLoop`, not a `ToolCtx` — which is pinned by
    /// `every_advertised_tool_reaches_an_executor`.
    tool_registry: Vec<crate::tools::exec::ToolEntry>,
    // ── per-session internal state (owned by the loop task) ──
    thinking_level: Option<String>,
    /// The normalizer's turn state (the `messageId` counter + the
    /// tool-call partial-args buffers) — `Mutex`-wrapped so the
    /// `emit` helper takes `&self` (the model-call borrows coexist with
    /// the retry's `&mut`).
    turn_state: std::sync::Mutex<TurnState>,
    /// The display-persistence accumulators (the SAME shapes the driver
    /// task uses — `persist_update` locks them internally).
    text_acc: std::sync::Mutex<HashMap<String, String>>,
    tool_state: std::sync::Mutex<HashMap<String, Value>>,
    thought_state: std::sync::Mutex<ThoughtState>,
    /// The provider transcript (the `native_messages` content).
    messages: Vec<ChatMessage>,
    compactor: Compactor,
    /// (finding 6) The turn-scoped "compact before the next model call" latch
    /// — see [`TurnControl`] (the type owns the one-turn lifetime; `arm` sets
    /// it, `enter_turn` — called from `begin_turn` — is the ONLY clear).
    turn_control: TurnControl,
    /// The session's current context size in tokens (the `context_usage_
    /// update` frame source — the frontend's context-percentage display).
    ///
    /// The SAME snapshot the compaction threshold reads: the last `Usage`
    /// the provider reported (`input + output` — the full prompt plus that
    /// reply's output) plus the local estimate of whatever was appended
    /// since (the `Compactor`'s anchor + trailing tail). One number for the
    /// bar and the trigger — never the sum of every call's prompt.
    last_context_tokens: u64,
    /// The session's CUMULATIVE provider-reported cost in USD — the value every
    /// `cost_update` frame carries (Fulcrum T2, amending ADR 0082's "deltas, not
    /// totals").
    ///
    /// Why the accumulator lives HERE when ADR 0082 argued it must not: that
    /// argument was against a total that a `Resume` or a Worker re-incarnation
    /// would silently reset ("a fresh loop has no memory of the old figure").
    /// The fix is not to move the total somewhere else — it is to SEED it from
    /// the row that does outlive the loop: `sessions.cost_usd` →
    /// `StartEnv.cost_usd` → `default_build_loop`'s `(StartMode::Resume, _)` arm
    /// → [`AgentLoop::seed_cost`]. The loop's total therefore outlives no
    /// incarnation; it is re-loaded each time.
    ///
    /// Grain, since ADR 0082's own objection was partly a grain mistake: this is
    /// NOT a per-turn figure (a turn spans several model calls, and
    /// `TurnAccumulator` is per call). It is per SESSION, and it has THREE
    /// producers, all session-scoped, all inside this loop: `turn.rs`'s `Usage`
    /// arm, `run_compaction`'s `Compacted` arm, and `run_tool_batch`'s fold of a
    /// child's cost (`AgentLoop::fold_child_cost`).
    ///
    /// ONE WRITER, on purpose (Fulcrum T2's follow-up). Since a frame carries a
    /// TOTAL and the store overwrites, a second writer on the same store key
    /// loses money — the Supervisor used to emit a parent-keyed roll-up frame
    /// per child and the parent's next frame erased it. This loop is the only
    /// writer of its own key because it is the only party that can see both its
    /// own calls and its children's outcomes; that is what lets it satisfy
    /// issue #105 ("a parent's stored total includes its children") without a
    /// second producer.
    ///
    /// `+ 0.0` in `emit_cost_update` keeps a signed zero off the wire; this
    /// field is only ever written by that method and by `seed_cost`.
    cost_acc: f64,
}

impl AgentLoop {
    // 23 args (22 through T3, +1 for S5a's injected `open_requester`) — kept;
    // > default threshold 7 (no clippy.toml). A LoopParams
    // collapse is out of F6's scope (the commit is the type pair, not the lint
    // allow). The permission cluster is computed INSIDE this constructor from
    // `space_cwd` + `config_dir`, never passed in, so extracting it into
    // [`PermissionContext`] removed field-lines, not parameters.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        session_id: String,
        space_cwd: PathBuf,
        model: Model,
        provider: Box<dyn Provider>,
        catalog: ModelCatalog,
        store: Arc<dyn Store>,
        events: mpsc::UnboundedSender<RpcEvent>,
        cancel: CancellationToken,
        turn_cancel: Arc<StdMutex<CancellationToken>>,
        settle_tx: watch::Sender<u64>,
        prompt_tx: mpsc::Sender<PromptTurn>,
        prompt_queue: mpsc::Receiver<PromptTurn>,
        pending_permissions: PendingPermissions,
        pending_bridge: PendingInteractive,
        trust: Option<Arc<dyn TrustSource>>,
        sink: Arc<dyn EventSink>,
        todo_store: Arc<TodoStore>,
        subagent: Option<Arc<dyn SubagentDispatcher>>,
        sudo: SudoDeps,
        retry: RetryPolicy,
        // The settings dir (the `settings.json` home — ADR 0019: the MCP
        // manager's desktop layer; `None` = no desktop layer).
        config_dir: Option<PathBuf>,
        // The stamp for this Worker's life (ADR 0049): EVERY id the harness
        // mints is prefixed with it, so a Resume's new loop — whose counters
        // restart at 0 — cannot mint an id its predecessor already used.
        incarnation: String,
        // (T5/S5a, SEAM 2) The opener BOTH MCP managers this constructor and
        // [`AgentLoop::set_desktop_config`] build are wired with. TAKEN, not
        // constructed — see the field's docs for why `crate::open` cannot be
        // named from here once `harness` moves (S5b).
        open_requester: Arc<dyn OpenRequester>,
    ) -> Self {
        let compactor = Compactor::new(catalog.compaction, model.context_window);
        let (control_tx, control_queue) = mpsc::channel(8);
        // The MCP manager (ADR 0018 — the `mcp` tool's machinery): the
        // global `~/.pi/agent/mcp.json` + the desktop `mcpServers` layer
        // (ADR 0019) + the project `<space_cwd>/.pi/mcp.json`.
        //
        // (Fulcrum T3) NO desktop layer is read HERE any more — `config_dir`
        // is not consulted (the `settings.json` read that used to sit inside
        // `McpManager::new` is gone). The desktop layer arrives through
        // [`AgentLoop::set_desktop_config`] with the PACKAGED map, which is
        // why the manager is rebuilt there: the envelope's values cannot be
        // constructor arguments (`set_desktop_config`'s own docs explain why the
        // five packaged fields are a setter). NOTE: the "signature is frozen"
        // claim this comment used to rest on is NO LONGER TRUE — S5a added the
        // `open_requester` parameter, which is a wiring dependency rather than an
        // envelope value, and it propagated to exactly one production caller
        // plus the fixtures (Step A.3; reported as a DEVIATION). `core.rs` calls the setter BEFORE `tokio::spawn(run())`,
        // so no server is ever connected through the interim manager and the
        // rebuild drops nothing (the same swap the loop's own tests perform on
        // the `pub` field).
        let mcp = Arc::new(
            McpManager::new(
                dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")),
                space_cwd.clone(),
                None,
            )
            // (T5/S3, E6 / T5/S5a, SEAM 2) The opener comes from the CALLER now
            // (`AgentLoop::new`'s last argument), not from `crate::open` — this
            // module moves into the crate in S5b and `open.rs` cannot follow it.
            // One of the two sites that build the manager.
            .with_open_requester(open_requester.clone()),
        );
        // (ADR 0030 / finding 6) The permission cluster — the frozen half
        // (boundary + guard list + default rules + `~`-expansion home, all from
        // the ONE `$HOME` read) and the inert per-turn values — is built by the
        // bundle itself; see [`PermissionContext`].
        let mut permissions = PermissionContext::new(config_dir.as_deref(), &space_cwd);
        // (B1) The MINIMAL deviation from the "edit only `to_tool_ctx`" note,
        // and the reason lives HERE: `PermissionContext::new` builds the bundle
        // BEFORE `sink` / `store` / `events` exist as anything but these
        // constructor parameters, so the sink must be attached immediately
        // after construction — `to_tool_ctx` is what COPIES the field into the
        // `ToolCtx`, it cannot invent the sink.
        permissions.attach_tool_event_sink(
            session_id.clone(),
            sink.clone(),
            store.clone(),
            events.clone(),
        );
        Self {
            session_id,
            space_cwd,
            model,
            provider,
            catalog,
            config_dir,
            packaged_file_policy: None,
            packaged_web: None,
            packaged_agent_overrides: None,
            packaged_providers: Vec::new(),
            store,
            events,
            cancel,
            turn_cancel,
            settle_tx,
            settle_count: AtomicU64::new(0),
            prompt_tx,
            prompt_queue,
            control_tx,
            control_queue,
            pending_permissions,
            pending_bridge,
            trust,
            sink,
            todo_store,
            mcp,
            open_requester,
            subagent,
            sudo,
            retry,
            permissions,
            // (ADR 0102 F1) The default registry: the engine's 19 built-ins. F2
            // composes the host's specs onto this (`builtins() ++
            // host_entries(env.host_tools)`) — see the field's docs for why it is
            // a field built HERE rather than a lazy one.
            tool_registry: crate::tools::exec::builtins(),
            thinking_level: None,
            turn_state: std::sync::Mutex::new(TurnState::stamped(incarnation)),
            text_acc: std::sync::Mutex::new(HashMap::new()),
            tool_state: std::sync::Mutex::new(HashMap::new()),
            thought_state: std::sync::Mutex::new(ThoughtState::default()),
            messages: Vec::new(),
            compactor,
            turn_control: TurnControl::default(),
            last_context_tokens: 0,
            cost_acc: 0.0,
        }
    }

    /// Seed the session's cost accumulator with the figure already stored for
    /// this session (Fulcrum T2's Resume-seaming seam).
    ///
    /// Called by `worker/core.rs`'s `default_build_loop` on the
    /// `(StartMode::Resume, _)` arm with `StartEnv.cost_usd`, which the
    /// Supervisor read off the `sessions.cost_usd` row. Without it a resumed
    /// session's first `cost_update` frame would restart at `0 + first_call` and
    /// the snapshot write would then OVERWRITE the stored total with a smaller
    /// figure — a loss the old delta-summing store hid (it added instead of
    /// replacing), so a bad seed was merely wrong rather than destructive.
    ///
    /// Sets, never adds: the accumulator starts at `0.0` in `new`, so one call
    /// per loop is the contract, and a second call cannot compound.
    pub fn seed_cost(&mut self, total: f64) {
        self.cost_acc = total;
    }

    /// Attach the FIVE packaged desktop-config fields (Fulcrum T3). Called by
    /// `worker/core.rs`'s `default_build_loop` immediately after `AgentLoop::new`
    /// and BEFORE `tokio::spawn(loop.run())`, from the `StartEnv`.
    ///
    /// A setter, not five more `new` parameters: `AgentLoop::new`'s signature is
    /// called positionally by two integration fixtures outside this task's owned
    /// file set, and the additive rule that governs the wire side
    /// governs here too — the loop starts on the SAME inert values an old
    /// envelope decodes to (no policy ⇒ all-`Allow`, no web ⇒ env-only, no
    /// override layer, no provider rows) and this call overwrites them.
    ///
    /// The `mcp_servers` half REPLACES the manager, because the desktop MCP
    /// layer is read once at manager construction. Nothing has connected yet at
    /// this point in the start path, so the swap drops no live child; doing it
    /// any later would (the `mcp` field is `pub` and the loop's own tests already
    /// swap it, so the shape is established).
    pub fn set_desktop_config(
        &mut self,
        file_policy: Option<crate::policy::FilePolicy>,
        web: Option<crate::web::config::WebSettings>,
        agent_overrides: Option<
            std::collections::HashMap<String, crate::config_types::AgentOverrideFields>,
        >,
        providers: Vec<crate::config_types::ProviderConfig>,
        mcp_servers: std::collections::HashMap<String, serde_json::Value>,
    ) {
        self.packaged_file_policy = file_policy;
        self.packaged_web = web;
        self.packaged_agent_overrides = agent_overrides;
        self.packaged_providers = providers;
        // The empty map means "no desktop layer" — the same thing the old
        // `config_dir: None` and the old "file with no `mcpServers`" both
        // meant, so an old envelope leaves the manager exactly as it was.
        if !mcp_servers.is_empty() {
            self.mcp = Arc::new(
                McpManager::new(
                    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")),
                    self.space_cwd.clone(),
                    Some(&mcp_servers),
                )
                // (T5/S3, E6 / T5/S5a, SEAM 2) The rebuilt manager carries the
                // SAME opener the loop was constructed with — the swap replaces
                // the manager, so an opener wired on the old one would be
                // silently dropped here and the `auth` action would open
                // nothing. Read from the field, NOT from `crate::open`: this
                // module moves into the crate in S5b.
                .with_open_requester(self.open_requester.clone()),
            );
        }
    }

    /// Apply a `config-update` push (Fulcrum T3) — the live-reload seam.
    ///
    /// `Some` OVERWRITES that field, `None` LEAVES IT ALONE: the frame's fields
    /// are optional precisely so a Supervisor that only knows about one of the
    /// five cannot wipe the others.
    ///
    /// `file_policy` / `web` are re-applied to the permission cluster HERE
    /// rather than waiting for the next `handle_prompt`'s `refresh`, so the
    /// values are in force the moment the command is applied. Note where this
    /// runs: `run()` polls the control queue only BETWEEN turns, so a push that
    /// arrives mid-turn queues and lands before the next prompt — which is
    /// exactly the moment the per-turn `settings.json` re-read it replaces could
    /// first have been seen (ADR 0030 Deviation 4's bound). The live-reload
    /// property therefore does not shift by one turn; gate and executor still
    /// agree because both read the SAME `self.permissions` fields
    /// (`to_tool_ctx` copies, it does not re-derive).
    ///
    /// `agent_overrides` is NOT permission state: `resolve_launch` reads it per
    /// dispatch, which is ADR 0023's "next dispatch, no restart" property.
    pub fn apply_config_update(
        &mut self,
        file_policy: Option<crate::policy::FilePolicy>,
        web: Option<crate::web::config::WebSettings>,
        agent_overrides: Option<
            std::collections::HashMap<String, crate::config_types::AgentOverrideFields>,
        >,
        enabled_tools: Option<Vec<String>>,
        system_prompt: Option<String>,
    ) {
        if file_policy.is_some() {
            self.packaged_file_policy = file_policy;
        }
        if web.is_some() {
            self.packaged_web = web;
        }
        if agent_overrides.is_some() {
            self.packaged_agent_overrides = agent_overrides;
        }
        // (ADR 0140) The tool allowlist. `None` means "leave it alone", NOT
        // "all tools" — the distinction matters because a session narrowed to
        // `Some(vec![])` must not widen back on an unrelated Settings save.
        if enabled_tools.is_some() {
            self.set_enabled_tools(enabled_tools);
        }
        // (ADR 0140) The rendered prompt. Applied AFTER the tool list so the
        // order matches how the Supervisor renders: its `<tools>` section is
        // built from the list pushed in the SAME frame.
        if let Some(prompt) = system_prompt {
            self.replace_system_prompt(prompt);
        }
        // Re-apply the per-turn cluster from the (possibly updated) packaged
        // state. UNCONDITIONAL on purpose: `refresh` is idempotent, so there is
        // no cost to calling it when only `agent_overrides` changed, and a
        // conditional here would be a second rule for which fields are
        // permission state — one list, in one place, is the point.
        self.permissions.refresh(
            self.packaged_file_policy.as_ref(),
            self.packaged_web.as_ref(),
        );
    }

    pub fn set_render_requester(
        &mut self,
        requester: Option<Arc<dyn crate::web::RenderRequester>>,
    ) {
        self.permissions.render_requester = requester;
    }

    /// (ADR 0102 / issue #183 F1) Replace this loop's tool registry — the
    /// [`Self::set_render_requester`] precedent directly above, for the same reason: the
    /// composed set is not available at `AgentLoop::new`'s call site (F2 builds it
    /// from `StartEnv::host_tools`, which arrives on the envelope), and a 24th
    /// positional argument would rewrite every call site in the crate for a value
    /// most of them do not have.
    ///
    /// (F2 LANDED THIS.) The one production call site is
    /// `worker::core::default_build_loop`, which composes
    /// `builtins() ++ host_entries_attached(env.host_tools, channel)` and hands it
    /// here. The census that proves a composed set still reaches its executors is
    /// `harness::loop::tests::tools_enabled::the_composed_advertised_set_reaches_
    /// its_executors` — the pre-existing `every_advertised_tool_reaches_an_executor`
    /// iterates `tool_specs()` and so cannot see a host entry at all.
    ///
    /// REPLACES, never extends: a second call is a new surface, not an addition to
    /// the old one, and an additive setter would make "what can this session reach"
    /// depend on call order.
    pub fn set_tool_registry(&mut self, registry: Vec<crate::tools::exec::ToolEntry>) {
        self.tool_registry = registry;
    }

    /// Queue a prompt (best-effort — a full / closed queue is dropped).
    pub fn send_prompt(&self, text: &str, images: &[ImageRef]) {
        let _ = self.prompt_tx.try_send(PromptTurn {
            text: text.to_string(),
            images: images.to_vec(),
        });
    }

    /// Switch the model. The context (the `messages`) is UNCHANGED, but the
    /// `Compactor` IS rebuilt (the context window — and therefore the
    /// threshold — is per-model), which drops the usage anchor: so it is
    /// RE-ESTIMATED on the current transcript and the frame is emitted from
    /// that same re-estimate. The number itself usually lands where it was (the
    /// transcript did not change), but the anchor is gone and the local estimate
    /// is what stands in until the next `Usage` the provider reports corrects it.
    ///
    /// The re-estimate is not cosmetic: emitting the PREVIOUS value while the
    /// rebuilt `Compactor` still reads `0` would leave the bar and
    /// `should_compact()` disagreeing until the next prompt, and switching INTO a
    /// smaller window would defer a compaction that is already due by a whole
    /// model call (the call that has to send the oversized context).
    pub fn set_model(&mut self, model: Model) {
        let switched = ModelKey::from(&self.model) != ModelKey::from(&model);
        if switched {
            // Re-resolve the provider's custom headers from the PACKAGED
            // provider rows (issue #129, R1; Fulcrum T3 — this used to read
            // `settings.json` through `self.config_dir` on every switch, which
            // is one of the two header sites that made the fifth field
            // load-bearing). An empty packaged vec → `None` → byte-identical
            // to the old `config_dir: None` case, i.e. to `build_provider`.
            //
            // The snapshot direction is unchanged from today: a header EDIT
            // between spawn and this switch used to be picked up by the read;
            // now the switch re-resolves from the construction snapshot. That
            // is the residual hole the status file records (headers are not on
            // the `config-update` frame), and it matches MCP's already-frozen
            // behaviour.
            let headers =
                crate::harness::provider::headers_for_providers(&self.packaged_providers, &model);
            self.provider =
                crate::harness::provider::build_provider_with_headers(&model, headers.as_ref());
        }
        self.compactor = Compactor::new(self.catalog.compaction, model.context_window);
        self.model = model;
        self.compactor.reestimate(&self.messages);
        self.last_context_tokens = self.compactor.context_tokens();
        self.emit_context_usage();
    }

    /// Set the thinking level (the `reasoning_effort` of the model
    /// request; `None` = the model's default).
    pub fn set_thinking_level(&mut self, level: Option<String>) {
        self.thinking_level = level;
    }

    /// Set the enabled tools (`None` = ALL; `Some(v)` = exactly `v` —
    /// `Some(vec![])` = NO tools; a disabled tool is a tool-result
    /// error, NOT executed; finding 13b).
    pub fn set_enabled_tools(&mut self, tools: Option<Vec<String>>) {
        self.permissions.enabled_tools = tools;
    }

    /// The enabled tools (`None` = ALL — finding 13b; the
    /// `dispatch_native` driver derives the child's tool set from it).
    pub fn enabled_tools(&self) -> Option<&[String]> {
        self.permissions.enabled_tools.as_deref()
    }

    /// Set the per-agent permission ruleset (issue #101) — `None` = the file
    /// does not speak about permissions (no narrowing). The gate consumes it
    /// in the strict-of-two merge; a definition's rules can only NARROW the
    /// user's `filePolicy`, never widen it.
    pub fn set_permission(
        &mut self,
        permission: Option<crate::definition_permission::PermissionBlock>,
    ) {
        self.permissions.permission_block = permission;
    }

    /// The thinking level (`None` = the model's default — the
    /// `dispatch_native` driver reads it for the `subagent-session-
    /// started` payload).
    pub fn thinking_level(&self) -> Option<&str> {
        self.thinking_level.as_deref()
    }

    /// Prepend a system message to the provider transcript (the
    /// `dispatch_native` `launch.system_prompt` seed — pushed to the
    /// FRONT of `self.messages` + the `Compactor` is re-estimated, the
    /// `load_transcript` shape; the `model_request` sends
    /// `messages: self.messages.clone()`, so it leads every model call),
    /// and persisted at seq 0 (a resume replays it; a compaction
    /// preserves it).
    ///
    /// **Call AT MOST ONCE per session**: this PREPENDS (it does not
    /// replace) — a second call stacks another `System` message at index
    /// 0 (`[sp2, sp1, …]`). The `dispatch_native` driver applies it
    /// exactly once per child; do not call it again mid-session.
    pub fn prepend_system(&mut self, text: String) {
        self.messages.insert(
            0,
            ChatMessage {
                role: ChatRole::System,
                content: MessageContent::Text(text),
                tool_call_id: None,
                tool_calls: None,
            },
        );
        self.compactor.reestimate(&self.messages);
        self.last_context_tokens = self.compactor.context_tokens();
        self.emit_context_usage();
        self.persist_system_message();
    }

    /// REPLACE the leading system message with `text` (ADR 0140) — the
    /// `config-update` push's prompt half, for a session whose prompt was
    /// rendered at start and must now reflect changed Settings.
    ///
    /// **This REPLACES; [`Self::prepend_system`] STACKS.** That method is
    /// documented "call AT MOST ONCE per session" precisely because a second
    /// call leaves `[sp2, sp1, ...]` — two prompts, the older one still
    /// leading every model call. A live reload needs the opposite property,
    /// so it needs its own entry point rather than a loosened contract on the
    /// existing one.
    ///
    /// Safe to call REPEATEDLY, and idempotent: an unchanged `text` writes
    /// nothing. That matters because the desktop saves the COMPLETE settings
    /// document on every control change, so an unrelated toggle re-sends the
    /// same prompt on every live session.
    ///
    /// A transcript with NO leading system message is left ALONE (no row is
    /// invented): the pushed prompt belongs to a main session, and a
    /// `FreshChild` with no reduced message must not acquire a seq-0 row — a
    /// transcript record of a prompt the model never received.
    ///
    /// The seq-0 row is rewritten directly rather than through
    /// [`Self::persist_system_message`], whose `len == 1` guard exists to keep
    /// `prepend_system`'s AT-MOST-ONCE contract honest and would (correctly)
    /// refuse here: a resumed transcript has N > 1 rows and seq 0 is still the
    /// system row. The store's seq-0 write is an UPSERT on
    /// `(session_id, seq)`, so this REWRITES that row instead of appending.
    pub fn replace_system_prompt(&mut self, text: String) {
        // A COMPACTION SUMMARY at index 0 (a legacy pre-ADR-0017 resume / a
        // child with no system message: the summary rode there as a `System`
        // row) is CONVERSATION state, not prompt state — `is_compaction_summary`
        // is the crate's own predicate for it. The pushed prompt must NOT
        // clobber it, so the method treats such a head as "no replaceable
        // system prompt": unchanged (the early return below) AND unreplaceable
        // (the replace arm's guard), making it a no-op for a summary.
        let replaceable_head = matches!(self.messages.first(), Some(m)
            if matches!(m.role, ChatRole::System) && !compact::is_compaction_summary(m));
        let unchanged = match self.messages.first() {
            Some(ChatMessage {
                role: ChatRole::System,
                content: MessageContent::Text(existing),
                ..
            }) if replaceable_head => existing == &text,
            _ => false,
        };
        if unchanged {
            return;
        }
        match self.messages.first_mut() {
            Some(m) if matches!(m.role, ChatRole::System) && !compact::is_compaction_summary(m) => {
                m.content = MessageContent::Text(text);
            }
            // No replaceable leading system prompt: an empty transcript, a
            // session that never had one, or a compaction summary at index 0
            // (conversation state — the pushed prompt must not clobber it).
            // Nothing is replaced and nothing is created.
            _ => return,
        }
        self.compactor.reestimate(&self.messages);
        self.last_context_tokens = self.compactor.context_tokens();
        self.emit_context_usage();
        // The seq-0 rewrite. Deliberately NOT `persist_system_message` — see
        // this method's docs for why its `len == 1` guard must not be relaxed.
        if let Some(m) = self.messages.first() {
            let content_json = serde_json::to_string(m).unwrap_or_default();
            if let Err(e) = self
                .store
                .insert_message(&self.session_id, 0, "system", &content_json)
            {
                eprintln!("harness: system prompt persist failed: {e}");
            }
        }
    }
    /// Seed the provider transcript (resume: `SessionStore::load_messages`
    /// restores the stored transcript BEFORE the first model call — the
    /// `Compactor` is re-estimated on the loaded context).
    pub fn load_transcript(&mut self, messages: Vec<ChatMessage>) {
        self.messages = messages;
        self.compactor.reestimate(&self.messages);
        self.last_context_tokens = self.compactor.context_tokens();
        self.emit_context_usage();
    }

    /// Stop the in-flight TURN (the `cancel_session` Stop — finding 8c:
    /// the turn settles `Cancelled` and the session STAYS ALIVE — a new
    /// prompt reuses it, matching the external `abort`; only a
    /// `close_session` tears the loop down).
    ///
    /// The Stop cancels the TURN token: the in-flight turn settles on its
    /// own check, and `run()`'s turn-cancel arm DRAINS the prompt queue
    /// (a queued prompt must not start a FRESH turn after the user
    /// pressed Stop — it would run to completion, a whole new streamed
    /// turn the user asked to stop). The queue is rarely used (a
    /// concurrent `send_prompt` is rejected "busy"), but a prompt enqueued
    /// before that, or a programmatic enqueue, could still be queued.
    pub fn cancel_turn(&self) {
        self.turn_cancel_token().cancel();
    }

    /// Tear the loop down (the `close_session` teardown — the prompt
    /// queue + the in-flight turn stop; the driver teardown cancels too
    /// — idempotent).
    pub fn close(&self) {
        self.cancel.cancel();
    }

    /// The current turn's cancel token (cloned — cheap; the loop arms a
    /// fresh one per prompt, `run()` re-arms a stale idle cancel).
    fn turn_cancel_token(&self) -> CancellationToken {
        self.turn_cancel
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// The loop body (the spawned tokio task): receive prompts (and
    /// control commands) until the session teardown or the queue closes.
    pub async fn run(mut self) {
        loop {
            if self.cancel.is_cancelled() {
                break;
            }
            // (Greptile PR #56, "Settings miss the next turn") DRAIN the
            // control queue BEFORE the `select!` can dequeue a prompt:
            // the two queues (`prompt_tx` / `control_tx`) are INDEPENDENT,
            // so a plain `select!` polls BOTH ready arms in random order
            // and a prompt can win even when its `config-update` was
            // ENQUEUED EARLIER — the whole turn then ran on the stale
            // `enabled_tools` / system prompt. Applying every control
            // command already sitting in the queue first makes the bound
            // deterministic: a push whose send COMPLETED before the
            // prompt's send is in force for that prompt's turn.
            // (A push that races the prompt — no arrival order defined —
            // still keeps ADR 0030 Deviation 4's documented next-prompt
            // bound: it lands in a later iteration, before the NEXT
            // prompt's turn.)
            while let Ok(cmd) = self.control_queue.try_recv() {
                match cmd {
                    ControlCmd::SetModel(m) => self.set_model(m),
                    ControlCmd::SetThinkingLevel(l) => self.set_thinking_level(l),
                    ControlCmd::Compact { instructions } => {
                        // The SAME arming as the `select!` arm below —
                        // this drain only runs at IDLE (the turn
                        // boundary), so there is no in-flight turn to
                        // swap the token out from under.
                        let turn = {
                            let fresh = CancellationToken::new();
                            *self.turn_cancel.lock().unwrap_or_else(|p| p.into_inner()) =
                                fresh.clone();
                            fresh
                        };
                        self.run_compaction(CompactionReason::Manual, false, instructions, &turn)
                            .await;
                    }
                    ControlCmd::ConfigUpdate {
                        file_policy,
                        web,
                        agent_overrides,
                        enabled_tools,
                        system_prompt,
                    } => self.apply_config_update(
                        file_policy,
                        web,
                        agent_overrides,
                        enabled_tools,
                        system_prompt,
                    ),
                }
            }
            if self.cancel.is_cancelled() {
                break;
            }
            // The current turn token (bound — the `select!` polls its
            // `cancelled()` future; a temporary would be dropped at the
            // end of the statement). Read AFTER the control-queue drain
            // (Greptile PR #56 P1): a drained `Compact` arm REPLACES the
            // shared token (its arming), so a capture taken BEFORE the
            // drain would be STALE — a Stop during the compaction
            // (`cancel_turn` cancels whatever is in the shared mutex) would
            // leave the `select!` waiting on the pre-Compact token forever:
            // the turn-cancel arm never fires to re-arm, and the user's
            // NEXT prompt then hits `handle_prompt`'s cancelled-token guard
            // and is discarded. The drain only runs at the idle turn
            // boundary, so nothing in flight races this read. Same
            // expression as `cancel_turn`/`handle_prompt` (the shared
            // mutex), so a Stop cancels exactly the token watched here.
            let turn_cancel = self.turn_cancel_token();
            tokio::select! {
                // The SESSION teardown (`close_session` — the loop task
                // ends; the driver tears the session down).
                _ = self.cancel.cancelled() => break,
                // A TURN cancel (the `cancel_session` Stop — finding 8c:
                // the in-flight `handle_prompt` settles the turn on its
                // own check; the session STAYS ALIVE, matching the
                // external `abort`). A stale cancel (no turn in flight)
                // is RE-ARMED here — the next prompt is a fresh turn,
                // not a cancel (and the re-arm cannot affect an in-flight
                // turn: `handle_prompt` raced its own clone of the token).
                _ = turn_cancel.cancelled() => {
                    // A TURN cancel (the `cancel_session` Stop — finding 8c):
                    // the in-flight `handle_prompt` settles the turn on its
                    // own check; the session STAYS ALIVE (matching the
                    // external `abort`). The Stop also DRAINS the prompt
                    // queue: a queued prompt must not start a FRESH turn
                    // after the user pressed Stop. A stale cancel (no turn
                    // in flight) is RE-ARMED here — the next prompt is a
                    // fresh turn, not a cancel. A DRAINED prompt had a
                    // `pending_turn` resolver (set by
                    // `send_prompt_with_images`) that was never run: settle
                    // it (`agent_settled` → the driver resolves the slot
                    // `Cancelled` via the `cancel_requested` flag) — pre-fix
                    // the drained prompt's resolver was never resolved, so
                    // its `send_prompt` caller hung until a `close_session`.
                    let mut drained = 0;
                    while self.prompt_queue.try_recv().is_ok() {
                        drained += 1;
                    }
                    *self.turn_cancel.lock().unwrap_or_else(|p| p.into_inner()) =
                        CancellationToken::new();
                    if drained > 0 {
                        self.emit(RpcEvent::agent_settled);
                    }
                }
                // A control command (the `set_config_option` native branch —
                // `AgentLoop::set_model` / `set_thinking_level` applied when
                // idle; a queued command waits for the in-flight turn to end).
                cmd = self.control_queue.recv() => match cmd {
                    Some(ControlCmd::SetModel(m)) => self.set_model(m),
                    Some(ControlCmd::SetThinkingLevel(l)) => self.set_thinking_level(l),
                    Some(ControlCmd::Compact { instructions }) => {
                        // Arm a fresh TURN token here (never in
                        // `WorkerCore::handle`: a `Compact` can arrive while a
                        // turn is still in flight — the command QUEUES here —
                        // and arming there would swap out the token that
                        // in-flight turn is racing, so a Stop for it would be
                        // silently lost). The existing Stop path
                        // (`Inbound::Abort`) cancels whatever token is in the
                        // shared mutex, so THIS is what makes an idle
                        // compaction cancellable — `summarize` already races
                        // `turn.cancelled()`. The cancelled token is left in
                        // place: this `select!`'s turn-cancel arm re-arms it,
                        // and `handle_prompt` arms its own fresh token per
                        // prompt, so a cancel cannot leak into the next turn.
                        let turn = {
                            let fresh = CancellationToken::new();
                            *self.turn_cancel.lock().unwrap_or_else(|p| p.into_inner()) =
                                fresh.clone();
                            fresh
                        };
                        self.run_compaction(CompactionReason::Manual, false, instructions, &turn)
                            .await;
                    }
                    // (Fulcrum T3) The live-reload push, applied when IDLE —
                    // the same queue-behind-the-turn rule as `SetModel` and
                    // `Compact`, and the reason the observable live-reload
                    // property is unchanged: a push that arrives mid-turn
                    // queues here and is in force for the NEXT prompt, exactly
                    // as the per-turn `settings.json` re-read it replaces could
                    // only ever be seen at the next prompt (ADR 0030 Deviation
                    // 4's bound).
                    Some(ControlCmd::ConfigUpdate {
                        file_policy,
                        web,
                        agent_overrides,
                        enabled_tools,
                        system_prompt,
                    }) => self.apply_config_update(
                        file_policy,
                        web,
                        agent_overrides,
                        enabled_tools,
                        system_prompt,
                    ),
                    None => break,
                },
                p = self.prompt_queue.recv() => match p {
                    Some(p) => self.handle_prompt(&p).await,
                    None => break,
                },
            }
        }
        // Session teardown: kill the MCP stdio children (dropping a
        // `StdioClient` kills the child via `kill_on_drop`) + clear the state.
        self.mcp.close_all().await;
    }

    /// Handle one prompt (the model → tool → retry/compaction loop).
    /// `prompt` carries the text + the image attachments (the `user`
    /// message the turn pushes is `Blocks` — text first, then the image
    /// blocks — when images are present; a text-only prompt keeps the
    /// `Text` shape).
    pub async fn handle_prompt(&mut self, prompt: &PromptTurn) {
        // (ADR 0030 Deviation 4, Fulcrum T3) The policy, the rule concat and
        // the web config are re-APPLIED ONCE per turn from the PACKAGED state —
        // `PermissionContext::refresh`, which used to be the per-turn
        // `settings.json` read. The per-turn SHAPE is what preserves Deviation
        // 4's guarantee (every tool call in a turn agrees, because the cluster
        // is rewritten once, not per tool call); the values now ride the
        // envelope and the `config-update` push instead of coming off disk. The
        // setter-driven members (`permission_block` / `enabled_tools` /
        // `render_requester`) are not touched by it.
        self.permissions.refresh(
            self.packaged_file_policy.as_ref(),
            self.packaged_web.as_ref(),
        );
        // A Stop is pending (the turn token is cancelled — `NativeHandle::cancel`
        // cancelled it): a queued prompt must not start a FRESH turn after the
        // user pressed Stop. Drain the queue + skip this prompt (the token is
        // re-armed so a LATER prompt starts a fresh turn — the session stays
        // alive after a Stop). `run()`'s turn-cancel arm drains too: the two
        // defenses cover the `select!` race (whichever arm is polled first, the
        // queue is drained before a queued prompt starts a turn). The SKIPPED
        // prompt had a `pending_turn` resolver (set by `send_prompt_with_images`)
        // that was never run: settle it (`agent_settled` → the driver resolves
        // the slot `Cancelled` via the `cancel_requested` flag) — pre-fix this
        // early return emitted nothing, so the skipped prompt's `send_prompt`
        // caller hung until a `close_session`.
        if self.turn_cancel_token().is_cancelled() {
            while self.prompt_queue.try_recv().is_ok() {}
            *self.turn_cancel.lock().unwrap_or_else(|p| p.into_inner()) = CancellationToken::new();
            self.emit(RpcEvent::agent_settled);
            return;
        }
        // A FRESH turn token (finding 8c): a stale cancel from a
        // previous turn must not settle this turn — `run()` re-arms a
        // stale idle cancel, and the in-flight turn code races THIS
        // token (the `handle_prompt`-local clone, so `run()`'s re-arm
        // cannot race an in-flight turn).
        let turn = {
            let fresh = CancellationToken::new();
            *self.turn_cancel.lock().unwrap_or_else(|p| p.into_inner()) = fresh.clone();
            fresh
        };
        self.handle_turn(&turn, &prompt.text, &prompt.images).await;
    }

    /// The turn body (the model → tool → retry/compaction loop) — `turn`
    /// is the turn's cancel token (finding 8b: the model call, the
    /// stream, the backoff sleeps, the tool batch, the gate, and the
    /// `ask` / `subagent` / `summarize` flows all race it — a cancel
    /// stops the turn, it is never waited out).
    async fn handle_turn(&mut self, turn: &CancellationToken, text: &str, images: &[ImageRef]) {
        self.begin_turn(text, images);

        let mut state = turn::TurnLoopState {
            turn_tool_results: Vec::new(),
            message_started: false,
            overflow_recovered: false,
            identical_refusal_runs: 0,
        };
        // (the turn-loop bound) The signature of the PREVIOUS batch, for the
        // identical-refusal run. Declared beside `state` rather than inside it
        // because it is a one-step memory, not turn state: the run counter lives
        // in `state` (it is what the guard reads) and the signature it compares
        // against lives here (it is what the counter was built from).
        let mut previous_signature: Option<String> = None;

        loop {
            if turn.is_cancelled() {
                // Site 5 of the ten (`loop.rs`, top-of-loop cancel): VACUOUS,
                // and the emptiness is derived, not assumed. No `TurnAccumulator`
                // exists yet at this point in the iteration — `acc` is declared
                // below, after the model call. And a PREVIOUS iteration cannot
                // have left a row open: the only paths into a later iteration are
                // a completed batch (which closes every call it processed in
                // `run_tool_batch`, including on cancel — a cancelled turn still
                // gets `cancelled_tool_result()` per call) or a
                // `TurnFlow::Continue` from an abandon path (which closes via
                // `close_announced_tool_calls` before it continues). Plus
                // `acc.tool_calls` is emptied by `std::mem::take` before the batch
                // runs, so a settle reached after the batch sees an empty
                // accumulator by construction.
                self.settle_cancelled(std::mem::take(&mut state.turn_tool_results), &[]);
                return;
            }

            // (the turn-loop bound) The identical-refusal run, checked at the
            // TOP of every iteration — deliberately AFTER the cancellation
            // guard above, so a Stop still wins (a user who pressed Stop gets
            // `settle_cancelled`'s disposition, never the cap: telling the
            // desktop `Cancelled` is what lets `attention.ts` treat the turn
            // as a user-initiated stop, and the reverse — checking the bound
            // first — would mislabel a Stop as an agent failure on exactly the
            // turn the user just stopped).
            //
            // This guard is checked HERE rather than where it is produced,
            // and that placement is a real limitation, not a simplification:
            // `run_tool_batch`'s `join_all` is awaited with no bound of its own,
            // so a bound that becomes true mid-batch cannot fire until the batch
            // returns and the NEXT iteration begins. A `subagent` batch whose
            // children are themselves looping is the shape that costs the most
            // under this, and it is unmeasured here — see
            // `MAX_IDENTICAL_REFUSAL_RUNS`' docblock.
            if state.identical_refusal_runs >= MAX_IDENTICAL_REFUSAL_RUNS {
                eprintln!(
                    "harness: turn bound reached (identical_refusal_runs={}) — settling as capped",
                    state.identical_refusal_runs
                );
                // BEFORE the settle, so a peer can stash the disposition while
                // the turn is still unresolved (the same ordering contract
                // `turn_truncated` has, and for the same consumer reason: the
                // settle resolves the turn and the driver stops listening).
                self.emit(RpcEvent::turn_capped);
                // Site 10 of the ten (`loop.rs`, the turn-bound settle): the
                // `announced` half is VACUOUS for the site-5 reason verbatim — no
                // `TurnAccumulator` exists yet at this point in the iteration
                // (`acc` is declared below the model call), and no previous
                // iteration can have left a row open, because the only paths into
                // a later iteration are a completed batch (which closes every
                // call it processed) or a `TurnFlow::Continue` from an abandon
                // path (which closes first).
                //
                // The RESULTS are NOT the same story and are NOT empty. They are
                // every prior batch's results: `state.turn_tool_results`
                // accumulates across iterations, and a bounded turn is by
                // construction the LONGEST one a prompt can produce — a
                // `Vec::new()` here would drop every tool result the turn ever
                // earned out of `turn_end.tool_results`, on exactly the shape the
                // cap fires on. All three sibling no-attempt sites (the loop-top
                // cancel, the post-stream cancel, the model-error guard) pass it
                // through with `std::mem::take`, and this is the fourth.
                let results = std::mem::take(&mut state.turn_tool_results);
                // `settle_error`, NOT `settle_cancelled` and NOT
                // `settle_truncated`. A bound is a FAILURE, and `Cancelled` is
                // the user-Stop meaning (ADR 0055) — reporting it would let
                // `attention.ts` suppress the turn as a stop the user asked for.
                // `settle_truncated` is the wrong NAME, not the wrong behaviour:
                // it is named for the output-cap route and it merely DELEGATES to
                // this function and emits no frame of its own — the
                // `turn_truncated` frame comes from `handle_truncated_turn`, a
                // different function — so routing the cap through it would put
                // this site in the output-cap row of the settle-site table while
                // buying nothing.
                self.settle_error(results, &[]);
                return;
            }
            // (1) Compaction check
            if let turn::TurnFlow::Return = self
                .compact_if_due(turn, &mut state.turn_tool_results)
                .await
            {
                return;
            }

            // (2) Model call
            let req = self.model_request();
            let provider = &self.provider;
            let mut retry = self.retry;
            let mut emit = |ev: RpcEvent| self.emit(ev);
            let stream = tokio::select! {
                s = retry.call_with_retry(
                    move || {
                        let req = req.clone();
                        Box::pin(async move { provider.complete(&req).await })
                    },
                    turn,
                    &mut emit,
                ) => s,
                _ = turn.cancelled() => {
                    // Site 6 of the ten (the model call races the cancel):
                    // VACUOUS. The stream has not been opened, let alone
                    // consumed — `acc` is declared below this `select!` — so no
                    // `ProviderEvent::ToolCall` can have reached
                    // `consume_stream`, which is the ONLY place a `tool_call`
                    // row is opened (`toolcall_end` / `tool_execution_start`).
                    // A previous iteration cannot have left a row open either:
                    // the only paths into a later iteration are a completed
                    // batch (which closes every call it processed, including on
                    // cancel) or a `TurnFlow::Continue` from an abandon path
                    // (which closes first), and `acc.tool_calls` is emptied by
                    // `std::mem::take` before the batch runs.
                    self.settle_cancelled(std::mem::take(&mut state.turn_tool_results), &[]);
                    return;
                }
            };
            self.retry = retry;
            let mut stream = match stream {
                Ok(s) => s,
                Err(ProviderError::ContextOverflow(_)) if !state.overflow_recovered => {
                    state.overflow_recovered = true;
                    self.compactor.turn_abandoned(&self.messages);
                    self.turn_control.arm(CompactionReason::Overflow, true);
                    continue;
                }
                Err(e) => {
                    eprintln!("harness: model call failed: {e}");
                    // Site 7 of the ten (the model call returned `Err`):
                    // VACUOUS for the same reason as site 6 — `complete` failed,
                    // so there is no stream to consume and `acc` (declared below)
                    // does not exist; `consume_stream`'s `ToolCall` arm never ran,
                    // so no `tool_call` row was opened. The previous-iteration
                    // argument is the same one recorded at site 5.
                    self.emit(RpcEvent::turn_failed);
                    self.settle_error(std::mem::take(&mut state.turn_tool_results), &[]);
                    return;
                }
            };

            // (3) Consume stream
            let mut acc = TurnAccumulator::default();
            if !state.message_started {
                self.emit(RpcEvent::message_start {
                    message: json!({ "role": "assistant" }),
                });
                state.message_started = true;
            }

            let mid_stream_error = self.consume_stream(&mut stream, turn, &mut acc).await;
            if turn.is_cancelled() {
                // Site 8 of the ten (Stop pressed while the model streams tool
                // calls): NOT vacuous — this is the exit the field report is
                // about, and it was missing from the issue's list of four.
                // `consume_stream` has just run, so `acc.tool_calls` holds every
                // row this attempt opened at `in_progress` and will never
                // dispatch; a Stop mid-stream is exactly the shape that orphans
                // them. Pass the real calls.
                self.settle_cancelled(
                    std::mem::take(&mut state.turn_tool_results),
                    &acc.tool_calls,
                );
                return;
            }
            if let Some(err) = mid_stream_error {
                match self
                    .handle_mid_stream_error(err, turn, &mut state, &acc)
                    .await
                {
                    turn::TurnFlow::Continue => continue,
                    turn::TurnFlow::Return => return,
                }
            }

            // (issue #190) The provider's output cap ended this turn. Mapped by
            // all three wires (`map_anthropic_stop_reason`'s `"max_tokens"`,
            // `map_finish_reason`'s `"length"`, the Responses API's
            // `incomplete_details.reason == "max_output_tokens"`) and read by
            // NOTHING here until now: pre-fix the attempt fell through the gate
            // below (whose first conjunct demanded `Some(Stop)`) straight into
            // the SUCCESS triple — `agent_end` / `turn_end` / `agent_settled` —
            // so a half-finished "I'm going to write it now" settled as a
            // completed turn, nothing ran, no error surfaced, and the user
            // re-prompted forever. The only place `Length` was handled in the
            // engine was `compact.rs`: the summariser understood truncation and
            // the turn did not.
            //
            // FIRST, before the emptiness gate and before `note_success`: a turn
            // the cap cut off is neither a successful call nor a retryable one
            // (Decision 1 — replaying it can duplicate a non-idempotent tool
            // call), and it RETURNS, so the gate below never sees `Length`.
            if acc.finish == Some(FinishReason::Length) {
                match self
                    .handle_truncated_turn(std::mem::take(&mut state.turn_tool_results), &acc)
                    .await
                {
                    turn::TurnFlow::Continue => continue,
                    turn::TurnFlow::Return => return,
                }
            }

            // An attempt that produced NEITHER text NOR a tool call is not a
            // turn — it is the signature of a model that emitted its tool call
            // as literal `<invoke name="…">` text INSIDE the reasoning channel,
            // so the API reports `content: ""` / `tool_calls: null` and the
            // stream reads as a clean stop. The reasoning text is streamed to
            // the UI and it IS persisted — but in the DISPLAY table
            // (`agent_thought_chunk` → `messages.kind = 'agent-thought'`), never
            // in the transcript this site writes `acc.text` into, so the
            // intended call is missing from everything that feeds the next model
            // request: pre-fix this arm accepted the attempt, wrote the 33-byte
            // empty assistant row and settled as a clean stop, and the user
            // re-prompted every time. It is therefore retried on the SHARED
            // budget, and the empty message is never pushed / persisted; with the
            // budget spent the turn settles as a VISIBLE failure. `acc.thinking`
            // deliberately does NOT gate this — non-empty reasoning IS the shape
            // of the failure — and `handle_empty_turn`'s `eprintln` is mandatory
            // (the Worker never initialises `debuglog`, so `log` is a no-op
            // there) but it is NOT the turn's only trace: the reasoning text is
            // readable in the display table, which is where a lost `<invoke>`
            // block actually is.
            //
            // The gate is keyed on "nothing was produced", NOT on the finish
            // reason. It used to demand `Some(Stop)`, on the claim that this kept
            // it disjoint from `consume_stream` — true, but only because every
            // wire synthesizes `Done(Error)` at stream end, which is what
            // `consume_stream`'s fabrication guard turns into a `Retryable`;
            // `consume_stream` checks nothing about the reason itself. Dropping
            // the conjunct costs no overlap and catches the rest of the shape:
            // `finish == None`, and `Some(ToolCalls)` from a provider that
            // CLAIMED tool calls while dispatching none — both of which used to
            // settle clean on an empty reply. `Length` is already handled above
            // and returned, so it cannot reach here.
            //
            // BEFORE `note_success` (and so before `message_end` / the push /
            // the persist) for the same reason the mid-stream arm above is: an
            // abandoned attempt is not a successful call, so it must not report
            // `auto_retry_end { success: true }` a moment before retrying again.
            if acc.text.is_empty() && acc.tool_calls.is_empty() {
                match self.handle_empty_turn(turn, &mut state, &acc).await {
                    turn::TurnFlow::Continue => continue,
                    turn::TurnFlow::Return => return,
                }
            }

            if let Some(attempt) = self.retry.note_success() {
                self.emit(RpcEvent::auto_retry_end {
                    success: true,
                    attempt,
                    final_error: None,
                });
            }

            let message_value = self.assistant_message_value(&acc);
            self.emit(RpcEvent::message_end {
                message: message_value,
            });
            let tool_calls = std::mem::take(&mut acc.tool_calls);
            self.messages.push(ChatMessage {
                role: ChatRole::Assistant,
                content: MessageContent::Text(acc.text.clone()),
                tool_call_id: None,
                tool_calls: (!tool_calls.is_empty()).then_some(tool_calls.clone()),
            });
            self.persist_transcript_message();
            self.note_context();
            state.overflow_recovered = false;

            if tool_calls.is_empty() {
                // (supervisor-log diagnostics) The turn settled as a SUCCESS
                // having dispatched nothing. That is the ordinary shape of a
                // final answer — but it is ALSO the shape of a tool call that
                // streamed and never became a dispatched call, and from here the
                // two are indistinguishable UNLESS the delta counter is read:
                // `tool_calls` is what the parser ASSEMBLED, `acc.tool_call_deltas`
                // is what the stream CARRIED. When they disagree, something
                // between the delta and this block lost a call the model really
                // made, and the user watched a clean, silent stop.
                //
                // TWO sinks, on purpose — the same split `log_wire`
                // (`provider/mod.rs`) documents, and for the same reasons. Read
                // that doc, not a paraphrase of it. What it says, and what this
                // site used to get WRONG, is that which halves reach a file from
                // inside a Worker is a property of the `start` envelope, not of the
                // process: the Worker arms the channel with
                // `StartEnv::diagnostics_dir` (`worker/core.rs`'s `Inbound::Start`
                // arm), so an armed Worker writes BOTH and an unarmed one (an old
                // Supervisor, `fulcrum serve`, any `from_parts` fixture) writes the
                // stderr half only, and only with the var set.
                //
                // * `eprintln!` is the UNARMED Worker's only reader, and only
                //   WITH `ARCHIMEDES_DEBUG=1` set: the Worker's stderr is drained
                //   by a task in `worker/client.rs` into `debuglog`, which returns
                //   at its first statement without the var.
                // * `diagnostics::record` is un-gated by env var but UNARMED until
                //   a host injects a directory. That directory now reaches a
                //   Worker on the wire — deliberately, because the Worker may not
                //   resolve one itself (`worker/core.rs` states the reason in full:
                //   the unisolated real-Worker tests, and `childproc`'s one-resolver
                //   invariant). A Supervisor that sends `diagnosticsDir` gets this
                //   line in `diagnostics.log`; one that does not gets the silence
                //   ADR 0110 recorded, which is the state this change exists to
                //   let the Supervisor leave.
                //
                // Both stay. The `eprintln!` because it is the only thing an
                // unarmed Worker writes; the `record` because it is what an armed
                // Worker and any other host that arms diagnostics receives, and
                // deleting it would make this line unobservable for them on the
                // strength of a state this change made optional. Neither half is
                // redundant: DO NOT delete one because the other exists. `record`
                // takes the line WITHOUT the `harness: ` prefix, exactly as
                // `log_wire`'s does.
                //
                // The payload is three counts and a closed enum — which is what
                // makes the always-on half legal at all. `diagnostics`' rule is
                // "not a transcript, not a prompt, not a model answer", and
                // `acc.text.chars().count()` is the LENGTH of the answer, never
                // the answer. `self.model.id` is absent for the reason
                // `turn.rs::settled_with_nothing_dispatched` states (third-party
                // `/models` text, and its sanitizer is private to
                // `provider/mod.rs`).
                //
                // WHY THIS CANNOT DOUBLE-FIRE WITH `handle_empty_turn`: the gate
                // above (`acc.text.is_empty() && acc.tool_calls.is_empty()`)
                // `continue`s or `returns` on EVERY path it takes —
                // `handle_empty_turn` answers `TurnFlow::Continue` (a retry) or
                // `TurnFlow::Return` (the budget spent, an error settle) and both
                // are matched into `continue` / `return` here — so an attempt with
                // no text never reaches this block at all. This site is therefore
                // reachable only with text present, and `handle_empty_turn`'s line
                // is only ever written on an attempt with none. The two lines are
                // disjoint by control flow, not by a condition written here.
                //
                // `Length` is likewise already gone (handled above, and it
                // returns), and a `Retryable` mid-stream error never arrives here
                // either — `handle_mid_stream_error` settles and returns.
                if let Some(msg) = turn::settled_with_nothing_dispatched(
                    acc.finish,
                    acc.text.chars().count(),
                    acc.tool_call_deltas,
                ) {
                    eprintln!("harness: {msg}");
                    crate::diagnostics::record(&msg);
                }
                self.emit(RpcEvent::agent_end {
                    messages: vec![self.assistant_message_value(&acc)],
                    will_retry: false,
                });
                self.emit(RpcEvent::turn_end {
                    message: Value::Null,
                    tool_results: state.turn_tool_results,
                });
                self.emit(RpcEvent::agent_settled);
                return;
            }

            // (4) Tool execution
            let (batch_results, refused) = self.run_tool_batch(&tool_calls, turn).await;
            // (the turn-loop bound) Update the identical-refusal run from the
            // batch's signature. `batch_signature` answers `None` the moment ONE
            // call was accepted, so a mixed batch resets the run to 0 rather than
            // extending it — an agent that fixes one key and re-sends the rest is
            // doing what the rejection sentence asked. The comparison is against
            // the PREVIOUS batch only (a run, not a total), so a model that
            // alternates between two bad calls is never counted by this one at
            // all — and nothing else in the engine bounds it.
            let signature = turn::batch_signature(&tool_calls, &refused);
            state.identical_refusal_runs = if signature.is_some() && signature == previous_signature
            {
                state.identical_refusal_runs + 1
            } else {
                0
            };
            previous_signature = signature;
            state.turn_tool_results.extend(batch_results);
            state.message_started = false;
        }
    }

    /// The compaction (the `compact.rs` orchestration — the OLDER messages
    /// summarized and replaced by the summary, the transcript REWRITTEN) +
    /// the `compaction_start` / `compaction_end` `RpcEvent` emission (which
    /// needs the loop's `normalize` / display-persistence pipeline), the
    /// post-compaction `context_usage_update` frame, and the summary call's
    /// own `cost_update` frame (issue #106 — the summariser's provider figure
    /// goes through `emit_cost_update`, so a priced summary call reaches the
    /// cost channel like any other priced call, and a `None` emits nothing).
    ///
    /// `reason` is the TRIGGER ([`CompactionReason`] — `Manual` for `/compact`,
    /// `Threshold` for the context-pressure check, `Overflow` for a provider
    /// context-overflow recovery; the wire spellings `"manual"` / `"threshold"`
    /// / `"overflow"` are the enum's serde contract) — it rides both events and
    /// the renderer's `compaction_update` state frame. `will_retry` is the
    /// event's "the turn continues on the other side of this compaction" flag.
    /// `instructions` are the user's extra summary instructions
    /// (`/compact <args>`); the automatic paths (threshold / overflow) pass
    /// `None`.
    ///
    /// Returns [`CompactionRan`] — the three-way outcome, because a caller
    /// recovering from an overflow must NOT read "shrunk nothing" as one fact:
    /// `Skipped` means the kept tail alone is over the window (a second request
    /// is doomed), `Failed` means the SUMMARY call errored (which says nothing
    /// about the turn's own request, so the turn is re-issued).
    ///
    /// For [`CompactionReason::Overflow`] the SAME `compaction_end` also carries
    /// an ACTIONABLE `error_message` when the transcript did not shrink (ADR
    /// 0045): the one event the user sees must say what to do (a larger window,
    /// or that the summary call failed and the transcript is unchanged). It is
    /// composed HERE rather than by the caller because this is the only place
    /// that emits `compaction_end` — a second one would double the transcript
    /// line and the state frame.
    ///
    /// `will_retry` is reconciled with the outcome HERE for the same reason: it
    /// is a promise about what the loop does next, and the only party that
    /// knows both halves is this function. An overflow recovery that lands on
    /// `Skipped` settles the turn, so it must not promise a retry.
    async fn run_compaction(
        &mut self,
        reason: CompactionReason,
        will_retry: bool,
        instructions: Option<String>,
        turn: &CancellationToken,
    ) -> CompactionRan {
        self.emit(RpcEvent::compaction_start { reason });
        let mut aborted = false;
        let mut error_message: Option<String> = None;
        // The compaction's own output (pi's `CompactionResult` shape), shown on
        // the transcript card. `None` unless the summary was actually produced.
        let mut result: Option<Value> = None;
        // The overflow recovery's outcome needs a DIFFERENT message from the
        // transient ones (below): only the user can act on a window too small.
        let overflow = reason == CompactionReason::Overflow;
        // What actually happened (the return value — see above).
        let mut ran = CompactionRan::Skipped;
        // The keep-recent budget comes from the COMPACTOR (its config copy +
        // THIS model's window), not from `catalog.compaction` directly: the
        // catalog budget is catalog-wide while the window is per-model, and an
        // uncapped budget can cover the whole transcript of a small-window
        // model — a compaction that shrinks nothing (see `keep_budget`).
        // Computed BEFORE the ctx: `keep_budget(&self)` must not overlap the
        // `compactor: &mut self.compactor` borrow.
        let keep_recent_tokens = self.compactor.keep_budget();
        let mut ctx = compact::CompactionCtx {
            session_id: &self.session_id,
            model: &self.model,
            provider: &*self.provider,
            store: &self.store,
            keep_recent_tokens,
            instructions,
            compactor: &mut self.compactor,
        };
        match compact::run_compaction(&mut ctx, &mut self.messages, turn).await {
            compact::CompactionOutcome::Skipped => {
                // (ADR 0045) An overflow that found NOTHING old enough to
                // summarize is a dead end the user can act on (only a bigger
                // window fixes it), so the ONE `compaction_end` carries that
                // sentence instead of leaving the caller to invent a second
                // event. `aborted` stays `false` — a `Skipped` compaction is
                // not an abort, nothing failed.
                if overflow {
                    error_message = Some(
                        "Context overflow: not enough older context to compact — try a larger-context model."
                            .to_string(),
                    );
                }
            }
            compact::CompactionOutcome::Compacted {
                context_tokens,
                summary,
                cost,
            } => {
                ran = CompactionRan::Compacted;
                // The summary is the compaction's OUTPUT — the one thing worth
                // reading and, until issue #90, visible only to the model. It
                // rides `result` (pi's `CompactionResult` carries a `summary`
                // field for the same reason) so `normalize` can render it as the
                // card's body.
                result = Some(json!({ "summary": summary }));
                // The re-estimate is the post-compaction BASELINE (the
                // `context_usage_update` frame — the percentage drops
                // after the compaction instead of staying at the
                // pre-compaction value).
                self.last_context_tokens = context_tokens;
                self.emit_context_usage();
                // Issue #106: the summary call's own provider figure reaches
                // the cost channel through the SAME emitter the turn's `Usage`
                // arm uses — one frame, keyed to `self.session_id` by the
                // emitter. Since Fulcrum T2 the emitter ADDS this figure to the
                // session accumulator and frames the new TOTAL, so the
                // summariser's money joins the turn figures it followed instead
                // of standing alone. A `None` cost adds nothing and emits nothing
                // (the emitter's own gate), never a phantom `$0.00`. Emitted
                // HERE, inside the arm, so no other outcome can carry it and no
                // early exit can skip it.
                self.emit_cost_update(cost);
            }
            compact::CompactionOutcome::Failed { error } => {
                ran = CompactionRan::Failed;
                aborted = true;
                // An overflow's failure says what it cost — the transcript was
                // left AS-IS — without claiming the turn is over: the caller
                // re-issues the request (issue #90), because a failed SUMMARY
                // says nothing about whether the turn's own request fits.
                error_message = Some(if overflow {
                    format!(
                        "Context overflow: the summary call failed ({error}) — the transcript was left unchanged."
                    )
                } else {
                    error
                });
            }
        }
        // `will_retry` is the promise that the turn continues on the other side
        // of this compaction, so it is RECONCILED with what the caller is about
        // to do rather than echoed from the trigger: the one overflow outcome
        // that settles the turn is `Skipped` (the kept tail alone is over the
        // window, so a second request cannot succeed — ADR 0045's "no doomed
        // second request"). Pre-fix this line carried the trigger's `true`
        // straight through to a dead turn.
        let will_retry = will_retry && !(overflow && ran == CompactionRan::Skipped);
        self.emit(RpcEvent::compaction_end {
            reason,
            result,
            aborted,
            will_retry,
            error_message,
        });
        ran
    }

    /// The model request (the `messages` vec + the tool specs + the
    /// sampling options — `reasoning_effort` from `set_thinking_level`).
    /// The advertised specs are FILTERED (finding B): `tool_specs()`
    /// restricted to the `enabled_tools` set (`None` = all) + `subagent`
    /// dropped for a subagent child (`subagent: None` — the child cannot
    /// dispatch subagents; the parent may).
    fn model_request(&self) -> ModelRequest {
        ModelRequest {
            model: self.model.id.clone(),
            messages: self.messages.clone(),
            tools: Self::advertised_tool_specs(
                &self.permissions.enabled_tools,
                self.subagent.is_none(),
                &self.tool_registry,
            ),
            options: ModelOptions {
                temperature: None,
                max_tokens: None,
                reasoning_effort: self.thinking_level.clone(),
                stream: true,
            },
            session_id: Some(self.session_id.clone()),
        }
    }

    /// The tool specs advertised to the model (the `enabled_tools` filter +
    /// the subagent drop for a child) — the SAME value `model_request` sends
    /// as `tools[]`, so the prompt's `<tools>` section can never disagree
    /// with the API param (ADR 0017).
    pub fn advertised_specs(&self) -> Vec<ToolSpec> {
        Self::advertised_tool_specs(
            &self.permissions.enabled_tools,
            self.subagent.is_none(),
            &self.tool_registry,
        )
    }

    /// (ADR 0102 / issue #183 F1) The registry this loop dispatches through.
    ///
    /// `&[…]`, not a `Vec`, because both dispatch paths read it per call and an
    /// entry is a spec clone plus an `Arc`. It is `pub` for the same reason
    /// `advertised_specs` is: the STAYING desktop reads the loop's tool surface,
    /// and after F2 the two are the same question — "what can this session
    /// reach".
    ///
    /// (F2) The composition happens at the CONSTRUCTION SITE, not in `new`:
    /// `worker/core.rs::default_build_loop` hands this field
    /// `builtins() ++ host_entries_attached(env.host_tools, …)` through
    /// [`AgentLoop::set_tool_registry`], because the specs arrive on the envelope
    /// and `new` is already a 23-positional-argument constructor with a
    /// source-lint reading its call-site shape. A loop that is never given a
    /// registry keeps `builtins()` — the 12 engine-owned entries — and therefore
    /// advertises `tool_specs()`'s 19 names and NO host tool. That is the state a
    /// Supervisor that sends no `hostTools` gets, and since F3 it is 19 and not the
    /// 26 it was while the board verbs were still engine names. Every one of the
    /// model's 26 names is present only when the host specs arrive; nothing in this
    /// crate can supply the other 7 any more.
    pub fn tool_registry(&self) -> &[crate::tools::exec::ToolEntry] {
        &self.tool_registry
    }

    /// THE single definition of "the registry half": the names of this loop's
    /// `tool_registry` entries that [`tool_specs`] does not carry — i.e. exactly
    /// the HOST tools of this session.
    ///
    /// Same rule [`AgentLoop::advertised_tool_specs`] already applies to build
    /// the second half of the advertised set (`builtins()` takes its specs from
    /// the table, by construction, so what the table does not carry is precisely
    /// what the host sent). Keeping it in one place is what makes the modal's
    /// `host_tool_specs()` list and the dispatch's `host_tool_names()` list the
    /// same SET rather than two lists that happen to agree today.
    ///
    /// Returns `vec![]` for a session with no host specs — the state a Supervisor
    /// that sends no `hostTools` gets — which is the honest "no host surface"
    /// value the resolver narrows against.
    pub fn host_tool_names(&self) -> Vec<String> {
        let carried: Vec<String> = tool_specs().into_iter().map(|spec| spec.name).collect();
        self.tool_registry
            .iter()
            .map(|entry| entry.spec.name.clone())
            .filter(|name| !carried.contains(name))
            .collect()
    }

    /// The tool specs advertised to the model: **the COMPOSED set** (the
    /// engine's `tool_specs()` table, then the registry's own entries that the
    /// table does not carry) filtered by (a) `enabled_tools` (`None` = all;
    /// `Some(v)` = exactly `v` — `Some(vec![])` = NO tools) and (b) dropping
    /// `subagent` AND `list_agents` when the session is a subagent child
    /// (`is_child` — `subagent: None`; the child cannot dispatch subagents, so
    /// listing dispatch targets is pointless token burn — but a native parent
    /// may). The `dispatch_tool` gate remains as defense in depth.
    ///
    /// # Why the registry is a PARAMETER and the second half comes from it
    ///
    /// (ADR 0102 §2.3) Reading the registry is what lets an engine advertise a
    /// tool no Rust code in fulcrum has ever named. The FIRST half stays
    /// [`tool_specs`] and not the registry's own specs for one reason — the
    /// registry's entries take their specs FROM `tool_specs()`
    /// (`registry::builtins` reads it), so the composed set is byte-identical
    /// either way for every engine-owned name, and keeping the table as the
    /// primary half is what pins F2 as additive: a session with no host tools
    /// gets exactly the engine's own list. (Since F3 that list is 19 names, not
    /// the 26 it was while the board verbs were engine entries — so the
    /// "additive" claim now has a cost attached: a Supervisor that sends no
    /// `hostTools` gets a SMALLER surface than 0.7.0 gave it, by exactly the 7
    /// verbs it must now send. That is the whole design, and it is why the
    /// desktop's pin bump and its `host_tools` list cannot half-ship.)
    ///
    /// # The two ordering decisions, both deliberate
    ///
    /// * **`enabled_tools` filters the COMPOSED set, not just the table.** The
    ///   wire field IS the harness allowlist (`core.rs` applies it VERBATIM, no
    ///   mapping), so a host tool a session did not name is not advertised —
    ///   which is the only ordering consistent with the existing convention and
    ///   with the rule `every_advertised_tool_reaches_an_executor` exists to
    ///   enforce. Appending host entries AFTER the filter would advertise a tool
    ///   the user switched off and then answer `tool not enabled` for the whole
    ///   session: advertised-and-dead, the exact class that census hunts.
    /// * **FIRST occurrence of a name wins.** A host spec that reuses an
    ///   engine-owned name is therefore shadowed by the engine's own entry, which
    ///   matches `dispatch_tool`'s precedence exactly (`lookup` finds the
    ///   built-in first, because `builtins()` comes first in the composed vec).
    ///   Advertising and dispatching agree about who answers a shadowed name; a
    ///   last-wins filter here would advertise the host's description while
    ///   dispatching the engine's executor.
    ///   (PR #39 review, Finding 1: this branch is now DEFENCE IN DEPTH and not the
    ///   only thing standing between a host and an engine name — `host_entries`
    ///   refuses an engine-owned name at compose time, so such a spec never reaches
    ///   a registry entry at all. The dedupe stays: it is what keeps advertising
    ///   correct for any entry this filter is handed, and a filter that assumed the
    ///   refusal would be a second owner of the rule.)
    /// * A child's drop list is name-based (`subagent` / `list_agents`), so a host
    ///   tool is inherited by a child as an ordinary tool — it is not a delegation
    ///   route, and the recursion guard is about dispatch, not about host verbs.
    fn advertised_tool_specs(
        enabled_tools: &Option<Vec<String>>,
        is_child: bool,
        registry: &[crate::tools::exec::ToolEntry],
    ) -> Vec<ToolSpec> {
        let mut specs = tool_specs();
        // The registry half: every entry the table does not already carry. At F2
        // that is EXACTLY the host entries (`builtins()` takes its specs from the
        // table, by construction), and it is why this loop adds no name when there
        // are no host tools — the pin `advertised_specs` and `tool_specs()` stay
        // one set.
        //
        // Collected through a `Vec` rather than `extend(iter)` because the filter's
        // predicate reads `specs` itself — the borrow checker's point, not a
        // design choice, and the clone is one spec per HOST entry only.
        let carried: Vec<String> = specs.iter().map(|spec| spec.name.clone()).collect();
        let added: Vec<ToolSpec> = registry
            .iter()
            .map(|entry| entry.spec.clone())
            .filter(|spec| !carried.contains(&spec.name))
            .collect();
        specs.extend(added);
        let mut seen: Vec<String> = Vec::with_capacity(specs.len());
        specs
            .into_iter()
            .filter(|spec| {
                // FIRST occurrence wins (the engine's own entry precedes a host
                // spec of the same name in the composed vec).
                if seen.contains(&spec.name) {
                    return false;
                }
                seen.push(spec.name.clone());
                let enabled = match enabled_tools {
                    Some(tools) => tools.contains(&spec.name),
                    None => true,
                };
                let not_child =
                    !is_child || (spec.name != "subagent" && spec.name != "list_agents");
                enabled && not_child
            })
            .collect()
    }
}

/// The tool result's text (the first text block). TEST-ONLY (the
/// production `tool` message keeps the result's FULL `Blocks` — the
/// provider's `to_wire` is the wire shape; this is the assertion
/// helper for the `dispatch_tool` results).
#[cfg(test)]
pub(crate) fn result_text(result: &ToolResult) -> String {
    result
        .content
        .iter()
        .find_map(|b| match b {
            ContentBlock::Text { text } => Some(text.clone()),
            ContentBlock::Image { .. } => None,
        })
        .unwrap_or_default()
}

// (Step A.3) RAISED from `pub(crate)`: the STAYING desktop
// `worker/manager/subagent_flow.rs` names
// `crate::agent::harness::r#loop::tool_specs`, and a package boundary erases
// `pub(crate)`. The free function itself is `pub` in `tool_specs.rs` for the
// same reason (`commands/settings.rs` names it at the `harness` root).
pub use super::tool_specs::tool_specs;

mod codemode;
mod emit;
mod gate;
mod tools;
mod turn;

use emit::TurnAccumulator;

#[cfg(test)]
mod tests;
