//! Persistent per-Space Scratchpad sessions.
//!
//! A Scratchpad session runs inside the active Space's `cwd` with the full coding
//! toolset, is isolated from the Spaces sidebar and recency queries via the
//! `scratchpad_sessions` marker, and SURVIVES AN APP RESTART: the next entry into
//! the Space re-attaches the stored session rather than minting a new one, and
//! rewrites its seq-0 system prompt so the model reads today's skills and rules
//! rather than the ones frozen at first start. Clear deletes the rows; calling
//! [`SessionManager::promote_scratchpad_session`] removes the marker row and
//! upserts the Space so the live session seamlessly becomes a normal persistent,
//! listed coding session.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// How long a Clear waits for a still-attached Worker to exit before deleting
/// anyway. The same figure and the same rationale as `rewind.rs`'s
/// `REWIND_WORKER_EXIT_TIMEOUT`: the delete must not block behind a Worker that is
/// not going to exit, and a timeout is not an error — the `flush_batched` that
/// follows is what makes the delete safe regardless.
const WORKER_EXIT_TIMEOUT: Duration = Duration::from_secs(3);

use crate::agent::harness::{
    build_main_prompt, tool_specs, ChatMessage, ChatRole, MessageContent, PromptContext,
    SessionStore,
};
use crate::agent::host_tools::host_tool_specs;
use crate::config::load_settings;
use crate::storage::Db;

use super::overrides::SessionStartOverrides;
use super::{EventSink, SessionError, SessionInfo, SessionManager};

/// Builds the full system prompt for a per-Space Scratchpad session
/// by constructing the standard main prompt (`<tools>`, `<rules>`, project
/// `AGENTS.md`/`CLAUDE.md`, and discovered `<skills>`) and appending the
/// Scratchpad guidance section.
pub(crate) fn build_scratchpad_system_prompt(cwd: &Path, enabled_tools: &[String]) -> String {
    let agent_dir = crate::skills::home_dir()
        .map(|h| h.join(".pi/agent"))
        .unwrap_or_default();
    let skills = crate::skills::discover_skills(Some(cwd));
    let mut specs = tool_specs();
    specs.extend(host_tool_specs());
    if !enabled_tools.is_empty() {
        specs.retain(|spec| enabled_tools.iter().any(|name| name == &spec.name));
    }
    let mut prompt = build_main_prompt(&PromptContext {
        cwd,
        agent_dir: &agent_dir,
        tools: &specs,
        skills: &skills,
    });
    let _ = write!(
        prompt,
        "\n\n<scratchpad>\n\
         You are in a Scratchpad — a persistent session inside this Space.\n\
         \n\
         Important context:\n\
         - This conversation IS stored and survives an app restart. It is NOT listed \
         in the session history, so it is only reachable from this Space's Scratchpad.\n\
         - You have full access to this Space's tools to explore, answer questions, run checks, \
         brainstorm, and prototype freely.\n\
         - If the user asks for substantial file writes, code edits, or multi-step implementation \
         work, briefly ask whether they would like to promote this Scratchpad into a durable, \
         listed, findable, titled Session (using the \"Save Session\" button) or create a Task \
         card instead, unless they explicitly want to keep working right here in the \
         Scratchpad.\n\
         \n\
         Active Space path: {}\n\
         </scratchpad>",
        cwd.display()
    );
    prompt
}

