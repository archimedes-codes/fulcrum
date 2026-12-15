//! Persistent per-Space Scratchpad session tracking (`scratchpad_sessions`).
//!
//! A Scratchpad session runs inside a Space's `cwd` with the full toolset, and its
//! transcript PERSISTS across restarts — the marker row is what re-attaches it on
//! the next Space entry — while staying OUT of the Spaces sidebar session list and
//! recency queries. Clicking Clear deletes the rows
//! (`agent/session/scratchpad.rs::clear_scratchpad_session`); clicking "Save
//! Session" removes the marker row (`promote_scratchpad_session`), turning the live
//! session into a normal persistent, listed coding session with zero transcript or
//! context loss.
//!
//! ONE CONSEQUENCE OF THE MARKER BEING THE ONLY EVIDENCE: `list_scratchpad_sessions`
//! counts MARKERS, so a PROMOTED session is not one and is therefore outside the
//! one-transcript-per-Space cap BY DESIGN. That is not a leak — a promoted session
//! is a normal listed Session, governed by normal retention.

// WHY THIS FILE PANICS ON A POISONED MUTEX (AGENTS.md's poisoned-mutex rule):
// every `.expect("db mutex poisoned")` below guards `Db`'s ONE shared
// `rusqlite::Connection` — a single, shared resource a panic mid-transaction
// can leave genuinely unusable — so these sites panic rather than recover.

use std::collections::HashSet;

use archimedes_codes_harness_core::clock::now_ms;
use rusqlite::params;

use super::seams::space_key;
use super::{Db, DbError};

impl Db {
    /// Mark `session_id` as a Scratchpad session for `space_path`.
    ///
    /// Re-recording an id it already holds is an upsert that moves the Space and
    /// keeps the birth time: the conflict arm assigns `space_path` and nothing
    /// else, and SQLite resolves every un-assigned column from the EXISTING row
    /// (measured — `created_at` does not move).
    pub fn record_scratchpad_session(
        &self,
        session_id: &str,
        space_path: &str,
    ) -> Result<(), DbError> {
        let key = space_key(space_path).unwrap_or_else(|| space_path.to_string());
        // Single shared `rusqlite::Connection` — panic on poison.
        self.conn.lock().expect("db mutex poisoned").execute(
            "INSERT INTO scratchpad_sessions (session_id, space_path, created_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(session_id) DO UPDATE SET space_path = excluded.space_path",
            params![session_id, key, now_ms()],
        )?;
        Ok(())
    }

