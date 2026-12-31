//! Mailbox, thread, search, mutation, draft, outbox, and attachment IPC commands.

use std::sync::Arc;

use tauri::State;

use crate::mail::error::MailError;
use crate::mail::service::DownloadedAttachment;
use crate::mail::types::{
    DraftAttachment, DraftInput, MailMutation, MailSearchSort, MailThreadDetail, MailThreadSummary,
    Mailbox, OutboxEntry, SavedDraft, SmartCategory,
};
use crate::mail::MailService;

const DEFAULT_THREAD_LIMIT: u32 = 50;
const MAX_THREAD_LIMIT: u32 = 500;

pub(crate) fn mail_list_mailboxes_inner(
    service: &MailService,
    account_id: &str,
) -> Result<Vec<Mailbox>, MailError> {
    service.list_mailboxes(account_id)
}

pub(crate) fn mail_list_threads_inner(
    service: &MailService,
    account_id: &str,
    mailbox_id: Option<&str>,
    smart_category: Option<SmartCategory>,
    limit: Option<u32>,
    offset: Option<u32>,
) -> Result<Vec<MailThreadSummary>, MailError> {
    let clamped_limit = limit
        .unwrap_or(DEFAULT_THREAD_LIMIT)
        .clamp(1, MAX_THREAD_LIMIT);
    service.list_threads(
        account_id,
        mailbox_id,
        smart_category,
        clamped_limit,
        offset.unwrap_or(0),
    )
}

pub(crate) fn mail_get_thread_inner(
    service: &MailService,
    account_id: &str,
    thread_id: &str,
) -> Result<Option<MailThreadDetail>, MailError> {
    service.get_thread(account_id, thread_id)
}

/// `mail_search`'s testable core.
///
/// The blocking `mail.db` FTS read is off the async worker INSIDE
/// [`MailService::search`] rather than in a wrapper here, so the `search_mail`
/// host tool gets the same offload from the same place — the read is the
/// service's, and a per-caller `spawn_blocking` would be two owners of one
/// decision.
#[cfg(test)]
pub(crate) async fn mail_search_inner(
    service: &MailService,
    account_id: &str,
    query: &str,
    mailbox_id: Option<&str>,
    remote: Option<bool>,
    limit: Option<u32>,
) -> Result<Vec<MailThreadSummary>, MailError> {
    mail_search_filtered_inner(
        service, account_id, query, mailbox_id, remote, None, None, limit,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn mail_search_filtered_inner(
    service: &MailService,
    account_id: &str,
    query: &str,
    mailbox_id: Option<&str>,
    remote: Option<bool>,
    include_trash_and_spam: Option<bool>,
    sort: Option<MailSearchSort>,
    limit: Option<u32>,
) -> Result<Vec<MailThreadSummary>, MailError> {
    let clamped_limit = limit
        .unwrap_or(DEFAULT_THREAD_LIMIT)
        .clamp(1, MAX_THREAD_LIMIT);
    service
        .search_filtered(
            account_id,
            query,
            mailbox_id,
            false,
            include_trash_and_spam.unwrap_or(true),
            remote.unwrap_or(false),
            sort.unwrap_or_default(),
            clamped_limit,
        )
        .await
}

pub(crate) async fn mail_mutate_messages_inner(
    service: &MailService,
    account_id: &str,
    email_ids: &[String],
    mutation: MailMutation,
) -> Result<(), MailError> {
    service
        .mutate_messages(account_id, email_ids, mutation)
        .await
}

pub(crate) async fn mail_save_draft_inner(
    service: &MailService,
    draft: &DraftInput,
) -> Result<SavedDraft, MailError> {
    service.save_draft(draft, false).await
}

pub(crate) async fn mail_delete_draft_inner(
    service: &MailService,
    account_id: &str,
    draft_email_id: &str,
) -> Result<(), MailError> {
    service.delete_draft(account_id, draft_email_id).await
}

/// The testable core of `mail_get_draft`: read a stored draft back in full.
///
/// The by-id read the recovery path was missing. `mail_save_draft` returns only the
/// minted ids and `mail.db` stores no draft rows (autosave writes straight to
/// Fastmail), so before this the ONLY way to learn a draft's body was to list the
/// Drafts mailbox and hope the id appeared in a thread page.
pub(crate) async fn mail_get_draft_inner(
    service: &MailService,
    account_id: &str,
    draft_email_id: &str,
) -> Result<DraftInput, MailError> {
    service.get_draft(account_id, draft_email_id).await
}

pub(crate) fn mail_queue_send_inner(
    service: &MailService,
    account_id: &str,
    draft_email_id: &str,
    identity_id: &str,
    subject: &str,
    to_summary: &str,
) -> Result<OutboxEntry, MailError> {
    service.queue_send(account_id, draft_email_id, identity_id, subject, to_summary)
}

pub(crate) fn mail_cancel_send_inner(
    service: &MailService,
    outbox_id: &str,
) -> Result<bool, MailError> {
    service.cancel_send(outbox_id)
}

pub(crate) fn mail_list_outbox_inner(
    service: &MailService,
    account_id: Option<&str>,
) -> Result<Vec<OutboxEntry>, MailError> {
    service.list_active_outbox(account_id)
}

pub(crate) async fn mail_download_attachment_inner(
    service: &MailService,
    account_id: &str,
    blob_id: &str,
    name: &str,
) -> Result<DownloadedAttachment, MailError> {
    service.download_attachment(account_id, blob_id, name).await
}

pub(crate) async fn mail_upload_attachment_inner(
    service: &MailService,
    account_id: &str,
    name: &str,
    mime_type: &str,
    bytes: Vec<u8>,
) -> Result<DraftAttachment, MailError> {
    service
        .upload_attachment(account_id, name, mime_type, bytes)
        .await
}

#[tauri::command]
pub async fn mail_list_mailboxes(
    service: State<'_, Arc<MailService>>,
    account_id: String,
) -> Result<Vec<Mailbox>, MailError> {
    let svc = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || mail_list_mailboxes_inner(&svc, &account_id))
        .await
        .map_err(|e| MailError::Io(e.to_string()))?
}

#[tauri::command]
pub async fn mail_list_threads(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    mailbox_id: Option<String>,
    smart_category: Option<SmartCategory>,
    limit: Option<u32>,
    offset: Option<u32>,
) -> Result<Vec<MailThreadSummary>, MailError> {
    let svc = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        mail_list_threads_inner(
            &svc,
            &account_id,
            mailbox_id.as_deref(),
            smart_category,
            limit,
            offset,
        )
    })
    .await
    .map_err(|e| MailError::Io(e.to_string()))?
}

