//! The isolated `mail-workspace/` directory as a security boundary (ADR 0132).
//!
//! A Mail Session's isolation story is its `cwd`: the narrowed tool allowlist is
//! what it CANNOT do inside this directory, and the reason it must never be
//! resumed with the full coding toolset is that its `cwd` is a real directory a
//! coding Session could be pointed at. So "is this path the mail workspace?" is a
//! question several unrelated readers ask, and it must have ONE owner:
//!
//!   * `agent/session/mail_session.rs` creates the directory and starts/resumes
//!     inside it;
//!   * `agent/session/mod.rs` hides its Sessions from `list_sessions` and refuses
//!     to resume one through the coding path;
//!   * `commands/history.rs` hides them from `session_recency`;
//!   * `commands/mail/links.rs` refuses to open a coding Session ON it.
//!
//! Lives in its own child module — the `blobs.rs` / `sync.rs` shape, an
//! `impl MailService` block for one subject — so baselined `service.rs` does not
//! grow past its ledger entry for these predicates.

use std::path::{Path, PathBuf};

use super::error::MailError;
use super::service::MailService;

/// The spellings a stored Session row's `cwd` can carry for the mail workspace.
///
/// Build it ONCE per read (see [`MailService::mail_workspace_cwd_keys`]) and test
/// rows with [`WorkspaceCwdKeys::matches`] — building it per row would `stat` the
/// workspace once per stored Session on a boot-path list read.
pub struct WorkspaceCwdKeys {
    canonical: PathBuf,
    raw: PathBuf,
}

impl WorkspaceCwdKeys {
    /// True when a stored row's `cwd` is one of the workspace spellings.
    ///
    /// Path equality, no I/O. It deliberately does NOT canonicalize `cwd`: a row
    /// whose cwd needs canonicalizing to match is a row whose cwd no longer
    /// resolves, and the resume path already refuses that with `FolderMissing`.
    pub fn matches(&self, cwd: &str) -> bool {
        let cwd = Path::new(cwd);
        cwd == self.canonical.as_path() || cwd == self.raw.as_path()
    }
}

impl MailService {
    /// The canonical form of the isolated workspace, creating it if missing.
    ///
    /// `create_dir_all` runs first because `canonicalize` needs the path to
    /// exist and a fresh install has not opened a Mail Session yet. Errors map to
    /// `MailError::Io` so the caller decides whether a missing workspace is fatal
    /// (starting a Mail Session) or merely "nothing to exclude" (a filter).
    pub fn canonical_mail_workspace(&self) -> Result<PathBuf, MailError> {
        std::fs::create_dir_all(self.mail_workspace_dir())
            .map_err(|e| MailError::Io(format!("create mail workspace: {e}")))?;
        std::fs::canonicalize(self.mail_workspace_dir())
            .map_err(|e| MailError::Io(format!("canonicalize mail workspace: {e}")))
    }

    /// Best-effort canonical workspace, and it does NOT create the directory: a
    /// read path must not have the side effect of materializing a workspace.
    pub fn canonical_mail_workspace_opt(&self) -> Option<PathBuf> {
        std::fs::canonicalize(self.mail_workspace_dir()).ok()
    }

    /// Both spellings a mail-workspace `cwd` reaches `fulcrum.db` in, or
    /// `None` when the workspace does not exist on disk.
    ///
    /// The canonical one is what a well-behaved row carries — `start_session` and
    /// `start_mail_session` canonicalize before `Db::record_session`. The raw
    /// configured one is the backstop for a row written by a path that skipped
    /// canonicalization. The failure both hide — a Mail Session resumed with
    /// coding tools — is worth the second comparison.
    ///
    /// `None` when the workspace cannot be canonicalized is not a guess: the
    /// Mail Session start path CREATES the directory, so an absent workspace means
    /// no Mail Session was ever started in it and no row can name it. A filter
    /// that instead treated "unreadable" as "exclude everything" would hide every
    /// ordinary coding Session from the sidebar.
    pub fn mail_workspace_cwd_keys(&self) -> Option<WorkspaceCwdKeys> {
        let canonical = self.canonical_mail_workspace_opt()?;
        Some(WorkspaceCwdKeys {
            raw: self.mail_workspace_dir().to_path_buf(),
            canonical,
        })
    }

    /// [`Self::mail_workspace_cwd_keys`] in the `Vec<String>` form a
    /// [`crate::storage::TenantFilter::cwd_keys`] takes, so a narrowed-tenant filter
    /// can consume this tenant's evidence without re-deriving the two spellings here
    /// and at its second call site (this module is the ONE owner of the pair).
    ///
    /// Canonical FIRST (the spelling a well-behaved row carries), then the raw
    /// configured one. A spelling that is not UTF-8 is skipped — `Db::record_session`
    /// could not have stored it in the `sessions.cwd` TEXT column in the first place.
    /// `None` means the same thing it means above: no Mail Session was ever started
    /// here, so the filter excludes nobody.
    pub fn mail_workspace_cwd_key_list(&self) -> Option<Vec<String>> {
        let keys = self.mail_workspace_cwd_keys()?;
        let mut out = Vec::with_capacity(2);
        for path in [keys.canonical.as_path(), keys.raw.as_path()] {
            if let Some(key) = path.to_str() {
                let key = key.to_string();
                if !out.contains(&key) {
                    out.push(key);
                }
            }
        }
        (!out.is_empty()).then_some(out)
    }
}
