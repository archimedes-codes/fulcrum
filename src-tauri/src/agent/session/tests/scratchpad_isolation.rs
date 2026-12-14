//! The Scratchpad tenant's cross-resume isolation guard — the FOURTH one on
//! `SessionManager::resume_session`, beside Mail, Task Assistant and Chat.
//!
//! WHY A CHILD FILE: `agent/session/mod.rs` is BASELINED with two code lines of
//! headroom and the guard call inside `resume_session` is one of them, so nothing
//! else may be added to it. `mod.rs:3266-3267` declares `#[cfg(test)] mod tests;`
//! resolving to THIS directory, and the guard walks each file separately — so these
//! pins cost `mod.rs` zero code lines here.
//!
//! THE MARKER-ONLY SHAPE, and why no `cwd` backstop: a Scratchpad session runs IN
//! the active Space's `cwd` and owns no private directory, so its
//! `scratchpad_sessions` row is the whole evidence — the Task Assistant exception
//! in `isolation.rs`'s header, extended. It is marker-only for a second reason: the
//! marker is written by the same `start_scratchpad_session` that records the
//! `sessions` row, so there is no "session exists, marker does not" window of the
//! kind the Chat guard's `cwd` backstop covers.
//!
//! WHAT THE GUARD PREVENTS, in one sentence: `resume_session` applies
//! `SessionStartOverrides::default_main()` with `skip_upsert_space: false`, so one
//! Scratchpad id opened through the coding surface would hand a session started with
//! the Scratchpad's own overrides the full toolset and rewrite the Space row from
//! the resume side. Harmless while the boot purge deleted every marker at startup;
//! not harmless once transcripts persist.

use std::sync::Arc;

use serde_json::Value;

use super::{build_worker_manager, native_test_catalog, temp_config_dir, SessionManager};
use crate::agent::EventSink;
use crate::test_support::ScratchDir;
use crate::types::SessionInfo;

/// A no-op sink — nothing here asserts on emitted frames; the load-bearing
/// observation is the refusal (or its absence).
struct NoopSink;

impl EventSink for NoopSink {
    fn emit(&self, _event: &str, _payload: Value) {}
}

/// The Scratchpad fixture: `build_worker_manager` (a real `Db`, the `fake_worker`
/// factory, the `fake/m1` catalog) and nothing else — the tenant needs no app data
/// dir, which is the shape fact that makes it marker-only.
struct ScratchEnv {
    _dir: ScratchDir,
    manager: Arc<SessionManager>,
    db: Arc<crate::storage::Db>,
    sink: Arc<dyn EventSink>,
}

fn scratch_env() -> ScratchEnv {
    let dir = temp_config_dir();
    let sink: Arc<dyn EventSink> = Arc::new(NoopSink);
    let (manager, _wm, db) = build_worker_manager(&dir, native_test_catalog(), &sink);
    ScratchEnv {
        _dir: dir,
        manager,
        db,
        sink,
    }
}

fn seed_row(env: &ScratchEnv, id: &str, cwd: &std::path::Path) {
    seed_row_in(&env.db, id, cwd)
}

