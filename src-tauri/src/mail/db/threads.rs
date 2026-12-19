//! Thread aggregation, thread listing/detail hydration, and local FTS5 search.

use std::collections::{BTreeSet, HashSet};

use rusqlite::{params, OptionalExtension, Transaction};

use crate::mail::db::rows::{load_message_attachments, read_message_row, read_thread_row};
use crate::mail::db::{db_err, smart_category_from_str, smart_category_to_str, MailDb};
use crate::mail::error::MailError;
use crate::mail::types::{EmailAddress, MailThreadDetail, MailThreadSummary, SmartCategory};

impl MailDb {
    pub fn list_threads(
        &self,
        account_id: &str,
        mailbox_id: Option<&str>,
        smart_category: Option<SmartCategory>,
        limit: u32,
        offset: u32,
    ) -> Result<Vec<MailThreadSummary>, MailError> {
        let conn = self.lock_conn();
        let category_str = smart_category.map(smart_category_to_str);
        let mut stmt = conn
            .prepare(
                "SELECT t.id, t.account_id, t.subject, t.snippet, t.participants_json,
                        t.last_received_at, t.message_count, t.unread_count,
                        t.is_flagged, t.has_attachments, t.smart_category, t.mailbox_ids_json
                 FROM mail_threads t
                 WHERE t.account_id = ?1
                   AND (?2 IS NULL OR EXISTS (
                       SELECT 1 FROM json_each(t.mailbox_ids_json) WHERE value = ?2
                   ))
                   AND (?3 IS NULL OR t.smart_category = ?3)
                 ORDER BY t.last_received_at DESC, t.id ASC
                 LIMIT ?4 OFFSET ?5",
            )
            .map_err(db_err)?;

        let raw_rows = stmt
            .query_map(
                params![
                    account_id,
                    mailbox_id,
                    category_str,
                    i64::from(limit),
                    i64::from(offset),
                ],
                read_thread_row,
            )
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;

        let mut threads = Vec::with_capacity(raw_rows.len());
        for parsed in raw_rows {
            threads.push(parsed?);
        }
        Ok(threads)
    }

    /// Counts distinct locally cached threads belonging to `mailbox_id`.
    pub fn count_threads_in_mailbox(
        &self,
        account_id: &str,
        mailbox_id: &str,
    ) -> Result<u32, MailError> {
        let conn = self.lock_conn();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*)
                 FROM mail_threads t
                 WHERE t.account_id = ?1
                   AND EXISTS (
                       SELECT 1 FROM json_each(t.mailbox_ids_json) WHERE value = ?2
                   )",
                params![account_id, mailbox_id],
                |row| row.get(0),
            )
            .map_err(db_err)?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    pub fn get_thread(
        &self,
        account_id: &str,
        thread_id: &str,
    ) -> Result<Option<MailThreadDetail>, MailError> {
        let conn = self.lock_conn();
        let summary_row = conn
            .query_row(
                "SELECT id, account_id, subject, snippet, participants_json,
                        last_received_at, message_count, unread_count,
                        is_flagged, has_attachments, smart_category, mailbox_ids_json
                 FROM mail_threads
                 WHERE account_id = ?1 AND id = ?2",
                params![account_id, thread_id],
                read_thread_row,
            )
            .optional()
            .map_err(db_err)?;

        let Some(summary_res) = summary_row else {
            return Ok(None);
        };
        let summary = summary_res?;

        let mut msg_stmt = conn
            .prepare(
                "SELECT id, account_id, thread_id, mailbox_ids_json,
                        from_json, to_json, cc_json, bcc_json, reply_to_json,
                        subject, received_at, sent_at, preview, text_body,
                        html_body_sanitized, has_remote_images, is_seen, is_flagged,
                        is_draft, smart_category, auth_results_json, list_unsubscribe,
                        message_id, in_reply_to_json, references_json, is_junk
                 FROM mail_messages
                 WHERE account_id = ?1 AND thread_id = ?2
                 ORDER BY received_at ASC, id ASC",
            )
            .map_err(db_err)?;

        let raw_msgs = msg_stmt
            .query_map(params![account_id, thread_id], read_message_row)
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;

        let mut messages = Vec::with_capacity(raw_msgs.len());
        for parsed in raw_msgs {
            let mut msg = parsed?;
            msg.attachments = load_message_attachments(&conn, account_id, &msg.id)?;
            messages.push(msg);
        }

        Ok(Some(MailThreadDetail { summary, messages }))
    }

    /// Searches `mail_messages_fts` locally and returns matching deduplicated
    /// `MailThreadSummary` rows ordered by FTS5 relevance and recency,
    /// applying optional `mailbox_id` and `unseen_only` predicates BEFORE `LIMIT`.
    pub fn search_fts(
        &self,
        account_id: &str,
        query: &str,
        mailbox_id: Option<&str>,
        unseen_only: bool,
        limit: u32,
    ) -> Result<Vec<MailThreadSummary>, MailError> {
        let Some(fts_query) = build_fts_query(query) else {
            return Ok(Vec::new());
        };
        let conn = self.lock_conn();
        let mut stmt = conn
            .prepare(
                "WITH matched AS MATERIALIZED (
                     SELECT thread_id, bm25(mail_messages_fts) AS score
                     FROM mail_messages_fts
                     WHERE account_id = ?1 AND mail_messages_fts MATCH ?2
                 ),
                 hits AS (
                     SELECT thread_id, MIN(score) AS best_rank
                     FROM matched
                     GROUP BY thread_id
                 )
                 SELECT t.id, t.account_id, t.subject, t.snippet, t.participants_json,
                        t.last_received_at, t.message_count, t.unread_count,
                        t.is_flagged, t.has_attachments, t.smart_category, t.mailbox_ids_json
                 FROM mail_threads t
                 JOIN hits ON hits.thread_id = t.id
                 WHERE t.account_id = ?1
                   AND (?3 IS NULL OR EXISTS (
                       SELECT 1 FROM json_each(t.mailbox_ids_json) WHERE value = ?3
                   ))
                   AND (?4 = 0 OR t.unread_count > 0)
                 ORDER BY hits.best_rank ASC, t.last_received_at DESC
                 LIMIT ?5",
            )
            .map_err(db_err)?;

        let raw_rows = stmt
            .query_map(
                params![
                    account_id,
                    fts_query,
                    mailbox_id,
                    i64::from(unseen_only),
                    i64::from(limit),
                ],
                read_thread_row,
            )
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;

        let mut threads = Vec::with_capacity(raw_rows.len());
        for parsed in raw_rows {
            threads.push(parsed?);
        }
        Ok(threads)
    }
}

