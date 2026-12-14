//! Tests for `db/migrations.rs`: the one-time `todos_json` backfill, the
//! `sessions.ready` gate and its marker conversion, the two `sort_order` seeds
//! (ADR 0073, ADR 0075), and the `sessions.is_subagent` gate's arrival value.
//!
//! The data steps are the sibling half of a gate — `gate` commits the `ALTER` and
//! the data step as ONE transaction — so these tests are about re-open behaviour:
//! a seed that ran twice would duplicate the ADR 0075 numbers.
//!
//! The `is_subagent` test sits here rather than in [`super::open`], where the
//! other per-column gate tests live, for a size reason and a subject reason:
//! `open.rs` is the largest un-ledgered child in this tree and the derivation
//! added to it, and this file is the one whose subject is "what the gate's data
//! step leaves behind" — which is exactly what `is_subagent`'s `DEFAULT 0`
//! assertion is.

use crate::storage::db::*;
use rusqlite::params;

use super::support::*;

#[test]
fn legacy_db_migration_backfills_newest_non_read_todos_once() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-todos-backfill-", "scratch");
    let path = dir.join("t.db");

    // Pre-migration DB: WITHOUT todos_json
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "CREATE TABLE sessions (
            id TEXT PRIMARY KEY,
            cwd TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            title TEXT,
            capabilities_json TEXT NOT NULL,
            archived INTEGER NOT NULL DEFAULT 0,
            context_usage_json TEXT,
            is_subagent INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE messages (
            id INTEGER PRIMARY KEY,
            session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
            kind TEXT NOT NULL,
            message_key TEXT,
            payload_json TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            UNIQUE(session_id, kind, message_key)
        );
        CREATE TABLE native_messages (
            session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
            seq INTEGER NOT NULL,
            role TEXT NOT NULL,
            content_json TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            UNIQUE(session_id, seq)
        );
        CREATE TABLE spaces (
            path TEXT PRIMARY KEY,
            created_at INTEGER NOT NULL,
            last_opened_at INTEGER NOT NULL,
            trusted INTEGER NOT NULL DEFAULT 0
        );",
    )
    .unwrap();

    // Main session s1, subagent session s_child, empty session s_empty
    conn.execute(
        "INSERT INTO sessions (id, cwd, created_at, capabilities_json, is_subagent) VALUES ('s1', '/tmp', 1, '{}', 0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO sessions (id, cwd, created_at, capabilities_json, is_subagent) VALUES ('s_child', '/tmp', 1, '{}', 1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO sessions (id, cwd, created_at, capabilities_json, is_subagent) VALUES ('s_empty', '/tmp', 1, '{}', 0)",
        [],
    )
    .unwrap();

    // For s1:
    // (1) oldest write with task1
    conn.execute(
        "INSERT INTO messages (id, session_id, kind, message_key, payload_json, created_at) VALUES (1, 's1', 'tool-call', 'tc1', '{\"title\":\"manage_todo_list\",\"rawInput\":{\"operation\":\"write\",\"todoList\":[{\"content\":\"task1\",\"status\":\"pending\"}]}}', 1)",
        [],
    )
    .unwrap();
    // (2) newer with operation: 'read'
    conn.execute(
        "INSERT INTO messages (id, session_id, kind, message_key, payload_json, created_at) VALUES (2, 's1', 'tool-call', 'tc2', '{\"title\":\"manage_todo_list\",\"rawInput\":{\"operation\":\"read\",\"todoList\":[]}}', 2)",
        [],
    )
    .unwrap();
    // (3) newest write with task2
    conn.execute(
        "INSERT INTO messages (id, session_id, kind, message_key, payload_json, created_at) VALUES (3, 's1', 'tool-call', 'tc3', '{\"title\":\"manage_todo_list\",\"rawInput\":{\"operation\":\"write\",\"todoList\":[{\"content\":\"task2\",\"status\":\"in_progress\",\"description\":\"d2\"}]}}', 3)",
        [],
    )
    .unwrap();
    // (4) malformed payload_json row
    conn.execute(
        "INSERT INTO messages (id, session_id, kind, message_key, payload_json, created_at) VALUES (4, 's1', 'tool-call', 'tc4', 'not valid json at all { manage_todo_list', 4)",
        [],
    )
    .unwrap();

    // For s_child: write row
    conn.execute(
        "INSERT INTO messages (id, session_id, kind, message_key, payload_json, created_at) VALUES (5, 's_child', 'tool-call', 'tc_c', '{\"title\":\"manage_todo_list\",\"rawInput\":{\"operation\":\"write\",\"todoList\":[{\"content\":\"child_task\",\"status\":\"pending\"}]}}', 5)",
        [],
    )
    .unwrap();

    drop(conn);

    // Open via Db::open: Db::open succeeds despite the malformed row
    let db = Db::open(&path).expect("Db::open should succeed");

    // s1 holds task2 (the newest non-read write)
    let s1_todos = db
        .session_todos("s1")
        .expect("session_todos should succeed");
    assert!(s1_todos.is_some(), "s1 should have backfilled todos");
    let val: serde_json::Value = serde_json::from_str(&s1_todos.unwrap()).unwrap();
    assert_eq!(
        val,
        serde_json::json!([{"content":"task2","status":"in_progress","description":"d2"}])
    );

    // s_child's session_todos is None (subagents never backfilled)
    assert_eq!(db.session_todos("s_child").unwrap(), None);

    // s_empty ends with todos_json == None
    assert_eq!(db.session_todos("s_empty").unwrap(), None);

    // Mutate s1's todos_json with a sentinel
    db.record_session_todos("s1", Some("sentinel")).unwrap();
    drop(db);

    // Re-open Db::open(&path): assert the sentinel survived (proves backfill does NOT re-run)
    let db2 = Db::open(&path).expect("re-open should succeed");
    assert_eq!(
        db2.session_todos("s1").unwrap(),
        Some("sentinel".to_string())
    );
}

