//! The eager, destination-absence-gated copy of the two credential files a
//! `v0.1.0` install left behind in `<data_dir>/fulcrum/`.
//!
//! # Why this exists
//!
//! The pinned engine moved both credential paths from `<data_dir>/fulcrum/` to
//! `<data_dir>/archimedes/` and NOTHING migrates them, so a `v0.1.0` user's OAuth /
//! CLI-SSO / OIDC sign-ins and their MCP authorisations are on disk, valid, and
//! read by nothing. Two paths, and BOTH moved:
//!
//! - `archimedes-codes-harness-core`'s `provider_auth::store::auth_file_path()`
//!   (`store.rs:152-157`) — `dirs::data_dir()/archimedes/provider-auth.json`.
//! - `archimedes-codes-harness-mcp`'s `oauth::auth_file_path()` (`oauth.rs:111-116`) —
//!   the same directory, `mcp-auth.json`.
//!
//! Both are handled here because both moved. Migrating only `provider-auth.json`
//! would leave the MCP "Authenticate" button broken for exactly the same cohort —
//! a second bug, out of the same one-word change, discovered later.
//!
//! # Why it is a COPY of bytes and not a conversion
//!
//! The format did not change. `diff` of each engine file across the move is ONE
//! line — the `.join()` argument, `fulcrum` → `archimedes` — so a copy of the bytes
//! IS a valid document at the new path, and there is no conversion to spread. That
//! is also why the migration is EAGER rather than lazy ("read the old path on a
//! miss and adopt it"): with no conversion there is no per-read cost to pay, no
//! lazy path to thread through every resolve, and no window in which one component
//! reads the new path while another reads the old one. A file-level copy at startup
//! settles it once.
//!
//! # Why the gate is destination ABSENCE
//!
//! The tempting gate is "prefer whichever copy is newer, by token expiry". That is
//! rejected because it makes the two copies disagree about who owns the credential,
//! and the disagreement is not observable — a `prefer_newer`-by-expiry choice and a
//! "the new side wins" rule reach DIFFERENT decisions on a real machine (a provider
//! token expiring later than an MCP server's, say) and neither rule is wrong, which
//! is exactly what makes it a bug. Gating on `Path::exists()` means the destination
//! is only ever written when it holds no document, so the "which copy wins" branch
//! NEVER FIRES: there is no third state to reason about, and the rule needs no
//! clock, no expiry comparison and no tie-break.
//!
//! # Why COPY and not MOVE or SYMLINK
//!
//! Three reasons, and the last is the one that would bite silently:
//!
//! 1. A move cannot cross a filesystem — `EXDEV` between volumes — and a copy never
//!    can.
//! 2. There is no downgrade path. An install that rolls back to `v0.1.0` has to
//!    find the credentials where `v0.1.0` looked for them; a move deleted them.
//! 3. A symlink is worse than it looks, because the engine's writers publish by
//!    `rename(2)` (`store::save`'s staging publish, and the same in
//!    `oauth::save_credentials`), and **`rename(2)` replaces the LINK rather than
//!    its target**. So the first token refresh would silently turn a symlink into a
//!    regular file, the `v0.1.0` document would stop being reachable through it, and
//!    nothing would report that. A copy has no such failure.
//!
//! # Why the old file is KEPT
//!
//! There is no `.bak` convention in this repo's data dir to fall back on, and the
//! alternative — deleting the only VERIFIED copy in the same breath as making the
//! unverified one — trades a recoverable state for an unrecoverable one. The copy is
//! verified below; the original is not part of this module's contract at all, so
//! leaving it means the worst outcome here is a duplicate file.
//!
//! # What `store::load` CANNOT verify, and why the check compares KEY SETS
//!
//! `store::load` / `oauth::load_credentials` are TOTAL: absent, corrupt and
//! valid-but-empty all answer `default()` / an empty map, and neither returns an
//! `Err`. So re-reading the destination can never prove the bytes arrived — it
//! answers identically for a file that is missing, mangled and empty. The only
//! non-vacuous check available is to compare the KEY SETS: if the destination's
//! provider ids (or server names) are the same set as the source's, then whatever
//! the document holds, it holds the same entries, which is the claim the migration
//! makes. `version` is deliberately NOT compared — the engine has no
//! `CURRENT_VERSION` const, only a private `default_version() -> u32`.
//!
//! # Why nothing is deleted, moved, or created besides these two files
//!
//! `<data_dir>/fulcrum/` also holds `fulcrum.db`, `mail.db`, `mail-blobs/`,
//! `email-auth.json`, `crash-*.log` and `diagnostics.log` — real user data with no
//! bearing on this migration. There is deliberately NO cleanup step, no
//! directory-level operation of any kind, and no rename of anything anywhere in
//! this file: the absence of a tidy-up is a decision rather than an oversight, and
//! this paragraph is the place that says so.

