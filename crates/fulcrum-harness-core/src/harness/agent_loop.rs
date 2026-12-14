//! Platform-neutral in-process [`CoreAgentLoop`] + [`AgentLoopBuilder`].
//!
//! Designed for **Archimedes Mobile** (Android/iOS Chat and Mail) and any
//! embedded host that runs the agent turn engine directly in-process without
//! `--worker` subprocesses, filesystem coding tools, MCP servers, or QuickJS.
//!
//! Shares all turn-engine building blocks with the desktop harness via
//! [`crate::harness::turn_primitives`] (streaming, retry, compaction, display
//! normalization, cancellation, cost/context tracking, and the
//! identical-refusal circuit breaker).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};

use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use crate::config_types::ProviderConfig;
use crate::core_tool::{
    abandoned_tool_result, cancelled_tool_result, is_tool_enabled, unknown_param_error,
    unknown_param_result, AllowAllGate, CoreToolEntry, CoreToolRegistry, GateVerdict, ToolContext,
    ToolGate,
};
use crate::core_types::{ContentBlock, ImageRef, PendingInteractive, ToolEventSink, ToolResult};
use crate::events::{CompactionReason, EventSink, NoopEventSink, RpcEvent};
use crate::harness::ask::ask_tool;
use crate::harness::catalog::{Model, ModelCatalog};
use crate::harness::compact::{self, Compactor};
use crate::harness::model_key::ModelKey;
use crate::harness::provider::openai::content_is_the_sanitise_placeholder;
use crate::harness::provider::{
    build_provider_with_headers, headers_for_providers, ChatMessage, ChatRole, FinishReason,
    MessageContent, ModelOptions, ModelRequest, Provider, ProviderError, ProviderEvent, ToolCall,
    ToolSpec,
};
use crate::harness::retry::RetryPolicy;
use crate::harness::store::{role_str, NoopStore, Store};
use crate::harness::turn_primitives::{
    batch_signature, normalized_for_display, refused_before_the_model_could_act,
    settled_with_nothing_dispatched, CompactionRan, CompactionTrigger, EmitPipeline, LoopEventSink,
    PromptTurn, TurnAccumulator, TurnControl, TurnFlow, TurnLoopState, MAX_IDENTICAL_REFUSAL_RUNS,
};
use crate::normalize::{ThoughtState, TurnState};
use crate::todo::{manage_todo_list_tool, TodoStore};

/// Control commands applied at idle turn boundaries by [`CoreAgentLoop`].
#[derive(Debug, Clone)]
pub enum CoreControlCmd {
    /// Switch the active model (rebuilds `Compactor` and provider client if the
    /// model key changed).
    SetModel(Model),
    /// Update `reasoning_effort` (`None` = model default).
    SetThinkingLevel(Option<String>),
    /// Trigger manual context compaction when idle.
    Compact { instructions: Option<String> },
    /// Live-update enabled tools and/or leading system prompt (`None` = leave
    /// unchanged).
    UpdateConfig {
        enabled_tools: Option<Vec<String>>,
        system_prompt: Option<String>,
    },
}

/// Caller-facing handles returned alongside a built [`CoreAgentLoop`].
pub struct AgentLoopHandles {
    pub prompt_tx: mpsc::Sender<PromptTurn>,
    pub control_tx: mpsc::Sender<CoreControlCmd>,
    pub events_rx: mpsc::UnboundedReceiver<RpcEvent>,
    pub settle_rx: watch::Receiver<u64>,
    pub cancel: CancellationToken,
    pub turn_cancel: Arc<StdMutex<CancellationToken>>,
}

impl AgentLoopHandles {
    /// Enqueue a prompt turn.
    pub async fn send_prompt(
        &self,
        text: impl Into<String>,
        images: Vec<ImageRef>,
    ) -> Result<(), mpsc::error::SendError<PromptTurn>> {
        self.prompt_tx
            .send(PromptTurn {
                text: text.into(),
                images,
            })
            .await
    }

    /// Cancel the currently active turn while keeping the session loop alive.
    pub fn cancel_turn(&self) {
        self.turn_cancel
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .cancel();
    }

    /// Tear down the session loop.
    pub fn close(&self) {
        self.cancel_turn();
        self.cancel.cancel();
    }
}

/// Ergonomic builder for an in-process [`CoreAgentLoop`].
pub struct AgentLoopBuilder {
    session_id: String,
    model: Model,
    provider: Box<dyn Provider>,
    catalog: ModelCatalog,
    store: Arc<dyn Store>,
    sink: Arc<dyn EventSink>,
    retry: RetryPolicy,
    incarnation: String,
    providers: Vec<ProviderConfig>,
    system_prompt: Option<String>,
    transcript: Vec<ChatMessage>,
    thinking_level: Option<String>,
    enabled_tools: Option<Vec<String>>,
    registry: CoreToolRegistry,
    gate: Arc<dyn ToolGate>,
    ask_bridge: Option<PendingInteractive>,
    todo_store: Option<Arc<TodoStore>>,
    initial_cost: f64,
}

impl AgentLoopBuilder {
    pub fn new(
        session_id: impl Into<String>,
        model: Model,
        provider: Box<dyn Provider>,
        catalog: ModelCatalog,
    ) -> Self {
        Self {
            session_id: session_id.into(),
            model,
            provider,
            catalog,
            store: Arc::new(NoopStore),
            sink: Arc::new(NoopEventSink),
            retry: RetryPolicy::default(),
            incarnation: uuid::Uuid::new_v4().to_string(),
            providers: Vec::new(),
            system_prompt: None,
            transcript: Vec::new(),
            thinking_level: None,
            enabled_tools: None,
            registry: CoreToolRegistry::new(),
            gate: Arc::new(AllowAllGate),
            ask_bridge: None,
            todo_store: None,
            initial_cost: 0.0,
        }
    }