/// Rebuild the stored seq-0 system row for a re-attached Scratchpad so the
/// model reads TODAY's prompt, not the one frozen at first start.
///
/// The prompt is built FRESH by [`build_scratchpad_system_prompt`], which rebuilds
/// `<skills>`, `<rules>` and the project instructions from disk on every call — so
/// a session started last week and re-attached today picks up today's skills, not
/// last week's. Four contents go stale that way and one call covers all of them.
///
/// Read-modify-write through TYPED serde, never hand-written JSON: the row is
/// parsed as a [`ChatMessage`], only its `content` is replaced, and it is
/// re-serialized. That is byte-safe because `ChatMessage` carries no struct-level
/// serde attributes, so field order is declaration order and a System row is
/// exactly `{"role":"system","content":"…"}` (`tool_call_id` / `tool_calls` are
/// `skip_serializing_if = "Option::is_none"`).
///
/// `&Arc<Db>`, NOT `&Db`: `SessionStore::new` takes an `Arc<Db>`
/// (`agent/harness/store.rs:145-147`) and `driver.db` already IS an
/// `Option<Arc<Db>>`, so `db.clone()` on a `&Arc<Db>` yields the `Arc` the
/// constructor wants. Taking `&Db` makes that `clone` a type error.
///
/// NEVER appends a second System row. `insert_native_message` is an upsert on
/// `(session_id, seq)`, so this is a call with `seq = 0` and the row count is
/// unchanged; its `DO UPDATE SET` touches only `content_json, created_at`, so the
/// `role` column stays `"system"` and `rewind_session_messages`' `role != 'system'`
/// guard keeps protecting the row. Appending instead would break three things at
/// once: `persist_system_message` refuses when `messages.len() != 1`,
/// `system_text()` would join both rows and send two prompts, and compaction's
/// system-head detection would pick the wrong one.
fn refresh_system_row_with_prompt(
    db: &Arc<Db>,
    session_id: &str,
    prompt: String,
) -> Result<(), SessionError> {
    let rows = db
        .load_native_messages(session_id)
        .map_err(|e| SessionError::Io(format!("load transcript for seq-0 refresh: {e}")))?;
    if rows.is_empty() {
        return Ok(());
    }
    let mut first: ChatMessage =
        serde_json::from_str(&rows[0]).map_err(|e| SessionError::Command {
            error: format!(
                "session `{session_id}`'s stored seq-0 system row is not a valid message, so \
                 the seq-0 refresh ABORTS the re-attach instead of resuming on a stale prompt: \
                 {e} — clearing the Scratchpad gets you going again and starts a NEW transcript"
            ),
        })?;
    if first.role != ChatRole::System {
        return Ok(());
    }
    first.content = MessageContent::Text(prompt);
    let json = serde_json::to_string(&first)
        .map_err(|e| SessionError::Io(format!("serialize the refreshed seq-0 row: {e}")))?;
    SessionStore::new(db.clone())
        .insert_message(session_id, 0, "system", &json)
        .map_err(|e| SessionError::Io(format!("write the refreshed seq-0 row: {e}")))?;
    Ok(())
}

fn refresh_scratchpad_system_row(
    db: &Arc<Db>,
    session_id: &str,
    cwd: &Path,
    enabled_tools: &[String],
) -> Result<(), SessionError> {
    refresh_system_row_with_prompt(
        db,
        session_id,
        build_scratchpad_system_prompt(cwd, enabled_tools),
    )
}

