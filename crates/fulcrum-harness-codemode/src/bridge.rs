//! The decoupled `codemode` bridge: `tools.*` globals, the nested-call gate
//! corridor, live/final `details.calls` snapshots, and `searchTools` /
//! `describeTool`.
//!
//! All host interactions cross [`CodemodeHost`], so `fulcrum-harness-codemode`
//! isolates `rquickjs` depending ONLY on `fulcrum-harness-core` (no dependency
//! on `coding`, `mcp`, `web`, or `worker`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};

use futures_util::future::BoxFuture;
use futures_util::stream::{FuturesUnordered, StreamExt};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::engine::{race_turn, CodemodeEngine, EngineLimits, ScriptEnd, CODEMODE_MEMORY_LIMIT};
use fulcrum_harness_core::core_tool::{cancelled_tool_result, unknown_param_error};
use fulcrum_harness_core::core_types::{ContentBlock, ToolResult};
use fulcrum_harness_core::provider_types::{ToolCall, ToolSpec};

/// The script's wall-clock bound (spec §7.1's budget for one `codemode` call).
const WALL_CLOCK: Duration = Duration::from_secs(300);
/// The JS stack cap — C1's `EngineLimits` documents 256 KiB as the crate default.
const STACK_BYTES: usize = 256 * 1024;
/// The MCP request/list bound for the bridge's discovery paths.
const MCP_TIMEOUT: Duration = Duration::from_secs(60);
/// Post-script drain cap for unawaited nested calls.
const ORPHAN_DRAIN: Duration = Duration::from_secs(30);

/// Pure MCP tool metadata surfaced to `searchTools` and `describeTool` without
/// coupling `fulcrum-harness-codemode` to `fulcrum-harness-mcp`.
#[derive(Debug, Clone)]
pub struct CodemodeMcpTool {
    pub name: String,
    pub description: Option<String>,
    pub input_schema: Value,
}

/// Gate verdict returned by [`CodemodeHost::gate_nested`].
#[derive(Debug, Clone)]
pub enum CodemodeGateOutcome {
    Allow,
    Deny(ToolResult),
}

/// Host seam consumed by [`exec_codemode`].
pub trait CodemodeHost: Send + Sync {
    /// Advertised tool specs for the current session (already filtered by
    /// `enabled_tools` and child restrictions).
    fn advertised_specs(&self) -> Vec<ToolSpec>;

    /// Whether `name` passes the session's `enabled_tools` filter.
    fn is_tool_enabled(&self, name: &str) -> bool;

    /// Whether `name` is callable from inside a codemode script (`ScriptAccess::Allowed`).
    fn is_script_callable(&self, name: &str) -> bool;

    /// Run the host's policy / permission gate for a nested call.
    fn gate_nested<'a>(
        &'a self,
        call: &'a ToolCall,
        turn: &'a CancellationToken,
    ) -> BoxFuture<'a, CodemodeGateOutcome>;

    /// Execute an already-gated nested call (registry entry or MCP proxy).
    fn dispatch_nested<'a>(
        &'a self,
        call: &'a ToolCall,
        turn: &'a CancellationToken,
    ) -> BoxFuture<'a, ToolResult>;

    /// Stream a live `tool_execution_update` snapshot for the parent `codemode`
    /// call.
    fn emit_live_update(&self, tool_call_id: &str, tool_name: &str, args: Value, partial: Value);

    /// Configured MCP server names for `searchTools` / `describeTool`.
    fn mcp_server_names(&self) -> Vec<String>;

    /// List tools served by one MCP server for `searchTools` / `describeTool`.
    fn mcp_list_tools<'a>(
        &'a self,
        server: &'a str,
        turn: &'a CancellationToken,
        timeout: Duration,
    ) -> BoxFuture<'a, Result<Vec<CodemodeMcpTool>, String>>;
}

/// Argument-level script exclusion: `mcp` `action: "auth"` opens the user's
/// browser and blocks on a human consent flow.
pub fn interactive_args(name: &str, args: &Value) -> Option<String> {
    if name != "mcp" {
        return None;
    }
    let action = args.get("action").and_then(Value::as_str)?;
    if action == "auth" {
        return Some(
            "mcp action \"auth\" is not callable from a codemode script (it opens the \
             user's browser and waits on a human)"
                .to_string(),
        );
    }
    None
}