    pub fn store(mut self, store: Arc<dyn Store>) -> Self {
        self.store = store;
        self
    }

    pub fn sink(mut self, sink: Arc<dyn EventSink>) -> Self {
        self.sink = sink;
        self
    }

    pub fn retry(mut self, retry: RetryPolicy) -> Self {
        self.retry = retry;
        self
    }

    pub fn incarnation(mut self, incarnation: impl Into<String>) -> Self {
        self.incarnation = incarnation.into();
        self
    }

    /// Supply configured provider rows so `CoreControlCmd::SetModel` can
    /// resolve custom provider headers when switching models.
    pub fn providers(mut self, providers: Vec<ProviderConfig>) -> Self {
        self.providers = providers;
        self
    }

    pub fn system_prompt(mut self, prompt: impl Into<String>) -> Self {
        self.system_prompt = Some(prompt.into());
        self
    }

    pub fn transcript(mut self, messages: Vec<ChatMessage>) -> Self {
        self.transcript = messages;
        self
    }

    pub fn thinking_level(mut self, level: Option<String>) -> Self {
        self.thinking_level = level;
        self
    }

    pub fn enabled_tools(mut self, enabled: Option<Vec<String>>) -> Self {
        self.enabled_tools = enabled;
        self
    }

    pub fn tool(mut self, entry: CoreToolEntry) -> Self {
        self.registry.register(entry);
        self
    }

    pub fn tools(mut self, entries: impl IntoIterator<Item = CoreToolEntry>) -> Self {
        self.registry.extend(entries);
        self
    }

    pub fn registry(mut self, registry: CoreToolRegistry) -> Self {
        self.registry = registry;
        self
    }

    pub fn gate(mut self, gate: Arc<dyn ToolGate>) -> Self {
        self.gate = gate;
        self
    }

    /// Register the interactive `ask` tool wired to `pending_bridge`.
    pub fn with_ask(mut self, pending_bridge: PendingInteractive) -> Self {
        self.ask_bridge = Some(pending_bridge);
        self
    }

    /// Register the `manage_todo_list` tool wired to `todo_store`.
    pub fn with_todo(mut self, todo_store: Arc<TodoStore>) -> Self {
        self.todo_store = Some(todo_store);
        self
    }

    pub fn seed_cost(mut self, total: f64) -> Self {
        self.initial_cost = total;
        self
    }

    pub fn build(mut self) -> (CoreAgentLoop, AgentLoopHandles) {
        let (events_tx, events_rx) = mpsc::unbounded_channel();
        let (prompt_tx, prompt_queue) = mpsc::channel(8);
        let (control_tx, control_queue) = mpsc::channel(8);
        let (settle_tx, settle_rx) = watch::channel(0u64);
        let cancel = CancellationToken::new();
        let turn_cancel = Arc::new(StdMutex::new(CancellationToken::new()));

        if let Some(pending) = self.ask_bridge.take() {
            self.registry.register(ask_tool(
                pending,
                Arc::clone(&self.sink),
                self.session_id.clone(),
            ));
        }
        if let Some(todo_store) = self.todo_store.take() {
            self.registry.register(manage_todo_list_tool(
                todo_store,
                self.session_id.clone(),
                Arc::clone(&self.sink),
                cancel.clone(),
            ));
        }

        let tool_event_sink: Arc<dyn ToolEventSink> = Arc::new(LoopEventSink::new(
            self.session_id.clone(),
            Arc::clone(&self.sink),
            Arc::clone(&self.store),
            events_tx.clone(),
        ));

        let compactor = Compactor::new(self.catalog.compaction, self.model.context_window);
        let mut loop_ = CoreAgentLoop {
            session_id: self.session_id,
            model: self.model,
            provider: self.provider,
            catalog: self.catalog,
            providers: self.providers,
            store: self.store,
            sink: self.sink,
            events: events_tx,
            cancel: cancel.clone(),
            turn_cancel: Arc::clone(&turn_cancel),
            settle_tx,
            settle_count: AtomicU64::new(0),
            prompt_queue,
            control_queue,
            retry: self.retry,
            registry: self.registry,
            gate: self.gate,
            enabled_tools: self.enabled_tools,
            tool_event_sink,
            thinking_level: self.thinking_level,
            turn_state: StdMutex::new(TurnState::stamped(self.incarnation)),
            text_acc: StdMutex::new(HashMap::new()),
            tool_state: StdMutex::new(HashMap::new()),
            thought_state: StdMutex::new(ThoughtState::default()),
            messages: Vec::new(),
            compactor,
            turn_control: TurnControl::default(),
            last_context_tokens: 0,
            cost_acc: self.initial_cost,
        };

        if !self.transcript.is_empty() {
            loop_.load_transcript(self.transcript);
        } else if let Some(prompt) = self.system_prompt {
            loop_.prepend_system(prompt);
        }

        let handles = AgentLoopHandles {
            prompt_tx,
            control_tx,
            events_rx,
            settle_rx,
            cancel,
            turn_cancel,
        };
        (loop_, handles)
    }
}

/// Platform-neutral in-process agent loop (zero subprocess, coding, MCP, or
/// QuickJS dependencies).
pub struct CoreAgentLoop {
    pub session_id: String,
    pub model: Model,
    pub provider: Box<dyn Provider>,
    pub catalog: ModelCatalog,
    providers: Vec<ProviderConfig>,
    pub store: Arc<dyn Store>,
    pub sink: Arc<dyn EventSink>,
    pub events: mpsc::UnboundedSender<RpcEvent>,
    pub cancel: CancellationToken,
    pub turn_cancel: Arc<StdMutex<CancellationToken>>,
    pub settle_tx: watch::Sender<u64>,
    settle_count: AtomicU64,
    prompt_queue: mpsc::Receiver<PromptTurn>,
    control_queue: mpsc::Receiver<CoreControlCmd>,
    retry: RetryPolicy,
    registry: CoreToolRegistry,
    gate: Arc<dyn ToolGate>,
    enabled_tools: Option<Vec<String>>,
    tool_event_sink: Arc<dyn ToolEventSink>,
    thinking_level: Option<String>,
    turn_state: StdMutex<TurnState>,
    text_acc: StdMutex<HashMap<String, String>>,
    tool_state: StdMutex<HashMap<String, Value>>,
    thought_state: StdMutex<ThoughtState>,
    messages: Vec<ChatMessage>,
    compactor: Compactor,
    turn_control: TurnControl,
    last_context_tokens: u64,
    cost_acc: f64,
}

