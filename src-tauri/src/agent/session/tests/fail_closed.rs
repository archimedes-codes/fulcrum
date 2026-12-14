//! THE TENANT FILTER'S READ PATH IS FALLIBLE, AND A HIDDEN ID IS ABSENT FROM A
//! LIST READ — the pins that say so.
//!
//! `SessionManager::list_sessions` (`mod.rs`) excludes the three narrowed
//! tenants by reading their marker rows inside ONE `spawn_blocking` closure:
//! `db.hidden_space_session_ids()` (the Task Assistant + Scratchpad set),
//! `mail.mail_sidecar_session_ids()` and `db.chat_session_ids()`. Each of those
//! three is `Result<_, _>`, and the closure's error type is ALREADY fixed by
//! `Ok::<_, crate::storage::DbError>(rows)` at the end of it — so a `?` at each
//! site costs no signature change anywhere, and a marker read that FAILS now
//! fails the whole list read instead of silently contributing an EMPTY set.
//! The difference is the direction of the leak: an empty set is not "nothing is
//! hidden", it is "the read told us nothing and we answered as though it had",
//! and every narrowed Session in the tenant then renders in the Spaces sidebar.
//!
//! WHY THESE THREE AND A FOURTH FILE. `tests/mod.rs` is ledgered at 3326 code
//! lines with ZERO headroom (ADR 0112's ratchet), so this lands as ADR 0113's
//! mirror child — the shape `parent_link.rs`, `file_policy.rs`,
//! `chat_isolation.rs`, `read_confinement.rs` and `scratchpad_isolation.rs`
//! already use — and it costs the parent module exactly ONE `mod` line.
//!
//! WHY THE FIXTURE IS A `SessionManager` OVER A RAW `Db`, copied from
//! [`super::parent_link`]'s `harness`: the read under test is a `Db` read behind
//! the manager, and Pins 4 and 5 need the `Db`'s FILE, not a `Db` verb, to break
//! a read. Two traps that fixture has to dodge and that the child cannot dodge
//! by reflex:
//!
//! 1. `super::open_db` DOES NOT RESOLVE FROM HERE. `open_db` is declared in
//!    `agent/session/tests/mod.rs`, so from a sibling child the path is
//!    `crate::agent::session::tests::open_db` (the in-repo idiom is
//!    `agent/session/naming.rs`'s fully-qualified import), NOT `super::open_db`
//!    — `tests::open_db` is not re-exported at `session::open_db`, so the
//!    sibling path fails to compile. This child needs no `open_db` anyway: it
//!    needs the db's PATH, which `open_db` does not return.
//! 2. THE SCRATCH DIR IS DECLARED FIRST, so a caller that destructures it into a
//!    `_dir` binding declared first drops it LAST — the `Db`'s SQLite file lives
//!    INSIDE the dir (the ordering rule `router.rs`'s `Harness` doc records;
//!    **Linux cannot show the failure, Windows can**). `chat_isolation.rs` and
//!    `chat_worker_e2e.rs`'s `ChatE2e` state the same rule on their own fields.
//!
//! NO `crate::commands` NAME APPEARS IN THIS FILE, and that is a decision rather
//! than an oversight: `agent_layering_census.rs` exempts any path containing
//! `/tests/` from the corpus entirely, but it also pins `TEST_SIDE_HITS = 3`, so
//! a fourth test-side naming would redden it. Driving `SessionManager::list_sessions`
//! answers the same question without spending that budget.

use std::sync::Arc;

// `open_db` used to be imported here, fully qualified, to be NAMED rather than
// used. The pin that needed the db's PATH was Pin 5 (the Chat id snapshot), and it
// is gone with the Chat tenant, so this fixture's remaining pins reach the database
// through `FailClosedEnv`'s own path field instead.
use crate::agent::SessionManager;
use crate::storage::{Db, DbError};
use crate::test_support::ScratchDir;
use crate::types::SessionInfo;

/// One Ordinary Session and one Scratchpad-marked Session, in ONE Space.
///
/// THE ORDER OF THE FIELDS IS THE POINT (see the module comment): `_dir` first so
/// it outlives `db`, `db` first so it outlives `path` — a `Connection` holding the
/// file must drop before the dir that contains it is removed.
struct FailClosedEnv {
    _dir: ScratchDir,
    db: Arc<Db>,
    path: std::path::PathBuf,
    manager: SessionManager,
}

