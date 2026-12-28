//! Storage layer for Smart Views, Learned Classification Rules, and Thread Reminders.

use std::collections::{BTreeSet, HashSet};

use rusqlite::{params, Connection, OptionalExtension, Transaction};

use crate::mail::classify::{classify_with_rules, ClassificationSignals};
use crate::mail::db::rows::read_thread_row;
use crate::mail::db::search_query::{parse_mail_query_branches, ParsedMailQuery};
use crate::mail::db::threads::rebuild_thread_summary_tx;
use crate::mail::db::{db_err, now_ms, smart_category_from_str, smart_category_to_str, MailDb};
use crate::mail::error::MailError;
use crate::mail::smart_views::{
    ClassificationRule, ClassificationRuleInput, SmartView, SmartViewInput, SmartViewThreadItem,
    SmartViewWithCount, ThreadReminderInfo,
};
use crate::mail::types::{EmailAddress, MailThreadSummary, SmartCategory};

const MS_PER_DAY: i64 = 86_400_000;

/// Built-in Smart View definitions seeded idempotently on DB initialization.
const BUILTIN_VIEWS: &[(&str, &str, &str, &str, i64)] = &[
    (
        "builtin:reminders",
        "Reminders",
        "bell",
        "needs:action OR is:waiting",
        0,
    ),
    (
        "builtin:notifications",
        "Notifications",
        "bell-ring",
        "in:inbox category:notifications",
        1,
    ),
    (
        "builtin:newsletters",
        "Newsletters",
        "newspaper",
        "in:inbox category:newsletters",
        2,
    ),
    (
        "builtin:invitations",
        "Invitations",
        "calendar",
        "in:inbox category:invitations",
        3,
    ),
];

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

pub(super) fn seed_builtin_smart_views(conn: &Connection) -> Result<(), MailError> {
    let ts = now_ms();
    for (id, name, icon, query, sort_order) in BUILTIN_VIEWS {
        conn.execute(
            "INSERT OR IGNORE INTO mail_smart_views (
                id, account_id, name, icon, query, sort_order, is_builtin, is_hidden, created_at_ms
             ) VALUES (?1, NULL, ?2, ?3, ?4, ?5, 1, 0, ?6)",
            params![id, name, icon, query, sort_order, ts],
        )
        .map_err(db_err)?;
    }
    Ok(())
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

fn read_smart_view_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SmartView> {
    Ok(SmartView {
        id: row.get(0)?,
        account_id: row.get(1)?,
        name: row.get(2)?,
        icon: row.get(3)?,
        query: row.get(4)?,
        sort_order: row.get(5)?,
        is_builtin: row.get::<_, i64>(6)? != 0,
        is_hidden: row.get::<_, i64>(7)? != 0,
        created_at_ms: row.get(8)?,
    })
}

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