/// One nested call's status, in the frozen element shape (`running` / `ok` /
/// `error` / `denied`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum NestedStatus {
    Running,
    Ok,
    Error,
    Denied,
}

/// ONE nested call's row in the frozen `details.calls` contract.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct NestedRow {
    pub tool_call_id: String,
    pub tool_name: String,
    pub args: Value,
    pub status: NestedStatus,
    pub text: String,
    pub is_error: bool,
    pub details: Value,
}

impl NestedRow {
    fn starting(tool_call_id: String, tool_name: String, args: Value) -> Self {
        Self {
            tool_call_id,
            tool_name,
            args,
            status: NestedStatus::Running,
            text: String::new(),
            is_error: false,
            details: json!({}),
        }
    }

    fn settle(&mut self, result: &ToolResult, denied: bool) {
        self.text = joined_text(result);
        self.is_error = result.is_error || denied;
        self.status = if denied {
            NestedStatus::Denied
        } else if result.is_error {
            NestedStatus::Error
        } else {
            NestedStatus::Ok
        };
        self.details = result.details.clone().unwrap_or_else(|| json!({}));
    }
}

fn joined_text(result: &ToolResult) -> String {
    let parts: Vec<&str> = result
        .content
        .iter()
        .filter_map(|b| match b {
            ContentBlock::Text { text } => Some(text.as_str()),
            ContentBlock::Image { .. } => None,
        })
        .collect();
    parts.join("\n")
}

fn uniform_json(row: &NestedRow) -> Value {
    json!({
        "text": row.text,
        "isError": row.is_error,
        "details": row.details,
    })
}

#[derive(Debug, Default)]
struct RowBook {
    settled: Vec<NestedRow>,
    running: Vec<NestedRow>,
}

impl RowBook {
    fn start(&mut self, row: NestedRow) {
        self.running.push(row);
    }

    fn finish(&mut self, row: NestedRow) {
        if let Some(at) = self
            .running
            .iter()
            .position(|r| r.tool_call_id == row.tool_call_id)
        {
            self.running.remove(at);
        }
        self.settled.push(row);
    }

    fn snapshot(&self) -> Vec<Value> {
        self.settled
            .iter()
            .chain(self.running.iter())
            .filter_map(|row| serde_json::to_value(row).ok())
            .collect()
    }
}

enum HostRequest {
    Call {
        name: String,
        arguments: Value,
        respond: oneshot::Sender<String>,
    },
    Search {
        query: String,
        limit: Option<usize>,
        respond: oneshot::Sender<String>,
    },
    Describe {
        name: String,
        respond: oneshot::Sender<String>,
    },
}

struct WallClock {
    base: Instant,
    deadline_ns: Arc<AtomicU64>,
}

const NO_DEADLINE: u64 = u64::MAX;

impl WallClock {
    fn new() -> Self {
        Self {
            base: Instant::now(),
            deadline_ns: Arc::new(AtomicU64::new(NO_DEADLINE)),
        }
    }
}

fn arm_deadline(base: &Instant, clock: &AtomicU64, wall_clock: Duration) -> u64 {
    let at = base.elapsed().as_nanos() as u64 + wall_clock.as_nanos() as u64;
    clock.store(at, Ordering::Release);
    at
}

fn clock_expired(base: &Instant, at: u64) -> bool {
    at != NO_DEADLINE && base.elapsed().as_nanos() as u64 >= at
}

/// Project `specs` down to the callable subset using `is_callable`.
pub fn callable_specs_with(specs: &[ToolSpec], is_callable: impl Fn(&str) -> bool) -> Vec<Value> {
    specs
        .iter()
        .filter(|spec| is_callable(&spec.name))
        .map(|spec| {
            json!({
                "name": spec.name,
                "description": spec.description,
                "parameters": spec.parameters,
            })
        })
        .collect()
}