/// (sort_order) A pre-existing database is seeded in the order the user
/// was ALREADY looking at for sessions: last activity (the `COALESCE`
/// expression) then `id DESC`. That order is neither `id DESC` alone nor
/// `created_at DESC` alone, so the assertion pins the whole expression.
///
/// The fixture is `SCHEMA_WITHOUT_SESSION_SORT_ORDER`: `sessions` lacks
/// `sort_order` (the gate under test) while `spaces` — empty here — already
/// CARRIES its own, so the SPACE seed stays silent and this test observes the
/// session seed alone.
#[test]
fn sort_order_seeded_in_the_old_session_order_on_a_preexisting_db() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-sortsess-test-", "scratch");
    // A cwd that does not exist on disk: the phase-11 space backfill skips
    // it, so the fixture stays about sessions only.
    // The OLDEST-created session (`s_old_used`) is the most recently USED one.
    let path = preexisting_db(
        &dir,
        SCHEMA_WITHOUT_SESSION_SORT_ORDER,
        "INSERT INTO sessions (id, cwd, created_at, capabilities_json, is_subagent) \
         VALUES ('s_old_used', '/x/nope-not-a-folder', 1000, '{}', 0);
         INSERT INTO sessions (id, cwd, created_at, capabilities_json, is_subagent) \
         VALUES ('s_stale', '/x/nope-not-a-folder', 2000, '{}', 0);
         INSERT INTO sessions (id, cwd, created_at, capabilities_json, is_subagent) \
         VALUES ('s_fresh', '/x/nope-not-a-folder', 3000, '{}', 0);
         INSERT INTO messages (session_id, kind, message_key, payload_json, created_at) \
         VALUES ('s_old_used','user',NULL,'{}',9999);",
    );

    let db = Db::open(&path).expect("the sort_order seed must not brick startup");
    // The column is in place (the gate's own ALTER), like every other gate test
    // in this cluster asserts.
    let has: i64 = db
        .conn
        .lock()
        .expect("db mutex poisoned")
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name = 'sort_order'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        has, 1,
        "the sessions.sort_order column is in place after the migration"
    );
    let ids: Vec<String> = raw_column(
        &db,
        "SELECT id FROM sessions ORDER BY sort_order ASC, id DESC",
    );
    assert_eq!(
        ids,
        vec!["s_old_used", "s_fresh", "s_stale"],
        "the seed numbers the sessions in the OLD display order \
         (last activity DESC, then id DESC)"
    );
    // The ADR 0075 NUMBERS themselves, not just their order (the space twin
    // above pins the same shape): the seed writes 0-based positions.
    assert_eq!(
        (
            sort_order_of(&db, "sessions", "id", "s_old_used"),
            sort_order_of(&db, "sessions", "id", "s_fresh"),
            sort_order_of(&db, "sessions", "id", "s_stale"),
        ),
        (0, 1, 2),
        "the session seed numbers the rows 0, 1, 2 in the old display order"
    );
    // ...and a SECOND open is a clean no-op: the pragma gate is closed, so the
    // seed does not re-run and cannot renumber the rows.
    drop(db);
    let db = Db::open(&path).expect("a re-open of the seeded db must succeed");
    assert_eq!(
        (
            sort_order_of(&db, "sessions", "id", "s_old_used"),
            sort_order_of(&db, "sessions", "id", "s_fresh"),
            sort_order_of(&db, "sessions", "id", "s_stale"),
        ),
        (0, 1, 2),
        "the re-open does not re-run the session seed — the numbers are untouched"
    );
    // Isolation, asserted rather than assumed: the fixture seeded no space
    // rows and every cwd is uncanonicalizable, so the space seed had nothing to
    // number and the backfill had nothing to insert.
    assert_eq!(
        raw_scalar(&db, "SELECT COUNT(*) FROM spaces"),
        0,
        "no space row exists, so the space seed could not have influenced \
         anything this test reads"
    );
}

/// (hazard H1) The seed renumbers EVERY session row, hidden subagent rows
/// included — no `WHERE`. `MAX + 1` is global and `ensure_session_row`
/// routes subagent rows through `record_session`, so a hidden row already
/// consumes a number: seeding only the visible rows would duplicate
/// values and tie them with the visible row at 0.
#[test]
fn sort_order_seed_numbers_subagent_rows_too() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-sortsub-test-", "scratch");
    let path = dir.join("t.db");
    create_pre_sort_order_db(&path);
    let conn = Connection::open(&path).expect("raw open of the fixture db");
    for (id, is_subagent) in [("s_main_1", 0_i64), ("s_main_2", 0), ("s_sub", 1)] {
        conn.execute(
            "INSERT INTO sessions (id, cwd, created_at, capabilities_json, is_subagent) \
             VALUES (?1, '/x/nope-not-a-folder', 1, '{}', ?2)",
            params![id, is_subagent],
        )
        .expect("fixture session row");
    }
    drop(conn);

    let db = Db::open(&path).expect("the seed must number hidden rows too");
    let conn = db.conn.lock().expect("db mutex poisoned");
    let total: i64 = conn
        .query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))
        .expect("count sessions");
    let distinct: i64 = conn
        .query_row(
            "SELECT COUNT(DISTINCT sort_order) FROM sessions",
            [],
            |row| row.get(0),
        )
        .expect("count distinct sort_order");
    let at_zero: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sessions WHERE sort_order = 0",
            [],
            |row| row.get(0),
        )
        .expect("count rows at sort_order 0");
    assert_eq!(total, 3, "three fixture rows are stored");
    assert_eq!(
        distinct, 3,
        "every row (the hidden subagent row included) got its own number"
    );
    assert_eq!(
        at_zero, 1,
        "exactly one row sits at 0 — no tie with the hidden row"
    );
}

