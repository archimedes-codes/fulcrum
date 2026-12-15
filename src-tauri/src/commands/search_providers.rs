//! The **desktop-owned Search-provider key** IPC surface: read its state, write it.
//!
//! ADR 0121 put a Search provider on the Client side — its substance acts on
//! host-owned state (the person's API key, the proxy setting) and on nothing the
//! engine confines — and because `WebSettings` is still
//! `archimedes_codes_harness_web::config::WebSettings`, the key could not ride the settings
//! document. [`crate::storage::db::search_providers`] is the carrier (Task 1);
//! `agent/host_tools/exec/search.rs` is the consumer (Task 4, the
//! `specstream_search` verb). This module is the middle: the door a person uses to
//! put a key there from Settings.
//!
//! # WHY THE READ ANSWERS STATE AND NEVER THE SECRET
//!
//! [`SearchProviderKeyDto`] carries `configured` and `hasEnvOverride` and no key
//! field, so a secret cannot cross IPC *rather than* merely should not. The existing
//! model-provider rows do echo a stored key back across the wire to fill a text
//! field, and that is a real leak surface — an IPC response is loggable, cacheable
//! and frame-serialisable by whoever calls next, which is the argument
//! `Db::search_provider_key_status` makes for projecting ids instead of keys. This
//! command is the projection's only consumer, so the DTO repeats the projection:
//! Settings shows a badge and an empty field, never the stored value. The row is
//! therefore WRITE-ONLY, and the placeholder ("Not configured") plus the badge are
//! what stands in for the value.
//!
//! # WHY `hasEnvOverride` IS ON THE WIRE AT ALL
//!
//! Credential resolution is env-first, then the stored row, at the resolution site
//! (`exec/search.rs`, matching the crate's layering at `web/config.rs:95-110`). A
//! precedence rule a person cannot see is a bug they must discover: with
//! `SPECSTREAM_API_KEY` exported, editing the Settings field changes nothing, and
//! the honest reading of that is "the app is broken". So the DTO carries the bit and
//! the row says the sentence.
//!
//! The predicate here is `present AND not blank`, deliberately the SAME filter the
//! resolution site applies to its env read — a caption claiming precedence for
//! `SPECSTREAM_API_KEY=""` would be a second, more annoying bug than the invisible
//! precedence. That makes this the second site that reads the variable, which is
//! stated rather than hidden: storage stays env-blind (`db/tests/search_providers.rs
//! ::storage_never_consults_the_environment` is the pin), the resolution site owns
//! the precedence, and this layer only REPORTS the environment so the UI can tell
//! the truth about it.
//!
//! # WHY THE PROVIDER ID IS NOT OWNED HERE
//!
//! Storage is keyed by the CALLER's `provider_id` string and holds no enum of known
//! providers — that is Task 1's design, so a second desktop-owned provider costs a
//! row and not a table. But the Settings row needs to render `configured: false` for
//! a provider with no row, which a pure read of the table cannot say (absence of a
//! row is all it has). So the LIST of desktop-owned providers is this layer's. The
//! ID, however, is the verb's: [`SPECSTREAM_PROVIDER_ID`] is an alias for
//! `crate::agent::host_tools::SPECSTREAM_PROVIDER_ID`, the const
//! `exec/search.rs` looks the credential up under. It used to be a hand-copy of that
//! spelling, and the test that claimed to guard it only asserted the copy equalled a
//! literal re-typed into the test — green through a rename of every verb literal,
//! which is the drift it existed to refuse. One const, one spelling.
//!
//! WHAT THE SURVIVING PIN COVERS, stated exactly, because the paragraph above
//! describes the pin that consolidation DELETED rather than the one left behind:
//! `the_provider_id_spells_what_the_verb_reads` asserts the VALUE of the one
//! remaining const. Rust-to-Rust drift is now unrepresentable — this layer and the
//! verb cannot disagree, there being one spelling left to rename — and renaming its
//! value reddens that test, the value being also the primary key of a persisted row.
//!
//! What is pinned by NOTHING on THIS side is the TypeScript copy.
//! `SPECSTREAM_PROVIDER_ID` in `src/components/settings/WebSearchSection.tsx` is a
//! hand-copy with no cross-language join to this const, and the file that DOES join
//! Rust and frontend provider vocabulary —
//! `src-tauri/tests/search_provider_vocabulary.rs` — parses exactly two things out of
//! that `.tsx`: the `closedSelectValue(…)` option array and the `<SelectItem>` menu.
//! `specstream` is deliberately in NEITHER (it is not a crate `SEARCH_PROVIDERS` id,
//! so naming it in either would redden a Rust test for a correct choice), so that file
//! cannot see the literal either. Renaming the TS copy is LOUD on its own side — the
//! literal is observed by assertions across `WebSearchSection.test.tsx`,
//! `SettingsPage.test.tsx`, `App.test.tsx` and `tauri.test.ts`, so a rename reddens the
//! TypeScript suite — and silent on THIS side: no Rust test observes it. How many
//! assertions observe it is deliberately not carried here, because a carried figure
//! moves with every test added and a stale one reads as a broken guard; measure it when
//! you need it: `grep -c '"specstream"' src/components/settings/WebSearchSection.test.tsx
//! src/components/settings/SettingsPage.test.tsx src/App.test.tsx src/lib/tauri.test.ts`.
//! What nothing can observe is the DRIFT: no
//! single test reads both literals, so a one-sided rename is a mismatch neither suite
//! can see — the TypeScript suite goes green again the moment its own copy is renamed
//! to match itself, and this side never notices the verb answering "no API key
//! configured" under a key nobody writes any more. Recorded, not closed here — closing
//! it means a third parse in that vocabulary test, which is a different change from the
//! one that consolidated the const.