const PRELUDE: &str = r#"
globalThis.tools = {};
function __codemodeUniform(raw) {
  if (raw && typeof raw === "object") {
    return {
      text: typeof raw.text === "string" ? raw.text
          : (raw.text === undefined ? "" : String(raw.text)),
      isError: raw.isError === true,
      details: (raw.details && typeof raw.details === "object") ? raw.details : {},
    };
  }
  return { text: raw === undefined ? "" : String(raw), isError: true, details: {} };
}
function __codemodeBind(name) {
  return async function (args) {
    var payload;
    try {
      payload = (args === undefined || args === null) ? "{}" : JSON.stringify(args);
    } catch (e) {
      return { text: "args are not JSON-serializable: " + String(e), isError: true, details: {} };
    }
    if (typeof payload !== "string") {
      return { text: "args must be a plain object of JSON values", isError: true, details: {} };
    }
    return __codemodeUniform(JSON.parse(await __codemodeCall(name, payload)));
  };
}
for (var __i = 0; __i < ALL_TOOLS.length; __i++) {
  globalThis.tools[ALL_TOOLS[__i].name] = __codemodeBind(ALL_TOOLS[__i].name);
}
globalThis.searchTools = async function (query, opts) {
  var options;
  try {
    options = (opts === undefined || opts === null) ? "{}" : JSON.stringify(opts);
  } catch (e) {
    options = "{}";
  }
  if (typeof options !== "string") { options = "{}"; }
  return JSON.parse(await __codemodeSearchTools(String(query), options));
};
globalThis.describeTool = async function (name) {
  return JSON.parse(await __codemodeDescribeTool(String(name)));
};
globalThis.__codemodeStringify = function (value) {
  if (typeof value === "string") { return value; }
  if (value === undefined || value === null) { return ""; }
  try {
    var encoded = JSON.stringify(value);
    return encoded === undefined ? String(value) : encoded;
  } catch (e) {
    return String(value);
  }
};
"#;

fn install_world(
    ctx: rquickjs::Ctx<'_>,
    callable: &[Value],
    request_tx: mpsc::UnboundedSender<HostRequest>,
) -> rquickjs::Result<()> {
    let globals = ctx.globals();
    let catalog: Vec<Value> = callable
        .iter()
        .map(|spec| json!({ "name": spec["name"], "description": spec["description"] }))
        .collect();
    let all: rquickjs::Value<'_> =
        ctx.json_parse(serde_json::to_string(&catalog).unwrap_or_else(|_| "[]".into()))?;
    globals.set("ALL_TOOLS", all)?;

    let tx = request_tx.clone();
    globals.set(
        "__codemodeCall",
        rquickjs::Function::new(
            ctx.clone(),
            rquickjs::function::Async(move |name: String, args_json: String| {
                let tx = tx.clone();
                async move {
                    let arguments = match serde_json::from_str::<Value>(&args_json) {
                        Ok(value) if value.is_object() => value,
                        _ => {
                            return rquickjs::Result::Ok(
                                json!({
                                    "text": "args must be a plain object of JSON values",
                                    "isError": true,
                                    "details": {},
                                })
                                .to_string(),
                            )
                        }
                    };
                    let (respond, answer) = oneshot::channel();
                    if tx
                        .send(HostRequest::Call {
                            name,
                            arguments,
                            respond,
                        })
                        .is_err()
                    {
                        return rquickjs::Result::Ok(
                            json!({
                                "text": "codemode: the script host is no longer running",
                                "isError": true,
                                "details": {},
                            })
                            .to_string(),
                        );
                    }
                    let text = answer.await.unwrap_or_else(|_| {
                        json!({"text": "cancelled", "isError": true, "details": {}}).to_string()
                    });
                    rquickjs::Result::Ok(text)
                }
            }),
        ),
    )?;

    let tx = request_tx.clone();
    globals.set(
        "__codemodeSearchTools",
        rquickjs::Function::new(
            ctx.clone(),
            rquickjs::function::Async(move |query: String, opts_json: String| {
                let tx = tx.clone();
                async move {
                    let limit = serde_json::from_str::<Value>(&opts_json)
                        .ok()
                        .and_then(|opts| {
                            opts.get("limit")
                                .and_then(Value::as_u64)
                                .map(|n| n as usize)
                        });
                    let (respond, answer) = oneshot::channel();
                    if tx
                        .send(HostRequest::Search {
                            query,
                            limit,
                            respond,
                        })
                        .is_err()
                    {
                        return rquickjs::Result::Ok("{}".to_string());
                    }
                    rquickjs::Result::Ok(answer.await.unwrap_or_else(|_| "{}".to_string()))
                }
            }),
        ),
    )?;
    let tx = request_tx;
    globals.set(
        "__codemodeDescribeTool",
        rquickjs::Function::new(
            ctx.clone(),
            rquickjs::function::Async(move |name: String| {
                let tx = tx.clone();
                async move {
                    let (respond, answer) = oneshot::channel();
                    if tx.send(HostRequest::Describe { name, respond }).is_err() {
                        return rquickjs::Result::Ok("null".to_string());
                    }
                    rquickjs::Result::Ok(answer.await.unwrap_or_else(|_| "null".to_string()))
                }
            }),
        ),
    )?;

    ctx.eval::<(), _>(PRELUDE)?;
    Ok(())
}