/// (fulcrum#20 prerequisite, spec §7 step 4) The ADR 0073 todos backfill matches
/// BOTH tool names, permanently.
///
/// `manage_todo_list` is frozen (ADR 0093) because the predicate below reads it
/// out of rows ALREADY WRITTEN in users' databases. When fulcrum#20 renames the
/// tool to `manage_checklist`, new rows arrive under the new spelling — and a
/// predicate that names only the old one backfills NOTHING for them: the
/// Checklist comes up empty after an upgrade, the migration reports success, and
/// no error is raised. That is the silent data loss ADR 0093 was written about,
/// and it is why this widening must RELEASE BEFORE the tag bump that carries the
/// rename.
///
/// Both literal sites are pinned here, because widening only one is the trap:
/// the SQL `LIKE` is the pre-filter and the JSON `title` comparison is the real
/// match. Widen only the SQL and the JSON arm skips every checklist row; widen
/// only the JSON and the SQL pre-filter never returns it. The two rows below are
/// deliberately in DIFFERENT sessions so a one-sided widening fails on one of
/// them rather than passing on an accident.
#[test]
fn legacy_db_migration_backfills_both_manage_todo_list_and_manage_checklist() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-checklist-backfill-", "scratch");
    let path = dir.join("t.db");

    // Pre-migration DB WITHOUT `todos_json` — the same fixture shape
    // `legacy_db_migration_backfills_newest_non_read_todos_once` uses, so this
    // test drives the real `Db::open` gate + backfill and not a helper.
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "CREATE TABLE sessions (
            id TEXT PRIMARY KEY,
            cwd TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            title TEXT,
            capabilities_json TEXT NOT NULL,
            archived INTEGER NOT NULL DEFAULT 0,
            context_usage_json TEXT,
            is_subagent INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE messages (
            id INTEGER PRIMARY KEY,
            session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
            kind TEXT NOT NULL,
            message_key TEXT,
            payload_json TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            UNIQUE(session_id, kind, message_key)
        );
        CREATE TABLE native_messages (
            session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
            seq INTEGER NOT NULL,
            role TEXT NOT NULL,
            content_json TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            UNIQUE(session_id, seq)
        );
        CREATE TABLE spaces (
            path TEXT PRIMARY KEY,
            created_at INTEGER NOT NULL,
            last_opened_at INTEGER NOT NULL,
            trusted INTEGER NOT NULL DEFAULT 0
        );",
    )
    .unwrap();
    let insert_session = |id: &str| {
        conn.execute(
            "INSERT INTO sessions (id, cwd, created_at, capabilities_json, is_subagent) \
             VALUES (?1, '/tmp', 1, '{}', 0)",
            [id],
        )
        .unwrap();
    };
    insert_session("s_old");
    insert_session("s_new");
    insert_session("s_new_read");

    // The OLD spelling, in its own session.
    conn.execute(
        "INSERT INTO messages (id, session_id, kind, message_key, payload_json, created_at) \
         VALUES (1, 's_old', 'tool-call', 'tc_old', \
         '{\"title\":\"manage_todo_list\",\"rawInput\":{\"operation\":\"write\",\"todoList\":[{\"content\":\"old task\",\"status\":\"pending\"}]}}', 1)",
        [],
    ).unwrap();
    // The NEW spelling, in a DIFFERENT session — this is the row a one-sided
    // widening loses, and losing it is silent.
    conn.execute(
        "INSERT INTO messages (id, session_id, kind, message_key, payload_json, created_at) \
         VALUES (2, 's_new', 'tool-call', 'tc_new', \
         '{\"title\":\"manage_checklist\",\"rawInput\":{\"operation\":\"write\",\"todoList\":[{\"content\":\"checklist task\",\"status\":\"in_progress\"}]}}', 2)",
        [],
    ).unwrap();
    // The NEW spelling with `operation: "read"` — the read-skip rule must survive
    // the widening, or a read would overwrite a real write.
    conn.execute(
        "INSERT INTO messages (id, session_id, kind, message_key, payload_json, created_at) \
         VALUES (3, 's_new_read', 'tool-call', 'tc_read', \
         '{\"title\":\"manage_checklist\",\"rawInput\":{\"operation\":\"read\",\"todoList\":[]}}', 3)",
        [],
    ).unwrap();
    drop(conn);

    let db = Db::open(&path).expect("Db::open should succeed");

    let old = db.session_todos("s_old").expect("session_todos").expect(
        "the OLD spelling still backfills — the widening is a widen, not a replace; \
         dropping it is the same data loss arriving from the other side",
    );
    assert!(
        old.contains("old task"),
        "s1 keeps its manage_todo_list backfill; got {old}"
    );

    let new = db
        .session_todos("s_new")
        .expect("session_todos")
        .expect("the manage_checklist row must backfill too (fulcrum#20)");
    assert!(
        new.contains("checklist task"),
        "a manage_checklist write backfills exactly like a manage_todo_list one; got {new}"
    );

    assert_eq!(
        db.session_todos("s_new_read").expect("session_todos"),
        None,
        "the operation:read skip applies to the NEW name too — widening the match \
         must not widen what counts as a write"
    );
}

