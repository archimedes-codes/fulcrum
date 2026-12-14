//! SQLite persistence for session history and message transcripts.
//!
//! The database lives at `app.path().app_data_dir()/archimedes.db`. The
//! client owns history: every session is recorded when it is established
//! (or resumed), and every message is upserted as it streams in, so a
//! restart restores the full conversation with no duplicate rows.
//!
//! Upsert semantics: `messages` is keyed by `(session_id, kind,
//! message_key)`. Agent text is stored once per message (one row per
//! `messageId`, holding the accumulated text — not one row per chunk);
//! tool calls are stored once per tool call id (the latest merged state).
//!
//! # The unit is split by subject (ADR 0113)
//!
//! This parent holds what every subject shares and what the pins read: the three
//! error types and their `From` maps, the `Db` struct, [`Db::open`] **whole**
//! (its `gate` calls ARE the migration surface, and the gate-count pin
//! `each_cluster_schema_omits_exactly_one_gated_column`, counting through
//! `gated_columns_in_open_source`, reads them from this file's text), `gate`,
//! `set_journal_pragmas`, `LAST_ACTIVITY` and `SCHEMA`.
//! Every subject lives in the sibling that names it — [`sessions`], [`messages`],
//! [`spaces`], [`board`], [`tasks`], [`stages`], [`artifacts`], [`seams`],
//! [`rows`], [`migrations`], [`auto_guards`], [`workflow_runs`] — and `tests/`
//! mirrors those siblings one for one.
//!
//! A sibling reads the parent's private `SCHEMA` / `gate` / `LAST_ACTIVITY` by
//! full path (a child module may, with no widening). Nothing a sibling declares is
//! widened past `pub(super)` **except** the [`auto_guards`] sibling's two auto-chain
//! fallback constants, which are `pub` and re-exported below for the reason stated
//! there — they are a shipped spend bound the auto-advance runtime must name by
//! path, and the retention subject's two bounds are the in-repo precedent for a
//! policy constant travelling exactly this route. The three things `pub(super)` IS
//! used for are enumerated at the `mod` list below.

use std::path::Path;
use std::sync::Mutex as StdMutex;

use rusqlite::{params, Connection, Transaction};

// T5/S4 (plan Step B-bis): the ROW TYPES moved to `fulcrum-core`, because the
// crate's `FulcrumPersistence` trait returns them and a crate cannot name a type
// that lives in `archimedes_lib`. They are pure serde data (8 and 6 `pub` fields,
// zero `rusqlite` references) — the SQL stayed here with `SESSION_COLUMNS` /
// `MESSAGE_COLUMNS` and the row mappers. Re-imported (desktop→crate, the allowed
// direction) so `crate::storage::SessionRow` and every other existing spelling
// resolves unchanged.
pub use archimedes_codes_harness::store_rows::{MessageRow, SessionRow};

use archimedes_codes_harness::clock::now_ms;

/// Run `add` inside ONE transaction iff `table.column` is absent (probed via
/// `pragma_table_info`).
///
/// `gate` is a TRANSACTION FACTORY: it opens the `unchecked_transaction`,
/// passes it to `add`, and commits ONLY after `add` returns Ok — so an ALTER
/// paired with a data step (backfill/seed) is atomic, and a crash
/// mid-backfill leaves the ALTER NOT committed, so the next open re-probes
/// and re-runs the whole gate. It is NOT a wrap-the-call helper: the
/// transaction is opened HERE (before the closure runs) and committed HERE
/// (only after it returns Ok), which is what makes the ALTER+backfill pair one
/// atomic unit. A single-statement gate just does its one ALTER inside the
/// same tx (a single DDL is atomic in SQLite anyway).
///
/// The crash-state this changes: before the factory existed, the gates that
/// paired an ALTER with a data step committed the ALTER and rolled back only
/// the data step on a mid-gate crash, so the next open re-ran the seed against
/// an already-migrated column — which for `sort_order` could DUPLICATE the
/// ADR 0075 numbers. Under the factory a crash rolls the ALTER back too, the
/// `pragma_table_info` probe still finds the column missing, and the WHOLE gate
/// runs cleanly on the next open.
///
/// Table and column are compile-time literals at every call site; they are
/// bound as parameters to the probe (both spellings are safe here).
fn gate(
    conn: &mut Connection,
    table: &str,
    column: &str,
    add: impl FnOnce(&mut Transaction<'_>) -> Result<(), DbError>,
) -> Result<(), DbError> {
    let has: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2",
        rusqlite::params![table, column],
        |row| row.get(0),
    )?;
    if has == 0 {
        let mut tx = conn.unchecked_transaction()?;
        // Closures that only read/execute may pass `&*tx` onward where a
        // `&Connection` is wanted (a `Transaction` derefs to one).
        add(&mut tx)?;
        tx.commit()?;
    }
    Ok(())
}

/// (#155) The durability pragmas `Db::open` runs, factored out of `Db::open`
/// so the DEGRADE branch is unit-testable.
///
/// Returns `None` when the connection ended up in WAL, or the REASON it did
/// not — and it NEVER returns `Err`. A database that refuses WAL (a network
/// mount without shared-memory support; an in-memory database) is a database
/// the user still has to be able to open, so the whole function degrades to a
/// log line rather than bricking startup.
///
/// WHY the readback instead of `pragma_update_and_check`'s `?`: `journal_mode`
/// **refuses silently** on some filesystems — `pragma_update` returns `Ok` and
/// the mode stays `delete`. That silent refusal is the entire risk here, and a
/// `?` cannot see it. So the mode is read back and compared case-insensitively
/// (SQLite spells it lowercase; a readback that is merely differently cased is
/// not a refusal). The `:memory:` case reproduces the refusal exactly, which is
/// what makes the branch testable in this repo — a criterion like "a
/// filesystem that refuses WAL still starts the app" is unverifiable here.
///
/// WHY the three pragmas, in one place:
/// - `journal_mode = WAL` — the measured fix. Rollback journal + `FULL` costs
///   3 `fdatasync`s per commit (14–17 ms measured at 400–700 MB); WAL+`FULL` is
///   1.1–1.6 ms and WAL+`NORMAL` ~0.12 ms. Database SIZE is not the issue.
/// - `synchronous = NORMAL` — safe under WAL: SQLite's own guidance is that
///   `NORMAL` costs at most a transaction's worth of work after an OS crash,
///   never a corrupt database, because WAL commits are append-only into the
///   `-wal` file.
/// - `busy_timeout = 5000` — WAL is the first mode where a reader can meet a
///   writer at all, and without a timeout that meeting is an immediate
///   `SQLITE_BUSY` error. Every connection this app opens goes through
///   `Db::open`, so the timeout reaches all of them; a `SQLITE_BUSY` anywhere
///   after this means it did NOT reach that connection, which is a bug and not
///   a flake.
///
/// Deliberately NOT here: `wal_autocheckpoint`. The 81 ms
/// `wal_checkpoint(TRUNCATE)` observed at 703 MB is a cost WAL *introduces*, and
/// tuning the autocheckpoint blind against it would trade one stall for another
/// with no measurement to say which is cheaper. Follow-up, not part of #155.
fn set_journal_pragmas(conn: &mut Connection) -> Option<String> {
    // `pragma_update` builds `PRAGMA name = value` and runs it through
    // `execute_batch`, which tolerates a row-returning pragma — so `journal_mode`
    // (which SELECTs its result) is settable this way with the existing idiom.
    // Each one is `if let Err`, not `?`: a hard failure on one pragma must not
    // skip the others, and must not fail the open.
    let mut failures: Vec<String> = Vec::new();
    let mut note = |name: &str, result: rusqlite::Result<()>| {
        if let Err(e) = result {
            failures.push(format!("`PRAGMA {name}` failed: {e}"));
        }
    };
    note(
        "journal_mode",
        conn.pragma_update(None, "journal_mode", "WAL"),
    );
    note(
        "synchronous",
        conn.pragma_update(None, "synchronous", "NORMAL"),
    );
    note(
        "busy_timeout",
        conn.pragma_update(None, "busy_timeout", 5_000_i64),
    );
    // The readback is the authority, not the calls above.
    let degraded = match conn.query_row("PRAGMA journal_mode", [], |row| row.get::<_, String>(0)) {
        Ok(mode) if mode.eq_ignore_ascii_case("wal") => None,
        Ok(mode) => Some(format!(
            "`PRAGMA journal_mode = WAL` was refused — the database reports \
             `{mode}`, so writes stay on the rollback journal (slower commits)"
        )),
        Err(e) => Some(format!(
            "the `PRAGMA journal_mode` readback failed: {e} — the journal mode \
             is unknown, so writes may still be on the rollback journal"
        )),
    };
    if failures.is_empty() {
        return degraded;
    }
    let detail = failures.join("; ");
    Some(match degraded {
        Some(reason) => format!("{reason}; {detail}"),
        None => detail,
    })
}

/// The app's SQLite database.
///
/// The connection is wrapped in a `std::sync::Mutex` (a raw
/// `rusqlite::Connection` is `!Sync`), and the `Db` itself is shared via
/// `Arc` between Tauri commands and driver tasks.
pub struct Db {
    /// The ONE shared connection, and it is `pub(crate)` rather than private
    /// because the crate's TEST tree reads it directly: every raw-SQL probe in
    /// `storage/db/tests/support.rs` and the host-tool mirror's claim read go
    /// through it, on the reasoning those probes state — a test that must ask what
    /// the DATABASE holds cannot go through a `Db` method that chose what to report.
    ///
    /// Production code does not reach it: the reads and writes below are the API,
    /// and a `pub(crate)` field is the narrowest widening that keeps one test child
    /// outside `storage/db/` compiling.
    pub(crate) conn: StdMutex<Connection>,
}

