//! The desktop-side todo store (Phase 2, Task 1): the `todo_update`
//! bridge method (the suite's `manage_todo_list`) is serviced by the
//! desktop — this is the shared store it writes to and reads from.
//!
//! One `Arc<TodoStore>` per `SessionDriver` (the main `SessionManager`
//! and the `SubagentSessionManager` each get their OWN store, mirroring
//! how `pending_bridge` is split across the two managers); the inner
//! map is keyed by the listener's session id so it also covers
//! subagent sessions.
//!
//! The wire casing is snake_case (`pending` / `in_progress` /
//! `completed` — the suite's `StringEnum(["pending","in_progress",
//! "completed"])`, `packages/todo/src/tool.ts`); an absent
//! `description` is OMITTED (not `null`) — the suite's `description?:
//! string` wire shape.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::core_tool::{CoreToolEntry, CoreToolExecutor, ScriptAccess, ToolContext};
use crate::core_types::{ContentBlock, ToolResult};
use crate::events::EventSink;
use crate::provider_types::ToolSpec;

/// A todo item's status (the wire casing is snake_case — the suite's
/// `StringEnum(["pending", "in_progress", "completed"])`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TodoStatus {
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "in_progress")]
    InProgress,
    #[serde(rename = "completed")]
    Completed,
}

/// One todo item (the suite's `TodoItem` wire shape: `content`,
/// `status`, and an OPTIONAL `description` — omitted, not `null`,
/// when absent, matching the TS `description?: string`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoItem {
    pub content: String,
    pub status: TodoStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// The shared todo store: one `Arc<TodoStore>` per `SessionDriver`
/// (the main `SessionManager` and the `SubagentSessionManager` each
/// get their OWN store, mirroring how `pending_bridge` is split
/// across the two managers); the inner map is keyed by the
/// listener's session id so it also covers subagent sessions.
///
/// `set` REPLACES the whole list (the tool's `write` is "replace
/// entire todo list") and returns the stored list; `get` returns a
/// clone (an empty `Vec` when absent).
pub struct TodoStore {
    inner: Mutex<HashMap<String, Vec<TodoItem>>>,
}

impl TodoStore {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
        }
    }

    /// Replace the session's todo list (the tool's `write`) and return
    /// the stored list.
    pub fn set(&self, session_id: &str, items: Vec<TodoItem>) -> Vec<TodoItem> {
        let mut map = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        map.insert(session_id.to_string(), items.clone());
        items
    }

    /// The session's todo list (a clone; an empty `Vec` when absent).
    pub fn get(&self, session_id: &str) -> Vec<TodoItem> {
        self.inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(session_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Remove the session's todo list (session teardown — a resumed
    /// session must not read the previous incarnation's todos, and the
    /// map must not grow one entry per session forever).
    pub fn remove(&self, session_id: &str) {
        self.inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(session_id);
    }
}

impl Default for TodoStore {
    fn default() -> Self {
        Self::new()
    }
}

/// The `manage_todo_list` tool schema (shared by mobile and desktop).
pub fn manage_todo_list_spec() -> ToolSpec {
    ToolSpec {
        name: "manage_todo_list".into(),
        description: "Manage a structured todo list (write / read).".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "operation": { "type": "string", "enum": ["write", "read"] },
                "todoList": { "type": "array" }
            },
            "required": ["operation"]
        }),
    }
}

