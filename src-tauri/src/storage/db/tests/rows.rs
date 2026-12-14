//! Tests for `db/rows.rs`: the mapper drift guards. THE primary guard of the
//! three-piece row shape — the SELECT const, the positional mapper, and this test
//! spelling the column list a second time so a silent edit reddens.

use crate::storage::db::*;
use rusqlite::params;

use crate::storage::db::rows::{
    message_row_from, session_row_from, MESSAGE_COLUMNS, MESSAGE_ROW_FIELDS, SESSION_COLUMNS,
    SESSION_ROW_FIELDS,
};

// ─────────────────────────────────────────────────────────────────────────────
// The mapper drift guards (finding 12's PRIMARY guard).
//
// The hazard these exist for: a `SessionRow`/`MessageRow` used to be built
// beside its own literal `SELECT` list, so a column added to (or moved in) the
// list without the positional ladder COMPILES and mis-maps at runtime. The two
// guards below are the whole of it now: `SpaceRow`, `StageRow`, `TaskRow`,
// `TaskSessionRow` and `TaskNumberRow` had guards here too, and they went with
// the subjects that owned them.
// The const list + one mapper per type made the pair visible in one place;
// THESE tests are what make the pair checked.
//
// `column_count() == *_ROW_FIELDS` is asserted FIRST, before any value, so an
// APPENDED column reddens the very first assertion with a message that names
// the real problem (SELECT-vs-mapper arity) instead of failing later behind a
// chain of value mismatches. A reorder, a mid-insert or a removal breaks at
// least one of the value asserts that follow — every stored value is
// column-distinct for exactly that reason.
//
// HONEST SCOPE (see the plan's drift-proof): this test is the guard. The
// compile-time arity tie catches only a half-renumbered pair of literals, and
// the typed `get::<_, i64>` calls only turn a DDL TYPE change into a loud
// runtime conversion error. Neither sees the SELECT statement.
//
// These tests pass on their first run — no drift exists today (all three lists
// were verified byte-identical to their ladders before this change). They are
// standing guards: they go red the moment a drift is introduced.
// ─────────────────────────────────────────────────────────────────────────────

/// The PRIMARY guard for `SessionRow`: the SELECT the const builds and the
/// ladder in `session_row_from` agree in LENGTH (asserted first) and in ORDER
/// (asserted by the column-distinct values).
#[test]
fn session_row_from_maps_the_select_const_columns_in_order() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-session-mapper-", "scratch");
    let db = Db::open(&dir.join("t.db")).expect("fresh database");
    // ONE self-identifying row: every stored value is its own column's name or
    // a distinct number. `archived` and `is_subagent` are deliberately
    // DIFFERENT (1 and 0) — two booleans both set to 1 could be swapped
    // without any value assert noticing, which would defeat the guard.
    db.conn
        .lock()
        .expect("db mutex poisoned")
        .execute(
            "INSERT INTO sessions (id, cwd, created_at, title, capabilities_json,
                                   archived, context_usage_json, is_subagent, cost_usd)
             VALUES ('id', 'cwd', 2, 'title', 'cap', 1, 'ctx', 0, 9.5)",
            [],
        )
        .unwrap();
    let conn = db.conn.lock().expect("db mutex poisoned");
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {} FROM sessions WHERE id = ?1",
            SESSION_COLUMNS.join(", ")
        ))
        .unwrap();
    // STRUCTURAL assert FIRST (the plan's mandated position): an appended
    // column is reported here rather than behind a chain of value mismatches.
    // HONEST LIMIT, verified by experiment: this assert alone CANNOT be the
    // guard. The statement is prepared from SESSION_COLUMNS itself, and the
    // arity tie below already forces SESSION_COLUMNS.len() ==
    // SESSION_ROW_FIELDS, so this comparison holds whenever the crate compiles.
    // The INDEPENDENT witness is the golden name list immediately after it.
    assert_eq!(
        stmt.column_count(),
        SESSION_ROW_FIELDS,
        "the SELECT built from SESSION_COLUMNS must have exactly SESSION_ROW_FIELDS \
         columns — a column added to the const list without a matching field in \
         session_row_from is the drift this guard exists to catch"
    );
    // THE ACTUAL GUARD: the column list spelled a SECOND time, as a literal in
    // THIS test, derived from nothing in prod. Appending a column to
    // SESSION_COLUMNS (even together with a matching SESSION_ROW_FIELDS bump,
    // which is the one edit the arity tie cannot see) reddens THIS assert,
    // because nothing forces this literal to follow the prod const. Order is
    // pinned too, so a reorder fails here as well as in the value asserts.
    const EXPECTED_SESSION_COLUMNS: [&str; 10] = [
        "id",
        "cwd",
        "created_at",
        "title",
        "capabilities_json",
        "archived",
        "context_usage_json",
        "is_subagent",
        "cost_usd",
        "title_stage",
    ];
    assert_eq!(
        SESSION_COLUMNS.as_slice(),
        EXPECTED_SESSION_COLUMNS.as_slice(),
        "SESSION_COLUMNS drifted from the column list session_row_from maps: the \
         mapper reads these 10 columns in THIS order (field names in the same \
         order), so a column added to or moved in the const must be matched here \
         AND by a field in session_row_from"
    );
    // Map through the PRODUCTION mapper, on the production statement (the same
    // pairing a real read uses — `Db::session` calls `session_row_from` on this
    // exact SQL shape).
    let got = stmt
        .query_row(params!["id"], session_row_from)
        .expect("the self-identifying row maps");
    // The value asserts (in list order): a reorder / mid-insert / removal
    // breaks one of these.
    assert_eq!(got.id, "id");
    assert_eq!(got.cwd, "cwd");
    assert_eq!(got.created_at, 2);
    assert_eq!(got.title.as_deref(), Some("title"));
    assert_eq!(got.capabilities_json, "cap");
    assert!(got.archived, "column 5 (`archived`) maps to `archived`");
    assert_eq!(got.context_usage_json.as_deref(), Some("ctx"));
    assert!(
        !got.is_subagent,
        "column 7 (`is_subagent`) maps to `is_subagent` — it holds 0 while \
         `archived` holds 1, so a 5↔7 swap cannot pass both boolean asserts"
    );
    assert_eq!(got.cost_usd, Some(9.5));
}

