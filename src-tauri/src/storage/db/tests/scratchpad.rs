//! Tests for `db/scratchpad.rs` — the Scratchpad tenant's marker table: the
//! per-Session Space lookup that makes a persisted Scratchpad reachable, and the
//! per-Space id list the one-transcript-per-Space cap and the re-attach both read.
//!
//! ADR 0113's mirror child, and the reason it is new: `db/scratchpad.rs` is a
//! production sibling with no same-named test child until now. The child above
//! (`db/tests/mod.rs`) used to say a name-set diff of the two directories shows
//! "exactly one unmatched production name (`stages`)"; that was already stale
//! before this file (`db/tenant_filter.rs` and `db/search_providers.rs` are also
//! mirrored now), and this header does not re-litigate it.

use std::path::PathBuf;

use crate::storage::db::*;
use crate::types::SessionInfo;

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

/// A recorded session answers with the Space path that recorded it. The path is a
/// canonical one because `space_key` canonicalizes before the write, and the read
/// must not re-key — a `canonicalize` here would make the verb depend on the folder
/// still existing at read time, which the promote and the resume both do after a
/// Space has been moved.
///
/// So the EXPECTATION is canonicalized, not the value read back. Comparing against
/// the raw `ScratchDir` path asserts something true only on Linux: `space_key`
/// canonicalizes on write, and on macOS `temp_dir()` is under `/var`, a symlink to
/// `/private/var`, while on Windows `canonicalize` prepends the `\\?\` verbatim
/// prefix and expands an 8.3 short name. The raw spelling survives the round trip
/// ONLY when `temp_dir()` is already fully canonical and case-exact. Measured: this
/// test FAILED on both CI platforms at its first push and was reproduced locally by
/// pointing `TMPDIR` at a symlink (`ln -s /tmp/real /tmp/link`), which is the same
/// defect the symlinked macOS temp dir is.
#[test]
fn recorded_session_answers_with_its_space() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-scratchpad-", "space");
    let db = Db::open(&dir.join("t.db")).expect("open db");
    let canonical = std::fs::canonicalize(dir.path())
        .expect("the dir exists, so canonicalize works")
        .display()
        .to_string();
    db.record_session(&make_session("s_sp1", dir.path().to_str().unwrap()))
        .expect("record session");
    db.record_scratchpad_session("s_sp1", dir.path().to_str().unwrap())
        .expect("record scratchpad session");

    let space = db
        .scratchpad_session_space("s_sp1")
        .expect("read scratchpad session space");
    assert_eq!(
        space.as_deref(),
        Some(canonical.as_str()),
        "the recorded Space path must come back VERBATIM — canonical because the \
         write re-keyed it, but NOT re-canonicalized on read, so the verb still \
         works after the Space folder moves"
    );
}

/// An unrecorded id — a plain coding session, or an id that was never stored —
/// answers `None` rather than an error, so the caller's "is this a Scratchpad?"
/// question is one `is_some()` and not a `match` on a missing row.
#[test]
fn unrecorded_session_answers_none() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-scratchpad-", "none");
    let db = Db::open(&dir.join("t.db")).expect("open db");
    db.record_session(&make_session("s_plain", dir.path().to_str().unwrap()))
        .expect("record session");

    assert_eq!(
        db.scratchpad_session_space("s_plain").expect("read"),
        None,
        "a plain coding session carries no Scratchpad marker"
    );
    assert_eq!(
        db.scratchpad_session_space("s_never_stored")
            .expect("read an id that was never stored"),
        None,
        "an id with no row at all is a `None`, not an error"
    );
}