impl SessionManager {
    /// Attach the Space's existing Scratchpad session if it has one, else start a
    /// fresh one. The single entry point the UI's `ensureSession` calls.
    ///
    /// THE SINK IS THE REASON THIS IS ONE FUNCTION AND NOT TWO. A Worker frame with
    /// no `sink` is a frame nobody sees, and the resume below streams through the
    /// `sink` it is handed — so a re-attach reached through a SECOND entry point
    /// would have to thread the sink again, and the one that forgot would produce a
    /// session that runs and reports nothing. [`Self::resume_scratchpad_session`]
    /// is therefore `pub(crate)` with exactly this caller.
    pub async fn start_scratchpad_session(
        &self,
        space_path: PathBuf,
        sink: &Arc<dyn EventSink>,
    ) -> Result<SessionInfo, SessionError> {
        let db = self.driver.db.clone().ok_or_else(|| {
            SessionError::Io("Scratchpad requires an attached database".to_string())
        })?;
        let space_key = db
            .list_scratchpad_sessions(
                space_path
                    .to_str()
                    .ok_or_else(|| SessionError::Io("Space path is not valid UTF-8".into()))?,
            )
            .map_err(|e| SessionError::Io(format!("list scratchpad sessions: {e}")))?;

        // ATTACH, ELSE START. The first id is the newest for the Space
        // (`list_scratchpad_sessions`' `created_at DESC`), and the `sessions` row
        // is checked because a MARKER can outlive its session: `delete_session`
        // cascades to `scratchpad_sessions`, but a Space deleted and later
        // recreated at the SAME canonical path leaves an orphan marker no cascade
        // can reach. `resume_worker_session` refuses an id with no stored row, so
        // falling through to a fresh start is the only correct answer — and the
        // orphan marker is cleaned by the cap below, which deletes every OTHER id
        // for the Space.
        if let Some(existing) = space_key.first() {
            let resumable = db
                .session(existing)
                .map_err(|e| SessionError::Io(format!("read scratchpad session row: {e}")))?
                .is_some();
            if resumable {
                return self.resume_scratchpad_session(existing, sink).await;
            }
        }

        let cwd = std::fs::canonicalize(&space_path).map_err(|_| SessionError::FolderMissing {
            path: space_path.display().to_string(),
        })?;
        let cwd_str = cwd.display().to_string();
        let settings = load_settings(&self.config_dir);
        let prompt = build_scratchpad_system_prompt(&cwd, &settings.enabled_tools);
        let overrides = SessionStartOverrides {
            system_prompt: Some(prompt),
            ..SessionStartOverrides::default_main()
        };
        let info = self
            .establish_worker_session(cwd, None, overrides, sink)
            .await?;

        // THE HAND-OVER: the new session's marker AND the eviction of the Space's
        // other MARKED sessions, in ONE transaction. Two defects close together, and
        // neither half alone is enough — see `Db::claim_scratchpad_session`.
        //
        // WHY NOT BEFORE `establish_worker_session`: it mints the id itself
        // (`agent/session/mod.rs:1520-1524`) and never shows it to the caller, so
        // there is no id to write a marker for until it returns. The window that
        // leaves is real but HARMLESS in both directions now: the session that
        // exists without a marker is one THIS call is creating, and the eviction
        // cannot reach a marker-less id — so nothing a call creates can be destroyed
        // by the next one.
        //
        // THE CAP COUNTS `scratchpad_sessions` MARKERS, and a PROMOTED session is not
        // one: `promote_scratchpad_session` deletes the marker row, so a promoted
        // transcript is invisible to `list_scratchpad_sessions` and is outside the cap
        // BY DESIGN. That is correct rather than a leak — a promoted session is a
        // normal listed Session, governed by normal retention.
        let session_id = info.session_id.clone();
        let batched = self.batched_decorator();
        tauri::async_runtime::spawn_blocking(move || -> Result<(), SessionError> {
            // FLUSH FIRST, AND THE WHOLE BUFFER. The claim deletes the previous
            // session's rows, so a buffered row for it landing afterwards would
            // resurrect them — the ordering `commands/history.rs`'s
            // `delete_session_core` states. It is `flush()` and NOT
            // `flush_session(session_id)` because the buffer is keyed by the id the
            // persister was handed: a CHILD's rows sit under the CHILD's id, so a
            // per-session flush drains nothing for them while looking like it did.
            // It is a separate autocommit statement and may NOT go inside the
            // claim's transaction, which writes through this same connection.
            if let Some(batched) = &batched {
                if let Err(e) = batched.flush() {
                    crate::agent::debuglog::log(&format!(
                        "scratchpad fresh start for {cwd_str}: batching flush FAILED — the \
                         evicted transcript's buffered rows may land after its delete: {e}"
                    ));
                }
            }
            match db.claim_scratchpad_session(&session_id, &cwd_str) {
                Ok(evicted) => {
                    for orphan in evicted {
                        crate::agent::debuglog::log(&format!(
                            "scratchpad cap: evicted the previous session {orphan} for this \
                             Space — ONE transcript per Space, and a re-attach re-attaches the \
                             same id"
                        ));
                    }
                    Ok(())
                }
                // A failed hand-over is LOGGED, not returned — the same swallow policy
                // `delete_session_core` uses. The session IS established at this point
                // and IS returned to the caller either way, so failing here would
                // report a start that happened as a failure, and would strand the
                // Space with N > 1 transcripts on an error path instead of on the
                // age-bound sweep that reaches the rows later.
                Err(e) => {
                    crate::agent::debuglog::log(&format!(
                        "scratchpad cap: claiming {session_id} for {cwd_str} FAILED — the \
                         Space briefly holds two transcripts and the age-bound sweep reaches \
                         the surplus later: {e}"
                    ));
                    Ok(())
                }
            }
        })
        .await
        .map_err(|join| SessionError::Io(join.to_string()))??;

        Ok(info)
    }

