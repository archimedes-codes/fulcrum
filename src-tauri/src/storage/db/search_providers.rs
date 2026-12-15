//! The **desktop-owned Search-provider key** subject of `db`: the API key a Search
//! provider that is NOT in the crate reads its credential from.
//!
//! WHY THIS SUBJECT EXISTS AT ALL (ADR 0121). A Search provider is Host-tool
//! territory — its substance acts on host-owned state (the person's API key and
//! proxy setting) and on nothing the engine confines — so the next one ships on the
//! desktop side, and a desktop-side provider CANNOT carry its key on `WebSettings`:
//! that type is still `archimedes_codes_harness_web::config::WebSettings` (re-exported at
//! `src-tauri/src/config.rs:47`), and a new field on it is a breaking change to a
//! plain `pub struct` — the crate release this whole route exists to avoid. SQLite
//! is the carrier, and it costs nothing elsewhere: the verb that will need the key
//! already holds `db: &Arc<Db>` (`exec::run`'s existing parameter), so no signature
//! changes and no `router.rs` edit. Adding provider #7 is then one row and one
//! `provider_id`, not one more crate release.
//!
//! WHY ITS OWN FILE (ADR 0113): `storage/db/` splits by SUBJECT, not by table —
//! `board.rs` reads four tables, `stages.rs` owns one. This is a new subject, so it
//! gets a new sibling, and `tests/` grows the mirror child.
//!
//! WHY THE RESOLUTION ORDER IS NOT HERE. The crate's own layering — each credential
//! in `archimedes-codes-harness-web`'s `WebConfig::from_web_settings` is `non_empty_env(…)`
//! `.or_else(…)` over the settings block (env-first throughout, unchanged
//! 0.8.0 → the pinned 0.10.0) — resolves **env first, then the
//! stored value**, and the eventual consumer must match it. This file does NOT
//! implement that: env-first lives at the RESOLUTION site — the caller that decides
//! which credential to hand the HTTP request — and storage answers from the row and
//! ONLY from the row. Two copies of a precedence rule is how the Settings screen and
//! the live request start disagreeing about which key is in force, and `db/tests/
//! search_providers.rs::storage_never_consults_the_environment` is the pin that keeps
//! this layer blind to the environment.
//!
//! WHY THE TABLE IS IN `mod.rs`'s `SCHEMA` AND NOT IN `migrations.rs`: `SCHEMA` is a
//! `CREATE TABLE IF NOT EXISTS` batch that runs on every `Db::open`, so a
//! pre-existing user database picks the table up on its next open. `gate` is a
//! transaction factory for adding a COLUMN to a table an older database already
//! holds; a new TABLE needs no gate. That is the same reasoning the five Task-board
//! tables state beside the batch.
//!
//! WHY THERE IS NO TIMESTAMP COLUMN, and why a database that HAS one still opens.
//! This table shipped with an `updated_at`, written
//! on every upsert and selected by nothing — not by the read, not by the projection,
//! not by the DTO. The repo's rule is that a column nothing reads is a column nothing
//! keeps honest, so it is gone, and with it went the private `now_secs` it existed to
//! feed: that helper hand-rolled `SystemTime::now().duration_since(UNIX_EPOCH)` in a
//! unit whose `mod.rs` imports `archimedes_codes_harness_core::clock::now_ms` precisely so there is
//! NO second clock body to drift. Dropping the column removes the drift by removing the
//! body, which is the better of the two fixes the finding offered. "It is gone" is true
//! of `SCHEMA` and NOT of every database, though: `CREATE TABLE IF NOT EXISTS` leaves an
//! existing table alone, so a file written by the earlier commit still carries the column
//! and the two-column upsert above would fail its `NOT NULL` at the first Settings save.
//! `Db::open` drops it — the `sessions.agent_id` drop's shape, probed via
//! `pragma_table_info` inside one transaction — and
//! `a_database_carrying_the_dropped_updated_at_column_migrates` pins that the save then
//! succeeds. A future "set three
//! days ago" caption in Settings re-adds it deliberately — column, projection and DTO
//! field together, in the one change that gives it a reader.

// WHY THIS FILE PANICS ON A POISONED MUTEX (AGENTS.md's poisoned-mutex rule):
// every `.expect("db mutex poisoned")` below guards `Db`'s ONE shared
// `rusqlite::Connection` — a single, shared resource a panic mid-transaction can
// leave genuinely unusable — so these sites panic rather than recover. The rule and
// the in-repo worked example (`record_messages_batch`) are documented on that method.

use rusqlite::params;

use super::{Db, DbError};

impl Db {
    // ── The desktop-owned Search-provider keys ─────────────────────────────
    //
    // A READ/WRITE PAIR over `search_provider_keys` plus one projection that
    // deliberately cannot carry the secret. Keyed by the CALLER's `provider_id`
    // string and nothing else — no enum of known providers lives here, which is the
    // whole point: a second desktop-owned provider costs a row, not a new table or a
    // new verb.