/// (the frozen names stay frozen) the widening adds a SECOND literal; it renames
/// nothing. `manage_todo_list` must still appear in the predicate, or every
/// pre-rename install loses its Checklist — ADR 0093's whole point.
#[test]
fn backfill_predicate_names_both_literals_and_renames_nothing() {
    // Reads `db/migrations.rs`, the sibling the ADR 0113 split moved the backfill
    // into. THE SLICE IS SCOPED BY `"\npub(super) fn "`, MEASURED, not guessed:
    // this file holds FOUR items now (the `ready` backfill arrived beside the other
    // three) and all four are `pub(super) fn` at column 0, so `"\nfn "` — the
    // delimiter this pin used while the code still
    // lived in the single `db.rs` — occurs ZERO times here and the slice silently
    // ran to end of file (6,736 of 8,307 chars: the backfill body PLUS both seed
    // functions PLUS the `///` doc comments above them — 17 `///` lines in the
    // slice against the body's own 7). It did NOT include the module doc comment:
    // `//!` occurs ZERO times in that slice, the module doc sits above the first
    // item and the slice starts inside `backfill_session_todos`. What it graded was
    // 81% of the file instead of the body. It worked at base only because the old
    // `db.rs` held ~20 column-0 `fn` items, and the next one after
    // `backfill_session_todos` happened to terminate the body there. The boundary is
    // asserted below so the next move fails LOUDLY instead of silently widening again.
    let source = include_str!("../migrations.rs");
    let fn_body = source
        .split("fn backfill_session_todos")
        .nth(1)
        .expect("the backfill function")
        .split("\npub(super) fn ")
        .next()
        .expect("the backfill body");
    // THE BOUNDARY ASSERTION — and it is written so that it CAN fail, which the
    // version it replaces could not. That one read
    // `assert!(!fn_body.contains("\npub(super) fn "))`, and `fn_body` is produced BY
    // `.split("\npub(super) fn ").next()`: the text before the first separator can
    // not contain that separator, so the assertion held on every possible input,
    // including the widened 6,736-char slice it was there to catch. A pin that
    // passes on the broken thing is worse than no pin.
    //
    // THIS ONE HAS TEETH, both halves measured at this commit: the correct 4,824-char
    // body contains NO `"fn "` at all (it is one function's statements — the SQL, the
    // loop, the two literals), while the widened 6,736-char slice contains it, because
    // what it swallowed was two further `pub(super) fn` declarations. So reverting the
    // delimiter to the old `"\nfn "` turns this assertion RED rather than leaving it
    // quietly true, which is the whole job of a boundary check.
    //
    // It is deliberately blunt: a nested `fn` added INSIDE the backfill body would
    // trip it too. That is the accepted cost, not an oversight — a body that has grown
    // an item of its own is exactly the moment the delimiter deserves a second look, and
    // the right response is to re-measure the slice and widen this assertion ON PURPOSE,
    // never to delete it. (Asserting instead that the slice ENDS on `}` was tried and is
    // wrong: the body runs to the separator, so it ends on the next item's `///` doc
    // line, not on a brace.)
    assert!(
        !fn_body.contains("fn "),
        "the slice escaped `backfill_session_todos` and ran into the next item — \
         the body terminator matched nothing, so the pin below would be grading a \
         whole file instead of a body (a body of ONE function contains no `fn `)"
    );
    assert!(
        !fn_body.contains("seed_space_sort_order"),
        "the slice is the backfill body alone — the seed siblings must not be in it"
    );
    assert!(
        fn_body.contains("manage_todo_list"),
        "the OLD literal must stay in the predicate — rows already written under it \
         are never rewritten (ADR 0093)"
    );
    assert!(
        fn_body.contains("manage_checklist"),
        "the NEW literal must be there too, permanently (fulcrum#20)"
    );
    // BOTH sites, counted rather than eyeballed: the SQL pre-filter and the JSON
    // title comparison. One of the two is the trap the other cannot cover.
    assert!(
        fn_body.contains("payload_json LIKE '%manage_todo_list%'")
            && fn_body.contains("payload_json LIKE '%manage_checklist%'"),
        "the SQL pre-filter must LIKE both names"
    );
    assert!(
        fn_body.contains("Some(\"manage_todo_list\")")
            || fn_body.contains("\"manage_todo_list\" |"),
        "the JSON title comparison must still accept the old name"
    );
    assert!(
        fn_body.contains("\"manage_checklist\"") || fn_body.contains("| \"manage_checklist\""),
        "the JSON title comparison must accept the new name too"
    );
    // `todos_json` is the third frozen name (a COLUMN) and this task never touches
    // a gate or a column name. TWO READ TARGETS, because the two halves of the risk
    // live in two files: the predicate this pin just scoped lives in `migrations.rs`
    // and the FROZEN DDL — the one place a rename could actually be written — is the
    // `SCHEMA` const, which `db/mod.rs` kept when the split moved the data steps
    // here. The first arm says no migration renames the column; the second is the
    // arm that carries the ADR 0093 weight. Reading only `migrations.rs` (what the
    // split left behind) let a rename inside `SCHEMA` pass the whole lib suite: the
    // behavioural tests stayed green because `db/mod.rs`'s gate re-adds the column
    // by `ALTER TABLE`, so this source-text arm was the ONLY guard.
    assert!(
        !source.contains("checklist_json"),
        "no migration step may rename the column (ADR 0093)"
    );
    assert!(
        !SCHEMA.contains("checklist_json"),
        "sessions.todos_json is FROZEN (ADR 0093) — no column rename here"
    );
}

