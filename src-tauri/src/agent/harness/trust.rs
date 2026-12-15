//! The desktop half of the TRUST lookup seam (ADR 0010/0025) — the SPLIT,
//! not the move (T5/S5a, SEAM 1).
//!
//! `TrustSource` (the trait) and `StaticTrustSource` (the Worker's flag)
//! moved to `archimedes-codes-harness-coding`'s `trust`
//! (`archimedes_codes_harness_coding::trust`), because the engine's
//! permission gate names the trait and a crate file cannot name a desktop
//! module. What stayed HERE is the one implementation that holds a
//! `storage::Db`:
//!
//!   * `rusqlite` is not in the crate's dependency graph — `DbError` wraps
//!     `rusqlite::Error` and therefore cannot move (the plan's Step B-bis),
//!     so nothing that touches a `Db` can cross the boundary;
//!   * reaching `crate::storage` from the crate would be the
//!     `archimedes-codes-harness-* → fulcrum_lib` edge that IS the package cycle T5
//!     exists to sever.
//!
//! So the desktop implements the crate's trait, exactly as `web/render.rs`
//! implements the crate's `RenderRequester` (S2), as `provider_headers`
//! left its directory behind (S3), and as `open.rs` implements the crate's
//! `OpenRequester` (S3). Desktop→crate is the allowed direction.
//!
//! Both crate spellings are re-exported below, so `harness/mod.rs`'s
//! `pub use trust::{SqliteTrustSource, StaticTrustSource, TrustSource};`
//! and every `crate::agent::harness::trust::…` path resolve UNCHANGED —
//! the re-export seam (Step A.2), one level down inside `harness`.
//!
//! # The pin
//!
//! `fulcrum_lib::agent::harness::trust::SqliteTrustSource` satisfying
//! `archimedes_codes_harness_coding::trust::TrustSource` is asserted by
//! `tests/fulcrum_seams.rs::sqlite_trust_source_satisfies_the_crate_trait`,
//! and the behaviour test that used to sit in this file
//! (`sqlite_trust_source_reads_the_space_flag`) relocated verbatim beside
//! it. Both CONSTRUCT the type — an impl nobody instantiates proves
//! nothing (the S4 ruling).

use std::sync::Arc;

use crate::storage::Db;

// The two pure halves, re-exported so the desktop's pre-S5a spellings keep
// resolving: `harness/mod.rs:62` names all three, `worker/core.rs:30`
// imports `StaticTrustSource` + `TrustSource` from this path, and
// `harness/loop.rs:45` imports `TrustSource` from it.
pub use archimedes_codes_harness_coding::trust::{StaticTrustSource, TrustSource};

/// The desktop's `Db`-holding trust source, and it now always answers `false`.
///
/// WHAT CHANGED AND WHY THE TYPE IS NOT DELETED. ADR 0010's per-Space trust flag
/// lived in `spaces.trusted`, read through `Db::space_trusted`. The Spaces subject
/// is gone, so there is no flag to read and this returns the fail-closed answer
/// unconditionally: the crate's permission gate prompts instead of auto-confirming,
/// which is what the lookup returned for every path it could not resolve.
///
/// The TYPE stays rather than going with its lookup because it is the desktop half
/// of the crate's `TrustSource` seam and the seam is still exercised: the Worker's
/// loop holds `trust: Option<Arc<dyn TrustSource>>` and `None` is the same
/// fail-closed answer, so nothing in this repo needs an implementation today. What
/// an implementation would be FOR, if the flag ever comes back, is spelled here: a
/// `Db`-backed lookup cannot live in the crate (no `rusqlite` in its graph, and
/// reaching `crate::storage` from there is the package cycle T5 severs).
pub struct SqliteTrustSource;

impl SqliteTrustSource {
    /// The argument is accepted and ignored: there is no `spaces` row to read a
    /// trust bit from any more. It stays on the signature so every caller keeps
    /// compiling unchanged — and so the day a real lookup returns, the seam does
    /// not have to be re-threaded through every construction site.
    pub fn new(_db: Arc<Db>) -> Self {
        Self
    }
}

/// The desktop's implementation of the crate's TRUST seam — the half the
/// crate cannot hold, because it holds a `Db`.
impl TrustSource for SqliteTrustSource {
    fn is_trusted(&self, _cwd: &std::path::Path) -> bool {
        false
    }
}

// The two `Db`-backed tests that used to live in this file could not come
// along: `#[cfg(test)]` does not survive into an rlib (Step A.4), and the
// crate cannot reach `storage::Db` regardless. They relocated VERBATIM to
// `src-tauri/tests/fulcrum_seams.rs` — the side that sees both halves.
