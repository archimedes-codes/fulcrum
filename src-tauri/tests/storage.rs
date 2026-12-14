//! Integration test for the SQLite persistence layer (Task 5).
//!
//! Covers: schema creation, session upsert, message upsert semantics (two
//! agent-text chunks sharing one message_key collapse to a single row with
//! the accumulated text), session listing, history fetch, and cascade
//! delete (deleting a session removes its messages).
//!
//! # What the Spaces and Task-board deletion took with it
//!
//! Ten tests went, and every one of them had `spaces` / `space_tasks` /
//! `task_stages` / `task_artifacts` as its SUBJECT — the tables are gone, so
//! there is nothing left here to call:
//!
//!   * `spaces_upsert_find_delete`, `space_retouch_keeps_its_position_and_new_rows_join_last`,
//!     `open_backfills_space_rows_from_existing_sessions`, `spaces_trusted_column_fresh_and_migrated`,
//!     `set_space_trusted_updates_and_flag_reads`, `space_trusted_fail_closed`,
//!     `space_methods_agree_on_the_canonical_key`, `the_session_cwd_string_and_the_space_path_key_are_the_same_string`
//!     (the last one pinned `sessions.cwd` == `spaces.path`; one half of the
//!     equality no longer exists),
//!   * `stages_and_tasks_seed_and_list_stepwise_from_a_fresh_db`,
//!     `task_board_survives_delete_space_through_the_public_api`.
//!
//! The scratch-dir prefixes those minted (`archimedes-spaces-`,
//! `archimedes-trusted-`, `archimedes-canonical-`) are now dead rows in
//! `scripts/check-temp-dir-census.sh`'s attribution table. Leaving them is
//! deliberate: that table's own header says an unmatched name falls back to an
//! UNATTRIBUTED line rather than failing, so a stale row cannot redden the
//! census, while editing a file outside `src-tauri/` is out of this change's
//! scope.

use std::path::PathBuf;

use archimedes_lib::agent::SessionInfo;
use archimedes_lib::storage::Db;

/// A scratch dir plus the path of a database file inside it. The guard is
/// FIRST in the tuple on purpose: destructured locals drop in reverse
/// declaration order, so the `Db` opened at `path` closes before the dir
/// holding it is removed (#96's Windows half — Unix tolerates the unlink,
/// Windows does not, and no Windows run has been performed from this box).
fn temp_db(tag: &str) -> (archimedes_lib::test_support::ScratchDir, PathBuf) {
    let dir =
        archimedes_lib::test_support::ScratchDir::in_env_temp("archimedes-storage-test-", tag);
    let path = dir.join("t.db");
    (dir, path)
}

/// #96: the storage fixture must OWN its scratch. `temp_db_path()` used to hand
/// back a bare `PathBuf` naming a file in the temp dir, so nothing removed it
/// if an assertion failed first. The GREEN half of this assertion is the real
/// win in this file (one dir per run, measured); the drop is what makes the
/// panic path cost nothing.
#[test]
fn the_temp_db_fixture_removes_its_scratch_when_its_owner_is_dropped() {
    let (dir, path) = temp_db("drop-guard");
    let db = Db::open(&path).expect("db should open");
    db.record_session(&sample_session())
        .expect("record_session should succeed");
    // The DIR, not the file inside it — the guard owns the dir and the db file
    // (`t.db`) goes down with the whole tree.
    let captured = dir.to_path_buf();
    assert!(captured.exists(), "Db::open created the fixture dir");
    assert!(path.exists(), "Db::open created the db file inside it");
    // The guard is dropped LAST (reverse declaration order), i.e. after the
    // `Db` — the ordering Windows needs and Linux cannot show.
    drop((db, dir));
    assert!(
        !captured.exists(),
        "the fixture's scratch goes with its owner: {captured:?}"
    );
}

/// The panic path: an assertion that FAILS while the fixture still owns its
/// scratch must not leave it behind. The guard is MOVED INTO the panicking
/// scope — that is the value the unwind drops (the `test_support` /
/// `agent/mcp/oauth.rs` precedent). What this does NOT pin is #96's headline
/// case — a test failing with its guard as a plain local, so the HARNESS's own
/// unwind would have to remove the dir — because Rust makes no portable
/// guarantee there and status-doc D10 assigns that case to task 09's census.
#[test]
fn a_panicking_assertion_still_removes_the_temp_db_scratch() {
    let (dir, path) = temp_db("panic-guard");
    let captured = {
        let db = Db::open(&path).expect("db should open");
        let p = dir.to_path_buf();
        assert!(p.is_dir(), "the guard created its dir");
        assert!(path.exists(), "Db::open created the db file inside it");
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            // The guard MOVES into the panicking scope: that is the value the
            // unwind drops. Created outside the closure, this asserts nothing.
            //
            // ONE tuple VALUE, bound to a single name — NOT `let (_db, _path,
            // _dir) = (db, path, dir);`. That destructures into three locals, and
            // locals drop in REVERSE declaration order, so `_dir` would go FIRST:
            // the dir is removed while the SQLite handle inside it is still open.
            // Linux unlinks happily so the test passes there; Windows refuses the
            // removal and `ScratchDir::drop`'s `let _ =` swallows it, so the dir
            // survives and this assertion fails — which is exactly what it did on
            // CI's windows-latest leg. A tuple VALUE drops left-to-right, so `db`
            // closes before `dir` is removed: the ordering Windows needs and Linux
            // cannot show. Same reasoning as `harness_store.rs`'s panic test.
            let _fixture = (db, path, dir);
            assert_eq!(
                1, 2,
                "an assertion fails while the fixture owns its scratch"
            );
        }));
        assert!(r.is_err(), "the assertion failed as arranged");
        p
    };
    assert!(
        !captured.exists(),
        "the unwind ran the removal: {captured:?}"
    );
}