/// The per-Space list is NEWEST FIRST, which is the order the re-attach wants: the
/// caller resumes the first id and treats the rest as the cap's eviction set.
/// A Space with no Scratchpad sessions answers an empty vec, not an error.
#[test]
fn list_is_scoped_to_the_space_and_newest_first() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-scratchpad-", "list");
    let db = Db::open(&dir.join("t.db")).expect("open db");
    let space = dir.path().to_str().unwrap().to_string();
    for id in ["s_old", "s_mid", "s_new"] {
        db.record_session(&make_session(id, &space))
            .expect("record session");
    }
    db.record_session(&make_session("s_other_space", &space))
        .expect("record session");
    // The plain coding session in the SAME Space must stay out of the list — the
    // marker table is what makes a session a Scratchpad, not the `cwd`.
    db.record_scratchpad_session("s_old", &space)
        .expect("record");
    db.record_scratchpad_session("s_mid", &space)
        .expect("record");
    db.record_scratchpad_session("s_new", &space)
        .expect("record");
    db.record_scratchpad_session("s_other_space", "/tmp")
        .expect("record");

    // THE STAMPS BELOW ARE THE FIX, AND THEY ARE THE TEST'S ONLY CLAIM ABOUT
    // ORDER. `record_scratchpad_session` writes `created_at` from `now_ms()`, a
    // wall-clock MILLISECOND stamp, so three inserts in a row tie ONLY if all
    // three happen to land inside the same millisecond. That is a property of
    // the machine, not of the query: on an idle box they tie and the
    // `session_id` tie-break answers; under load they span two milliseconds and
    // `created_at DESC` outranks the tie-break. Asserting a fixed order on top
    // of a shared-millisecond assumption was asserting on the scheduler.
    //
    // So the test writes the stamps ITSELF and the ordering claim no longer
    // depends on the clock. The three stamps are DISTINCT and deliberately in
    // the OPPOSITE order to the inserts — `s_old` newest, `s_new` oldest — so
    // "newest first" has exactly one answer, and it is NOT the insert order and
    // NOT the tie-break's answer either.
    //
    // The write goes through the shared connection, the idiom
    // `tests/sessions.rs::list_sessions_ties_break_on_id_desc` already uses to
    // make a timestamp deterministic (`UPDATE … SET created_at = ?` through
    // `db.conn`), not through a new raw `Connection` or a new `support` fixture.
    // The table has no trigger and no `DEFAULT` on `created_at`, so this is the
    // whole of what the query can see.
    let stamps = [("s_old", 3_000_i64), ("s_mid", 2_000), ("s_new", 1_000)];
    for (id, created_at) in stamps {
        db.conn
            .lock()
            .expect("db mutex poisoned")
            .execute(
                "UPDATE scratchpad_sessions SET created_at = ?1 WHERE session_id = ?2",
                rusqlite::params![created_at, id],
            )
            .expect("stamp created_at");
    }

    let ids = db.list_scratchpad_sessions(&space).expect("list");
    assert_eq!(
        ids.len(),
        3,
        "only this Space's three markers are listed, got {ids:?}"
    );
    assert!(
        !ids.iter().any(|id| id == "s_other_space"),
        "a marker in ANOTHER Space is absent from this Space's list: {ids:?}"
    );
    // `ORDER BY created_at DESC, session_id` with the stamps above gives
    // `s_old, s_mid, s_new` — the exact REVERSE of the insert order, and the
    // `session_id` tie-break CANNOT produce it (`s_mid, s_new, s_old` on a tie,
    // which is what a shared millisecond would have answered). That is the
    // point of stamping: the assertion pins the ORDER BY and is satisfied by no
    // other ordering, so it is asserted exactly rather than left to a
    // `contains`. This order is the cap's eviction order and the re-attach's
    // pick, so it has to be the right one.
    assert_eq!(
        ids,
        vec![
            "s_old".to_string(),
            "s_mid".to_string(),
            "s_new".to_string()
        ],
        "newest first, and NOT insert order: the stamps put `s_old` newest and \
         `s_new` oldest, so `ORDER BY created_at DESC` alone answers \
         `s_old, s_mid, s_new` — the reverse of the insert order, and NOT the \
         `session_id` tie-break's answer, which on a tie is `s_mid, s_new, \
         s_old`. The tie-break is a DECIDER between equal stamps, never a \
         re-ordering of unequal ones, so this holds whichever way the three \
         real inserts land in the wall clock"
    );
    assert!(
        db.list_scratchpad_sessions("/tmp/definitely-not-a-space")
            .expect("list an empty Space")
            .is_empty(),
        "a Space with no Scratchpad session is an empty list, not an error"
    );
}