use std::path::Path;

use crate::agent::{debuglog, diagnostics};

/// What one migration run did.
///
/// `Debug` + `PartialEq` so a test can assert on the RETURNED variant and not only
/// on the filesystem: the variant is the module's whole contract, and "a copy
/// happened" is not the same claim as "the destination exists now".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MigrationOutcome {
    /// Nothing to do: the destination already exists. The whole safety property —
    /// this is what the second and every later launch returns, and also what a user
    /// who signed in again before upgrading returns.
    AlreadyPresent,
    /// Neither source exists — a fresh install. The common case, and the reason this
    /// migration is a no-op on every machine that never ran `v0.1.0`.
    NothingToMigrate,
    /// One or both files were copied and verified. Carries the verified provider /
    /// server key counts so the log line names a NUMBER rather than a bool: "2
    /// credentials migrated" is actionable in a support paste, "migrated" is not.
    Migrated {
        provider_credentials: usize,
        mcp_servers: usize,
    },
}

/// Copy the stranded `v0.1.0`-era credential files into the directory the pinned
/// engine reads. Never deletes, never moves, never fails the caller's startup.
///
/// `legacy_dir` is `<data_dir>/fulcrum`; `current_dir` is `<data_dir>/archimedes`.
/// BOTH are parameters and neither is resolved here: the engine's
/// `store::auth_file_path()` falls back to `PathBuf::from(".")` when
/// `dirs::data_dir()` is `None`, so a self-resolving version could silently write
/// `./archimedes/` — path INJECTION, never relocation. The caller owns both paths,
/// so this function can only ever touch what it was handed.
pub fn migrate_stranded_credentials(legacy_dir: &Path, current_dir: &Path) -> MigrationOutcome {
    let legacy_provider = legacy_dir.join("provider-auth.json");
    let current_provider = current_dir.join("provider-auth.json");
    let legacy_mcp = legacy_dir.join("mcp-auth.json");
    let current_mcp = current_dir.join("mcp-auth.json");

    // PER-FILE, not all-or-nothing: a user could have signed into a provider and
    // never into an MCP server, and a stranded provider file must not be held
    // hostage by an MCP destination that already exists, or the reverse.
    // `Path::exists()` is the gate, and the loaders cannot answer this question —
    // both are total, so neither can tell "a document is here" from "nothing is
    // here".
    let provider_present = current_provider.exists();
    let mcp_present = current_mcp.exists();
    if provider_present && mcp_present {
        return MigrationOutcome::AlreadyPresent;
    }
    // The common case on every launch after the first. `debuglog` ONLY — this must
    // not reach the always-on diagnostics channel, because a migration that runs on
    // every start would put a line in a supporter's log on every start too.
    if provider_present || mcp_present {
        debuglog::log(
            "credential migration: skipped, at least one of provider-auth.json / \
             mcp-auth.json is already in the new location — the stranded copies under fulcrum/ \
             are left untouched",
        );
    }

    // NOTHING to migrate on a fresh install: neither old file exists, so there is
    // nothing for the blocks below to copy and no directory is created. This is the
    // CI condition.
    if !legacy_provider.exists() && !legacy_mcp.exists() {
        return MigrationOutcome::NothingToMigrate;
    }

    let mut provider_credentials = 0usize;
    let mut mcp_servers = 0usize;

    if !provider_present && legacy_provider.exists() {
        // The engine's OWN loader, so the desktop does not own a second parser for
        // the engine's document. MODULE-QUALIFIED because `save` is not in this
        // directory's named re-export block (`provider_auth/mod.rs`'s `store::{…}`
        // list stops at `store_credential`), so a bare
        // `crate::agent::provider_auth::save` does not resolve.
        let loaded = archimedes_codes_harness_core::provider_auth::store::load(&legacy_provider);
        if loaded.providers.is_empty() {
            // SKIP WITHOUT WRITING. Both loaders are total — absent, corrupt and
            // valid-but-empty all answer empty — so publishing an empty load would
            // create a real destination document holding nothing and thereby ARM THE
            // GATE, permanently blocking a retry that could have succeeded: the user
            // signs in again on this build, and the migration never runs again
            // because a document now sits at the destination. "Unparseable" is not
            // detectable (`load` returns no `Err`), so EMPTINESS is the test, and it
            // is the right one: an empty store carries no credentials worth moving.
            diagnostics::record(
                "credential migration: provider-auth.json was not copied (the stranded file \
                 loaded to zero credentials — it is unparseable or empty), the old file is \
                 untouched and the migration can run again",
            );
        } else {
            // Published through the engine's own writer. The destination directory is
            // deliberately NOT `create_dir_all`ed first: `save`'s
            // `create_credentials_dir` applies `0700` only when it created the dir
            // itself, so pre-creating it would leave whatever the umask gave.
            let saved = archimedes_codes_harness_core::provider_auth::store::save(
                &current_provider,
                &loaded,
            );
            match saved {
                // The key sets, re-read from disk — see the module header for why this
                // is the only non-vacuous check available.
                Ok(()) => match verify_provider_copy(&legacy_provider, &current_provider) {
                    Some(keys) => provider_credentials = keys,
                    None => diagnostics::record(
                        "credential migration: provider-auth.json could not be verified after \
                         copying (the re-read provider ids differ from the source's — treat the \
                         new copy as suspect), the old file is untouched",
                    ),
                },
                // The writer failed, so this file is reported as NOT migrated and the
                // OTHER file still proceeds — a failed provider copy must not cost a
                // user their MCP authorisations.
                Err(e) => diagnostics::record(&format!(
                    "credential migration: provider-auth.json was not copied ({}), the old file \
                     is untouched and the migration can run again",
                    e
                )),
            }
        }
    }

    if !mcp_present && legacy_mcp.exists() {
        // The `mcp` crate is named DIRECTLY, as `commands/settings.rs` already does
        // (`archimedes_codes_harness_mcp::types::classify_server`). NOT
        // `crate::agent::mcp::oauth::…`: `agent/mod.rs`'s
        // `pub use archimedes_codes_harness_mcp;` re-exports the CRATE UNDER ITS OWN
        // NAME, so `agent::mcp` is not a module path in this tree.
        let loaded = archimedes_codes_harness_mcp::oauth::load_credentials(&legacy_mcp);
        if loaded.is_empty() {
            diagnostics::record(
                "credential migration: mcp-auth.json was not copied (the stranded file loaded to \
                 zero server authorisations — it is unparseable or empty), the old file is \
                 untouched and the migration can run again",
            );
        } else {
            let saved =
                archimedes_codes_harness_mcp::oauth::save_credentials(&current_mcp, &loaded);
            match saved {
                Ok(()) => match verify_mcp_copy(&legacy_mcp, &current_mcp) {
                    Some(keys) => mcp_servers = keys,
                    None => diagnostics::record(
                        "credential migration: mcp-auth.json could not be verified after copying \
                         (the re-read server names differ from the source's — treat the new copy \
                         as suspect), the old file is untouched",
                    ),
                },
                Err(e) => diagnostics::record(&format!(
                    "credential migration: mcp-auth.json was not copied ({}), the old file is \
                     untouched and the migration can run again",
                    e
                )),
            }
        }
    }

    // `Migrated` is CONSTRUCTED here, in non-test code, and that is deliberate:
    // `dead_code`'s variant analysis ignores derived `Clone`/`Debug` impls, so an
    // enum whose variants are built only by `#[cfg(test)]` code reddens a NON-test
    // build with "variants `AlreadyPresent` and `Migrated` are never constructed",
    // and CI runs `cargo clippy --all-targets -- -D warnings` at zero warnings. The
    // counts are what the log line in the startup entry names.
    MigrationOutcome::Migrated {
        provider_credentials,
        mcp_servers,
    }
}

