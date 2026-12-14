//! Cross-resume isolation guards for the coding-session resume path.
//!
//! Mail Sessions (ADR 0132) and Scratchpad sessions run with narrowed tool
//! allowlists or their own start overrides, and neither may be resumed through
//! `SessionManager::resume_session` (which applies the full coding toolset).
//! Task Assistant and Chat had guards here too; both tenants are gone.
//!
//! THE MAIL GUARD TAKES TWO MARKERS — the tenant's id set AND its private
//! workspace `cwd` — for the reason `mail_session.rs` states: the marker row is
//! written AFTER the Worker session exists, so a crash between the two leaves a
//! genuine narrowed Session with no marker, and a Session the coding path can resume
//! is a Session with the full coding toolset.
//!
//! THE SCRATCHPAD GUARD IS MARKER-ONLY, and the shape fact is that a Scratchpad
//! session runs IN the active Space's `cwd`, owns no private directory and has no
//! `cwd` of its own to fall back on, so its `scratchpad_sessions` row is the whole
//! evidence. It is marker-only for a second reason as well — the marker is written by the SAME
//! `start_scratchpad_session` that records the `sessions` row, so there is no
//! "session exists, marker does not" window of the kind the Mail guard's `cwd`
//! backstop exists to cover.

use crate::agent::errors::SessionError;

use super::SessionManager;

impl SessionManager {
    /// Refuse to resume a Mail Session through the coding resume path (ADR 0132).
    pub(super) async fn assert_not_mail_session(
        &self,
        session_id: &str,
    ) -> Result<(), SessionError> {
        let Some(mail) = self.mail_service.get().cloned() else {
            return Ok(());
        };
        let db = self.driver.db.clone();
        let id = session_id.to_string();
        let rejected = tauri::async_runtime::spawn_blocking(move || -> bool {
            if mail
                .mail_sidecar_session_ids()
                .map(|ids| ids.contains(&id))
                .unwrap_or(false)
            {
                return true;
            }
            let Some(row) = db.as_ref().and_then(|db| db.session(&id).ok().flatten()) else {
                return false;
            };
            mail.mail_workspace_cwd_keys()
                .is_some_and(|keys| keys.matches(&row.cwd))
        })
        .await
        .map_err(|join| SessionError::Io(join.to_string()))?;
        if rejected {
            return Err(SessionError::Command {
                error: format!(
                    "session `{session_id}` is an isolated Mail Session and cannot be resumed \
                     with the coding toolset — resume it as a Mail Session instead"
                ),
            });
        }
        Ok(())
    }

    /// Refuse to resume a Scratchpad session through the coding resume path.
    ///
    /// MARKER-ONLY: a Scratchpad session runs IN a real Space and owns no private
    /// directory, so it has no `cwd` to fall back on and its `scratchpad_sessions`
    /// row is the whole evidence.
    ///
    /// WHAT THE CODING PATH WOULD COST: `resume_session` applies
    /// `SessionStartOverrides::default_main()` and registers the resume `cwd` as a
    /// Space with `skip_upsert_space: false`, so opening a Scratchpad id here would
    /// re-apply the full toolset to a session that was started with the Scratchpad's
    /// own overrides and rewrite the Space row from the resume side. Harmless while
    /// the boot purge deleted every marker at startup — "rows exist" and "rows are
    /// reachable" were equivalent — and NOT harmless once transcripts persist.
    ///
    /// FAILS OPEN on an unwired `Db`, like [`Self::assert_not_mail_session`]: with
    /// no database there is no marker to read.
    pub(super) async fn assert_not_scratchpad_session(
        &self,
        session_id: &str,
    ) -> Result<(), SessionError> {
        let Some(db) = self.driver.db.clone() else {
            return Ok(());
        };
        let id = session_id.to_string();
        let is_scratchpad = tauri::async_runtime::spawn_blocking(move || {
            db.scratchpad_session_space(&id)
                .map(|opt| opt.is_some())
                .unwrap_or(false)
        })
        .await
        .map_err(|join| SessionError::Io(join.to_string()))?;
        if is_scratchpad {
            return Err(SessionError::Command {
                error: format!(
                    "session `{session_id}` is a Scratchpad session and cannot be resumed \
                     with the coding toolset — resume it from the Scratchpad instead"
                ),
            });
        }
        Ok(())
    }
}