    /// Claim `session_id` as `space_path`'s ONE Scratchpad session: write its
    /// marker AND evict the Space's other MARKED sessions, in ONE transaction.
    ///
    /// WHY ONE TRANSACTION, and the two defects it closes.
    ///
    /// THE MARKER-LESS WINDOW (the transcript-destroying one). The marker used to be
    /// written by the fresh-start path AFTER `establish_worker_session` returned, so
    /// a crash, a quit, or the slow catalog refresh inside that call left a session
    /// with NO marker. The next entry saw no marker, minted a NEW id, and the cap
    /// deleted every id it did not recognise — marker-or-no-marker. The transcript
    /// the feature exists to preserve was destroyed by a successful start, and
    /// silently: a FAILED eviction was logged, a successful one logged nothing.
    ///
    /// This verb closes both halves, and neither half alone is enough:
    ///
    ///   1. THE SET IS THE MARKERS, never "everything else in the Space". A session
    ///      with no marker is not EVIDENCE of a surplus transcript, so it is not
    ///      evicted. That is the half that saves a marker-less transcript left
    ///      behind by an OLD build, or by any future path that writes a `sessions`
    ///      row without a marker.
    ///   2. THE WRITE AND THE EVICTION ARE ATOMIC, so a reader can never observe a
    ///      half-finished hand-over.
    ///
    /// WHY THE CALLER'S ID IS NOT KNOWN UNTIL `establish_worker_session` returns and
    /// so the marker CANNOT simply be written first: `mint_session_id()` is called
    /// INSIDE `establish_worker_session` (`agent/session/mod.rs:1520-1524`) and the
    /// id is not observable outside it. So the window is closed the other way
    /// round — by making the eviction unable to reach a marker-less id, and by
    /// giving the fresh path an id of its own to claim (`Db::record_session` takes
    /// the id, so the marker can be written BEFORE the Worker is told anything).
    ///
    /// THE EVICTION CASCADES. `delete_session` removes the `sessions` row and
    /// `scratchpad_sessions.session_id` is `ON DELETE CASCADE`, so the marker goes
    /// with it; the transcript rows go with the same statement. An evicted id is
    /// therefore gone from both tables, which is what keeps the marker set honest.
    ///
    /// WHAT IT DOES NOT DO: it does not flush the batching buffer. Flushing writes
    /// through this SAME connection, so a flush inside an open transaction would
    /// deadlock — the reason `commands/history.rs`'s `delete_session_core` runs its
    /// flush as a separate autocommit statement. The caller flushes first (see
    /// `agent/session/scratchpad.rs`'s delete path).
    ///
    /// Returns the ids it evicted, so the caller can log them.
    pub fn claim_scratchpad_session(
        &self,
        session_id: &str,
        space_path: &str,
    ) -> Result<Vec<String>, DbError> {
        let key = space_key(space_path).unwrap_or_else(|| space_path.to_string());
        // NOT `mut`: `unchecked_transaction` is the unchecked form, so it takes
        // `&self`'s connection by shared reference. The `mut` form (`transaction()`)
        // is what `Db::delete_session` uses and it would be the same transaction.
        let guard = self.conn.lock().expect("db mutex poisoned");
        let tx = guard.unchecked_transaction()?;
        // (1) THE SET, read inside the transaction so it cannot be torn by a
        //     concurrent start. Markers only — see the second bullet above. The
        //     binding is named because `query_map` borrows the statement.
        let others: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT session_id FROM scratchpad_sessions
                 WHERE space_path = ?1",
            )?;
            let rows = stmt.query_map(rusqlite::params![key], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        // (2) THE EVICTION, before the marker write so a failure here leaves the
        //     Space exactly as it was rather than holding two markers.
        for orphan in &others {
            tx.execute(
                "DELETE FROM native_messages WHERE session_id = ?1",
                rusqlite::params![orphan],
            )?;
            tx.execute(
                "DELETE FROM scratchpad_sessions WHERE session_id = ?1",
                rusqlite::params![orphan],
            )?;
            tx.execute(
                "DELETE FROM sessions WHERE id = ?1",
                rusqlite::params![orphan],
            )?;
        }
        // (3) THE MARKER. `record_scratchpad_session`'s own upsert shape, spelled
        //     out here because a nested call would take the connection mutex this
        //     transaction already holds.
        tx.execute(
            "INSERT INTO scratchpad_sessions (session_id, space_path, created_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(session_id) DO UPDATE SET space_path = excluded.space_path",
            rusqlite::params![
                session_id,
                key,
                archimedes_codes_harness_core::clock::now_ms()
            ],
        )?;
        tx.commit()?;
        Ok(others)
    }

    /// Every session id currently marked as a Scratchpad session. Used to keep
    /// Scratchpad sessions — which persist but are NOT listed — out of
    /// `list_sessions` and `session_recency`.
    pub fn scratchpad_session_ids(&self) -> Result<HashSet<String>, DbError> {
        // Single shared `rusqlite::Connection` — panic on poison.
        let guard = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = guard.prepare("SELECT session_id FROM scratchpad_sessions")?;
        let ids = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<HashSet<_>, _>>()?;
        Ok(ids)
    }