use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use crate::agent::SettingsError;
use crate::storage::Db;

/// The one desktop-owned Search provider whose key this surface reads and writes.
///
/// NOT declared here any more — it is `crate::agent::host_tools::SPECSTREAM_PROVIDER_ID`,
/// the verb's own const, re-exported at [`host_tools`] and named here. This used to be a
/// second owner of the spelling: a `pub const` beside five literals in the verb, joined
/// only by a test asserting the const equalled a literal typed into the test — a pin that
/// stayed green when all five verb literals were renamed, while the Settings row went on
/// writing under `specstream` and the verb answered "no API key configured". One const,
/// named at every site, makes that drift unrepresentable. `exec/search.rs`'s docblock on
/// the const carries the layering argument for why it lives with the verb.
///
/// A `const` and not an enum either way: storage keys on the caller's string and holds no
/// provider vocabulary, which is Task 1's design, and a second desktop-owned provider is
/// one row plus one entry in [`DESKTOP_OWNED_SEARCH_PROVIDERS`] — no table, no migration,
/// no crate release (ADR 0121).
///
/// [`host_tools`]: crate::agent::host_tools
pub const SPECSTREAM_PROVIDER_ID: &str = crate::agent::host_tools::SPECSTREAM_PROVIDER_ID;

/// Every provider whose key is desktop-owned, i.e. every provider this read must
/// ANSWER FOR even when it has no row.
///
/// Why the list is needed at all: `Db::search_provider_key_status` is a projection of
/// rows that EXIST, so on its own it cannot tell a Settings row "not configured" from
/// "nothing to show" — absence of a row is all storage has. This list is the set the
/// row set is completed from, and it lives here because this layer is the one that
/// knows which providers are desktop-owned.
///
/// `pub` and not `pub(crate)` for ONE reason and no consumer YET: the mechanical
/// guard `docs/features/specstream-search-known-gaps.md` §3 defers has to name the
/// AUTHORITY on "desktop-owned" from an integration test, and a guard that could not
/// reach this list would re-spell the set inside itself — moving the drift instead of
/// removing it. `SPECSTREAM_PROVIDER_ID` above is already `pub` for the same
/// cross-target reason. Widening a `const` changes no behaviour; the guard is the
/// change that gives it a reader outside this module.
pub const DESKTOP_OWNED_SEARCH_PROVIDERS: [&str; 1] = [SPECSTREAM_PROVIDER_ID];

