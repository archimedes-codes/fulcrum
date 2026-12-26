//! Local `mail.db` mirror of provider-side [`MailMutation`] updates.

use crate::mail::types::{MailMessage, MailMutation, Mailbox};

pub(crate) fn apply_mutation_locally(
    msg: &mut MailMessage,
    mutation: &MailMutation,
    mailboxes: &[Mailbox],
) {
    let role_id = |role: &str| {
        mailboxes
            .iter()
            .find(|mb| mb.role.as_deref() == Some(role))
            .map(|mb| mb.id.clone())
    };
    match mutation {
        MailMutation::MarkSeen { seen } => msg.is_seen = *seen,
        MailMutation::SetFlagged { flagged } => msg.is_flagged = *flagged,
        MailMutation::MoveToMailbox { mailbox_id } => msg.mailbox_ids = vec![mailbox_id.clone()],
        MailMutation::Archive => {
            if let Some(archive_id) = role_id("archive") {
                msg.mailbox_ids = vec![archive_id];
            } else if let Some(inbox_id) = role_id("inbox") {
                msg.mailbox_ids.retain(|id| id != &inbox_id);
            }
        }
        MailMutation::Trash => {
            if let Some(trash_id) = role_id("trash") {
                msg.mailbox_ids = vec![trash_id];
            } else {
                msg.mailbox_ids.clear();
            }
        }
        MailMutation::RestoreToInbox => {
            if let Some(archive_id) = role_id("archive") {
                msg.mailbox_ids.retain(|id| id != &archive_id);
            }
            if let Some(trash_id) = role_id("trash") {
                msg.mailbox_ids.retain(|id| id != &trash_id);
            }
            if let Some(inbox_id) = role_id("inbox") {
                if !msg.mailbox_ids.contains(&inbox_id) {
                    msg.mailbox_ids.push(inbox_id);
                }
            }
        }
        MailMutation::Junk { junk } => {
            if *junk {
                // A SET DIFFERENCE, not an assignment: the wire patch removes only
                // INBOX, so replacing `mailbox_ids` wholesale here would disagree
                // with it for a message in more than one mailbox — the drift the
                // Archive comment in `mutate.rs` records.
                if let Some(junk_id) = role_id("junk") {
                    if let Some(inbox_id) = role_id("inbox") {
                        msg.mailbox_ids.retain(|id| id != &inbox_id);
                    }
                    if !msg.mailbox_ids.contains(&junk_id) {
                        msg.mailbox_ids.push(junk_id);
                    }
                }
                msg.is_junk = true;
            } else {
                // A GUESS — the wire arm's comment says so too: INBOX is the
                // ecosystem convention, and the pre-junk mailbox is not recorded
                // anywhere, so it is not recoverable.
                if let Some(junk_id) = role_id("junk") {
                    msg.mailbox_ids.retain(|id| id != &junk_id);
                }
                if let Some(inbox_id) = role_id("inbox") {
                    if !msg.mailbox_ids.contains(&inbox_id) {
                        msg.mailbox_ids.push(inbox_id);
                    }
                }
                msg.is_junk = false;
            }
        }
    }
}
