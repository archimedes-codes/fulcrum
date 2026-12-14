//! Core persistence seam (`FulcrumPersistence` and `StoreError`), free of any
//! SQLite driver or desktop-only dependency.

use crate::store_rows::{MessageRow, SessionInfo, SessionRow};

/// The crate-side persistence error (no `rusqlite` in the core dependency graph).
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// An I/O failure — including anything a host's SQLite layer maps here.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// A serialization failure.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

/// The host-implemented persistence seam consumed by [`crate::persist`].
pub trait FulcrumPersistence: Send + Sync {
    fn insert_native_message(
        &self,
        session_id: &str,
        seq: i64,
        role: &str,
        content_json: &str,
    ) -> Result<(), StoreError>;

    fn replace_native_messages(
        &self,
        session_id: &str,
        rows: &[(i64, String, String)],
    ) -> Result<(), StoreError>;

    fn record_session_context_usage(
        &self,
        session_id: &str,
        used: u64,
        window: u64,
    ) -> Result<(), StoreError>;

    fn record_session_cost(&self, session_id: &str, total: f64) -> Result<(), StoreError>;

    fn record_session_todos(&self, session_id: &str, todos: Option<&str>)
        -> Result<(), StoreError>;

    fn session(&self, session_id: &str) -> Result<Option<SessionRow>, StoreError>;

    fn load_native_messages(&self, session_id: &str) -> Result<Vec<String>, StoreError>;

    fn messages_for(&self, session_id: &str) -> Result<Vec<MessageRow>, StoreError>;

    fn session_cost(&self, session_id: &str) -> Result<Option<f64>, StoreError>;

    fn session_todos(&self, session_id: &str) -> Result<Option<String>, StoreError>;

    fn record_session(&self, info: &SessionInfo) -> Result<(), StoreError>;

    fn list_sessions(&self, include_archived: bool) -> Result<Vec<SessionRow>, StoreError>;

    fn set_space_trusted(&self, path: &str, trusted: bool) -> Result<bool, StoreError>;

    fn upsert_space(&self, path: &str, default_trusted: bool) -> Result<(), StoreError>;

    fn record_message(
        &self,
        session_id: &str,
        kind: &str,
        message_key: Option<&str>,
        payload_json: &str,
    ) -> Result<(), StoreError>;

    fn now_ms(&self) -> i64;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_error_renders_its_source_verbatim() {
        let io = StoreError::Io(std::io::Error::other("disk went away"));
        assert_eq!(io.to_string(), "io error: disk went away");
        let json: StoreError = serde_json::from_str::<u32>("not json")
            .expect_err("a parse failure")
            .into();
        assert!(json.to_string().starts_with("json error: "), "got {json}");
    }

    #[test]
    fn store_error_converts_from_both_sources_with_the_question_mark() {
        fn reads() -> Result<(), StoreError> {
            let _ = serde_json::from_str::<serde_json::Value>("{")?;
            Ok(())
        }
        assert!(matches!(reads(), Err(StoreError::Json(_))));
    }
}