    /// Re-attach a stored Scratchpad session, re-applying the Scratchpad overrides
    /// on `StartMode::Resume`.
    ///
    /// `pub(crate)`, NOT `pub`, and it is NOT a Tauri command: [`Self::
    /// start_scratchpad_session`] is the only caller, and the sink it hands down is
    /// the one that sink was already given (see there). A second wire name for this
    /// verb would invite a caller that skips the fresh-start fallback.
    ///
    /// Refuses any session not recorded in `scratchpad_sessions`.
    pub(crate) async fn resume_scratchpad_session(
        &self,
        session_id: &str,
        sink: &Arc<dyn EventSink>,
    ) -> Result<SessionInfo, SessionError> {
        let db = self.driver.db.clone().ok_or_else(|| {
            SessionError::Io("Scratchpad requires an attached database".to_string())
        })?;
        let id = session_id.to_string();
        let db_for_lookup = db.clone();
        let space_path = tauri::async_runtime::spawn_blocking(move || {
            db_for_lookup
                .scratchpad_session_space(&id)
                .map_err(|e| SessionError::Io(format!("read scratchpad session: {e}")))
        })
        .await
        .map_err(|join| SessionError::Io(join.to_string()))??
        .ok_or_else(|| SessionError::Command {
            error: format!(
                "session `{session_id}` is not a Scratchpad session and cannot be resumed \
                 in the Scratchpad — resume it as a coding session"
            ),
        })?;
        let cwd = std::fs::canonicalize(&space_path).map_err(|_| SessionError::FolderMissing {
            path: space_path.clone(),
        })?;
        let settings = load_settings(&self.config_dir);

        // ORDERING, NOT OVERWRITE. `insert_native_message` is NOT batched (a direct
        // `conn.lock().execute`), so the refresh's own seq-0 write can never be
        // buffered and lost. What the flush prevents is a BUFFERED ROW FOR THE SAME
        // SESSION landing after the read-modify-write below, which is exactly what
        // `rewind.rs` guards before its own rewrite. It is a no-op with no
        // persister attached, so it is safe unconditionally — and for that reason
        // it has no unit-test surface: a test with no persister exercises nothing.
        // The refresh's test covers the WRITE; this is a runtime-ordering guard.
        self.flush_batched(session_id, "scratchpad-resume");

        refresh_scratchpad_system_row(&db, session_id, &cwd, &settings.enabled_tools)?;

        // `system_prompt: None` is the repo's stated convention on a RESUME (the
        // transcript carries the system prompt at seq 0, and step 5 above just
        // rewrote it — `resume_task_assistant_session` does the same). Re-sending
        // one here would put a SECOND prompt in front of the model.
        let overrides = SessionStartOverrides {
            system_prompt: None,
            ..SessionStartOverrides::default_main()
        };
        // `resume_worker_session`, NOT `resume_native_session`: the latter is
        // private, takes NO overrides and hard-codes `default_main()`, which would
        // silently undo `skip_upsert_space: true` and register the Space's `cwd`
        // as a Space from the resume side.
        self.resume_worker_session(session_id, cwd, overrides, sink)
            .await
    }