/// (the `is_subagent` gate) a pre-existing database whose `sessions` table
/// predates the `is_subagent` column must open CLEANLY, and EVERY pre-existing
/// row must arrive with the flag OFF.
///
/// THIS PIN EXISTS BECAUSE THE GATE HAD NO ASSERTION AT ALL. Measured before it
/// was written: no test anywhere asserted anything about this gate's outcome. The
/// column was merely ABSENT from several other fixtures' `CREATE TABLE sessions`,
/// so the `ALTER` ran as an unasserted side effect of someone else's test and
/// nothing read the result. `each_cluster_schema_omits_exactly_one_gated_column`
/// records that finding per column; this is the one of the four it names that was
/// genuinely uncovered rather than covered elsewhere.
///
/// `false` — not `true` — is the load-bearing half, and the consequence of
/// getting it backwards is the whole session list vanishing. `list_sessions`
/// filters `is_subagent = 0`, so a column that arrived `1` (or a gate that
/// backfilled `1`) would hide every session a person already had on the launch
/// after they upgraded — ADR 0025 §6's "no data migration" is exactly this
/// decision, and `dflt_value` is pinned below for the same reason the
/// `prompt_prefix` and auto-guard pins exist: the `!s.is_subagent` assertions
/// would ALSO pass under a `DEFAULT 1` plus a `UPDATE … = 0` backfill, so without
/// the `dflt_value` arm a later "improvement" could invert the migration's meaning
/// and stay green.
///
/// The fixture is `SCHEMA_WITHOUT_IS_SUBAGENT`: every OTHER gated column is
/// present, so the sibling gates stay silent and this test observes its own gate.
///
/// WHY THIS SITE PANICS ON A POISONED MUTEX (AGENTS.md's poisoned-mutex rule):
/// the lock guards `Db`'s ONE shared `rusqlite::Connection` — a single, shared
/// resource a panic mid-transaction can leave genuinely unusable — so this
/// `.expect` panics rather than recovering, matching every other site in this
/// tree; the worked example to cite is the production `record_messages_batch`.
#[test]
fn the_is_subagent_gate_arrives_zero_for_every_pre_existing_session() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-subagent-gate-", "scratch");
    let path = preexisting_db(
        &dir,
        SCHEMA_WITHOUT_IS_SUBAGENT,
        "INSERT INTO sessions (id, cwd, created_at, capabilities_json) \
         VALUES ('s1', '/x/nope-not-a-folder', 1, '{}');\n\
         INSERT INTO sessions (id, cwd, created_at, capabilities_json) \
         VALUES ('s2', '/x/nope-not-a-folder', 2, '{}');\n",
    );

    {
        let db = Db::open(&path).expect("the is_subagent gate runs on open");
        let has: i64 = db
            .conn
            .lock()
            .expect("db mutex poisoned")
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name = 'is_subagent'",
                [],
                |row| row.get(0),
            )
            .expect("pragma_table_info should read");
        assert_eq!(
            has, 1,
            "the `is_subagent` column is in place after the gate"
        );

        // The DDL's DEFAULT, pinned directly rather than inferred from the reads.
        let default_value: Option<String> = db
            .conn
            .lock()
            .expect("db mutex poisoned")
            .query_row(
                "SELECT dflt_value FROM pragma_table_info('sessions') WHERE name = 'is_subagent'",
                [],
                |row| row.get(0),
            )
            .expect("pragma_table_info should read");
        assert_eq!(
            default_value.as_deref(),
            Some("0"),
            "`is_subagent` arrives `DEFAULT 0` — an existing row IS a main session \
             (ADR 0025 §6: no data migration)"
        );

        let rows = db.list_sessions(true).expect("list_sessions");
        assert_eq!(rows.len(), 2, "the two pre-existing rows survived");
        assert!(
            rows.iter().all(|s| !s.is_subagent),
            "every migrated row reads `is_subagent == false` — a row that arrived \
             `true` would be filtered out of `list_sessions` and the session would \
             vanish from the list after an upgrade; got {:?}",
            rows.iter()
                .map(|s| (s.id.clone(), s.is_subagent))
                .collect::<Vec<_>>()
        );
        // The read itself is the proof the flag is 0 and not merely present:
        // `list_sessions` filters `is_subagent = 0`, so a row that arrived `1`
        // could not be returned here at all — the count above would be 0.
        assert_eq!(
            raw_scalar(&db, "SELECT COUNT(*) FROM sessions WHERE is_subagent = 1"),
            0,
            "NOT ONE row was migrated into the subagent flag — the gate carries no \
             backfill and the DEFAULT holds"
        );
    }

    // A SECOND open of the already-migrated file is a clean no-op (the
    // `pragma_table_info` probe skips the `ALTER`), and nothing flipped.
    let db = Db::open(&path).expect("a re-open of the migrated db must succeed");
    assert_eq!(
        db.list_sessions(true).expect("list_sessions").len(),
        2,
        "the gate ran once, not twice, and the rows are still visible"
    );
}

