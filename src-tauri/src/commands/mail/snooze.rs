//! Snooze IPC commands (`mail_snooze_thread`, `mail_unsnooze_thread`, `mail_list_snoozes`).

use std::sync::Arc;

use tauri::State;

use crate::mail::error::MailError;
use crate::mail::types::MailSnoozeEntry;
use crate::mail::MailService;

pub(crate) async fn mail_snooze_thread_inner(
    service: &MailService,
    account_id: &str,
    thread_id: &str,
    until_ms: i64,
    no_reply: bool,
) -> Result<MailSnoozeEntry, MailError> {
    service
        .snooze_thread(account_id, thread_id, until_ms, no_reply)
        .await
}

pub(crate) async fn mail_unsnooze_thread_inner(
    service: &MailService,
    account_id: &str,
    thread_id: &str,
    restore_to_inbox: bool,
) -> Result<(), MailError> {
    service
        .unsnooze_thread(account_id, thread_id, restore_to_inbox)
        .await
}

pub(crate) fn mail_list_snoozes_inner(
    service: &MailService,
    account_id: &str,
) -> Result<Vec<MailSnoozeEntry>, MailError> {
    service.list_snoozes(account_id)
}

#[tauri::command]
pub async fn mail_snooze_thread(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    thread_id: String,
    until_ms: i64,
    no_reply: Option<bool>,
) -> Result<MailSnoozeEntry, String> {
    mail_snooze_thread_inner(
        &service,
        &account_id,
        &thread_id,
        until_ms,
        no_reply.unwrap_or(false),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn mail_unsnooze_thread(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    thread_id: String,
    restore_to_inbox: Option<bool>,
) -> Result<(), String> {
    mail_unsnooze_thread_inner(
        &service,
        &account_id,
        &thread_id,
        restore_to_inbox.unwrap_or(true),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn mail_list_snoozes(
    service: State<'_, Arc<MailService>>,
    account_id: String,
) -> Result<Vec<MailSnoozeEntry>, String> {
    mail_list_snoozes_inner(&service, &account_id).map_err(|e| e.to_string())
}