/// The env var whose presence OVERRIDES whatever is stored, for
/// [`SPECSTREAM_PROVIDER_ID`] and for no other provider.
const SPECSTREAM_API_KEY_ENV: &str = "SPECSTREAM_API_KEY";

/// The state of ONE desktop-owned Search provider's key — `rename_all = "camelCase"`
/// (`providerId`, `configured`, `hasEnvOverride`), `Serialize`-only (wire-out: nothing
/// in the frontend ever sends this back).
///
/// There is deliberately NO key field. The existing model-provider rows read a stored
/// key across IPC to fill a text input; this DTO cannot, which is why the Settings row
/// is write-only and its badge is the only thing it can show. See the module header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchProviderKeyDto {
    /// The storage key this row describes (`"specstream"` today).
    pub provider_id: String,
    /// A row EXISTS in `search_provider_keys` for this provider — i.e. a key is
    /// stored. `false` is an answer, not a failure.
    pub configured: bool,
    /// `SPECSTREAM_API_KEY` is set and non-blank, so the stored value is currently
    /// IGNORED by the verb. The UI must say so: env-first resolution is otherwise
    /// invisible, and a person editing the field sees no effect and concludes the app
    /// is broken.
    pub has_env_override: bool,
}

impl SearchProviderKeyDto {
    fn new(provider_id: &str, configured: bool) -> Self {
        Self {
            provider_id: provider_id.to_string(),
            configured,
            has_env_override: env_override_for(provider_id),
        }
    }
}

/// Does the environment currently override the stored key for THIS provider?
///
/// The predicate is `present AND non-blank`, deliberately the same filter
/// `exec/search.rs` applies to its env read (`.filter(|v| !v.trim().is_empty())`) —
/// a caption claiming precedence for a blank `SPECSTREAM_API_KEY` would be a lie in
/// the opposite direction, and a half-configured shell profile produces exactly that
/// value.
///
/// Gated on the id: `SPECSTREAM_API_KEY` is SpecStream's variable and must not light
/// up another provider's row.
fn env_override_for(provider_id: &str) -> bool {
    provider_id == SPECSTREAM_PROVIDER_ID
        && std::env::var(SPECSTREAM_API_KEY_ENV)
            .ok()
            .is_some_and(|v| !v.trim().is_empty())
}

/// The read's body, factored out because `tauri::State` cannot be constructed in a
/// unit test (the `save_settings_and_push` / `write_artifact_core` precedent) — so
/// every assertion below runs the real body against a real `Db`.
///
/// One `SELECT` of the ids that HAVE a key, then the desktop-owned set is appended for
/// any id that has none, so the answer covers both directions of absence. No key is
/// ever read here — not because the caller would ignore it, but because the return
/// type has nowhere to put one.
pub(crate) fn search_provider_keys_core(
    db: &Db,
) -> Result<Vec<SearchProviderKeyDto>, SettingsError> {
    let stored = db.search_provider_key_status().map_err(|e| {
        SettingsError::Other(format!(
            "could not read which Search providers have a stored key: {e}"
        ))
    })?;

    let mut rows: Vec<SearchProviderKeyDto> = stored
        .iter()
        .map(|id| SearchProviderKeyDto::new(id, true))
        .collect();
    // Complete the set from the desktop-owned list. `Db::search_provider_key_status`
    // is `ORDER BY provider_id`, so the rows above are already stable; an appended
    // unconfigured provider lands after them, and the consumer selects by `providerId`
    // rather than by position.
    for id in DESKTOP_OWNED_SEARCH_PROVIDERS {
        if !stored.iter().any(|stored_id| stored_id == id) {
            rows.push(SearchProviderKeyDto::new(id, false));
        }
    }
    Ok(rows)
}