impl CoreAgentLoop {
    pub fn builder(
        session_id: impl Into<String>,
        model: Model,
        provider: Box<dyn Provider>,
        catalog: ModelCatalog,
    ) -> AgentLoopBuilder {
        AgentLoopBuilder::new(session_id, model, provider, catalog)
    }

    pub fn seed_cost(&mut self, total: f64) {
        self.cost_acc = total;
    }

    pub fn cost_usd(&self) -> f64 {
        self.cost_acc
    }

    pub fn messages(&self) -> &[ChatMessage] {
        &self.messages
    }

    pub fn enabled_tools(&self) -> Option<&[String]> {
        self.enabled_tools.as_deref()
    }

    pub fn set_enabled_tools(&mut self, tools: Option<Vec<String>>) {
        self.enabled_tools = tools;
    }

    pub fn set_registry(&mut self, registry: CoreToolRegistry) {
        self.registry = registry;
    }

    pub fn set_gate(&mut self, gate: Arc<dyn ToolGate>) {
        self.gate = gate;
    }

    pub fn set_thinking_level(&mut self, level: Option<String>) {
        self.thinking_level = level;
    }

    pub fn set_model(&mut self, model: Model) {
        let switched = ModelKey::from(&self.model) != ModelKey::from(&model);
        if switched {
            let headers = headers_for_providers(&self.providers, &model);
            self.provider = build_provider_with_headers(&model, headers.as_ref());
        }
        self.compactor = Compactor::new(self.catalog.compaction, model.context_window);
        self.model = model;
        self.compactor.reestimate(&self.messages);
        self.last_context_tokens = self.compactor.context_tokens();
        self.emit_context_usage();
    }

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

