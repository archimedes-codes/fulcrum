//! Local thread reminders (`needs_action` / `waiting_for_reply`) persistence
//! and closing-reply noise filtering.

use std::collections::HashSet;

use rusqlite::{params, OptionalExtension, Transaction};

use crate::mail::db::{db_err, MailDb};
use crate::mail::error::MailError;
use crate::mail::types::SmartCategory;

/// Short closing replies that should not trigger `waiting_for_reply` reminders
/// when the message is brief and contains no question mark.
const CLOSING_PHRASES: &[&str] = &[
    "thanks",
    "thank you",
    "thanks!",
    "thank you!",
    "sounds good",
    "sounds good!",
    "got it",
    "got it!",
    "ok",
    "okay",
    "ok!",
    "great",
    "great!",
    "perfect",
    "perfect!",
    "cheers",
    "will do",
    "noted",
    "acknowledged",
    "lgtm",
    "awesome",
    "awesome!",
    "appreciate it",
];

pub(super) struct LatestMessageReminderInput {
    pub message_id: String,
    pub received_at: i64,
    pub is_self: bool,
    pub is_draft: bool,
    pub is_junk: bool,
    pub preview: String,
    pub text_body: Option<String>,
}

pub(super) fn load_own_emails_tx(
    tx: &Transaction<'_>,
    account_id: &str,
) -> Result<HashSet<String>, MailError> {
    let mut emails = HashSet::new();
    if let Some(acc_email) = tx
        .query_row(
            "SELECT email FROM mail_accounts WHERE id = ?1",
            params![account_id],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .map_err(db_err)?
    {
        let norm = acc_email.trim().to_ascii_lowercase();
        if !norm.is_empty() {
            emails.insert(norm);
        }
    }
    let mut stmt = tx
        .prepare("SELECT email FROM mail_identities WHERE account_id = ?1")
        .map_err(db_err)?;
    let id_rows = stmt
        .query_map(params![account_id], |r| r.get::<_, String>(0))
        .map_err(db_err)?;
    for row in id_rows {
        let norm = row.map_err(db_err)?.trim().to_ascii_lowercase();
        if !norm.is_empty() {
            emails.insert(norm);
        }
    }
    Ok(emails)
}

/// Returns `true` when a short sent reply looks like a closing acknowledgement
/// (e.g. `"Thanks!"`, `"Sounds good"`) and contains no question mark.
pub(crate) fn is_closing_acknowledgement(preview: &str, text_body: Option<&str>) -> bool {
    let raw = text_body
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| preview.trim());
    if raw.is_empty() || raw.contains('?') {
        return false;
    }
    // Strip quoted lines (starting with `>`) and take first non-empty line(s).
    let unquoted: String = raw
        .lines()
        .take_while(|line| {
            let t = line.trim();
            !t.starts_with('>') && !t.starts_with("On ") && !t.starts_with("--")
        })
        .collect::<Vec<_>>()
        .join(" ");
    let normalized = unquoted
        .trim()
        .trim_end_matches(['.', '!', ',', ' '])
        .to_ascii_lowercase();
    if normalized.is_empty() || normalized.len() > 80 {
        return false;
    }
    CLOSING_PHRASES.iter().any(|phrase| {
        let p = phrase.trim_end_matches(['.', '!', ',', ' ']);
        normalized == p || normalized.starts_with(&format!("{p},"))
    })
}