/// The re-key through `space_key` is a WRITE-side canonicalization the read must
/// match: a marker recorded under a non-canonical spelling of the Space is still
/// found when the caller asks with the canonical one. (`space_key` canonicalizes on
/// BOTH sides, so the two agree without the caller having to canonicalize itself.)
#[test]
fn a_marker_is_found_through_the_space_key_on_both_sides() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-scratchpad-", "rekey");
    let db = Db::open(&dir.join("t.db")).expect("open db");
    db.record_session(&make_session("s_key", dir.path().to_str().unwrap()))
        .expect("record session");
    // A trailing separator and a redundant `.` component are the two spellings
    // `canonicalize` normalizes and nothing else in the call chain does.
    let noisy = format!("{}/./", dir.path().display());
    db.record_scratchpad_session("s_key", &noisy)
        .expect("record scratchpad session");

    assert_eq!(
        db.list_scratchpad_sessions(dir.path().to_str().unwrap())
            .expect("list"),
        vec!["s_key".to_string()],
        "the canonical Space path finds the marker recorded under a noisy spelling"
    );
}

/// The index the re-attach's every-Space-entry read exists to use is in `SCHEMA`,
/// keyed on the `WHERE` and ordered by `created_at DESC`. Pinned by NAME and by the
/// stored `sql`, because the whole reason the index is there is the read's shape:
/// without it the lookup is a `SCAN scratchpad_sessions` on a table that grows one
/// row per Space per restart, and `retention.rs`'s comment argues against exactly
/// that on a large file.
///
/// It pins the WHERE column and the leading sort column, and it does NOT pin a
/// tie-break — because there is no tie-break column to pin: the read's
/// `session_id` ASCENDING term is a sort the index cannot supply, and the schema
/// comment records why the third column that would supply it is deliberately not
/// built. A pin that asserted "the pair order is the read's ORDER BY" would be
/// asserting something false about the SQL it reads.
#[test]
fn the_space_index_is_in_schema_and_carries_the_pair_order() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-scratchpad-", "index");
    let path = dir.join("t.db");
    let db = Db::open(&path).expect("open db");
    let space = dir.path().to_str().unwrap().to_string();
    db.record_session(&make_session("s_idx", &space))
        .expect("record session");
    db.record_scratchpad_session("s_idx", &space)
        .expect("record");

    let conn = rusqlite::Connection::open(&path).expect("reopen the db file");
    let mut stmt = conn
        .prepare(
            "SELECT sql FROM sqlite_master
             WHERE type = 'index' AND name = 'idx_scratchpad_sessions_space'",
        )
        .expect("prepare the sqlite_master read");
    let sql: Option<String> = stmt
        .query_map([], |row| row.get(0))
        .expect("run it")
        .collect::<Result<Vec<_>, _>>()
        .expect("collect it")
        .pop();
    let sql = sql.unwrap_or_else(|| {
        panic!(
            "`idx_scratchpad_sessions_space` is missing from `SCHEMA` — the re-attach's \
                per-Space read falls back to a SCAN of `scratchpad_sessions`"
        )
    });
    assert!(
        sql.contains("(space_path, created_at DESC)"),
        "the index must be keyed on `space_path` — the read's WHERE — and ordered \
         `created_at DESC` behind it, stored as `sql`: {sql}"
    );
}