/// (the `ready` gate) a pre-existing database whose `sessions` table predates the
/// `ready` column must open CLEANLY (the one-time migration adds the column), and
/// every pre-existing row must read `ready IS NULL`.
///
/// `NULL` — not `0` — is the load-bearing half, and it is the argument
/// `cost_usd_column_migration_on_a_preexisting_db` in [`super::open`] makes about a
/// phantom `$0.00`, one column over: `NULL` means "this Session never claimed to be
/// done", which is the truth for every row written before this column existed, while
/// `0` is an ANSWER — "it was re-checked and it is not ready" — about work nobody
/// re-checked. A `DEFAULT 0` would migrate a whole history into a claim nobody made.
/// The migration therefore has NO `DEFAULT`, and the `dflt_value` arm below pins that
/// directly rather than inferring it from the reads (the `cost_usd` pin's reason: the
/// `NULL` reads below would ALSO pass under a `DEFAULT 0` plus an
/// `UPDATE … = NULL` backfill someone later "improved").
///
/// The fixture is `SCHEMA_WITHOUT_READY`: every OTHER gated column is present, so
/// the sibling gates stay silent and this test observes its own gate.
///
/// WHY THIS SITE PANICS ON A POISONED MUTEX (AGENTS.md's poisoned-mutex rule): the
/// lock guards `Db`'s ONE shared `rusqlite::Connection` — a single, shared resource a
/// panic mid-transaction can leave genuinely unusable — so this `.expect` panics
/// rather than recovering, matching every other site in this tree; the worked example
/// to cite is the production `record_messages_batch`.
#[test]
fn the_ready_gate_arrives_null_for_every_pre_existing_session() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-ready-gate-", "scratch");
    let path = preexisting_db(
        &dir,
        SCHEMA_WITHOUT_READY,
        "INSERT INTO sessions (id, cwd, created_at, capabilities_json) \
         VALUES ('s1', '/x/nope-not-a-folder', 1, '{}');\n\
         INSERT INTO sessions (id, cwd, created_at, capabilities_json) \
         VALUES ('s2', '/x/nope-not-a-folder', 2, '{}');\n",
    );

    {
        let db = Db::open(&path).expect("the ready gate runs on open");
        let has: i64 = db
            .conn
            .lock()
            .expect("db mutex poisoned")
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name = 'ready'",
                [],
                |row| row.get(0),
            )
            .expect("pragma_table_info should read");
        assert_eq!(has, 1, "the `ready` column is in place after the gate");

        // The DDL's DEFAULT, pinned directly rather than inferred from the reads.
        let default_value: Option<String> = db
            .conn
            .lock()
            .expect("db mutex poisoned")
            .query_row(
                "SELECT dflt_value FROM pragma_table_info('sessions') WHERE name = 'ready'",
                [],
                |row| row.get(0),
            )
            .expect("pragma_table_info should read");
        assert_eq!(
            default_value, None,
            "`ready` has NO column DEFAULT — NULL means 'never claimed', 0 means \
             'checked and not ready'"
        );

        // Neither row carried a `ready` marker, so neither was backfilled: the
        // gate's data step writes `1` for a match and NOTHING for a non-match.
        assert_eq!(
            raw_scalar(&db, "SELECT COUNT(*) FROM sessions WHERE ready IS NULL"),
            2,
            "both pre-existing rows read NULL — the backfill never writes 0 or NULL \
             to a non-match, they are simply left absent"
        );
        assert_eq!(
            raw_scalar(&db, "SELECT COUNT(*) FROM sessions WHERE ready = 1"),
            0,
            "NOT ONE row was migrated into the claimed state — no row here carried \
             a completed `ready` item"
        );
    }

    // A SECOND open of the already-migrated file is a clean no-op (the
    // `pragma_table_info` probe skips the `ALTER` and with it the backfill).
    let db = Db::open(&path).expect("a re-open of the migrated db must succeed");
    assert_eq!(
        raw_scalar(&db, "SELECT COUNT(*) FROM sessions WHERE ready IS NULL"),
        2,
        "the gate ran once, not twice, and the rows still read NULL"
    );
}

/// (the `ready` backfill) the gate's data step converts a stored todo item that IS
/// the readiness marker into `ready = 1`, and NOTHING else.
///
/// The four non-matches below are the four ways the old convention could be
/// mis-scraped, and each one is a false "come look at me" if the predicate is
/// widened: a `pending` item (the marker was written but never completed), a phrase
/// that merely CONTAINS the word, and a sentence that ENDS on it. The fifth row is a
/// Subagent child — deliberately included, because a child's row exists in this
/// table, a later `mark_done` refuses it, and converting its stale word is what keeps
/// "one channel" true.
#[test]
fn the_ready_backfill_marks_only_a_completed_ready_item() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-ready-backfill-", "scratch");
    let path = preexisting_db(
        &dir,
        SCHEMA_WITHOUT_READY,
        // (a) THE MATCH: a `completed` item whose content is exactly `ready`.
        "INSERT INTO sessions (id, cwd, created_at, capabilities_json, todos_json) \
         VALUES ('s_ready', '/x/nope-not-a-folder', 1, '{}', \
         '[{\"content\":\"ready\",\"status\":\"completed\"}]');\n\
         -- (b) the marker PENDING: never completed, so never a claim.\n\
         INSERT INTO sessions (id, cwd, created_at, capabilities_json, todos_json) \
         VALUES ('s_pending', '/x/nope-not-a-folder', 2, '{}', \
         '[{\"content\":\"ready\",\"status\":\"pending\"}]');\n\
         -- (c) a phrase that merely starts with the word.\n\
         INSERT INTO sessions (id, cwd, created_at, capabilities_json, todos_json) \
         VALUES ('s_phrase', '/x/nope-not-a-folder', 3, '{}', \
         '[{\"content\":\"Ready for review\",\"status\":\"completed\"}]');\n\
         -- (d) a sentence that ends on the word.\n\
         INSERT INTO sessions (id, cwd, created_at, capabilities_json, todos_json) \
         VALUES ('s_sentence', '/x/nope-not-a-folder', 4, '{}', \
         '[{\"content\":\"get the board ready\",\"status\":\"completed\"}]');\n\
         -- (e) a real checklist WITH a completed marker among other items.\n\
         INSERT INTO sessions (id, cwd, created_at, capabilities_json, todos_json) \
         VALUES ('s_mixed', '/x/nope-not-a-folder', 5, '{}', \
         '[{\"content\":\"ship it\",\"status\":\"completed\"},{\"content\":\"ready\",\"status\":\"completed\"}]');\n\
         -- (f) a SUBAGENT child carrying the stale marker.\n\
         INSERT INTO sessions (id, cwd, created_at, capabilities_json, is_subagent, todos_json) \
         VALUES ('s_child', '/x/nope-not-a-folder', 6, '{}', 1, \
         '[{\"content\":\"ready\",\"status\":\"completed\"}]');\n\
         -- (g) no todos at all.\n\
         INSERT INTO sessions (id, cwd, created_at, capabilities_json) \
         VALUES ('s_none', '/x/nope-not-a-folder', 7, '{}');",
    );

    let db = Db::open(&path).expect("the ready backfill must not brick startup");

    let of = |id: &str| -> Option<i64> {
        db.conn
            .lock()
            .expect("db mutex poisoned")
            .query_row(
                "SELECT ready FROM sessions WHERE id = ?1",
                rusqlite::params![id],
                |row| row.get(0),
            )
            .expect("the row exists")
    };
    assert_eq!(
        of("s_ready"),
        Some(1),
        "a completed `ready` item becomes 1 — that is the stored claim"
    );
    assert_eq!(
        of("s_pending"),
        None,
        "a PENDING `ready` item is not a claim — it stays NULL"
    );
    assert_eq!(
        of("s_phrase"),
        None,
        "`Ready for review` is not the marker, whatever its case"
    );
    assert_eq!(
        of("s_sentence"),
        None,
        "`get the board ready` is not the marker either"
    );
    assert_eq!(
        of("s_mixed"),
        Some(1),
        "a completed marker anywhere in a real checklist is still the claim"
    );
    assert_eq!(
        of("s_child"),
        Some(1),
        "a SUBAGENT child's stale marker is converted too — its row exists, a later \
         mark_done refuses it, and leaving the word live would keep a second channel \
         alive"
    );
    assert_eq!(of("s_none"), None, "a row with no todos is untouched");
}