/// Run `args.code` as a JavaScript program in a fresh QuickJS engine, routing
/// every nested `tools.<name>(args)`, `searchTools`, and `describeTool` call
/// through [`CodemodeHost`].
pub async fn exec_codemode(
    host: &dyn CodemodeHost,
    parent_call_id: &str,
    args: &Value,
    turn: &CancellationToken,
) -> ToolResult {
    let empty_calls = || json!({ "calls": [] });
    let Some(code) = args.get("code").and_then(Value::as_str) else {
        return ToolResult::fail(
            "codemode: the `code` parameter must be a string of JavaScript".to_string(),
            Some(empty_calls()),
        );
    };
    if code.trim().is_empty() {
        return ToolResult::fail("codemode: script is empty".to_string(), Some(empty_calls()));
    }

    let limits = EngineLimits {
        memory_bytes: CODEMODE_MEMORY_LIMIT,
        stack_bytes: STACK_BYTES,
        wall_clock: WALL_CLOCK,
    };
    let engine = match CodemodeEngine::new(turn.clone(), limits).await {
        Ok(engine) => engine,
        Err(error) => {
            return ToolResult::fail(format!("codemode engine: {error}"), Some(empty_calls()))
        }
    };

    let specs = host.advertised_specs();
    let callable = callable_specs_with(&specs, |name| host.is_script_callable(name));
    let (request_tx, request_rx) = mpsc::unbounded_channel::<HostRequest>();
    let clock = WallClock::new();
    let handler_token = turn.clone();
    let handler_base = clock.base;
    let handler_clock = Arc::clone(&clock.deadline_ns);
    engine
        .runtime()
        .set_interrupt_handler(Some(Box::new(move || {
            handler_token.is_cancelled()
                || clock_expired(&handler_base, handler_clock.load(Ordering::Acquire))
        })))
        .await;

    if let Err(error) = engine
        .with_context(|ctx| install_world(ctx, &callable, request_tx.clone()))
        .await
    {
        return ToolResult::fail(format!("codemode world: {error}"), Some(empty_calls()));
    }
    drop(request_tx);

    let bridge = Bridge {
        host,
        specs: &specs,
        turn,
        parent_call_id: parent_call_id.to_string(),
        parent_args: args.clone(),
        book: Arc::new(StdMutex::new(RowBook::default())),
    };

    let outcome = race_turn(
        bridge.run_script(&engine, &clock, code, request_rx),
        turn,
        WALL_CLOCK,
    )
    .await;

    let end = match outcome {
        Ok(ScriptOutcome::Done(text)) => {
            return ToolResult::ok_text(text, Some(json!({ "calls": bridge.snapshot() })));
        }
        Ok(ScriptOutcome::Ended(end)) => end,
        Err(end) => end,
    };

    let details = json!({ "calls": bridge.snapshot() });
    match end {
        ScriptEnd::Done => ToolResult::ok_text("script completed".to_string(), Some(details)),
        ScriptEnd::Failed(message) => {
            ToolResult::fail(format!("codemode script failed: {message}"), Some(details))
        }
        ScriptEnd::Cancelled => ToolResult::fail("codemode: cancelled".to_string(), Some(details)),
        ScriptEnd::TimedOut => ToolResult::fail("codemode: timed out".to_string(), Some(details)),
    }
}

enum ScriptOutcome {
    Done(String),
    Ended(ScriptEnd),
}

type NestedFuture<'a> = BoxFuture<'a, NestedRow>;

struct Bridge<'a> {
    host: &'a dyn CodemodeHost,
    specs: &'a [ToolSpec],
    turn: &'a CancellationToken,
    parent_call_id: String,
    parent_args: Value,
    book: Arc<StdMutex<RowBook>>,
}