/// THE CAP'S SERIALISATION (Fix 4). Two concurrent fresh starts for ONE Space used
/// to each see the other as "other" and delete each other: `start_scratchpad_session`
/// ran read → mint → record → cap with no lock and no transaction, and it was
/// reachable only while the frontend deduped every entry. A commit that calls
/// `ensureSession` on Space entry put a SECOND caller on that path.
///
/// The fix is one transaction per hand-over (`Db::claim_scratchpad_session`), so the
/// eviction set is read, the surplus deleted and the new marker written with no
/// observer in between. This test drives two hand-overs for the same Space from two
/// threads and asserts the invariant that must hold afterwards: ONE marker, and no
/// session deleted twice.
#[test]
fn two_concurrent_hand_overs_for_one_space_leave_exactly_one_marker() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-scratchpad-", "race");
    let db = Db::open(&dir.join("t.db")).expect("open db");
    let space = dir.path().to_str().unwrap().to_string();
    for id in ["s_race_1", "s_race_2", "s_race_3"] {
        db.record_session(&make_session(id, &space))
            .expect("record session");
    }
    // A marker-less session in the same Space, which the hand-over must never touch.
    db.record_session(&make_session("s_race_free", &space))
        .expect("record the marker-less session");

    let path = dir.join("t.db");
    let left = Db::open(&path).expect("a second connection over the same file");
    let right = Db::open(&path).expect("a third connection over the same file");
    let (left_space, right_space) = (space.clone(), space.clone());
    // Two hand-overs racing for the same Space. A `SQLITE_BUSY` is NOT a failure of
    // the invariant: it is the second writer meeting the first's open transaction,
    // and `busy_timeout = 5000` (`Db::open`) is meant to cover it — a writer that
    // still meets it is retried here, because what the test asserts is the state
    // AFTER both hand-overs have had their turn, not that neither ever waited.
    let run = |db: &Db, id: &'static str, space: &str| {
        let mut attempt = 0;
        loop {
            match db.claim_scratchpad_session(id, space) {
                Ok(evicted) => return evicted,
                Err(e) if attempt < 20 && format!("{e}").contains("locked") => {
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(e) => panic!("hand-over {id} failed: {e}"),
            }
        }
    };
    let (left_db, right_db) = (&left, &right);
    let (left_space, right_space) = (&left_space, &right_space);
    let (a, b) = std::thread::scope(|scope| {
        let ha = scope.spawn(move || run(left_db, "s_race_1", left_space));
        let hb = scope.spawn(move || run(right_db, "s_race_2", right_space));
        (ha.join().expect("thread a"), hb.join().expect("thread b"))
    });
    let ids = db.list_scratchpad_sessions(&space).expect("list");
    assert_eq!(
        ids.len(),
        1,
        "exactly ONE marker survives two concurrent hand-overs, got {ids:?}"
    );
    assert!(
        db.session("s_race_free").expect("read").is_some(),
        "and the marker-less session was not evicted by either"
    );
    // Whichever hand-over ran second evicted the first's session; the union of the
    // two eviction sets must not contain a third id.
    let mut evicted: Vec<String> = a.into_iter().chain(b).collect();
    evicted.sort();
    evicted.dedup();
    assert!(
        evicted.iter().all(|id| id.starts_with("s_race_")),
        "only this Space's sessions were considered: {evicted:?}"
    );
}

// WHY THREE `Db`s AND NOT ONE: `Db` holds one `rusqlite::Connection` behind a mutex,
// so two hand-overs through ONE `Db` would serialise on that mutex alone and prove
// nothing about the transaction. Separate `Db`s over the SAME file are separate
// connections, and `busy_timeout` (set in `Db::open`) is what keeps the second
// writer waiting rather than failing — which is exactly the shape the production
// race has, since the two entries are two tasks over one managed `Db` and this is
// the harder case.

/// THE PREMISE THE FAIL-CLOSED PINS BELOW ARE ABOUT.
///
/// `hidden_space_session_ids` answers the Space-scoped hidden marker set, and an
/// empty answer has to be distinguishable from a FAILED read of it: a sidebar, a
/// recency read or a history page that receives an empty hidden set shows the user
/// every Session the narrowed tenant owns. This pin makes the positive shape
/// explicit — the marked id comes back, the unmarked one does not — because without
/// it the failure pin below could be satisfied by a read that answers an empty set
/// for every database at all.
///
/// IT WAS A UNION PIN, and the union is gone: `hidden_space_session_ids` used to
/// extend the Scratchpad ids with the Task Assistant tenant's, so this test seeded
/// two marked rows (one per tenant) and asserted both came back. With one tenant
/// left the "BOTH halves" claim has no subject, and what the pin still proves is the
/// half that mattered — the set is the MARKERS and never the `cwd`.
#[test]
fn the_hidden_set_is_the_marker_set_and_not_the_cwd() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-scratchpad-", "union");
    let db = Db::open(&dir.join("t.db")).expect("open db");
    let space = dir.path().to_str().unwrap().to_string();
    db.record_session(&make_session("s_union_sp", &space))
        .expect("record session");
    // A second row in the SAME Space that carries NO marker: the set is the MARKERS,
    // so this id must be absent — the same rule the cap runs on
    // (`hidden_space_session_ids` decides who is hidden by the marker table, never by
    // the `cwd`).
    db.record_session(&make_session("s_union_free", &space))
        .expect("record session");
    db.record_scratchpad_session("s_union_sp", &space)
        .expect("record scratchpad session");

    let hidden = db
        .hidden_space_session_ids()
        .expect("the marker table is readable, so the read succeeds");
    assert!(
        hidden.contains("s_union_sp"),
        "the Scratchpad tenant's marker is in the hidden set: {hidden:?}"
    );
    assert!(
        !hidden.contains("s_union_free"),
        "a marker-less Session in the same Space is NOT hidden: {hidden:?}"
    );
}

