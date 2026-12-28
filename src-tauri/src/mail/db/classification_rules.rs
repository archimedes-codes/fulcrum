//! Storage layer for Learned Classification Rules, thread category overrides,
//! and offline rule re-evaluation against persisted `headers_json` signals.

use std::collections::{BTreeSet, HashMap, HashSet};

use rusqlite::{params, OptionalExtension};

use crate::mail::classify::{classify_with_rules, ClassificationSignals};
use crate::mail::db::rows::read_thread_row;
use crate::mail::db::threads::rebuild_thread_summary_tx;
use crate::mail::db::{db_err, now_ms, smart_category_from_str, smart_category_to_str, MailDb};
use crate::mail::error::MailError;
use crate::mail::smart_views::{
    ClassificationRule, ClassificationRuleInput, UncoveredSenderCandidate,
};
use crate::mail::types::{EmailAddress, MailThreadSummary, SmartCategory};

fn read_rule_row(
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<Result<ClassificationRule, MailError>> {
    let cat_str: String = row.get(4)?;
    let target_category = match smart_category_from_str(&cat_str) {
        Ok(c) => c,
        Err(e) => return Ok(Err(e)),
    };
    Ok(Ok(ClassificationRule {
        id: row.get(0)?,
        account_id: row.get(1)?,
        match_type: row.get(2)?,
        match_value: row.get(3)?,
        target_category,
        source: row.get(5)?,
        reason: row.get(6)?,
        enabled: row.get::<_, i64>(7)? != 0,
        created_at_ms: row.get(8)?,
        last_matched_at_ms: row.get(9)?,
    }))
}

impl MailDb {
    pub fn list_classification_rules(
        &self,
        account_id: Option<&str>,
    ) -> Result<Vec<ClassificationRule>, MailError> {
        let conn = self.lock_conn();
        let mut stmt = conn
            .prepare(
                "SELECT id, account_id, match_type, match_value, target_category,
                        source, reason, enabled, created_at_ms, last_matched_at_ms
                 FROM mail_classification_rules
                 WHERE (?1 IS NULL OR account_id IS NULL OR account_id = ?1)
                 ORDER BY created_at_ms DESC, id ASC",
            )
            .map_err(db_err)?;
        let raw_rows = stmt
            .query_map(params![account_id], read_rule_row)
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        let mut out = Vec::with_capacity(raw_rows.len());
        for row in raw_rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn save_classification_rule(
        &self,
        input: &ClassificationRuleInput,
    ) -> Result<ClassificationRule, MailError> {
        let match_type = input.match_type.trim();
        if !matches!(
            match_type,
            "sender_email" | "sender_domain" | "list_id" | "subject_contains"
        ) {
            return Err(MailError::InvalidInput(format!(
                "unsupported rule match_type `{match_type}`"
            )));
        }
        let raw_val = input.match_value.trim().to_ascii_lowercase();
        let match_value = if match_type == "sender_domain" {
            raw_val
                .strip_prefix("*@")
                .or_else(|| raw_val.strip_prefix('@'))
                .unwrap_or(&raw_val)
                .to_string()
        } else {
            raw_val
        };
        if match_value.is_empty() {
            return Err(MailError::InvalidInput(
                "rule match_value cannot be empty".into(),
            ));
        }

        let source = input
            .source
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("user")
            .to_string();
        let enabled = input.enabled.unwrap_or(true);
        let id = input
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("rule_{}", uuid::Uuid::new_v4().simple()));
        let created_at_ms = now_ms();

        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO mail_classification_rules (
                id, account_id, match_type, match_value, target_category,
                source, reason, enabled, created_at_ms, last_matched_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL)
             ON CONFLICT(id) DO UPDATE SET
                account_id = excluded.account_id,
                match_type = excluded.match_type,
                match_value = excluded.match_value,
                target_category = excluded.target_category,
                source = excluded.source,
                reason = excluded.reason,
                enabled = excluded.enabled",
            params![
                &id,
                &input.account_id,
                match_type,
                &match_value,
                smart_category_to_str(input.target_category),
                &source,
                &input.reason,
                i64::from(enabled),
                created_at_ms,
            ],
        )
        .map_err(db_err)?;

        Ok(ClassificationRule {
            id,
            account_id: input.account_id.clone(),
            match_type: match_type.to_string(),
            match_value,
            target_category: input.target_category,
            source,
            reason: input.reason.clone(),
            enabled,
            created_at_ms,
            last_matched_at_ms: None,
        })
    }

    pub fn delete_classification_rule(&self, rule_id: &str) -> Result<bool, MailError> {
        let conn = self.lock_conn();
        let affected = conn
            .execute(
                "DELETE FROM mail_classification_rules WHERE id = ?1",
                params![rule_id],
            )
            .map_err(db_err)?;
        Ok(affected > 0)
    }

    /// Manually overrides a thread's `smart_category` and rebuilds its summary
    /// and reminder state immediately.
    pub fn reclassify_thread(
        &self,
        account_id: &str,
        thread_id: &str,
        category: SmartCategory,
    ) -> Result<MailThreadSummary, MailError> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction().map_err(db_err)?;
        let cat_str = smart_category_to_str(category);
        let updated = tx
            .execute(
                "UPDATE mail_threads
                 SET smart_category_override = ?3, smart_category = ?3
                 WHERE account_id = ?1 AND id = ?2",
                params![account_id, thread_id, cat_str],
            )
            .map_err(db_err)?;
        if updated == 0 {
            return Err(MailError::NotFound(format!(
                "thread `{thread_id}` not found"
            )));
        }
        rebuild_thread_summary_tx(&tx, account_id, thread_id)?;
        let summary = tx
            .query_row(
                "SELECT id, account_id, subject, snippet, participants_json,
                        last_received_at, message_count, unread_count,
                        is_flagged, has_attachments, smart_category, mailbox_ids_json
                 FROM mail_threads
                 WHERE account_id = ?1 AND id = ?2",
                params![account_id, thread_id],
                read_thread_row,
            )
            .map_err(db_err)??;
        tx.commit().map_err(db_err)?;
        Ok(summary)
    }

    /// Re-evaluates all locally stored messages for `account_id` against the
    /// current rule set + persisted `headers_json` signals and rebuilds all
    /// thread summaries and reminders for the account so legacy rollups and
    /// `mail_thread_reminders` are always repaired. Returns the number of
    /// messages whose category changed.
    pub fn reapply_classification_rules(&self, account_id: &str) -> Result<usize, MailError> {
        let rules = self.list_classification_rules(Some(account_id))?;
        let mut conn = self.lock_conn();
        let tx = conn.transaction().map_err(db_err)?;

        struct ReapplyMessageRow {
            id: String,
            thread_id: String,
            from_json: String,
            subject: String,
            old_cat: String,
            list_unsub: Option<String>,
            headers_json: String,
        }

        let rows: Vec<ReapplyMessageRow> = {
            let mut stmt = tx
                .prepare(
                    "SELECT id, thread_id, from_json, subject, smart_category,
                            list_unsubscribe, headers_json
                     FROM mail_messages
                     WHERE account_id = ?1",
                )
                .map_err(db_err)?;
            let collected = stmt
                .query_map(params![account_id], |r| {
                    Ok(ReapplyMessageRow {
                        id: r.get(0)?,
                        thread_id: r.get(1)?,
                        from_json: r.get(2)?,
                        subject: r.get(3)?,
                        old_cat: r.get(4)?,
                        list_unsub: r.get(5)?,
                        headers_json: r.get(6)?,
                    })
                })
                .map_err(db_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_err)?;
            collected
        };

        let mut all_threads = BTreeSet::new();
        let mut updated_count = 0usize;
        for row in rows {
            all_threads.insert(row.thread_id.clone());
            let from_addrs: Vec<EmailAddress> =
                serde_json::from_str(&row.from_json).unwrap_or_default();
            let from_email = from_addrs.first().map(|a| a.email.as_str()).unwrap_or("");
            let signals: ClassificationSignals =
                serde_json::from_str(&row.headers_json).unwrap_or_default();
            let headers = signals.to_headers(row.list_unsub.as_deref());
            let (new_cat, _) = classify_with_rules(
                from_email,
                &row.subject,
                &headers,
                signals.has_calendar_part,
                &rules,
            );
            let new_cat_str = smart_category_to_str(new_cat);
            if new_cat_str != row.old_cat {
                tx.execute(
                    "UPDATE mail_messages SET smart_category = ?3
                     WHERE account_id = ?1 AND id = ?2",
                    params![account_id, &row.id, new_cat_str],
                )
                .map_err(db_err)?;
                updated_count += 1;
            }
        }

        for thread_id in &all_threads {
            rebuild_thread_summary_tx(&tx, account_id, thread_id)?;
        }
        tx.commit().map_err(db_err)?;
        Ok(updated_count)
    }

    /// Groups recent Inbox messages not matched by any enabled Layer 1 rule by
    /// normalized sender email, returning display name, email, domain, count,
    /// sample subject, and short snippet for Inbox Audit rule proposals.
    pub fn list_uncovered_recent_inbox_senders(
        &self,
        account_id: &str,
        limit: usize,
    ) -> Result<Vec<UncoveredSenderCandidate>, MailError> {
        let rules = self.list_classification_rules(Some(account_id))?;
        let conn = self.lock_conn();

        let mut own_emails: HashSet<String> = HashSet::new();
        if let Some(acc_email) = conn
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
                own_emails.insert(norm);
            }
        }
        {
            let mut id_stmt = conn
                .prepare("SELECT email FROM mail_identities WHERE account_id = ?1")
                .map_err(db_err)?;
            let id_rows = id_stmt
                .query_map(params![account_id], |r| r.get::<_, String>(0))
                .map_err(db_err)?;
            for row in id_rows {
                let norm = row.map_err(db_err)?.trim().to_ascii_lowercase();
                if !norm.is_empty() {
                    own_emails.insert(norm);
                }
            }
        }

        let mut stmt = conn
            .prepare(
                "SELECT m.from_json, m.subject, m.preview, m.smart_category,
                        m.list_unsubscribe, m.headers_json
                 FROM mail_messages m
                 WHERE m.account_id = ?1
                   AND m.is_draft = 0
                   AND m.is_junk = 0
                   AND EXISTS (
                       SELECT 1 FROM json_each(m.mailbox_ids_json) je
                       JOIN mail_mailboxes mb
                         ON mb.account_id = m.account_id AND mb.id = je.value
                       WHERE LOWER(COALESCE(mb.role, '')) = 'inbox'
                   )
                 ORDER BY m.received_at DESC
                 LIMIT 250",
            )
            .map_err(db_err)?;

        struct RawInboxRow {
            from_json: String,
            subject: String,
            preview: String,
            smart_category: String,
            list_unsub: Option<String>,
            headers_json: String,
        }

        let rows = stmt
            .query_map(params![account_id], |r| {
                Ok(RawInboxRow {
                    from_json: r.get(0)?,
                    subject: r.get(1)?,
                    preview: r.get(2)?,
                    smart_category: r.get(3)?,
                    list_unsub: r.get(4)?,
                    headers_json: r.get(5)?,
                })
            })
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;

        let mut by_sender: HashMap<String, UncoveredSenderCandidate> = HashMap::new();
        for row in rows {
            let from_addrs: Vec<EmailAddress> =
                serde_json::from_str(&row.from_json).unwrap_or_default();
            let Some(first) = from_addrs.first() else {
                continue;
            };
            let email = first.email.trim().to_ascii_lowercase();
            if email.is_empty() || own_emails.contains(&email) {
                continue;
            }
            let Some((_, domain)) = email.rsplit_once('@') else {
                continue;
            };
            let signals: ClassificationSignals =
                serde_json::from_str(&row.headers_json).unwrap_or_default();
            let headers = signals.to_headers(row.list_unsub.as_deref());
            let (_, matched_rule) = classify_with_rules(
                &email,
                &row.subject,
                &headers,
                signals.has_calendar_part,
                &rules,
            );
            if matched_rule.is_some() {
                continue;
            }
            let current_category =
                smart_category_from_str(&row.smart_category).unwrap_or(SmartCategory::People);
            let entry =
                by_sender
                    .entry(email.clone())
                    .or_insert_with(|| UncoveredSenderCandidate {
                        sender_email: email.clone(),
                        sender_name: first
                            .name
                            .as_deref()
                            .map(str::trim)
                            .filter(|n| !n.is_empty())
                            .map(str::to_string),
                        sender_domain: domain.to_string(),
                        message_count: 0,
                        sample_subject: row.subject.clone(),
                        sample_snippet: row.preview.chars().take(180).collect(),
                        current_category,
                    });
            entry.message_count = entry.message_count.saturating_add(1);
        }

        let mut list: Vec<UncoveredSenderCandidate> = by_sender.into_values().collect();
        list.sort_by(|a, b| {
            b.message_count
                .cmp(&a.message_count)
                .then_with(|| a.sender_email.cmp(&b.sender_email))
        });
        list.truncate(limit);
        Ok(list)
    }
}
