//! Cross-harness context handoff builder.
//!
//! When a user switches a live session from one harness to another (e.g.
//! native Fulcrum → Antigravity ACP, or Antigravity → Fulcrum), each harness
//! owns its own internal memory format. Fulcrum' Supervisor persists the
//! display transcript in SQLite `messages` for every session, so we build a
//! bounded, structured handoff preamble from the recent transcript and prepend
//! it to the first prompt sent to the new backend.

use serde_json::Value;

use crate::storage::MessageRow;

/// Default character budget for a cross-harness handoff preamble.
pub const DEFAULT_HANDOFF_MAX_CHARS: usize = 24_000;

/// Build a bounded handoff preamble from persisted `messages` rows.
///
/// Returns `None` if there is no substantive prior conversation (e.g. an empty
/// session switched before the first user turn).
pub fn build_handoff_preamble(messages: &[MessageRow], max_chars: usize) -> Option<String> {
    if messages.is_empty() || max_chars == 0 {
        return None;
    }

    let mut entries: Vec<String> = Vec::new();
    for row in messages {
        let Ok(payload) = serde_json::from_str::<Value>(&row.payload_json) else {
            continue;
        };
        match row.kind.as_str() {
            "user" => {
                let text = payload
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if !text.is_empty() {
                    entries.push(format!("User: {text}"));
                }
            }
            "agent-text" => {
                let text = payload
                    .get("content")
                    .and_then(|c| c.get("text"))
                    .and_then(Value::as_str)
                    .or_else(|| payload.get("text").and_then(Value::as_str))
                    .unwrap_or("")
                    .trim();
                if !text.is_empty() {
                    entries.push(format!("Assistant: {text}"));
                }
            }
            "tool-call" => {
                let title = payload
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("tool");
                let status = payload
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("completed");
                entries.push(format!("[Tool call: {title} ({status})]"));
            }
            _ => {}
        }
    }

    if entries.is_empty() {
        return None;
    }

    const HEADER: &str = "[Context handoff from previous harness in this Fulcrum session. \
                          Continue the conversation seamlessly without repeating prior work.]\n";
    const TRUNCATED_LINE: &str = "[Earlier turns omitted for length.]\n";
    const FOOTER: &str = "[End of prior context. New user message follows:]\n\n";

    let wrapper_budget = HEADER.len() + TRUNCATED_LINE.len() + 1 + FOOTER.len();
    if max_chars <= wrapper_budget {
        return None;
    }
    let body_budget = max_chars - wrapper_budget;

    // Keep the most recent entries that fit within `body_budget`, truncating an
    // oversized newest entry on a valid UTF-8 char boundary so the total output
    // never exceeds `max_chars`.
    let mut kept: Vec<String> = Vec::new();
    let mut used = 0usize;
    let mut truncated = false;
    for entry in entries.iter().rev() {
        let cost = entry.len() + 2;
        if used + cost > body_budget {
            if kept.is_empty() {
                let slice_budget = body_budget.saturating_sub(5); // room for "...\n\n"
                let mut end = slice_budget.min(entry.len());
                while end > 0 && !entry.is_char_boundary(end) {
                    end -= 1;
                }
                if end > 0 {
                    kept.push(format!("{}...", &entry[..end]));
                }
            }
            truncated = true;
            break;
        }
        kept.push(entry.clone());
        used += cost;
    }
    if kept.is_empty() {
        return None;
    }
    kept.reverse();

    let mut out = String::from(HEADER);
    if truncated {
        out.push_str(TRUNCATED_LINE);
    }
    out.push('\n');
    for line in kept {
        out.push_str(&line);
        out.push_str("\n\n");
    }
    out.push_str(FOOTER);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn mk_row(id: i64, kind: &str, payload: Value) -> MessageRow {
        MessageRow {
            id,
            session_id: "s1".to_string(),
            kind: kind.to_string(),
            message_key: None,
            payload_json: payload.to_string(),
            created_at: 0,
        }
    }

    #[test]
    fn empty_or_thought_only_transcript_returns_none() {
        assert_eq!(build_handoff_preamble(&[], 4000), None);
        let thoughts = vec![mk_row(
            1,
            "agent-thought",
            json!({ "content": { "type": "text", "text": "hmm" } }),
        )];
        assert_eq!(build_handoff_preamble(&thoughts, 4000), None);
    }

    #[test]
    fn formats_user_assistant_and_tool_turns_in_order() {
        let rows = vec![
            mk_row(1, "user", json!({ "text": "Check Cargo.toml" })),
            mk_row(
                2,
                "tool-call",
                json!({ "title": "read_file", "status": "completed" }),
            ),
            mk_row(
                3,
                "agent-text",
                json!({ "content": { "type": "text", "text": "It uses tokio 1." } }),
            ),
        ];
        let preamble = build_handoff_preamble(&rows, 4000).unwrap();
        assert!(preamble.contains("User: Check Cargo.toml"));
        assert!(preamble.contains("[Tool call: read_file (completed)]"));
        assert!(preamble.contains("Assistant: It uses tokio 1."));
        assert!(preamble.ends_with("[End of prior context. New user message follows:]\n\n"));
    }

    #[test]
    fn truncates_oldest_entries_when_over_budget() {
        let rows = vec![
            mk_row(1, "user", json!({ "text": "oldest turn that should drop" })),
            mk_row(
                2,
                "agent-text",
                json!({ "content": { "type": "text", "text": "newest reply" } }),
            ),
        ];
        let preamble = build_handoff_preamble(&rows, 260).unwrap();
        assert!(preamble.len() <= 260);
        assert!(preamble.contains("[Earlier turns omitted for length.]"));
        assert!(preamble.contains("Assistant: newest reply"));
        assert!(!preamble.contains("oldest turn"));

        // An oversized single entry is also truncated strictly within max_chars.
        let huge = vec![mk_row(
            1,
            "agent-text",
            json!({ "content": { "type": "text", "text": "x".repeat(500) } }),
        )];
        let bounded = build_handoff_preamble(&huge, 300).unwrap();
        assert!(bounded.len() <= 300);
        assert!(bounded.contains("..."));
    }
}