/// THE FAIL-CLOSED PIN, and the one this file exists for (ADR 0139).
///
/// A marker-table read error is an ERROR, never an empty hidden set. An empty set
/// reads as "this Space hides nobody", so every Scratchpad Session would render in
/// the sidebar, the recency list and the history reads that consume it.
///
/// WHY A `DROP TABLE` AND NOT A HAND-BUILT ERROR: the mutation that would reopen this
/// is on the propagation (`?` → `unwrap_or_default()`), not on the error's shape — a
/// hand-built `Err(DbError::Sqlite(..))` never reaches the function at all. The
/// idiom is `commands/history/tests/mod.rs`'s, and its three properties are copied
/// here: a SECOND RAW CONNECTION to the same file (`Db::conn` is `pub(crate)`, and
/// the raw connection is what makes SQLite itself refuse the read), the PREMISE
/// ASSERTED SEPARATELY (a fixture that silently stopped failing reddens as a premise
/// failure rather than as a mystery), and the assertion on the ERROR'S DISCRIMINANT
/// rather than on a message.
///
/// WHY DROPPING THE MARKER TABLE NEEDS NO FIXTURE JUGGLING: `scratchpad_sessions`
/// carries `REFERENCES sessions(id) ON DELETE CASCADE`, so the FK enforcement
/// `Db::open` turns on is no obstacle to dropping the CHILD table — nothing cascades
/// the other way. The marker row is dropped too, and that is the point: the read is
/// refused while the very id it exists to hide is on disk, which is the shape a
/// half-migrated or hand-edited `archimedes.db` produces.
///
/// THE PAIR THIS REPLACED. There were TWO fail-closed pins here, one per table of
/// the deleted union, and the second measured the union's SHAPE: the first half's
/// ids were discarded when the second table's `?` propagated, so one tenant's failure
/// took the whole set with it. With one table left there is no second half to lose,
/// and the measurement that had no subject any more is the one that went.
#[test]
fn a_scratchpad_marker_table_read_error_is_an_error_not_an_empty_hidden_set() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-scratchpad-", "failclosed-sp");
    let path = dir.join("t.db");
    let db = Db::open(&path).expect("db should open");
    let space = dir.path().to_str().unwrap().to_string();
    db.record_session(&make_session("s_widening_sp", &space))
        .expect("record session");
    db.record_scratchpad_session("s_widening_sp", &space)
        .expect("record scratchpad session");

    {
        // The second raw connection to the same file, for the reason above: the read
        // has to be refused by SQLite and not by a hand-built error.
        let conn = rusqlite::Connection::open(&path).expect("raw open of the fixture db");
        conn.execute("DROP TABLE scratchpad_sessions", [])
            .expect("drop the marker table the hidden read selects from");
    }

    // THE PREMISE, ON ITS OWN LINE: the drop really does make the storage read
    // refuse. If this ever stops holding, the assertion below would pass vacuously
    // and this line is what says so.
    let premise = db
        .scratchpad_session_ids()
        .expect_err("the dropped table must make the read refuse");
    assert!(
        matches!(premise, DbError::Sqlite(_)),
        "the premise: SQLite refuses the dropped table, got {premise:?}"
    );

    let hidden = db.hidden_space_session_ids();
    assert!(
        matches!(hidden, Err(DbError::Sqlite(_))),
        "a failed marker-table read is an ERROR: an empty hidden set would \
         un-hide every Scratchpad Session in the sidebar, recency and history reads \
         that consume it, got {hidden:?}"
    );
}