    pub fn replace_system_prompt(&mut self, text: String) {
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
            _ => return,
        }
        self.compactor.reestimate(&self.messages);
        self.last_context_tokens = self.compactor.context_tokens();
        self.emit_context_usage();
        if let Some(m) = self.messages.first() {
            let content_json = serde_json::to_string(m).unwrap_or_default();
            let _ = self
                .store
                .insert_message(&self.session_id, 0, "system", &content_json);
        }
    }

    pub fn load_transcript(&mut self, messages: Vec<ChatMessage>) {
        self.messages = messages;
        self.compactor.reestimate(&self.messages);
        self.last_context_tokens = self.compactor.context_tokens();
        self.emit_context_usage();
    }

    pub fn advertised_specs(&self) -> Vec<ToolSpec> {
        self.registry
            .specs()
            .into_iter()
            .filter(|spec| is_tool_enabled(self.enabled_tools.as_deref(), &spec.name))
            .collect()
    }

    pub fn cancel_turn(&self) {
        self.turn_cancel_token().cancel();
    }

    pub fn close(&self) {
        self.cancel.cancel();
    }

    fn turn_cancel_token(&self) -> CancellationToken {
        self.turn_cancel
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// Drive the loop until closed or both queues disconnect.
    pub async fn run(mut self) {
        loop {
            if self.cancel.is_cancelled() {
                break;
            }
            // Drain queued control commands deterministically before accepting
            // a prompt turn.
            while let Ok(cmd) = self.control_queue.try_recv() {
                self.apply_control(cmd).await;
            }
            if self.cancel.is_cancelled() {
                break;
            }
            let turn_cancel = self.turn_cancel_token();
            tokio::select! {
                _ = self.cancel.cancelled() => break,
                _ = turn_cancel.cancelled() => {
                    let mut drained = 0usize;
                    while self.prompt_queue.try_recv().is_ok() {
                        drained += 1;
                    }
                    *self.turn_cancel.lock().unwrap_or_else(|p| p.into_inner()) =
                        CancellationToken::new();
                    if drained > 0 {
                        self.emit(RpcEvent::agent_settled);
                    }
                }
                cmd = self.control_queue.recv() => match cmd {
                    Some(cmd) => self.apply_control(cmd).await,
                    None => break,
                },
                prompt = self.prompt_queue.recv() => match prompt {
                    Some(prompt) => self.handle_prompt(&prompt).await,
                    None => break,
                },
            }
        }
    }

    async fn apply_control(&mut self, cmd: CoreControlCmd) {
        match cmd {
            CoreControlCmd::SetModel(m) => self.set_model(m),
            CoreControlCmd::SetThinkingLevel(l) => self.set_thinking_level(l),
            CoreControlCmd::Compact { instructions } => {
                let turn = {
                    let fresh = CancellationToken::new();
                    *self.turn_cancel.lock().unwrap_or_else(|p| p.into_inner()) = fresh.clone();
                    fresh
                };
                self.run_compaction(CompactionReason::Manual, false, instructions, &turn)
                    .await;
            }
            CoreControlCmd::UpdateConfig {
                enabled_tools,
                system_prompt,
            } => {
                if enabled_tools.is_some() {
                    self.set_enabled_tools(enabled_tools);
                }
                if let Some(prompt) = system_prompt {
                    self.replace_system_prompt(prompt);
                }
            }
        }
    }

    pub async fn handle_prompt(&mut self, prompt: &PromptTurn) {
        if self.turn_cancel_token().is_cancelled() {
            while self.prompt_queue.try_recv().is_ok() {}
            *self.turn_cancel.lock().unwrap_or_else(|p| p.into_inner()) = CancellationToken::new();
            self.emit(RpcEvent::agent_settled);
            return;
        }
        let turn = {
            let fresh = CancellationToken::new();
            *self.turn_cancel.lock().unwrap_or_else(|p| p.into_inner()) = fresh.clone();
            fresh
        };
        self.handle_turn(&turn, &prompt.text, &prompt.images).await;
    }

    async fn handle_turn(&mut self, turn: &CancellationToken, text: &str, images: &[ImageRef]) {
        self.begin_turn(text, images);

        let mut state = TurnLoopState {
            turn_tool_results: Vec::new(),
            message_started: false,
            overflow_recovered: false,
            identical_refusal_runs: 0,
        };
        let mut previous_signature: Option<String> = None;

        loop {
            if turn.is_cancelled() {
                self.settle_cancelled(std::mem::take(&mut state.turn_tool_results), &[]);
                return;
            }

            if state.identical_refusal_runs >= MAX_IDENTICAL_REFUSAL_RUNS {
                self.emit(RpcEvent::turn_capped);
                let results = std::mem::take(&mut state.turn_tool_results);
                self.settle_error(results, &[]);
                return;
            }

            if let TurnFlow::Return = self
                .compact_if_due(turn, &mut state.turn_tool_results)
                .await
            {
                return;
            }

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
                Err(_) => {
                    self.emit(RpcEvent::turn_failed);
                    self.settle_error(std::mem::take(&mut state.turn_tool_results), &[]);
                    return;
                }
            };

            let mut acc = TurnAccumulator::default();
            if !state.message_started {
                self.emit(RpcEvent::message_start {
                    message: json!({ "role": "assistant" }),
                });
                state.message_started = true;
            }

            let mid_stream_error = self.consume_stream(&mut stream, turn, &mut acc).await;
            if turn.is_cancelled() {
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
                    TurnFlow::Continue => continue,
                    TurnFlow::Return => return,
                }
            }

            if acc.finish == Some(FinishReason::Length) {
                match self
                    .handle_truncated_turn(std::mem::take(&mut state.turn_tool_results), &acc)
                    .await
                {
                    TurnFlow::Continue => continue,
                    TurnFlow::Return => return,
                }
            }

            if acc.text.is_empty() && acc.tool_calls.is_empty() {
                match self
                    .retry_abandoned_attempt(
                        "the model returned an empty reply with no tool call",
                        turn,
                        &mut state,
                        &acc,
                    )
                    .await
                {
                    TurnFlow::Continue => continue,
                    TurnFlow::Return => return,
                }
            }

            if let Some(attempt) = self.retry.note_success() {
                self.emit(RpcEvent::auto_retry_end {
                    success: true,
                    attempt,
                    final_error: None,
                });
            }

            let message_value = acc.assistant_message_value();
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
                if let Some(msg) = settled_with_nothing_dispatched(
                    acc.finish,
                    acc.text.chars().count(),
                    acc.tool_call_deltas,
                ) {
                    crate::diagnostics::record(&msg);
                }
                self.emit(RpcEvent::agent_end {
                    messages: vec![acc.assistant_message_value()],
                    will_retry: false,
                });
                self.emit(RpcEvent::turn_end {
                    message: Value::Null,
                    tool_results: state.turn_tool_results,
                });
                self.emit(RpcEvent::agent_settled);
                return;
            }

            let (batch_results, refused) = self.run_tool_batch(&tool_calls, turn).await;
            let signature = batch_signature(&tool_calls, &refused);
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

    fn begin_turn(&mut self, text: &str, images: &[ImageRef]) {
        self.turn_control.enter_turn();
        let content = if images.is_empty() {
            MessageContent::Text(text.to_string())
        } else {
            let mut blocks: Vec<ContentBlock> = Vec::new();
            if !text.is_empty() {
                blocks.push(ContentBlock::Text {
                    text: text.to_string(),
                });
            }
            for image in images {
                blocks.push(ContentBlock::Image {
                    image: image.clone(),
                });
            }
            MessageContent::Blocks(blocks)
        };
        self.messages.push(ChatMessage {
            role: ChatRole::User,
            content,
            tool_call_id: None,
            tool_calls: None,
        });
        self.persist_transcript_message();
        self.emit(RpcEvent::turn_start);
        self.note_context();
    }

    async fn compact_if_due(
        &mut self,
        turn: &CancellationToken,
        turn_tool_results: &mut Vec<Value>,
    ) -> TurnFlow {
        let trigger = self.turn_control.take();
        let due = trigger.is_some() || self.compactor.should_compact();
        if due {
            let t = trigger.unwrap_or(CompactionTrigger {
                reason: CompactionReason::Threshold,
                will_retry: false,
            });
            let ran = self
                .run_compaction(t.reason, t.will_retry, None, turn)
                .await;
            if t.reason == CompactionReason::Overflow && ran == CompactionRan::Skipped {
                self.emit(RpcEvent::turn_failed);
                self.settle_error(std::mem::take(turn_tool_results), &[]);
                return TurnFlow::Return;
            }
        }
        TurnFlow::Continue
    }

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
        let mut result: Option<Value> = None;
        let overflow = reason == CompactionReason::Overflow;
        let mut ran = CompactionRan::Skipped;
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
                result = Some(json!({ "summary": summary }));
                self.last_context_tokens = context_tokens;
                self.emit_context_usage();
                self.emit_cost_update(cost);
            }
            compact::CompactionOutcome::Failed { error } => {
                ran = CompactionRan::Failed;
                aborted = true;
                error_message = Some(if overflow {
                    format!(
                        "Context overflow: the summary call failed ({error}) — the transcript was left unchanged."
                    )
                } else {
                    error
                });
            }
        }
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

    async fn consume_stream(
        &mut self,
        stream: &mut (impl futures_util::Stream<Item = ProviderEvent> + Unpin),
        turn: &CancellationToken,
        acc: &mut TurnAccumulator,
    ) -> Option<ProviderError> {
        let mut mid_stream_error = None;
        loop {
            tokio::select! {
                item = stream.next() => {
                    let Some(ev) = item else { break };
                    match ev {
                        ProviderEvent::TextDelta(d) => {
                            if !content_is_the_sanitise_placeholder(&d) {
                                acc.text.push_str(&d);
                                self.emit(RpcEvent::message_update {
                                    usage: acc.usage_value(),
                                    assistant_message_event: json!({
                                        "type": "text_delta",
                                        "contentIndex": 0,
                                        "delta": d,
                                    }),
                                });
                            }
                        }
                        ProviderEvent::ThinkingDelta(d) => {
                            acc.thinking.push_str(&d);
                            self.emit(RpcEvent::message_update {
                                usage: acc.usage_value(),
                                assistant_message_event: json!({
                                    "type": "thinking_delta",
                                    "contentIndex": 0,
                                    "delta": d,
                                }),
                            });
                        }
                        ProviderEvent::ToolCallDelta(d) => {
                            acc.tool_call_deltas += 1;
                            self.emit(RpcEvent::message_update {
                                usage: acc.usage_value(),
                                assistant_message_event: json!({
                                    "type": "toolcall_delta",
                                    "id": d.id,
                                    "delta": d.arguments.unwrap_or_default(),
                                }),
                            });
                        }
                        ProviderEvent::ToolCall(tc) => {
                            let display_tc = normalized_for_display(&tc);
                            acc.tool_calls.push(tc.clone());
                            self.emit(RpcEvent::message_update {
                                usage: acc.usage_value(),
                                assistant_message_event: json!({
                                    "type": "toolcall_end",
                                    "toolCall": {
                                        "id": &display_tc.id,
                                        "name": &display_tc.name,
                                        "arguments": &display_tc.arguments,
                                    },
                                }),
                            });
                            self.emit(RpcEvent::tool_execution_start {
                                tool_call_id: tc.id.clone(),
                                tool_name: tc.name.clone(),
                                args: display_tc.arguments.clone(),
                            });
                        }
                        ProviderEvent::Usage(u, cost) => {
                            acc.usage = Some(u);
                            self.compactor.record_usage(&u, &self.messages);
                            self.last_context_tokens = self.compactor.context_tokens();
                            self.emit_context_usage();
                            self.emit(RpcEvent::message_update {
                                usage: acc.usage_value(),
                                assistant_message_event: Value::Object(Default::default()),
                            });
                            self.emit_cost_update(cost);
                        }
                        ProviderEvent::Done(f) => acc.finish = Some(f),
                        ProviderEvent::Error(e) => mid_stream_error = Some(e),
                    }
                }
                _ = turn.cancelled() => return None,
            }
        }
        if mid_stream_error.is_none() && acc.finish == Some(FinishReason::Error) {
            mid_stream_error = Some(ProviderError::Retryable(
                "the model stream ended without a finish_reason".to_string(),
            ));
        }
        mid_stream_error
    }

    async fn handle_mid_stream_error(
        &mut self,
        err: ProviderError,
        turn: &CancellationToken,
        state: &mut TurnLoopState,
        acc: &TurnAccumulator,
    ) -> TurnFlow {
        if let ProviderError::Retryable(_) = &err {
            return self
                .retry_abandoned_attempt(&err.to_string(), turn, state, acc)
                .await;
        }
        if let ProviderError::ContextOverflow(_) = &err {
            if !state.overflow_recovered {
                state.overflow_recovered = true;
                self.close_announced_tool_calls(&acc.tool_calls);
                if !acc.text.is_empty() || !acc.thinking.is_empty() || !acc.tool_calls.is_empty() {
                    self.emit(RpcEvent::message_retracted);
                }
                self.compactor.turn_abandoned(&self.messages);
                self.turn_control.arm(CompactionReason::Overflow, true);
                return TurnFlow::Continue;
            }
        }
        self.emit(RpcEvent::turn_failed);
        self.settle_error(
            std::mem::take(&mut state.turn_tool_results),
            &acc.tool_calls,
        );
        TurnFlow::Return
    }

    async fn handle_truncated_turn(
        &mut self,
        tool_results: Vec<Value>,
        acc: &TurnAccumulator,
    ) -> TurnFlow {
        if !acc.text.is_empty() {
            let message_value = acc.assistant_message_value();
            self.emit(RpcEvent::message_end {
                message: message_value,
            });
            self.messages.push(ChatMessage {
                role: ChatRole::Assistant,
                content: MessageContent::Text(acc.text.clone()),
                tool_call_id: None,
                tool_calls: None,
            });
            self.persist_transcript_message();
        }
        if let Some(attempt) = self.retry.retire_pending_report() {
            self.emit(RpcEvent::auto_retry_end {
                success: false,
                attempt,
                final_error: Some(
                    "the retried turn was truncated by the provider's output cap \
                     (finish_reason `length`) — terminal, not retried"
                        .to_string(),
                ),
            });
        }
        self.emit(RpcEvent::turn_truncated);
        self.settle_error(tool_results, &acc.tool_calls);
        self.note_context();
        TurnFlow::Return
    }

    async fn retry_abandoned_attempt(
        &mut self,
        error_message: &str,
        turn: &CancellationToken,
        state: &mut TurnLoopState,
        acc: &TurnAccumulator,
    ) -> TurnFlow {
        if let Some(delay) = self.retry.next_retry_delay() {
            self.emit(RpcEvent::auto_retry_start {
                attempt: self.retry.attempt(),
                max_attempts: self.retry.max_attempts(),
                delay_ms: delay.as_millis() as u64,
                error_message: error_message.to_string(),
            });
            tokio::select! {
                _ = turn.cancelled() => {
                    self.settle_cancelled(
                        std::mem::take(&mut state.turn_tool_results),
                        &acc.tool_calls,
                    );
                    return TurnFlow::Return;
                }
                _ = tokio::time::sleep(delay) => {}
            }
            self.close_announced_tool_calls(&acc.tool_calls);
            if !acc.text.is_empty() || !acc.thinking.is_empty() || !acc.tool_calls.is_empty() {
                self.emit(RpcEvent::message_retracted);
            }
            self.compactor.turn_abandoned(&self.messages);
            return TurnFlow::Continue;
        }
        self.emit(RpcEvent::auto_retry_end {
            success: false,
            attempt: self.retry.attempt(),
            final_error: Some(error_message.to_string()),
        });
        self.emit(RpcEvent::turn_failed);
        self.settle_error(
            std::mem::take(&mut state.turn_tool_results),
            &acc.tool_calls,
        );
        TurnFlow::Return
    }

    async fn run_tool_batch(
        &mut self,
        tool_calls: &[ToolCall],
        turn: &CancellationToken,
    ) -> (Vec<Value>, Vec<bool>) {
        let mut turn_tool_results = Vec::with_capacity(tool_calls.len());
        let mut refused = Vec::with_capacity(tool_calls.len());
        let specs = self.advertised_specs();
        let param_errors: Vec<Option<String>> = tool_calls
            .iter()
            .map(|tc| unknown_param_error(&specs, tc))
            .collect();

        for (idx, tc) in tool_calls.iter().enumerate() {
            let (result, denied) = if turn.is_cancelled() {
                (cancelled_tool_result(), false)
            } else if let Some(Some(err)) = param_errors.get(idx) {
                (unknown_param_result(err), false)
            } else if !is_tool_enabled(self.enabled_tools.as_deref(), &tc.name) {
                (
                    ToolResult::fail(format!("tool not enabled: {}", tc.name), None),
                    false,
                )
            } else {
                match self.gate.check(tc, turn).await {
                    GateVerdict::Deny(result) => (result, true),
                    GateVerdict::Allow => (self.dispatch_tool(tc, turn).await, false),
                }
            };
            let result_value = serde_json::to_value(&result).unwrap_or(Value::Null);
            refused.push(refused_before_the_model_could_act(
                tc,
                param_errors.get(idx).and_then(Option::as_ref),
                &result,
                &specs,
                turn.is_cancelled(),
                denied,
                false,
            ));
            turn_tool_results.push(result_value.clone());
            self.emit(RpcEvent::tool_execution_end {
                tool_call_id: tc.id.clone(),
                tool_name: tc.name.clone(),
                result: result_value,
                is_error: result.is_error,
            });
            self.messages.push(ChatMessage {
                role: ChatRole::Tool,
                content: MessageContent::Blocks(result.content.clone()),
                tool_call_id: Some(tc.id.clone()),
                tool_calls: None,
            });
            self.persist_transcript_message();
        }
        self.note_context();
        (turn_tool_results, refused)
    }

    async fn dispatch_tool(&self, tc: &ToolCall, turn: &CancellationToken) -> ToolResult {
        let Some(entry) = self.registry.lookup(&tc.name) else {
            return ToolResult::fail(format!("unknown tool: {}", tc.name), None);
        };
        let ctx = ToolContext::new(turn.clone(), Some(Arc::clone(&self.tool_event_sink)));
        let executor = Arc::clone(&entry.executor);
        tokio::select! {
            r = executor.execute(&ctx, tc.arguments.clone()) => r,
            _ = turn.cancelled() => cancelled_tool_result(),
        }
    }

    fn model_request(&self) -> ModelRequest {
        ModelRequest {
            model: self.model.id.clone(),
            messages: self.messages.clone(),
            tools: self.advertised_specs(),
            options: ModelOptions {
                temperature: None,
                max_tokens: None,
                reasoning_effort: self.thinking_level.clone(),
                stream: true,
            },
            session_id: Some(self.session_id.clone()),
        }
    }

    fn emit(&self, ev: RpcEvent) {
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
        .run(ev.clone());
        if matches!(ev, RpcEvent::agent_settled) {
            let n = self.settle_count.fetch_add(1, Ordering::SeqCst) + 1;
            let _ = self.settle_tx.send(n);
        }
    }

    fn emit_context_usage(&self) {
        self.sink.emit(
            "session-update",
            json!({
                "sessionId": self.session_id,
                "update": {
                    "sessionUpdate": "context_usage_update",
                    "usedTokens": self.last_context_tokens,
                    "windowTokens": self.model.context_window,
                },
            }),
        );
        let _ = self.store.record_context_usage(
            &self.session_id,
            self.last_context_tokens,
            u64::from(self.model.context_window),
        );
    }

    fn emit_cost_update(&mut self, cost: Option<f64>) {
        let Some(cost) = cost else { return };
        self.cost_acc += cost;
        let total = self.cost_acc + 0.0;
        self.sink.emit(
            "interactive-event",
            json!({
                "sessionId": self.session_id,
                "seq": 0,
                "event": "cost_update",
                "payload": { "costUsd": total, "source": "main" },
            }),
        );
    }

    fn note_context(&mut self) {
        let next = self.compactor.refresh(&self.messages);
        if next != self.last_context_tokens {
            self.last_context_tokens = next;
            self.emit_context_usage();
        }
    }

    fn persist_transcript_message(&self) {
        let len = self.messages.len();
        let Some(m) = self.messages.get(len.saturating_sub(1)) else {
            return;
        };
        let content_json = serde_json::to_string(m).unwrap_or_default();
        let _ = self.store.insert_message(
            &self.session_id,
            (len - 1) as u64,
            role_str(m.role),
            &content_json,
        );
    }

    fn persist_system_message(&self) {
        let Some(m) = self.messages.first() else {
            return;
        };
        if self.messages.len() != 1 || !matches!(m.role, ChatRole::System) {
            return;
        }
        let content_json = serde_json::to_string(m).unwrap_or_default();
        let _ = self
            .store
            .insert_message(&self.session_id, 0, role_str(m.role), &content_json);
    }

    fn close_announced_tool_calls(&self, tool_calls: &[ToolCall]) {
        for tc in tool_calls {
            let result = abandoned_tool_result();
            let result_value = serde_json::to_value(&result).unwrap_or(Value::Null);
            self.emit(RpcEvent::tool_execution_end {
                tool_call_id: tc.id.clone(),
                tool_name: tc.name.clone(),
                result: result_value,
                is_error: true,
            });
        }
    }

    fn settle_cancelled(&mut self, tool_results: Vec<Value>, announced: &[ToolCall]) {
        self.close_announced_tool_calls(announced);
        self.compactor.turn_abandoned(&self.messages);
        self.emit(RpcEvent::turn_end {
            message: Value::Null,
            tool_results,
        });
        self.emit(RpcEvent::agent_settled);
    }

    fn settle_error(&mut self, tool_results: Vec<Value>, announced: &[ToolCall]) {
        self.close_announced_tool_calls(announced);
        self.compactor.turn_abandoned(&self.messages);
        self.emit(RpcEvent::turn_end {
            message: Value::Null,
            tool_results,
        });
        self.emit(RpcEvent::agent_settled);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::core_tool::{CoreToolExecutor, ScriptAccess};
    use crate::harness::catalog::CompactionConfig;
    use crate::harness::provider::Usage;

    struct ScriptedCoreProvider {
        calls: Arc<AtomicUsize>,
        scripts: Vec<Vec<ProviderEvent>>,
        seen_tools: Arc<StdMutex<Vec<Vec<String>>>>,
    }

    #[async_trait::async_trait]
    impl Provider for ScriptedCoreProvider {
        async fn complete(
            &self,
            req: &ModelRequest,
        ) -> Result<futures_util::stream::BoxStream<'static, ProviderEvent>, ProviderError>
        {
            tokio::task::yield_now().await;
            self.seen_tools
                .lock()
                .unwrap()
                .push(req.tools.iter().map(|t| t.name.clone()).collect());
            let idx = self.calls.fetch_add(1, Ordering::SeqCst);
            let events = self
                .scripts
                .get(idx)
                .or_else(|| self.scripts.last())
                .cloned()
                .unwrap_or_default();
            Ok(futures_util::stream::iter(events).boxed())
        }
    }

    struct MailSearchTool {
        calls: Arc<AtomicUsize>,
    }

    impl CoreToolExecutor for MailSearchTool {
        fn execute(
            &self,
            ctx: &ToolContext,
            params: Value,
        ) -> Pin<Box<dyn Future<Output = ToolResult> + Send>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            ctx.emit_tool_execution_update(
                "mail-1",
                "search_mail",
                params.clone(),
                json!({ "progress": "scanning inbox" }),
            );
            let q = params
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Box::pin(async move {
                if q.is_empty() {
                    ToolResult::fail("search_mail: missing `query` parameter".into(), None)
                } else {
                    ToolResult::ok_text(format!("Found 2 messages matching '{q}'"), None)
                }
            })
        }
    }

    struct DenySendMailGate;

    impl ToolGate for DenySendMailGate {
        fn check(
            &self,
            call: &ToolCall,
            _turn: &CancellationToken,
        ) -> Pin<Box<dyn Future<Output = GateVerdict> + Send>> {
            let deny = call.name == "send_mail";
            Box::pin(async move {
                if deny {
                    GateVerdict::Deny(ToolResult::fail("user declined sending mail".into(), None))
                } else {
                    GateVerdict::Allow
                }
            })
        }
    }

    fn test_model() -> Model {
        Model {
            id: "test-model".into(),
            provider: "test".into(),
            base_url: "http://127.0.0.1:0".into(),
            api_key: "sk-test".into(),
            context_window: 128_000,
            cost_per_mtok_in: 0.0,
            cost_per_mtok_out: 0.0,
            supports_tools: true,
            supports_thinking: false,
            thinking_levels: vec![],
            api: Some("openai-completions".into()),
        }
    }

    fn test_catalog() -> ModelCatalog {
        ModelCatalog {
            models: vec![test_model()],
            default_model: Some("test/test-model".into()),
            compaction: CompactionConfig::default(),
        }
    }

    fn mail_search_entry(calls: Arc<AtomicUsize>) -> CoreToolEntry {
        CoreToolEntry::new(
            ToolSpec {
                name: "search_mail".into(),
                description: "Search user's mail inbox.".into(),
                parameters: json!({
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" }
                    },
                    "required": ["query"]
                }),
            },
            Arc::new(MailSearchTool { calls }),
            ScriptAccess::Allowed,
        )
    }

    #[tokio::test]
    async fn in_process_mobile_chat_and_mail_tool_round_trip() {
        let provider_calls = Arc::new(AtomicUsize::new(0));
        let mail_calls = Arc::new(AtomicUsize::new(0));
        let seen_tools = Arc::new(StdMutex::new(Vec::new()));

        let provider = ScriptedCoreProvider {
            calls: Arc::clone(&provider_calls),
            seen_tools: Arc::clone(&seen_tools),
            scripts: vec![
                vec![
                    ProviderEvent::ToolCall(ToolCall {
                        id: "tc-1".into(),
                        name: "search_mail".into(),
                        arguments: json!({ "query": "flight" }),
                        defect: None,
                    }),
                    ProviderEvent::Usage(
                        Usage {
                            input_tokens: 100,
                            output_tokens: 20,
                        },
                        Some(0.002),
                    ),
                    ProviderEvent::Done(FinishReason::ToolCalls),
                ],
                vec![
                    ProviderEvent::TextDelta("You have 2 flight emails.".into()),
                    ProviderEvent::Usage(
                        Usage {
                            input_tokens: 150,
                            output_tokens: 10,
                        },
                        Some(0.001),
                    ),
                    ProviderEvent::Done(FinishReason::Stop),
                ],
            ],
        };

        let (loop_, mut handles) =
            CoreAgentLoop::builder("mob-1", test_model(), Box::new(provider), test_catalog())
                .system_prompt("You are Archimedes Mobile.")
                .tool(mail_search_entry(Arc::clone(&mail_calls)))
                .with_todo(Arc::new(TodoStore::new()))
                .build();

        let task = tokio::spawn(loop_.run());
        handles
            .send_prompt("Find my flight emails", vec![])
            .await
            .unwrap();
        handles.settle_rx.changed().await.unwrap();
        assert_eq!(*handles.settle_rx.borrow(), 1);
        handles.close();
        task.await.unwrap();

        assert_eq!(provider_calls.load(Ordering::SeqCst), 2);
        assert_eq!(mail_calls.load(Ordering::SeqCst), 1);

        let mut saw_text = false;
        let mut saw_update = false;
        while let Ok(ev) = handles.events_rx.try_recv() {
            match ev {
                RpcEvent::message_update {
                    assistant_message_event,
                    ..
                } if assistant_message_event["delta"] == "You have 2 flight emails." => {
                    saw_text = true;
                }
                RpcEvent::tool_execution_update { tool_name, .. } if tool_name == "search_mail" => {
                    saw_update = true;
                }
                _ => {}
            }
        }
        assert!(saw_text, "expected final assistant text delta");
        assert!(saw_update, "expected live tool_execution_update");
        let tools_seen = seen_tools.lock().unwrap();
        assert!(tools_seen[0].contains(&"search_mail".to_string()));
        assert!(tools_seen[0].contains(&"manage_todo_list".to_string()));
    }

    #[tokio::test]
    async fn refusal_cap_stops_repeated_bad_calls_but_never_caps_user_gate_denial() {
        // 1) Repeated missing required param -> capped after 4 provider calls
        let provider_calls = Arc::new(AtomicUsize::new(0));
        let mail_calls = Arc::new(AtomicUsize::new(0));
        let provider = ScriptedCoreProvider {
            calls: Arc::clone(&provider_calls),
            seen_tools: Arc::new(StdMutex::new(Vec::new())),
            scripts: vec![vec![
                ProviderEvent::ToolCall(ToolCall {
                    id: "tc-bad".into(),
                    name: "search_mail".into(),
                    arguments: json!({}),
                    defect: None,
                }),
                ProviderEvent::Done(FinishReason::ToolCalls),
            ]],
        };
        let (loop_, mut handles) =
            CoreAgentLoop::builder("mob-cap", test_model(), Box::new(provider), test_catalog())
                .tool(mail_search_entry(mail_calls))
                .build();
        let task = tokio::spawn(loop_.run());
        handles.send_prompt("loop", vec![]).await.unwrap();
        handles.settle_rx.changed().await.unwrap();
        handles.close();
        task.await.unwrap();

        assert_eq!(
            provider_calls.load(Ordering::SeqCst),
            (MAX_IDENTICAL_REFUSAL_RUNS + 1) as usize
        );
        let mut saw_capped = false;
        while let Ok(ev) = handles.events_rx.try_recv() {
            if matches!(ev, RpcEvent::turn_capped) {
                saw_capped = true;
            }
        }
        assert!(
            saw_capped,
            "identical missing-param loop must emit turn_capped"
        );

        // 2) Repeated gate denials -> NOT capped
        let provider_calls = Arc::new(AtomicUsize::new(0));
        let send_mail_entry = CoreToolEntry::new(
            ToolSpec {
                name: "send_mail".into(),
                description: "Send email".into(),
                parameters: json!({
                    "type": "object",
                    "properties": { "to": { "type": "string" } },
                    "required": ["to"]
                }),
            },
            Arc::new(crate::core_tool::DetachedHostTool::new("send_mail")),
            ScriptAccess::Allowed,
        );
        let deny_call = vec![
            ProviderEvent::ToolCall(ToolCall {
                id: "tc-send".into(),
                name: "send_mail".into(),
                arguments: json!({}),
                defect: None,
            }),
            ProviderEvent::Done(FinishReason::ToolCalls),
        ];
        let provider = ScriptedCoreProvider {
            calls: Arc::clone(&provider_calls),
            seen_tools: Arc::new(StdMutex::new(Vec::new())),
            scripts: vec![
                deny_call.clone(),
                deny_call.clone(),
                deny_call.clone(),
                deny_call.clone(),
                deny_call,
                vec![
                    ProviderEvent::TextDelta("Okay, I will not send it.".into()),
                    ProviderEvent::Done(FinishReason::Stop),
                ],
            ],
        };
        let (loop_, mut handles) =
            CoreAgentLoop::builder("mob-gate", test_model(), Box::new(provider), test_catalog())
                .tool(send_mail_entry)
                .gate(Arc::new(DenySendMailGate))
                .build();
        let task = tokio::spawn(loop_.run());
        handles.send_prompt("send", vec![]).await.unwrap();
        handles.settle_rx.changed().await.unwrap();
        handles.close();
        task.await.unwrap();

        assert_eq!(provider_calls.load(Ordering::SeqCst), 6);
        while let Ok(ev) = handles.events_rx.try_recv() {
            assert!(
                !matches!(ev, RpcEvent::turn_capped),
                "gate denial must never trigger turn_capped"
            );
        }
    }
}
