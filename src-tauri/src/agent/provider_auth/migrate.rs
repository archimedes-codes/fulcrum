//! The eager, destination-absence-gated copy of the two credential files a
//! `v0.1.0` install left behind in `<data_dir>/fulcrum/`.
//!
//! # Why this exists
//!
//! The pinned engine moved both credential paths from `<data_dir>/fulcrum/` to
//! `<data_dir>/archimedes/`, and NOTHING ELSE migrates them — this module is that
//! migration — so a `v0.1.0` user's OAuth /
//! CLI-SSO / OIDC sign-ins and their MCP authorisations are on disk, valid, and
//! read by nothing until this copy runs. Two paths, and BOTH moved:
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
//! is only ever written when it holds no document at all, so the "which copy wins"
//! branch NEVER FIRES: there is no third state to reason about, and the rule needs no
//! clock, no expiry comparison and no tie-break.
//!
//! "No document at all" is the whole point of the gate's entry test rather than
//! `is_file()`: a destination that is a DIRECTORY, a symlink (live or DANGLING) is
//! PRESENCE — a symlink's target may be gone, but the LINK is still an entry the
//! module must not replace — so the run skips it, records a diagnostic naming it,
//! and writes nothing over it. The entry test is
//! `symlink_metadata()`, because `Path::exists()` FOLLOWS the link and answers
//! `false` for a dangling one, which would let the writer's `rename(2)` replace
//! the link with a regular file; `symlink_metadata()` is `Ok` for a link whatever
//! it points at, and `Err` for absence. Narrowing the gate to `is_file()` would
//! turn that skip into a copy attempt onto something the migration was never
//! allowed to publish over;
//! `a_destination_that_is_not_a_regular_file_is_recorded_and_never_written_over` is
//! what makes that narrowing red.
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
//! provider ids (or server names) are the same set as the source document loaded
//! to, then whatever that load holds, the destination holds the same entries.
//! `version` is deliberately NOT compared — the engine has no `CURRENT_VERSION`
//! const, only a private `default_version() -> u32`.
//!
//! One precision on that claim, because "verified" must not be read as "every
//! credential arrived": `store::load` SALVAGES a document whose whole-document parse
//! fails (`store.rs:196-240`) — it drops any entry that fails `ProviderCredential`
//! deserialization and logs the drop to `debuglog` ONLY — so a document with one
//! malformed provider entry loads to n−1, the copy publishes n−1, and the check
//! compares n−1 against n−1 and reports `Some(n−1)`. So "verified" here means "the
//! engine sees the same keys as the source document loaded to", NOT "every
//! credential arrived": a sign-in the loader dropped is gone from the copy too. The
//! consequence is bounded, but NOT by salvage on the far side of the copy: `save`
//! serializes the store it is handed, which is `load`'s already-salvaged `loaded`
//! value, so the destination is a FRESH, well-formed document holding the same n−1
//! entries and the destination-side salvage path never fires. The engine therefore
//! reads the same n−1 set and the user re-authenticates the dropped provider — but
//! the claim is still only as strong as the loaded key set.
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
    ///
    /// ⚠ NOT a success claim: `Migrated` means "attempted, at least one source
    /// present". EVERY path that copies NOTHING — both loads empty, both `save`s
    /// `Err`, both verifications `None` — leaves the counters at 0 and still lands
    /// here, so a zero-count `Migrated` is a run that copied nothing. The log must
    /// never phrase one as an accomplishment; the always-on entry at the bottom of
    /// this file says so explicitly when both counts are 0, and phrases it as
    /// "nothing VERIFIED" rather than "nothing copied": a `None` verification means
    /// `save` SUCCEEDED and bytes ARE on disk, unproven.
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
    // The GATE below is the question the loaders cannot answer — both are total,
    // so neither can tell "a document is here" from "nothing is here".
    //
    // THE GATE, spelled with `symlink_metadata()` and NOT `Path::exists()`:
    // `exists()` FOLLOWS a symlink, so a DANGLING one — a link whose target is
    // missing — answers `false`, the gate would read "absent", and the engine
    // writer's `rename(2)` would REPLACE THE LINK with a regular file, breaking
    // the promise to leave existing entries untouched. `symlink_metadata()` is
    // `Ok` for a symlink whatever it points at, so a link is PRESENCE either way:
    // a live link takes the diagnostic + skip branch (its target is a real file,
    // so `is_file()` follows it and agrees), a dangling one takes the skip branch
    // and the link entry itself is never touched. `Err` means the path does not
    // exist (the common absence case) OR the lookup itself failed (`EACCES` and
    // friends) — and a failed lookup must never read as "absent", because "the
    // migration may publish there" is the wrong answer to a permission error.
    // Both `Err` kinds therefore take the skip branch; only an `Ok` entry that is
    // not a regular file additionally gets named on the always-on channel, below.
    let provider_entry = std::fs::symlink_metadata(&current_provider);
    let mcp_entry = std::fs::symlink_metadata(&current_mcp);
    let provider_present = provider_entry.is_ok();
    let mcp_present = mcp_entry.is_ok();
    // `Ok` but NOT a regular file — a directory, a live symlink, or a path the
    // process cannot `stat` further — still takes the skip branch and can strand a
    // credential SILENTLY: name it on the always-on channel. The gate deliberately
    // stays on ENTRY presence: switching it to `is_file()` would START WRITING over
    // a directory or a symlink, which is strictly worse than skipping. A lookup
    // `Err` is deliberately NOT named here — a dangling symlink is routine presence
    // and naming every launch's dangling link would litter a supporter's diagnostics
    // — and it is not a silent strand either: the skip is recorded below, and the
    // file the link points at (if any) is not a credential the engine would ever
    // read through it. The naming itself is
    // [`record_blocked_destination`], because a LIVE symlink must not be told to
    // the user as an entry to clear by hand: the engine's loaders FOLLOW the link,
    // so the target may hold perfectly usable credentials, and a support advisor
    // reading "cleared by hand" would delete a link the user still needs. The
    // message branches on what the entry points at and names the truth either way.
    if let Ok(entry) = &provider_entry {
        if !entry.is_file() {
            record_blocked_destination(&current_provider);
        }
    }
    if let Ok(entry) = &mcp_entry {
        if !entry.is_file() {
            record_blocked_destination(&current_mcp);
        }
    }
    // THE GATE proper, and the one expression the copy blocks read: a destination
    // that EXISTS as an entry — a file, a directory, a live symlink, a dangling
    // symlink, or a path whose metadata cannot even be read — is PRESENCE, so its
    // file is never written over. The `!is_file()` diagnostics above are the ONLY
    // place the non-regular-file shape is named, and they run BEFORE this, so
    // narrowing the gate to `is_file()` cannot keep the diagnostic while quietly
    // changing the skip decision. It would start a copy attempt over something the
    // migration may not publish onto; measured on this tree, `save`'s rename onto a
    // directory fails with `EISDIR`.
    if provider_present && mcp_present {
        return MigrationOutcome::AlreadyPresent;
    }
    // The migrated cohort's common case — every launch after a successful migration.
    // `debuglog` ONLY — this must not reach the always-on diagnostics channel,
    // because a migration that runs on every start would put a line in a supporter's
    // log on every start too.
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
        // the engine's document. MODULE-QUALIFIED because that is the engine's own
        // declaration (`store.rs`'s `pub fn load` / `pub fn save`) and it keeps the
        // two halves of this file symmetric: the MCP block below names its crate
        // directly too. NOT because of any re-export constraint — `mod.rs`'s
        // `pub use archimedes_codes_harness_core::provider_auth::{…}` already makes
        // `crate::agent::provider_auth::store` a valid module path, so the named
        // re-export list is not what forces the spelling.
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
                 untouched; the copy will be retried only if no credential is written to the new \
                 location first",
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
                     is untouched; the copy will be retried only if no credential is written to \
                     the new location first",
                    e
                )),
            }
        }
    }

    if !mcp_present && legacy_mcp.exists() {
        // The `mcp` crate is named DIRECTLY, as `commands/settings.rs` already does
        // (`archimedes_codes_harness_mcp::types::classify_server`). NOT
        // `crate::agent::mcp::oauth::…`: `agent/mod.rs`'s bare
        // `pub use archimedes_codes_harness_mcp;` re-exports the CRATE UNDER ITS OWN
        // NAME, so that path reaches `agent::mcp` — the crate under the alias — and
        // not a `mcp` module in this tree. Naming the crate directly is the
        // resolution both this block and `settings.rs` rely on.
        let loaded = archimedes_codes_harness_mcp::oauth::load_credentials(&legacy_mcp);
        if loaded.is_empty() {
            diagnostics::record(
                "credential migration: mcp-auth.json was not copied (the stranded file loaded to \
                 zero server authorisations — it is unparseable or empty), the old file is \
                 untouched; the copy will be retried only if no credential is written to the new \
                 location first",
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
                     untouched; the copy will be retried only if no credential is written to the \
                     new location first",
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

/// Name a destination the migration refused to publish onto on the always-on
/// channel, WITHOUT ever advising the user to clear a LIVE symlink by hand.
///
/// The caller has already established the destination is an ENTRY
/// (`symlink_metadata()` `Ok`) that is not a regular file as the process sees it.
/// The three shapes get different truths:
///
/// - A SYMLINK whose target `is_file()` follows to a real file is WORKING, not
///   blocked: the engine's loaders follow the link too, so the target may hold
///   perfectly usable credentials and the migration's skip costs nothing. The
///   message says so and names the target, and says NOTHING about clearing — a
///   support advisor reading "cleared by hand" here would delete a link the user
///   still needs, which is exactly the false warning this branch exists to kill.
/// - A DANGLING or broken symlink: the link points at nothing readable, so the
///   stranded copy under `fulcrum/` genuinely stays stranded — but the remedy is
///   to repair or remove the LINK, not a document at that path, and the message
///   says that instead of "the entry is cleared by hand".
/// - Everything else (a directory, a path that cannot be read): the original
///   wording — the credential stays stranded until the entry is cleared by hand.
///
/// `diagnostics::record` is total about its string, so a failed target re-stat
/// degrades into the dangling branch rather than panicking: nothing in the
/// migration may fail a launch.
fn record_blocked_destination(dest: &Path) {
    if let Ok(meta) = std::fs::symlink_metadata(dest) {
        if meta.file_type().is_symlink() {
            if dest.is_file() {
                diagnostics::record(&format!(
                    "credential migration: {} is a symlink to a readable file, so the engine \
                     reads it through the link and NOTHING is stranded behind it — the migration \
                     deliberately leaves the link untouched (a copy would replace the link with a \
                     regular file), and the link should NOT be cleared: it is working",
                    dest.display()
                ));
            } else {
                diagnostics::record(&format!(
                    "credential migration: {} is a symlink whose target is missing or unreadable, \
                     so NOTHING was written over it and the stranded copy under fulcrum/ was NOT \
                     migrated — the credential stays stranded until the symlink itself is \
                     repaired or removed (no document sits at that path to clear)",
                    dest.display()
                ));
            }
            return;
        }
    }
    diagnostics::record(&format!(
        "credential migration: {} exists but is not a regular file (a directory, or a path that \
         cannot be read), so NOTHING was written over it and the stranded copy under fulcrum/ was \
         NOT migrated — the credential stays stranded until the entry is cleared by hand",
        dest.display()
    ));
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
        // The migrated cohort's common case — every launch after the first — so
        // `debuglog` only.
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
        } if provider_credentials + mcp_servers > 0 => {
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
        // Zero counts: NOTHING was VERIFIED as copied. A verification mismatch means
        // `save` SUCCEEDED and bytes WERE written under `<data_dir>/archimedes/` — they
        // just could not be proven to hold the source's entries — so the claim here is
        // deliberately about what was VERIFIED and never about what was written, and the
        // per-file line above is the one that names which copy is suspect. The other two
        // paths write nothing at all: an empty or unparseable source, or a failed write.
        // A `Migrated` variant with 0+0 is "attempted, at least one source present",
        // never an accomplishment (see the variant's doc), so it must not read as one
        // here.
        MigrationOutcome::Migrated { .. } => {
            diagnostics::record(
                "credential migration: NO credential was VERIFIED as copied — neither a provider \
                 credential nor an MCP server authorisation was proven to have arrived (the \
                 stranded files loaded empty, the copy failed, or a copy that was written could \
                 not be verified — treat a written one as suspect; the line(s) above on this \
                 channel name which), the old files are untouched",
            );
            debuglog::log(
                "credential migration: attempted, nothing verified as copied — see the \
                 diagnostics line above",
            );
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
/// `verify_provider_copy` — a generic over the key type plus a key-extractor
/// closure would collapse the two, but it would cost that closure to save five
/// lines of body, so they stay two functions.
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

    /// Plant a SYMLINK at `dir/name`, pointing at `target`. `#[cfg(unix)]`: the
    /// dangling-link property is a POSIX filesystem question, and the gate's
    /// `symlink_metadata()` spelling has no equivalent trap on Windows without
    /// the unprivileged-symlink story this repo does not rely on.
    #[cfg(unix)]
    fn plant_symlink(dir: &Path, name: &str, target: &Path) {
        std::os::unix::fs::symlink(target, dir.join(name)).expect("planting the symlink");
    }

    /// DISARMS the process-wide diagnostics channel on drop, so a test that armed
    /// it at a scratch dir never leaves it armed at a dir the `ScratchDir` guard
    /// is about to remove. Declared LAST in a test (locals drop in reverse) so it
    /// drops FIRST — the global target is UNARMED before the dir it names is
    /// removed. The `naming.rs` / `host_dispatch.rs` precedent, with the same
    /// shape. `#[cfg(unix)]` with its ONLY consumer, the live-symlink test — on
    /// Windows an unused struct is a `dead_code` error under `--all-targets`.
    #[cfg(unix)]
    struct DisableDiagnosticsOnExit;
    #[cfg(unix)]
    impl Drop for DisableDiagnosticsOnExit {
        fn drop(&mut self) {
            diagnostics::init(None);
        }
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

    /// PROPERTY: a destination that exists but is NOT a regular file is RECORDED, and
    /// NOTHING is written inside or over it. The gate's entry test is
    /// `symlink_metadata()`, which is `Ok` for a directory, so
    /// `<data_dir>/archimedes/provider-auth.json` sitting there as a DIRECTORY reads
    /// as "present", the diagnostic beside the gate names it, and no copy ever
    /// publishes onto it.
    ///
    /// THIS IS A GUARD AGAINST THE NO-WRITE HALF ONLY. What it does NOT do is pin the
    /// gate's spelling, and the reason is worth stating rather than rediscovering: the
    /// early return is `provider_present && mcp_present` — BOTH — so a run with only the
    /// provider destination occupied reaches the copy block under EITHER of the two
    /// wrong spellings. An `is_file()` gate enters it, `store::save` tries to rename
    /// over the directory, fails (`EISDIR`, os error 21) and the run returns
    /// `Migrated { 0, 0 }` for "the copy was attempted and failed"; the gate the
    /// review flagged — `Path::exists()` — skips it here exactly as the shipped gate
    /// does, because `exists()` is true for a directory too. The two wrong spellings
    /// are indistinguishable from the outside on THIS shape, so this test asserts the
    /// outcome they share and the no-write they share: the directory survives, nothing
    /// appears inside it, and the stranded original is untouched. The dangling-symlink
    /// test below is what kills the `exists()` spelling specifically.
    ///
    /// ⚠ MEASURED: narrowing the gate to `is_file()` does NOT turn this test red — the
    /// outcome is `Migrated { 0, 0 }` either way, as the assertion message says. That
    /// gap is a property of THIS test's one-sided, directory shape and nothing else:
    /// the dangling-symlink test pins the gate against the `exists()` spelling, and
    /// `a_fresh_install_migrates_nothing` pins `symlink_metadata`'s `Err`-as-absence
    /// against an always-present reading. Do not read a green suite here as evidence
    /// THIS test pins the gate; it pins the no-write.
    ///
    /// ⚠ The litter a narrowed gate would leave is NOT asserted, deliberately: the
    /// staging file's `Drop` is a bare best-effort `remove_file`, so whether
    /// `<data_dir>/archimedes/provider-auth.<pid>.<n>.json.tmp` survives a failed rename
    /// is the engine's business and this tree's filesystem, not this module's contract.
    /// What this test pins is the module's own half — the diagnostic, the outcome, and
    /// the no-write.
    #[test]
    fn a_destination_that_is_not_a_regular_file_is_recorded_and_never_written_over() {
        let legacy = ScratchDir::in_env_temp("provider-auth-migrate-", "not-a-file");
        let current = legacy.path().join("current");
        // The destination, planted as a DIRECTORY: a shape `symlink_metadata()`
        // reports `Ok` for and `is_file()` refuses, which is exactly the difference
        // the gate must keep.
        let blocked = current.join(PROVIDER_JSON);
        std::fs::create_dir_all(&blocked).expect("the non-regular-file destination");
        std::fs::write(
            blocked.join("do-not-touch.json"),
            "an occupant of the directory, which a copy must never disturb",
        )
        .expect("the directory's occupant");
        // The stranded source is present, so the copy block has every reason to try —
        // and must still leave the directory alone.
        plant(legacy.path(), PROVIDER_JSON, &stranded_provider_doc());

        let outcome = migrate_stranded_credentials(legacy.path(), &current);

        assert_eq!(
            outcome,
            MigrationOutcome::Migrated {
                provider_credentials: 0,
                mcp_servers: 0,
            },
            "only ONE destination is occupied, so the `provider_present && mcp_present` early \
             return does not fire and the copy block runs, and the gate skips the occupied side: \
             `symlink_metadata` is `Ok` for the directory, so it is PRESENCE and nothing is \
             written over it. Zero credentials is the shared answer of every wrong spelling \
             considered here — an `is_file()` gate enters the block and `save` fails on the \
             directory (EISDIR), and the flagged `exists()` gate also skips — so the OUTCOME \
             does not pin the gate; the assertions below pin the no-write, which all of them \
             preserve"
        );
        assert!(
            blocked.is_dir(),
            "the directory destination is still a directory — nothing renamed over it"
        );
        assert!(
            !blocked.join(PROVIDER_JSON).exists(),
            "no provider document was written INSIDE the directory"
        );
        assert!(
            !blocked.is_file(),
            "the destination is not a file: a copy that published over it would have made it one"
        );
        assert_eq!(
            std::fs::read_to_string(blocked.join("do-not-touch.json")).expect("read"),
            "an occupant of the directory, which a copy must never disturb",
            "the directory's contents are byte-for-byte untouched"
        );
        assert!(
            legacy.path().join(PROVIDER_JSON).exists(),
            "the stranded original survives — a skipped copy never deletes the source"
        );
    }

    /// PROPERTY: a DANGLING symlink at a destination is PRESENCE — the link entry
    /// survives, and nothing is published over it. This is the test the flagged
    /// `exists()` spelling fails: `Path::exists()` FOLLOWS the link, answers `false`
    /// for a dangling one, reads "absent", and the engine writer's `rename(2)`
    /// replaces the LINK with a regular file — the link is gone, its (missing)
    /// target was never the migration's to touch, and the module's "existing
    /// entries are never replaced" contract is broken silently. `symlink_metadata()`
    /// does not follow, so the link is `Ok` = presence, the skip branch fires, and
    /// the entry is untouched. BOTH files are covered, as the review asked: phase 1
    /// plants BOTH destinations dangling (both gate arms read PRESENCE, and the
    /// `&&` gate short-circuits to `AlreadyPresent`), and phase 2 removes the MCP
    /// link so the blocked provider side and the migrated MCP side are pinned in
    /// the same run — the dangling-link counterpart of
    /// `one_destination_present_does_not_hold_the_other_file_hostage`.
    #[cfg(unix)]
    #[test]
    fn a_dangling_symlink_destination_is_presence_and_is_never_replaced() {
        let legacy = ScratchDir::in_env_temp("provider-auth-migrate-", "dangling");
        let current = legacy.path().join("current");
        std::fs::create_dir_all(&current).expect("the destination dir");
        // The dangling link's target: absent, and it STAYS absent — the test must
        // prove nothing creates it either.
        let missing_target = current.join("no-such-target.json");
        // Both destinations dangling, one per file, so both gate arms are pinned.
        plant_symlink(&current, PROVIDER_JSON, &missing_target);
        plant_symlink(&current, MCP_JSON, &missing_target);
        // Both stranded sources present, so BOTH copy blocks have every reason to
        // try — and must still leave both links alone.
        plant(legacy.path(), PROVIDER_JSON, &stranded_provider_doc());
        plant(legacy.path(), MCP_JSON, &stranded_mcp_doc());

        let outcome = migrate_stranded_credentials(legacy.path(), &current);

        assert_eq!(
            outcome,
            MigrationOutcome::AlreadyPresent,
            "BOTH destinations are dangling symlinks, which `symlink_metadata()` reports as \
             PRESENCE, so the `provider_present && mcp_present` gate fires and the run skips \
             everything. Under the flagged `exists()` spelling both links would read ABSENT, the \
             gate would not fire, and `save`/`save_credentials` would rename REGULAR FILES over \
             the links — the filesystem assertions below would then all fail"
        );
        for name in [PROVIDER_JSON, MCP_JSON] {
            let dest = current.join(name);
            // `symlink_metadata().is_ok()` on the destination: the entry is still
            // there. `dest.exists()` would be FALSE even for the untouched link —
            // it follows the link to the missing target — so the assertion has to
            // name the entry test the gate uses, or it proves nothing.
            assert!(
                std::fs::symlink_metadata(&dest).is_ok(),
                "{name}: the destination entry survived the run"
            );
            let meta = std::fs::symlink_metadata(&dest).expect("the destination entry");
            assert!(
                meta.file_type().is_symlink(),
                "{name}: the destination is STILL A SYMLINK — a copy that renamed over it would \
                 have replaced the link with a regular file"
            );
            assert!(
                !dest.exists(),
                "{name}: the link is still dangling — nothing was published at its target either"
            );
        }
        assert!(
            !missing_target.exists(),
            "the link's missing target was never created — the migration does not materialise \
             one through the link"
        );
        assert!(
            legacy.path().join(PROVIDER_JSON).exists(),
            "the stranded provider original survives untouched"
        );
        assert!(
            legacy.path().join(MCP_JSON).exists(),
            "the stranded MCP original survives untouched"
        );

        // PHASE 2 — per-file independence under the new entry test: remove the MCP
        // link only. The provider link is still PRESENCE and must still block its
        // own file, while the MCP side — now genuinely absent at the destination —
        // migrates. This is the dangling-link counterpart of
        // `one_destination_present_does_not_hold_the_other_file_hostage`, and it
        // pins BOTH files' gate arms in one test: phase 1 pinned both dangling,
        // phase 2 pins the blocked one against a migrated sibling.
        std::fs::remove_file(current.join(MCP_JSON)).expect("removing the MCP link");
        let outcome = migrate_stranded_credentials(legacy.path(), &current);
        assert_eq!(
            outcome,
            MigrationOutcome::Migrated {
                provider_credentials: 0,
                mcp_servers: 1,
            },
            "with the MCP link gone the MCP side migrates on its own; the provider side is \
             still blocked by its dangling link"
        );
        let provider_dest = current.join(PROVIDER_JSON);
        assert!(
            std::fs::symlink_metadata(&provider_dest)
                .expect("the provider destination entry")
                .file_type()
                .is_symlink(),
            "the provider link is STILL A SYMLINK even though its sibling migrated"
        );
        assert_eq!(
            mcp_keys(&current.join(MCP_JSON)),
            vec!["github".to_string()],
            "the MCP destination was created as a regular file from the stranded source"
        );
        assert!(
            legacy.path().join(PROVIDER_JSON).exists(),
            "the blocked provider original still survives"
        );
    }

    /// PROPERTY: a LIVE symlink at a destination is WORKING PRESENCE, not a blocked
    /// entry — the link and its target are untouched, the run skips it, and the
    /// always-on diagnostic says the link should NOT be cleared. This is the false
    /// warning the review flagged: the engine's loaders FOLLOW a symlink, so the
    /// target may hold perfectly usable credentials, and a message that told a
    /// support advisor to "clear the entry by hand" would have them delete a link
    /// the user still needs.
    ///
    /// The channel is observed through `diagnostics::init(Some(dir))`, which points
    /// the PROCESS-WIDE channel at a scratch dir, so the test takes
    /// `test_support::env_lock()` for its whole body — the `naming.rs` /
    /// `host_dispatch.rs` precedent — because a sibling test arming or disarming
    /// the same channel concurrently would redirect this test's log mid-flight (and
    /// this test would redirect theirs). The disarm is a Drop guard declared LAST,
    /// so it drops FIRST: the global target is UNARMED before the dir it names is
    /// removed, whatever the assertions do.
    #[cfg(unix)]
    #[test]
    fn a_live_symlink_destination_is_working_presence_and_the_warning_says_do_not_clear_it() {
        // The lock is declared FIRST so it outlives everything (the
        // `naming.rs` / `host_dispatch.rs` precedent), and `_disable` LAST so it
        // drops FIRST — the global `DIR` is cleared before the dir it names is
        // removed.
        let _lock = crate::test_support::env_lock();
        let legacy = ScratchDir::in_env_temp("provider-auth-migrate-", "live-link");
        let current = legacy.path().join("current");
        std::fs::create_dir_all(&current).expect("the destination dir");
        // The target: a REAL file holding a real stranded-era document, reached
        // through the link. The engine's loaders would read it through the link,
        // so nothing is stranded behind it.
        let target = current.join("real-provider-auth.json");
        std::fs::write(&target, stranded_provider_doc()).expect("the link's target");
        plant_symlink(&current, PROVIDER_JSON, &target);
        // The stranded source is present, so the copy block has every reason to
        // try — and must still leave the link alone.
        plant(legacy.path(), PROVIDER_JSON, &stranded_provider_doc());

        let diag_dir = ScratchDir::in_env_temp("provider-auth-migrate-diag-", "live-link");
        let _disable = DisableDiagnosticsOnExit;
        diagnostics::init(Some(diag_dir.path().to_path_buf()));
        let outcome = migrate_stranded_credentials(legacy.path(), &current);

        assert_eq!(
            outcome,
            MigrationOutcome::Migrated {
                provider_credentials: 0,
                mcp_servers: 0,
            },
            "the live link is PRESENCE: the run skips the provider side and copies nothing"
        );
        let dest = current.join(PROVIDER_JSON);
        let meta = std::fs::symlink_metadata(&dest).expect("the destination entry");
        assert!(
            meta.file_type().is_symlink(),
            "the link is STILL A SYMLINK — a copy that renamed over it would have replaced the \
             link with a regular file"
        );
        assert_eq!(
            std::fs::read_to_string(&target).expect("read"),
            stranded_provider_doc(),
            "the link's target is byte-for-byte untouched"
        );
        // THE POINT OF THE TEST: the diagnostic that fired names the working shape
        // and forbids the manual cleanup. A support advisor reading it must not be
        // led to remove a link the user still needs.
        let diag_file = diag_dir
            .path()
            .join(archimedes_codes_harness_core::diagnostics::FILE_NAME);
        let diag = std::fs::read_to_string(&diag_file).unwrap_or_else(|e| {
            panic!(
                "the diagnostics channel wrote nothing to {}: {e}",
                diag_file.display()
            )
        });
        assert!(
            diag.contains("symlink to a readable file"),
            "the recorded line names the working shape: {diag}"
        );
        assert!(
            diag.contains("should NOT be cleared"),
            "the recorded line forbids the manual cleanup: {diag}"
        );
        assert!(
            !diag.contains("cleared by hand"),
            "the recorded line does NOT tell anyone to clear the entry by hand: {diag}"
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

    /// PROPERTY: one destination blocks only ITS OWN file. The per-file-independence
    /// comment above the gate promises a stranded provider file is never held
    /// hostage by an MCP destination that already exists — or the reverse — and the
    /// test above only ever planted a source on ONE side, so the REVERSE direction
    /// had no test at all. This plants BOTH legacy sources, creates a destination
    /// for ONE of the two files, and asserts the other still migrates while the
    /// planted destination is byte-for-byte untouched.
    #[test]
    fn one_destination_present_does_not_hold_the_other_file_hostage() {
        let legacy = ScratchDir::in_env_temp("provider-auth-migrate-", "one-dest");
        let current = legacy.path().join("current");
        std::fs::create_dir_all(&current).expect("the destination dir");
        // BOTH legacy sources stranded.
        plant(legacy.path(), PROVIDER_JSON, &stranded_provider_doc());
        plant(legacy.path(), MCP_JSON, &stranded_mcp_doc());
        // A destination for the PROVIDER file only, from a sign-in on THIS build.
        // Distinct provider id and token, so a merge or an overwrite cannot pass
        // for a no-op.
        let planted_provider = r#"{"version":1,"providers":{"anthropic":{"type":"oauth","flow":"pasted_token","accessToken":"NEW-USER-TOKEN","baseUrl":"https://gw.example/v1"}}}"#;
        std::fs::write(current.join(PROVIDER_JSON), planted_provider)
            .expect("the planted provider destination");

        let outcome = migrate_stranded_credentials(legacy.path(), &current);

        assert_eq!(
            outcome,
            MigrationOutcome::Migrated {
                provider_credentials: 0,
                mcp_servers: 1
            },
            "the MCP side still migrated even though the provider destination already existed"
        );
        assert_eq!(
            mcp_keys(&current.join(MCP_JSON)),
            vec!["github".to_string()],
            "the MCP destination was created from the stranded source"
        );
        let untouched = std::fs::read_to_string(current.join(PROVIDER_JSON)).expect("read");
        assert_eq!(
            untouched, planted_provider,
            "the planted destination is BYTE-FOR-BYTE unchanged — not merged, not overwritten"
        );
        assert!(
            legacy.path().join(PROVIDER_JSON).exists(),
            "the stranded provider original survives untouched"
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
            "a zero-count Migrated is 'attempted, nothing copied' — NOT a verification, and the \
             log must never phrase it as one"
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

    // ── DIRECT tests of the two `verify_*` helpers ─────────────────────────────
    // No `migrate_stranded_credentials` run reaches the `None` arm (a copy written
    // by `store::save` / `save_credentials` always reloads to the same keys), so
    // WITHOUT these the key-set comparison — decision 4, the module's whole
    // verification story — had ZERO test coverage. Both helpers are private `fn`s
    // in THIS module, so `mod tests` can call them with no API change. Each gets
    // BOTH arms, so a helper that always returned `None` (or always `Some`) cannot
    // pass.

    /// `verify_provider_copy`, differing arm: two DIFFERENT provider-id key sets →
    /// `None`. The fixture is `anthropic` against `openai` — different IDS, which is
    /// the set comparison's whole subject — so what this arm pins is that a differing
    /// key set is reported and never waved through. The companion test below pins the
    /// other half: the same id with different CONTENT still verifies. Together the two
    /// are what make the comparison neither content-blind nor content-crazed.
    ///
    /// This arm is the one that kills an always-`Some` helper; the match arm below is
    /// the one that kills an always-`None` helper.
    #[test]
    fn verify_provider_copy_returns_none_when_the_key_sets_differ() {
        let legacy = ScratchDir::in_env_temp("provider-auth-migrate-", "vp-differ");
        plant(
            legacy.path(),
            PROVIDER_JSON,
            r#"{"version":1,"providers":{"anthropic":{"type":"oauth","flow":"litellm_cli_pkce","accessToken":"tok-a","refreshToken":"rt-a","expiresAt":1729000000000,"baseUrl":"https://gw.example/v1"}}}"#,
        );
        plant(
            legacy.path(),
            "written.json",
            r#"{"version":1,"providers":{"openai":{"type":"oauth","flow":"litellm_cli_pkce","accessToken":"tok-b","refreshToken":"rt-b","expiresAt":1729000000000,"baseUrl":"https://gw.example/v1"}}}"#,
        );

        assert_eq!(
            verify_provider_copy(
                &legacy.path().join(PROVIDER_JSON),
                &legacy.path().join("written.json")
            ),
            None,
            "differing provider-id key sets are None — the copy is suspect"
        );
    }

    /// `verify_provider_copy`, identical arm: two documents with the SAME key set →
    /// `Some(n)`. Written by hand rather than through `store::save`, so the helper
    /// is tested against the same total loaders production uses, not against the
    /// writer.
    ///
    /// Both fixtures are the SAME string here, so this arm pins only the count and the
    /// key-set match. The arm below is the one that pins CONTENT-IGNORANCE.
    #[test]
    fn verify_provider_copy_returns_some_when_the_key_sets_match() {
        let legacy = ScratchDir::in_env_temp("provider-auth-migrate-", "vp-same");
        let doc = stranded_provider_doc();
        plant(legacy.path(), PROVIDER_JSON, &doc);
        plant(legacy.path(), "written.json", &doc);

        assert_eq!(
            verify_provider_copy(
                &legacy.path().join(PROVIDER_JSON),
                &legacy.path().join("written.json")
            ),
            Some(1),
            "the same provider-id key set verifies, and the count names the keys"
        );
    }

    /// `verify_provider_copy`, and the property the test above does NOT reach: the
    /// SAME provider id with DIFFERENT token content still verifies → `Some(1)`. The
    /// check compares KEY SETS and nothing else, so contents are not compared, not
    /// even as a tie-break — a helper that hashed the document, or that compared any
    /// per-entry field, answers `None` here while still answering `Some` above. That is
    /// the arm which proves the difference between the two, and it is the reason the
    /// copy check is described as a key-set comparison rather than as "the copy was
    /// checked".
    #[test]
    fn verify_provider_copy_ignores_the_token_content_behind_the_same_provider_id() {
        let legacy = ScratchDir::in_env_temp("provider-auth-migrate-", "vp-content");
        // Same id, same shape, DIFFERENT tokens, refresh tokens, expiry and base URL:
        // every field a content-comparing helper could trip on.
        plant(
            legacy.path(),
            PROVIDER_JSON,
            r#"{"version":1,"providers":{"anthropic":{"type":"oauth","flow":"litellm_cli_pkce","accessToken":"tok-source","refreshToken":"rt-source","expiresAt":1729000000000,"baseUrl":"https://gw.example/v1"}}}"#,
        );
        plant(
            legacy.path(),
            "written.json",
            r#"{"version":1,"providers":{"anthropic":{"type":"oauth","flow":"litellm_cli_pkce","accessToken":"tok-copied","refreshToken":"rt-copied","expiresAt":1729999999999,"baseUrl":"https://gw.other/v1"}}}"#,
        );

        assert_eq!(
            verify_provider_copy(
                &legacy.path().join(PROVIDER_JSON),
                &legacy.path().join("written.json")
            ),
            Some(1),
            "one provider id on each side verifies even though no token matches: the comparison \
             is over KEY SETS, so contents are not compared"
        );
    }

    /// `verify_mcp_copy`, differing arm: two key sets that differ → `None`.
    #[test]
    fn verify_mcp_copy_returns_none_when_the_key_sets_differ() {
        let legacy = ScratchDir::in_env_temp("provider-auth-migrate-", "vm-differ");
        plant(legacy.path(), MCP_JSON, &stranded_mcp_doc());
        plant(
            legacy.path(),
            "written.json",
            r#"{"gitlab":{"client_id":"cid-b","token":"tok-b","auth_server_url":"https://auth2.example"}}"#,
        );

        assert_eq!(
            verify_mcp_copy(
                &legacy.path().join(MCP_JSON),
                &legacy.path().join("written.json")
            ),
            None,
            "differing server-name key sets are None — the copy is suspect"
        );
    }

    /// `verify_mcp_copy`, identical arm: two documents with the SAME key set →
    /// `Some(n)`.
    #[test]
    fn verify_mcp_copy_returns_some_when_the_key_sets_match() {
        let legacy = ScratchDir::in_env_temp("provider-auth-migrate-", "vm-same");
        let doc = stranded_mcp_doc();
        plant(legacy.path(), MCP_JSON, &doc);
        plant(legacy.path(), "written.json", &doc);

        assert_eq!(
            verify_mcp_copy(
                &legacy.path().join(MCP_JSON),
                &legacy.path().join("written.json")
            ),
            Some(1),
            "the same server-name key set verifies, and the count names the keys"
        );
    }
}