/// The `todo_update` core (method-aware — the host answers it in-process):
/// apply `read` / `write` to the shared [`TodoStore`] and emit an
/// `interactive-event` (`todos_update`).
#[allow(clippy::too_many_arguments)]
pub async fn todo_apply(
    store: &TodoStore,
    sid: &str,
    source: &str,
    params: &Value,
    sink: &Arc<dyn EventSink>,
    cancel: &CancellationToken,
) -> ToolResult {
    let operation = params
        .get("operation")
        .and_then(Value::as_str)
        .unwrap_or("");

    if cancel.is_cancelled() {
        return ToolResult {
            content: vec![],
            details: None,
            is_error: true,
        };
    }

    if operation == "read" {
        let todos = store.get(sid);
        let text = if todos.is_empty() {
            "No todos. Use write operation to create a todo list.".to_string()
        } else {
            serde_json::to_string_pretty(&todos).unwrap_or_default()
        };
        return ToolResult {
            content: vec![ContentBlock::Text { text }],
            details: Some(json!({ "operation": "read", "todos": todos })),
            is_error: false,
        };
    }
    match params.get("todoList").and_then(Value::as_array) {
        None => {
            let current = store.get(sid);
            ToolResult {
                content: vec![ContentBlock::Text {
                    text: "Error: todoList is required for write operation.".to_string(),
                }],
                details: Some(
                    json!({ "operation": "write", "todos": current, "error": "todoList required" }),
                ),
                is_error: true,
            }
        }
        Some(arr) => {
            let valid_statuses = ["pending", "in_progress", "completed"];
            let mut errors: Vec<String> = Vec::new();
            let mut items: Vec<TodoItem> = Vec::new();
            for (i, item) in arr.iter().enumerate() {
                let prefix = format!("Item {}", i + 1);
                if item.is_null() {
                    errors.push(format!("{prefix}: undefined item"));
                    continue;
                }
                let content = item.get("content").and_then(Value::as_str);
                let status = item.get("status").and_then(Value::as_str);
                if content.is_none_or(|c| c.trim().is_empty()) {
                    errors.push(format!("{prefix}: missing or invalid 'content'"));
                }
                if !status.is_some_and(|s| valid_statuses.contains(&s)) {
                    errors.push(format!(
                        "{prefix}: 'status' must be one of: pending, in_progress, completed"
                    ));
                }
                if item.get("description").is_some()
                    && item.get("description").and_then(Value::as_str).is_none()
                {
                    errors.push(format!("{prefix}: 'description' must be a string"));
                }
                if let (Some(content), Some(status)) = (content, status) {
                    items.push(TodoItem {
                        content: content.to_string(),
                        status: match status {
                            "pending" => TodoStatus::Pending,
                            "in_progress" => TodoStatus::InProgress,
                            _ => TodoStatus::Completed,
                        },
                        description: item
                            .get("description")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                    });
                }
            }
            if !errors.is_empty() {
                let text = format!(
                    "Validation failed:\n{}",
                    errors
                        .iter()
                        .map(|e| format!("  - {e}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                );
                let current = store.get(sid);
                ToolResult {
                    content: vec![ContentBlock::Text { text }],
                    details: Some(
                        json!({ "operation": "write", "todos": current, "error": errors.join("; ") }),
                    ),
                    is_error: true,
                }
            } else {
                let stored = store.set(sid, items.clone());
                sink.emit(
                    "interactive-event",
                    json!({
                        "sessionId": sid,
                        "seq": 0,
                        "event": "todos_update",
                        "payload": { "source": source, "todos": stored }
                    }),
                );
                let completed = stored
                    .iter()
                    .filter(|t| t.status == TodoStatus::Completed)
                    .count();
                let total = stored.len();
                let mut message = format!(
                    "Todos have been modified all. {completed}/{total} completed. Ensure that you continue to use the todo list to track your progress. Please proceed with the current tasks if applicable."
                );
                if stored.len() < 3 {
                    message.push_str(
                        "\n\nWarning: Small todo list (<3 items). This task might not need a todo list.",
                    );
                }
                ToolResult {
                    content: vec![ContentBlock::Text { text: message }],
                    details: Some(json!({ "operation": "write", "todos": stored })),
                    is_error: false,
                }
            }
        }
    }
}

struct ManageTodoListExecutor {
    store: Arc<TodoStore>,
    session_id: String,
    source: String,
    sink: Arc<dyn EventSink>,
    session_cancel: CancellationToken,
}

impl CoreToolExecutor for ManageTodoListExecutor {
    fn execute(
        &self,
        ctx: &ToolContext,
        params: Value,
    ) -> Pin<Box<dyn Future<Output = ToolResult> + Send>> {
        let store = Arc::clone(&self.store);
        let sid = self.session_id.clone();
        let source = self.source.clone();
        let sink = Arc::clone(&self.sink);
        let session_cancel = self.session_cancel.clone();
        let turn_cancel = ctx.cancel.clone();
        Box::pin(async move {
            tokio::select! {
                r = todo_apply(&store, &sid, &source, &params, &sink, &session_cancel) => r,
                _ = turn_cancel.cancelled() => crate::core_tool::cancelled_tool_result(),
            }
        })
    }
}

/// Opt-in [`CoreToolEntry`] builder for `manage_todo_list` (for mobile /
/// embedded hosts using `CoreAgentLoop`).
pub fn manage_todo_list_tool(
    store: Arc<TodoStore>,
    session_id: impl Into<String>,
    sink: Arc<dyn EventSink>,
    session_cancel: CancellationToken,
) -> CoreToolEntry {
    CoreToolEntry::new(
        manage_todo_list_spec(),
        Arc::new(ManageTodoListExecutor {
            store,
            session_id: session_id.into(),
            source: "native".to_string(),
            sink,
            session_cancel,
        }),
        ScriptAccess::Excluded("interactive"),
    )
}

#[cfg(test)]
mod tests {
    use super::{TodoItem, TodoStatus, TodoStore};

    #[test]
    fn set_then_get_round_trips() {
        let store = TodoStore::new();
        let items = vec![
            TodoItem {
                content: "Fix the auth middleware".to_string(),
                status: TodoStatus::InProgress,
                description: Some("src/auth.rs".to_string()),
            },
            TodoItem {
                content: "Write the tests".to_string(),
                status: TodoStatus::Pending,
                description: None,
            },
        ];
        let stored = store.set("s1", items.clone());
        assert_eq!(stored, items, "set returns the stored list");
        assert_eq!(
            store.get("s1"),
            items,
            "get returns a clone of the stored list"
        );
    }

    #[test]
    fn set_replaces_not_appends() {
        let store = TodoStore::new();
        store.set(
            "s1",
            vec![TodoItem {
                content: "old".to_string(),
                status: TodoStatus::Completed,
                description: None,
            }],
        );
        store.set(
            "s1",
            vec![TodoItem {
                content: "new".to_string(),
                status: TodoStatus::Pending,
                description: None,
            }],
        );
        let items = store.get("s1");
        assert_eq!(
            items.len(),
            1,
            "set replaces the whole list (the tool's `write` is replace)"
        );
        assert_eq!(items[0].content, "new");
    }

    #[test]
    fn get_on_an_unknown_session_is_empty() {
        let store = TodoStore::new();
        assert!(store.get("nope").is_empty());
    }

    #[test]
    fn the_serde_casing_is_snake_case() {
        let item = TodoItem {
            content: "x".to_string(),
            status: TodoStatus::InProgress,
            description: None,
        };
        let json = serde_json::to_value(&item).unwrap();
        assert_eq!(json["content"], "x");
        assert_eq!(json["status"], "in_progress");
        assert!(
            json.get("description").is_none(),
            "an absent description is OMITTED, not null (the suite's `description?`)"
        );
        let item = TodoItem {
            content: "x".to_string(),
            status: TodoStatus::Pending,
            description: Some("d".to_string()),
        };
        let json = serde_json::to_value(&item).unwrap();
        assert_eq!(json["description"], "d");

        // Deserialization accepts the wire casing.
        let parsed: TodoItem =
            serde_json::from_str(r#"{"content":"x","status":"completed"}"#).unwrap();
        assert_eq!(parsed.status, TodoStatus::Completed);
    }

    #[test]
    fn two_sessions_are_independent() {
        let store = TodoStore::new();
        store.set(
            "a",
            vec![TodoItem {
                content: "a".to_string(),
                status: TodoStatus::Pending,
                description: None,
            }],
        );
        store.set(
            "b",
            vec![TodoItem {
                content: "b".to_string(),
                status: TodoStatus::Completed,
                description: None,
            }],
        );
        assert_eq!(store.get("a").len(), 1);
        assert_eq!(store.get("a")[0].content, "a");
        assert_eq!(store.get("b")[0].content, "b");
    }

    #[test]
    fn remove_drops_the_session_entry() {
        // Session teardown: the entry is removed (a resumed session must
        // not read the previous incarnation's todos, and the map must not
        // grow one entry per session forever).
        let store = TodoStore::new();
        store.set(
            "a",
            vec![TodoItem {
                content: "a".to_string(),
                status: TodoStatus::Pending,
                description: None,
            }],
        );
        store.remove("a");
        assert!(store.get("a").is_empty(), "remove drops the entry");
        // A `remove` on an unknown session is a no-op (no panic).
        store.remove("nope");
        // Removing one session does not touch the others.
        store.set(
            "b",
            vec![TodoItem {
                content: "b".to_string(),
                status: TodoStatus::Pending,
                description: None,
            }],
        );
        store.remove("a");
        assert_eq!(store.get("b").len(), 1);
    }
}