/// The startup entry: runs the migration and logs the outcome. Never fails.
/// Called from `.setup()` — see the call site's comment for why the position is
/// load-bearing (after the two data dirs exist, before anything resolves a bearer,
/// so the first resolve already sees the migrated store).
///
/// `pub`, NOT `pub(crate)`, for the reason `provider_auth/mod.rs` records for the
/// `desktop_runner` re-export: this module is PRIVATE and the crate root is not a
/// descendant of `provider_auth`, so `mod.rs` re-exports it by name and an
/// integration target must be able to reach it.
///
/// `app_data_dir` is the LEGACY directory — the caller's `<data_dir>/fulcrum` — so
/// the caller adds no new `dirs::data_dir()` call (`lib.rs:332-333`'s ruling, and
/// the "this line adds no second `dirs::data_dir()` call" note beside `:473`). The
/// CURRENT directory is derived the same way `.setup()` derives it, because the
/// desktop has to read the path the engine's own `auth_file_path()` resolves.
pub fn migrate_stranded_credentials_at_startup(app_data_dir: &Path) {
    let Some(data_dir) = dirs::data_dir() else {
        // Belt-and-braces, not a mode: the `.setup()` `?` above this call has
        // already hard-failed on an undeterminable data dir, so this arm is
        // unreachable in practice. It logs rather than panicking because nothing in
        // here may fail a launch.
        diagnostics::record(
            "credential migration: skipped (the platform data dir could not be resolved), the \
             old credentials are untouched",
        );
        return;
    };
    let current_dir = data_dir.join("archimedes");

    match migrate_stranded_credentials(app_data_dir, &current_dir) {
        // The common case on every launch after the first, so `debuglog` only.
        MigrationOutcome::AlreadyPresent => {
            debuglog::log("credential migration: skipped (the new credential files already exist)");
        }
        MigrationOutcome::NothingToMigrate => {
            debuglog::log(
                "credential migration: nothing to do (no stranded credential files were found)",
            );
        }
        MigrationOutcome::Migrated {
            provider_credentials,
            mcp_servers,
        } => {
            diagnostics::record(&format!(
                "credential migration: copied {} provider credential(s) and {} MCP \
                 server authorisation(s) into {}",
                provider_credentials,
                mcp_servers,
                current_dir.display()
            ));
            debuglog::log(&format!(
                "credential migration: migrated {} provider credential(s) and {} MCP \
                 authorisation(s) from {} to {} — the old files are still there",
                provider_credentials,
                mcp_servers,
                app_data_dir.display(),
                current_dir.display(),
            ));
        }
    }
}