/// A `SessionManager` over a real `Db` in a fresh scratch dir, with TWO rows
/// pre-recorded in the same Space: `s_ordinary` (nothing marks it) and
/// `s_scratchpad` (a `scratchpad_sessions` marker row pointing at that Space).
fn env() -> FailClosedEnv {
    let dir = ScratchDir::in_env_temp("fail-closed-", "persist");
    let path = dir.join("t.db");
    let db = Arc::new(Db::open(&path).expect("db should open"));
    let mut manager = SessionManager::new(dir.to_path_buf());
    manager.attach_db(db.clone());
    for id in ["s_ordinary", "s_scratchpad"] {
        db.record_session(&SessionInfo {
            session_id: id.to_string(),
            cwd: dir.to_path_buf(),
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
    // THE MARKER, keyed the way `Db::record_scratchpad_session` keys one — the
    // stored value is the canonical Space key, and this dir exists, so
    // `canonicalize` resolves it. A raw `space_path` string here would be a
    // different value from the one `list_scratchpad_sessions` looks up.
    let key = dir.path().display().to_string();
    db.record_scratchpad_session("s_scratchpad", &key)
        .expect("record the Scratchpad marker");
    FailClosedEnv {
        _dir: dir,
        db,
        path,
        manager,
    }
}

/// A second RAW connection to the fixture's file. `Db::conn` is PRIVATE, and the
/// `Db`'s own handle must not be the one that breaks the read: the pin is about
/// what SQLite answers when the table a marker read selects from is gone, not
/// about a `Db` that was handed a broken statement. The idiom is
/// `commands/history/tests/mod.rs`'s (`DROP TABLE messages`) and
/// `storage/db/tests/spaces.rs`'s (`DROP TABLE spaces`).
fn raw_conn(env: &FailClosedEnv) -> rusqlite::Connection {
    rusqlite::Connection::open(&env.path).expect("raw open of the fixture db")
}

/// PIN 3 — a hidden id is ABSENT from a list read, and the list is SMALLER than
/// the table it was read from.
///
/// The second conjunct is not decoration. The research report's rule is that a
/// pin here must assert `result.len() < all_session_count`, because a test that
/// only checks "the id is not in the list", or only that the list renders, passes
/// against code that hides NOTHING whenever the fixture's list is empty anyway:
/// absence is satisfiable by a read that returned nothing at all. Counting the
/// whole table first is what makes "absent" evidence of exclusion.
#[tokio::test]
async fn a_scratchpad_marked_session_is_absent_from_the_sidebar_snapshot() {
    let env = env();

    // THE PREMISE, asserted separately so a fixture that silently seeded nothing
    // reddens here rather than as a vacuous pass two assertions later.
    let all: Vec<String> = {
        let conn = raw_conn(&env);
        let mut stmt = conn
            .prepare("SELECT id FROM sessions ORDER BY id")
            .expect("the sessions table exists");
        let ids = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .expect("read the ids")
            .collect::<Result<Vec<_>, _>>()
            .expect("row maps");
        ids
    };
    assert_eq!(
        all,
        vec!["s_ordinary".to_string(), "s_scratchpad".to_string()],
        "the premise: the fixture holds BOTH rows, marked and unmarked"
    );
    assert!(
        env.db
            .scratchpad_session_ids()
            .expect("the marker read")
            .contains("s_scratchpad"),
        "the premise: the marker row is what makes `s_scratchpad` hidden"
    );

    let listed = env
        .manager
        .list_sessions(false)
        .await
        .expect("a healthy database lists sessions");
    let ids: Vec<&str> = listed.iter().map(|row| row.session_id.as_str()).collect();
    assert!(
        !ids.contains(&"s_scratchpad"),
        "a Scratchpad-marked Session must not render in the sidebar snapshot; got {ids:?}"
    );
    assert!(
        ids.contains(&"s_ordinary"),
        "the unmarked row in the same Space must still render — the exclusion is per \
         MARKER, not per Space; got {ids:?}"
    );
    assert!(
        listed.len() < all.len(),
        "the list is SHORTER than the table it was read from ({:?} of {}): a hidden id \
         that is merely absent from an empty read proves nothing",
        ids,
        all.len()
    );
}

/// PIN 4 — a marker read that FAILS makes the list read fail. It does not answer
/// "no sessions are hidden".
///
/// This is the card's Leak 2, and the reason the pin is worth writing: before
/// this change `db.hidden_space_session_ids().unwrap_or_default()` turned a failed
/// read into an EMPTY exclusion set, which the caller cannot tell from "this Space
/// has no narrowed Sessions". A Scratchpad Session — a real transcript, resumable
/// through the coding path — renders in the sidebar as though nothing were hidden.
///
/// The premise is a SEPARATE `matches!` so a fixture whose `DROP TABLE` did not
/// land reddens as a premise failure instead of passing for the wrong reason.
#[tokio::test]
async fn a_failing_hidden_space_read_is_an_error_and_not_an_empty_exclusion() {
    let env = env();
    {
        let conn = raw_conn(&env);
        conn.execute("DROP TABLE scratchpad_sessions", [])
            .expect("drop the table the hidden-set read selects from");
    }
    assert!(
        matches!(env.db.hidden_space_session_ids(), Err(DbError::Sqlite(_))),
        "the premise: dropping the marker table makes the storage read itself refuse"
    );

    let outcome = env.manager.list_sessions(false).await;
    assert!(
        outcome.is_err(),
        "a refused marker read must fail the LIST READ, not degrade to an empty \
         exclusion set that renders every hidden Session as visible; got Ok with {:?} \
         session(s)",
        outcome
            .as_ref()
            .map(|rows| rows
                .iter()
                .map(|row| row.session_id.clone())
                .collect::<Vec<_>>())
            .unwrap_or_default()
    );
}
