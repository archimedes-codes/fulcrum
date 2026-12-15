//! Tests for `db/search_providers.rs`: the desktop-owned key store for a Search
//! provider that is NOT in the crate (ADR 0121 — a Search provider is Host-tool
//! territory, so its API key cannot ride `WebSettings`, which is still
//! `archimedes_codes_harness_web::config::WebSettings` and whose new field is the crate
//! release this route exists to avoid).
//!
//! Three things these tests exist to protect, and each one has a test that can
//! actually SEE it:
//!
//!   * **absence is the only spelling of "not configured".** `api_key` is
//!     `NOT NULL` with no `DEFAULT`, and an empty/whitespace-only write DELETES
//!     the row rather than storing `""`. That is `auto_guards`' NULL ≠ 0
//!     discipline (ADR 0082) applied to a secret: a stored `""` would be a
//!     second "no key" the consumer had to special-case, and a provider configured
//!     with an empty key would look configured.
//!   * **the store answers from the row and ONLY from the row.** The env-first
//!     layering of the crate (`web/config.rs:95-110`) lives at the RESOLUTION
//!     site, not here, so a test that sets `SPECSTREAM_API_KEY` in the environment
//!     must still get the row's answer (or `None`). If storage ever grows an env
//!     read, that test reddens.
//!   * **status never carries the secret.** The Settings row shows an existence
//!     bit, so the projection is ids only, and a test asserts the absence of the
//!     secret rather than merely the presence of the ids.
//!
//! WHY EVERY TEST BELOW TAKES `env_lock()` AND CLEARS `SPECSTREAM_API_KEY` even
//! though this layer reads no env var at all. The crate has a `#[cfg(test)]`
//! `clear_web_env` (`web/config.rs:147`) that is unreachable from `src-tauri`, and
//! the desktop has no equivalent list — only the lock. `AGENTS.md` names the
//! failure class that produces: green on CI, wrong on a developer's machine, where
//! a real `SPECSTREAM_API_KEY` is exported in the shell that launched the test
//! binary. The guard lands WITH these tests so the invariant is established before
//! the verb task that actually resolves env → row depends on it.

use crate::storage::db::*;