fn build_branch_predicate(
    conn: &Connection,
    account_id: &str,
    branch: &ParsedMailQuery,
    now_ms: i64,
    values: &mut Vec<rusqlite::types::Value>,
) -> Result<String, MailError> {
    let mut clauses: Vec<String> = Vec::new();

    for target in &branch.in_mailboxes {
        let alt_role = match target.as_str() {
            "spam" => "junk",
            "junk" => "spam",
            other => other,
        };
        let mut mb_stmt = conn
            .prepare(
                "SELECT id FROM mail_mailboxes
                 WHERE account_id = ?1
                   AND (LOWER(name) = ?2
                        OR LOWER(COALESCE(role, '')) = ?2
                        OR LOWER(COALESCE(role, '')) = ?3)",
            )
            .map_err(db_err)?;
        let ids: Vec<String> = mb_stmt
            .query_map(params![account_id, target, alt_role], |r| {
                r.get::<_, String>(0)
            })
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        if ids.is_empty() {
            return Ok("0".to_string());
        }
        let mut placeholders = Vec::with_capacity(ids.len());
        for id in ids {
            values.push(rusqlite::types::Value::Text(id));
            placeholders.push(format!("?{}", values.len()));
        }
        clauses.push(format!(
            "EXISTS (SELECT 1 FROM json_each(t.mailbox_ids_json) WHERE value IN ({}))",
            placeholders.join(", ")
        ));
    }

    if branch.in_mailboxes.is_empty() && !branch.needs_action && branch.waiting_days.is_none() {
        clauses.push(
            "NOT EXISTS (
                SELECT 1 FROM json_each(t.mailbox_ids_json) je
                JOIN mail_mailboxes m ON m.account_id = t.account_id AND m.id = je.value
                WHERE LOWER(COALESCE(m.role, '')) IN ('trash', 'junk', 'spam')
             )"
            .to_string(),
        );
    }

    if !branch.categories.is_empty() {
        let mut placeholders = Vec::with_capacity(branch.categories.len());
        for cat in &branch.categories {
            values.push(rusqlite::types::Value::Text(
                smart_category_to_str(*cat).to_string(),
            ));
            placeholders.push(format!("?{}", values.len()));
        }
        clauses.push(format!("t.smart_category IN ({})", placeholders.join(", ")));
    }

    if !branch.exclude_categories.is_empty() {
        let mut placeholders = Vec::with_capacity(branch.exclude_categories.len());
        for cat in &branch.exclude_categories {
            values.push(rusqlite::types::Value::Text(
                smart_category_to_str(*cat).to_string(),
            ));
            placeholders.push(format!("?{}", values.len()));
        }
        clauses.push(format!(
            "t.smart_category NOT IN ({})",
            placeholders.join(", ")
        ));
    }

    for to_term in &branch.to_terms {
        values.push(rusqlite::types::Value::Text(format!("%{to_term}%")));
        let idx = values.len();
        clauses.push(format!(
            "EXISTS (
                SELECT 1 FROM mail_messages m
                WHERE m.account_id = t.account_id AND m.thread_id = t.id
                  AND LOWER(m.to_json) LIKE ?{idx}
             )"
        ));
    }

    for domain in &branch.domains {
        values.push(rusqlite::types::Value::Text(format!("%@{domain}")));
        let idx = values.len();
        clauses.push(format!(
            "EXISTS (
                SELECT 1 FROM json_each(t.participants_json) je
                WHERE LOWER(json_extract(je.value, '$.email')) LIKE ?{idx}
             )"
        ));
    }

    if branch.needs_action {
        clauses.push(
            "EXISTS (
                SELECT 1 FROM mail_thread_reminders r
                WHERE r.account_id = t.account_id
                  AND r.thread_id = t.id
                  AND r.kind = 'needs_action'
                  AND r.dismissed_at_ms IS NULL
             )"
            .to_string(),
        );
    }

    if let Some(days) = branch.waiting_days {
        let cutoff = now_ms.saturating_sub(i64::from(days) * MS_PER_DAY);
        values.push(rusqlite::types::Value::Integer(cutoff));
        let idx = values.len();
        clauses.push(format!(
            "EXISTS (
                SELECT 1 FROM mail_thread_reminders r
                WHERE r.account_id = t.account_id
                  AND r.thread_id = t.id
                  AND r.kind = 'waiting_for_reply'
                  AND r.dismissed_at_ms IS NULL
                  AND r.updated_at_ms <= ?{idx}
             )"
        ));
    }

    if branch.is_unread == Some(true) {
        clauses.push("t.unread_count > 0".to_string());
    } else if branch.is_unread == Some(false) {
        clauses.push("t.unread_count = 0".to_string());
    }

    if branch.has_attachment {
        clauses.push("t.has_attachments != 0".to_string());
    }

    if branch.is_starred {
        clauses.push("t.is_flagged != 0".to_string());
    }

    if let Some(after_ms) = branch.after_ms {
        values.push(rusqlite::types::Value::Integer(after_ms));
        clauses.push(format!("t.last_received_at >= ?{}", values.len()));
    }

    if let Some(before_ms) = branch.before_ms {
        values.push(rusqlite::types::Value::Integer(before_ms));
        clauses.push(format!("t.last_received_at < ?{}", values.len()));
    }

    if let Some(fts_match) = &branch.fts_match {
        values.push(rusqlite::types::Value::Text(fts_match.clone()));
        let idx = values.len();
        clauses.push(format!(
            "EXISTS (
                SELECT 1 FROM mail_messages_fts
                WHERE account_id = ?1 AND thread_id = t.id AND mail_messages_fts MATCH ?{idx}
             )"
        ));
    }

    if let Some(fts_exclude) = &branch.fts_exclude {
        values.push(rusqlite::types::Value::Text(fts_exclude.clone()));
        let idx = values.len();
        clauses.push(format!(
            "NOT EXISTS (
                SELECT 1 FROM mail_messages_fts
                WHERE account_id = ?1 AND thread_id = t.id AND mail_messages_fts MATCH ?{idx}
             )"
        ));
    }

    if clauses.is_empty() {
        Ok("1".to_string())
    } else {
        Ok(format!("({})", clauses.join(" AND ")))
    }
}

fn build_branches_where(
    conn: &Connection,
    account_id: &str,
    branches: &[ParsedMailQuery],
    now_ms: i64,
    values: &mut Vec<rusqlite::types::Value>,
) -> Result<Option<String>, MailError> {
    if branches.is_empty() {
        return Ok(None);
    }
    let mut parts = Vec::with_capacity(branches.len());
    for branch in branches {
        parts.push(build_branch_predicate(
            conn, account_id, branch, now_ms, values,
        )?);
    }
    Ok(Some(format!("({})", parts.join(" OR "))))
}