pub(super) fn rebuild_thread_summary_tx(
    tx: &Transaction<'_>,
    account_id: &str,
    thread_id: &str,
) -> Result<(), MailError> {
    let rows = {
        let mut stmt = tx
            .prepare(
                "SELECT id, subject, preview, from_json, received_at,
                        is_seen, is_flagged, smart_category, mailbox_ids_json
                 FROM mail_messages
                 WHERE account_id = ?1 AND thread_id = ?2
                 ORDER BY received_at ASC, id ASC",
            )
            .map_err(db_err)?;
        let collected = stmt
            .query_map(params![account_id, thread_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, String>(8)?,
                ))
            })
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        collected
    };

    if rows.is_empty() {
        tx.execute(
            "DELETE FROM mail_threads WHERE account_id = ?1 AND id = ?2",
            params![account_id, thread_id],
        )
        .map_err(db_err)?;
        return Ok(());
    }

    let mut subject = String::new();
    let mut snippet = String::new();
    let mut last_received_at = i64::MIN;
    let mut unread_count: u32 = 0;
    let mut is_flagged = false;
    let mut smart_category = SmartCategory::People;
    let mut seen_emails = HashSet::new();
    let mut participants: Vec<EmailAddress> = Vec::new();
    let mut mailbox_set = BTreeSet::new();

    for (_, msg_subject, preview, from_json, received_at, is_seen, flagged, cat_s, mb_json) in &rows
    {
        if !msg_subject.is_empty() {
            subject = msg_subject.clone();
        }
        snippet = preview.clone();
        last_received_at = last_received_at.max(*received_at);
        if *is_seen == 0 {
            unread_count = unread_count.saturating_add(1);
        }
        if *flagged != 0 {
            is_flagged = true;
        }
        smart_category = smart_category_from_str(cat_s)?;

        let from_addrs: Vec<EmailAddress> = serde_json::from_str(from_json).map_err(db_err)?;
        for addr in from_addrs {
            if seen_emails.insert(addr.email.to_ascii_lowercase()) {
                participants.push(addr);
            }
        }
        let mbs: Vec<String> = serde_json::from_str(mb_json).map_err(db_err)?;
        for mb in mbs {
            mailbox_set.insert(mb);
        }
    }

    let has_attachments: bool = tx
        .query_row(
            "SELECT EXISTS (
                SELECT 1
                FROM mail_attachments a
                JOIN mail_messages m
                  ON m.account_id = a.account_id AND m.id = a.message_id
                WHERE m.account_id = ?1 AND m.thread_id = ?2 AND a.is_inline = 0
             )",
            params![account_id, thread_id],
            |row| Ok(row.get::<_, i64>(0)? != 0),
        )
        .map_err(db_err)?;

    let participants_json = serde_json::to_string(&participants).map_err(db_err)?;
    let mailbox_ids: Vec<String> = mailbox_set.into_iter().collect();
    let mailbox_ids_json = serde_json::to_string(&mailbox_ids).map_err(db_err)?;

    tx.execute(
        "INSERT INTO mail_threads (
            id, account_id, subject, snippet, participants_json,
            last_received_at, message_count, unread_count,
            is_flagged, has_attachments, smart_category, mailbox_ids_json
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(account_id, id) DO UPDATE SET
            subject = excluded.subject,
            snippet = excluded.snippet,
            participants_json = excluded.participants_json,
            last_received_at = excluded.last_received_at,
            message_count = excluded.message_count,
            unread_count = excluded.unread_count,
            is_flagged = excluded.is_flagged,
            has_attachments = excluded.has_attachments,
            smart_category = excluded.smart_category,
            mailbox_ids_json = excluded.mailbox_ids_json",
        params![
            thread_id,
            account_id,
            subject,
            snippet,
            participants_json,
            last_received_at,
            rows.len() as i64,
            i64::from(unread_count),
            i64::from(is_flagged),
            i64::from(has_attachments),
            smart_category_to_str(smart_category),
            mailbox_ids_json,
        ],
    )
    .map_err(db_err)?;
    Ok(())
}

fn build_fts_query(raw: &str) -> Option<String> {
    let terms: Vec<String> = raw
        .split_whitespace()
        .filter_map(|word| {
            let cleaned: String = word
                .chars()
                .filter(|c| *c != '"' && !c.is_control())
                .collect();
            let trimmed = cleaned.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(format!("\"{trimmed}\"*"))
            }
        })
        .collect();
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" "))
    }
}