/// `SPECSTREAM_API_KEY` restore guard (the `commands/settings.rs` /
/// `agent/session/tests/mod.rs` pattern — a copy, because both originals are
/// private to their own module and the restore must happen even when an assertion
/// panics). Caller must hold `crate::test_support::env_lock()`.
struct RestoreEnv(&'static str, Option<std::ffi::OsString>);
impl Drop for RestoreEnv {
    fn drop(&mut self) {
        match self.1.take() {
            // SAFETY: the `ENV_LOCK` is still held at drop time (this guard is
            // declared after the `_lock` guard and outlives it in reverse); no
            // other thread mutates the env concurrently.
            Some(v) => unsafe { std::env::set_var(self.0, v) },
            None => unsafe { std::env::remove_var(self.0) },
        }
    }
}

/// Unset `key` for the rest of the test. Caller must hold `env_lock()` (the
/// `commands/settings.rs` helper of the same name).
fn remove_env(key: &'static str) -> RestoreEnv {
    let prev = std::env::var_os(key);
    // SAFETY: `ENV_LOCK` is held by the caller.
    unsafe { std::env::remove_var(key) };
    RestoreEnv(key, prev)
}

/// Set `key` for the rest of the test. Caller must hold `env_lock()` (the
/// `agent/session/tests/mod.rs` helper of the same name).
fn set_env(key: &'static str, value: &str) -> RestoreEnv {
    let prev = std::env::var_os(key);
    // SAFETY: `ENV_LOCK` is held by caller.
    unsafe { std::env::set_var(key, value) };
    RestoreEnv(key, prev)
}

/// A fresh `Db` in its own scratch dir, on the seeding idiom
/// `agent/host_tools/tests/verbs.rs` uses: `crate::test_support::ScratchDir::in_env_temp` then
/// `Db::open(&dir.join("db.sqlite"))`.
///
/// THE RETURNED `ScratchDir` IS THE FIRST FIELD ON PURPOSE — its `Drop` removes
/// the directory, so a fixture returning only the `Db` would leak the dir and trip
/// `scripts/check-temp-dir-census.sh` (the lock on #96). A test that reopens the
/// same file binds it as `_dir` and reads `dir.join("db.sqlite")` again.
fn fresh_db(tag: &str) -> (crate::test_support::ScratchDir, Db) {
    let dir = crate::test_support::ScratchDir::in_env_temp(&format!("db-{tag}-"), "db");
    let db = Db::open(&dir.join("db.sqlite")).expect("a temp db opens");
    (dir, db)
}

// ── The read: absence is an answer ──────────────────────────────────────────

/// (a) A fresh `Db` answers `None` for an unknown provider id — and `Ok`, not an
/// error. A provider nobody configured is the ORDINARY state (five of the six
/// shipped providers are crate-side and have no row here at all), so absence has to
/// be a value the caller can branch on; an error would make every Settings render
/// for an unconfigured provider a failure.
///
/// This is also the half of the design that says the table exists but is empty: a
/// missing TABLE would answer `Err(Sqlite(no such table))`, so the `Ok(None)` below
/// is simultaneously the pin that `search_provider_keys` rides `SCHEMA`.
#[test]
fn an_unconfigured_provider_answers_none() {
    let _lock = crate::test_support::env_lock();
    let _env = remove_env("SPECSTREAM_API_KEY");
    let (_dir, db) = fresh_db("unset-read");

    assert_eq!(
        db.search_provider_api_key("specstream")
            .expect("the read of an unconfigured provider is Ok"),
        None,
        "a provider with no row is `None` — absence, not an error and not `Some(\"\")`"
    );
}

// ── The round trip ──────────────────────────────────────────────────────────

/// (b) set-then-get round-trips, byte for byte.
///
/// MUTATION (compiles, changes what is returned): bind the read to the wrong
/// column, or trim on the WRITE side beyond the leading/trailing whitespace the
/// contract names — an interior space (`"a b"`) is part of a key and a `trim` that
/// became a `replace(" ", "")` reddens this while a whitespace-only test stays green.
#[test]
fn a_stored_key_reads_back_verbatim() {
    let _lock = crate::test_support::env_lock();
    let _env = remove_env("SPECSTREAM_API_KEY");
    let (_dir, db) = fresh_db("roundtrip");

    db.set_search_provider_api_key("specstream", "ssk-leading AND trailing  ")
        .expect("the write is Ok");

    assert_eq!(
        db.search_provider_api_key("specstream")
            .expect("the read is Ok"),
        // The contract trims, so the surrounding whitespace is gone and NOTHING
        // else moved — the interior space and the case are the key.
        Some("ssk-leading AND trailing".to_string()),
        "the key round-trips, trimmed at the edges and untouched inside"
    );
}

/// (c) Setting twice REPLACES rather than duplicates: one row, the second key
/// wins. `provider_id` is the `PRIMARY KEY`, and the row count is the load-bearing
/// assertion — a second row for one provider would mean the read picked one
/// arbitrarily and the Settings row showed a state the consumer does not hold.
#[test]
fn setting_twice_replaces_and_leaves_one_row() {
    let _lock = crate::test_support::env_lock();
    let _env = remove_env("SPECSTREAM_API_KEY");
    let (_dir, db) = fresh_db("replace");

    db.set_search_provider_api_key("specstream", "the-first-key")
        .expect("first write");
    db.set_search_provider_api_key("specstream", "the-second-key")
        .expect("second write");

    assert_eq!(
        db.search_provider_api_key("specstream")
            .expect("the read is Ok"),
        Some("the-second-key".to_string()),
        "the second write wins — this is an upsert, not an append"
    );
    assert_eq!(
        db.search_provider_key_status().expect("status is Ok"),
        vec!["specstream".to_string()],
        "ONE id, i.e. ONE row — a duplicate row would show up here as a second entry"
    );
}

// ── Clearing: the row's absence is the only empty spelling ──────────────────

/// (d) Setting `""` and `"   "` both REMOVE the row, and the read then answers
/// `None`.
///
/// This is ADR 0082's discipline applied to a secret, and the shape that keeps "no
/// key" a single state: `api_key` is `NOT NULL` with NO `DEFAULT`, so the only way
/// to hold no key is to hold no row. A `DEFAULT ''` would let a Settings save store
/// an empty secret that every consumer would then have to know is really "unset" —
/// the phantom-`$0.00` shape, one meaning by the wrong spelling.
///
/// BOTH spellings are asserted in one test on purpose: they are the same contract
/// (trim, then empty means delete), and a `trim` that was dropped would still pass
/// a `""`-only test while leaving a whitespace-only row behind.
#[test]
fn an_empty_or_whitespace_key_removes_the_row() {
    let _lock = crate::test_support::env_lock();
    let _env = remove_env("SPECSTREAM_API_KEY");
    let (_dir, db) = fresh_db("clear");

    db.set_search_provider_api_key("specstream", "a-real-key")
        .expect("seed write");

    db.set_search_provider_api_key("specstream", "")
        .expect("an empty key is a DELETE, and a DELETE is Ok");
    assert_eq!(
        db.search_provider_api_key("specstream")
            .expect("the read is Ok"),
        None,
        "`\"\"` removes the row rather than storing an empty secret"
    );

    db.set_search_provider_api_key("specstream", "second-key")
        .expect("reseed write");
    db.set_search_provider_api_key("specstream", "   ")
        .expect("a whitespace-only key is a DELETE too");
    assert_eq!(
        db.search_provider_api_key("specstream")
            .expect("the read is Ok"),
        None,
        "whitespace-only trims to empty and takes the same branch — no row of spaces"
    );
    assert_eq!(
        db.search_provider_key_status().expect("status is Ok"),
        Vec::<String>::new(),
        "and the cleared provider is gone from the status list, not shown as configured"
    );
}

/// (d-bis) Clearing a provider that was never configured is an `Ok(())` no-op.
///
/// A Settings "clear" on an unconfigured provider is reachable (the row can be gone
/// because another window cleared it, or because the person never typed one), and
/// `DELETE` matching zero rows is not a failure. This is `set_auto_guards`' silent
/// no-op on a missing row, same reasoning.
#[test]
fn clearing_an_unconfigured_provider_is_a_silent_ok() {
    let _lock = crate::test_support::env_lock();
    let _env = remove_env("SPECSTREAM_API_KEY");
    let (_dir, db) = fresh_db("clear-absent");

    db.set_search_provider_api_key("never-configured", "")
        .expect("clearing nothing is Ok, not an error");
    assert_eq!(
        db.search_provider_key_status().expect("status is Ok"),
        Vec::<String>::new(),
        "and it did not fabricate a row"
    );
}

// ── Status: the existence bit, never the secret ─────────────────────────────

/// (e) + (f) Status lists the ids that HAVE a key, omits the one that does not,
/// and **never carries a secret**.
///
/// (f) is the assertion that matters and it is an ABSENCE check: the returned
/// `Vec<String>` is the ids, so a value that also held the key (or a `provider:key`
/// concatenation, or the key as a prefix) reddens it. A Settings row shows "a key is
/// stored" without the renderer ever holding the secret — the same reason
/// `get_board` carries artifact KEYS and never the markdown.
#[test]
fn status_lists_configured_ids_and_never_a_secret() {
    let _lock = crate::test_support::env_lock();
    let _env = remove_env("SPECSTREAM_API_KEY");
    let (_dir, db) = fresh_db("status");

    // A secret-shaped sentinel per provider, so the absence check below has
    // something distinctive to look for.
    db.set_search_provider_api_key("specstream", "SENTINEL-ONE")
        .expect("write one");
    db.set_search_provider_api_key("keenable", "SENTINEL-TWO")
        .expect("write two");

    let mut status = db.search_provider_key_status().expect("status is Ok");
    status.sort();

    assert_eq!(
        status,
        vec!["keenable".to_string(), "specstream".to_string()],
        "both configured ids, and the third (never configured) is absent"
    );
    for entry in &status {
        assert!(
            !entry.contains("SENTINEL-ONE") && !entry.contains("SENTINEL-TWO"),
            "status is the EXISTENCE bit — an id list that contains a key leaks \
             the secret into every Settings render and every log line: {entry}"
        );
    }
    assert_eq!(
        status.len(),
        2,
        "exactly the two configured providers — a third entry would mean a row \
         was fabricated for the unconfigured one"
    );
}

// ── Durability ──────────────────────────────────────────────────────────────

/// (g) The key survives a reopen: drop the `Db`, `Db::open` the same path, read
/// again.
///
/// A key that lived only as long as the process would make every launch ask for it
/// again, and this is the test that says the write was a committed row rather than
/// something the connection held. It also pins the durability half of the
/// `SCHEMA`-only route: `CREATE TABLE IF NOT EXISTS` runs on every `Db::open`, so a
/// pre-existing database picks the table up on next open with NO migration step —
/// which is exactly what reopening here exercises.
#[test]
fn a_stored_key_survives_a_reopen() {
    let _lock = crate::test_support::env_lock();
    let _env = remove_env("SPECSTREAM_API_KEY");
    let (dir, db) = fresh_db("reopen");
    let path = dir.join("db.sqlite");

    db.set_search_provider_api_key("specstream", "a-persisted-key")
        .expect("write");
    drop(db);

    let reopened = Db::open(&path).expect("the same file reopens");
    assert_eq!(
        reopened
            .search_provider_api_key("specstream")
            .expect("the read after reopen is Ok"),
        Some("a-persisted-key".to_string()),
        "the row is on disk, not in the connection"
    );
    assert_eq!(
        reopened
            .search_provider_key_status()
            .expect("status after reopen is Ok"),
        vec!["specstream".to_string()],
        "and the table itself is there on the reopened handle"
    );
}

// ── The env guard: storage answers from the row, never from the environment ──

/// (h) With `SPECSTREAM_API_KEY` SET IN THE ENVIRONMENT, the storage read still
/// answers from the row — and still answers `None` when there is no row.
///
/// This is the test the later verb task leans on, and it is deliberately the
/// OPPOSITE of the crate's layering: `web/config.rs:95-110` resolves env-then-config
/// at the RESOLUTION site, and this layer is storage, so the env var must be
/// INVISIBLE here. Two directions are pinned, because a one-sided test cannot tell
/// "storage ignores env" from "storage prefers env":
///
///   * env set + row set  → the ROW's value (an env read would return the env value);
///   * env set + no row   → `None` (an env fallback would return `Some(env)`).
///
/// The `_lock` is held across the whole test and the guard restores on drop, so a
/// sibling test never sees this variable mutated (the `commands/settings.rs`
/// `#[allow(clippy::await_holding_lock)]` reasoning, minus the `await`).
#[test]
fn storage_never_consults_the_environment() {
    let _lock = crate::test_support::env_lock();
    let _cleared = remove_env("SPECSTREAM_API_KEY");
    let (_dir, db) = fresh_db("env-blind");

    // The rowless case FIRST, while the env is still clear, so the comparison
    // below is a real before/after and not two reads of a mutated world.
    assert_eq!(
        db.search_provider_api_key("specstream")
            .expect("the read is Ok"),
        None,
        "no row, no env → None (the baseline this test compares against)"
    );

    let _set = set_env("SPECSTREAM_API_KEY", "ENV-VALUE-MUST-BE-INVISIBLE");
    assert_eq!(
        db.search_provider_api_key("specstream")
            .expect("the read is Ok"),
        None,
        "an env var alone does NOT make storage answer `Some` — the env read belongs \
         to the caller, and storage that grew one would hand the verb task a key it \
         never stored"
    );

    db.set_search_provider_api_key("specstream", "THE-STORED-ROW-VALUE")
        .expect("write");
    assert_eq!(
        db.search_provider_api_key("specstream")
            .expect("the read is Ok"),
        Some("THE-STORED-ROW-VALUE".to_string()),
        "with both present, storage answers the ROW — env first is the caller's \
         resolution order, not this layer's"
    );
}

// ── The schema's own shape ──────────────────────────────────────────────────

/// `api_key` is `NOT NULL` with NO `DEFAULT`, pinned at the schema level rather
/// than only through the verbs, because the verb contract can be upheld while the
/// column quietly gains a `DEFAULT ''` — and that DEFAULT is the second spelling of
/// "no key" this table exists to avoid. `auto_guards` pins `dflt_value` for the same
/// reason (its `None` assertion would also pass under a `DEFAULT 0` someone later
/// improves).
#[test]
fn the_api_key_column_is_not_null_with_no_default() {
    let _lock = crate::test_support::env_lock();
    let _env = remove_env("SPECSTREAM_API_KEY");
    let (_dir, db) = fresh_db("column-shape");

    let notnull: Vec<i64> = super::support::raw_i64s(
        &db,
        "SELECT \"notnull\" FROM pragma_table_info('search_provider_keys') WHERE name = 'api_key'",
    );
    let dflt: Vec<String> = super::support::raw_column(
        &db,
        "SELECT COALESCE(dflt_value, '<none>') FROM pragma_table_info('search_provider_keys') \
         WHERE name = 'api_key'",
    );

    assert_eq!(
        notnull,
        vec![1],
        "`api_key` is NOT NULL — an empty key is the row's absence, so an empty \
         string can never be stored"
    );
    assert_eq!(
        dflt,
        vec!["<none>".to_string()],
        "and it carries NO DEFAULT: a `DEFAULT ''` would hand the table a second, \
         storable spelling of \"not configured\""
    );
}

// ── The one-way drop of the column `SCHEMA` no longer declares ───────────────

/// (R1, the branch-local hazard) A database whose `search_provider_keys` table
/// still carries the dropped `updated_at INTEGER NOT NULL` column must open
/// CLEANLY, the column must be GONE afterwards, and
/// `set_search_provider_api_key` must then SUCCEED.
///
/// WHY THIS TEST IS THE DELIVERABLE AND NOT THE MIGRATION. `SCHEMA` declares the
/// table with TWO columns today; it used to declare three. `CREATE TABLE IF NOT
/// EXISTS` does not touch a table that already exists, so every developer and
/// tester who ran the earlier commit of this branch holds a three-column table
/// while the code writes a two-column upsert — and pressing Save in Settings
/// answers `NOT NULL constraint failed: search_provider_keys.updated_at`. Nothing
/// about that shape shows up at compile time, and no CI job has ever held such a
/// file, which is precisely the class this repo names "green on CI, wrong on a
/// developer's machine". The migration is invisible without this fixture, because
/// on the database the rest of the suite builds — a FRESH one — it does nothing at
/// all. So the fixture builds the OLD shape by hand, the way
/// `opening_a_pre_rip_out_database_migrates_it` builds the old `sessions` and
/// `spaces_trusted_column_fresh_and_migrated` builds the old three-column `spaces`:
/// a raw `Connection`, the pre-migration `CREATE`, rows seeded, then `Db::open` as
/// the code under test.
///
/// THREE assertions, because the migration can fail in three distinct ways:
///   * the column is GONE (a migration that never ran leaves it);
///   * the WRITE succeeds (the actual defect — a column can also be dropped by a
///     migration that bricks the open, so both the open and the write are asserted);
///   * the pre-existing ROW survives (a drop that recreated the table would pass
///     the first two and destroy a person's stored key — the one thing this table
///     holds, and the `agent_id` migration's "the pre-existing row survives" arm
///     applied to a credential).
///
/// And a SECOND `Db::open` on the same file, because idempotence is what keeps a
/// migration from being a one-shot: the `pragma_table_info` probe is the guard, so
/// the second open must be a clean no-op rather than an `ALTER` naming a column
/// that is no longer there — an error at that point is a bricked app, not a
/// warning.
#[test]
fn a_database_carrying_the_dropped_updated_at_column_migrates() {
    let _lock = crate::test_support::env_lock();
    let _env = remove_env("SPECSTREAM_API_KEY");
    let dir = crate::test_support::ScratchDir::in_env_temp("db-ss-migration-", "db");
    let path = dir.join("db.sqlite");

    // The OLD shape, hand-built: three columns, one row, one connection, then
    // DROPPED. `Db::open` is the thing under test, so it must not be the thing
    // that creates this table.
    {
        let conn = Connection::open(&path).expect("raw open of the fixture db");
        conn.execute_batch(
            "CREATE TABLE search_provider_keys (
                provider_id TEXT PRIMARY KEY,
                api_key     TEXT NOT NULL,
                updated_at  INTEGER NOT NULL
            );
            INSERT INTO search_provider_keys (provider_id, api_key, updated_at) \
             VALUES ('specstream', 'ss_the_pre_existing_key', 1700000000);",
        )
        .expect("the old three-column table");
        // The premise, pinned: this file really is the shape the hazard describes.
        // Without it the test could be asserting against a two-column database and
        // the migration would never be reached — the vacuous-guard shape.
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM pragma_table_info('search_provider_keys') \
                 WHERE name = 'updated_at'",
                [],
                |row| row.get::<_, i64>(0),
            )
            .expect("the premise probe"),
            1,
            "the fixture must start WITH `updated_at`, or this test proves nothing"
        );
    }

    let db = Db::open(&path).expect(
        "a database carrying the dropped column opens — the migration runs, it does \
         not brick startup",
    );

    // (a) The column is gone.
    assert_eq!(
        super::support::raw_scalar(
            &db,
            "SELECT COUNT(*) FROM pragma_table_info('search_provider_keys') \
             WHERE name = 'updated_at'",
        ),
        0,
        "`updated_at` is dropped by `Db::open` — the table now matches `SCHEMA`"
    );
    // The two columns `SCHEMA` declares are BOTH still there, so this is a DROP and
    // not a recreate-and-lose-half. A probe on the surviving pair is the arm that
    // distinguishes the two.
    assert_eq!(
        super::support::raw_column(
            &db,
            "SELECT name FROM pragma_table_info('search_provider_keys') ORDER BY name",
        ),
        vec!["api_key".to_string(), "provider_id".to_string()],
        "exactly the two columns `SCHEMA` declares survive the drop"
    );

    // (a2) THE PRE-EXISTING ROW SURVIVES, read BEFORE anything overwrites it.
    // This arm is the one the two above cannot carry: a migration that `DROP
    // TABLE`s and re-`CREATE`s the two-column table satisfies the column probe
    // (the column is gone), satisfies the surviving-pair probe (both columns are
    // there), satisfies the write, and satisfies the read-back — and loses every
    // stored credential on the way. Measured, not assumed: replaying that
    // recreate against a hand-built three-column table passes all four of the
    // other assertions here. Only reading the seeded value BEFORE the upsert
    // below can tell a DROP COLUMN from a recreate, because after the upsert the
    // row holds the test's own write and no longer witnesses anything. This is
    // the `agent_id` migration's "the pre-existing row survives" arm applied to a
    // credential, which is the one thing this table holds.
    assert_eq!(
        db.search_provider_api_key("specstream")
            .expect("the read is Ok"),
        Some("ss_the_pre_existing_key".to_string()),
        "the pre-existing credential survives the drop — a recreate-and-reseed \
         would pass every other assertion in this test"
    );

    // (b) THE WRITE THAT USED TO FAIL. This is the defect: the two-column upsert
    // against the three-column table.
    db.set_search_provider_api_key("specstream", "ss_the_new_key")
        .expect(
            "saving a key succeeds on a migrated database — before the migration \
             this is `NOT NULL constraint failed: search_provider_keys.updated_at`",
        );
    assert_eq!(
        db.search_provider_api_key("specstream")
            .expect("the read is Ok"),
        Some("ss_the_new_key".to_string()),
        "and the new key is what reads back"
    );

    // (c) Idempotence: a SECOND open must be a clean no-op. The probe finds no
    // column, so no `ALTER` is attempted; an attempted `DROP COLUMN` on a column
    // that is gone is an error, and an error out of `Db::open` is a bricked app.
    drop(db);
    let reopened = Db::open(&path)
        .expect("the already-migrated file reopens (the probe is the idempotence guard)");
    assert_eq!(
        reopened
            .search_provider_api_key("specstream")
            .expect("the read after the second open is Ok"),
        Some("ss_the_new_key".to_string()),
        "and the second open changed nothing"
    );
}