    /// Close a live Scratchpad session and delete its DB rows.
    ///
    /// THE ORDER IS THE FIX. `close_session` ends at `let _ = wm.detach(session_id);`,
    /// and `detach_worker` `tokio::spawn`s the reap WITHOUT `close_session` awaiting
    /// it — so buffered rows could land AFTER the delete and resurrect the session.
    /// `rewind.rs` answers the same race by awaiting the handle's `exited()` under a
    /// timeout, and this does the same; the `flush_batched` before the delete is the
    /// belt to that brace, and it is what `rewind.rs` does too.
    pub async fn clear_scratchpad_session(&self, session_id: &str) -> Result<(), SessionError> {
        if let Some(wm) = self.worker_manager.get().cloned() {
            // The `detach` inside `close_session` has ALREADY removed the registry
            // entry, so `handle_for` misses here and the await is skipped — which is
            // exactly why the `flush_batched` below is load-bearing rather than
            // decorative. The await is spelled out for the shape where a Worker is
            // still attached (a `close_session` that failed before its `detach`),
            // and it matches `rewind.rs:84-86` line for line.
            if let Some(handle) = wm.handle_for(session_id) {
                let _ = tokio::time::timeout(WORKER_EXIT_TIMEOUT, handle.exited()).await;
            }
        }
        let _ = self.close_session(session_id).await;
        if let Some(db) = self.driver.db.clone() {
            // THE WHOLE BUFFER, and not `flush_batched(session_id)`. The prune below
            // selects the parent's CLOSED children, and a still-emitting child is not
            // closed — so it survives the prune and `delete_session` then cascades the
            // parent's rows before its flush runs. `batching.rs`'s `flush_session`
            // drains ONE map entry and the buffer is keyed by the id the persister was
            // handed (`batching.rs:1189-1197`), so a CHILD's rows are never drained
            // and land after the parent's delete → `messages.parent_session_id`
            // dangling. `commands/history.rs:234-238` states the same rule for the
            // archive trigger: "a per-session flush would drain nothing for the
            // children while looking like it did".
            let batched = self.batched_decorator();
            let id = session_id.to_string();
            tauri::async_runtime::spawn_blocking(move || -> Result<(), SessionError> {
                Self::delete_scratchpad_session_rows(&db, &batched, &id)
            })
            .await
            .map_err(|join| SessionError::Io(join.to_string()))??;
        }
        Ok(())
    }

    /// THE BATCHING DECORATOR, if one is attached. `flush_batched` is per-session and
    /// the delete paths need the WHOLE buffer, which the trait does not carry — so
    /// this reaches the decorator directly, the way `commands/history.rs:183` reaches
    /// it from managed state. `None` on a manager that never attached a `Db` (every
    /// bare-manager test), where there is nothing buffered and every flush is a no-op.
    pub(crate) fn batched_decorator(&self) -> Option<Arc<crate::storage::BatchingPersistence>> {
        self.batched.get().cloned()
    }

    /// The delete sequence BOTH Scratchpad delete paths share, in the order
    /// `commands/history.rs::delete_session_core` uses: **WHOLE-BUFFER `flush()` →
    /// prune → `delete_session`**.
    ///
    /// THE PLAN PRESCRIBED A DIFFERENT SHAPE AND THE PLAN WAS WRONG.
    /// `docs/roadmap/plan.md:439-441` prescribes the per-session form
    /// (`self.flush_batched(session_id, …)`) and then cites `delete_session_core` two
    /// lines later as the model — the two cannot both be satisfied, because
    /// `delete_session_core` flushes the WHOLE buffer precisely because a per-session
    /// flush "would drain nothing for the children while looking like it did"
    /// (`commands/history.rs:234-238`). Do not re-cite the plan.
    ///
    /// The prune is not optional and this is why. `ON DELETE CASCADE` destroys the
    /// PARENT's rows — including the ones that NAME its children — while the
    /// children themselves survive, so a raw `delete_session` orphans them with a
    /// dangling `parent_session_id` that no parent-scoped query can reach.
    /// `commands/history.rs` records 1,325 of 2,643 children already orphaned that
    /// way, and a Scratchpad session CAN have children: `default_main()` sets
    /// `subagent_enabled: true`. The 24 h sweep still trims an orphaned child's ROWS
    /// (its selector is `is_subagent = 1 AND created_at < ?1`, keyed on the CHILD),
    /// so what is lost is the child's `sessions` row and parent-side
    /// reachability — but before this change the boot purge deleted the parent at
    /// every restart, so the orphans never accumulated. After it, every Clear would
    /// orphan children indefinitely.
    ///
    /// The prune runs BEFORE the delete so the selector executes while the parent
    /// still exists, and AFTER the flush so the buffer holds nothing that can
    /// resurrect a row the prune or the delete removed.
    fn delete_scratchpad_session_rows(
        db: &Arc<Db>,
        batched: &Option<Arc<crate::storage::BatchingPersistence>>,
        session_id: &str,
    ) -> Result<(), SessionError> {
        if let Some(batched) = batched {
            if let Err(e) = batched.flush() {
                crate::agent::debuglog::log(&format!(
                    "scratchpad delete of {session_id}: batching flush FAILED — buffered rows \
                     this interval are lost and the child prune below may resurrect them: {e}"
                ));
            }
        }
        if let Err(e) = db.prune_closed_subagent_transcripts_of_parent(session_id) {
            crate::agent::debuglog::log(&format!(
                "scratchpad delete of {session_id}: child transcript prune FAILED — the \
                 age-bound sweep reaches the child rows later, but their `sessions` row \
                 and parent-side reachability are lost: {e}"
            ));
        }
        db.delete_session(session_id)
            .map_err(|e| SessionError::Io(format!("delete scratchpad session: {e}")))
    }

