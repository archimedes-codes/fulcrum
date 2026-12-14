//! Core tool traits, registry, gate, and schema validation (platform-neutral,
//! zero filesystem/process/QuickJS dependencies — shared by desktop and mobile).

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::{Map, Value};
use tokio_util::sync::CancellationToken;

use crate::core_types::{ContentBlock, ToolEventSink, ToolResult};
use crate::provider_types::{ToolCall, ToolSpec, MAX_DEFECT_RAW_BYTES};

/// Minimal execution context handed to a [`CoreToolExecutor`].
///
/// Contains only the turn cancellation token and the optional streaming
/// `ToolEventSink` — no filesystem paths, file policies, or subprocess state —
/// so mobile and desktop tools can both implement [`CoreToolExecutor`].
#[derive(Clone, Default)]
pub struct ToolContext {
    pub cancel: CancellationToken,
    pub event_sink: Option<Arc<dyn ToolEventSink>>,
}

impl ToolContext {
    pub fn new(cancel: CancellationToken, event_sink: Option<Arc<dyn ToolEventSink>>) -> Self {
        Self { cancel, event_sink }
    }

    /// Emit a live `tool_execution_update` frame if an event sink is attached.
    pub fn emit_tool_execution_update(
        &self,
        tool_call_id: impl Into<String>,
        tool_name: impl Into<String>,
        args: Value,
        partial_result: Value,
    ) {
        if let Some(sink) = &self.event_sink {
            sink.emit_tool_execution_update(
                tool_call_id.into(),
                tool_name.into(),
                args,
                partial_result,
            );
        }
    }
}

/// Whether a codemode script may reach a tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptAccess {
    /// A script may call it AND discover it (it appears in `ALL_TOOLS`, gets a
    /// `tools.<name>` global, and answers `describeTool` / `searchTools`).
    Allowed,
    /// A script may neither call it nor discover it.
    Excluded(&'static str),
}

impl ScriptAccess {
    /// Whether a script may reach this tool.
    pub fn is_callable(&self) -> bool {
        matches!(self, ScriptAccess::Allowed)
    }
}

/// Object-safe async executor for platform-neutral tools (used directly by
/// mobile's in-process `AgentLoop` and by `fulcrum-harness-web` / host tools).
pub trait CoreToolExecutor: Send + Sync {
    fn execute(
        &self,
        ctx: &ToolContext,
        params: Value,
    ) -> Pin<Box<dyn Future<Output = ToolResult> + Send>>;
}

/// One tool registered with a [`CoreToolRegistry`].
#[derive(Clone)]
pub struct CoreToolEntry {
    pub spec: ToolSpec,
    pub executor: Arc<dyn CoreToolExecutor>,
    pub script: ScriptAccess,
}

impl CoreToolEntry {
    pub fn new(spec: ToolSpec, executor: Arc<dyn CoreToolExecutor>, script: ScriptAccess) -> Self {
        Self {
            spec,
            executor,
            script,
        }
    }

    pub fn name(&self) -> &str {
        &self.spec.name
    }
}

/// Ordered registry of [`CoreToolEntry`] values (first entry wins on name
/// collision, matching desktop's `lookup` semantics).
#[derive(Clone, Default)]
pub struct CoreToolRegistry {
    entries: Vec<CoreToolEntry>,
}

impl CoreToolRegistry {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn from_entries(entries: Vec<CoreToolEntry>) -> Self {
        Self { entries }
    }

    pub fn register(&mut self, entry: CoreToolEntry) {
        self.entries.push(entry);
    }

    pub fn extend(&mut self, entries: impl IntoIterator<Item = CoreToolEntry>) {
        self.entries.extend(entries);
    }

    pub fn lookup(&self, name: &str) -> Option<&CoreToolEntry> {
        self.entries.iter().find(|e| e.spec.name == name)
    }

    pub fn entries(&self) -> &[CoreToolEntry] {
        &self.entries
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        let mut seen: Vec<&str> = Vec::with_capacity(self.entries.len());
        let mut out = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            if !seen.contains(&entry.spec.name.as_str()) {
                seen.push(entry.spec.name.as_str());
                out.push(entry.spec.clone());
            }
        }
        out
    }
}

/// Detached host-tool executor that refuses loudly when no host transport is
/// attached (never parks on an unanswered channel).
#[derive(Clone)]
pub struct DetachedHostTool {
    name: String,
}