    /// The stored API key for one desktop-owned Search provider, `None` when never
    /// configured.
    ///
    /// `None` is the ONLY spelling of "no key" this layer has, and it is an ANSWER
    /// rather than a failure — a provider nobody configured is the ordinary state
    /// (every crate-side provider has no row here at all), and a caller that had to
    /// distinguish "unconfigured" from "the database is broken" would have to open the
    /// database twice to render a Settings screen.
    ///
    /// NO environment read, deliberately (see the file header): env-first is the
    /// caller's resolution order, matching the crate's layering at the site that
    /// resolves it, and a storage layer that also consulted env would silently win or
    /// lose against that caller depending on which read ran first.
    ///
    /// `QueryReturnedNoRows` is matched EXPLICITLY (the `auto_guards_on` precedent)
    /// rather than folded into a `query_map(..).next()`: once the mapper
    /// can error, a chain makes "row present but unreadable" indistinguishable from
    /// "no such row", and here those two differ — one is `None`, the other is a bug
    /// worth hearing about.
    pub fn search_provider_api_key(&self, provider_id: &str) -> Result<Option<String>, DbError> {
        let guard = self.conn.lock().expect("db mutex poisoned");
        match guard.query_row(
            "SELECT api_key FROM search_provider_keys WHERE provider_id = ?1",
            params![provider_id],
            |row| row.get::<_, String>(0),
        ) {
            Ok(key) => Ok(Some(key)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Store (or replace) a provider's key. An empty or whitespace-only `api_key`
    /// DELETES the row.
    ///
    /// One verb for both directions, so there is NO WAY to store an empty secret:
    /// the argument is trimmed and an empty trimmed result takes the `DELETE` branch,
    /// which is what keeps "not configured" to exactly one spelling — the row's
    /// absence. `api_key` is `NOT NULL` with no `DEFAULT` for the same reason
    /// `auto_guards`' `NULL` ≠ `0` discipline gives (ADR 0082, applied to a
    /// credential): a storable `""` would be a second "no key" that every consumer
    /// must special-case, and a Settings save that lost the typed value would look
    /// like a configured provider with a blank key.
    ///
    /// The trim is the only normalisation performed. A key with an interior space is
    /// stored with it, because whether a credential is WELL-FORMED is the provider
    /// call's question, not storage's — refusing or rewriting a value the wire does
    /// not forbid is storage inventing a rule (the `set_stage_prompt_prefix`
    /// argument), and here it would also corrupt a key the person copy-pasted
    /// correctly.
    ///
    /// An upsert on the `PRIMARY KEY`, so setting twice replaces rather than
    /// duplicates — two rows for one provider would leave the read above choosing one
    /// arbitrarily while the Settings row showed the other. The two statements below are
    /// the whole write; a `DELETE`-then-`INSERT` would work identically against this
    /// single-column payload and was passed over for the one statement.
    ///
    /// Clearing a provider that has no row is a silent `Ok(())`: `DELETE` matching
    /// zero rows is not a failure, and a Settings "clear" on an unconfigured provider
    /// is reachable (another window cleared it first). [`Db::set_auto_guards`]'s
    /// no-op-on-missing-row shape, and the same matched-count discard.
    pub fn set_search_provider_api_key(
        &self,
        provider_id: &str,
        api_key: &str,
    ) -> Result<(), DbError> {
        let key = api_key.trim();
        let guard = self.conn.lock().expect("db mutex poisoned");
        if key.is_empty() {
            // The DELETE branch: absence is the only stored spelling of "no key".
            guard.execute(
                "DELETE FROM search_provider_keys WHERE provider_id = ?1",
                params![provider_id],
            )?;
            return Ok(());
        }
        guard.execute(
            "INSERT INTO search_provider_keys (provider_id, api_key) VALUES (?1, ?2) \
             ON CONFLICT(provider_id) DO UPDATE SET api_key = excluded.api_key",
            params![provider_id, key],
        )?;
        Ok(())
    }

    /// Which providers HAVE a stored key — the ids, never the keys.
    ///
    /// The existence bit a Settings row needs to render "configured" without the
    /// renderer ever holding the secret, which is the same reason `get_board` carries
    /// artifact KEYS and never the markdown: a projection that returns the key can be
    /// logged, serialised into a frame, or cached by whoever calls it next, and a
    /// credential escapes through whichever of those happens first. The projection is
    /// `provider_id` alone so the leak is unrepresentable rather than merely
    /// discouraged.
    ///
    /// `ORDER BY provider_id`, so the list is stable across two opens of the same
    /// database — a Settings list that reordered between renders reads as churn —
    /// and the SQL is cheaper than a caller-side sort.
    ///
    /// Empty rather than an error when nothing is configured — the table's existence
    /// is what `Db::open` guarantees, so an empty list means what it says.
    pub fn search_provider_key_status(&self) -> Result<Vec<String>, DbError> {
        let guard = self.conn.lock().expect("db mutex poisoned");
        let mut rows =
            guard.prepare("SELECT provider_id FROM search_provider_keys ORDER BY provider_id")?;
        let ids = rows
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ids)
    }
}