impl Db {
    /// Open (creating if needed) the database at `path`, migrating the
    /// schema. Parent directories are created as needed.
    pub fn open(path: &Path) -> Result<Self, DbError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut conn = Connection::open(path)?;
        // Enforce the ON DELETE CASCADE on messages.
        conn.pragma_update(None, "foreign_keys", true)?;
        // (#155) WAL + `synchronous = NORMAL` + `busy_timeout`, with the reason
        // for a degrade logged instead of the open failed. The WHYs — including
        // why the journal mode is READ BACK rather than trusted from the call —
        // are on the function. It must stay before every migration below: the
        // drop-migration and the gates are the expensive writes, and they are
        // the reason an upgrade-first open used to stall the window.
        if let Some(reason) = set_journal_pragmas(&mut conn) {
            archimedes_codes_harness::debuglog::log(&format!("db journal degrade: {reason}"));
        }
        // One-way migration for pre-rip-out databases (the desktop is
        // native-only now): drop the `sessions.agent_id` column. The
        // `messages` table STAYS (the native display transcript) — but ALL
        // external `sessions` rows (`agent_id <> 'archimedes'`: the built-in
        // `pi` + any user-configured external entries) are deleted first;
        // their `messages` rows cascade via the FK (the `foreign_keys`
        // pragma above is live). Gated on a `PRAGMA table_info` probe — a
        // fresh or already-migrated database skips it, so the migration is
        // idempotent by construction. ONE transaction (SQLite DDL is
        // transactional — a crash mid-batch cannot leave a half-migrated
        // schema behind; the `DELETE` + `ALTER` are atomic together).
        let has_agent_id: i64 = conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name = 'agent_id'",
            [],
            |row| row.get(0),
        )?;
        if has_agent_id > 0 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(
                "DELETE FROM sessions WHERE agent_id <> 'archimedes';
                ALTER TABLE sessions DROP COLUMN agent_id;",
            )?;
            tx.commit()?;
        }
        // (finding 5) A legacy crash state: a crash under the pre-fix
        // autocommit code between `DROP TABLE native_messages` and the
        // `RENAME` leaves `native_messages` GONE with the rows living in
        // `native_messages_migrated`. Recover it BEFORE the SCHEMA (which
        // would otherwise `CREATE TABLE IF NOT EXISTS native_messages` — an
        // empty table — and the FK migration's batch would `DROP TABLE IF
        // EXISTS native_messages_migrated`, losing the rows). The migrated
        // table was created WITH the FK, so the rename alone restores the FK
        // (the FK migration below is then a no-op). Pre-fix the re-run hit
        // `INSERT … SELECT … FROM native_messages` → "no such table" →
        // rollback → `Db::open` errored forever, bricking startup.
        let native_exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' \
             AND name = 'native_messages'",
            [],
            |row| row.get(0),
        )?;
        let migrated_exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' \
             AND name = 'native_messages_migrated'",
            [],
            |row| row.get(0),
        )?;
        if native_exists == 0 && migrated_exists > 0 {
            conn.execute(
                "ALTER TABLE native_messages_migrated RENAME TO native_messages",
                [],
            )?;
        }
        // Probe BEFORE `SCHEMA` creates `spaces` so the one-time `sessions.cwd`
        // backfill below runs ONLY when upgrading a pre-`spaces` database, and
        // never resurrects a Space the user intentionally closed (`delete_space`
        // removes the `spaces` row while keeping `sessions` intact).
        let spaces_existed: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'spaces'",
            [],
            |row| row.get(0),
        )?;
        conn.execute_batch(SCHEMA)?;
        // (the card tags) `tasks.tags` is a column `CREATE TABLE IF NOT
        // EXISTS` does NOT re-run on a pre-existing table, so a database
        // created before the column existed would throw `no such column:
        // tags` on its first read. The ALTER lives HERE as a probe-guarded
        // DATA step — the shape `migrations.rs` holds its four gate DATA STEPS
        // in, which call no gate — and NOT as a `gate(` call, because
        // `tasks` arrives whole from `SCHEMA` and
        // `the_three_task_tables_are_in_schema_and_have_no_gate_entry`
        // forbids a gate naming it (no fixture creates a legacy `tasks` table,
        // so the `SCHEMA_WITHOUT_*` remedy is structurally unavailable).
        // Crash-idempotent by construction: a crash between the probe and the
        // ALTER leaves the column absent and the next open retries; a second
        // open skips the ALTER entirely. Nullable, no DEFAULT — an absent cell
        // is the empty tag list, never `""` (`db/tags.rs` owns the encoding).
        let has_tags: i64 = conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('tasks') WHERE name = 'tags'",
            [],
            |row| row.get(0),
        )?;
        if has_tags == 0 {
            conn.execute_batch("ALTER TABLE tasks ADD COLUMN tags TEXT")?;
        }
        // A chain interrupted by a process restart: close every run still open.
        //
        // WHY THIS EXISTS. A `workflow_runs` row is OPENED by `Db::workflow_run_step`
        // and CLOSED by the TypeScript settle handler (`advanceWorkflowChainOnSettle`
        // → `workflowRunClose`), so the close lives in the JS runtime. A window
        // reload, a quit or a crash mid-chain leaves `finished_at` NULL and there is
        // nothing left in the process that can ever stamp it — the settle edge for a
        // turn that already ended does not fire again. And `workflow_run_step`
        // UPSERTs onto the OPEN run, so the NEXT chain that card ever starts
        // inherits the dead chain's `steps` and `cost_usd`: a person who configured
        // a 20-step / $10 bound silently gets a shorter, partly-spent one. That is
        // the exact hazard `advanceWorkflowChainOnSettle`'s comment and ADR 0119 §3
        // describe for the paths the runtime DOES reach; this is the one it cannot
        // reach, and the sweep has to be on the Rust side because the runtime that
        // would perform it is the thing that just died.
        //
        // WHY IT IS SOUND TO CLOSE UNCONDITIONALLY: nothing can legitimately be
        // mid-chain across a process launch. The only writer of a step is a settle
        // handler in the JS runtime, and that runtime has just started — it holds no
        // in-flight chain to be counting against. So every `finished_at IS NULL` row
        // this statement sees is by definition an orphan.
        //
        // One statement, once per open, beside the one-time migrations below. It
        // must sit AFTER `execute_batch(SCHEMA)` above, because that batch is what
        // creates the table — before it, an older database has no `workflow_runs` to
        // update and the open fails. Unlike the `gate` calls it needs no schema
        // pre-check for exactly that reason.
        //
        // `'interrupted'` is a NEW `stop_reason` spelling and the ONLY one this file
        // writes. It joins the vocabulary `ChainStop::as_str()` freezes
        // (`db/workflow_runs.rs`) — see that enum for the rest — and like
        // `no_next_stage` / `launch_refused` it has no Rust-side producer in the
        // verdict: **it is emitted by Rust, not TypeScript**, and it is deliberately
        // NOT a `ChainStop` variant, because it is not a bound and a verdict must
        // never claim one. `a_run_left_open_by_a_restart_is_closed_when_the_database_reopens`
        // pins the spelling, and its companion pins that a CLOSED run is untouched —
        // the `WHERE finished_at IS NULL` arm is what keeps this a repair of orphans
        // rather than a rewrite of the record's only narrative field on every launch.
        conn.execute(
            "UPDATE workflow_runs SET finished_at = ?1, stop_reason = 'interrupted' \
             WHERE finished_at IS NULL",
            params![now_ms()],
        )?;
        // One-time migration for pre-existing databases: add `trusted`
        // (fresh databases already have it from SCHEMA). Gated on a schema
        // pre-check — the ALTER runs only when the column is absent, so a
        // re-open never issues it and no error string is matched (the
        // backfill below, by contrast, is idempotent via DO NOTHING).
        gate(&mut conn, "spaces", "trusted", |tx| {
            tx.execute(
                "ALTER TABLE spaces ADD COLUMN trusted INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
            Ok(())
        })?;
        // One-time migration for pre-existing databases: add `archived` to
        // `sessions` (fresh databases already have it from SCHEMA). The same
        // pragma-gated pattern as the `trusted` migration above — the ALTER
        // runs only when the column is absent, so a re-open never issues it.
        gate(&mut conn, "sessions", "archived", |tx| {
            tx.execute(
                "ALTER TABLE sessions ADD COLUMN archived INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
            Ok(())
        })?;
        // One-time migration for pre-existing databases: add
        // `context_usage_json` to `sessions` (fresh databases already have
        // it from SCHEMA). The same pragma-gated pattern as the `archived`
        // migration above — the ALTER runs only when the column is absent,
        // so a re-open never issues it. `NULL` (no default): a pre-existing
        // row has NO known usage (the bar shows nothing) — a default value
        // would fabricate one.
        gate(&mut conn, "sessions", "context_usage_json", |tx| {
            tx.execute(
                "ALTER TABLE sessions ADD COLUMN context_usage_json TEXT",
                [],
            )?;
            Ok(())
        })?;
        // One-time migration for pre-existing databases: add `is_subagent`
        // to `sessions` (fresh databases already have it from SCHEMA). The
        // same pragma-gated pattern as the `archived` / `context_usage_json`
        // migrations above. `DEFAULT 0` (existing rows are main sessions —
        // ADR 0025 §6: no data migration).
        gate(&mut conn, "sessions", "is_subagent", |tx| {
            tx.execute(
                "ALTER TABLE sessions ADD COLUMN is_subagent INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
            Ok(())
        })?;
        // One-time migration for pre-existing databases: add `todos_json`
        // to `sessions` (fresh databases already have it from SCHEMA) and
        // backfill each non-subagent session's newest checklist write
        // (`manage_todo_list` OR `manage_checklist` — see
        // `backfill_session_todos` for why the match is dual, ADR 0093)
        // (ADR 0073). The ALTER and the backfill run in ONE transaction, so a
        // crash rolls both back and retries on next open.
        gate(&mut conn, "sessions", "todos_json", |tx| {
            tx.execute("ALTER TABLE sessions ADD COLUMN todos_json TEXT", [])?;
            // The backfill helper takes `&Connection`; deref coercion reaches it
            // from the `&mut Transaction`, so the data step runs on the SAME
            // transaction as the ALTER above.
            backfill_session_todos(tx)?;
            Ok(())
        })?;
        // One-time migration for pre-existing databases: add `cost_usd` to
        // `sessions` (fresh databases already have it from SCHEMA). The same
        // pragma-gated pattern as the `todos_json` migration above.
        //
        // NO `DEFAULT` and NO backfill, and that is the load-bearing part of
        // this gate (issue #105, D5 / ADR 0082): `NULL` means "no model call
        // ever reported a cost" and renders NOTHING, while `0.0` means "a call
        // reported a real zero" and renders `$0.00`. A `DEFAULT 0` would
        // migrate every pre-existing row into the second meaning — a figure
        // the provider never reported — which is exactly the phantom-`$0.00`
        // defect this column exists to avoid. The `todos_json` precedent has a
        // backfill because todo data existed elsewhere; cost data never existed
        // anywhere, so `NULL` is the only honest value for an old row. That
        // no-default rule is asserted by the migration test
        // `cost_usd_column_migration_on_a_preexisting_db`, which reads
        // `pragma_table_info('sessions').dflt_value` and requires NULL — a
        // `DEFAULT 0` added here fails that pin.
        gate(&mut conn, "sessions", "cost_usd", |tx| {
            // No transaction wrapper is spelled at this call site: the single
            // ALTER runs inside the factory's tx (atomically, identically — a
            // lone DDL is atomic in SQLite anyway), so the gate states ONE
            // statement and ONE transaction policy like every other gate.
            tx.execute("ALTER TABLE sessions ADD COLUMN cost_usd REAL", [])?;
            Ok(())
        })?;
        // One-time migration for pre-existing databases: add `sort_order` to
        // `spaces` (fresh databases already have it from SCHEMA) and seed it
        // with the order the user was already looking at. The ALTER and the
        // seed run in ONE transaction, so a crash rolls both back and retries
        // on the next open — which is what makes the seed one-time rather than
        // merely idempotent.
        //
        // TWO independent gates, one per table, because each gate probes and
        // repairs its own table through `pragma_table_info`: a crash between
        // the two commits leaves one table seeded and the other un-migrated,
        // and that mixed state is SELF-HEALING — the next open re-probes both
        // tables and runs whichever gate is still missing, independently. It
        // also matches this file's one-column-per-gate style.
        gate(&mut conn, "spaces", "sort_order", |tx| {
            tx.execute(
                "ALTER TABLE spaces ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
            seed_space_sort_order(tx)?;
            Ok(())
        })?;
        // The matching gate for `sessions` (see the `spaces` gate above for
        // why the two are separate transactions). This gate — like the space
        // one — runs BEFORE the phase-11 space backfill below, so a database
        // that already has `sessions` rows but no `spaces` rows reaches the
        // backfill with the session numbering already settled.
        gate(&mut conn, "sessions", "sort_order", |tx| {
            tx.execute(
                "ALTER TABLE sessions ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
            seed_session_sort_order(tx)?;
            Ok(())
        })?;
        // `title_stage` (ADR: two-stage async titling) is the same shape as the
        // gates above — an ALTER PAIRED with a data step — so it runs through the
        // same factory: a crash rolls the ALTER back with the backfill, and the
        // next open re-runs the whole gate instead of seeding stage 2 twice.
        gate(&mut conn, "sessions", "title_stage", |tx| {
            tx.execute(
                "ALTER TABLE sessions ADD COLUMN title_stage INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
            // Existing titled sessions are migrated to stage 2 so they are preserved
            // and not overwritten by an unexpected stage-2 re-title.
            tx.execute(
                "UPDATE sessions SET title_stage = 2 WHERE title IS NOT NULL",
                [],
            )?;
            Ok(())
        })?;
        // ADR 0098 + ADR 0099 (issue #179): three additive columns on the TWO
        // tables a pre-#179 database already holds. A fresh database gets all
        // three from `SCHEMA` and every gate below stays silent — there is no
        // code path in which a fresh open runs one of these ALTERs.
        //
        // `on_enter_skill` carries the whole surviving #179 backfill, because the
        // column and the data are one atomic unit: the Skill UPDATE below writes a
        // column this ALTER creates, so the two share one gate — a crash rolls the
        // ALTER back with the backfill, and the next open re-runs the whole gate
        // instead of leaving the column unpopulated.
        //
        // This gate adds the column and backfills the ONE launch Skill that still
        // exists (`research`). The `discuss` backfill and the `discuss`
        // column-insert that used to live here went out with the retired Stage
        // (ADR 0107): the `discuss` Skill no longer exists, so the row the old
        // gate invented was a column whose launch button nothing could resolve. A
        // Space that still carries a `discuss` column is therefore USER DATA the
        // Stage editor owns — deleting a column is the editor's job, not a
        // migration's — and this gate deliberately leaves it alone rather than
        // filling what it used to call a hole.
        gate(&mut conn, "stages", "on_enter_skill", |tx| {
            tx.execute("ALTER TABLE stages ADD COLUMN on_enter_skill TEXT", [])?;
            // spec §3.1 step 1: the one surviving launch Skill. `IS NULL` keeps the
            // statement a backfill rather than an overwrite, and it is what makes
            // the whole gate safe to re-run after a crash.
            tx.execute(
                "UPDATE stages SET on_enter_skill = 'research' \
                 WHERE slug = 'research' AND on_enter_skill IS NULL",
                [],
            )?;
            Ok(())
        })?;
        // ADR 0099's column, deliberately NOT backfilled: NULL means
        // "unconfigured", and the renderer's fallback (the Stage at
        // `sort_order + 1`) reproduces today's single-forward-button behaviour
        // until a person configures a graph. Backfilling it would have given every
        // existing board a graph it never asked for — and under Strict, one that
        // refuses drags.
        gate(&mut conn, "stages", "next_slugs", |tx| {
            tx.execute("ALTER TABLE stages ADD COLUMN next_slugs TEXT", [])?;
            Ok(())
        })?;
        // The per-column auto-advance flag (the workflow-graph work). A new
        // COLUMN on `stages` — a table a pre-existing database already holds —
        // so it is gate territory (AGENTS.md): an existing user database must
        // GAIN the column, not fail to open over a `no such column` the first
        // `SELECT STAGE_COLUMNS` runs against it.
        //
        // The `0` default is the whole compatibility story, and it is the same
        // argument `spaces.board_strict` above makes about Strict: a flag that
        // arrived ON would start advancing cards on their own in a workflow
        // whose owner never asked for that, so an upgrade would change behaviour
        // nobody upgraded for. OFF is not a convenience default, it is the
        // statement that this release adds a capability and does not use it.
        //
        // NOT a `DEFAULT`-less column like `parent_session_id`: `auto` has no
        // third state to protect. It is a two-valued flag whose off state is a
        // real answer, so the DDL spells that answer rather than leaving NULL to
        // be folded into it by every reader.
        gate(&mut conn, "stages", "auto", |tx| {
            tx.execute(
                "ALTER TABLE stages ADD COLUMN auto INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
            Ok(())
        })?;
        // The per-column extra prompt, prepended before the Skill launch. Same
        // gate argument as `auto` one line above: a new column on an EXISTING
        // table, so an existing database has to grow it.
        //
        // NO `DEFAULT` and NO backfill, deliberately, and it is the
        // `parent_session_id` / `cost_usd` argument rather than the `auto` one:
        // `NULL` here means "this column adds no prompt", which is the truth for
        // every column in every existing database. A `DEFAULT ''` would migrate
        // them all to "an empty extra prompt" — a SECOND state that means the
        // same thing by a different spelling, and one the launch path would have
        // to special-case forever. One absent state, spelled NULL.
        gate(&mut conn, "stages", "prompt_prefix", |tx| {
            tx.execute("ALTER TABLE stages ADD COLUMN prompt_prefix TEXT", [])?;
            Ok(())
        })?;
        // The Strict-workflow opt-in (ADR 0099). Rides the `spaces` row;
        // `SpaceRow` does NOT gain a field — `board_strict` is read and written by
        // SQL only, so the `Vec<SpaceRow>` wire type is untouched. The `0` default
        // is the whole compatibility story: upgrading cannot change how an
        // existing board answers a drag.
        gate(&mut conn, "spaces", "board_strict", |tx| {
            tx.execute(
                "ALTER TABLE spaces ADD COLUMN board_strict INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
            Ok(())
        })?;
        // One-time migration for pre-existing databases: add
        // `parent_session_id` to `sessions` (fresh databases already have it from
        // `SCHEMA`). The same pragma-gated pattern as the `cost_usd` migration
        // above, and it inherits that gate's argument wholesale.
        //
        // NO `DEFAULT` and NO backfill, and that is the load-bearing part of this
        // gate: `NULL` means "this child's parent was never known", which is the
        // truth for roughly HALF the Subagent children in a live database — 1,325
        // of 2,643 in the measured database already have no parent row at all,
        // because deleting a parent destroys the rows naming its children while the
        // children survive. A `DEFAULT ''` would migrate every one of them into
        // "my parent is the session whose id is the empty string" — a parent
        // fabricated out of nothing, which is the phantom-`$0.00` defect one column
        // over (issue #105, D5 / ADR 0082) wearing a different hat. There is
        // nothing honest to backfill either: the parent-child link was never stored
        // anywhere before this column existed. That no-default rule is asserted by
        // `parent_session_id_column_migration_on_a_preexisting_db`, which reads
        // `pragma_table_info('sessions').dflt_value` and requires NULL — a `DEFAULT`
        // added here fails that pin.
        //
        // NO FOREIGN KEY, deliberately, and the test pins the forbidden spelling
        // absent. An `ON DELETE CASCADE` FK would delete
        // the CHILD `sessions` rows, which the design forbids — the row survives
        // because it carries `cost_usd` and costs 0.6 MB for 2,643 rows, and its
        // transcript is what the retention verbs trim, not the row. A
        // non-cascading FK would REFUSE the ~50% whose parent is already gone, i.e.
        // it would refuse the future writes too. A dangling `parent_session_id` is
        // therefore a storable, expected state. The precedent is `sessions.cwd`,
        // which carries no FK to `spaces` for the identical reason (see the board
        // tables' comment below: a board that cascaded away with the tab would lose
        // a person's whole workflow to a click that deletes nothing else).
        // `task_sessions.session_id` is the COUNTER-example — that link DOES carry
        // `ON DELETE CASCADE`, because a Session has a delete verb and a Task does
        // not.
        gate(&mut conn, "sessions", "parent_session_id", |tx| {
            // No transaction wrapper is spelled at this call site: the single
            // ALTER runs inside the factory's tx, exactly as `cost_usd` above does.
            tx.execute("ALTER TABLE sessions ADD COLUMN parent_session_id TEXT", [])?;
            Ok(())
        })?;
        // One-time migration for pre-existing databases: add `ready` to `sessions`
        // (fresh databases already have it from `SCHEMA`) and convert the rows that
        // ALREADY carry the readiness claim. The ALTER and the backfill run in ONE
        // transaction, so a crash rolls both back and retries on the next open — the
        // `todos_json` gate's shape, and for the same reason: this column's data step
        // writes a column this ALTER creates, so the two cannot be separated.
        //
        // NO `DEFAULT`, and that is the load-bearing part of this gate. It is the
        // `cost_usd` argument (issue #105, D5 / ADR 0082) one column over: `NULL`
        // means "this Session never claimed to be done" and renders NOTHING, while
        // `0` means "it was re-checked and it is not ready" and renders an answer.
        // A `DEFAULT 0` would migrate a person's whole history into the second
        // meaning — a verdict about work nobody re-checked — and the readiness column
        // would stop being a fact the moment it arrived. That no-default rule is
        // asserted by `the_ready_gate_arrives_null_for_every_pre_existing_session`,
        // which reads `pragma_table_info('sessions').dflt_value` and requires NULL, so
        // a `DEFAULT` added here fails a pin rather than passing the `NULL` asserts.
        //
        // The backfill is the ONLY data step, and it is narrow on purpose: it marks
        // `1` exactly the rows whose stored checklist holds a COMPLETED item whose
        // content is the word `ready` — the claim the frontend used to scrape out of
        // `todos_json` — and writes NOTHING to any other row, because absent is
        // already `NULL` and `NULL` is the honest answer for them.
        gate(&mut conn, "sessions", "ready", |tx| {
            tx.execute("ALTER TABLE sessions ADD COLUMN ready INTEGER", [])?;
            // The backfill helper takes `&Connection`; deref coercion reaches it
            // from the `&mut Transaction`, so the data step runs on the SAME
            // transaction as the ALTER above.
            backfill_session_ready(tx)?;
            Ok(())
        })?;
        // The two per-Space auto-chain GUARDS (the workflow-graph work). Rides the
        // `spaces` row exactly as `board_strict` two gates up does — a new COLUMN on
        // a table an existing user database already holds, which is gate territory
        // (AGENTS.md), and `SpaceRow` gains NO field, so the `Vec<SpaceRow>` wire
        // type is untouched and the guards are read and written by SQL alone.
        //
        // NO `DEFAULT` and NO backfill on either, and that is the load-bearing part
        // of both gates. It is ADR 0082's `cost_usd` argument one table over, with
        // the stakes turned up because what is being defaulted is a SPEND limit:
        // NULL means "this Space never configured a guard", which the runtime reads
        // as "the shipped fallback governs", while `0` means "no auto-chaining" and
        // `0.0` means "no spend" — both CONFIGURED values a person may legitimately
        // choose. A `DEFAULT 0` would migrate every existing Space into a limit
        // nobody set, exactly as `DEFAULT 0` on `cost_usd` migrated every row into a
        // `$0.00` the provider never reported. And a `DEFAULT` large enough to be
        // harmless would be indistinguishable from a real setting, which is the other
        // half of the same collapse. `NULL` is the only honest value for a column
        // that never existed. Both `dflt_value`s are pinned to NULL by
        // `the_auto_max_steps_gate_arrives_null_on_a_preexisting_space` and
        // `the_auto_ceiling_usd_gate_arrives_null_on_a_preexisting_space`, so a
        // `DEFAULT` added here fails a pin rather than passing the `None` asserts.
        //
        // NO CHECK constraint either: a negative bound is storable and the read
        // returns it verbatim, because whether the number is SANE is the editor's
        // question, not storage's (the `prompt_prefix` / `set_stage_prompt_prefix`
        // argument — refusing a value the wire does not forbid is storage inventing
        // a rule).
        gate(&mut conn, "spaces", "auto_max_steps", |tx| {
            tx.execute("ALTER TABLE spaces ADD COLUMN auto_max_steps INTEGER", [])?;
            Ok(())
        })?;
        gate(&mut conn, "spaces", "auto_ceiling_usd", |tx| {
            tx.execute("ALTER TABLE spaces ADD COLUMN auto_ceiling_usd REAL", [])?;
            Ok(())
        })?;
        // The two hand-arranged canvas coordinates (the Workflows canvas's
        // n8n-style "drag it where you want it and it stays"). TWO gates because
        // `gate` probes ONE column, and one gate naming two columns cannot answer
        // "is this one absent". They were the LAST two probes until
        // `stages.next_outcomes` arrived; `GATED` in
        // `each_cluster_schema_omits_exactly_one_gated_column` spells probe order
        // as DOCUMENTATION ONLY — that pin sorts both sides, so a gate added here
        // needs its `GATED` entry and its fixture but not a matching position.
        //
        // NO `DEFAULT` and NO backfill on either, and that is the whole upgrade
        // story: `NULL` means "this column was NEVER hand-arranged, so the canvas
        // lays the node out with dagre", which is the truth for every row in every
        // existing database. A `DEFAULT 0` would migrate all of them into
        // "hand-placed at the origin" — a CONFIGURED position nobody configured —
        // and the first canvas open after an upgrade would stack every node in the
        // user's workflow at (0, 0) while bypassing dagre for all of them. That is
        // ADR 0082's phantom-`$0.00` collapse one table over, wearing a coordinate
        // instead of a cost, and it is the same argument `spaces.auto_max_steps`
        // two gates up makes about a spend bound: `0` is an answer, `NULL` is the
        // absence of one. Both `dflt_value`s are pinned to NULL by
        // `both_position_gates_arrive_null_on_a_preexisting_board`, so a `DEFAULT`
        // added here fails a pin rather than passing the `None` asserts.
        //
        // NO CHECK constraint and NO range rule: whether a coordinate is SANE is
        // the canvas's question, not storage's (the `prompt_prefix` /
        // `set_stage_prompt_prefix` argument — refusing a value the wire does not
        // forbid is storage inventing a rule). Negative coordinates are real: a
        // node dragged left of the dagre origin has one, and the canvas pans.
        //
        // The pair's "both or neither" rule is NOT enforced here and cannot be:
        // SQLite cannot express a two-column constraint in an `ADD COLUMN`, and
        // `gate` is a per-column probe. It is enforced by making the state
        // unrepresentable one layer up — `Db::set_stage_position` takes ONE
        // `Option<(f64, f64)>`, so there is no argument list that spells a
        // half-pair — and by `require_position_pair` at the wire, which is the
        // only door where a half-pair can arrive at all.
        gate(&mut conn, "stages", "position_x", |tx| {
            tx.execute("ALTER TABLE stages ADD COLUMN position_x REAL", [])?;
            Ok(())
        })?;
        gate(&mut conn, "stages", "position_y", |tx| {
            tx.execute("ALTER TABLE stages ADD COLUMN position_y REAL", [])?;
            Ok(())
        })?;
        // The edge LABEL positional to `next_slugs` (D6/D13 of the
        // `mark_done`-as-the-node-completion-signal work). A new COLUMN on the
        // pre-existing `stages` table, so gate territory (AGENTS.md).
        //
        // NO `DEFAULT` and NO backfill, and the argument is `next_slugs`'s own two
        // rows up, worn as a label instead of as an edge list: `NULL` means "no
        // edge out of this column carries an outcome", so selection falls back to
        // the HEAD of `next_slugs` and every existing board routes the card it
        // routes today. Backfilling a label would be worse than backfilling an edge
        // list — a label is the thing `mark_done` selects a branch ON, so a value
        // invented here would make the first claim after an upgrade take a branch
        // its owner never named. That is the same fail-open-by-invention
        // `stages.auto`'s `DEFAULT 0` and `position_x`'s missing `DEFAULT` each
        // refuse, from their own direction.
        //
        // The column is deliberately SEPARATE from `next_slugs` rather than a
        // widening of it. `lenient_next_slugs`'s documented failure mode is `None`,
        // and ADR 0099 defines that `None` as "unconfigured, unconstrained" — so an
        // object array parked inside `next_slugs` would parse as NO GRAPH AT ALL and
        // the Strict move gate would skip entirely on every existing board. Two
        // columns, two decoders, two meanings of `None` that cannot merge.
        //
        // `dflt_value` is pinned to NULL by
        // `the_next_outcomes_gate_arrives_null_for_every_pre_existing_stage`, so a
        // `DEFAULT` added here fails a pin rather than passing quietly.
        gate(&mut conn, "stages", "next_outcomes", |tx| {
            tx.execute("ALTER TABLE stages ADD COLUMN next_outcomes TEXT", [])?;
            Ok(())
        })?;
        // The edge NAME a `mark_done` chose (the `mark_done`-as-the-node-completion-
        // signal work). A new COLUMN on the pre-existing `sessions` table, so gate
        // territory (AGENTS.md), and `SessionRow` gains NO field: `SESSION_COLUMNS` is
        // a 10-column projection whose drift-guard arity tie this column must not
        // touch, and `ready` is not in it either — the same reason the readiness flag
        // itself crosses no wire type. The value is read and written by SQL alone.
        //
        // WHY A COLUMN ON `sessions` AND NOT ON `workflow_runs`, which is the
        // alternative this considered and rejected. The run looks like the natural
        // home — it IS the chain record, it is created at claim time, and the advice
        // already reads it for cost. But it is NOT always there: `workflow_run_step_on`
        // is reached at arm 6, so a claim in a non-auto column, or one whose column
        // leads nowhere, never opens a run at all — and the door that writes this value
        // runs BEFORE the advice decides anything, so it could not know whether the row
        // it is writing to exists. It also gets CLOSED and re-opened mid-card: a chain
        // that stops and restarts is a new run, and a name the previous chain wrote
        // would then govern the next one. And a card can carry several Sessions while it
        // carries one open run, so a run-scoped name could not say WHICH Session chose
        // it — which is the whole question, because the settle asks it about one
        // Session id. The claim is a fact about the Session that made it, exactly as
        // `ready` is, so it lives beside `ready` and is written by the same statement.
        //
        // NO `DEFAULT` and NO backfill, and the argument is `ready`'s own one column
        // up, worn as a name instead of a flag: NULL means "this Session never named an
        // edge", which is the ordinary case and resolves to the HEAD edge — so an
        // upgrade routes exactly the cards it routes today. A `DEFAULT` or a backfill
        // would name an edge for a claim nobody named and move a card down a transition
        // its owner never chose, the fail-open-by-invention `stages.next_outcomes` and
        // `stages.auto` each refuse from their own direction.
        //
        // `dflt_value` is pinned to NULL by
        // `the_advance_outcome_gate_arrives_null_for_every_pre_existing_session`, so a
        // `DEFAULT` added here fails a pin rather than passing quietly.
        gate(&mut conn, "sessions", "advance_outcome", |tx| {
            tx.execute("ALTER TABLE sessions ADD COLUMN advance_outcome TEXT", [])?;
            Ok(())
        })?;
        gate(&mut conn, "sessions", "harness_id", |tx| {
            tx.execute("ALTER TABLE sessions ADD COLUMN harness_id TEXT", [])?;
            Ok(())
        })?;
        gate(&mut conn, "sessions", "external_session_id", |tx| {
            tx.execute(
                "ALTER TABLE sessions ADD COLUMN external_session_id TEXT",
                [],
            )?;
            Ok(())
        })?;
        // One-WAY migration for a database this BRANCH left behind: drop
        // `search_provider_keys.updated_at`. That column shipped with the table and
        // was then dropped from `SCHEMA` because nothing selected it — and
        // `CREATE TABLE IF NOT EXISTS` does not touch a table that already exists,
        // so every developer and tester who ran the EARLIER commit of this branch
        // holds a database whose table still carries `updated_at INTEGER NOT NULL`.
        // The two-column upsert in `db/search_providers.rs` then fails that
        // constraint at the moment a person presses Save in Settings
        // (`NOT NULL constraint failed: search_provider_keys.updated_at`) with zero
        // compile-time signal and zero CI signal — this repo's own "green on CI,
        // wrong on a developer's machine" class, the one ADR 0121 names in as many
        // words. "The table is unreleased, so no migration is needed" reasons about
        // RELEASE; the population that holds the old shape is THIS branch.
        //
        // THE PROBE, and why it is needed: an `ALTER TABLE … DROP COLUMN` naming a
        // column that is not there is an error, and an error here is `Db::open`
        // failing — a bricked app, which is the failure this file has been burned
        // by twice (`a_crashed_fk_migration_recovers_on_the_next_open`).
        // `pragma_table_info` answers whether the column exists, so a fresh or
        // already-migrated database skips the ALTER: the common path costs one
        // `COUNT` and changes NOTHING. The probe's POLARITY (drop when PRESENT) is
        // also what makes a database with no `search_provider_keys` table at all —
        // anyone who never ran this branch — safe: the probe reads zero columns for
        // a table that does not exist, so the drop is skipped, never attempted.
        //
        // ONE transaction, the `sessions.agent_id` drop's shape at the top of this
        // function for the identical reason: the gate commits its DDL and its data
        // step together, so a crash cannot leave a half-migrated schema. This drop
        // has NO data step — the rows stay, only the column goes — so it inherits
        // the weaker half of that argument, which `gate`'s own doc states for the
        // single-statement case: a lone DDL is atomic in SQLite anyway. The
        // transaction is spelled because every other migration here spells it, and
        // an autocommitting migration is exactly the shape that used to brick
        // startup on a re-run.
        //
        // It sits AFTER `execute_batch(SCHEMA)` for the reason the `workflow_runs`
        // sweep above gives: that batch is what creates this table, and the ALTER
        // must never be the first statement to meet a database. Idempotent by
        // construction — the probe IS the guard — so a second open is a no-op.
        // Pinned by `a_database_carrying_the_dropped_updated_at_column_migrates`,
        // which builds the old three-column table by hand and asserts the write
        // that used to fail now succeeds.
        //
        // WHY IT IS THE `agent_id` SHAPE AND NOT A `gate` CALL, since `gate` is this
        // file's migration factory and skipping it needs saying. `gate` probes for
        // ABSENCE and runs its closure when the column is MISSING; a drop needs the
        // opposite polarity, and forcing it through would mean widening the factory
        // for one call site. The harder reason is the pin: every `gate` call is
        // parsed out of this file's text by `gated_columns_in_open_source` and
        // asserted SET-EQUAL to the `GATED` list in `tests/open.rs`, whose fixtures
        // must each omit EXACTLY ONE gated column. `search_provider_keys` is a table
        // none of those nineteen fixtures carries at all, so a `GATED` entry for it
        // would make every fixture omit TWO and redden the isolation invariant the
        // derivation exists to hold. A one-way drop therefore joins the `agent_id`
        // drop — the same probe, the same `unchecked_transaction`, the same
        // commit-or-rollback — outside the `gate` surface, exactly as that migration
        // does.
        let has_updated_at: i64 = conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('search_provider_keys') \
             WHERE name = 'updated_at'",
            [],
            |row| row.get(0),
        )?;
        if has_updated_at > 0 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch("ALTER TABLE search_provider_keys DROP COLUMN updated_at;")?;
            tx.commit()?;
        }
        // One-time migration for pre-existing databases: give
        // `native_messages` its `ON DELETE CASCADE` foreign key (a
        // pre-existing table cannot GAIN an FK in place — recreate it,
        // preserving the rows). Gated on a pragma pre-check, like the
        // `trusted` migration above. (Orphan rows — a transcript for a
        // session that is no longer stored — are dropped: they could
        // never cascade, and the FK would reject them.)
        let native_fk: i64 = conn.query_row(
            "SELECT COUNT(*) FROM pragma_foreign_key_list('native_messages') \
             WHERE \"table\" = 'sessions'",
            [],
            |row| row.get(0),
        )?;
        if native_fk == 0 {
            // ONE transaction (SQLite DDL is transactional — atomic: a
            // crash mid-batch cannot leave a half-migrated schema
            // behind; pre-fix each statement autocommitted, and a crash
            // left `native_messages_migrated` behind (and/or
            // `native_messages` dropped), so the next open re-ran the
            // batch, hit `CREATE TABLE … already exists`, and `Db::open`
            // errored forever — bricking startup). The `DROP TABLE IF
            // EXISTS` first makes the re-run crash-idempotent too (a
            // stale `native_messages_migrated` from a pre-transactional
            // crash is dropped before the `CREATE`).
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(
                "DROP TABLE IF EXISTS native_messages_migrated;
                CREATE TABLE native_messages_migrated (
                    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                    seq INTEGER NOT NULL,
                    role TEXT NOT NULL,
                    content_json TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    UNIQUE(session_id, seq)
                );
                INSERT INTO native_messages_migrated (session_id, seq, role, content_json, created_at)
                    SELECT nm.session_id, nm.seq, nm.role, nm.content_json, nm.created_at
                    FROM native_messages nm
                    WHERE EXISTS (SELECT 1 FROM sessions s WHERE s.id = nm.session_id);
                DROP TABLE native_messages;
                ALTER TABLE native_messages_migrated RENAME TO native_messages;",
            )?;
            tx.commit()?;
        }
        // One-time backfill for pre-`spaces` databases (gated on `spaces_existed == 0`
        // probed before `SCHEMA` ran): give a space row to every distinct stored
        // session cwd (canonicalized). Must NOT run on already-migrated databases —
        // closing a Space deletes its `spaces` row while leaving `sessions` intact,
        // so an ungated backfill resurrected every closed Space on app restart.
        if spaces_existed == 0 {
            backfill_spaces_from_sessions(&conn)?;
        }
        Ok(Self {
            conn: StdMutex::new(conn),
        })
    }
}

/// A session's last activity in unix milliseconds: the newest timestamp in its
/// transcript, falling back to the row's own `created_at` when the transcript
/// is empty (`COALESCE` on the SUBQUERY — `MAX()` over no rows is `NULL`, which
/// SQLite sorts LAST in a `DESC` list, burying the newest thing on the list).
///
/// This is the single copy of the expression. It is the order the pre-manual
/// `list_sessions` used, it is the order `seed_session_sort_order` reads with,
/// and it is what the frontend prints as a session's `last_active_at` — so the
/// number a row shows and the number a recency decision reads cannot drift.
const LAST_ACTIVITY: &str = "COALESCE((SELECT MAX(m.created_at) FROM messages m \
                             WHERE m.session_id = sessions.id), sessions.created_at)";

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY,
    cwd TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    title TEXT,
    capabilities_json TEXT NOT NULL,
    archived INTEGER NOT NULL DEFAULT 0,
    context_usage_json TEXT,
    is_subagent INTEGER NOT NULL DEFAULT 0,
    todos_json TEXT,
    cost_usd REAL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    title_stage INTEGER NOT NULL DEFAULT 0,
    -- NO `DEFAULT` and NO foreign key, and both are decisions: NULL means "the
    -- parent was never known", which is honest for the children whose parent row
    -- is already gone. See the `parent_session_id` gate in `Db::open` and
    -- `parent_session_id_column_migration_on_a_preexisting_db`.
    parent_session_id TEXT,
    -- THREE meanings live in this one nullable column and the absence of a
    -- `DEFAULT` is what keeps them three: NULL = "this Session NEVER CLAIMED to be
    -- done" (never marked, or the claim was cleared at the start of a new turn),
    -- 0 = "it was checked and it is NOT ready" (an explicit answer), 1 = "it claimed
    -- readiness; come look". A `DEFAULT 0` would migrate every pre-existing row into
    -- the second meaning — an answer about work nobody re-checked — which is exactly
    -- the phantom-`$0.00` collapse `cost_usd`'s gate documents and pins, so this
    -- column arrives DEFAULT-less and the gate below backfills only the rows that
    -- genuinely carry the old stored marker.
    ready INTEGER,
    -- The edge NAME this Session's `mark_done` chose, and NOTHING else. Written in the
    -- SAME statement as `ready` by `set_session_ready`, because the two are one fact —
    -- "this Session claims it is done, and this is the transition it claims" — and two
    -- statements would leave a claim naming an edge it did not name. NULL means "it
    -- claimed and named nothing", which is the ordinary case (every seeded board is
    -- unlabelled) and resolves to the HEAD edge; the absence of a `DEFAULT` is what
    -- keeps "never claimed" and "claimed, unnamed" from collapsing into one another,
    -- the same discipline `ready`'s three states above and `next_outcomes`' NULL each
    -- hold. NO backfill: a pre-existing row never named an edge, and inventing a name
    -- for a claim nobody made would route a card down an edge its owner never chose.
    -- See the `advance_outcome` gate in `Db::open`.
    advance_outcome TEXT,
    harness_id TEXT,
    external_session_id TEXT
);
CREATE TABLE IF NOT EXISTS messages (
    id INTEGER PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    message_key TEXT,
    payload_json TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE(session_id, kind, message_key)
);
CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id, id);
CREATE TABLE IF NOT EXISTS native_messages (
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    role TEXT NOT NULL,
    content_json TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE(session_id, seq)
);
CREATE TABLE IF NOT EXISTS spaces (
    path TEXT PRIMARY KEY,
    created_at INTEGER NOT NULL,
    last_opened_at INTEGER NOT NULL,
    trusted INTEGER NOT NULL DEFAULT 0,
    sort_order INTEGER NOT NULL DEFAULT 0,
    board_strict INTEGER NOT NULL DEFAULT 0,
    -- The two per-Space auto-chain GUARDS. NO `DEFAULT` on either, and that is
    -- the same discipline `sessions.cost_usd` carries (issue #105, D5 / ADR 0082):
    -- NULL means "not configured", so the shipped fallback constants govern,
    -- while `0` / `0.0` are CONFIGURED values a person chose — "no auto-chaining"
    -- and "no spend" respectively. A `DEFAULT 0` would migrate every existing
    -- Space into a limit nobody set. See both gates in `Db::open`.
    auto_max_steps INTEGER,
    auto_ceiling_usd REAL
);
CREATE TABLE IF NOT EXISTS stages (
    space_path TEXT NOT NULL,
    slug TEXT NOT NULL,
    label TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    on_enter TEXT NOT NULL DEFAULT 'none',
    on_enter_skill TEXT,
    next_slugs TEXT,
    auto INTEGER NOT NULL DEFAULT 0,
    prompt_prefix TEXT,
    position_x REAL,
    position_y REAL,
    -- The edge LABEL positional to `next_slugs` (index-for-index, not a map).
    -- Appended LAST for the same reason `rows.rs` appends to `STAGE_COLUMNS`: no
    -- existing positional index moves. NO `DEFAULT` and NO backfill — NULL means
    -- "no edge is labelled", so selection falls back to the head of `next_slugs`
    -- and an upgrade changes nothing. See the `gate` call in `open` for the full
    -- argument and for why this is a SECOND column rather than a wider
    -- `next_slugs`.
    next_outcomes TEXT,
    PRIMARY KEY (space_path, slug)
);
CREATE TABLE IF NOT EXISTS tasks (
    id TEXT PRIMARY KEY,
    space_path TEXT NOT NULL,
    number INTEGER NOT NULL,
    title TEXT NOT NULL,
    body TEXT,
    spec_path TEXT,
    stage_slug TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    -- The card's tags: ONE TEXT cell, comma-joined, insertion order, no
    -- trailing comma, no spaces, NULL when the card has none (an EMPTY LIST is
    -- NULL, never `""` — `""` would be a write of an empty tag list). Nullable
    -- with no DEFAULT: a new card has no tags, and the ALTER for pre-existing
    -- databases lives in `open` as a probe-guarded DATA step, NOT a gated
    -- column — `tasks` arrives whole from `SCHEMA`, so
    -- `the_three_task_tables_are_in_schema_and_have_no_gate_entry` forbids a
    -- gate naming it, and no fixture creates a legacy `tasks` table to omit a
    -- column from. Encoding lives in `db/tags.rs`
    tags TEXT
);
CREATE TABLE IF NOT EXISTS task_sessions (
    task_id TEXT NOT NULL,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    stage_slug TEXT,
    PRIMARY KEY (task_id, session_id)
);
-- (D11) `Db::task_numbers` correlates a `MAX(rowid)` subquery per link row on
-- `task_sessions.session_id`; without this index that subquery is a full scan for
-- EVERY row (measured: 53.8 ms → 1.1 ms at 1000 Sessions × 3 links). The table's
-- PRIMARY KEY is `(task_id, session_id)`, whose LEADING column is `task_id`, so
-- SQLite cannot use it for a `session_id` lookup — hence a second, single-column
-- index.
--
-- It sits HERE, directly after its own table, and that is not cosmetic: `SCHEMA`
-- runs as ONE `execute_batch`, so a statement cannot reference a table a LATER
-- statement in the same batch creates. The plan asked for it beside
-- `idx_messages_session`, which is legal for `messages` (its table precedes it)
-- and illegal here; putting it there fails every `Db::open` with
-- `no such table: main.task_sessions`. `idx_messages_session`'s own position —
-- immediately after the table it indexes — is the convention this follows.
--
-- An INDEX rides the same idempotent batch as the tables and gets NO `gate`
-- entry, exactly as a new TABLE does: `gate` is a factory for adding a COLUMN to
-- a table an older database already holds, and `IF NOT EXISTS` already covers
-- re-open. It moves neither count the schema pins read.
CREATE INDEX IF NOT EXISTS idx_task_sessions_session ON task_sessions(session_id);
CREATE TABLE IF NOT EXISTS task_artifacts (
    task_id TEXT NOT NULL,
    key TEXT NOT NULL,
    markdown TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (task_id, key)
);
-- The record ONE auto-advance chain leaves behind: the thing the step bound and
-- the cost ceiling are counted against, and the reason the guards can ship before
-- the runtime that reads them (an unattended chain of LLM Sessions is an
-- unbounded spend risk, and you cannot bound what you cannot count).
--
-- Run semantics: AT MOST ONE OPEN run per Task (`finished_at IS NULL`). A run
-- OPENS on the first auto-advance of a chain and CLOSES when the chain stops, so
-- a card that auto-advances twice in a day is TWO bounded runs, not one
-- unbounded one — the bound is per chain.
--
-- `finished_at` is the open/closed discriminator and `NULL` here is the ONLY
-- spelling of "still running" — there is no default to collapse it into.
-- `cost_usd` keeps ADR 0082's discipline for the same reason its sibling on
-- `sessions` does: NULL is "no Session in this chain ever reported a figure",
-- 0.0 is "they reported a real zero", and the ceiling must not trip on the first
-- one rendered as the second. `steps` is the exception: it is a counter that
-- starts at 0 and is incremented, never a figure that may be unknown.
--
-- NO foreign key, on either `space_path` or `task_id`, and for the ADR 0090/0100
-- reason the two board tables state above: closing a Space tab runs `delete_space`,
-- and a run record that cascaded away with the tab would erase the money a person
-- is trying to audit. A Task has no delete verb at all, so a `task_id` FK could
-- only ever fire on that same tab close.
CREATE TABLE IF NOT EXISTS workflow_runs (
    id TEXT PRIMARY KEY,
    space_path TEXT NOT NULL,
    task_id TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    finished_at INTEGER,
    steps INTEGER NOT NULL DEFAULT 0,
    cost_usd REAL,
    stop_reason TEXT
);
-- The lookup the runtime makes on every auto-advance is "does this Task already
-- have a run open?", and this PARTIAL index is exactly that question: it covers
-- only the `finished_at IS NULL` rows, so it stays one entry per OPEN chain while
-- the closed history grows underneath it. A plain index on `task_id` would be a
-- second, larger copy of what the primary key's own lookups already do.
--
-- UNIQUE, and that is the load-bearing word. `WorkflowRunRow`'s doc states "at most
-- ONE open row per Task" and
-- `workflow_run_step`'s `SELECT id … WHERE finished_at IS NULL` reads whichever row
-- SQLite reaches first — so a second open row would count a chain against a
-- stranger's `steps` and spend, i.e. THE SPEND BOUND FAILING OPEN. A plain index
-- documents that shape and enforces nothing; this one refuses it at the INSERT,
-- which is the only place the invariant can be enforced without a second round trip
-- inside the step verb. `a_second_open_run_for_one_task_is_rejected_by_the_schema`
-- pins the refusal.
--
-- WHY NOW AND NOT LATER: `CREATE UNIQUE INDEX IF NOT EXISTS` against an existing
-- index of the SAME NAME that is NOT unique is a SILENT NO-OP — SQLite sees the
-- name, skips the statement, and the old non-unique index stays in place forever.
-- So editing the word `UNIQUE` into this line after release would look shipped and
-- be nothing; it would later cost a `DROP INDEX`-and-recreate migration on every
-- existing database. This is the only cheap moment to say it.
--
-- It sits HERE, directly after its own table, for the reason
-- `idx_task_sessions_session`'s comment above gives verbatim: `SCHEMA` runs as
-- ONE `execute_batch`, so a statement cannot reference a table a LATER statement
-- creates. And like that one, an INDEX gets NO `gate` entry — `gate` adds a COLUMN
-- to a table an older database already holds, and `IF NOT EXISTS` already covers
-- a re-open.
CREATE UNIQUE INDEX IF NOT EXISTS idx_workflow_runs_open
    ON workflow_runs(task_id) WHERE finished_at IS NULL;
-- The API key of a Search provider that lives on THIS side of the boundary
-- (ADR 0121: a Search provider is Host-tool territory, so the next one ships in
-- `agent/host_tools/` and not in the crate). Its credential cannot ride
-- `WebSettings`, because that type is still `archimedes_codes_harness::web::config::WebSettings`
-- and a new field on it is the breaking crate release this route exists to avoid —
-- so the row below IS the carrier, and the verb that needs the key already holds
-- `db: &Arc<Db>` through `exec::run`, which is why this costs no signature change.
--
-- `api_key` is `NOT NULL` with NO `DEFAULT`, and both are decisions. An empty key is
-- represented by the row's ABSENCE and never by `""`, so "not configured" has exactly
-- ONE spelling and no empty-string second state for a consumer to special-case — the
-- same rule `spaces.auto_max_steps` states for its `NULL` (ADR 0082: a stored value
-- and an unset one are different answers, and a `DEFAULT` collapses them). A `DEFAULT
-- ''` here would let a Settings save store a blank credential that reads back as a
-- CONFIGURED provider.
--
-- KEYED BY `provider_id` AND NOTHING ELSE — no enum of known providers, no
-- per-provider column. The storage layer is provider-agnostic on purpose, so a second
-- desktop-owned provider costs one more row and zero new schema, and this file's
-- production code names no provider at all.
--
-- NO foreign key: nothing owns a `provider_id`. It names a provider the desktop
-- registers, not a row in this database.
CREATE TABLE IF NOT EXISTS search_provider_keys (
    provider_id TEXT PRIMARY KEY,
    api_key     TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS task_assistant_sessions (
    session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
    space_path TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_task_assistant_sessions_space
    ON task_assistant_sessions(space_path, created_at DESC);
-- The Chat Client Mode's marker table (the third narrowed session tenant).
--
-- The Task Assistant shape, not Mail's: it lives in THIS database with the SAME
-- cascade clause, so a Chat marker cannot outlive its Session, cannot drift from
-- it, and needs no hand-written cleanup verb. (`mail_sidecar` lives beside the
-- mailbox for the reason ADR 0132 gives — it is Mail's database, not this one —
-- and that is exactly the drift this table exists to avoid for the new tenant.)
--
-- NO `space_path`, and that is the difference from `task_assistant_sessions`
-- rather than an omission: a Task Assistant session runs IN the Space, so the
-- Space is what lists it. A Chat session runs in its OWN private directory, so it
-- belongs to no Space and the exclusion is carried by the tenant filter
-- (`tenant_filter.rs`) — the marker table answers only "is this Session a Chat
-- session", never "whose".
--
-- `created_at` and NOT `last_active_at`: the list is ordered by when the Chat
-- session began, and `record_chat_session` deliberately does not move an existing
-- row (see that method) so a resume cannot reorder the user's list.
CREATE TABLE IF NOT EXISTS chat_sessions (
    session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL
);
-- The pair order is the read's ORDER BY, spelled as an index so the list read is
-- an index scan and not a sort. `session_id` is the tie-break the PRIMARY KEY
-- already makes unique, and `idx_task_assistant_sessions_space` above sets the
-- precedent for carrying it. Like that one, an INDEX gets NO `gate` entry.
CREATE INDEX IF NOT EXISTS idx_chat_sessions_created
    ON chat_sessions(created_at DESC, session_id DESC);
CREATE TABLE IF NOT EXISTS scratchpad_sessions (
    session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
    space_path TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
-- The per-Space lookup the re-attach seam makes on EVERY Space entry, which is
-- what earns this an index where `retention.rs`'s sweep deliberately does not
-- have one. Its comment argues against an index on a large file "for a sweep that
-- runs on a user act", and both halves of that objection fail here: the Scratchpad
-- read is not a user act, it is the Space-entry path (`ensureSession` →
-- `scratchpad_ensure_session` → `list_scratchpad_sessions`), so it runs on every
-- entry into a Space rather than on a click.
--
-- WHAT THE INDEX DOES, and what it does NOT do — the previous wording of this
-- comment claimed the two columns were "the read's ORDER BY" and that
-- `idx_task_assistant_sessions_space` set the precedent, and both halves were
-- wrong:
--
--   1. `created_at DESC` is NOT a pair order. The read orders
--      `created_at DESC, session_id` ASCENDING (`scratchpad.rs`, the ORDER BY of
--      `list_scratchpad_sessions`), so the index's second column serves nothing:
--      the PRIMARY KEY's uniqueness makes the tie-break necessary, and a tie-break
--      the index cannot supply is a sort the index cannot skip.
--   2. `idx_task_assistant_sessions_space` is NOT a precedent for carrying a
--      tie-break — it carries no tie-break either, and its query orders
--      `tas.session_id DESC` (`task_assistant.rs`) while this read orders ASC.
--      The difference is measured rather than assumed: `scratchpad.rs`'s own doc
--      block records that with `created_at DESC` in front, `session_id DESC` is
--      IGNORED by the planner while an ASCENDING tie-break is not. So the only
--      shape that would serve the tie-break is `(space_path, created_at DESC,
--      session_id ASC)`, which is deliberately NOT built — see the next note.
--
-- The tie-break sorts ≤1 row per Space. The per-Space cap of 1
-- (`Db::claim_scratchpad_session`) holds the table to one marker per Space in
-- steady state, so a third index column would buy nothing measurable in exchange
-- for a wider index on the one table this seam touches on every Space entry. If
-- that ever stops being true, the change is the third column and this comment,
-- not a silent widening. Like `idx_task_assistant_sessions_space`, an INDEX gets
-- NO `gate` entry — `gate` is for a COLUMN on a table an existing database
-- already holds, and `CREATE INDEX IF NOT EXISTS` is already idempotent on re-open.
CREATE INDEX IF NOT EXISTS idx_scratchpad_sessions_space
    ON scratchpad_sessions(space_path, created_at DESC);
"#;

// ── The Task board tables (spec §2, ADR 0090) — notes on the batch above ───
//
// FIVE tables ride this batch: `stages`, `tasks`, `task_sessions`,
// `task_artifacts` and `workflow_runs`. They ride the idempotent
// `CREATE TABLE IF NOT EXISTS` batch and
// get NO migration entry of their own: `gate` above is a transaction factory for
// adding a COLUMN to an EXISTING table (it probes `pragma_table_info`), so a new
// TABLE needs no gate because the batch is already idempotent on re-open.
// `the_three_task_tables_are_in_schema_and_have_no_gate_entry` pins both halves
// (the name kept its #176 number when `task_artifacts` joined the batch in #180 and
// when `workflow_runs` joined with the auto-chain work;
// the list is what is authoritative).
//
// The #179 Stage-config work DID add three gated COLUMNS — `stages.on_enter_skill`,
// `stages.next_slugs` and `spaces.board_strict` — and those are gates, because
// `stages` and `spaces` are tables a pre-#179 database already holds in an older
// shape. The workflow-graph work added FOUR MORE for the identical reason — `auto`
// and `prompt_prefix` to `stages`, `auto_max_steps` and `auto_ceiling_usd` to
// `spaces` — because both tables are ones an existing user database already holds
// in the older shape, and a missing column is a `no such column` at the first
// `SELECT` rather than a table the batch can create. The counts in those two
// sentences are history, not
// the current surface — the surface is DERIVED from this file's `gate` calls by
// `each_cluster_schema_omits_exactly_one_gated_column` (through
// `gated_columns_in_open_source`, `tests/open.rs`), so nothing here has to be
// kept in step with it. `the_three_task_tables_are_in_schema_and_have_no_gate_entry`
// pins the QUALITATIVE half. That is the distinction the pin draws: a new
// column on an existing table is gate territory, a new table never is — which is
// why `workflow_runs`, the FIFTH table in this batch, rides `SCHEMA` with no gate
// and no entry in that pin's forbidden list by the same rule the four that joined
// it follow.
//
// NO foreign key on `space_path`, on either board table (ADR 0090). Closing a
// Space tab runs `delete_space` (`DELETE FROM spaces WHERE path = ?1`), so a
// board that cascaded away with the tab would lose a person's whole workflow to
// a click that deletes nothing else; `sessions.cwd` carries no FK for exactly
// this reason. The consequence is accepted and named: a Task whose Space has no
// open tab is a **Detached task**, unreachable from the board until the folder
// is re-opened. `task_sessions.session_id` DOES carry the cascade clause the
// `messages`/`native_messages` tables already use — a deleted Session really
// should drop its link row, and the Task card survives it.
//
// `task_artifacts` carries NO foreign key either, and the asymmetry with
// `task_sessions` is the point (ADR 0100). A Session is a row that can actually
// be deleted, so its link row must cascade; a **Task has no delete verb at all**
// (`DELETE FROM tasks` has exactly one site in the tree and it is a test), so an
// FK here could only ever fire on a `delete_space` — which is precisely the
// cascade ADR 0090 forbids, one level down: an artifact dying because a tab
// closed. The cost of the choice is that SQLite will NOT reject a dangling
// `task_id`, so `write_artifact` refuses a missing Task itself (see that method).
//
// `on_enter` is `'none' | 'compact' | 'fresh'` (spec §5). It is a COLUMN rather
// than a constant so both boost strategies can be tried and compared without
// reopening the schema; nothing in v1 writes anything but the default.

// ── The split (ADR 0113) ─────────────────────────────────────────────────────
//
// ONE sibling per subject, named for the subject. The parent above keeps what is
// genuinely shared (the error types, `Db`, `open`, `gate`, the pragmas,
// `LAST_ACTIVITY`, `SCHEMA`) and nothing else. A sibling may read those by full
// path WITHOUT widening, because Rust privacy is "the defining module and its
// descendants" and every sibling is a descendant of this one. What a sibling
// declares `pub` is normally only what a re-export below names, and every one of
// those re-exports is the retention/`rows` precedent doing its job: a `pub` item in a
// private module is unreachable outside `storage/` without the line, and each
// entry states who needs it. TWO sentences here were true until ADR 0124 and are now
// qualified, and both qualify in the SAME direction — a `pub`/`pub(crate)` item with
// NO re-export line, because a re-export nothing in the non-test build reads is an
// `unused_imports` error under CI's `-D warnings` (the `REASON_ADVANCED` rule below):
// `advise` declares nine `pub(crate)` consts and `archive` declares one
// `pub(crate)` fn and one `pub` const, none of them re-exported, all of them read
// through the sibling path by their consumer (`db/tests/archive.rs` reads
// `ARCHIVE_SLUG`; `stages.rs` reads `is_archive_slug`). A test child is a descendant
// of this module, so it needs no widening. The `pub(super)` items the children carry
// fall into THREE categories, and naming all three is the point — the sentence this
// block replaced claimed the first category was the only one. NO TOTAL IS ASSERTED
// HERE, deliberately: an item count in prose rots the moment a child declares one, and
// AGENTS.md's rule is that a count a compiler cannot derive is either measured in a
// test or not written. `grep -cE 'pub\(super\) (fn|const|static|struct|enum|use|mod|type|trait) '`
// over this module's non-test siblings is the instrument that answers the question, and
// it is not worth a line of a docblock:
//
//   * SIBLING→SIBLING, the majority: `rows`' column consts and row mappers,
//     read by every subject that runs a `SELECT`, plus `stages`' five helpers,
//     `archive`'s `seed_archive_stage` (called by `stages`' seed), `seams`'
//     `space_key`, and `auto_guards`' guard projection — which
//     `workflow_runs` reads while it holds the one lock that read has to ride.
//   * PARENT→CHILD: the `migrations` data steps, imported by `mod.rs` just
//     below and called from inside `open`'s `gate` closures. `pub(super)` is what the
//     PARENT needs here, not a sibling reaching sideways — so none of them can be a
//     plain `fn`, and `pub(super)` is the honest spelling of a child's API its parent
//     uses.
//   * TEST-ONLY: `SESSION_` / `MESSAGE_` / `SPACE_` / `STAGE_` / `TASK_ROW_FIELDS`
//     in `rows`, imported by nothing in `src/` except `db/tests/rows.rs`. They are the
//     arity side of the drift guards, so their only consumer is the test tree.

// THE SINGLE DECIDER. One function, one lock, and the only verb in this unit whose
// input is a Session id: it resolves the card, the Space, the frozen launching
// column, the edge, the dedupe and both budgets, then answers with an INSTRUCTION
// rather than a launch — because `storage` never names `crate::agent` (measured: zero
// occurrences outside a comment) and a launch needs a `SessionManager` this layer
// cannot name. `MoveOutcome::on_enter` and `MoveToolOutcome::note` are the in-repo
// template for returning a fact as data for exactly that reason.
// The Chat Client Mode's marker rows (the third narrowed session tenant) are their
// own subject: the table, its idempotent record verb, and the id set the tenant
// filter reads. Shape copied from `task_assistant` — same database, same cascade —
// and it carries NO `space_path` for the reason that file's header states.
// The edge GRAPH question (forward reachability) is its own subject: it reads the
// `stages` rows the `stages` sibling writes but answers a traversal question none
// of those verbs ask, and its only caller is `tasks.rs`'s `move_task`.
mod errors;
mod external_harness;
mod messages;
mod migrations;
mod parent_link;
mod retention;
mod rows;
mod seams;
// The API key of a desktop-owned Search provider (ADR 0121) is its own subject: it
// is the only table in this unit that stores a credential, its read is deliberately
// blind to the environment the eventual consumer resolves first, and its projection
// cannot carry the secret it backs.
mod search_providers;
// The session→card read (D16) is its own subject: it answers a question no other
// sibling asks (which card does THIS Session own, and what does that card sit on),
// and its only caller is the decider above — which is why its read lives on
// `&Connection` and not `&self`.
mod sessions;
// The card-tag subject (the `tasks.tags` column's grammar predicate, cell
// encoding and refusing setter) is its own sibling — ADR 0113's split on a
// subject boundary, the same rule that gave `artifacts` and `stages` their own
// files.
mod scratchpad;
// The narrowed-tenant session exclusion is its OWN subject, not a third copy in
// each of the two surfaces that need it: the two shipped tenants hand-copied a
// `retain` block into `list_sessions` and into `session_recency_rows_filtered`, the
// two must agree ("the contract", `db/sessions.rs`), and a third tenant copied it a
// third time. This child is the mechanism both sites call.

// `DbError`, `FieldPatch` and `HostToolError` are the three the rest of the crate
// names. `BoardError` used to ride this line and it is GONE with the board
// subject: nothing outside `storage/db/` folds its variants any more, so a
// re-export of it would be an `unused_imports` error under CI's `-D warnings`.
pub use errors::{DbError, FieldPatch, HostToolError};

// `Db::open`'s gates and one-time backfills run these data steps.
use migrations::{
    backfill_session_ready, backfill_session_todos, backfill_spaces_from_sessions,
    seed_session_sort_order, seed_space_sort_order,
};

// The row/view types the split moved to [`rows`]. `storage/mod.rs`'s
// `pub use db::{…}` list names them, so this re-export is the whole integration
// fix. EXPLICIT names, not `pub use rows::*`: a glob re-export would widen every
// private mapper and const in `rows` to the crate's public surface, and an unused
// shim of any one of them is an `unused_imports` error under `-D warnings`.
// `MessageRow` / `SessionRow` are NOT here — they stay behind the
// `pub use archimedes_codes_harness::store_rows::{…}` above, which is where they live.
//
// The board vocabulary that used to ride this line (`AdvanceAdvice`, `Artifact`,
// `ArtifactMeta`, `BoardRow`, `MoveOutcome`, `MoveToolOutcome`, `TaskSessionRow`)
// is GONE with the board subjects, together with the re-exports of `session_card`,
// `tasks`, `auto_guards` / `workflow_runs` and the nine `REASON_*` spellings —
// their modules are deleted, so each of those lines was an unresolved-module error
// rather than an unused import. What is left is the session/transcript vocabulary
// the mail client actually answers with.
pub use rows::SessionRecency;

// `PrunedCounts` and the two bounds are the retention subject's PUBLIC surface, and
// they need this line to be nameable at all: `mod db;` is private in
// `storage/mod.rs`, so `crate::storage::db::…` is not a path outside `storage/`,
// and `storage/mod.rs` re-exports the three names below. This is the same widening
// the `rows` re-export above performs for a private sibling's items. `Db`'s verbs
// need no line here — they are inherent methods on the already-re-exported `Db`.
pub use retention::{
    PrunedCounts, MAX_CLOSED_SUBAGENT_TRANSCRIPT_AGE, VACUUM_FREELIST_THRESHOLD_BYTES,
};

#[cfg(test)]
mod tests;