/// The write's body — the whole rule is "hand it to storage".
///
/// No validation of `provider_id` (a provider id this layer has never heard of is a
/// row like any other, and refusing one would mean this layer owning a provider
/// vocabulary storage deliberately does not have), and no trim: an empty or
/// whitespace-only key DELETES the row, and that normalisation is Task 1's contract at
/// the single place that writes the table. Two copies of a trim is how the Settings row
/// and the stored row start disagree about what was saved.
pub(crate) fn set_search_provider_key_core(
    db: &Db,
    provider_id: &str,
    api_key: &str,
) -> Result<(), SettingsError> {
    db.set_search_provider_api_key(provider_id, api_key)
        .map_err(|e| SettingsError::SaveFailed(e.to_string()))
}

/// Which desktop-owned Search providers have a stored key — the Settings row's state.
///
/// `Ok` carries one row per desktop-owned provider, and NEVER a secret (see
/// [`SearchProviderKeyDto`]). A `Db` failure is a `SettingsError` on the ADR 0063
/// envelope; "no key stored" is never an error.
///
/// The `Db` call runs on a worker thread — `tauri::async_runtime::spawn_blocking`, the
/// house dialect `commands/spaces.rs::space_for_path` states (NOT
/// `tokio::task::spawn_blocking`: both compile, one file speaking two dialects does
/// not). `rusqlite` is a blocking driver over one shared connection. The `JoinError`
/// arm is UNTESTABLE for the reason that file gives: the closure is pure against an
/// `Arc<Db>` and owned arguments, so it panics only on a genuine mutex poison — it is
/// stated, not implied, and mapped rather than left silent.
#[tauri::command]
pub async fn get_search_provider_keys(
    state: State<'_, Arc<Db>>,
) -> Result<Vec<SearchProviderKeyDto>, SettingsError> {
    let db = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || search_provider_keys_core(&db))
        .await
        .map_err(|join| SettingsError::Other(join.to_string()))?
}