fn is_reminder_query(branches: &[ParsedMailQuery]) -> bool {
    branches
        .iter()
        .any(|b| b.needs_action || b.waiting_days.is_some())
}

impl MailDb {
    pub fn list_smart_views(&self, account_id: &str) -> Result<Vec<SmartView>, MailError> {
        let conn = self.lock_conn();
        let mut stmt = conn
            .prepare(
                "SELECT id, account_id, name, icon, query, sort_order,
                        is_builtin, is_hidden, created_at_ms
                 FROM mail_smart_views
                 WHERE is_hidden = 0
                   AND (account_id IS NULL OR account_id = ?1)
                 ORDER BY sort_order ASC, created_at_ms ASC, id ASC",
            )
            .map_err(db_err)?;
        let views = stmt
            .query_map(params![account_id], read_smart_view_row)
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        Ok(views)
    }

    pub fn get_smart_view(&self, view_id: &str) -> Result<Option<SmartView>, MailError> {
        let conn = self.lock_conn();
        conn.query_row(
            "SELECT id, account_id, name, icon, query, sort_order,
                    is_builtin, is_hidden, created_at_ms
             FROM mail_smart_views
             WHERE id = ?1",
            params![view_id],
            read_smart_view_row,
        )
        .optional()
        .map_err(db_err)
    }