impl Bridge<'_> {
    fn snapshot(&self) -> Vec<Value> {
        self.book
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .snapshot()
    }

    async fn run_script(
        &self,
        engine: &CodemodeEngine,
        clock: &WallClock,
        code: &str,
        mut request_rx: mpsc::UnboundedReceiver<HostRequest>,
    ) -> ScriptOutcome {
        let code = code.to_string();
        let turn_in_engine = self.turn.clone();
        let engine_clock = Arc::clone(&clock.deadline_ns);
        let engine_base = clock.base;
        let parent = self.parent_call_id.clone();

        let script_future = engine.context().async_with(async move |ctx| {
            let deadline_at = arm_deadline(&engine_base, &engine_clock, WALL_CLOCK);
            let outcome: rquickjs::Result<String> = async {
                let promise = ctx.eval_promise(code.as_str())?;
                let resolved: rquickjs::Value<'_> =
                    promise.into_future::<rquickjs::Value<'_>>().await?;
                let completion: rquickjs::Value<'_> = match resolved.as_object() {
                    Some(object) => object.get("value").unwrap_or_else(|_| resolved.clone()),
                    None => resolved.clone(),
                };
                let stringify: rquickjs::Function<'_> = ctx.globals().get("__codemodeStringify")?;
                stringify.call::<_, String>((completion,))
            }
            .await;
            match outcome {
                Ok(text) => ScriptOutcome::Done(text),
                Err(error) => ScriptOutcome::Ended(exception_verdict(
                    ctx,
                    &turn_in_engine,
                    &engine_base,
                    deadline_at,
                    error,
                )),
            }
        });
        let mut script = Box::pin(script_future);
        let mut script_outcome: Option<ScriptOutcome> = None;

        let mut seq: u32 = 0;
        let mut inflight: FuturesUnordered<NestedFuture<'_>> = FuturesUnordered::new();

        loop {
            enum Step {
                Script(ScriptOutcome),
                Row(NestedRow),
                Request(Option<HostRequest>),
            }
            let step = tokio::select! {
                biased;
                outcome = &mut script => Step::Script(outcome),
                Some(row) = inflight.next(), if !inflight.is_empty() => Step::Row(row),
                maybe_request = request_rx.recv() => Step::Request(maybe_request),
            };

            match step {
                Step::Script(outcome) => {
                    script_outcome = Some(outcome);
                    self.drain_after_script(&mut inflight, &mut request_rx, &mut seq)
                        .await;
                    break;
                }
                Step::Row(row) => self.settle_row(row),
                Step::Request(Some(HostRequest::Call {
                    name,
                    arguments,
                    respond,
                })) => {
                    let id = format!("{parent}/{seq}");
                    seq += 1;
                    self.start_row(&id, &name, &arguments);
                    self.emit_live();
                    inflight.push(self.spawn_nested(id, name, arguments, respond));
                }
                Step::Request(Some(HostRequest::Search {
                    query,
                    limit,
                    respond,
                })) => {
                    let text = self.search_tools(&query, limit).await;
                    let _ = respond.send(text);
                }
                Step::Request(Some(HostRequest::Describe { name, respond })) => {
                    let text = self.describe_tool(&name).await;
                    let _ = respond.send(text);
                }
                Step::Request(None) => break,
            }
        }

        script_outcome.unwrap_or(ScriptOutcome::Ended(ScriptEnd::Cancelled))
    }

    async fn drain_after_script<'a>(
        &'a self,
        inflight: &mut FuturesUnordered<NestedFuture<'a>>,
        request_rx: &mut mpsc::UnboundedReceiver<HostRequest>,
        seq: &mut u32,
    ) {
        let parent = self.parent_call_id.clone();
        while let Ok(request) = request_rx.try_recv() {
            let HostRequest::Call {
                name,
                arguments,
                respond,
            } = request
            else {
                continue;
            };
            let id = format!("{parent}/{seq}");
            *seq += 1;
            self.start_row(&id, &name, &arguments);
            inflight.push(self.spawn_nested(id, name, arguments, respond));
        }
        let deadline = tokio::time::Instant::now() + ORPHAN_DRAIN;
        while !inflight.is_empty() {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if let Some(row) = tokio::select! {
                biased;
                Some(row) = inflight.next() => Some(row),
                _ = tokio::time::sleep(remaining) => None,
                _ = self.turn.cancelled() => None,
            } {
                self.settle_row(row);
            } else {
                break;
            }
        }
    }

    fn start_row(&self, id: &str, name: &str, arguments: &Value) -> NestedRow {
        let row = NestedRow::starting(id.to_string(), name.to_string(), arguments.clone());
        self.book
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .start(row.clone());
        row
    }

    fn spawn_nested(
        &self,
        id: String,
        name: String,
        arguments: Value,
        respond: oneshot::Sender<String>,
    ) -> NestedFuture<'_> {
        let mut row = NestedRow::starting(id, name, arguments);
        Box::pin(async move {
            let (result, denied) = self.run_nested(&row).await;
            row.settle(&result, denied);
            let _ = respond.send(uniform_json(&row).to_string());
            row
        })
    }

    async fn run_nested(&self, starting: &NestedRow) -> (ToolResult, bool) {
        let nested = ToolCall {
            id: starting.tool_call_id.clone(),
            name: starting.tool_name.clone(),
            arguments: starting.args.clone(),
            defect: None,
        };
        // 0. Cancellation beats everything.
        if self.turn.is_cancelled() {
            return (cancelled_tool_result(), false);
        }
        // 1. Enabled-tools filter.
        if !self.host.is_tool_enabled(&nested.name) {
            return (
                ToolResult::fail(format!("tool not enabled: {}", nested.name), None),
                false,
            );
        }
        // 2. Unknown-param check BEFORE gate.
        if let Some(error) = unknown_param_error(self.specs, &nested) {
            return (ToolResult::fail(error, None), false);
        }
        // 3. Argument-level exclusion (`mcp action: "auth"`).
        if let Some(refusal) = interactive_args(&nested.name, &nested.arguments) {
            return (ToolResult::fail(refusal, None), false);
        }
        // 4. Policy gate.
        match self.host.gate_nested(&nested, self.turn).await {
            CodemodeGateOutcome::Deny(result) => (result, true),
            CodemodeGateOutcome::Allow => (self.dispatch_nested(&nested).await, false),
        }
    }

    async fn dispatch_nested(&self, nested: &ToolCall) -> ToolResult {
        if nested.name != "mcp" && !self.host.is_script_callable(&nested.name) {
            return ToolResult::fail(
                format!(
                    "`{}` is not callable from a codemode script (interactive or \
                     recursive)",
                    nested.name
                ),
                None,
            );
        }
        self.host.dispatch_nested(nested, self.turn).await
    }

    fn settle_row(&self, row: NestedRow) {
        self.book
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .finish(row);
        self.emit_live();
    }

    fn emit_live(&self) {
        let partial = ToolResult::ok_text(
            "codemode: running".to_string(),
            Some(json!({ "calls": self.snapshot() })),
        );
        self.host.emit_live_update(
            self.parent_call_id.as_str(),
            "codemode",
            self.parent_args.clone(),
            serde_json::to_value(&partial).unwrap_or(Value::Null),
        );
    }

    async fn search_tools(&self, query: &str, limit: Option<usize>) -> String {
        let mut hits: Vec<Value> = Vec::new();
        let specs = self.host.advertised_specs();
        for spec in callable_specs_with(&specs, |name| self.host.is_script_callable(name)) {
            let name = spec["name"].as_str().unwrap_or_default();
            let description = spec["description"].as_str().unwrap_or_default();
            if matches_query(query, name, description) {
                hits.push(json!({
                    "name": name,
                    "description": description,
                    "kind": "builtin",
                }));
            }
        }
        let mut skipped: Vec<Value> = Vec::new();
        for server in self.host.mcp_server_names() {
            match self
                .host
                .mcp_list_tools(&server, self.turn, MCP_TIMEOUT)
                .await
            {
                Ok(tools) => {
                    for tool in tools {
                        let description = tool.description.unwrap_or_default();
                        let callable = format!("{server}_{}", tool.name);
                        if matches_query(query, &callable, &description)
                            || matches_query(query, &tool.name, &description)
                        {
                            hits.push(json!({
                                "name": tool.name,
                                "description": description,
                                "kind": "mcp",
                                "server": server,
                                "callable": callable,
                            }));
                        }
                    }
                }
                Err(reason) => skipped.push(json!({ "server": server, "reason": reason })),
            }
        }
        if let Some(limit) = limit {
            hits.truncate(limit);
        }
        json!({ "tools": hits, "skipped": skipped }).to_string()
    }

    async fn describe_tool(&self, name: &str) -> String {
        if let Some(spec) = self
            .host
            .advertised_specs()
            .iter()
            .find(|spec| spec.name == name)
        {
            if !self.host.is_script_callable(name) {
                return json!({
                    "name": name,
                    "error": "not callable from a codemode script (interactive or recursive)",
                })
                .to_string();
            }
            return json!({
                "name": spec.name,
                "kind": "builtin",
                "description": spec.description,
                "parameters": spec.parameters,
            })
            .to_string();
        }
        for server in self.host.mcp_server_names() {
            let Ok(tools) = self
                .host
                .mcp_list_tools(&server, self.turn, MCP_TIMEOUT)
                .await
            else {
                continue;
            };
            if let Some(tool) = tools.into_iter().find(|tool| tool.name == name) {
                return json!({
                    "name": tool.name,
                    "kind": "mcp",
                    "server": server,
                    "description": tool.description,
                    "parameters": tool.input_schema,
                })
                .to_string();
            }
        }
        "null".to_string()
    }
}

