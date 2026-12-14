//! Shared workspace test helpers (`ENV_LOCK`, `env_lock`, `ScratchDir`,
//! `MemoryStore`, `filesystem_root`, `is_incarnation_stamp`).
//!
//! Hosted in `fulcrum-harness-core` behind `#[cfg(any(test, feature = "test-support"))]`
//! so every workspace crate shares the ONE `ENV_LOCK` static (preventing
//! duplicate-lock deadlocks or unsynchronised env mutations across crates).

/// The shared cargo `target/debug` directory for the test currently running,
/// resolved from `current_exe()` so it works identically across workspace
/// members, standalone packages, and custom `--target-dir` paths.
pub fn target_debug_dir() -> std::path::PathBuf {
    let exe = std::env::current_exe()
        .expect("a test binary has a path — this test-only resolver has no production caller");
    exe.parent()
        .and_then(|deps| deps.parent())
        .expect("the test binary lives in target/debug/deps")
        .to_path_buf()
}

/// Append a platform executable suffix (`""` on unix, `".exe"` on Windows).
pub fn exe_file_name(name: &str, suffix: &str) -> String {
    format!("{name}{suffix}")
}

/// Path to a built fixture binary in `target/debug/` carrying the platform
/// `EXE_SUFFIX`.
pub fn fixture_bin(name: &str) -> std::path::PathBuf {
    target_debug_dir().join(exe_file_name(name, std::env::consts::EXE_SUFFIX))
}

/// The single shared lock serializing process-global env-mutation tests.
pub static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Acquire the env-mutation lock (poison-tolerant).
pub fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    std::sync::Mutex::lock(&ENV_LOCK).unwrap_or_else(|p| p.into_inner())
}

/// Is `s` exactly six lowercase hex chars (the ADR 0049 session incarnation stamp)?
pub fn is_incarnation_stamp(s: &str) -> bool {
    let lower_hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    s.len() == 6 && s == s.to_lowercase() && s.bytes().all(lower_hex)
}

/// The broadest canonical root containing `for_path` on the current platform.
pub fn filesystem_root(for_path: &std::path::Path) -> std::path::PathBuf {
    #[cfg(not(windows))]
    {
        let _ = for_path;
        std::path::PathBuf::from("/")
    }
    #[cfg(windows)]
    {
        let mut root = std::path::PathBuf::new();
        for component in for_path.components() {
            match component {
                std::path::Component::Prefix(prefix) => root.push(prefix.as_os_str()),
                std::path::Component::RootDir => {
                    root.push(component.as_os_str());
                    break;
                }
                _ => break,
            }
        }
        assert!(
            !root.as_os_str().is_empty(),
            "`{for_path:?}` is rooted on a drive — a relative path has no root to name"
        );
        root.canonicalize().unwrap_or(root)
    }
}

/// RAII temp directory removed on `Drop`.
pub struct ScratchDir {
    path: std::path::PathBuf,
}

