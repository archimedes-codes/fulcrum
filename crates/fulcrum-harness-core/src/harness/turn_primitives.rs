//! Platform-neutral turn-engine building blocks shared by both
//! [`crate::harness::agent_loop::CoreAgentLoop`] (in-process mobile / embedded)
//! and the desktop [`crate::harness::r#loop::AgentLoop`].

use std::collections::HashMap;
use std::sync::{Arc, Mutex as StdMutex};

use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::core_tool::effective_tool_name;
use crate::core_types::{ImageRef, ToolEventSink, ToolResult};
use crate::events::{CompactionReason, EventSink, RpcEvent};
use crate::harness::ask::normalize_ask_params;
use crate::harness::provider::{FinishReason, ToolCall, ToolSpec, Usage};
use crate::harness::store::Store;
use crate::normalize::{compute_display_rows, normalize, ThoughtState, TurnState};

/// A prompt queued for the agent loop: user text plus optional image
/// attachments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptTurn {
    pub text: String,
    pub images: Vec<ImageRef>,
}

/// Backward-compatible alias for [`PromptTurn`].
pub type Prompt = PromptTurn;

/// Ceiling on consecutive identical refused tool batches before the turn caps
/// (`RpcEvent::turn_capped`).
pub const MAX_IDENTICAL_REFUSAL_RUNS: u32 = 3;

/// A compaction the loop must run before its next model call.
#[derive(Debug, Clone, Copy)]
pub struct CompactionTrigger {
    pub reason: CompactionReason,
    pub will_retry: bool,
}

/// Three-way outcome of a compaction pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompactionRan {
    Compacted,
    Skipped,
    Failed,
}

/// Turn-scoped one-shot compaction trigger (cleared on `enter_turn`).
#[derive(Default)]
pub struct TurnControl {
    force_compact: Option<CompactionTrigger>,
}

impl TurnControl {
    pub fn enter_turn(&mut self) {
        self.force_compact = None;
    }

    pub fn arm(&mut self, reason: CompactionReason, will_retry: bool) {
        self.force_compact = Some(CompactionTrigger { reason, will_retry });
    }

    pub fn take(&mut self) -> Option<CompactionTrigger> {
        self.force_compact.take()
    }
}

/// Control-flow signal returned by turn-step helpers.
pub enum TurnFlow {
    Continue,
    Return,
}

/// Per-turn mutable state shared across model-call iterations.
pub struct TurnLoopState {
    pub turn_tool_results: Vec<Value>,
    pub message_started: bool,
    pub overflow_recovered: bool,
    pub identical_refusal_runs: u32,
}

/// Per-model-call stream accumulator.
#[derive(Default)]
pub struct TurnAccumulator {
    pub text: String,
    pub thinking: String,
    pub tool_calls: Vec<ToolCall>,
    pub usage: Option<Usage>,
    pub finish: Option<FinishReason>,
    pub tool_call_deltas: usize,
}

impl TurnAccumulator {
    pub fn usage_value(&self) -> Value {
        match self.usage {
            Some(u) => json!({
                "inputTokens": u.input_tokens,
                "outputTokens": u.output_tokens,
            }),
            None => json!({ "inputTokens": 0, "outputTokens": 0 }),
        }
    }

    /// Build the pi-shaped assistant message value (`text` / `thinking` /
    /// `toolCall` blocks) for `message_end` and `agent_end`.
    pub fn assistant_message_value(&self) -> Value {
        let mut content: Vec<Value> = Vec::new();
        if !self.text.is_empty() {
            content.push(json!({ "type": "text", "text": self.text }));
        }
        if !self.thinking.is_empty() {
            content.push(json!({ "type": "thinking", "thinking": self.thinking }));
        }
        for tc in &self.tool_calls {
            content.push(json!({
                "type": "toolCall",
                "id": tc.id,
                "name": tc.name,
                "arguments": tc.arguments,
            }));
        }
        json!({ "role": "assistant", "content": content })
    }
}

/// Borrowed view of the `RpcEvent -> normalize -> EventSink -> persist_display -> events`
/// pipeline, shared by loop emissions and live `ToolEventSink` updates.
pub struct EmitPipeline<'a> {
    pub session_id: &'a str,
    pub sink: &'a Arc<dyn EventSink>,
    pub store: &'a Arc<dyn Store>,
    pub turn_state: &'a StdMutex<TurnState>,
    pub text_acc: &'a StdMutex<HashMap<String, String>>,
    pub tool_state: &'a StdMutex<HashMap<String, Value>>,
    pub thought_state: &'a StdMutex<ThoughtState>,
    pub events: &'a mpsc::UnboundedSender<RpcEvent>,
}

impl EmitPipeline<'_> {
    pub fn run(&self, ev: RpcEvent) {
        let updates = normalize(
            &ev,
            &mut self.turn_state.lock().unwrap_or_else(|p| p.into_inner()),
        );
        for u in &updates {
            self.sink.emit(
                "session-update",
                json!({ "sessionId": self.session_id, "update": u }),
            );
            let rows = compute_display_rows(u, self.text_acc, self.tool_state, self.thought_state);
            let _ = self.store.persist_display(self.session_id, &rows);
        }
        let _ = self.events.send(ev);
    }
}

struct LoopEventSinkInner {
    session_id: String,
    sink: Arc<dyn EventSink>,
    store: Arc<dyn Store>,
    events: mpsc::UnboundedSender<RpcEvent>,
    turn_state: StdMutex<TurnState>,
    text_acc: StdMutex<HashMap<String, String>>,
    tool_state: StdMutex<HashMap<String, Value>>,
    thought_state: StdMutex<ThoughtState>,
}

