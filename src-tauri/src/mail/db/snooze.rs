//! SQLite persistence for snoozed mail threads (`mail_snoozes`).

use rusqlite::params;

use crate::mail::db::rows::read_thread_row;
use crate::mail::db::{db_err, MailDb};
use crate::mail::error::MailError;
use crate::mail::types::MailSnoozeEntry;

/// Raw row from `mail_snoozes`, used by the background wakeup scheduler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnoozeRow {
    pub account_id: String,
    pub thread_id: String,
    pub until_ms: i64,
    pub since_ms: i64,
    pub no_reply: bool,
    pub created_at: i64,
}

impl MailDb {
    pub fn upsert_snooze(
        &self,
        account_id: &str,
        thread_id: &str,
        until_ms: i64,
        since_ms: i64,
        no_reply: bool,
        created_at: i64,
    ) -> Result<(), MailError> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO mail_snoozes
                (account_id, thread_id, until_ms, since_ms, no_reply, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(account_id, thread_id) DO UPDATE SET
                until_ms = excluded.until_ms,
                since_ms = excluded.since_ms,
                no_reply = excluded.no_reply,
                created_at = excluded.created_at",
            params![
                account_id,
                thread_id,
                until_ms,
                since_ms,
                i64::from(no_reply),
                created_at
            ],
        )
        .map_err(db_err)?;
        Ok(())
    }

    pub fn delete_snooze(&self, account_id: &str, thread_id: &str) -> Result<bool, MailError> {
        let conn = self.lock_conn();
        let affected = conn
            .execute(
                "DELETE FROM mail_snoozes WHERE account_id = ?1 AND thread_id = ?2",
                params![account_id, thread_id],
            )
            .map_err(db_err)?;
        Ok(affected > 0)
    }

    pub fn list_snoozes(&self, account_id: &str) -> Result<Vec<MailSnoozeEntry>, MailError> {
        let conn = self.lock_conn();
        let mut stmt = conn
            .prepare(
                "SELECT t.id, t.account_id, t.subject, t.snippet, t.participants_json,
                        t.last_received_at, t.message_count, t.unread_count,
                        t.is_flagged, t.has_attachments, t.smart_category, t.mailbox_ids_json,
                        s.until_ms, s.since_ms, s.no_reply, s.created_at
                 FROM mail_snoozes s
                 INNER JOIN mail_threads t
                    ON t.account_id = s.account_id AND t.id = s.thread_id
                 WHERE s.account_id = ?1
                 ORDER BY s.until_ms ASC, s.thread_id ASC",
            )
            .map_err(db_err)?;

        let raw_rows = stmt
            .query_map(params![account_id], |row| {
                let thread_res = read_thread_row(row)?;
                let until_ms: i64 = row.get(12)?;
                let since_ms: i64 = row.get(13)?;
                let no_reply: i64 = row.get(14)?;
                let created_at: i64 = row.get(15)?;
                Ok((thread_res, until_ms, since_ms, no_reply != 0, created_at))
            })
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;

        let mut entries = Vec::with_capacity(raw_rows.len());
        for (thread_res, until_ms, since_ms, no_reply, created_at) in raw_rows {
            let thread = thread_res?;
            entries.push(MailSnoozeEntry {
                account_id: thread.account_id.clone(),
                thread_id: thread.id.clone(),
                until_ms,
                since_ms,
                no_reply,
                created_at,
                thread,
            });
        }
        Ok(entries)
    }

    pub fn list_due_snoozes(&self, now_ms: i64) -> Result<Vec<SnoozeRow>, MailError> {
        let conn = self.lock_conn();
        let mut stmt = conn
            .prepare(
                "SELECT account_id, thread_id, until_ms, since_ms, no_reply, created_at
                 FROM mail_snoozes
                 WHERE until_ms <= ?1
                 ORDER BY until_ms ASC, account_id ASC, thread_id ASC",
            )
            .map_err(db_err)?;

        let rows = stmt
            .query_map(params![now_ms], |row| {
                Ok(SnoozeRow {
                    account_id: row.get(0)?,
                    thread_id: row.get(1)?,
                    until_ms: row.get(2)?,
                    since_ms: row.get(3)?,
                    no_reply: row.get::<_, i64>(4)? != 0,
                    created_at: row.get(5)?,
                })
            })
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        Ok(rows)
    }

    pub fn next_snooze_due_ms(&self) -> Result<Option<i64>, MailError> {
        let conn = self.lock_conn();
        conn.query_row("SELECT MIN(until_ms) FROM mail_snoozes", [], |row| {
            row.get(0)
        })
        .map_err(db_err)
    }

    /// Deletes any snooze whose thread has received a message strictly newer than
    /// `since_ms`. Returns the number of cancelled snoozes.
    pub fn cancel_answered_snoozes(
        &self,
        account_id: &str,
        thread_latest_received_ms: &[(String, i64)],
    ) -> Result<usize, MailError> {
        if thread_latest_received_ms.is_empty() {
            return Ok(0);
        }
        let mut conn = self.lock_conn();
        let tx = conn.transaction().map_err(db_err)?;
        let mut cancelled = 0usize;
        for (thread_id, latest_ms) in thread_latest_received_ms {
            cancelled += tx
                .execute(
                    "DELETE FROM mail_snoozes
                     WHERE account_id = ?1 AND thread_id = ?2 AND ?3 > since_ms",
                    params![account_id, thread_id, latest_ms],
                )
                .map_err(db_err)?;
        }
        tx.commit().map_err(db_err)?;
        Ok(cancelled)
    }
}