/// (R1, the fresh-database half) A FRESH `Db` still works, and the probe is a
/// no-op on it.
///
/// The other direction, and the one that keeps the migration cheap: on a database
/// the batch just created the probe finds nothing, so no `ALTER` is attempted and
/// no write is issued. `an_unconfigured_provider_answers_none` already proves the
/// two-column table arrives from `SCHEMA`; this pins the drop's OWN cost on the
/// common path — zero columns removed, zero rows touched, and a key save that works
/// on a database that never had the column. Asserting the column count is TWO
/// rather than merely asserting the write succeeds is what makes this fail if the
/// migration ever grows into something that ADDS a column or recreates the table.
#[test]
fn a_fresh_database_never_meets_the_dropped_column() {
    let _lock = crate::test_support::env_lock();
    let _env = remove_env("SPECSTREAM_API_KEY");
    let (_dir, db) = fresh_db("drop-noop");

    assert_eq!(
        super::support::raw_column(
            &db,
            "SELECT name FROM pragma_table_info('search_provider_keys') ORDER BY name",
        ),
        vec!["api_key".to_string(), "provider_id".to_string()],
        "a fresh database has EXACTLY the two columns `SCHEMA` declares — the drop \
         migration adds and removes nothing here"
    );
    db.set_search_provider_api_key("specstream", "ss-fresh-key")
        .expect("a fresh database saves a key");
    assert_eq!(
        db.search_provider_api_key("specstream")
            .expect("the read is Ok"),
        Some("ss-fresh-key".to_string()),
        "and reads it back"
    );
}