impl LoopEventSinkInner {
    fn pipeline(&self) -> EmitPipeline<'_> {
        EmitPipeline {
            session_id: &self.session_id,
            sink: &self.sink,
            store: &self.store,
            turn_state: &self.turn_state,
            text_acc: &self.text_acc,
            tool_state: &self.tool_state,
            thought_state: &self.thought_state,
            events: &self.events,
        }
    }
}

/// [`ToolEventSink`] that routes `tool_execution_update` frames through the
/// same [`EmitPipeline`] as the owning loop.
pub struct LoopEventSink {
    inner: Arc<LoopEventSinkInner>,
}

impl LoopEventSink {
    pub fn new(
        session_id: String,
        sink: Arc<dyn EventSink>,
        store: Arc<dyn Store>,
        events: mpsc::UnboundedSender<RpcEvent>,
    ) -> Self {
        Self {
            inner: Arc::new(LoopEventSinkInner {
                session_id,
                sink,
                store,
                events,
                turn_state: StdMutex::new(TurnState::default()),
                text_acc: StdMutex::new(HashMap::new()),
                tool_state: StdMutex::new(HashMap::new()),
                thought_state: StdMutex::new(ThoughtState::default()),
            }),
        }
    }
}

impl ToolEventSink for LoopEventSink {
    fn emit_tool_execution_update(
        &self,
        tool_call_id: String,
        tool_name: String,
        args: Value,
        partial_result: Value,
    ) {
        self.inner.pipeline().run(RpcEvent::tool_execution_update {
            tool_call_id,
            tool_name,
            args,
            partial_result,
        });
    }
}

/// Normalize a `ToolCall` for display frames (only `ask` needs option/id
/// normalization; all other calls pass through unchanged).
pub fn normalized_for_display(tc: &ToolCall) -> ToolCall {
    if tc.name != "ask" {
        return tc.clone();
    }
    ToolCall {
        id: tc.id.clone(),
        name: tc.name.clone(),
        arguments: normalize_ask_params(&tc.arguments),
        defect: None,
    }
}

/// Diagnostic sentence when a stream carried tool-call deltas yet settled with
/// zero assembled tool calls dispatched.
pub fn settled_with_nothing_dispatched(
    finish: Option<FinishReason>,
    text_chars: usize,
    tool_call_deltas: usize,
) -> Option<String> {
    if tool_call_deltas == 0 {
        return None;
    }
    let reason = match finish {
        Some(FinishReason::Stop) => "stop",
        Some(FinishReason::ToolCalls) => "tool_calls",
        Some(FinishReason::Length) => "length",
        Some(FinishReason::Error) => "error",
        None => "none",
    };
    Some(format!(
        "settled with no tool call dispatched: finish_reason `{reason}` with {text_chars} \
         chars of streamed text and {tool_call_deltas} streamed tool-call delta(s) — a call \
         was streamed and never dispatched, so the turn settled as a success with nothing \
         run (where the call went is the provider parser's account)"
    ))
}

/// Order-independent signature of a wholesale-refused tool batch, or `None` if
/// any call in the batch was accepted (or lengths disagree).
pub fn batch_signature(tool_calls: &[ToolCall], refused: &[bool]) -> Option<String> {
    if tool_calls.len() != refused.len() {
        return None;
    }
    if refused.iter().any(|was_refused| !*was_refused) {
        return None;
    }
    let mut parts: Vec<String> = tool_calls
        .iter()
        .map(|tc| format!("{}\u{0}{}", tc.name, tc.arguments))
        .collect();
    parts.sort();
    Some(parts.join("\n"))
}

/// The required key a property schema declares itself an alias of (`"Alias for <key>"`).
pub fn declared_alias_of(schema: &Value) -> Option<&str> {
    let description = schema.get("description").and_then(Value::as_str)?;
    let named = description.strip_prefix("Alias for ")?;
    let named = named.trim().trim_matches('`').trim_end_matches('.').trim();
    if named.is_empty() {
        return None;
    }
    Some(named)
}

fn required_key_satisfied(
    spec: &ToolSpec,
    keys: Option<&serde_json::Map<String, Value>>,
    key: &str,
) -> bool {
    let Some(args) = keys else {
        return false;
    };
    if args.contains_key(key) {
        return true;
    }
    let Some(properties) = spec.parameters.get("properties").and_then(Value::as_object) else {
        return false;
    };
    properties.iter().any(|(alias, schema)| {
        declared_alias_of(schema) == Some(key) && args.contains_key(alias.as_str())
    })
}

/// Whether the advertised schema for `tc` names a `required` parameter that
/// `tc.arguments` neither carries directly nor satisfies via an advertised alias.
pub fn missing_required_param(specs: &[ToolSpec], tc: &ToolCall) -> bool {
    let Some(spec) = specs
        .iter()
        .find(|s| s.name == effective_tool_name(&tc.name))
    else {
        return false;
    };
    let Some(required) = spec.parameters.get("required").and_then(Value::as_array) else {
        return false;
    };
    let keys = tc.arguments.as_object();
    required
        .iter()
        .filter_map(Value::as_str)
        .any(|key| !required_key_satisfied(spec, keys, key))
}

/// Whether a tool call counts toward the identical-refusal circuit breaker.
pub fn refused_before_the_model_could_act(
    tc: &ToolCall,
    param_error: Option<&String>,
    result: &ToolResult,
    specs: &[ToolSpec],
    turn_cancelled: bool,
    denied: bool,
    ran: bool,
) -> bool {
    if param_error.is_some() {
        return true;
    }
    !turn_cancelled && !denied && !ran && result.is_error && missing_required_param(specs, tc)
}