impl DetachedHostTool {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

impl CoreToolExecutor for DetachedHostTool {
    fn execute(
        &self,
        _ctx: &ToolContext,
        _params: Value,
    ) -> Pin<Box<dyn Future<Output = ToolResult> + Send>> {
        let name = self.name.clone();
        Box::pin(async move {
            ToolResult::fail(
                format!(
                    "`{name}` is host-owned and no host is attached to this session \
                     (the tool was advertised through a host registry that has no transport)"
                ),
                None,
            )
        })
    }
}

/// Decision returned by a [`ToolGate`] before dispatching a tool call.
#[derive(Debug, Clone)]
pub enum GateVerdict {
    /// Dispatch the tool call normally.
    Allow,
    /// Refuse the tool call without executing it. The turn loop marks the call
    /// as `denied: true` so a user/policy refusal never triggers the
    /// identical-refusal circuit breaker.
    Deny(ToolResult),
}

/// Async pre-dispatch gate checked before every tool call in the core loop.
///
/// Mobile defaults to [`AllowAllGate`] (or supplies a custom confirmation gate
/// for sensitive Mail actions such as sending email); desktop uses its
/// file-policy / trust / interactive permission gate.
pub trait ToolGate: Send + Sync {
    fn check(
        &self,
        call: &ToolCall,
        turn: &CancellationToken,
    ) -> Pin<Box<dyn Future<Output = GateVerdict> + Send>>;
}

/// Default permissive [`ToolGate`] that allows every registered tool call.
#[derive(Debug, Default, Clone, Copy)]
pub struct AllowAllGate;

impl ToolGate for AllowAllGate {
    fn check(
        &self,
        _call: &ToolCall,
        _turn: &CancellationToken,
    ) -> Pin<Box<dyn Future<Output = GateVerdict> + Send>> {
        Box::pin(async { GateVerdict::Allow })
    }
}

/// Resolve tool aliases (`dispatch_subagent` → `subagent`).
pub fn effective_tool_name(name: &str) -> &str {
    match name {
        "dispatch_subagent" => "subagent",
        other => other,
    }
}

/// Whether `name` passes the `enabled_tools` allowlist (`None` = all enabled).
pub fn is_tool_enabled(enabled_tools: Option<&[String]>, name: &str) -> bool {
    let effective = effective_tool_name(name);
    match enabled_tools {
        Some(tools) => tools.iter().any(|t| t == effective),
        None => true,
    }
}

/// Synthetic `ToolResult` for a cancelled tool call.
pub fn cancelled_tool_result() -> ToolResult {
    ToolResult {
        content: vec![ContentBlock::Text {
            text: "cancelled".to_string(),
        }],
        details: None,
        is_error: true,
    }
}

/// Synthetic `ToolResult` for an announced tool call abandoned before dispatch.
pub fn abandoned_tool_result() -> ToolResult {
    ToolResult {
        content: vec![ContentBlock::Text {
            text: "discarded — the model call that asked for this tool was \
                   abandoned before it ran"
                .to_string(),
        }],
        details: None,
        is_error: true,
    }
}

/// Synthetic `ToolResult` for a pre-dispatch unknown/defective param rejection.
pub fn unknown_param_result(message: &str) -> ToolResult {
    ToolResult {
        content: vec![ContentBlock::Text {
            text: message.to_string(),
        }],
        details: None,
        is_error: true,
    }
}

pub fn quoted_defect_raw(raw: &str) -> String {
    if raw.len() <= MAX_DEFECT_RAW_BYTES {
        return raw.to_string();
    }
    let mut end = MAX_DEFECT_RAW_BYTES;
    while !raw.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}… (truncated, {} bytes total)", &raw[..end], raw.len())
}

/// Rejection text for a tool call that carries a parse defect or passes an
/// unknown top-level parameter key, or `None` when the call is structurally
/// acceptable.
pub fn unknown_param_error(specs: &[ToolSpec], tc: &ToolCall) -> Option<String> {
    if let Some(defect) = &tc.defect {
        return Some(format!(
            "invalid arguments for `{}`: {} — the call was rejected. Received arguments:\n{}",
            tc.name,
            defect.error,
            quoted_defect_raw(&defect.raw)
        ));
    }
    let spec = specs
        .iter()
        .find(|s| s.name == effective_tool_name(&tc.name))?;
    let properties = spec.parameters.get("properties")?.as_object()?;
    let args = tc.arguments.as_object()?;
    let mut items: Vec<String> = args
        .keys()
        .filter(|key| !properties.contains_key(key.as_str()))
        .map(|key| match suggest(key, properties) {
            Some(hit) => format!("`{key}` (did you mean `{hit}`?)"),
            None => format!("`{key}`"),
        })
        .collect();
    if items.is_empty() {
        return None;
    }
    items.sort();
    Some(format!(
        "unknown param(s) for `{}`: {} — the call was rejected, fix the key and retry.",
        spec.name,
        items.join(", ")
    ))
}

fn suggest(key: &str, properties: &Map<String, Value>) -> Option<String> {
    let lower = key.to_lowercase();
    properties
        .keys()
        .find(|name| {
            let l = name.to_lowercase();
            l.contains(&lower) || lower.contains(&l)
        })
        .cloned()
}
