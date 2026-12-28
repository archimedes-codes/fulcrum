//! Storage layer for Smart Views CRUD, built-in view seeding, badge counts,
//! and paginated SQL query evaluation.

use rusqlite::{params, Connection, OptionalExtension};

use crate::mail::db::reminders::effective_waiting_reminder_days;
use crate::mail::db::rows::read_thread_row;
use crate::mail::db::search_query::{
    parse_mail_query_branches_with_default_waiting, ParsedMailQuery,
};
use crate::mail::db::{db_err, now_ms, smart_category_to_str, MailDb};
use crate::mail::error::MailError;
use crate::mail::smart_views::{
    SmartView, SmartViewInput, SmartViewQueryPreview, SmartViewThreadItem, SmartViewWithCount,
    ThreadReminderInfo,
};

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

pub(super) fn build_branch_predicate(
    conn: &Connection,
    account_id: &str,
    branch: &ParsedMailQuery,
    now_ms: i64,
    include_fts_match: bool,
    exclude_trash_and_spam: bool,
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

    if exclude_trash_and_spam
        && branch.in_mailboxes.is_empty()
        && !branch.needs_action
        && branch.waiting_days.is_none()
    {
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
             ) AND NOT EXISTS (
                SELECT 1 FROM mail_snoozes s
                WHERE s.account_id = t.account_id
                  AND s.thread_id = t.id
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
             ) AND NOT EXISTS (
                SELECT 1 FROM mail_snoozes s
                WHERE s.account_id = t.account_id
                  AND s.thread_id = t.id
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

    if include_fts_match {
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

pub(super) fn build_branches_where(
    conn: &Connection,
    account_id: &str,
    branches: &[ParsedMailQuery],
    now_ms: i64,
    exclude_trash_and_spam: bool,
    values: &mut Vec<rusqlite::types::Value>,
) -> Result<Option<String>, MailError> {
    if branches.is_empty() {
        return Ok(None);
    }
    let mut parts = Vec::with_capacity(branches.len());
    for branch in branches {
        parts.push(build_branch_predicate(
            conn,
            account_id,
            branch,
            now_ms,
            true,
            exclude_trash_and_spam,
            values,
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
        self.list_smart_views_filtered(account_id, false)
    }

    pub fn list_smart_views_filtered(
        &self,
        account_id: &str,
        include_hidden: bool,
    ) -> Result<Vec<SmartView>, MailError> {
        let conn = self.lock_conn();
        let sql = if include_hidden {
            "SELECT id, account_id, name, icon, query, sort_order,
                    is_builtin, is_hidden, created_at_ms
             FROM mail_smart_views
             WHERE account_id IS NULL OR account_id = ?1
             ORDER BY sort_order ASC, created_at_ms ASC, id ASC"
        } else {
            "SELECT id, account_id, name, icon, query, sort_order,
                    is_builtin, is_hidden, created_at_ms
             FROM mail_smart_views
             WHERE is_hidden = 0
               AND (account_id IS NULL OR account_id = ?1)
             ORDER BY sort_order ASC, created_at_ms ASC, id ASC"
        };
        let mut stmt = conn.prepare(sql).map_err(db_err)?;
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
        include_hidden: bool,
    ) -> Result<Vec<SmartViewWithCount>, MailError> {
        self.ensure_reminders_backfilled(account_id)?;
        let views = self.list_smart_views_filtered(account_id, include_hidden)?;
        let conn = self.lock_conn();
        let default_waiting = effective_waiting_reminder_days(&conn);
        let mut out = Vec::with_capacity(views.len());
        for view in views {
            let branches =
                parse_mail_query_branches_with_default_waiting(&view.query, default_waiting);
            let mut values = vec![rusqlite::types::Value::Text(account_id.to_string())];
            let badge_count = match build_branches_where(
                &conn,
                account_id,
                &branches,
                now_ms,
                true,
                &mut values,
            )? {
                None => 0,
                Some(where_expr) => {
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

    pub fn preview_smart_view_query(
        &self,
        account_id: &str,
        query: &str,
        limit: u32,
        now_ms: i64,
    ) -> Result<SmartViewQueryPreview, MailError> {
        let conn = self.lock_conn();
        let default_waiting = effective_waiting_reminder_days(&conn);
        let branches = parse_mail_query_branches_with_default_waiting(query, default_waiting);
        let mut count_values = vec![rusqlite::types::Value::Text(account_id.to_string())];
        let Some(where_expr) = build_branches_where(
            &conn,
            account_id,
            &branches,
            now_ms,
            true,
            &mut count_values,
        )?
        else {
            return Ok(SmartViewQueryPreview {
                total_count: 0,
                sample_threads: Vec::new(),
            });
        };

        let count_sql =
            format!("SELECT COUNT(*) FROM mail_threads t WHERE t.account_id = ?1 AND {where_expr}");
        let total: i64 = conn
            .query_row(
                &count_sql,
                rusqlite::params_from_iter(count_values.iter()),
                |r| r.get(0),
            )
            .map_err(db_err)?;

        let capped_limit = limit.clamp(1, 20);
        let mut sample_values = count_values;
        sample_values.push(rusqlite::types::Value::Integer(i64::from(capped_limit)));
        let limit_idx = sample_values.len();
        let sample_sql = format!(
            "SELECT t.id, t.account_id, t.subject, t.snippet, t.participants_json,
                    t.last_received_at, t.message_count, t.unread_count,
                    t.is_flagged, t.has_attachments, t.smart_category, t.mailbox_ids_json
             FROM mail_threads t
             WHERE t.account_id = ?1 AND {where_expr}
             ORDER BY t.last_received_at DESC, t.id ASC
             LIMIT ?{limit_idx}"
        );
        let mut stmt = conn.prepare(&sample_sql).map_err(db_err)?;
        let raw_rows = stmt
            .query_map(
                rusqlite::params_from_iter(sample_values.iter()),
                read_thread_row,
            )
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        let mut sample_threads = Vec::with_capacity(raw_rows.len());
        for parsed in raw_rows {
            sample_threads.push(parsed?);
        }
        Ok(SmartViewQueryPreview {
            total_count: u32::try_from(total).unwrap_or(u32::MAX),
            sample_threads,
        })
    }

    pub fn list_smart_view_threads(
        &self,
        account_id: &str,
        view_id: &str,
        limit: u32,
        offset: u32,
        now_ms: i64,
    ) -> Result<Vec<SmartViewThreadItem>, MailError> {
        self.ensure_reminders_backfilled(account_id)?;
        let Some(view) = self.get_smart_view(view_id)? else {
            return Err(MailError::NotFound(format!(
                "smart view `{view_id}` not found"
            )));
        };
        let conn = self.lock_conn();
        let default_waiting = effective_waiting_reminder_days(&conn);
        let branches = parse_mail_query_branches_with_default_waiting(&view.query, default_waiting);
        let mut values = vec![rusqlite::types::Value::Text(account_id.to_string())];
        let Some(where_expr) =
            build_branches_where(&conn, account_id, &branches, now_ms, true, &mut values)?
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
}