    pub fn save_smart_view(&self, input: &SmartViewInput) -> Result<SmartView, MailError> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(MailError::InvalidInput(
                "Smart View name cannot be empty".into(),
            ));
        }
        let query = input.query.trim();
        if query.is_empty() {
            return Err(MailError::InvalidInput(
                "Smart View query cannot be empty".into(),
            ));
        }
        let icon = if input.icon.trim().is_empty() {
            "sparkles"
        } else {
            input.icon.trim()
        };

        let conn = self.lock_conn();
        let id = input
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("sv_{}", uuid::Uuid::new_v4().simple()));

        let existing = conn
            .query_row(
                "SELECT sort_order, is_builtin, is_hidden, created_at_ms
                 FROM mail_smart_views WHERE id = ?1",
                params![&id],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)? != 0,
                        r.get::<_, i64>(2)? != 0,
                        r.get::<_, i64>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(db_err)?;

        let (sort_order, is_builtin, is_hidden, created_at_ms) = match existing {
            Some((old_order, builtin, old_hidden, old_created)) => (
                input.sort_order.unwrap_or(old_order),
                builtin,
                input.is_hidden.unwrap_or(old_hidden),
                old_created,
            ),
            None => {
                let next_order: i64 = conn
                    .query_row(
                        "SELECT COALESCE(MAX(sort_order), 3) + 1 FROM mail_smart_views",
                        [],
                        |r| r.get(0),
                    )
                    .map_err(db_err)?;
                (
                    input.sort_order.unwrap_or(next_order),
                    false,
                    input.is_hidden.unwrap_or(false),
                    now_ms(),
                )
            }
        };

        conn.execute(
            "INSERT INTO mail_smart_views (
                id, account_id, name, icon, query, sort_order, is_builtin, is_hidden, created_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                account_id = excluded.account_id,
                name = excluded.name,
                icon = excluded.icon,
                query = excluded.query,
                sort_order = excluded.sort_order,
                is_hidden = excluded.is_hidden",
            params![
                &id,
                &input.account_id,
                name,
                icon,
                query,
                sort_order,
                i64::from(is_builtin),
                i64::from(is_hidden),
                created_at_ms,
            ],
        )
        .map_err(db_err)?;

        Ok(SmartView {
            id,
            account_id: input.account_id.clone(),
            name: name.to_string(),
            icon: icon.to_string(),
            query: query.to_string(),
            sort_order,
            is_builtin,
            is_hidden,
            created_at_ms,
        })
    }

    pub fn delete_smart_view(&self, view_id: &str) -> Result<bool, MailError> {
        let conn = self.lock_conn();
        let is_builtin: Option<i64> = conn
            .query_row(
                "SELECT is_builtin FROM mail_smart_views WHERE id = ?1",
                params![view_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)?;
        let Some(builtin) = is_builtin else {
            return Ok(false);
        };
        let affected = if builtin != 0 {
            conn.execute(
                "UPDATE mail_smart_views SET is_hidden = 1 WHERE id = ?1",
                params![view_id],
            )
            .map_err(db_err)?
        } else {
            conn.execute(
                "DELETE FROM mail_smart_views WHERE id = ?1",
                params![view_id],
            )
            .map_err(db_err)?
        };
        Ok(affected > 0)
    }

    pub fn list_smart_views_with_counts(
        &self,
        account_id: &str,
        now_ms: i64,
    ) -> Result<Vec<SmartViewWithCount>, MailError> {
        let views = self.list_smart_views(account_id)?;
        let conn = self.lock_conn();
        let mut out = Vec::with_capacity(views.len());
        for view in views {
            let branches = parse_mail_query_branches(&view.query);
            let mut values = vec![rusqlite::types::Value::Text(account_id.to_string())];
            let badge_count =
                match build_branches_where(&conn, account_id, &branches, now_ms, &mut values)? {
                    None => 0,
                    Some(where_expr) => {
                        // Reminders badge counts total active items (waiting sent threads
                        // are already read); category/folder views count unread threads.
                        let unread_clause = if is_reminder_query(&branches) {
                            ""
                        } else {
                            " AND t.unread_count > 0"
                        };
                        let sql = format!(
                            "SELECT COUNT(*) FROM mail_threads t
                         WHERE t.account_id = ?1 AND {where_expr}{unread_clause}"
                        );
                        let count: i64 = conn
                            .query_row(&sql, rusqlite::params_from_iter(values.iter()), |r| {
                                r.get(0)
                            })
                            .map_err(db_err)?;
                        u32::try_from(count).unwrap_or(u32::MAX)
                    }
                };
            out.push(SmartViewWithCount { view, badge_count });
        }
        Ok(out)
    }

    pub fn list_smart_view_threads(
        &self,
        account_id: &str,
        view_id: &str,
        limit: u32,
        offset: u32,
        now_ms: i64,
    ) -> Result<Vec<SmartViewThreadItem>, MailError> {
        let Some(view) = self.get_smart_view(view_id)? else {
            return Err(MailError::NotFound(format!(
                "smart view `{view_id}` not found"
            )));
        };
        let branches = parse_mail_query_branches(&view.query);
        let conn = self.lock_conn();
        let mut values = vec![rusqlite::types::Value::Text(account_id.to_string())];
        let Some(where_expr) =
            build_branches_where(&conn, account_id, &branches, now_ms, &mut values)?
        else {
            return Ok(Vec::new());
        };

        values.push(rusqlite::types::Value::Integer(i64::from(limit)));
        let limit_idx = values.len();
        values.push(rusqlite::types::Value::Integer(i64::from(offset)));
        let offset_idx = values.len();

        let sql = format!(
            "SELECT t.id, t.account_id, t.subject, t.snippet, t.participants_json,
                    t.last_received_at, t.message_count, t.unread_count,
                    t.is_flagged, t.has_attachments, t.smart_category, t.mailbox_ids_json
             FROM mail_threads t
             WHERE t.account_id = ?1 AND {where_expr}
             ORDER BY t.last_received_at DESC, t.id ASC
             LIMIT ?{limit_idx} OFFSET ?{offset_idx}"
        );

        let mut stmt = conn.prepare(&sql).map_err(db_err)?;
        let raw_rows = stmt
            .query_map(rusqlite::params_from_iter(values.iter()), read_thread_row)
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;

        let mut rem_stmt = conn
            .prepare(
                "SELECT kind, summary, due_at_ms, last_message_id, updated_at_ms
                 FROM mail_thread_reminders
                 WHERE account_id = ?1 AND thread_id = ?2 AND dismissed_at_ms IS NULL",
            )
            .map_err(db_err)?;

        let mut items = Vec::with_capacity(raw_rows.len());
        for parsed in raw_rows {
            let thread = parsed?;
            let reminder = rem_stmt
                .query_row(params![account_id, &thread.id], |r| {
                    let kind: String = r.get(0)?;
                    let updated_at_ms: i64 = r.get(4)?;
                    let waiting_days = if kind == "waiting_for_reply" {
                        Some(((now_ms.saturating_sub(updated_at_ms)).max(0) / MS_PER_DAY) as u32)
                    } else {
                        None
                    };
                    Ok(ThreadReminderInfo {
                        kind,
                        summary: r.get(1)?,
                        due_at_ms: r.get(2)?,
                        last_message_id: r.get(3)?,
                        updated_at_ms,
                        waiting_days,
                    })
                })
                .optional()
                .map_err(db_err)?;
            items.push(SmartViewThreadItem { thread, reminder });
        }
        Ok(items)
    }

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
            "sender_email" | "sender_domain" | "list_id" | "subject_contains" | "query"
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
    /// current rule set + persisted `headers_json` signals and rebuilds any
    /// thread whose category changed. Returns the number of updated messages.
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

        let mut affected_threads = BTreeSet::new();
        let mut updated_count = 0usize;
        for row in rows {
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
                affected_threads.insert(row.thread_id);
                updated_count += 1;
            }
        }

        for thread_id in &affected_threads {
            rebuild_thread_summary_tx(&tx, account_id, thread_id)?;
        }
        tx.commit().map_err(db_err)?;
        Ok(updated_count)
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
}
