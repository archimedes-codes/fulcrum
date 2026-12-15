//! The **row types and view types** of `db`, lifted verbatim out of the unit that
//! was `storage/db.rs` (ADR 0113).
//!
//! This is the three-piece shape the whole unit is built on — the struct, the ONE
//! column list as a const array, the ONE positional mapper — plus the tie that
//! rejects a half-renumbered pair at compile time and the drift-guard TEST (in
//! `super::tests`) that is the actual guard. (Not a link, deliberately: that module is
//! `#[cfg(test)]`, so no `cargo doc` build can resolve a path to it.)
//!
//! `MessageRow` and `SessionRow` are NOT here: they live in
//! `archimedes_codes_harness_core::store_rows` (Step B-bis) and are re-exported by
//! [`super`] so every existing spelling resolves unchanged.
//!
//! WHAT IS NOT HERE ANY MORE, and why: this file used to carry the board
//! vocabulary too — `SpaceRow`, `StageRow`, `TaskRow`, `TaskSessionRow`,
//! `TaskNumberRow`, `StageWithTasks`, `TaskCardView`, `AdvanceAdvice`,
//! `Artifact`, `ArtifactMeta`, `MoveOutcome`, `BoardRow`, `TaskDetail` and
//! `MoveToolOutcome`, beside their `SELECT` consts and mappers. Those subjects are
//! gone (Fulcrum is an email client now, not a board client), so every one of those
//! pieces went with them — the row, its const, its arity tie and its mapper as one
//! unit, because a row type with no read that answers it is not dead code, it is a
//! wire shape nobody writes.
//!
//! WHAT STAYS is the transcript/session vocabulary the mail client answers with,
//! plus the `messages` projection ladder that reads it.

use rusqlite::Row;
use serde::{Deserialize, Serialize};

use archimedes_codes_harness_core::store_rows::{MessageRow, SessionRow};

/// The ONE `sessions` SELECT list every `SessionRow` read uses, as a const
/// array of column names.
///
/// It exists so the list and the mapper cannot be edited apart: the three
/// reads (`session`, both `list_sessions` arms) interpolate THIS list, and the
/// one mapper below reads it position-for-position. Before this const, each
/// read spelled its own copy of the names and each built its own positional
/// `get` ladder — the F12 hazard: a list edited without its ladder compiles and
/// mis-maps at runtime.
///
/// The honest scope of what keeps them in sync: the per-row-type drift-guard
/// TEST (`session_row_from_maps_the_select_const_columns_in_order`, which
/// asserts `column_count() == SESSION_ROW_FIELDS` before any value) is the
/// guard. The const is what makes that test able to speak about the SELECT at
/// all; it is not itself a compile-time check of the SELECT text.
pub(super) const SESSION_COLUMNS: [&str; 10] = [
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

pub(super) const SESSION_ROW_FIELDS: usize = 10;
// Compile-time arity tie ONLY: the length of the const list must equal
// SESSION_ROW_FIELDS. It cannot see a column appended to both the const AND the
// field count in one edit, and it cannot see the SELECT statement at all — the
// per-row-type drift-guard TEST
// (`session_row_from_maps_the_select_const_columns_in_order`, in
// `storage/db/tests/`) is the guard. What this tie does buy: renumbering one
// literal without the other fails to compile, so a half-finished edit is
// rejected at once. It is kept for that fast rejection, not as the guard.
const _: [(); SESSION_COLUMNS.len()] = [(); SESSION_ROW_FIELDS];

/// Map one row of [`SESSION_COLUMNS`] onto a [`SessionRow`], index for index.
///
/// The ONE place a `SessionRow` is constructed (3 call sites: `session`, both
/// `list_sessions` arms). The `get::<_, i64>` calls on the two INTEGER-as-bool
/// columns are a RUNTIME conversion, not a compile-time check: a DDL type change
/// makes them fail loudly with `InvalidColumnType` instead of silently
/// mis-mapping, but they do not catch a column appended to the const (see the
/// drift-proof in the plan — the drift-guard TEST owns that class).
pub(super) fn session_row_from(row: &Row<'_>) -> rusqlite::Result<SessionRow> {
    Ok(SessionRow {
        id: row.get(0)?,
        cwd: row.get(1)?,
        created_at: row.get(2)?,
        title: row.get(3)?,
        capabilities_json: row.get(4)?,
        archived: row.get::<_, i64>(5)? != 0,
        context_usage_json: row.get(6)?,
        is_subagent: row.get::<_, i64>(7)? != 0,
        cost_usd: row.get(8)?,
        title_stage: row.get(9)?,
    })
}

/// Map one row of [`MESSAGE_COLUMNS`] onto a [`MessageRow`], index for index.
///
/// The ONE place a `MessageRow` is constructed (`messages_for` and both
/// `messages_page` arms). Every column here is a plain `row.get` — the table holds
/// no INTEGER-as-bool column, so there is nothing to type-annotate.
pub(super) fn message_row_from(row: &Row<'_>) -> rusqlite::Result<MessageRow> {
    Ok(MessageRow {
        id: row.get(0)?,
        session_id: row.get(1)?,
        kind: row.get(2)?,
        message_key: row.get(3)?,
        payload_json: row.get(4)?,
        created_at: row.get(5)?,
    })
}

/// The ONE `messages` SELECT list every `MessageRow` read uses, as a const
/// array of column names.
pub(super) const MESSAGE_COLUMNS: [&str; 6] = [
    "id",
    "session_id",
    "kind",
    "message_key",
    "payload_json",
    "created_at",
];

pub(super) const MESSAGE_ROW_FIELDS: usize = 6;
// Compile-time arity tie ONLY — see SESSION_ROW_FIELDS for the honest
// scope: it catches a half-renumbered edit, it cannot see the SELECT, and the
// drift-guard TEST (`message_row_from_maps_the_select_const_columns_in_order`)
// is the guard.
const _: [(); MESSAGE_COLUMNS.len()] = [(); MESSAGE_ROW_FIELDS];

/// One session's recency, as a FIELD rather than a position (ADR 0075).
///
/// `list_sessions` stopped sorting by recency, so recency has to be asked for
/// by name. This is the ONLY thing that crosses the wire for that question —
/// deliberately NOT a `SessionInfo` field: `SessionInfo` is built by dozens of
/// struct literals and is the struct ADR 0064 protects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRecency {
    pub session_id: String,
    /// Unix milliseconds. Never absent: `LAST_ACTIVITY`'s `COALESCE` falls back
    /// to the row's own `created_at` when the transcript is empty.
    pub last_active_at: i64,
    /// The row's position in the user's MANUAL ORDER (bigger number = lower
    /// row), echoed straight from the row's own order column.
    ///
    /// It rides THIS payload rather than a payload of its own because ONE
    /// sequence has to span live and stored rows, and the frontend cannot
    /// interleave what it cannot see: a **Session** RESUMED this boot is live,
    /// yet the slot it renders in is the one the database holds for it. A
    /// second boot round-trip for the same rows is the alternative, and the
    /// boot `Promise.all` already pays for this one.
    ///
    /// Nothing in the frontend reads the NAME — the store reduces it into an
    /// order map (`setSessionRecency` → `sessionOrder`) and only
    /// `mergeSessionOrder` consumes that. It is position and nothing else, so
    /// it is never evidence (ADR 0075).
    pub sort_order: i64,
}
