//! The `MailService` verbs that reach into `fulcrum.db` (ADR 0132).
//!
//! Mail Mode owns TWO databases. `mail.db` holds the mail and the `mail_sessions`
//! marker rows; `fulcrum.db` holds the actual `sessions` rows those markers
//! describe. There is no foreign key between them — they are separate SQLite
//! files — so every statement that spans the two is a two-step write with a crash
//! window in the middle, and every reader that must hide a Mail Session has to
//! consult both. Those verbs live here rather than in `service.rs`, which is a
//! baselined-size file whose job is the mail facade, not the cross-database
//! cleanup.

use std::sync::Arc;

use crate::storage::Db;

use super::service::MailService;

impl MailService {
    /// The attached Fulcrum `Db`, or `None` when none was wired.
    ///
    /// `None` is a real configuration, not a degraded one: a `MailService` built
    /// without [`Self::with_archimedes_db`] can read and write mail but owns no
    /// Space and no Session rows, so every cross-database verb here is a no-op
    /// rather than an error.
    pub fn archimedes_db(&self) -> Option<&Arc<Db>> {
        self.archimedes_db.get()
    }

    /// Delete this account's `mail_sidecar` Sessions from `fulcrum.db`.
    ///
    /// Only the `mail_sidecar` kind, deliberately: a `space_handoff` row is the
    /// record of a real CODING Session the user opened from an email, and that
    /// Session outlives the mail account that seeded it. Deleting it would destroy
    /// a transcript the user never connected to the account they just removed.
    ///
    /// Best-effort and LOUD, matching every other cleanup step in
    /// [`Self::disconnect_account`]: a failure to reach `fulcrum.db` must not
    /// tell the user their disconnect failed (the account is already gone from
    /// `mail.db` by the time the caller can see this), but a silently orphaned
    /// Mail Session is the leak this exists to close, so each one is named in the
    /// debug log.
    pub(crate) fn delete_mail_sidecar_sessions(&self, account_id: &str) {
        let Some(db) = self.archimedes_db() else {
            return;
        };
        let records = match self.db().list_mail_sessions(Some(account_id), None) {
            Ok(records) => records,
            Err(e) => {
                crate::agent::debuglog::log(&format!(
                    "disconnect of {account_id}: could not list mail sessions — their \
                     fulcrum.db rows will leak into Settings -> Detached: {e}"
                ));
                return;
            }
        };
        for record in records.into_iter().filter(|r| r.kind == "mail_sidecar") {
            if let Err(e) = db.delete_session(&record.session_id) {
                crate::agent::debuglog::log(&format!(
                    "disconnect of {account_id}: deleting mail sidecar session {} from \
                     fulcrum.db FAILED — the row leaks into Settings -> Detached: {e}",
                    record.session_id
                ));
            }
        }
    }
}
