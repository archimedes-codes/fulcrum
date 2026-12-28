//! Mailboxes and transactional message + FTS5 ingest/delete queries.

use std::collections::{BTreeSet, HashMap, HashSet};

use rusqlite::{params, OptionalExtension, Transaction};

use crate::mail::classify::ClassificationSignals;
use crate::mail::db::accounts::MailSyncState;
use crate::mail::db::rows::{load_message_attachments, read_message_row};
use crate::mail::db::threads::rebuild_thread_summary_tx;
use crate::mail::db::{db_err, smart_category_to_str, MailDb};
use crate::mail::error::MailError;
use crate::mail::types::{MailMessage, Mailbox};

impl MailDb {
    pub fn replace_mailboxes(
        &self,
        account_id: &str,
        mailboxes: &[Mailbox],
    ) -> Result<(), MailError> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction().map_err(db_err)?;
        tx.execute(
            "DELETE FROM mail_mailboxes WHERE account_id = ?1",
            params![account_id],
        )
        .map_err(db_err)?;
        for mb in mailboxes {
            upsert_mailbox_tx(&tx, account_id, mb)?;
        }
        tx.commit().map_err(db_err)?;
        Ok(())
    }

    pub fn upsert_mailboxes(
        &self,
        account_id: &str,
        mailboxes: &[Mailbox],
    ) -> Result<(), MailError> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction().map_err(db_err)?;
        for mb in mailboxes {
            upsert_mailbox_tx(&tx, account_id, mb)?;
        }
        tx.commit().map_err(db_err)?;
        Ok(())
    }

    pub fn delete_mailboxes(
        &self,
        account_id: &str,
        mailbox_ids: &[String],
    ) -> Result<(), MailError> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction().map_err(db_err)?;
        for id in mailbox_ids {
            tx.execute(
                "DELETE FROM mail_mailboxes WHERE account_id = ?1 AND id = ?2",
                params![account_id, id],
            )
            .map_err(db_err)?;
        }
        tx.commit().map_err(db_err)?;
        Ok(())
    }

    pub fn list_mailboxes(&self, account_id: &str) -> Result<Vec<Mailbox>, MailError> {
        let conn = self.lock_conn();
        let mut stmt = conn
            .prepare(
                "SELECT id, account_id, name, parent_id, role, sort_order,
                        total_emails, unread_emails, total_threads, unread_threads
                 FROM mail_mailboxes
                 WHERE account_id = ?1
                 ORDER BY sort_order ASC, name ASC, id ASC",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![account_id], |row| {
                Ok(Mailbox {
                    id: row.get(0)?,
                    account_id: row.get(1)?,
                    name: row.get(2)?,
                    parent_id: row.get(3)?,
                    role: row.get(4)?,
                    sort_order: row.get(5)?,
                    total_emails: row.get::<_, i64>(6)?.max(0) as u64,
                    unread_emails: row.get::<_, i64>(7)?.max(0) as u64,
                    total_threads: row.get::<_, i64>(8)?.max(0) as u64,
                    unread_threads: row.get::<_, i64>(9)?.max(0) as u64,
                })
            })
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        Ok(rows)
    }

    /// Transactionally upserts `messages`, replaces their attachments, updates
    /// `mail_messages_fts`, and rebuilds every affected `mail_threads` summary.
    pub fn upsert_messages_and_rebuild_threads(
        &self,
        account_id: &str,
        messages: &[MailMessage],
    ) -> Result<(), MailError> {
        let items: Vec<(&MailMessage, Option<&ClassificationSignals>)> =
            messages.iter().map(|m| (m, None)).collect();
        self.upsert_messages_with_signals_inner(account_id, &items)
    }

    /// Transactionally upserts `(message, signals)` pairs so `headers_json`
    /// retains classification signals for offline rule re-evaluation.
    pub fn upsert_messages_with_signals_and_rebuild_threads(
        &self,
        account_id: &str,
        items: &[(MailMessage, ClassificationSignals)],
    ) -> Result<(), MailError> {
        let refs: Vec<(&MailMessage, Option<&ClassificationSignals>)> =
            items.iter().map(|(m, s)| (m, Some(s))).collect();
        self.upsert_messages_with_signals_inner(account_id, &refs)
    }

    fn upsert_messages_with_signals_inner(
        &self,
        account_id: &str,
        items: &[(&MailMessage, Option<&ClassificationSignals>)],
    ) -> Result<(), MailError> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction().map_err(db_err)?;
        let mut affected_threads = BTreeSet::new();

        for (msg, signals) in items {
            let prev_thread: Option<String> = tx
                .query_row(
                    "SELECT thread_id FROM mail_messages WHERE account_id = ?1 AND id = ?2",
                    params![account_id, msg.id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(db_err)?;
            if let Some(old_tid) = prev_thread {
                affected_threads.insert(old_tid);
            }
            affected_threads.insert(msg.thread_id.clone());
            upsert_message_with_signals_tx(&tx, account_id, msg, *signals)?;
        }

        for thread_id in &affected_threads {
            rebuild_thread_summary_tx(&tx, account_id, thread_id)?;
        }

        tx.commit().map_err(db_err)?;
        Ok(())
    }

    /// Transactionally removes `message_ids` from `mail_messages`,
    /// `mail_attachments` (via cascade), and `mail_messages_fts`, then rebuilds
    /// (or removes if empty) each affected `mail_threads` row.
    pub fn destroy_messages(
        &self,
        account_id: &str,
        message_ids: &[String],
    ) -> Result<(), MailError> {
        if message_ids.is_empty() {
            return Ok(());
        }
        let mut conn = self.lock_conn();
        let tx = conn.transaction().map_err(db_err)?;
        let mut affected_threads = BTreeSet::new();

        for id in message_ids {
            let tid: Option<String> = tx
                .query_row(
                    "SELECT thread_id FROM mail_messages WHERE account_id = ?1 AND id = ?2",
                    params![account_id, id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(db_err)?;
            if let Some(thread_id) = tid {
                affected_threads.insert(thread_id);
            }
            tx.execute(
                "DELETE FROM mail_messages_fts WHERE account_id = ?1 AND message_id = ?2",
                params![account_id, id],
            )
            .map_err(db_err)?;
            tx.execute(
                "DELETE FROM mail_messages WHERE account_id = ?1 AND id = ?2",
                params![account_id, id],
            )
            .map_err(db_err)?;
        }

        for thread_id in &affected_threads {
            rebuild_thread_summary_tx(&tx, account_id, thread_id)?;
        }

        tx.commit().map_err(db_err)?;
        Ok(())
    }

    /// Loads existing locally-persisted messages for `account_id` matching
    /// `message_ids`, including their attachment metadata.
    pub fn get_messages_by_ids(
        &self,
        account_id: &str,
        message_ids: &[String],
    ) -> Result<Vec<MailMessage>, MailError> {
        if message_ids.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.lock_conn();
        let mut stmt = conn
            .prepare(
                "SELECT id, account_id, thread_id, mailbox_ids_json,
                        from_json, to_json, cc_json, bcc_json, reply_to_json,
                        subject, received_at, sent_at, preview, text_body,
                        html_body_sanitized, has_remote_images, is_seen, is_flagged,
                        is_draft, smart_category, auth_results_json, list_unsubscribe,
                        message_id, in_reply_to_json, references_json, is_junk
                 FROM mail_messages
                 WHERE account_id = ?1 AND id = ?2",
            )
            .map_err(db_err)?;

        let mut messages = Vec::with_capacity(message_ids.len());
        for id in message_ids {
            let row = stmt
                .query_row(params![account_id, id], read_message_row)
                .optional()
                .map_err(db_err)?;
            if let Some(parsed) = row {
                let mut msg = parsed?;
                msg.attachments = load_message_attachments(&conn, account_id, &msg.id)?;
                messages.push(msg);
            }
        }
        Ok(messages)
    }

    /// Atomically clears cached mailboxes, messages, FTS rows, thread summaries,
    /// and sync state for `account_id` and repopulates them from a fresh
    /// bootstrap inside a single SQLite transaction.
    pub fn replace_account_sync_cache(
        &self,
        account_id: &str,
        mailboxes: &[Mailbox],
        messages: &[MailMessage],
        sync_state: &MailSyncState,
    ) -> Result<(), MailError> {
        let items: Vec<(&MailMessage, Option<&ClassificationSignals>)> =
            messages.iter().map(|m| (m, None)).collect();
        self.replace_account_sync_cache_inner(account_id, mailboxes, &items, sync_state)
    }

    pub fn replace_account_sync_cache_with_signals(
        &self,
        account_id: &str,
        mailboxes: &[Mailbox],
        items: &[(MailMessage, ClassificationSignals)],
        sync_state: &MailSyncState,
    ) -> Result<(), MailError> {
        let refs: Vec<(&MailMessage, Option<&ClassificationSignals>)> =
            items.iter().map(|(m, s)| (m, Some(s))).collect();
        self.replace_account_sync_cache_inner(account_id, mailboxes, &refs, sync_state)
    }

    fn replace_account_sync_cache_inner(
        &self,
        account_id: &str,
        mailboxes: &[Mailbox],
        items: &[(&MailMessage, Option<&ClassificationSignals>)],
        sync_state: &MailSyncState,
    ) -> Result<(), MailError> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction().map_err(db_err)?;
        tx.execute(
            "DELETE FROM mail_messages_fts WHERE account_id = ?1",
            params![account_id],
        )
        .map_err(db_err)?;
        tx.execute(
            "DELETE FROM mail_messages WHERE account_id = ?1",
            params![account_id],
        )
        .map_err(db_err)?;
        tx.execute(
            "DELETE FROM mail_threads WHERE account_id = ?1",
            params![account_id],
        )
        .map_err(db_err)?;
        tx.execute(
            "DELETE FROM mail_mailboxes WHERE account_id = ?1",
            params![account_id],
        )
        .map_err(db_err)?;

        for mb in mailboxes {
            upsert_mailbox_tx(&tx, account_id, mb)?;
        }

        let mut affected_threads = BTreeSet::new();
        for (msg, signals) in items {
            affected_threads.insert(msg.thread_id.clone());
            upsert_message_with_signals_tx(&tx, account_id, msg, *signals)?;
        }
        for thread_id in &affected_threads {
            rebuild_thread_summary_tx(&tx, account_id, thread_id)?;
        }

        tx.execute(
            "INSERT INTO mail_sync_state (
                account_id, mailbox_state, thread_state, email_state, updated_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(account_id) DO UPDATE SET
                mailbox_state = excluded.mailbox_state,
                thread_state = excluded.thread_state,
                email_state = excluded.email_state,
                updated_at_ms = excluded.updated_at_ms",
            params![
                sync_state.account_id,
                sync_state.mailbox_state,
                sync_state.thread_state,
                sync_state.email_state,
                sync_state.updated_at_ms,
            ],
        )
        .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        Ok(())
    }

    /// Every message id already stored for `account_id`, grouped by thread, for
    /// the threads named in `thread_ids`.
    ///
    /// A delta sync uses this to tell a changed thread's MISSING membership from
    /// the messages it just delivered, without loading a single message body. A
    /// thread with no stored rows is simply absent from the result.
    pub fn stored_message_ids_for_threads(
        &self,
        account_id: &str,
        thread_ids: &[String],
    ) -> Result<HashMap<String, Vec<String>>, MailError> {
        if thread_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let conn = self.lock_conn();
        let mut out: HashMap<String, Vec<String>> = HashMap::new();
        // Bound the SQL variable list the way the JMAP layer bounds a /get.
        for chunk in thread_ids.chunks(900) {
            let marks = chunk.iter().map(|_| "?").collect::<Vec<_>>().join(",");
            let sql = format!(
                "SELECT thread_id, id FROM mail_messages
                 WHERE account_id = ?1 AND thread_id IN ({marks})
                 ORDER BY thread_id ASC, id ASC"
            );
            let mut stmt = conn.prepare(&sql).map_err(db_err)?;
            let rows = stmt
                .query_map(
                    rusqlite::params_from_iter(
                        std::iter::once(account_id).chain(chunk.iter().map(String::as_str)),
                    ),
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                )
                .map_err(db_err)?;
            for row in rows {
                let (thread_id, id) = row.map_err(db_err)?;
                out.entry(thread_id).or_default().push(id);
            }
        }
        Ok(out)
    }

    /// Clears cached messages, FTS rows, thread summaries, and sync state for
    /// `account_id` ahead of a clean full re-bootstrap (`NeedsFullResync`),
    /// preserving the account row, identities, outbox, space links, and blobs.
    pub fn clear_account_sync_cache(&self, account_id: &str) -> Result<(), MailError> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction().map_err(db_err)?;
        tx.execute(
            "DELETE FROM mail_messages_fts WHERE account_id = ?1",
            params![account_id],
        )
        .map_err(db_err)?;
        tx.execute(
            "DELETE FROM mail_messages WHERE account_id = ?1",
            params![account_id],
        )
        .map_err(db_err)?;
        tx.execute(
            "DELETE FROM mail_threads WHERE account_id = ?1",
            params![account_id],
        )
        .map_err(db_err)?;
        tx.execute(
            "DELETE FROM mail_sync_state WHERE account_id = ?1",
            params![account_id],
        )
        .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        Ok(())
    }

    pub fn existing_message_ids(
        &self,
        account_id: &str,
        message_ids: &[String],
    ) -> Result<HashSet<String>, MailError> {
        if message_ids.is_empty() {
            return Ok(HashSet::new());
        }
        let conn = self.lock_conn();
        let mut stmt = conn
            .prepare("SELECT 1 FROM mail_messages WHERE account_id = ?1 AND id = ?2")
            .map_err(db_err)?;
        let mut found = HashSet::new();
        for id in message_ids {
            let exists: Option<i64> = stmt
                .query_row(params![account_id, id], |row| row.get(0))
                .optional()
                .map_err(db_err)?;
            if exists.is_some() {
                found.insert(id.clone());
            }
        }
        Ok(found)
    }

    pub fn inbox_mailbox_ids(&self, account_id: &str) -> Result<HashSet<String>, MailError> {
        let conn = self.lock_conn();
        let mut stmt = conn
            .prepare(
                "SELECT id FROM mail_mailboxes
                 WHERE account_id = ?1 AND lower(COALESCE(role, '')) = 'inbox'",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![account_id], |row| row.get::<_, String>(0))
            .map_err(db_err)?
            .collect::<Result<HashSet<_>, _>>()
            .map_err(db_err)?;
        Ok(rows)
    }

    pub fn sent_mailbox_ids(&self, account_id: &str) -> Result<HashSet<String>, MailError> {
        let conn = self.lock_conn();
        let mut stmt = conn
            .prepare(
                "SELECT id FROM mail_mailboxes
                 WHERE account_id = ?1 AND lower(COALESCE(role, '')) = 'sent'",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![account_id], |row| row.get::<_, String>(0))
            .map_err(db_err)?
            .collect::<Result<HashSet<_>, _>>()
            .map_err(db_err)?;
        Ok(rows)
    }

    /// Loads up to `limit` most recent non-draft, non-junk messages residing
    /// in the account's `sent` mailbox(es), ordered newest-first.
    pub fn list_recent_sent_messages(
        &self,
        account_id: &str,
        limit: u32,
    ) -> Result<Vec<MailMessage>, MailError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let sent_ids = self.sent_mailbox_ids(account_id)?;
        if sent_ids.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.lock_conn();
        let mut stmt = conn
            .prepare(
                "SELECT id, account_id, thread_id, mailbox_ids_json,
                        from_json, to_json, cc_json, bcc_json, reply_to_json,
                        subject, received_at, sent_at, preview, text_body,
                        html_body_sanitized, has_remote_images, is_seen, is_flagged,
                        is_draft, smart_category, auth_results_json, list_unsubscribe,
                        message_id, in_reply_to_json, references_json, is_junk
                 FROM mail_messages
                 WHERE account_id = ?1 AND is_draft = 0 AND is_junk = 0
                 ORDER BY received_at DESC",
            )
            .map_err(db_err)?;

        let target = limit as usize;
        let mut out = Vec::with_capacity(target.min(150));
        let mut rows = stmt.query(params![account_id]).map_err(db_err)?;
        while let Some(row) = rows.next().map_err(db_err)? {
            let msg = read_message_row(row).map_err(db_err)??;
            if msg.mailbox_ids.iter().any(|id| sent_ids.contains(id)) {
                out.push(msg);
                if out.len() >= target {
                    break;
                }
            }
        }
        Ok(out)
    }
}

fn upsert_mailbox_tx(
    tx: &Transaction<'_>,
    account_id: &str,
    mb: &Mailbox,
) -> Result<(), MailError> {
    tx.execute(
        "INSERT INTO mail_mailboxes (
            id, account_id, name, parent_id, role, sort_order,
            total_emails, unread_emails, total_threads, unread_threads
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(account_id, id) DO UPDATE SET
            name = excluded.name,
            parent_id = excluded.parent_id,
            role = excluded.role,
            sort_order = excluded.sort_order,
            total_emails = excluded.total_emails,
            unread_emails = excluded.unread_emails,
            total_threads = excluded.total_threads,
            unread_threads = excluded.unread_threads",
        params![
            mb.id,
            account_id,
            mb.name,
            mb.parent_id,
            mb.role,
            mb.sort_order,
            mb.total_emails as i64,
            mb.unread_emails as i64,
            mb.total_threads as i64,
            mb.unread_threads as i64,
        ],
    )
    .map_err(db_err)?;
    Ok(())
}

pub(super) fn upsert_message_with_signals_tx(
    tx: &Transaction<'_>,
    account_id: &str,
    msg: &MailMessage,
    signals: Option<&ClassificationSignals>,
) -> Result<(), MailError> {
    let mailbox_ids_json = serde_json::to_string(&msg.mailbox_ids).map_err(db_err)?;
    let from_json = serde_json::to_string(&msg.from).map_err(db_err)?;
    let to_json = serde_json::to_string(&msg.to).map_err(db_err)?;
    let cc_json = serde_json::to_string(&msg.cc).map_err(db_err)?;
    let bcc_json = serde_json::to_string(&msg.bcc).map_err(db_err)?;
    let reply_to_json = serde_json::to_string(&msg.reply_to).map_err(db_err)?;
    let auth_results_json = msg
        .auth_results
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(db_err)?;
    let headers_json = match signals {
        Some(sig) => serde_json::to_string(sig).map_err(db_err)?,
        None => "{}".to_string(),
    };
    let in_reply_to_json = serde_json::to_string(&msg.in_reply_to).map_err(db_err)?;
    let references_json = serde_json::to_string(&msg.references).map_err(db_err)?;

    tx.execute(
        "INSERT INTO mail_messages (
            id, account_id, thread_id, mailbox_ids_json,
            from_json, to_json, cc_json, bcc_json, reply_to_json,
            subject, received_at, sent_at, preview, text_body, html_body_sanitized,
            has_remote_images, is_seen, is_flagged, is_draft, smart_category,
            auth_results_json, list_unsubscribe, headers_json,
            message_id, in_reply_to_json, references_json, is_junk
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
            ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27
         )
         ON CONFLICT(account_id, id) DO UPDATE SET
            thread_id = excluded.thread_id,
            mailbox_ids_json = excluded.mailbox_ids_json,
            from_json = excluded.from_json,
            to_json = excluded.to_json,
            cc_json = excluded.cc_json,
            bcc_json = excluded.bcc_json,
            reply_to_json = excluded.reply_to_json,
            subject = excluded.subject,
            received_at = excluded.received_at,
            sent_at = excluded.sent_at,
            preview = excluded.preview,
            text_body = excluded.text_body,
            html_body_sanitized = excluded.html_body_sanitized,
            has_remote_images = excluded.has_remote_images,
            is_seen = excluded.is_seen,
            is_flagged = excluded.is_flagged,
            is_draft = excluded.is_draft,
            smart_category = excluded.smart_category,
            auth_results_json = excluded.auth_results_json,
            list_unsubscribe = excluded.list_unsubscribe,
            headers_json = CASE
                WHEN excluded.headers_json != '{}' THEN excluded.headers_json
                ELSE mail_messages.headers_json
            END,
            message_id = excluded.message_id,
            in_reply_to_json = excluded.in_reply_to_json,
            references_json = excluded.references_json,
            is_junk = excluded.is_junk",
        params![
            msg.id,
            account_id,
            msg.thread_id,
            mailbox_ids_json,
            from_json,
            to_json,
            cc_json,
            bcc_json,
            reply_to_json,
            msg.subject,
            msg.received_at,
            msg.sent_at,
            msg.preview,
            msg.text_body,
            msg.html_body_sanitized,
            i64::from(msg.has_remote_images),
            i64::from(msg.is_seen),
            i64::from(msg.is_flagged),
            i64::from(msg.is_draft),
            smart_category_to_str(msg.smart_category),
            auth_results_json,
            msg.list_unsubscribe,
            headers_json,
            msg.message_id,
            in_reply_to_json,
            references_json,
            i64::from(msg.is_junk),
        ],
    )
    .map_err(db_err)?;

    tx.execute(
        "DELETE FROM mail_attachments WHERE account_id = ?1 AND message_id = ?2",
        params![account_id, msg.id],
    )
    .map_err(db_err)?;
    for att in &msg.attachments {
        tx.execute(
            "INSERT OR REPLACE INTO mail_attachments (
                account_id, message_id, blob_id, part_id, name, mime_type, size, cid, is_inline
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                account_id,
                msg.id,
                att.blob_id,
                att.part_id.as_deref().unwrap_or(""),
                att.name,
                att.mime_type,
                att.size as i64,
                att.cid,
                i64::from(att.is_inline),
            ],
        )
        .map_err(db_err)?;
    }

    tx.execute(
        "DELETE FROM mail_messages_fts WHERE account_id = ?1 AND message_id = ?2",
        params![account_id, msg.id],
    )
    .map_err(db_err)?;
    let sender_text = msg
        .from
        .iter()
        .map(|a| match &a.name {
            Some(name) if !name.is_empty() => format!("{name} {}", a.email),
            _ => a.email.clone(),
        })
        .collect::<Vec<_>>()
        .join(", ");
    let extracted_html: Option<String> =
        if msg.text_body.as_deref().is_none_or(|t| t.trim().is_empty()) {
            msg.html_body_sanitized
                .as_deref()
                .filter(|h| !h.trim().is_empty())
                .map(|html| dom_query::Document::fragment(html).text().to_string())
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
        } else {
            None
        };
    let body_text = msg
        .text_body
        .as_deref()
        .filter(|t| !t.trim().is_empty())
        .or(extracted_html.as_deref())
        .unwrap_or(msg.preview.as_str());
    tx.execute(
        "INSERT INTO mail_messages_fts (
            account_id, message_id, thread_id, subject, sender, text_body
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            account_id,
            msg.id,
            msg.thread_id,
            msg.subject,
            sender_text,
            body_text,
        ],
    )
    .map_err(db_err)?;
    Ok(())
}