pub(super) fn refresh_thread_reminder_tx(
    tx: &Transaction<'_>,
    account_id: &str,
    thread_id: &str,
    smart_category: SmartCategory,
    mailbox_ids: &[String],
    latest: Option<&LatestMessageReminderInput>,
) -> Result<(), MailError> {
    let Some(latest) = latest else {
        delete_reminder_tx(tx, account_id, thread_id)?;
        return Ok(());
    };
    if latest.is_draft || latest.is_junk {
        delete_reminder_tx(tx, account_id, thread_id)?;
        return Ok(());
    }

    let roles = load_mailbox_roles_tx(tx, account_id, mailbox_ids)?;
    let in_trash_or_junk = roles
        .iter()
        .any(|r| matches!(r.as_str(), "trash" | "junk" | "spam"));
    if in_trash_or_junk {
        delete_reminder_tx(tx, account_id, thread_id)?;
        return Ok(());
    }
    let in_inbox = roles.iter().any(|r| r == "inbox");
    let in_drafts_only = roles.len() == 1 && roles.contains("drafts");

    if !latest.is_self {
        if in_inbox && smart_category == SmartCategory::People {
            upsert_reminder_tx(
                tx,
                account_id,
                thread_id,
                "needs_action",
                &latest.message_id,
                latest.received_at,
            )?;
        } else {
            delete_reminder_tx(tx, account_id, thread_id)?;
        }
    } else if !in_drafts_only
        && !is_closing_acknowledgement(&latest.preview, latest.text_body.as_deref())
    {
        upsert_reminder_tx(
            tx,
            account_id,
            thread_id,
            "waiting_for_reply",
            &latest.message_id,
            latest.received_at,
        )?;
    } else {
        delete_reminder_tx(tx, account_id, thread_id)?;
    }
    Ok(())
}

fn load_mailbox_roles_tx(
    tx: &Transaction<'_>,
    account_id: &str,
    mailbox_ids: &[String],
) -> Result<HashSet<String>, MailError> {
    let mut roles = HashSet::new();
    if mailbox_ids.is_empty() {
        return Ok(roles);
    }
    let mut stmt = tx
        .prepare("SELECT role FROM mail_mailboxes WHERE account_id = ?1 AND id = ?2")
        .map_err(db_err)?;
    for mb_id in mailbox_ids {
        if let Some(Some(role)) = stmt
            .query_row(params![account_id, mb_id], |r| {
                r.get::<_, Option<String>>(0)
            })
            .optional()
            .map_err(db_err)?
        {
            roles.insert(role.trim().to_ascii_lowercase());
        }
    }
    Ok(roles)
}

fn delete_reminder_tx(
    tx: &Transaction<'_>,
    account_id: &str,
    thread_id: &str,
) -> Result<(), MailError> {
    tx.execute(
        "DELETE FROM mail_thread_reminders WHERE account_id = ?1 AND thread_id = ?2",
        params![account_id, thread_id],
    )
    .map_err(db_err)?;
    Ok(())
}

fn upsert_reminder_tx(
    tx: &Transaction<'_>,
    account_id: &str,
    thread_id: &str,
    kind: &str,
    last_message_id: &str,
    updated_at_ms: i64,
) -> Result<(), MailError> {
    tx.execute(
        "INSERT INTO mail_thread_reminders (
            account_id, thread_id, kind, summary, due_at_ms,
            last_message_id, dismissed_at_ms, updated_at_ms
         ) VALUES (?1, ?2, ?3, NULL, NULL, ?4, NULL, ?5)
         ON CONFLICT(account_id, thread_id) DO UPDATE SET
            kind = excluded.kind,
            dismissed_at_ms = CASE
                WHEN mail_thread_reminders.last_message_id = excluded.last_message_id
                THEN mail_thread_reminders.dismissed_at_ms
                ELSE NULL
            END,
            last_message_id = excluded.last_message_id,
            updated_at_ms = excluded.updated_at_ms",
        params![account_id, thread_id, kind, last_message_id, updated_at_ms],
    )
    .map_err(db_err)?;
    Ok(())
}

impl MailDb {
    pub fn dismiss_thread_reminder(
        &self,
        account_id: &str,
        thread_id: &str,
        dismissed_at_ms: i64,
    ) -> Result<bool, MailError> {
        let conn = self.lock_conn();
        let affected = conn
            .execute(
                "UPDATE mail_thread_reminders
                 SET dismissed_at_ms = ?3
                 WHERE account_id = ?1 AND thread_id = ?2 AND dismissed_at_ms IS NULL",
                params![account_id, thread_id, dismissed_at_ms],
            )
            .map_err(db_err)?;
        Ok(affected > 0)
    }
}