    /// The Space path owning `session_id` iff it is a recorded Scratchpad
    /// session (`None` otherwise).
    ///
    /// The read that makes a PERSISTED Scratchpad reachable: the UI holds an
    /// opaque session id, and this is the only place that answers "which Space
    /// does that id belong to", so the resume can recover its `cwd` without the
    /// caller carrying one.
    ///
    /// It reads the stored key VERBATIM, and that is a shape fact rather than an
    /// omission: the stored value is ALREADY the canonical key —
    /// [`Self::record_scratchpad_session`] canonicalizes before it writes, and
    /// this verb's input is an id, which needs no canonicalizing — so there is no
    /// key to re-derive here. Compare [`Self::list_scratchpad_sessions`], whose
    /// input IS a Space path and so must re-key through `space_key` before the
    /// `WHERE`. What this verb must NOT do is `canonicalize` the ANSWER: a
    /// canonicalizing read would make it depend on the Space folder still
    /// existing, which is precisely not true after a Space is moved or deleted,
    /// and the promote path answers a question about a session whose Space may be
    /// gone.
    pub fn scratchpad_session_space(&self, session_id: &str) -> Result<Option<String>, DbError> {
        // Single shared `rusqlite::Connection` — panic on poison.
        let guard = self.conn.lock().expect("db mutex poisoned");
        let mut stmt =
            guard.prepare("SELECT space_path FROM scratchpad_sessions WHERE session_id = ?1")?;
        match stmt.query_row(params![session_id], |row| row.get::<_, String>(0)) {
            Ok(space) => Ok(Some(space)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Every Scratchpad session id recorded for `space_path`, newest first.
    ///
    /// Two callers, both on the re-attach seam: the fresh start's
    /// attach-if-exists lookup, and the one-transcript-per-Space cap's eviction
    /// set. Ids ONLY — no join onto `sessions`, because nothing titles a
    /// Scratchpad session and the sidebar never lists one.
    ///
    /// The `space_path` argument IS re-keyed through `space_key`, because the
    /// stored column holds the canonical key (see [`Self::record_scratchpad_session`]).
    ///
    /// A marker whose `sessions` row is gone still appears here — the orphan case
    /// is one recreated Space at the same canonical path, and it is the CALLER's
    /// job to fall through to a fresh start rather than to resume an id the
    /// resume path would refuse.
    ///
    /// ORDER: `created_at DESC`, tie-broken by `session_id` ASCENDING. The
    /// ASCENDING direction is NOT the index's: `idx_scratchpad_sessions_space` is
    /// `(space_path, created_at DESC)` and carries no tie-break column at all, so
    /// this sort is one the index cannot supply (see the schema comment for why a
    /// third column is deliberately not built). The second term is NOT decoration:
    /// `record_scratchpad_session`'s
    /// `ON CONFLICT` arm updates `space_path` but NOT `created_at` (SQLite
    /// resolves every column the arm does not assign from the EXISTING row, so a
    /// re-record keeps its birth time — measured), and two markers recorded inside
    /// the same millisecond are the normal case for a fast double-click. A tie
    /// would otherwise leave the order — and so which session the cap evicts —
    /// unspecified.
    ///
    /// The ascending second term is a SQLite fact, not a preference: with
    /// `created_at DESC` in front, `session_id DESC` is IGNORED — the planner
    /// reuses the index's DESC scan and the tie comes back in ROWID order
    /// (`s_old, s_new, s_mid` for `s_old, s_mid, s_new` at one timestamp),
    /// while `session_id` alone yields the true descending order
    /// (`s_mid, s_new, s_old`). Measured on this toolchain's bundled SQLite.
    pub fn list_scratchpad_sessions(&self, space_path: &str) -> Result<Vec<String>, DbError> {
        let key = space_key(space_path).unwrap_or_else(|| space_path.to_string());
        // Single shared `rusqlite::Connection` — panic on poison.
        let guard = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = guard.prepare(
            "SELECT session_id FROM scratchpad_sessions
             WHERE space_path = ?1
             ORDER BY created_at DESC, session_id",
        )?;
        let ids = stmt
            .query_map(params![key], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ids)
    }

    /// The Space-scoped hidden tenant session ids for a sidebar exclusion — the
    /// Scratchpad marker set.
    ///
    /// This used to UNION the Task Assistant's ids in as well (`task_assistant_sessions`
    /// beside `scratchpad_sessions`); that tenant is gone, so what is left is one
    /// read. It stays a named method rather than being inlined at its two call
    /// sites because the two surfaces that need it (`SessionManager::list_sessions`
    /// and `commands/history.rs`'s recency read) must agree on the set, and that
    /// agreement is what a name pins.
    pub fn hidden_space_session_ids(&self) -> Result<HashSet<String>, DbError> {
        self.scratchpad_session_ids()
    }

    /// Promote a Scratchpad session into a normal persistent coding session by
    /// removing its marker row from `scratchpad_sessions`. Returns the Space
    /// path if the session was a Scratchpad (`None` if it was not).
    pub fn promote_scratchpad_session(&self, session_id: &str) -> Result<Option<String>, DbError> {
        // Single shared `rusqlite::Connection` — panic on poison.
        let guard = self.conn.lock().expect("db mutex poisoned");
        let space_path: Option<String> = match guard
            .prepare("SELECT space_path FROM scratchpad_sessions WHERE session_id = ?1")?
            .query_row(params![session_id], |row| row.get(0))
        {
            Ok(p) => Some(p),
            Err(rusqlite::Error::QueryReturnedNoRows) => None,
            Err(e) => return Err(e.into()),
        };
        if space_path.is_some() {
            guard.execute(
                "DELETE FROM scratchpad_sessions WHERE session_id = ?1",
                params![session_id],
            )?;
        }
        Ok(space_path)
    }

    /// Delete every recorded Scratchpad session from `sessions` (which cascades
    /// to `messages`, `native_messages`, and `scratchpad_sessions`).
    ///
    /// NOT CALLED BY PRODUCTION ANYMORE. It was the boot purge, and the boot purge
    /// is gone: a Scratchpad transcript now persists across restarts and is
    /// re-attached on the next Space entry instead. The verb stays because it is
    /// still tested (`purge_deletes_only_scratchpad_sessions`) and because it is
    /// the blunt instrument a future "delete every Scratchpad" affordance wants —
    /// a Clear is `agent/session/scratchpad.rs::clear_scratchpad_session`, which
    /// is one session and prunes that session's subagent children first.
    pub fn purge_scratchpad_sessions(&self) -> Result<usize, DbError> {
        let ids = self.scratchpad_session_ids()?;
        let mut deleted = 0;
        for id in ids {
            self.delete_session(&id)?;
            deleted += 1;
        }
        Ok(deleted)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tempfile::TempDir;

    use super::*;
    use crate::types::SessionInfo;

    fn test_db() -> (TempDir, Db) {
        let dir = TempDir::new().unwrap();
        let db = Db::open(&dir.path().join("test.db")).unwrap();
        (dir, db)
    }

    fn make_session(id: &str, cwd: &str) -> SessionInfo {
        SessionInfo {
            session_id: id.to_string(),
            cwd: PathBuf::from(cwd),
            capabilities: serde_json::json!({}),
            config_options: None,
            archived: false,
            title: None,
            context_usage: None,
            cost_usd: None,
            is_subagent: false,
        }
    }

    #[test]
    fn record_list_and_promote_scratchpad_session() {
        let (_dir, db) = test_db();
        db.record_session(&make_session("s_scratch", "/tmp/space"))
            .unwrap();
        db.record_session(&make_session("s_normal", "/tmp/space"))
            .unwrap();

        db.record_scratchpad_session("s_scratch", "/tmp/space")
            .unwrap();

        let ids = db.scratchpad_session_ids().unwrap();
        assert!(ids.contains("s_scratch"));
        assert!(!ids.contains("s_normal"));

        let hidden = db.hidden_space_session_ids().unwrap();
        assert!(hidden.contains("s_scratch"));

        let promoted_space = db.promote_scratchpad_session("s_scratch").unwrap();
        assert!(promoted_space.is_some());
        assert!(!db.scratchpad_session_ids().unwrap().contains("s_scratch"));
        // The underlying session row survives promotion.
        assert!(db.session("s_scratch").unwrap().is_some());
        // Promoting a non-scratchpad session is a no-op returning None.
        assert_eq!(db.promote_scratchpad_session("s_normal").unwrap(), None);
    }

    #[test]
    fn purge_deletes_only_scratchpad_sessions() {
        let (_dir, db) = test_db();
        db.record_session(&make_session("s_scratch", "/tmp/space"))
            .unwrap();
        db.record_session(&make_session("s_normal", "/tmp/space"))
            .unwrap();
        db.record_scratchpad_session("s_scratch", "/tmp/space")
            .unwrap();

        let purged = db.purge_scratchpad_sessions().unwrap();
        assert_eq!(purged, 1);
        assert!(db.session("s_scratch").unwrap().is_none());
        assert!(db.session("s_normal").unwrap().is_some());
        assert!(db.scratchpad_session_ids().unwrap().is_empty());
    }
}