fn exception_verdict(
    ctx: rquickjs::Ctx<'_>,
    turn: &CancellationToken,
    base: &Instant,
    deadline_at: u64,
    error: rquickjs::Error,
) -> ScriptEnd {
    if turn.is_cancelled() {
        return ScriptEnd::Cancelled;
    }
    if clock_expired(base, deadline_at) {
        return ScriptEnd::TimedOut;
    }
    if !matches!(error, rquickjs::Error::Exception) {
        return ScriptEnd::Failed(error.to_string());
    }
    let message = ctx
        .catch()
        .as_object()
        .cloned()
        .and_then(rquickjs::Exception::from_object)
        .and_then(|exception| exception.message())
        .unwrap_or_else(|| "unknown exception".to_string());
    ScriptEnd::Failed(message)
}

pub fn matches_query(query: &str, name: &str, description: &str) -> bool {
    let needle = query.to_lowercase();
    needle.is_empty()
        || name.to_lowercase().contains(&needle)
        || description.to_lowercase().contains(&needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fulcrum_harness_core::core_types::ImageRef;

    #[test]
    fn the_nested_row_serializes_the_frozen_element_shape() {
        let row = NestedRow::starting(
            "parent42/3".to_string(),
            "read".to_string(),
            json!({ "path": "a.txt" }),
        );
        let value = serde_json::to_value(&row).expect("a row serializes");
        assert_eq!(value["toolCallId"], "parent42/3");
        assert_eq!(value["toolName"], "read");
        assert_eq!(value["args"]["path"], "a.txt");
        assert_eq!(value["status"], "running");
        assert_eq!(value["text"], "");
        assert_eq!(value["isError"], false);
        assert_eq!(value["details"], json!({}));
        let mut keys: Vec<String> = value.as_object().expect("object").keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            vec![
                "args",
                "details",
                "isError",
                "status",
                "text",
                "toolCallId",
                "toolName"
            ]
        );
    }

    #[test]
    fn settling_a_row_picks_the_status_from_the_gate_and_the_result() {
        let ok = ToolResult::ok_text("hi".to_string(), Some(json!({ "exitCode": 0 })));
        let mut row = NestedRow::starting("p/0".to_string(), "bash".to_string(), json!({}));
        row.settle(&ok, false);
        assert_eq!(row.status, NestedStatus::Ok);
        assert_eq!(row.text, "hi");
        assert!(!row.is_error);
        assert_eq!(row.details, json!({ "exitCode": 0 }));

        let failed = ToolResult::fail("boom".to_string(), None);
        let mut row = NestedRow::starting("p/1".to_string(), "bash".to_string(), json!({}));
        row.settle(&failed, false);
        assert_eq!(row.status, NestedStatus::Error);
        assert!(row.is_error);
        assert_eq!(row.details, json!({}));

        let denial = ToolResult::fail("permission denied".to_string(), None);
        let mut row = NestedRow::starting("p/2".to_string(), "read".to_string(), json!({}));
        row.settle(&denial, true);
        assert_eq!(row.status, NestedStatus::Denied);
        assert!(row.is_error);
    }

    #[test]
    fn the_text_block_is_one_join_and_images_contribute_nothing() {
        let result = ToolResult {
            content: vec![
                ContentBlock::Text {
                    text: "out".to_string(),
                },
                ContentBlock::Image {
                    image: ImageRef {
                        data: "AAA".to_string(),
                        mime_type: "image/png".to_string(),
                    },
                },
                ContentBlock::Text {
                    text: "err".to_string(),
                },
            ],
            details: None,
            is_error: false,
        };
        assert_eq!(joined_text(&result), "out\nerr");
    }

    #[test]
    fn the_snapshot_holds_settled_rows_then_the_ones_in_flight() {
        let mut book = RowBook::default();
        book.start(NestedRow::starting(
            "p/0".to_string(),
            "bash".to_string(),
            json!({}),
        ));
        book.start(NestedRow::starting(
            "p/1".to_string(),
            "bash".to_string(),
            json!({}),
        ));
        let mut done = NestedRow::starting("p/1".to_string(), "bash".to_string(), json!({}));
        done.settle(&ToolResult::ok_text("fast".to_string(), None), false);
        book.finish(done);
        let snapshot = book.snapshot();
        assert_eq!(snapshot.len(), 2, "{snapshot:?}");
        assert_eq!(snapshot[0]["toolCallId"], "p/1");
        assert_eq!(snapshot[0]["status"], "ok");
        assert_eq!(snapshot[1]["toolCallId"], "p/0");
        assert_eq!(snapshot[1]["status"], "running");
    }

    #[test]
    fn the_interactive_mcp_auth_action_is_refused_while_every_other_action_is_not() {
        assert!(interactive_args("mcp", &json!({ "action": "auth", "server": "a" })).is_some());
        for args in [
            json!({ "action": "status" }),
            json!({}),
            json!({ "server": "a" }),
            json!({ "search": "echo" }),
            json!({ "tool": "a_echo", "args": {} }),
            json!({ "action": 7 }),
            json!("not an object"),
        ] {
            assert_eq!(interactive_args("mcp", &args), None);
        }
        assert_eq!(
            interactive_args("bash", &json!({ "action": "auth", "command": "true" })),
            None
        );
        assert_eq!(interactive_args("mcp", &json!({ "connect": "a" })), None);
    }

    #[test]
    fn the_search_matcher_is_case_insensitive_over_name_and_description() {
        assert!(matches_query("bash", "bash", ""));
        assert!(matches_query("BASH", "bash", ""));
        assert!(matches_query("bash", "BASH", ""));
        assert!(matches_query("SHELL", "bash", "Run a Shell Command"));
        assert!(!matches_query("shell", "bash", "no mention here"));
        assert!(matches_query("", "anything", "whatever"));
    }

    #[test]
    fn the_wall_clock_distinguishes_an_armed_deadline_from_no_deadline() {
        let clock = WallClock::new();
        assert!(!clock_expired(&clock.base, NO_DEADLINE));
        let at = arm_deadline(&clock.base, &clock.deadline_ns, Duration::ZERO);
        assert_ne!(at, NO_DEADLINE);
        assert!(clock_expired(&clock.base, at));
    }

    #[test]
    fn the_js_answer_is_the_uniform_triple_built_from_the_row() {
        let mut row = NestedRow::starting("p/0".to_string(), "bash".to_string(), json!({}));
        row.settle(
            &ToolResult::fail("no such file".to_string(), Some(json!({"code": 2}))),
            false,
        );
        assert_eq!(
            uniform_json(&row),
            json!({ "text": "no such file", "isError": true, "details": {"code": 2} })
        );
        let mut keys: Vec<String> = uniform_json(&row)
            .as_object()
            .expect("object")
            .keys()
            .cloned()
            .collect();
        keys.sort();
        assert_eq!(keys, vec!["details", "isError", "text"]);
    }

    #[test]
    fn the_engine_limits_use_c1s_memory_constant() {
        assert_eq!(CODEMODE_MEMORY_LIMIT, 256 * 1024 * 1024);
        assert_eq!(STACK_BYTES, 256 * 1024);
    }

    #[test]
    fn a_result_with_no_text_blocks_joins_to_the_empty_string() {
        let result = ToolResult {
            content: vec![ContentBlock::Image {
                image: ImageRef {
                    data: "AAA".to_string(),
                    mime_type: "image/png".to_string(),
                },
            }],
            details: None,
            is_error: false,
        };
        assert_eq!(joined_text(&result), "");
    }
}