fn sample_session() -> SessionInfo {
    SessionInfo {
        session_id: "sess-1".to_string(),
        cwd: PathBuf::from("/tmp/proj"),
        capabilities: serde_json::json!({
            "piSessionId": "sess-1",
            "loadSession": true,
            "promptCapabilities": { "image": true, "audio": false, "embeddedContext": false },
        }),
        config_options: None,
        archived: false,
        title: None,
        context_usage: None,
        cost_usd: None,
        is_subagent: false,
    }
}

#[test]
fn records_sessions_and_messages_with_upsert_semantics() {
    let (_dir, path) = temp_db("upsert-semantics");
    let db = Db::open(&path).expect("db should open");

    let session = sample_session();
    db.record_session(&session)
        .expect("record_session should succeed");

    // Two agent-text chunks sharing one message_key: the second record
    // carries the ACCUMULATED text and must upsert the first row, not
    // insert a duplicate.
    db.record_message("sess-1", "agent-text", Some("m1"), r#"{"text":"hello"}"#)
        .expect("record_message should succeed");
    db.record_message(
        "sess-1",
        "agent-text",
        Some("m1"),
        r#"{"text":"hello world"}"#,
    )
    .expect("record_message should succeed");
    // One tool-call message, keyed by its tool call id.
    db.record_message(
        "sess-1",
        "tool-call",
        Some("tc1"),
        r#"{"toolCallId":"tc1","title":"run a tool","status":"completed"}"#,
    )
    .expect("record_message should succeed");

    // --- list_sessions ---
    let sessions = db
        .list_sessions(true)
        .expect("list_sessions should succeed");
    assert_eq!(sessions.len(), 1, "exactly one session should be stored");
    assert_eq!(sessions[0].id, "sess-1");
    assert_eq!(sessions[0].cwd, "/tmp/proj");
    assert!(sessions[0].capabilities_json.starts_with("{"));

    // --- messages_for ---
    let messages = db
        .messages_for("sess-1")
        .expect("messages_for should succeed");
    assert_eq!(
        messages.len(),
        2,
        "exactly one agent-text row (upserted) plus one tool-call row; got {:?}",
        messages.iter().map(|m| m.kind.as_str()).collect::<Vec<_>>()
    );

    let agent_text = messages
        .iter()
        .find(|m| m.kind == "agent-text")
        .expect("an agent-text row should exist");
    assert_eq!(agent_text.message_key.as_deref(), Some("m1"));
    let payload: serde_json::Value =
        serde_json::from_str(&agent_text.payload_json).expect("payload should be JSON");
    assert_eq!(
        payload["text"], "hello world",
        "the upserted row must hold the accumulated text"
    );

    let tool_call = messages
        .iter()
        .find(|m| m.kind == "tool-call")
        .expect("a tool-call row should exist");
    assert_eq!(tool_call.message_key.as_deref(), Some("tc1"));

    // --- cascade delete ---
    db.delete_session("sess-1")
        .expect("delete_session should succeed");
    assert!(
        db.list_sessions(true)
            .expect("list_sessions should succeed")
            .is_empty(),
        "the session should be gone after delete"
    );
    assert!(
        db.messages_for("sess-1")
            .expect("messages_for should succeed")
            .is_empty(),
        "messages must be removed with their session (ON DELETE CASCADE)"
    );
}

/// (finding 10) `native_messages` must NOT be orphaned on session delete:
/// deleting a session removes its native transcript (the `ON DELETE
/// CASCADE` foreign key — the `messages` cascade implies `PRAGMA
/// foreign_keys` is on), while an unrelated session's rows survive.
#[test]
fn delete_session_cascades_native_messages() {
    let (_dir, path) = temp_db("cascade");
    let db = Db::open(&path).expect("db should open");

    let session = sample_session(); // sess-1
    db.record_session(&session).expect("record_session sess-1");
    let other = SessionInfo {
        session_id: "sess-2".to_string(),
        ..session.clone()
    };
    db.record_session(&other).expect("record_session sess-2");

    // Transcript rows for BOTH sessions.
    db.insert_native_message("sess-1", 0, "user", r#"{"role":"user"}"#)
        .expect("insert native row 1");
    db.insert_native_message("sess-1", 1, "assistant", r#"{"role":"assistant"}"#)
        .expect("insert native row 2");
    db.insert_native_message("sess-2", 0, "user", r#"{"role":"user"}"#)
        .expect("insert native row 3");

    db.delete_session("sess-1")
        .expect("delete_session should succeed");
    assert!(
        db.load_native_messages("sess-1")
            .expect("load_native_messages sess-1")
            .is_empty(),
        "the deleted session's native_messages rows are gone (cascade)"
    );
    assert_eq!(
        db.load_native_messages("sess-2")
            .expect("load_native_messages sess-2")
            .len(),
        1,
        "an unrelated session's native_messages rows survive"
    );
}

/// (finding 10) Pre-existing databases: a `native_messages` table that
/// predates the foreign key (no `REFERENCES`) must be migrated by
/// `Db::open` — the table is recreated WITH the `ON DELETE CASCADE` FK,
/// the pre-existing rows survive, and a session delete cascades.
#[test]
fn native_messages_fk_migrated_on_preexisting_databases() {
    let base =
        archimedes_lib::test_support::ScratchDir::in_env_temp("archimedes-native-mig-", "scratch");
    let path = base.join("archimedes.db");
    // A pre-migration database: the OLD `native_messages` (no FK) with a
    // row, plus a session row for it.
    {
        let conn = rusqlite::Connection::open(&path).expect("raw open");
        conn.execute_batch(
            "CREATE TABLE sessions (
                id TEXT PRIMARY KEY,
                agent_id TEXT NOT NULL,
                cwd TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                title TEXT,
                capabilities_json TEXT NOT NULL
            );
            CREATE TABLE native_messages (
                session_id TEXT NOT NULL,
                seq INTEGER NOT NULL,
                role TEXT NOT NULL,
                content_json TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                UNIQUE(session_id, seq)
            );",
        )
        .expect("old-schema tables");
        conn.execute(
            "INSERT INTO sessions (id, agent_id, cwd, created_at, capabilities_json)
             VALUES ('sess-1', 'archimedes', '/tmp', 1, '{}');",
            [],
        )
        .expect("session row");
        conn.execute(
            "INSERT INTO native_messages (session_id, seq, role, content_json, created_at)
             VALUES ('sess-1', 0, 'user', '{}', 1);",
            [],
        )
        .expect("native row");
    }
    let db = Db::open(&path).expect("Db::open should migrate the native_messages table");
    assert_eq!(
        db.load_native_messages("sess-1")
            .expect("load_native_messages")
            .len(),
        1,
        "the pre-existing row survives the migration"
    );
    // The migrated table cascades.
    db.delete_session("sess-1").expect("delete_session");
    assert!(
        db.load_native_messages("sess-1")
            .expect("load_native_messages after delete")
            .is_empty(),
        "the migrated table cascades on session delete"
    );

    // A re-open: the migration is idempotent (the pre-check sees the FK
    // and skips the recreation) and the data is untouched.
    let db2 = Db::open(&path).expect("db should reopen (idempotent migration)");
    assert!(db2
        .load_native_messages("sess-1")
        .expect("load_native_messages reopen")
        .is_empty());
}

/// The `replace_native_messages` rewrite (the `run_compaction` seam):
/// the old rows are replaced by the new ones ATOMICALLY — a single
/// transaction (clear + reinsert), so a crash mid-rewrite never leaves
/// an empty / partial transcript.
#[test]
fn replace_native_messages_replaces_the_transcript() {
    let (_dir, path) = temp_db("replace-native");
    let db = Db::open(&path).expect("db should open");
    db.record_session(&sample_session())
        .expect("record_session");
    // Three rows, then a 2-row replacement.
    db.insert_native_message("sess-1", 0, "user", r#"{"a":1}"#)
        .expect("insert 0");
    db.insert_native_message("sess-1", 1, "assistant", r#"{"a":2}"#)
        .expect("insert 1");
    db.insert_native_message("sess-1", 2, "tool", r#"{"a":3}"#)
        .expect("insert 2");
    db.replace_native_messages(
        "sess-1",
        &[
            (0, "system".to_string(), r#"{"a":"summary"}"#.to_string()),
            (1, "user".to_string(), r#"{"a":100}"#.to_string()),
        ],
    )
    .expect("replace_native_messages");
    let rows = db
        .load_native_messages("sess-1")
        .expect("load_native_messages");
    assert_eq!(
        rows.len(),
        2,
        "the old 3-row transcript is replaced by the new 2"
    );
    assert_eq!(rows[0], r#"{"a":"summary"}"#);
    assert_eq!(rows[1], r#"{"a":100}"#);
}

#[test]
fn reopens_an_existing_database() {
    let (_dir, path) = temp_db("reopen");
    {
        let db = Db::open(&path).expect("db should open");
        let session = sample_session();
        db.record_session(&session)
            .expect("record_session should succeed");
        db.record_message("sess-1", "user", None, r#"{"text":"hi"}"#)
            .expect("record_message should succeed");
    }
    // A second open (simulating an app restart) must see the same data.
    let db = Db::open(&path).expect("db should reopen");
    assert_eq!(db.list_sessions(true).expect("list_sessions").len(), 1);
    assert_eq!(db.messages_for("sess-1").expect("messages_for").len(), 1);
}