/// (the `ready` backfill, the malformed row) a `todos_json` that is not valid JSON
/// skips THAT row and never aborts the migration — the open still succeeds and the
/// sibling rows are still converted.
///
/// This is the `backfill_session_todos` error convention (`let Ok(…) else { continue }`),
/// and it is load-bearing for a data migration in a user's database: one malformed
/// row refusing the whole `ALTER` would brick startup for every session the person
/// has. The array-shape and non-string-field guards below are the same convention
/// applied to the shapes this column can actually hold.
#[test]
fn the_ready_backfill_skips_malformed_todos_json_and_still_opens() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-ready-malformed-", "scratch");
    let path = preexisting_db(
        &dir,
        SCHEMA_WITHOUT_READY,
        // (a) not JSON at all.
        "INSERT INTO sessions (id, cwd, created_at, capabilities_json, todos_json) \
         VALUES ('s_garbage', '/x/nope-not-a-folder', 1, '{}', 'not valid json at all {');\n\
         -- (b) valid JSON, not an array (an object where the array is required).\n\
         INSERT INTO sessions (id, cwd, created_at, capabilities_json, todos_json) \
         VALUES ('s_object', '/x/nope-not-a-folder', 2, '{}', \
         '{\"content\":\"ready\",\"status\":\"completed\"}');\n\
         -- (c) an array whose `content` is not a string.\n\
         INSERT INTO sessions (id, cwd, created_at, capabilities_json, todos_json) \
         VALUES ('s_number', '/x/nope-not-a-folder', 3, '{}', \
         '[{\"content\":7,\"status\":\"completed\"}]');\n\
         -- (d) an array whose `status` is missing entirely.\n\
         INSERT INTO sessions (id, cwd, created_at, capabilities_json, todos_json) \
         VALUES ('s_nostatus', '/x/nope-not-a-folder', 4, '{}', \
         '[{\"content\":\"ready\"}]');\n\
         -- (e) the row that proves the loop kept going after four skips.\n\
         INSERT INTO sessions (id, cwd, created_at, capabilities_json, todos_json) \
         VALUES ('s_after', '/x/nope-not-a-folder', 5, '{}', \
         '[{\"content\":\"ready\",\"status\":\"completed\"}]');",
    );

    let db = Db::open(&path).expect("a malformed todos_json must not fail the migration");
    assert_eq!(
        raw_scalar(&db, "SELECT COUNT(*) FROM sessions WHERE ready = 1"),
        1,
        "exactly one row was converted — the four malformed shapes were skipped, \
         not fatal, and the loop reached the row after them"
    );
    assert_eq!(
        raw_scalar(&db, "SELECT COUNT(*) FROM sessions WHERE ready IS NULL"),
        4,
        "the four malformed rows are absent rather than answered"
    );
}

/// (the `ready` gate's data step runs ONCE) a re-open neither re-runs the backfill
/// nor resurrects a claim a person has since cleared.
///
/// The gate makes this true structurally — the `ALTER` and the data step are ONE
/// transaction behind ONE `pragma_table_info` probe, so a second open finds the
/// column and runs neither — but the assertion is what catches a future data step
/// moved OUT of the gate, where it would run on every open and overwrite a `NULL`
/// the caller wrote deliberately (the turn-start clear in a later task is exactly
/// such a write).
#[test]
fn the_ready_backfill_does_not_rerun_on_a_second_open() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-ready-once-", "scratch");
    let path = preexisting_db(
        &dir,
        SCHEMA_WITHOUT_READY,
        "INSERT INTO sessions (id, cwd, created_at, capabilities_json, todos_json) \
         VALUES ('s1', '/x/nope-not-a-folder', 1, '{}', \
         '[{\"content\":\"ready\",\"status\":\"completed\"}]');",
    );

    let db = Db::open(&path).expect("the ready gate runs on open");
    assert_eq!(
        raw_scalar(&db, "SELECT COUNT(*) FROM sessions WHERE ready = 1"),
        1,
        "the first open converts the stored marker"
    );
    // Clear it, the way the later turn-start verb will. RAW SQL rather than the
    // verb, on purpose: this file's subject is the gate's data step, and a pin
    // about a data step re-running must not be hostage to the verb that later
    // clears the flag.
    db.conn
        .lock()
        .expect("db mutex poisoned")
        .execute(
            "UPDATE sessions SET ready = NULL WHERE id = 's1'",
            rusqlite::params![],
        )
        .expect("the clear should land");
    drop(db);

    let db = Db::open(&path).expect("a re-open of the migrated db must succeed");
    assert_eq!(
        raw_scalar(&db, "SELECT COUNT(*) FROM sessions WHERE ready IS NULL"),
        1,
        "the second open re-ran neither the ALTER nor the backfill — the cleared \
         row stays cleared"
    );
}