/// The PRIMARY guard for `MessageRow` (6 columns) — same shape, same first
/// assert.
#[test]
fn message_row_from_maps_the_select_const_columns_in_order() {
    let dir = crate::test_support::ScratchDir::in_env_temp("db-message-mapper-", "scratch");
    let db = Db::open(&dir.join("t.db")).expect("fresh database");
    let conn = db.conn.lock().expect("db mutex poisoned");
    // The FK to `sessions` is live (the pragma `Db::open` sets), so the
    // transcript row needs its parent. The parent carries nothing the guard
    // reads — every asserted value lives on the message row.
    conn.execute(
        "INSERT INTO sessions (id, cwd, created_at, capabilities_json) \
         VALUES ('s1', '/tmp', 1, '{}')",
        [],
    )
    .unwrap();
    // One self-identifying message row: distinct value per column.
    conn.execute(
        "INSERT INTO messages (id, session_id, kind, message_key, payload_json, created_at)
         VALUES (11, 's1', 'kind', 'key', 'payload', 12)",
        [],
    )
    .unwrap();
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {} FROM messages WHERE id = ?1",
            MESSAGE_COLUMNS.join(", ")
        ))
        .unwrap();
    // STRUCTURAL assert FIRST (the plan's mandated position) — same honest
    // limit as the SessionRow guard: prepared from MESSAGE_COLUMNS and tied to
    // MESSAGE_ROW_FIELDS at compile time, this holds whenever the crate
    // compiles. The golden name list after it is the independent witness.
    assert_eq!(
        stmt.column_count(),
        MESSAGE_ROW_FIELDS,
        "the SELECT built from MESSAGE_COLUMNS must have exactly MESSAGE_ROW_FIELDS \
         columns — a column added to the const list without a matching field in \
         message_row_from is the drift this guard exists to catch"
    );
    // THE ACTUAL GUARD: the list spelled a SECOND time, as a literal in THIS
    // test, derived from nothing in prod — so a coordinated append to
    // MESSAGE_COLUMNS + MESSAGE_ROW_FIELDS (the edit the arity tie cannot see)
    // reddens THIS assert. Order is pinned here as well as by the values below.
    const EXPECTED_MESSAGE_COLUMNS: [&str; 6] = [
        "id",
        "session_id",
        "kind",
        "message_key",
        "payload_json",
        "created_at",
    ];
    assert_eq!(
        MESSAGE_COLUMNS.as_slice(),
        EXPECTED_MESSAGE_COLUMNS.as_slice(),
        "MESSAGE_COLUMNS drifted from the column list message_row_from maps: the \
         mapper reads these 6 columns in THIS order (field names in the same \
         order), so a column added to or moved in the const must be matched here \
         AND by a field in message_row_from"
    );
    let got = stmt
        .query_row(params![11i64], message_row_from)
        .expect("the self-identifying row maps");
    assert_eq!(got.id, 11);
    assert_eq!(got.session_id, "s1");
    assert_eq!(got.kind, "kind");
    assert_eq!(got.message_key.as_deref(), Some("key"));
    assert_eq!(got.payload_json, "payload");
    assert_eq!(got.created_at, 12);
}