#[tauri::command]
pub async fn mail_get_thread(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    thread_id: String,
) -> Result<Option<MailThreadDetail>, MailError> {
    let svc = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        mail_get_thread_inner(&svc, &account_id, &thread_id)
    })
    .await
    .map_err(|e| MailError::Io(e.to_string()))?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn mail_search(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    query: String,
    mailbox_id: Option<String>,
    remote: Option<bool>,
    include_trash_and_spam: Option<bool>,
    sort: Option<MailSearchSort>,
    limit: Option<u32>,
) -> Result<Vec<MailThreadSummary>, MailError> {
    mail_search_filtered_inner(
        service.inner(),
        &account_id,
        &query,
        mailbox_id.as_deref(),
        remote,
        include_trash_and_spam,
        sort,
        limit,
    )
    .await
}

#[tauri::command]
pub async fn mail_mutate_messages(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    email_ids: Vec<String>,
    mutation: MailMutation,
) -> Result<(), MailError> {
    mail_mutate_messages_inner(service.inner(), &account_id, &email_ids, mutation).await
}

#[tauri::command]
pub async fn mail_save_draft(
    service: State<'_, Arc<MailService>>,
    draft: DraftInput,
) -> Result<SavedDraft, MailError> {
    mail_save_draft_inner(service.inner(), &draft).await
}

/// Destroy a server draft — the DELETE behind the composer's "Discard".
///
/// No `spawn_blocking` here, matching `mail_save_draft` and
/// `mail_mutate_messages` rather than `mail_queue_send`: this call is a JMAP
/// round-trip and nothing else. It performs no blocking `mail.db` work, because a
/// draft was never stored locally — wrapping it would move an `await` point onto
/// the blocking pool for no benefit. The commands in this file that DO use
/// `spawn_blocking` are the ones that read or write SQLite synchronously.
#[tauri::command]
pub async fn mail_delete_draft(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    draft_email_id: String,
) -> Result<(), MailError> {
    mail_delete_draft_inner(service.inner(), &account_id, &draft_email_id).await
}

/// Load a stored draft's complete contents so the composer can edit it in place.
///
/// The read behind "Edit draft" on a failed send. Seeding that composer from the
/// outbox row alone — which is all the frontend had — produced an empty body, and the
/// first keystroke autosaved that empty body over the real draft, destroying the
/// message the user was being offered a way to repair.
///
/// No `spawn_blocking`, matching `mail_save_draft` and `mail_delete_draft`: this is a
/// JMAP round-trip and nothing else. `mail.db` holds no draft table to read.
#[tauri::command]
pub async fn mail_get_draft(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    draft_email_id: String,
) -> Result<DraftInput, MailError> {
    mail_get_draft_inner(service.inner(), &account_id, &draft_email_id).await
}

#[tauri::command]
pub async fn mail_queue_send(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    draft_email_id: String,
    identity_id: String,
    subject: String,
    to_summary: String,
) -> Result<OutboxEntry, MailError> {
    let svc = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        mail_queue_send_inner(
            &svc,
            &account_id,
            &draft_email_id,
            &identity_id,
            &subject,
            &to_summary,
        )
    })
    .await
    .map_err(|e| MailError::Io(e.to_string()))?
}

#[tauri::command]
pub async fn mail_cancel_send(
    service: State<'_, Arc<MailService>>,
    outbox_id: String,
) -> Result<bool, MailError> {
    let svc = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || mail_cancel_send_inner(&svc, &outbox_id))
        .await
        .map_err(|e| MailError::Io(e.to_string()))?
}

#[tauri::command]
pub async fn mail_list_outbox(
    service: State<'_, Arc<MailService>>,
    account_id: Option<String>,
) -> Result<Vec<OutboxEntry>, MailError> {
    let svc = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        mail_list_outbox_inner(&svc, account_id.as_deref())
    })
    .await
    .map_err(|e| MailError::Io(e.to_string()))?
}

#[tauri::command]
pub async fn mail_download_attachment(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    blob_id: String,
    name: String,
) -> Result<DownloadedAttachment, MailError> {
    mail_download_attachment_inner(service.inner(), &account_id, &blob_id, &name).await
}

#[tauri::command]
pub async fn mail_upload_attachment(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    name: String,
    mime_type: String,
    bytes: Vec<u8>,
) -> Result<DraftAttachment, MailError> {
    mail_upload_attachment_inner(service.inner(), &account_id, &name, &mime_type, bytes).await
}