/// (the `sessions.advance_outcome` gate) a pre-existing database whose `sessions`
/// table predates the edge-name column must open CLEANLY (the gate adds it), and every
/// pre-existing row must read `advance_outcome IS NULL`.
///
/// `NULL` is the whole upgrade story and it is load-bearing. `NULL` means "this Session
/// never NAMED an edge", so edge selection falls back to the head of `next_slugs` and an
/// upgraded board routes exactly the card it routes today. Any non-NULL arrival would be
/// an ANSWER about a transition nobody chose, and the first `mark_done` after an upgrade
/// would move a card down an edge its owner never named. A backfill could not produce
/// anything honest here: there is no name for a claim that predates the idea of naming
/// one — the same reason `stages.next_outcomes` and `sessions.ready` each arrive
/// DEFAULT-less and un-backfilled, one column at a time.
///
/// The `dflt_value` arm pins the absence of a `DEFAULT` DIRECTLY rather than inferring it
/// from the `NULL` reads, for the `ready` / `cost_usd` / `parent_session_id` pins' shared
/// reason: those reads would ALSO pass under a `DEFAULT` plus an `UPDATE … = NULL`
/// backfill someone later "improved", so a `DEFAULT` added to the `ALTER` here fails a
/// pin instead of passing quietly.
///
/// The fixture is `SCHEMA_WITHOUT_ADVANCE_OUTCOME`: every OTHER gated column is present
/// (`ready` included — the two are written by ONE `UPDATE`, so a fixture dropping both
/// would exercise two gates at once), so the sibling gates stay silent and this test
/// observes its own gate.
///
/// WHY THIS SITE PANICS ON A POISONED MUTEX (AGENTS.md's poisoned-mutex rule): the lock
/// guards `Db`'s ONE shared `rusqlite::Connection` — a single, shared resource a panic
/// mid-transaction can leave genuinely unusable — so this `.expect` panics rather than
/// recovering, matching every other site in this tree.
#[test]
fn the_advance_outcome_gate_arrives_null_for_every_pre_existing_session() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-advance-outcome-gate-", "scratch");
    let path = preexisting_db(
        &dir,
        SCHEMA_WITHOUT_ADVANCE_OUTCOME,
        "INSERT INTO sessions (id, cwd, created_at, capabilities_json, ready) \
         VALUES ('s-never-named', '/tmp', 1, '{}', 1);\n\
         INSERT INTO sessions (id, cwd, created_at, capabilities_json, ready) \
         VALUES ('s-cleared', '/tmp', 2, '{}', 0);\n",
    );

    {
        let db = Db::open(&path).expect("the advance_outcome gate runs on open");
        let has: i64 = db
            .conn
            .lock()
            .expect("db mutex poisoned")
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') \
                 WHERE name = 'advance_outcome'",
                [],
                |row| row.get(0),
            )
            .expect("pragma_table_info should read");
        assert_eq!(
            has, 1,
            "the `advance_outcome` column is in place after the gate"
        );

        // The DDL's DEFAULT, pinned directly rather than inferred from the reads.
        let default_value: Option<String> = db
            .conn
            .lock()
            .expect("db mutex poisoned")
            .query_row(
                "SELECT dflt_value FROM pragma_table_info('sessions') \
                 WHERE name = 'advance_outcome'",
                [],
                |row| row.get(0),
            )
            .expect("pragma_table_info should read");
        assert_eq!(
            default_value, None,
            "`advance_outcome` has NO column DEFAULT — NULL means 'this claim named no \
             edge', and any arrival value would name an edge nobody named"
        );

        // Neither pre-existing row gained a name: the gate carries NO data step. The
        // first row is a pre-existing CLAIM (`ready = 1`), and that is the case worth
        // pinning — a gate that backfilled a name would route this Session's chain
        // down an edge its model never typed.
        assert_eq!(
            raw_scalar(
                &db,
                "SELECT COUNT(*) FROM sessions WHERE advance_outcome IS NULL"
            ),
            2,
            "both pre-existing rows read NULL — nothing was backfilled"
        );
        assert_eq!(
            raw_scalar(
                &db,
                "SELECT COUNT(*) FROM sessions WHERE advance_outcome IS NOT NULL"
            ),
            0,
            "NOT ONE row was migrated into a named edge"
        );
        // The pair's other half is untouched by this gate: the fixture carried `ready`,
        // and the claim it stores is exactly as it was — 1 and 0, neither rewritten.
        assert_eq!(
            raw_scalar(&db, "SELECT COUNT(*) FROM sessions WHERE ready = 1"),
            1,
            "the gate added a column and changed nothing about `ready`"
        );
    }

    // A SECOND open of the already-migrated file is a clean no-op (the
    // `pragma_table_info` probe skips the `ALTER`).
    let db = Db::open(&path).expect("a re-open of the migrated db must succeed");
    assert_eq!(
        raw_scalar(
            &db,
            "SELECT COUNT(*) FROM sessions WHERE advance_outcome IS NULL"
        ),
        2,
        "the gate ran once, not twice, and the rows still read NULL"
    );
}
