//! SQLite row mappers for `mail.db` tables.

use rusqlite::{params, Connection, Row};

use crate::mail::db::{
    auth_kind_from_str, db_err, outbox_status_from_str, provider_from_str, smart_category_from_str,
    status_from_str,
};
use crate::mail::error::MailError;
use crate::mail::types::{
    AuthHeaderResult, MailAccount, MailAttachment, MailMessage, MailThreadSummary, OutboxEntry,
};

pub(super) fn read_account_row(row: &Row<'_>) -> rusqlite::Result<Result<MailAccount, MailError>> {
    let (id, provider_s, auth_kind_s, email, display_name, jmap_account_id): (
        String,
        String,
        String,
        String,
        Option<String>,
        Option<String>,
    ) = (
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
    );
    let (status_s, last_error, last_synced_at, credential_backend): (
        String,
        Option<String>,
        Option<i64>,
        String,
    ) = (row.get(6)?, row.get(7)?, row.get(8)?, row.get(9)?);

    Ok((|| {
        Ok(MailAccount {
            id,
            provider: provider_from_str(&provider_s)?,
            auth_kind: auth_kind_from_str(&auth_kind_s)?,
            email,
            display_name,
            jmap_account_id,
            status: status_from_str(&status_s)?,
            last_error,
            last_synced_at,
            credential_backend,
        })
    })())
}

pub(super) fn read_thread_row(
    row: &Row<'_>,
) -> rusqlite::Result<Result<MailThreadSummary, MailError>> {
    let id: String = row.get(0)?;
    let account_id: String = row.get(1)?;
    let subject: String = row.get(2)?;
    let snippet: String = row.get(3)?;
    let participants_json: String = row.get(4)?;
    let last_received_at: i64 = row.get(5)?;
    let message_count: i64 = row.get(6)?;
    let unread_count: i64 = row.get(7)?;
    let is_flagged: i64 = row.get(8)?;
    let has_attachments: i64 = row.get(9)?;
    let smart_category_s: String = row.get(10)?;
    let mailbox_ids_json: String = row.get(11)?;

    Ok((|| {
        Ok(MailThreadSummary {
            id,
            account_id,
            subject,
            snippet,
            participants: serde_json::from_str(&participants_json).map_err(db_err)?,
            last_received_at,
            message_count: message_count.max(0) as u32,
            unread_count: unread_count.max(0) as u32,
            is_flagged: is_flagged != 0,
            has_attachments: has_attachments != 0,
            smart_category: smart_category_from_str(&smart_category_s)?,
            mailbox_ids: serde_json::from_str(&mailbox_ids_json).map_err(db_err)?,
        })
    })())
}

