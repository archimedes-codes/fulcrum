//! Pure core value types and helpers shared across every `fulcrum-harness-*`
//! crate (desktop and mobile alike).
//!
//! Keeping these types at the bottom of the dependency graph severs the old
//! cycles between `provider_types ↔ tools`, `web ↔ tools`, `mcp → skills`, and
//! `harness::ask → interactive`. Every original module re-exports these items
//! so existing paths keep compiling unchanged.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::{oneshot, Mutex};

/// One element of a tool result's `content` (pi's `AgentToolResult.content`
/// = `(Text | Image)[]`): a text block or a base64 image block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    /// `{ "type": "text", "text": "..." }`.
    Text {
        /// The text.
        text: String,
    },
    /// `{ "type": "image", "data": <base64>, "mimeType": "..." }` (pi's
    /// `ImageContent` shape).
    Image {
        /// The base64 image data (no `data:` prefix) + MIME type.
        image: ImageRef,
    },
}

/// A base64 image reference (pi's `ImageContent` payload).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageRef {
    /// base64 (WITHOUT a `data:` prefix).
    pub data: String,
    /// The MIME type (`image/png`, …).
    #[serde(rename = "mimeType")]
    pub mime_type: String,
}

/// A pi-shaped tool result: `content` (the LLM sees this), `details` (the
/// UI sees it), `is_error` (the Rust field) — serialized as **`isError`**
/// (camelCase, the wire contract the native tool results + pi's
/// `tool_execution_end` use; a snake_case wire name would make pi render
/// every failure as a success).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolResult {
    /// The content blocks the LLM sees.
    pub content: Vec<ContentBlock>,
    /// Structured details the UI renders (omitted when there are none).
    pub details: Option<Value>,
    /// Whether the tool call failed (serialized as `isError`).
    pub is_error: bool,
}

impl ToolResult {
    /// A successful single-text-block result.
    pub fn ok_text(text: String, details: Option<Value>) -> Self {
        Self {
            content: vec![ContentBlock::Text { text }],
            details,
            is_error: false,
        }
    }

    /// A failed single-text-block result.
    pub fn fail(text: String, details: Option<Value>) -> Self {
        Self {
            content: vec![ContentBlock::Text { text }],
            details,
            is_error: true,
        }
    }

    /// The result a Supervisor writes for a tool call whose Worker was torn
    /// down before it could report (issue #12 — the Supervisor's teardown
    /// closes a child's still-open display row, and the row needs an honest
    /// `rawOutput`).
    pub fn torn_down() -> Self {
        Self {
            content: vec![ContentBlock::Text {
                text: "no result — the Subagent running this tool was torn down \
                       before it could report one, so whether the tool ran is \
                       unknown"
                    .to_string(),
            }],
            details: None,
            is_error: true,
        }
    }
}

/// The stream a tool call reports ITS partial progress to (the bridge's
/// nested calls emit live `tool_execution_update` rows through this).
pub trait ToolEventSink: Send + Sync {
    /// Report one live `tool_execution_update` for one call.
    ///
    /// `tool_call_id` is supplied by the CALLER — per the frozen cross-task
    /// contract it is the PARENT call's id, so the frame merges into the row
    /// the parent's `tool_execution_start` already announced instead of
    /// minting a stray top-level transcript row per nested call.
    fn emit_tool_execution_update(
        &self,
        tool_call_id: String,
        tool_name: String,
        args: Value,
        partial_result: Value,
    );
}

/// The manager's map of pending interactive-request senders.
///
/// Keyed by `"{session_id}/{request_id}"` so the driver-task cleanup can
/// drain all entries for a closing session at once (dropping the senders
/// cancels the spawned waiters). The oneshot carries the response **`result`
/// `Value` verbatim** — no wrapper (for `password`, `{password}`; for
/// `confirm`, `{confirmed}`; for `ask`, the `AskResponsePayload`).
pub type PendingInteractive = Arc<Mutex<HashMap<String, oneshot::Sender<Value>>>>;

/// Build the compound key for a pending interactive request.
pub fn interactive_key(session_id: &str, request_id: &str) -> String {
    format!("{session_id}/{request_id}")
}

/// The key prefix of all pending-interactive keys that belong to `session_id`.
/// Keys are `"{session_id}/{request_id}"`, so the prefix carries the trailing
/// slash: a session id that is a plain prefix of another ("s1" vs "s10")
/// must not drain the other session's requests.
pub fn session_key_prefix(session_id: &str) -> String {
    format!("{session_id}/")
}

/// Whether `name` matches the `#` / `$` mention token grammar (ASCII
/// alphanumeric segments separated by single `-` hyphens, no leading/trailing
/// `-`, non-empty).
///
/// Shared between `skills` (coding) and `mcp` (MCP server picker) so neither
/// depends on the other.
pub fn is_mentionable_name(name: &str) -> bool {
    let mut expect_segment = true;
    for c in name.chars() {
        if c == '-' {
            if expect_segment {
                return false;
            }
            expect_segment = true;
            continue;
        }
        if !c.is_ascii_alphanumeric() {
            return false;
        }
        expect_segment = false;
    }
    !expect_segment
}
