//! The subagent dispatch seam (ADR 0025): `InProcessDispatcher`
//! (delegates to `SubagentSessionManager::dispatch_native` — the current
//! behavior; after Task 5, `dispatch_native` delegates to the
//! `WorkerManager`, so this is the test path) / `IpcDispatcher` (Task 2 —
//! the Worker: `SubagentDispatch` / `SubagentResult` round-trip) /
//! `MockDispatcher` (test double — the `SubagentWait` select tests).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::events::EventSink;
use crate::harness::catalog::{Model, ModelCatalog};
use crate::harness::launch::OverrideSource;
use crate::harness::provider::ToolCall;
use crate::subagent::{
    AgentNameResolution, LaunchConfig, SubagentCancel, SubagentFailureReason, SubagentOutcome,
    SubagentSessionManager,
};
use crate::tools::{ContentBlock, ToolResult};

/// The subagent dispatch seam (ADR 0025): `InProcessDispatcher`
/// (delegates to `SubagentSessionManager::dispatch_native` — the current
/// behavior; after Task 5, `dispatch_native` delegates to the
/// `WorkerManager`, so this is the test path) / `IpcDispatcher` (Task 2 —
/// the Worker: `SubagentDispatch` / `SubagentResult` round-trip) /
/// `MockDispatcher` (test double — the `SubagentWait` select tests).
pub trait SubagentDispatcher: Send + Sync {
    /// Mirrors `SubagentSessionManager::dispatch_native`'s signature
    /// VERBATIM (same parameters, same
    /// `(oneshot::Receiver<SubagentOutcome>, SubagentCancel)` return).
    #[allow(clippy::too_many_arguments)]
    fn dispatch(
        &self,
        parent_session_id: &str,
        parent_cwd: &std::path::Path,
        parent_model: &Model,
        parent_enabled_tools: Vec<String>,
        agent_name: String,
        name_resolution: AgentNameResolution,
        launch: LaunchConfig,
        task: String,
        sink: &Arc<dyn EventSink>,
    ) -> (
        tokio::sync::oneshot::Receiver<SubagentOutcome>,
        SubagentCancel,
    );
}

/// The in-process dispatcher (delegates to
/// `SubagentSessionManager::dispatch_native` verbatim — the current
/// behavior).
pub struct InProcessDispatcher(Arc<SubagentSessionManager>);

impl InProcessDispatcher {
    pub fn new(manager: Arc<SubagentSessionManager>) -> Self {
        Self(manager)
    }
}

impl SubagentDispatcher for InProcessDispatcher {
    #[allow(clippy::too_many_arguments)]
    fn dispatch(
        &self,
        parent_session_id: &str,
        parent_cwd: &std::path::Path,
        parent_model: &Model,
        parent_enabled_tools: Vec<String>,
        agent_name: String,
        name_resolution: AgentNameResolution,
        launch: LaunchConfig,
        task: String,
        sink: &Arc<dyn EventSink>,
    ) -> (
        tokio::sync::oneshot::Receiver<SubagentOutcome>,
        SubagentCancel,
    ) {
        self.0.dispatch_native(
            parent_session_id,
            parent_cwd,
            parent_model,
            parent_enabled_tools,
            agent_name,
            name_resolution,
            launch,
            task,
            sink,
        )
    }
}

/// A test double for the `SubagentWait` select tests (the `loop.rs`
/// in-file tests that exercise the dispatch SELECT — the outcome vs
/// turn-cancel race — without a real dispatch): a canned
/// `(oneshot, SubagentCancel)` queue the test resolves.
///
/// The queue holds the oneshot's RECEIVER (the test keeps the paired
/// SENDER — it is the only party that can resolve the oneshot; `dispatch`
/// returns the receiver, which the loop's `select!` awaits). An empty
/// queue returns a never-resolving oneshot + a no-op `SubagentCancel`
/// (the `select!`'s outcome arm never fires; the turn-cancel arm wins).
pub struct MockDispatcher {
    pub outcomes: Mutex<
        VecDeque<(
            tokio::sync::oneshot::Receiver<SubagentOutcome>,
            SubagentCancel,
        )>,
    >,
}

impl MockDispatcher {
    pub fn new() -> Self {
        Self {
            outcomes: Mutex::new(VecDeque::new()),
        }
    }

    /// Queue a canned `(oneshot, SubagentCancel)` pair (the next
    /// `dispatch` pops it — the test keeps the SENDER to resolve it).
    pub fn queue(
        &self,
        rx: tokio::sync::oneshot::Receiver<SubagentOutcome>,
        cancel: SubagentCancel,
    ) {
        self.outcomes.lock().unwrap().push_back((rx, cancel));
    }
}