impl ScratchDir {
    pub fn in_dir(base: &std::path::Path, prefix: &str, tag: &str) -> Option<Self> {
        let path = base.join(format!("{prefix}{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).ok()?;
        Some(Self { path })
    }

    pub fn in_env_temp(prefix: &str, tag: &str) -> Self {
        Self::in_dir(&std::env::temp_dir(), prefix, tag)
            .expect("`std::env::temp_dir()` must accept `create_dir_all`")
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn display(&self) -> String {
        self.path.display().to_string()
    }

    pub fn to_path_buf(&self) -> std::path::PathBuf {
        self.path.clone()
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

impl std::ops::Deref for ScratchDir {
    type Target = std::path::Path;
    fn deref(&self) -> &Self::Target {
        &self.path
    }
}

impl AsRef<std::path::Path> for ScratchDir {
    fn as_ref(&self) -> &std::path::Path {
        &self.path
    }
}

/// In-memory [`crate::harness::store::Store`] test double.
#[derive(Default)]
pub struct MemoryStore {
    inner: std::sync::Mutex<MemoryStoreState>,
}

#[derive(Default)]
struct MemoryStoreState {
    transcript: Vec<(String, u64, String, String)>,
    display: Vec<(String, String, String, String)>,
    context_usage: Vec<(String, u64, u64)>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MemoryStoreState> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn display_rows(&self) -> Vec<(String, String, String, String)> {
        self.lock().display.clone()
    }

    pub fn context_usage(&self) -> Vec<(String, u64, u64)> {
        self.lock().context_usage.clone()
    }

    pub fn transcript(&self, session_id: &str) -> Vec<(u64, String, String)> {
        let mut rows: Vec<(u64, String, String)> = self
            .lock()
            .transcript
            .iter()
            .filter(|(sid, _, _, _)| sid == session_id)
            .map(|(_, seq, role, json)| (*seq, role.clone(), json.clone()))
            .collect();
        rows.sort_by_key(|(seq, _, _)| *seq);
        rows
    }
}

impl crate::harness::store::Store for MemoryStore {
    fn insert_message(
        &self,
        session_id: &str,
        seq: u64,
        role: &str,
        content_json: &str,
    ) -> Result<(), crate::seams::StoreError> {
        let mut st = self.lock();
        st.transcript
            .retain(|(sid, s, _, _)| !(sid == session_id && *s == seq));
        st.transcript.push((
            session_id.to_string(),
            seq,
            role.to_string(),
            content_json.to_string(),
        ));
        Ok(())
    }

    fn load_messages(
        &self,
        session_id: &str,
    ) -> Result<Vec<crate::provider_types::ChatMessage>, crate::seams::StoreError> {
        let rows = self.transcript(session_id);
        rows.into_iter()
            .map(|(_, _, json)| serde_json::from_str(&json).map_err(crate::seams::StoreError::Json))
            .collect()
    }

    fn clear_messages(&self, session_id: &str) -> Result<(), crate::seams::StoreError> {
        self.lock()
            .transcript
            .retain(|(sid, _, _, _)| sid != session_id);
        Ok(())
    }

    fn replace_messages(
        &self,
        session_id: &str,
        rows: &[(u64, String, String)],
    ) -> Result<(), crate::seams::StoreError> {
        let mut st = self.lock();
        st.transcript.retain(|(sid, _, _, _)| sid != session_id);
        for (seq, role, content_json) in rows {
            st.transcript.push((
                session_id.to_string(),
                *seq,
                role.clone(),
                content_json.clone(),
            ));
        }
        Ok(())
    }

    fn persist_display(
        &self,
        session_id: &str,
        rows: &[crate::store_rows::DisplayRow],
    ) -> Result<(), crate::seams::StoreError> {
        let mut st = self.lock();
        for row in rows {
            st.display.push((
                session_id.to_string(),
                row.kind.clone(),
                row.message_key.clone(),
                row.payload_json.to_string(),
            ));
        }
        Ok(())
    }

    fn record_context_usage(
        &self,
        session_id: &str,
        used: u64,
        window: u64,
    ) -> Result<(), crate::seams::StoreError> {
        let mut st = self.lock();
        st.context_usage.retain(|(sid, _, _)| sid != session_id);
        st.context_usage
            .push((session_id.to_string(), used, window));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::store::Store;
    use crate::store_rows::DisplayRow;

    #[test]
    fn the_crate_stamp_shape_rejects_everything_a_radix_parse_admits() {
        for ok in ["a3f9c1", "000000", "ffffff", "dead01"] {
            assert!(is_incarnation_stamp(ok), "{ok} is a stamp");
        }
        for bad in [
            "A3F9C1", "+a3f9c1", "a3f9c", "a3f9c10", "abcdefg", "", "system", "retrac",
        ] {
            assert!(!is_incarnation_stamp(bad), "{bad} is NOT a stamp");
        }
    }

    #[test]
    fn a_scratch_dir_is_gone_when_its_owner_is_dropped() {
        let guard = ScratchDir::in_env_temp("fc-guard-", "drop");
        assert!(guard.path().is_dir());
        let captured = guard.to_path_buf();
        drop(guard);
        assert!(!captured.exists());
    }

    #[test]
    fn in_dir_reports_none_when_the_base_cannot_accept_it() {
        let blocker = ScratchDir::in_env_temp("fc-guard-", "blocker");
        let not_a_dir = blocker.path().join("a-file");
        std::fs::write(&not_a_dir, b"x").unwrap();
        assert!(ScratchDir::in_dir(&not_a_dir, "fc-guard-", "unwritable").is_none());

        let base = ScratchDir::in_env_temp("fc-guard-", "base");
        let inner = ScratchDir::in_dir(base.path(), "fc-guard-", "inside").expect("writable base");
        assert!(inner.path().starts_with(base.path()));
        assert_eq!(inner.display(), inner.path().display().to_string());
    }

    #[test]
    fn the_memory_store_is_not_a_noop_store() {
        let store = MemoryStore::new();
        store
            .insert_message("s1", 0, "user", r#"{"role":"user","content":"hi"}"#)
            .unwrap();
        store
            .insert_message(
                "s1",
                1,
                "assistant",
                r#"{"role":"assistant","content":"yo"}"#,
            )
            .unwrap();
        let loaded = store.load_messages("s1").expect("both rows parse");
        assert_eq!(loaded.len(), 2);

        store
            .persist_display(
                "s1",
                &[DisplayRow {
                    kind: "agent-text".to_string(),
                    message_key: "m1".to_string(),
                    payload_json: serde_json::json!({ "text": "Hello" }),
                    created_at: 1,
                }],
            )
            .unwrap();
        assert_eq!(store.display_rows().len(), 1);

        store
            .replace_messages(
                "s1",
                &[(
                    0,
                    "system".to_string(),
                    r#"{"role":"system","content":"s"}"#.to_string(),
                )],
            )
            .unwrap();
        assert_eq!(store.load_messages("s1").unwrap().len(), 1);

        store.clear_messages("s1").unwrap();
        assert!(store.load_messages("s1").unwrap().is_empty());
        assert_eq!(store.display_rows().len(), 1);
    }

    #[test]
    fn a_repeated_seq_collapses_to_one_row() {
        let store = MemoryStore::new();
        for _ in 0..3 {
            store
                .insert_message("s1", 0, "user", r#"{"role":"user","content":"hi"}"#)
                .unwrap();
        }
        assert_eq!(store.transcript("s1").len(), 1);
    }
}