/// The provider half of the verification: load BOTH sides through the engine's own
/// loader and compare their provider-id key sets.
///
/// Returns the verified key COUNT, or `None` when the two sets differ. Comparing KEY
/// SETS is the only non-vacuous check available, because both loaders answer absent /
/// corrupt / empty identically (see the module header). The provider keys are
/// `String` ids: there is no `ProviderId` type anywhere in the engine or in
/// `src-tauri`, so nothing more structured exists to compare, and `version` is
/// deliberately not part of it — the engine has no `CURRENT_VERSION` const, only a
/// private `default_version() -> u32`.
fn verify_provider_copy(legacy: &Path, current: &Path) -> Option<usize> {
    let source = archimedes_codes_harness_core::provider_auth::store::load(legacy);
    let written = archimedes_codes_harness_core::provider_auth::store::load(current);
    let same_keys = source.providers.keys().eq(written.providers.keys());
    same_keys.then_some(source.providers.len())
}

/// The MCP half: the same check over server names, and the same rationale as
/// [`verify_provider_copy`] — the two functions differ only in which loader reads
/// which map, which is the whole reason they are two functions and not one generic.
fn verify_mcp_copy(legacy: &Path, current: &Path) -> Option<usize> {
    let source = archimedes_codes_harness_mcp::oauth::load_credentials(legacy);
    let written = archimedes_codes_harness_mcp::oauth::load_credentials(current);
    let same_keys = source.keys().eq(written.keys());
    same_keys.then_some(source.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::ScratchDir;

    const PROVIDER_JSON: &str = "provider-auth.json";
    const MCP_JSON: &str = "mcp-auth.json";

    /// A `v0.1.0`-era `provider-auth.json`: the wire shape the engine's store writes
    /// today (`camelCase` via `rename_all`, a `type` tag, millis expiry), because the
    /// move changed the PATH and nothing else. Written by hand rather than through
    /// `store::save`, so a test of a copier never depends on the writer.
    fn stranded_provider_doc() -> String {
        r#"{"version":1,"providers":{"anthropic":{"type":"oauth","flow":"litellm_cli_pkce","accessToken":"tok-a","refreshToken":"rt-a","expiresAt":1729000000000,"baseUrl":"https://gw.example/v1"}}}"#
            .to_string()
    }

    /// A `v0.1.0`-era `mcp-auth.json`: a `server name → StoredAuth` map. Its fields
    /// are SNAKE_CASE — `StoredAuth` carries no `rename_all` — which is exactly the
    /// kind of asymmetry a hand-written fixture has to get right.
    fn stranded_mcp_doc() -> String {
        r#"{"github":{"client_id":"cid","token":"tok","auth_server_url":"https://auth.example"}}"#
            .to_string()
    }

    /// Write one file in a scratch dir. Creates nothing else.
    fn plant(dir: &Path, name: &str, contents: &str) {
        std::fs::write(dir.join(name), contents).expect("planting the stranded file");
    }

    /// The provider ids at a store path. For CONTENT questions only — a test
    /// asserting ABSENCE asserts on `Path::exists()`, never on this, because `load`
    /// answers "nothing there" with an empty map.
    fn provider_keys(path: &Path) -> Vec<String> {
        archimedes_codes_harness_core::provider_auth::store::load(path)
            .providers
            .keys()
            .cloned()
            .collect()
    }

    /// The server names at an MCP path. Same rule as [`provider_keys`].
    fn mcp_keys(path: &Path) -> Vec<String> {
        archimedes_codes_harness_mcp::oauth::load_credentials(path)
            .keys()
            .cloned()
            .collect()
    }

    /// PROPERTY: a fresh install migrates nothing. Both dirs empty →
    /// `NothingToMigrate`, and NEITHER destination is created — not even the
    /// directory. This is the CI condition (a clean machine), and therefore also the
    /// test that proves the migration is a no-op there: no file appears, so nothing
    /// can break for the overwhelming majority of users.
    #[test]
    fn a_fresh_install_migrates_nothing() {
        let legacy = ScratchDir::in_env_temp("provider-auth-migrate-", "fresh");
        // Deliberately NOT created, exactly as `<data_dir>/archimedes` is on a
        // machine that has never written a credential.
        let current = legacy.path().join("current");

        let outcome = migrate_stranded_credentials(legacy.path(), &current);

        assert_eq!(
            outcome,
            MigrationOutcome::NothingToMigrate,
            "no source file at all is NothingToMigrate, not AlreadyPresent"
        );
        assert!(
            !current.exists(),
            "nothing is created for a fresh install — not the dir, not the files"
        );
        assert!(!current.join(PROVIDER_JSON).exists());
        assert!(!current.join(MCP_JSON).exists());
    }

    /// PROPERTY: a stranded `provider-auth.json` is copied AND the old one survives.
    /// The destination holds the same provider key, and the legacy file is still on
    /// disk — the non-destructive half of "non-destructive", pinned separately
    /// because it is the half a future tidy-up would break.
    #[test]
    fn a_stranded_provider_file_is_copied_and_the_old_one_survives() {
        let legacy = ScratchDir::in_env_temp("provider-auth-migrate-", "copied");
        let current = legacy.path().join("current");
        plant(legacy.path(), PROVIDER_JSON, &stranded_provider_doc());

        let outcome = migrate_stranded_credentials(legacy.path(), &current);

        assert_eq!(
            outcome,
            MigrationOutcome::Migrated {
                provider_credentials: 1,
                mcp_servers: 0
            },
            "one provider credential and no MCP servers were migrated"
        );
        let destination = current.join(PROVIDER_JSON);
        assert!(destination.exists(), "the destination file was created");
        assert_eq!(
            provider_keys(&destination),
            vec!["anthropic".to_string()],
            "the copy carries the same provider id"
        );
        assert!(
            legacy.path().join(PROVIDER_JSON).exists(),
            "the stranded original is still there — nothing is ever deleted"
        );
    }

    /// PROPERTY: an existing destination is NEVER overwritten. Both files are planted
    /// on BOTH sides with different content, so the assertion can tell the two apart.
    /// THIS IS THE GATE, so it is the test that matters most: it is the only thing
    /// standing between a user who signed in again on the new build and the loss of
    /// those new credentials.
    #[test]
    fn an_existing_destination_is_never_overwritten() {
        let legacy = ScratchDir::in_env_temp("provider-auth-migrate-", "gate");
        let current = legacy.path().join("current");
        std::fs::create_dir_all(&current).expect("the destination dir");
        // Stranded, `v0.1.0`-era content on the old side.
        plant(legacy.path(), PROVIDER_JSON, &stranded_provider_doc());
        plant(legacy.path(), MCP_JSON, &stranded_mcp_doc());
        // Documents already at the new location, from a sign-in on THIS build.
        // Distinct provider id and distinct server name, so a merge or an overwrite
        // cannot pass for a no-op.
        std::fs::write(
            current.join(PROVIDER_JSON),
            r#"{"version":1,"providers":{"anthropic":{"type":"oauth","flow":"pasted_token","accessToken":"NEW-USER-TOKEN","baseUrl":"https://gw.example/v1"}}}"#,
        )
        .expect("the new provider document");
        std::fs::write(
            current.join(MCP_JSON),
            r#"{"gitlab":{"client_id":"cid-new","token":"NEW-MCP-TOKEN","auth_server_url":"https://auth2.example"}}"#,
        )
        .expect("the new mcp document");

        let outcome = migrate_stranded_credentials(legacy.path(), &current);

        assert_eq!(
            outcome,
            MigrationOutcome::AlreadyPresent,
            "both destinations present is AlreadyPresent, and nothing was written"
        );
        // KEY SET unchanged, and — the part a merge would fail — CONTENT unchanged.
        assert_eq!(
            provider_keys(&current.join(PROVIDER_JSON)),
            vec!["anthropic".to_string()],
            "the new provider document's keys are untouched"
        );
        let new_provider = std::fs::read_to_string(current.join(PROVIDER_JSON)).expect("read");
        assert!(
            new_provider.contains("NEW-USER-TOKEN") && !new_provider.contains("tok-a"),
            "the destination's content is unchanged, not merely its key set"
        );
        assert_eq!(
            mcp_keys(&current.join(MCP_JSON)),
            vec!["gitlab".to_string()],
            "the new MCP document's keys are untouched"
        );
        let new_mcp = std::fs::read_to_string(current.join(MCP_JSON)).expect("read");
        assert!(
            new_mcp.contains("NEW-MCP-TOKEN") && !new_mcp.contains("github"),
            "the stranded MCP document was neither merged in nor overwritten"
        );
    }

    /// PROPERTY: the two files migrate INDEPENDENTLY. Only the MCP source is present,
    /// so only the MCP destination is created. Proves the files do not gate each
    /// other — a user who authorised an MCP server but never signed into a provider
    /// still gets that authorisation, which is the case a "both or neither"
    /// implementation would silently drop.
    #[test]
    fn the_mcp_file_migrates_independently_of_the_provider_file() {
        let legacy = ScratchDir::in_env_temp("provider-auth-migrate-", "independent");
        let current = legacy.path().join("current");
        plant(legacy.path(), MCP_JSON, &stranded_mcp_doc());

        let outcome = migrate_stranded_credentials(legacy.path(), &current);

        assert_eq!(
            outcome,
            MigrationOutcome::Migrated {
                provider_credentials: 0,
                mcp_servers: 1
            },
            "the MCP side migrated on its own, with no provider credential"
        );
        assert_eq!(
            mcp_keys(&current.join(MCP_JSON)),
            vec!["github".to_string()],
            "the MCP destination exists with the stranded server"
        );
        assert!(
            !current.join(PROVIDER_JSON).exists(),
            "the provider destination was NOT created as a side effect"
        );
        assert!(
            legacy.path().join(MCP_JSON).exists(),
            "the stranded original survives"
        );
    }

    /// PROPERTY: the mode contract survives the copy — `0600` on the FILE and `0700`
    /// on the directory the ENGINE created. That pairing is what a naive `fs::copy`
    /// (or an `fs::write` at the umask mode) would have broken, and the reason the
    /// migration publishes through the engine's own writers rather than moving bytes
    /// itself.
    ///
    /// ⚠ The destination must be a sub-path that NOTHING in this test creates.
    /// `ScratchDir::in_dir` CREATES its directory (`test_support.rs:160`), and
    /// `create_credentials_dir` applies `0700` ONLY when it created the dir itself
    /// (`store.rs:387-394`) — a pre-existing dir keeps whatever the umask gave
    /// (measured 755 under umask 0022). So a test that puts the destination inside a
    /// `ScratchDir` cannot assert `0700`, and the cited precedent asserts only the
    /// FILE mode. The shape that works: the `ScratchDir` is the LEGACY dir (for
    /// cleanup), and `current` is derived and never created — which also mirrors
    /// production, where `<data_dir>/archimedes` is created by `save` and not by the
    /// caller.
    #[cfg(unix)]
    #[test]
    fn the_migrated_file_is_0600_and_its_dir_0700_on_unix() {
        use std::os::unix::fs::PermissionsExt;

        let legacy = ScratchDir::in_env_temp("provider-auth-migrate-", "modes");
        // ⚠ Deliberately NOT created — see the doc comment above.
        let current = legacy.path().join("current");
        plant(legacy.path(), PROVIDER_JSON, &stranded_provider_doc());

        let outcome = migrate_stranded_credentials(legacy.path(), &current);

        assert_eq!(
            outcome,
            MigrationOutcome::Migrated {
                provider_credentials: 1,
                mcp_servers: 0
            },
            "the file migrated, so the modes below are the migrated file's"
        );
        let file_mode = std::fs::metadata(current.join(PROVIDER_JSON))
            .expect("the migrated file")
            .permissions()
            .mode();
        assert_eq!(
            file_mode & 0o777,
            0o600,
            "the credential file is 0600 at creation, not the umask mode"
        );
        let dir_mode = std::fs::metadata(&current)
            .expect("the engine-created credentials dir")
            .permissions()
            .mode();
        assert_eq!(
            dir_mode & 0o777,
            0o700,
            "the directory the engine created is 0700 — a pre-created one would have kept the \
             umask mode"
        );
    }

    /// PROPERTY: an empty or corrupt legacy store writes NO destination — Spec
    /// decision 13 made observable. Both loaders answer empty for unparseable bytes,
    /// so without this guard the migration would create an empty document, ARM THE
    /// GATE, and block every later retry that could have succeeded: the user signs in
    /// again, and the migration never runs again because a document now sits at the
    /// destination.
    ///
    /// The assertion is on the destination's ABSENCE. Deliberately NOT on how many
    /// entries the engine salvaged — `store::load`'s per-entry tolerance decides
    /// that, and it is the engine's contract rather than this module's.
    #[test]
    fn an_empty_or_corrupt_legacy_store_writes_no_destination() {
        let legacy = ScratchDir::in_env_temp("provider-auth-migrate-", "empty");
        let current = legacy.path().join("current");
        // Unparseable bytes: `load` answers an empty store, with no `Err` to inspect.
        plant(
            legacy.path(),
            PROVIDER_JSON,
            "{ this is not json at all, and it is a credential ",
        );
        // The other half of the same guard: a well-formed document holding no
        // credentials. Same outcome, same reason.
        plant(legacy.path(), MCP_JSON, r#"{"version":1,"providers":{}}"#);

        let outcome = migrate_stranded_credentials(legacy.path(), &current);

        assert_eq!(
            outcome,
            MigrationOutcome::Migrated {
                provider_credentials: 0,
                mcp_servers: 0
            },
            "the run reports the zero counts it verified rather than claiming a copy"
        );
        assert!(
            !current.join(PROVIDER_JSON).exists(),
            "no destination for a store that loaded empty: writing one would arm the gate and \
             block every later retry"
        );
        assert!(
            !current.join(MCP_JSON).exists(),
            "the same for the MCP side"
        );
        assert!(
            legacy.path().join(PROVIDER_JSON).exists(),
            "the corrupt original is untouched — the migration neither repairs nor deletes it"
        );
        assert!(legacy.path().join(MCP_JSON).exists());
    }
}