impl Default for MockDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl SubagentDispatcher for MockDispatcher {
    #[allow(clippy::too_many_arguments)]
    fn dispatch(
        &self,
        _parent_session_id: &str,
        _parent_cwd: &std::path::Path,
        _parent_model: &Model,
        _parent_enabled_tools: Vec<String>,
        _agent_name: String,
        _name_resolution: AgentNameResolution,
        _launch: LaunchConfig,
        _task: String,
        _sink: &Arc<dyn EventSink>,
    ) -> (
        tokio::sync::oneshot::Receiver<SubagentOutcome>,
        SubagentCancel,
    ) {
        match self
            .outcomes
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .pop_front()
        {
            Some((rx, cancel)) => (rx, cancel),
            None => {
                // A never-resolving oneshot + a no-op `SubagentCancel`
                // (the test's `select!` waits on the turn token instead —
                // the outcome never arrives).
                let (tx, rx) = tokio::sync::oneshot::channel();
                std::mem::forget(tx);
                (rx, SubagentCancel::none())
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The subagent tool-call gate + dispatch flow (moved from `loop.rs` — these
// are free functions of the values they need, so this module never depends
// on `AgentLoop`; `loop.rs` keeps a thin wrapper that supplies its fields).
// ---------------------------------------------------------------------------

/// The `enabled_tools`-filter name for `name` (the `dispatch_subagent` →
/// `subagent` alias — the model may emit either name for the same tool).
pub(crate) fn effective_tool_name(name: &str) -> &str {
    if name == "dispatch_subagent" {
        "subagent"
    } else {
        name
    }
}

/// Whether `name` is a `subagent` / `dispatch_subagent` tool call (the
/// parallel-batch detection — the `dispatch_tool` `match` routes both to
/// `dispatch_subagent`).
pub(crate) fn is_subagent_call(name: &str) -> bool {
    name == "subagent" || name == "dispatch_subagent"
}

/// Whether `name` passes the `enabled_tools` filter (`None` = all enabled).
pub(crate) fn is_tool_enabled(enabled_tools: Option<&[String]>, name: &str) -> bool {
    match enabled_tools {
        Some(tools) => tools.iter().any(|t| t == effective_tool_name(name)),
        None => true,
    }
}

/// Whether `tc` is a `subagent` call that PASSES the `enabled_tools`
/// filter (the `dispatch_tool` check, replicated — so the parallel batch
/// only dispatches ENABLED subagents; a disabled one falls through to
/// `dispatch_tool`'s "tool not enabled" error in the sequential pass).
pub(crate) fn is_enabled_subagent_call(enabled_tools: Option<&[String]>, tc: &ToolCall) -> bool {
    is_subagent_call(&tc.name) && is_tool_enabled(enabled_tools, &tc.name)
}

/// The parent-session values a subagent dispatch needs (the `AgentLoop`
/// fields the flow reads, passed explicitly so `dispatch.rs` stays free of
/// `AgentLoop`).
pub(crate) struct SubagentParent<'a> {
    pub session_id: &'a str,
    pub space_cwd: &'a std::path::Path,
    pub model: &'a Model,
    pub enabled_tools: Option<&'a [String]>,
    pub sink: &'a Arc<dyn EventSink>,
    pub catalog: &'a ModelCatalog,
    /// (Fulcrum T3) The PACKAGED ADR 0066 override layer the parent loop holds
    /// (was `config_dir`, which `resolve_launch` read `settings.json` from).
    /// `None` = a layer that cannot speak; `Some(map)` = a layer that may be
    /// empty — the distinction `resolve_launch` keeps.
    pub agent_overrides:
        Option<&'a std::collections::HashMap<String, crate::config_types::AgentOverrideFields>>,
    /// The names of the parent's HOST tools — every registry entry `tool_specs()`
    /// does not carry. `resolve_agent_launch` needs them so a definition's
    /// `tools:` list can narrow TO a host verb instead of widening past it.
    /// Owned, not borrowed: every neighbour is a `&'a` only because each reads a
    /// long-lived loop field; this one is computed per dispatch.
    pub host_tool_names: Vec<String>,
}

/// The `subagent` dispatch's outcome (the `SubagentOutcome` mapping).
///
/// BOTH arms carry the child's reported cost out of the outcome, because the
/// parent's loop owns the session total that must include it (see
/// [`dispatch_subagent`]'s return type). The figure is LOOP STATE: it is folded
/// into `AgentLoop::cost_acc` and framed as the parent's next `cost_update`. It
/// is never put in the parent's PROMPT — that half of the original ruling
/// stands, and `subagent_prompt_carries_no_money` /
/// `the_folded_figure_never_enters_the_parents_prompt` pin it.
enum SubagentWait {
    Completed {
        output: String,
        /// The child's reported total
        /// (`crate::subagent::SubagentMetrics::cost`), `None` = it never
        /// reported a figure. Folded into the parent's accumulator, never
        /// rendered into the parent's prompt.
        cost: Option<f64>,
    },
    /// A **Dead Subagent** (ADR 0055): the three fields the `Failed` outcome
    /// gained, plus the human `error`. `output` is the salvage the parent
    /// reads (rendered by `salvage_text` — the ONE place); `reason` is carried
    /// for completeness and deliberately NOT put in the parent's prompt (the
    /// Client reads it off `subagent-closed`). `cost` is the one metric the
    /// parent's LOOP needs — a child that was reaped mid-work was still billed
    /// for it, and the parent's stored total must say so.
    Failed {
        reason: SubagentFailureReason,
        error: String,
        output: String,
        cost: Option<f64>,
    },
    Cancelled,
}

/// [`dispatch_subagent_with_close`]'s no-hook form, for this module's own tests
/// and for any caller that is NOT inside a concurrent batch (where a close a few
/// statements later is the same close, with nothing stranded in between).
///
/// `#[cfg(test)]` ON PURPOSE, and the warning that prompted it is correct: the
/// only production caller is the loop's own `dispatch_subagent_with_close`, so a
/// non-test wrapper with no non-test caller is `dead_code`. The answer is to not
/// keep the wrapper, not to `#[allow]` it.
#[cfg(test)]
pub(crate) async fn dispatch_subagent(
    dispatcher: Option<&Arc<dyn SubagentDispatcher>>,
    parent: &SubagentParent<'_>,
    params: &Value,
    turn: &CancellationToken,
) -> (ToolResult, Option<f64>) {
    dispatch_subagent_with_close(dispatcher, parent, params, turn, None).await
}

/// `subagent` dispatch: the parent's `SubagentDispatcher` (the
/// `WorkerManager`'s `dispatch_subagent` flow — the child is a WORKER
/// process; the ADR 0025 re-plumb — the in-process `AgentLoop` child
/// is GONE).
///
/// Returns the `ToolResult` the parent reads AND the child's reported cost as a
/// separate value (Fulcrum T2's one-writer fix). The cost is a return value and
/// not a field of the `ToolResult` on purpose: `ToolResult::content` is the
/// text that goes into the parent's transcript and therefore into the next
/// model call's prompt, so money that rides in it is money the model reads.
/// The CALLER — the parent's loop — folds it into `cost_acc` (see
/// `AgentLoop::fold_child_cost`), which is the only thing that can produce a
/// parent total that includes its children: the Supervisor that owns the child
/// cannot see the parent's accumulator, and a frame it wrote to the parent's
/// store key would be a SECOND writer racing the parent's own frames — which is
/// exactly the defect this seam removed.
///
/// AND [`dispatch_subagent_with_close`], plus the per-child CLOSE hook the
/// concurrent batch needs.
///
/// `on_close` runs the instant THIS child's outcome is in hand, with the
/// `ToolResult` that outcome produced, and BEFORE the caller's batch barrier
/// sees anything. `None` on every path that is not a live dispatch (an absent
/// dispatcher, a rejected `task`, a `tools:` refusal): there is no child, so
/// there is nothing to close early, and the caller's own close still covers the
/// row.
///
/// WHY THE CLOSE CANNOT WAIT FOR THE BATCH. `run_tool_batch` dispatches every
/// `subagent` call CONCURRENTLY and then `join_all`s them, so a batch whose
/// first child finished is still parked at that barrier while its last child
/// runs — and the row's close is emitted in the SEQUENTIAL loop AFTER the
/// barrier. Measured, not inferred:
/// `a_hanging_batch_mate_does_not_strand_the_finished_row`
/// (`harness/loop/tests/subagents.rs`) drives two `subagent` calls where the
/// first child resolves and the second hangs, and on the pre-fix code it reads
/// `opened = ["t1","t2"]` with `closed = []` — the finished child's card spins
/// for as long as its batch-mate runs, which on the operator's corpus is the
/// difference between `27s` and `9m53s`.
///
/// This is NOT the reap-grace race `subagent_flow.rs` documents (that one is a
/// child's OWN row orphaned by the teardown window) and not the shape
/// `close_announced_tool_calls` fixes (an attempt that announced calls and then
/// DIED). Both are the child's or the attempt's rows; this is a PARENT row whose
/// child is alive and well and merely slower than its batch-mates. The evidence
/// that separates them is in the operator's database: 124 of 124 multi-child
/// batches are all-settled or all-open, never partial — a per-child race would
/// have produced partials.
///
/// The hook is a plain `&(dyn Fn …)` rather than a channel or a future because
/// the close is a pure emission (the loop's `emit` takes `&self`) and the caller
/// needs it at a point where it holds only a SHARED borrow of itself — the same
/// constraint that puts `fold_child_cost` in the sequential loop instead of
/// inside these futures. `Send + Sync` because those futures are spawned.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn dispatch_subagent_with_close(
    dispatcher: Option<&Arc<dyn SubagentDispatcher>>,
    parent: &SubagentParent<'_>,
    params: &Value,
    turn: &CancellationToken,
    on_close: Option<&(dyn Fn(&ToolResult) + Send + Sync)>,
) -> (ToolResult, Option<f64>) {
    let Some(dispatcher) = dispatcher else {
        return (
            ToolResult {
                content: vec![ContentBlock::Text {
                    text: "subagent dispatch is not available in this session".to_string(),
                }],
                details: None,
                is_error: true,
            },
            // Nothing was dispatched, so nothing was spent.
            None,
        );
    };
    let (task, launch) = match crate::interactive::dispatch_params(params) {
        Some(p) => p,
        None => {
            return (
                ToolResult {
                    content: vec![ContentBlock::Text {
                        text: "invalid params: `task` is required".to_string(),
                    }],
                    details: None,
                    is_error: true,
                },
                None,
            );
        }
    };
    // The label is TRIMMED here, at the one binding that feeds BOTH consumers:
    // `resolve_launch` selects on `agent_name.trim()`, so a padded `"  scout  "`
    // is a genuine `Matched`. Handing the RAW string downstream would put a
    // label on the wire that the resolver never selected by, and the
    // `subagent-session-started` payload would print the padding while its
    // `nameResolution` described the trimmed name — a marker and a label about
    // two different strings (the UI's row shows the padding verbatim). Trimming
    // at the EMITTER instead would leave the wire raw and the payload trimmed,
    // i.e. the same disagreement one hop earlier; and `resolve_launch` keeps its
    // own `trim()` because its other callers (the Agents modal) pass raw names.
    let agent_name = params
        .get("agentName")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    // ADR 0020: resolve `agentName` against the discovered Agent definitions
    // (layered — explicit params win; no match / empty = config-less, never an
    // error). (issue #47) The resolution is NOT a control-flow decision — it
    // changes nothing here — it is the payload the UI reads: `Unmatched` is a
    // name that matched no definition, i.e. a child running the parent's config
    // under a label no one wrote down.
    let (launch, name_resolution, tools_refused) = crate::harness::launch::resolve_launch(
        &launch,
        &agent_name,
        parent.catalog,
        parent.agent_overrides,
        parent.space_cwd,
        &parent.host_tool_names,
        parent.enabled_tools,
    );
    // (ADR 0084) A `tools:` list the parent's `enabled_tools` emptied by
    // INTERSECTION means the child would start with ZERO tools — every verb the
    // definition asked for is switched off in this app's Settings. That is not a
    // config to run, and it is not something the child can report (it fails
    // every call it makes), so the dispatch REFUSES here, before the worker
    // exists. The other two ways a list empties deliberately do NOT come here:
    // a membership miss falls through to the parent's set (ADR 0067's typo
    // defence) and a `deny` that empties is an intentional zero — both report
    // `None` above, and the difference is the whole design.
    if let Some(refusal) = tools_refused {
        return (
            ToolResult {
                content: vec![ContentBlock::Text {
                    text: format!(
                        "refused: agent `{agent_name}` would start with zero tools — every tool in \
                         its {source} `tools:` list is disabled in this app's settings: {dropped}. \
                         Enable them, name different tools in the definition, or dispatch without \
                         an agent name.",
                        source = match refusal.source { OverrideSource::Override => "override", OverrideSource::File => "definition", OverrideSource::Parent => "parent" },
                        dropped = refusal.dropped.join(", "),
                    ),
                }],
                details: None,
                is_error: true,
            },
            // Nothing was dispatched, so nothing was spent.
            None,
        );
    }
    let (dispatch_rx, cancel) = dispatcher.dispatch(
        parent.session_id,
        parent.space_cwd,
        parent.model,
        parent.enabled_tools.map(|v| v.to_vec()).unwrap_or_default(),
        agent_name,
        name_resolution,
        launch,
        task,
        parent.sink,
    );
    let outcome = tokio::select! {
        r = dispatch_rx => match r {
            Ok(SubagentOutcome::Completed { output, metrics }) => SubagentWait::Completed {
                output,
                cost: metrics.cost,
            },
            Ok(SubagentOutcome::Failed {
                reason,
                error,
                output,
                metrics,
            }) => SubagentWait::Failed {
                reason,
                error,
                output,
                cost: metrics.cost,
            },
            // The worker task vanished without resolving (app exit) —
            // the dispatch is gone: cancel. NO outcome was in scope, so
            // there is nothing to salvage here (ADR 0055): the `Cancelled`
            // arm below stays exactly as terse as it was.
            Err(_) => SubagentWait::Cancelled,
        },
        _ = turn.cancelled() => {
            cancel.cancel();
            SubagentWait::Cancelled
        }
    };
    let (result, cost) = match outcome {
        SubagentWait::Completed { output, cost } => (
            ToolResult {
                content: vec![ContentBlock::Text { text: output }],
                details: None,
                is_error: false,
            },
            cost,
        ),
        SubagentWait::Failed {
            reason,
            error,
            output,
            cost,
        } => {
            // The `reason` is NOT part of the parent's prompt — the Client
            // reads it off the `subagent-closed` payload. The child's money is
            // not in the prompt either: it leaves through the SECOND half of
            // this return value, which the loop folds into its own accumulator.
            // The salvage text below stays byte-identical — a parent must never
            // see a price in the text its child produced.
            let _ = reason;
            (
                ToolResult {
                    content: vec![ContentBlock::Text {
                        text: salvage_text(&error, &output),
                    }],
                    details: None,
                    is_error: true,
                },
                cost,
            )
        }
        SubagentWait::Cancelled => (
            ToolResult {
                content: vec![ContentBlock::Text {
                    text: "cancelled".to_string(),
                }],
                details: None,
                is_error: true,
            },
            // A cancelled dispatch has no outcome to read a figure off. The
            // child's own frames still land on the CHILD's row, and the
            // Supervisor's `subagent-closed` hand-off still reports its usage —
            // the parent simply has nothing to fold.
            None,
        ),
    };
    // THE EARLY CLOSE. This child's outcome is settled and its card is about to
    // sit at the batch barrier waiting for slower siblings, so close its row
    // HERE — see [`dispatch_subagent_with_close`]'s doc for the measurement that
    // makes this necessary.
    //
    // `cancel.cancel()` is NOT repeated here on the `Cancelled` arm: the token is
    // already cancelled on that path (it is the only way the arm is reached), and
    // the dispatch arm's `Err(_)` has no child left to cancel.
    if let Some(on_close) = on_close {
        on_close(&result);
    }
    (result, cost)
}

/// The parent-facing text for a **Dead Subagent** (ADR 0055) — the ONE place
/// the salvage is rendered. A reaped / crashed child's partial answer is the
/// most valuable thing the parent can get, so it follows the error instead of
/// being thrown away; the banner says plainly that the child did NOT finish,
/// so the parent neither mistakes the text for a settled answer nor re-does
/// work the child already did.
///
/// With NOTHING captured, the banner would be a lie ("its partial output
/// follows" — followed by nothing), so the bare error line is all it gets.
fn salvage_text(error: &str, output: &str) -> String {
    if output.is_empty() {
        return format!("subagent failed: {error}");
    }
    format!(
        "subagent failed: {error}\n\
         It may have been making progress; its partial output follows. Its full \
         transcript is still open in the Subagents panel.\n\
         ─── partial output ───\n\
         {output}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::EventSink;
    use crate::harness::ModelCatalog;
    use crate::subagent::SubagentOutcome;
    use std::time::Duration;

    /// A no-op `EventSink` (the `dispatch` signature's `sink` parameter —
    /// the `dispatch_native` re-plumb's no-op; the lifecycle events ride
    /// the `WorkerManager`'s `sink_for` lookup).
    struct NoopSink;
    impl EventSink for NoopSink {
        fn emit(&self, _event: &str, _payload: serde_json::Value) {}
    }

    /// A fake OpenAI-compatible model (the `fake_worker`'s `model_key`
    /// `fake/m1` resolves against the parent's catalog).
    fn test_model() -> Model {
        Model {
            id: "m1".to_string(),
            provider: "fake".to_string(),
            base_url: "http://fake/v1".to_string(),
            api_key: "k".to_string(),
            context_window: 100_000,
            cost_per_mtok_in: 0.0,
            cost_per_mtok_out: 0.0,
            supports_tools: true,
            supports_thinking: false,
            thinking_levels: Vec::new(),
            api: Some("openai-completions".to_string()),
        }
    }

    /// (ADR 0055 — the salvage) A `Failed` outcome WITH partial output gets
    /// the banner: the parent is told the child did NOT finish, that the text
    /// below it is unfinished work, and where to read the full transcript.
    /// Before this the parent got the bare `subagent failed: <outcome>` line
    /// and 29 minutes of findings were thrown away.
    #[tokio::test]
    async fn a_failed_dispatch_with_output_includes_the_partial_output_banner() {
        let text = dispatch_failed_with_output("Finding one. Finding two.").await;
        assert!(
            text.starts_with("subagent failed: unresponsive\n"),
            "the error line still leads (the failure is never hidden), got: {text}"
        );
        assert!(
            text.contains("It may have been making progress; its partial output follows."),
            "the parent is told the text below is unfinished, got: {text}"
        );
        assert!(
            text.contains("Its full transcript is still open in the Subagents panel."),
            "the parent is pointed at the transcript, got: {text}"
        );
        assert!(
            text.contains("─── partial output ───\nFinding one. Finding two."),
            "the banner is followed by the captured text verbatim, got: {text}"
        );
    }

    /// (ADR 0055) A `Failed` outcome with NOTHING captured emits ONLY the
    /// error line. A banner promising "its partial output follows" over an
    /// empty block would be a lie the parent has to parse around, so the
    /// pre-existing terse text is exactly what a truly-empty child gets.
    #[tokio::test]
    async fn a_failed_dispatch_with_no_output_omits_the_partial_output_banner() {
        let text = dispatch_failed_with_output("").await;
        assert_eq!(
            text, "subagent failed: unresponsive",
            "no output → no banner, and no trailing separator"
        );
        assert!(
            !text.contains("partial output"),
            "the banner must not appear, got: {text}"
        );
    }

    /// The harness for both salvage tests: `dispatch_subagent` (the real flow
    /// — the params parse, the launch resolve, the `SubagentWait` `select!`)
    /// on a `MockDispatcher` resolving a `Failed` whose `output` is `output`.
    /// Returns the `ToolResult` only — these two pins read the salvage TEXT;
    /// the money half of the return value is pinned by
    /// `a_failed_outcome_carries_the_childs_cost_out_of_the_select`.
    async fn dispatch_failed_with_output(output: &str) -> String {
        let dispatcher = MockDispatcher::new();
        let (tx, rx) = tokio::sync::oneshot::channel::<SubagentOutcome>();
        dispatcher.queue(rx, SubagentCancel::none());
        tx.send(SubagentOutcome::Failed {
            reason: SubagentFailureReason::Unresponsive,
            error: "unresponsive".to_string(),
            output: output.to_string(),
            metrics: crate::subagent::SubagentMetrics::default(),
        })
        .unwrap();
        let dispatcher: Arc<dyn SubagentDispatcher> = Arc::new(dispatcher);
        let sink: Arc<dyn EventSink> = Arc::new(NoopSink);
        let catalog = ModelCatalog::default();
        let model = test_model();
        let (result, _cost) = dispatch_subagent(
            Some(&dispatcher),
            &SubagentParent {
                session_id: "p1",
                space_cwd: std::path::Path::new("/tmp/space"),
                model: &model,
                enabled_tools: None,
                sink: &sink,
                catalog: &catalog,
                agent_overrides: None,
                host_tool_names: Vec::new(),
            },
            &serde_json::json!({ "task": "the task" }),
            &CancellationToken::new(),
        )
        .await;
        assert!(
            result.is_error,
            "a `Failed` outcome is an ERROR tool result"
        );
        let ContentBlock::Text { text } = &result.content[0] else {
            panic!("expected a text block, got {:?}", result.content);
        };
        text.clone()
    }

    /// The `reason` and the child's REAL usage are NOT part of the
    /// parent's prompt — the Client reads them off the `subagent-closed`
    /// payload (the sole hand-off of a child's usage). They are carried
    /// here so the dispatch layer has the full truth in scope.
    #[tokio::test]
    async fn a_failed_outcome_carries_the_childs_cost_out_of_the_select() {
        let (result, cost) = dispatch_failed_with_metrics(0.00001243).await;
        assert_eq!(
            cost,
            Some(0.00001243),
            "the child's figure leaves the dispatch as a VALUE — the parent's \
             loop is the only thing that can add it to a total that also spans \
             the parent's own calls"
        );
        let ContentBlock::Text { text } = &result.content[0] else {
            panic!("expected a text block")
        };
        assert!(
            !text.contains("0.00001243"),
            "the figure is loop state, never prompt content: {text}"
        );
    }

    /// The harness for the money-carrying pins: the same `MockDispatcher`
    /// `Failed` flow as `dispatch_failed_with_output`, but with a REAL
    /// `metrics.cost` and returning BOTH halves of the return value.
    async fn dispatch_failed_with_metrics(cost: f64) -> (ToolResult, Option<f64>) {
        let dispatcher = MockDispatcher::new();
        let (tx, rx) = tokio::sync::oneshot::channel::<SubagentOutcome>();
        dispatcher.queue(rx, SubagentCancel::none());
        tx.send(SubagentOutcome::Failed {
            reason: SubagentFailureReason::Unresponsive,
            error: "unresponsive".to_string(),
            output: "partial".to_string(),
            metrics: crate::subagent::SubagentMetrics {
                output: "partial".to_string(),
                input_tokens: 10,
                output_tokens: 1,
                cost: Some(cost),
                duration_ms: 10,
            },
        })
        .unwrap();
        let dispatcher: Arc<dyn SubagentDispatcher> = Arc::new(dispatcher);
        let sink: Arc<dyn EventSink> = Arc::new(NoopSink);
        let catalog = ModelCatalog::default();
        let model = test_model();
        dispatch_subagent(
            Some(&dispatcher),
            &SubagentParent {
                session_id: "p1",
                space_cwd: std::path::Path::new("/tmp/space"),
                model: &model,
                enabled_tools: None,
                sink: &sink,
                catalog: &catalog,
                agent_overrides: None,
                host_tool_names: Vec::new(),
            },
            &serde_json::json!({ "task": "the task" }),
            &CancellationToken::new(),
        )
        .await
    }

    /// A `Completed` child's figure crosses the seam too — and the parent's
    /// prompt stays exactly the child's output.
    ///
    /// The `Completed` arm is the shape the money-loss defect lived in: it used
    /// to destructure `{ output, .. }` and DROP the metrics, which is what made
    /// a parent-owned total structurally unable to include children. This is
    /// the pin that says the metrics are read now, and the pin that says only
    /// the COST is read — the output stays byte-identical.
    #[tokio::test]
    async fn a_completed_outcome_carries_the_childs_cost_and_nothing_else() {
        let dispatcher = MockDispatcher::new();
        let (tx, rx) = tokio::sync::oneshot::channel::<SubagentOutcome>();
        dispatcher.queue(rx, SubagentCancel::none());
        tx.send(SubagentOutcome::Completed {
            output: "the answer".to_string(),
            metrics: crate::subagent::SubagentMetrics {
                output: "the answer".to_string(),
                input_tokens: 10,
                output_tokens: 5,
                cost: Some(0.002),
                duration_ms: 1,
            },
        })
        .unwrap();
        let dispatcher: Arc<dyn SubagentDispatcher> = Arc::new(dispatcher);
        let sink: Arc<dyn EventSink> = Arc::new(NoopSink);
        let catalog = ModelCatalog::default();
        let model = test_model();
        let (result, cost) = dispatch_subagent(
            Some(&dispatcher),
            &SubagentParent {
                session_id: "p1",
                space_cwd: std::path::Path::new("/tmp/space"),
                model: &model,
                enabled_tools: None,
                sink: &sink,
                catalog: &catalog,
                agent_overrides: None,
                host_tool_names: Vec::new(),
            },
            &serde_json::json!({ "task": "the task" }),
            &CancellationToken::new(),
        )
        .await;
        assert_eq!(cost, Some(0.002), "the child's figure is returned");
        assert!(!result.is_error, "a `Completed` child is a success");
        let ContentBlock::Text { text } = &result.content[0] else {
            panic!("expected a text block")
        };
        assert_eq!(
            text, "the answer",
            "the parent's prompt is the child's output and NOTHING else — no \
             cost, no token counts, no duration"
        );
    }

    /// `MockDispatcher` — the test resolves the QUEUED oneshot (the test
    /// keeps the SENDER; the `dispatch`'s receiver — the queued oneshot's
    /// receiver — gets the outcome) and the `SubagentCancel` is a no-op
    /// (idempotent — the `SubagentWait` select tests use it).
    #[tokio::test]
    async fn mock_dispatcher_resolves_the_queued_oneshot_and_cancel_works() {
        let dispatcher = MockDispatcher::new();
        let sink: Arc<dyn EventSink> = Arc::new(NoopSink);
        let (tx, rx) = tokio::sync::oneshot::channel::<SubagentOutcome>();
        let cancel = SubagentCancel::none();
        dispatcher.queue(rx, cancel);

        let (dispatch_rx, cancel) = dispatcher.dispatch(
            "s1",
            std::path::Path::new("/tmp"),
            &test_model(),
            Vec::new(),
            "a".to_string(),
            // The honest value for a nameless test call (the `MockDispatcher`
            // drops the parameter either way).
            AgentNameResolution::NoName,
            LaunchConfig::default(),
            "t".to_string(),
            &sink,
        );
        // The test resolves the QUEUED oneshot (the `dispatch` returned
        // its receiver — the loop's `select!` sees the outcome).
        tx.send(SubagentOutcome::Failed {
            reason: crate::subagent::SubagentFailureReason::Other,
            error: "canned".to_string(),
            output: String::new(),
            metrics: crate::subagent::SubagentMetrics::default(),
        })
        .unwrap();
        let outcome = tokio::time::timeout(Duration::from_secs(2), dispatch_rx)
            .await
            .expect("the queued oneshot resolved")
            .expect("the oneshot was not dropped");
        match outcome {
            SubagentOutcome::Failed { error, .. } => assert_eq!(error, "canned"),
            other => panic!("expected `Failed`, got {other:?}"),
        }
        // The `SubagentCancel` is a no-op (idempotent — never panics).
        cancel.cancel();
        cancel.cancel();
    }

    /// `MockDispatcher` with an EMPTY queue — a never-resolving oneshot
    /// + a no-op `SubagentCancel` (the `SubagentWait` select's outcome
    /// arm never fires; the turn-cancel arm wins).
    #[tokio::test]
    async fn mock_dispatcher_empty_queue_never_resolves() {
        let dispatcher = MockDispatcher::new();
        let sink: Arc<dyn EventSink> = Arc::new(NoopSink);
        let (rx, cancel) = dispatcher.dispatch(
            "s1",
            std::path::Path::new("/tmp"),
            &test_model(),
            Vec::new(),
            "a".to_string(),
            // The honest value for a nameless test call (the `MockDispatcher`
            // drops the parameter either way).
            AgentNameResolution::NoName,
            LaunchConfig::default(),
            "t".to_string(),
            &sink,
        );
        assert!(
            tokio::time::timeout(Duration::from_millis(50), rx)
                .await
                .is_err(),
            "the empty queue's oneshot never resolves"
        );
        cancel.cancel();
        cancel.cancel(); // idempotent, never panics
    }

    /// `HOME` restore guard (a scope-exit `Drop` — the restore happens even when
    /// an assertion panics mid-test; the same pattern as the one in
    /// `launch/tests/mod.rs`).
    struct RestoreHome(Option<std::ffi::OsString>);
    impl Drop for RestoreHome {
        fn drop(&mut self) {
            match self.0.take() {
                Some(value) => unsafe { std::env::set_var("HOME", value) },
                None => unsafe { std::env::remove_var("HOME") },
            }
        }
    }

    /// An intersection-emptied `tools:` list refuses at the DISPATCH, and the
    /// child is never started: the parent reads an error naming the disabled
    /// verbs and the rung that carried them, and the dispatcher is not invoked.
    ///
    /// Goes through the real disk path (`discover_agents`) rather than
    /// `resolve_agent_launch`, because the refusal has to cross the resolver's
    /// boundary to reach the tool result — that thread-out is what this pins.
    ///
    /// `#[allow(clippy::await_holding_lock)]` is INTENTIONAL and follows the
    /// precedent of every `env_lock()`-holding `#[tokio::test]` in this crate
    /// (`loop/tests/policy_gate.rs`, `loop/tests/param_rejection.rs`): the lock
    /// is a `std::sync::Mutex` guarding a process-wide `HOME` mutation, tests
    /// run single-threaded under `tokio::test`, and the guard must outlive the
    /// `await` or `HOME` is restored mid-resolution.
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn a_tools_list_the_parent_gate_empties_refuses_and_never_dispatches() {
        let space = crate::test_support::ScratchDir::in_env_temp("harness-dispatch-gate-", "space");
        let agent_file = space.path().join(".agents/agents/scout.md");
        std::fs::create_dir_all(agent_file.parent().unwrap()).unwrap();
        std::fs::write(
            &agent_file,
            "---\nname: scout\ndescription: Fast recon.\ntools: [read]\n---\nYou are a scout.\n",
        )
        .unwrap();

        // `resolve_launch` calls `discover_agents(Some(space_cwd))`, which ALSO
        // reads the user's `~/.pi/agent/agents` — a developer's real `scout.md`
        // would shadow this fixture, so `HOME` points at an empty scratch dir for
        // the whole set→assert→restore span under the env lock.
        let empty_home =
            crate::test_support::ScratchDir::in_env_temp("harness-dispatch-gate-home-", "home");
        let _lock = crate::test_support::env_lock();
        let original = std::env::var_os("HOME");
        let _restore = RestoreHome(original.clone());
        // SAFETY: the env lock is held for the whole set→assert→restore span, so
        // no other thread mutates `HOME` concurrently.
        unsafe { std::env::set_var("HOME", empty_home.path()) };

        // A QUEUED dispatch that must never be popped — but it is RESOLVED up
        // front, so a regression that does dispatch returns at once and the
        // assertions below go red instead of the test hanging on a `select!`
        // whose sender this test holds. The concrete handle is kept beside the
        // `Arc` so the assertion can read the queue length —
        // `Arc<dyn SubagentDispatcher>` has no `downcast_ref`.
        let mock = Arc::new(MockDispatcher::new());
        let (tx, rx) = tokio::sync::oneshot::channel::<SubagentOutcome>();
        tx.send(SubagentOutcome::Completed {
            output: "MUST NEVER BE DISPATCHED".to_string(),
            metrics: crate::subagent::SubagentMetrics::default(),
        })
        .unwrap();
        mock.queue(rx, SubagentCancel::none());
        let dispatcher: Arc<dyn SubagentDispatcher> = mock.clone();
        let enabled_tools = ["write".to_string()];
        let sink: Arc<dyn EventSink> = Arc::new(NoopSink);
        let catalog = ModelCatalog::default();
        let model = test_model();
        let (result, cost) = dispatch_subagent(
            Some(&dispatcher),
            &SubagentParent {
                session_id: "p1",
                space_cwd: space.path(),
                model: &model,
                // The app's Settings have `read` switched OFF — the verb the
                // definition's `tools:` list asks for.
                enabled_tools: Some(&enabled_tools[..]),
                sink: &sink,
                catalog: &catalog,
                agent_overrides: None,
                host_tool_names: Vec::new(),
            },
            &serde_json::json!({ "task": "the task", "agentName": "scout" }),
            &CancellationToken::new(),
        )
        .await;

        assert!(
            result.is_error,
            "a child that would start with zero tools is an ERROR tool result"
        );
        let ContentBlock::Text { text } = &result.content[0] else {
            panic!("expected a text block, got {:?}", result.content);
        };
        assert!(
            text.contains("zero tools"),
            "the refusal says WHY it refused, got: {text}"
        );
        assert!(
            text.contains("read"),
            "the refusal names the dropped verb, got: {text}"
        );
        assert!(
            text.contains("definition"),
            "the refusal names the rung that carried the list, got: {text}"
        );
        assert!(
            !text.contains("override") && !text.contains("parent"),
            "the refusal names the DEFINITION rung and not one of the others, \
             got: {text}"
        );
        // The label space is the three `OverrideSource` rungs, and the refusal
        // must pick the one that SPOKE — `definition` here, asserted above by
        // the word the message prints.
        assert!(
            cost.is_none(),
            "nothing was dispatched, so nothing was spent"
        );
        assert_eq!(
            mock.outcomes.lock().unwrap().len(),
            1,
            "the dispatcher was NOT invoked — the queued pair is still there, \
             so the refusal happens BEFORE `dispatch`"
        );
    }
}