/// Store, replace, or CLEAR a desktop-owned Search provider's key.
///
/// An EMPTY `api_key` clears it — that is `Db::set_search_provider_api_key`'s contract
/// (it trims, and an empty trimmed result takes the `DELETE` branch), so there is no
/// second "clear" verb and no way to store an empty secret.
///
/// The response carries nothing: the caller re-reads [`get_search_provider_keys`] to
/// refresh the badge, which is the shape that keeps the secret out of the write's
/// answer too.
#[tauri::command]
pub async fn set_search_provider_key(
    state: State<'_, Arc<Db>>,
    provider_id: String,
    api_key: String,
) -> Result<(), SettingsError> {
    let db = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        set_search_provider_key_core(&db, &provider_id, &api_key)
    })
    .await
    .map_err(|join| SettingsError::Other(join.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::{search_provider_keys_core, set_search_provider_key_core, SPECSTREAM_PROVIDER_ID};
    use crate::storage::Db;

    /// `SPECSTREAM_API_KEY` restore guard — a copy of the private `RestoreEnv` in
    /// `commands/settings.rs` and `storage/db/tests/search_providers.rs` (both are
    /// private to their own module, and the restore must happen even when an
    /// assertion panics). Caller must hold `crate::test_support::env_lock()`.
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

    /// Unset `key` for the rest of the test. Caller must hold `env_lock()`.
    fn remove_env(key: &'static str) -> RestoreEnv {
        let prev = std::env::var_os(key);
        // SAFETY: `ENV_LOCK` is held by the caller.
        unsafe { std::env::remove_var(key) };
        RestoreEnv(key, prev)
    }

    /// Set `key` for the rest of the test. Caller must hold `env_lock()`.
    fn set_env(key: &'static str, value: &str) -> RestoreEnv {
        let prev = std::env::var_os(key);
        // SAFETY: `ENV_LOCK` is held by the caller.
        unsafe { std::env::set_var(key, value) };
        RestoreEnv(key, prev)
    }

    /// A fresh `Db` in its own scratch dir. THE RETURNED `ScratchDir` IS THE FIRST
    /// FIELD ON PURPOSE — its `Drop` removes the directory, so a fixture returning
    /// only the `Db` would leak the dir and trip `scripts/check-temp-dir-census.sh`
    /// (the `db/tests/search_providers.rs::fresh_db` reasoning, same instrument).
    fn fresh_db(tag: &str) -> (crate::test_support::ScratchDir, Db) {
        let dir =
            crate::test_support::ScratchDir::in_env_temp(&format!("cmd-search-key-{tag}-"), "db");
        let db = Db::open(&dir.join("db.sqlite")).expect("a temp db opens");
        (dir, db)
    }

    /// EVERY test below takes `env_lock()` and clears `SPECSTREAM_API_KEY` first,
    /// including the ones that assert nothing about the environment. ADR 0121 names
    /// the class this closes: `clear_web_env` in the crate is `#[cfg(test)]` and
    /// unreachable here, the desktop has no equivalent list, so a developer whose
    /// shell exports a real `SPECSTREAM_API_KEY` would otherwise see
    /// `has_env_override: true` leak into tests that assumed a clean environment —
    /// green on CI, wrong on a developer's machine.

    #[test]
    fn an_unconfigured_provider_reports_not_configured() {
        let _lock = crate::test_support::env_lock();
        let _env = remove_env("SPECSTREAM_API_KEY");
        let (_dir, db) = fresh_db("unset");

        let rows = search_provider_keys_core(&db).expect("the read of an empty store is Ok");

        assert_eq!(
            rows.len(),
            1,
            "the desktop-owned provider is ANSWERED FOR even with no row — a Settings \
             row that renders nothing for an unconfigured provider is indistinguishable \
             from a failed read; got {rows:?}"
        );
        assert_eq!(rows[0].provider_id, SPECSTREAM_PROVIDER_ID);
        assert!(
            !rows[0].configured,
            "no row in the table is `configured: false`, not an error and not an absence"
        );
        assert!(
            !rows[0].has_env_override,
            "with the environment cleared there is no override"
        );
    }

    #[test]
    fn a_stored_key_reports_configured_and_the_wire_never_carries_it() {
        let _lock = crate::test_support::env_lock();
        let _env = remove_env("SPECSTREAM_API_KEY");
        let (_dir, db) = fresh_db("stored");

        set_search_provider_key_core(&db, SPECSTREAM_PROVIDER_ID, "ssk_the_stored_secret")
            .expect("the write is Ok");
        let rows = search_provider_keys_core(&db).expect("the read is Ok");

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].provider_id, SPECSTREAM_PROVIDER_ID);
        assert!(
            rows[0].configured,
            "a stored row is `configured: true` — this is the state the badge shows"
        );
        assert!(!rows[0].has_env_override);

        // THE LEAK PROOF, in both directions. (a) ABSENCE: the secret appears
        // nowhere in the serialised response — a test that only asserted the three
        // fields would still pass with an extra `apiKey` field added later, and the
        // whole point of this DTO is that it cannot carry one. (b) SHAPE: exactly
        // three keys, so there is no field for a secret to travel in even if a
        // future author populated one.
        let wire = serde_json::to_value(&rows).expect("the DTO serialises");
        let text = wire.to_string();
        assert!(
            !text.contains("ssk_the_stored_secret"),
            "NO IPC response may contain a stored API key; the read serialised to {text}"
        );
        // The empty-string spelling too: a DTO whose secret were `Some("")` would
        // pass the substring check above while still being a key field.
        let mut keys: Vec<&str> = wire[0]
            .as_object()
            .expect("a DTO is an object")
            .keys()
            .map(String::as_str)
            .collect();
        // SORTED, because `serde_json`'s map is a `BTreeMap` here and the ORDER of a
        // JSON object's keys is not the contract — the SET is. What is pinned is that
        // there are exactly three and that they are the three camelCase names, i.e.
        // there is no field a secret could travel in.
        keys.sort_unstable();
        assert_eq!(
            keys,
            vec!["configured", "hasEnvOverride", "providerId"],
            "the wire shape is pinned, camelCase, and holds NO key field of any name"
        );
    }

    #[test]
    fn an_empty_write_clears_and_reports_not_configured() {
        let _lock = crate::test_support::env_lock();
        let _env = remove_env("SPECSTREAM_API_KEY");
        let (_dir, db) = fresh_db("clear");

        set_search_provider_key_core(&db, SPECSTREAM_PROVIDER_ID, "ssk_first").expect("seed write");
        assert!(search_provider_keys_core(&db).expect("read")[0].configured);

        // The EMPTY string is the clear — Task 1's storage trims and takes the
        // `DELETE` branch, and this layer adds no second rule.
        set_search_provider_key_core(&db, SPECSTREAM_PROVIDER_ID, "")
            .expect("an empty write is Ok");
        let rows = search_provider_keys_core(&db).expect("the read is Ok");
        assert_eq!(rows.len(), 1, "the provider is still answered for");
        assert!(
            !rows[0].configured,
            "`\"\"` clears: the row reads `configured: false` again"
        );

        // And the whitespace spelling takes the same branch — a `   ` stored as a
        // key would show `configured: true` for a credential that is nothing.
        set_search_provider_key_core(&db, SPECSTREAM_PROVIDER_ID, "ssk_second")
            .expect("reseed write");
        set_search_provider_key_core(&db, SPECSTREAM_PROVIDER_ID, "   ")
            .expect("a whitespace-only write is Ok");
        assert!(
            !search_provider_keys_core(&db).expect("the read is Ok")[0].configured,
            "whitespace-only trims to empty and clears too"
        );
    }

    #[test]
    fn clearing_a_provider_that_was_never_configured_is_a_silent_ok() {
        let _lock = crate::test_support::env_lock();
        let _env = remove_env("SPECSTREAM_API_KEY");
        let (_dir, db) = fresh_db("clear-absent");

        set_search_provider_key_core(&db, SPECSTREAM_PROVIDER_ID, "")
            .expect("clearing nothing is Ok, not an error");
        assert!(
            !search_provider_keys_core(&db).expect("the read is Ok")[0].configured,
            "and it fabricated no row"
        );
    }

    #[test]
    fn stored_state_survives_a_reopen() {
        let _lock = crate::test_support::env_lock();
        let _env = remove_env("SPECSTREAM_API_KEY");
        let (dir, db) = fresh_db("reopen");

        set_search_provider_key_core(&db, SPECSTREAM_PROVIDER_ID, "ssk_persisted")
            .expect("the write is Ok");
        drop(db);

        // The "row reflects stored state after a reload" acceptance criterion, at
        // the layer that answers the Settings row: a SECOND `Db` over the same file
        // — what the next app launch is — reads the state back. This is what the
        // six crate-side providers still cannot do; their rows are seeded from a
        // document this value is not in.
        let reopened = Db::open(&dir.join("db.sqlite")).expect("the same file reopens");
        let rows = search_provider_keys_core(&reopened).expect("the read is Ok");
        assert!(
            rows[0].configured,
            "the badge says `configured` after a reopen, from the database and not \
             from component state"
        );
    }

    #[test]
    fn an_environment_key_reports_the_override_without_touching_configured() {
        let _lock = crate::test_support::env_lock();
        let _env = set_env("SPECSTREAM_API_KEY", "ssk_from_the_environment");
        let (_dir, db) = fresh_db("env-override");

        // `hasEnvOverride` with NOTHING stored: the environment is not a stored key,
        // and the row must be able to say "the verb will work, but nothing is saved
        // here" — otherwise saving a key into the database looks like it changed the
        // configuration that was already working.
        let rows = search_provider_keys_core(&db).expect("the read is Ok");
        assert!(
            rows[0].has_env_override,
            "SPECSTREAM_API_KEY present is reported, so the row can say the stored \
             value is being ignored"
        );
        assert!(
            !rows[0].configured,
            "and the two bits stay independent — an environment key is not a stored row"
        );

        // Writing while the env var is set is still a plain write: this layer
        // resolves NOTHING (the precedence has exactly one home, in `exec/search.rs`).
        set_search_provider_key_core(&db, SPECSTREAM_PROVIDER_ID, "ssk_written_under_env")
            .expect("the write is Ok");
        let rows = search_provider_keys_core(&db).expect("the read is Ok");
        assert!(rows[0].configured, "the row landed");
        assert!(
            rows[0].has_env_override,
            "and the override is still reported — storing a key does not retire the \
             precedence, so the caption must not vanish on save"
        );
    }

    #[test]
    fn a_blank_environment_value_is_not_an_override() {
        let _lock = crate::test_support::env_lock();
        let _env = set_env("SPECSTREAM_API_KEY", "   ");
        let (_dir, db) = fresh_db("env-blank");

        // THE PREDICATE AGREEMENT. `exec/search.rs` filters its env read on
        // `!v.trim().is_empty()`, so a blank var does NOT win there. A caption
        // claiming precedence for `SPECSTREAM_API_KEY="   "` would be a lie with the
        // opposite sign, and a half-configured shell profile produces exactly this.
        let rows = search_provider_keys_core(&db).expect("the read is Ok");
        assert!(
            !rows[0].has_env_override,
            "a blank env var is no key at the resolution site, so it is no override here"
        );
    }

    #[test]
    fn the_override_bit_is_per_provider() {
        let _lock = crate::test_support::env_lock();
        let _env = set_env("SPECSTREAM_API_KEY", "ssk_from_the_environment");
        let (_dir, db) = fresh_db("per-provider");

        // A second desktop-owned provider is a ROW and not a table (Task 1's whole
        // point), and `search_provider_key_status` answers every id in the table.
        // `SPECSTREAM_API_KEY` is SpecStream's variable, so it must not light up
        // another provider's row — the env read is gated on the id, not global.
        set_search_provider_key_core(&db, "some_future_provider", "fk_other")
            .expect("a row for another provider id is writable");
        let rows = search_provider_keys_core(&db).expect("the read is Ok");

        assert_eq!(
            rows.len(),
            2,
            "both the stray row and the desktop-owned provider are answered for: {rows:?}"
        );
        let other = rows
            .iter()
            .find(|r| r.provider_id == "some_future_provider")
            .expect("the stored row is listed");
        assert!(other.configured);
        assert!(
            !other.has_env_override,
            "SPECSTREAM_API_KEY is not THAT provider's variable"
        );
        let specstream = rows
            .iter()
            .find(|r| r.provider_id == SPECSTREAM_PROVIDER_ID)
            .expect("the unstored desktop-owned provider is still listed");
        assert!(!specstream.configured);
        assert!(specstream.has_env_override);
    }

    #[test]
    fn the_provider_id_spells_what_the_verb_reads() {
        // The id is ONE const now — `crate::agent::host_tools::SPECSTREAM_PROVIDER_ID`,
        // which the verb looks the credential up under and this layer writes and reports
        // under — so a rename on either side is unrepresentable rather than a drift to
        // detect. What this test still earns is the VALUE: the string is the primary key
        // of a persisted row AND the `providerId` on the IPC wire AND the `details.provider`
        // badge a Session's transcript rows already carry, so changing it silently
        // orphans every stored key. Renaming the const's value reddens HERE.
        assert_eq!(SPECSTREAM_PROVIDER_ID, "specstream");
    }
}