    /// Promote a Scratchpad session into a normal persistent coding session.
    /// Removes its `scratchpad_sessions` marker and upserts the Space row while
    /// keeping the live Worker session running uninterrupted.
    pub async fn promote_scratchpad_session(
        &self,
        session_id: &str,
    ) -> Result<String, SessionError> {
        let db = self.driver.db.clone().ok_or_else(|| {
            SessionError::Io("Scratchpad promote requires an attached database".to_string())
        })?;
        let id = session_id.to_string();
        let space_path = tauri::async_runtime::spawn_blocking(
            move || -> Result<Option<String>, SessionError> {
                // The promote used to upsert the Space row here as well. The
                // Spaces subject is gone, so removing the marker row IS the
                // promote: the session becomes an ordinary listed Session and
                // there is no `spaces` row left to touch.
                db.promote_scratchpad_session(&id)
                    .map_err(|e| SessionError::Io(format!("promote scratchpad session: {e}")))
            },
        )
        .await
        .map_err(|join| SessionError::Io(join.to_string()))??;

        space_path.ok_or_else(|| SessionError::Command {
            error: format!("session `{session_id}` is not a Scratchpad session"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::harness::{ChatMessage, ChatRole, MessageContent};
    use crate::storage::Db;
    use crate::types::SessionInfo;
    use std::sync::Arc;

    /// The seq-0 refresh's fixture: a `Db` and a manager with NO Worker attached,
    /// because the refresh is a pure read-modify-write over `native_messages` and
    /// a spawned Worker would only add a second writer to the same rows.
    fn seq0_env() -> (tempfile::TempDir, Arc<Db>) {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = Arc::new(Db::open(&dir.path().join("archimedes.db")).expect("db opens"));
        (dir, db)
    }

    /// `native_messages.session_id` is a FOREIGN KEY onto `sessions(id)`, so a
    /// transcript row cannot be seeded without the session row — which is the
    /// shape a real session has anyway (the Worker's first persist writes both).
    fn seed_session(db: &Arc<Db>, id: &str, cwd: &Path) {
        db.record_session(&SessionInfo {
            session_id: id.to_string(),
            cwd: cwd.to_path_buf(),
            capabilities: serde_json::json!({}),
            config_options: None,
            archived: false,
            title: None,
            context_usage: None,
            cost_usd: None,
            is_subagent: false,
        })
        .expect("seed the session row");
    }

    /// The `role` COLUMN read straight out of SQLite — `load_native_messages`
    /// returns `content_json` only, and the `role` column is the one
    /// `rewind_session_messages` branches on.
    fn seq0_row(path: &std::path::Path, session_id: &str, seq: i64) -> (String, String) {
        let conn = rusqlite::Connection::open(path).expect("reopen");
        conn.query_row(
            "SELECT role, content_json FROM native_messages WHERE session_id = ?1 AND seq = ?2",
            rusqlite::params![session_id, seq],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .expect("the row exists")
    }

    #[test]
    fn refresh_rewrites_seq_zero_in_place_and_never_adds_a_second_system_row() {
        let (dir, db) = seq0_env();
        let cwd = tempfile::tempdir().expect("tempdir");
        seed_session(&db, "s_sp", cwd.path());
        let stale = r#"{"role":"system","content":"STALE_PROMPT_FROZEN_AT_FIRST_START"}"#;
        db.insert_native_message("s_sp", 0, "system", stale)
            .expect("seed the stale seq-0 row");
        db.insert_native_message("s_sp", 1, "user", r#"{"role":"user","content":"hi"}"#)
            .expect("seed a user row");
        let before = db.load_native_messages("s_sp").expect("load");
        assert_eq!(
            before.len(),
            2,
            "precondition: one system row + one user row"
        );

        refresh_scratchpad_system_row(&db, "s_sp", cwd.path(), &[]).expect("refresh");

        let after = db.load_native_messages("s_sp").expect("load after");
        assert_eq!(
            after.len(),
            before.len(),
            "the refresh REWRITES row 0 — it must not append a second System row \
             (`persist_system_message` refuses `messages.len() != 1`, and \
             `system_text()` would send two prompts)"
        );
        let first: ChatMessage = serde_json::from_str(&after[0]).expect("row 0 parses");
        assert_eq!(first.role, ChatRole::System);
        let fresh = build_scratchpad_system_prompt(cwd.path(), &[]);
        match first.content {
            MessageContent::Text(text) => {
                assert_eq!(text, fresh, "row 0 now carries TODAY's prompt");
            }
            other => panic!("expected a Text content, got {other:?}"),
        }
        assert!(
            !after[0].contains("STALE_PROMPT_FROZEN_AT_FIRST_START"),
            "the frozen prompt is gone: {}",
            after[0]
        );
        let (role, content) = seq0_row(&dir.path().join("archimedes.db"), "s_sp", 0);
        assert_eq!(
            role, "system",
            "the `role` COLUMN stays `system` — `rewind_session_messages`' \
            `role != 'system'` guard is what keeps this row alive across a rewind"
        );
        assert_eq!(content, after[0]);
        assert_eq!(
            after[1], r#"{"role":"user","content":"hi"}"#,
            "the rest of the transcript is untouched"
        );
    }

    #[test]
    fn refresh_is_a_no_op_on_a_fresh_session_with_no_rows() {
        let (_dir, db) = seq0_env();
        let cwd = tempfile::tempdir().expect("tempdir");
        refresh_scratchpad_system_row(&db, "s_never_started", cwd.path(), &[])
            .expect("a session with no rows yet is not an error");
        assert!(
            db.load_native_messages("s_never_started")
                .expect("load")
                .is_empty(),
            "and it writes nothing — the Worker writes row 0 on a fresh start"
        );
    }

    #[test]
    fn refresh_leaves_a_non_system_head_alone() {
        let (_dir, db) = seq0_env();
        let cwd = tempfile::tempdir().expect("tempdir");
        seed_session(&db, "s_head", cwd.path());
        db.insert_native_message("s_head", 0, "user", r#"{"role":"user","content":"hi"}"#)
            .expect("seed a user head");
        refresh_scratchpad_system_row(&db, "s_head", cwd.path(), &[]).expect("refresh");
        assert_eq!(
            db.load_native_messages("s_head").expect("load"),
            vec![r#"{"role":"user","content":"hi"}"#.to_string()],
            "seq 0 is not a system row, so nothing is written (a compaction summary \
             head is `System` too, which is why the arm is conservative)"
        );
    }

    #[test]
    fn refresh_refuses_to_resume_on_a_corrupt_seq_zero_row() {
        let (_dir, db) = seq0_env();
        let cwd = tempfile::tempdir().expect("tempdir");
        seed_session(&db, "s_broken", cwd.path());
        db.insert_native_message("s_broken", 0, "system", "{not json")
            .expect("seed a corrupt row");
        let err = refresh_scratchpad_system_row(&db, "s_broken", cwd.path(), &[])
            .expect_err("a corrupt row must ABORT the re-attach");
        let msg = err.to_string();
        assert!(
            msg.contains("s_broken") || msg.contains("seq 0") || msg.contains("json"),
            "the error must be diagnosable, got: {msg}"
        );
        assert_eq!(
            db.load_native_messages("s_broken").expect("load"),
            vec!["{not json".to_string()],
            "and it must not have overwritten the corrupt row"
        );
    }

    /// THE ESCAPE HATCH IS NAMED IN THE ERROR, and the reason is that the abort is
    /// deliberate: the re-attach refuses rather than running on a stale prompt, so
    /// EVERY later entry into that Space fails too and the user is left with one
    /// lever — **Clear** — which is ambiguous by design (§Clear keeps its name) and
    /// destroys the transcript. An abort that offers no way out is a brick, and
    /// "deliberate" is not the same as "good"; the fix is to make the choice VISIBLE
    /// at the one moment the user can read it, not to reverse it.
    ///
    /// Three things must survive a rewrite of the sentence, and they are asserted
    /// separately so a re-word that drops one reddens rather than passing: WHICH
    /// session, WHAT the next start does (a NEW transcript, which is also what makes
    /// the destructive verb unambiguous), and the ABORT itself — that the prompt was
    /// NOT used — so the user is not left thinking the stale prompt is still running.
    #[test]
    fn the_brick_error_names_the_session_the_failed_step_and_that_clear_starts_a_new_transcript() {
        let (_dir, db) = seq0_env();
        let cwd = tempfile::tempdir().expect("tempdir");
        seed_session(&db, "s_brick", cwd.path());
        db.insert_native_message("s_brick", 0, "system", "{not json")
            .expect("seed a corrupt row");

        let msg = refresh_scratchpad_system_row(&db, "s_brick", cwd.path(), &[])
            .expect_err("a corrupt row ABORTS the re-attach")
            .to_string();

        assert!(
            msg.contains("s_brick"),
            "the error must name the session it bricked, got: {msg}"
        );
        assert!(
            msg.contains("seq-0 refresh"),
            "the error must name the step that failed, got: {msg}"
        );
        assert!(
            msg.contains("clearing the Scratchpad") && msg.contains("starts a NEW transcript"),
            "the error must offer the escape hatch and say what it costs — \
             Clearing starts a NEW transcript — got: {msg}"
        );
        assert!(
            msg.contains("instead of resuming"),
            "the error must say the stale prompt was NOT used, or the user \
             believes the old prompt is still running: {msg}"
        );
    }

    #[test]
    fn scratchpad_system_prompt_preserves_main_prompt_project_instructions_and_appends_guidance() {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            tmp.path().join("AGENTS.md"),
            "SCRATCHPAD_TEST_PROJECT_RULE_42: always run tests.",
        )
        .expect("write AGENTS.md");

        let prompt = build_scratchpad_system_prompt(tmp.path(), &[]);
        assert!(prompt.contains("<tools>"), "missing main prompt <tools>");
        assert!(prompt.contains("<rules>"), "missing main prompt <rules>");
        assert!(
            prompt.contains("SCRATCHPAD_TEST_PROJECT_RULE_42: always run tests."),
            "missing project AGENTS.md instructions"
        );
        assert!(prompt.contains("<scratchpad>"));
        assert!(prompt.contains("Scratchpad"));
        assert!(prompt.contains("Save Session"));
        // THE ABSENCE ASSERTIONS, and the reason this test changed at all: nothing
        // here used to assert that the prompt does NOT contain the lies, so a
        // prompt that kept calling a persistent session ephemeral would have stayed
        // green. Three separate words, because they are three separate claims a
        // reader could take from the old text.
        for liar in ["incognito", "ephemeral", "not saved"] {
            assert!(
                !prompt.to_lowercase().contains(liar),
                "the prompt must not call a PERSISTENT session {liar:?}"
            );
        }
        assert!(prompt.contains("Task"));
        assert!(prompt.contains(&tmp.path().display().to_string()));
    }

    #[test]
    fn scratchpad_system_prompt_respects_enabled_tools_filter() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let prompt = build_scratchpad_system_prompt(tmp.path(), &["read".to_string()]);
        assert!(prompt.contains("- read:"));
        assert!(!prompt.contains("- bash:"));
    }
}