pub(super) fn read_message_row(row: &Row<'_>) -> rusqlite::Result<Result<MailMessage, MailError>> {
    let id: String = row.get(0)?;
    let account_id: String = row.get(1)?;
    let thread_id: String = row.get(2)?;
    let mailbox_ids_json: String = row.get(3)?;
    let from_json: String = row.get(4)?;
    let to_json: String = row.get(5)?;
    let cc_json: String = row.get(6)?;
    let bcc_json: String = row.get(7)?;
    let reply_to_json: String = row.get(8)?;
    let subject: String = row.get(9)?;
    let received_at: i64 = row.get(10)?;
    let sent_at: Option<i64> = row.get(11)?;
    let preview: String = row.get(12)?;
    let text_body: Option<String> = row.get(13)?;
    let html_body_sanitized: Option<String> = row.get(14)?;
    let has_remote_images: i64 = row.get(15)?;
    let is_seen: i64 = row.get(16)?;
    let is_flagged: i64 = row.get(17)?;
    let is_draft: i64 = row.get(18)?;
    let smart_category_s: String = row.get(19)?;
    let auth_results_json: Option<String> = row.get(20)?;
    let list_unsubscribe: Option<String> = row.get(21)?;
    let message_id: Option<String> = row.get(22)?;
    let in_reply_to_json: String = row.get(23)?;
    let references_json: String = row.get(24)?;
    // APPENDED AT THE END of every select list, NOT beside `is_draft`: the
    // readers address columns BY POSITION, so inserting `is_junk` beside
    // `is_draft` would renumber the six trailing indices (19-24) in BOTH select
    // lists — `db/messages.rs`'s `get_messages_by_ids` and `db/threads.rs`'s
    // message SELECT — while the `INSERT` in `db/messages.rs` would still run
    // and silently leave the new column at its default, and a select list
    // missed is a silent mis-read, not a compile error.
    let is_junk: i64 = row.get(25)?;

    Ok((|| {
        let auth_results: Option<AuthHeaderResult> = auth_results_json
            .as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map_err(db_err)?;
        Ok(MailMessage {
            id,
            account_id,
            thread_id,
            mailbox_ids: serde_json::from_str(&mailbox_ids_json).map_err(db_err)?,
            from: serde_json::from_str(&from_json).map_err(db_err)?,
            to: serde_json::from_str(&to_json).map_err(db_err)?,
            cc: serde_json::from_str(&cc_json).map_err(db_err)?,
            bcc: serde_json::from_str(&bcc_json).map_err(db_err)?,
            reply_to: serde_json::from_str(&reply_to_json).map_err(db_err)?,
            subject,
            received_at,
            sent_at,
            preview,
            text_body,
            html_body_sanitized,
            has_remote_images: has_remote_images != 0,
            is_seen: is_seen != 0,
            is_flagged: is_flagged != 0,
            is_draft: is_draft != 0,
            is_junk: is_junk != 0,
            smart_category: smart_category_from_str(&smart_category_s)?,
            auth_results,
            list_unsubscribe,
            message_id,
            in_reply_to: serde_json::from_str(&in_reply_to_json).map_err(db_err)?,
            references: serde_json::from_str(&references_json).map_err(db_err)?,
            attachments: Vec::new(),
        })
    })())
}

pub(super) fn load_message_attachments(
    conn: &Connection,
    account_id: &str,
    message_id: &str,
) -> Result<Vec<MailAttachment>, MailError> {
    let mut stmt = conn
        .prepare(
            "SELECT blob_id, part_id, name, mime_type, size, cid, is_inline
             FROM mail_attachments
             WHERE account_id = ?1 AND message_id = ?2
             ORDER BY is_inline ASC, part_id ASC, blob_id ASC",
        )
        .map_err(db_err)?;
    let rows = stmt
        .query_map(params![account_id, message_id], |row| {
            let part_id: String = row.get(1)?;
            Ok(MailAttachment {
                blob_id: row.get(0)?,
                part_id: if part_id.is_empty() {
                    None
                } else {
                    Some(part_id)
                },
                name: row.get(2)?,
                mime_type: row.get(3)?,
                size: row.get::<_, i64>(4)?.max(0) as u64,
                cid: row.get(5)?,
                is_inline: row.get::<_, i64>(6)? != 0,
            })
        })
        .map_err(db_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_err)?;
    Ok(rows)
}

pub(super) fn read_outbox_row(row: &Row<'_>) -> rusqlite::Result<Result<OutboxEntry, MailError>> {
    let id: String = row.get(0)?;
    let account_id: String = row.get(1)?;
    let draft_email_id: String = row.get(2)?;
    let identity_id: String = row.get(3)?;
    let subject: String = row.get(4)?;
    let to_summary: String = row.get(5)?;
    let send_at_ms: i64 = row.get(6)?;
    let status_s: String = row.get(7)?;
    let attempts: i64 = row.get(8)?;
    let last_error: Option<String> = row.get(9)?;
    let created_at_ms: i64 = row.get(10)?;

    Ok((|| {
        Ok(OutboxEntry {
            id,
            account_id,
            draft_email_id,
            identity_id,
            subject,
            to_summary,
            send_at_ms,
            status: outbox_status_from_str(&status_s)?,
            attempts,
            last_error,
            created_at_ms,
        })
    })())
}
