//! Local thread reminders (`needs_action` / `waiting_for_reply`) persistence
//! and closing-reply noise filtering.

use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension, Transaction};

use crate::mail::db::{db_err, now_ms, MailDb};
use crate::mail::error::MailError;
use crate::mail::types::{MailSettings, SmartCategory, DEFAULT_WAITING_REMINDER_DAYS};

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

/// Reads `waiting_reminder_days` from `mail_settings`, clamped to `1..=30`,
/// falling back to [`DEFAULT_WAITING_REMINDER_DAYS`] (3) when absent.
pub(crate) fn effective_waiting_reminder_days(conn: &Connection) -> u32 {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value_json FROM mail_settings WHERE key = 'settings'",
            [],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    raw.and_then(|json| serde_json::from_str::<MailSettings>(&json).ok())
        .map(|s| s.waiting_reminder_days.clamp(1, 30))
        .unwrap_or(DEFAULT_WAITING_REMINDER_DAYS)
}

/// Applies Learn-Once AI reminder enrichment to an existing `needs_action` row:
/// - When `needs_action` is `false` (pure FYI), marks the reminder dismissed
///   for `last_message_id` so it clears from Reminders until a newer reply arrives.
/// - When `needs_action` is `true` and `summary` is non-empty, stores the short
///   AI action hint on the reminder row.
pub(crate) fn upsert_ai_reminder_enrichment_tx(
    tx: &Transaction<'_>,
    account_id: &str,
    thread_id: &str,
    last_message_id: &str,
    needs_action: bool,
    summary: Option<&str>,
) -> Result<(), MailError> {
    if !needs_action {
        tx.execute(
            "UPDATE mail_thread_reminders
             SET dismissed_at_ms = COALESCE(dismissed_at_ms, ?4)
             WHERE account_id = ?1
               AND thread_id = ?2
               AND last_message_id = ?3
               AND kind = 'needs_action'",
            params![account_id, thread_id, last_message_id, now_ms()],
        )
        .map_err(db_err)?;
    } else if let Some(hint) = summary.map(str::trim).filter(|s| !s.is_empty()) {
        tx.execute(
            "UPDATE mail_thread_reminders
             SET summary = ?4
             WHERE account_id = ?1
               AND thread_id = ?2
               AND last_message_id = ?3
               AND kind = 'needs_action'",
            params![account_id, thread_id, last_message_id, hint],
        )
        .map_err(db_err)?;
    }
    Ok(())
}

impl MailDb {
    /// One-time upgrade backfill: if an already-synced account has rows in
    /// `mail_threads` but zero rows in `mail_thread_reminders`, rebuilds all
    /// thread summaries and reminders once so `Reminders` is populated on first load.
    pub(super) fn ensure_reminders_backfilled(&self, account_id: &str) -> Result<(), MailError> {
        if self
            .backfilled_reminder_accounts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(account_id)
        {
            return Ok(());
        }
        let mut conn = self.lock_conn();
        let has_threads: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM mail_threads WHERE account_id = ?1)",
                params![account_id],
                |r| Ok(r.get::<_, i64>(0)? != 0),
            )
            .map_err(db_err)?;
        if !has_threads {
            return Ok(());
        }
        let has_reminders: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM mail_thread_reminders WHERE account_id = ?1)",
                params![account_id],
                |r| Ok(r.get::<_, i64>(0)? != 0),
            )
            .map_err(db_err)?;
        if !has_reminders {
            let tx = conn.transaction().map_err(db_err)?;
            let thread_ids: Vec<String> = {
                let mut stmt = tx
                    .prepare("SELECT id FROM mail_threads WHERE account_id = ?1")
                    .map_err(db_err)?;
                let collected = stmt
                    .query_map(params![account_id], |r| r.get::<_, String>(0))
                    .map_err(db_err)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(db_err)?;
                collected
            };
            for thread_id in &thread_ids {
                crate::mail::db::threads::rebuild_thread_summary_tx(&tx, account_id, thread_id)?;
            }
            tx.commit().map_err(db_err)?;
        }
        self.backfilled_reminder_accounts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(account_id.to_string());
        Ok(())
    }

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

    pub fn apply_ai_reminder_enrichment(
        &self,
        account_id: &str,
        thread_id: &str,
        last_message_id: &str,
        needs_action: bool,
        summary: Option<&str>,
    ) -> Result<(), MailError> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction().map_err(db_err)?;
        upsert_ai_reminder_enrichment_tx(
            &tx,
            account_id,
            thread_id,
            last_message_id,
            needs_action,
            summary,
        )?;
        tx.commit().map_err(db_err)?;
        Ok(())
    }
}