/// The same seed against a bare `Db`, for the tests that need no Worker and no
/// catalog and therefore assert on the eviction SET directly.
fn seed_row_in(db: &Arc<crate::storage::Db>, id: &str, cwd: &std::path::Path) {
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

/// THE MARKER-LESS WINDOW, reproduced against the REAL `Db` path the cap runs.
///
/// THE INTERLEAVING, stated once. The marker used to be written on the FRESH path
/// only, and only AFTER `establish_worker_session` returned, so there was a window —
/// a crash, a quit, or the slow catalog refresh inside `establish_worker_session`
/// (`agent/session/mod.rs:1520-1524`) — in which a session existed with NO marker.
/// The next entry saw no marker, minted a NEW id, and the cap deleted every id it
/// did not recognise, marker-or-no-marker (its filter was just `id != &session_id`).
/// The transcript the feature exists to preserve was destroyed by a successful start,
/// silently: a FAILED eviction was logged and a SUCCESSFUL one logged nothing.
///
/// This test drives `Db::claim_scratchpad_session` — the verb the fresh-start path
/// delegates the hand-over to — because that is where the eviction's predicate
/// lives. The async twin (`scratchpad.rs`'s own test module) drives the whole
/// `start_scratchpad_session`; this one can, because a `Db` needs no Worker and no
/// catalog, so it can assert on the eviction SET rather than on a session that may
/// or may not have been created.
#[test]
fn a_fresh_start_does_not_destroy_a_marker_less_transcript() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = Arc::new(crate::storage::Db::open(&dir.path().join("fulcrum.db")).expect("db"));
    let space = ScratchDir::in_env_temp("scratchpad-marker-", "space");
    let key = space.path().to_str().unwrap().to_string();
    // THE STATE THE WINDOW LEAVES: `s_markerless` has a `sessions` row and a
    // transcript and NO marker. `s_recorded` is the Space's one marked session —
    // the one a real Space entry would have found and re-attached.
    seed_row_in(&db, "s_markerless", space.path());
    seed_row_in(&db, "s_recorded", space.path());
    db.record_scratchpad_session("s_recorded", &key)
        .expect("record the Space's marker");
    db.insert_native_message(
        "s_markerless",
        0,
        "system",
        r#"{"role":"system","content":"PRESERVE_ME"}"#,
    )
    .expect("seed the marker-less transcript");
    seed_row_in(&db, "s_newcomer", space.path());

    let evicted = db
        .claim_scratchpad_session("s_newcomer", &key)
        .expect("the hand-over");

    assert_eq!(
        evicted,
        vec!["s_recorded".to_string()],
        "exactly ONE eviction: the Space's marked session"
    );
    assert!(
        db.session("s_markerless").expect("read the row").is_some(),
        "the marker-less transcript SURVIVED — a session with no marker is not \
         evidence of a surplus transcript"
    );
    assert_eq!(
        db.load_native_messages("s_markerless")
            .expect("load the transcript"),
        vec![r#"{"role":"system","content":"PRESERVE_ME"}"#.to_string()],
        "and its transcript is intact"
    );
    assert!(
        db.session("s_recorded").expect("read").is_none(),
        "the marked surplus is gone, so the cap is a cap and not a no-op"
    );
    assert_eq!(
        db.list_scratchpad_sessions(&key).expect("list"),
        vec!["s_newcomer".to_string()],
        "the Space holds exactly one marker: the new session's"
    );
}

/// THE OTHER HALF OF THE SAME VERB, asserted beside the one above so a cap that
/// became a no-op reddens: a MARKED surplus IS evicted, transcript and all.
#[test]
fn a_marked_surplus_session_is_evicted_transcript_and_all() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = Arc::new(crate::storage::Db::open(&dir.path().join("fulcrum.db")).expect("db"));
    let space = ScratchDir::in_env_temp("scratchpad-cap-", "space");
    let key = space.path().to_str().unwrap().to_string();
    seed_row_in(&db, "s_surplus", space.path());
    seed_row_in(&db, "s_next", space.path());
    db.record_scratchpad_session("s_surplus", &key)
        .expect("record the surplus marker");
    db.insert_native_message(
        "s_surplus",
        0,
        "system",
        r#"{"role":"system","content":"OLD_PROMPT"}"#,
    )
    .expect("seed the surplus transcript");

    let evicted = db
        .claim_scratchpad_session("s_next", &key)
        .expect("the hand-over");

    assert_eq!(
        evicted,
        vec!["s_surplus".to_string()],
        "the marked surplus is evicted"
    );
    assert!(
        db.session("s_surplus").expect("read").is_none(),
        "its `sessions` row is gone"
    );
    assert!(
        db.load_native_messages("s_surplus")
            .expect("load")
            .is_empty(),
        "and so is its transcript — the cap is a cap, not a no-op"
    );
    assert_eq!(
        db.list_scratchpad_sessions(&key).expect("list"),
        vec!["s_next".to_string()]
    );
}

/// A marked Scratchpad session is REFUSED by the coding resume path, with a
/// sentence that names the tenant rather than a generic failure.
#[tokio::test]
async fn a_scratchpad_session_is_refused_by_the_coding_resume_path() {
    let env = scratch_env();
    let space = ScratchDir::in_env_temp("scratchpad-isolation-", "space");
    seed_row(&env, "s_sp_guard", space.path());
    env.db
        .record_scratchpad_session("s_sp_guard", space.path().to_str().unwrap())
        .expect("record the marker");

    let err = env
        .manager
        .resume_session("s_sp_guard", space.path().to_path_buf(), &env.sink)
        .await
        .expect_err("a marked Scratchpad session must not resume through the coding path");
    let msg = err.to_string();
    assert!(
        msg.contains("Scratchpad"),
        "the refusal must name the tenant so the UI can route the user back, got: {msg}"
    );
    assert!(
        msg.contains("s_sp_guard"),
        "and it must name the session, got: {msg}"
    );
}

/// A plain coding session in the SAME directory is NOT refused — the guard reads
/// the MARKER, not the `cwd`, so it cannot swallow the ordinary resume. This is the
/// arm a `cwd`-shaped guard would get wrong.
#[tokio::test]
async fn a_plain_coding_session_in_the_same_space_still_resumes() {
    let env = scratch_env();
    let space = ScratchDir::in_env_temp("scratchpad-isolation-", "plain");
    seed_row(&env, "s_plain_guard", space.path());

    // THE COMMENT THIS FILE USED TO CARRY WAS FALSE. It said the fixture catalog
    // "has no model for a resume to resolve" and that reaching the MODEL error was
    // the assertion. `native_test_catalog()` carries `fake/m1`, the resume RESOLVES
    // it and SUCCEEDS, so the `expect_err` below could never have passed — which it
    // never had to, because no `mod` line registered this file until this commit.
    // The successful resume IS the assertion: an unmarked session in a Space is not
    // refused, and the refusal is pinned by the test above, which names both the
    // tenant and the session id.
    let resumed = env
        .manager
        .resume_session("s_plain_guard", space.path().to_path_buf(), &env.sink)
        .await
        .expect("an unmarked session in a Space resumes through the coding path");
    assert_eq!(resumed.session_id, "s_plain_guard");
}

/// The guard FAILS OPEN with no `Db` attached, like the Task Assistant one: with no
/// database there is no marker to read, and a guard that refused in that state
/// would break every resume in a manager that was never wired. Asserted directly on
/// the guard rather than through `resume_session`, because a bare manager has no
/// catalog and would fail downstream on the model instead.
#[tokio::test]
async fn the_guard_fails_open_with_no_database_attached() {
    let dir = temp_config_dir();
    // A bare manager: no `attach_db`, no worker manager, no catalog.
    let manager = SessionManager::new(dir.path().to_path_buf());
    manager
        .assert_not_scratchpad_session("s_anything")
        .await
        .expect("an unwired manager has no marker to read, so it must not refuse");
}
