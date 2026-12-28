//! Smart Views, Classification Rules, and Reminders IPC commands.

use std::sync::Arc;

use tauri::State;

use crate::agent::SessionManager;
use crate::mail::error::MailError;
use crate::mail::smart_views::{
    ClassificationRule, ClassificationRuleInput, SmartView, SmartViewInput, SmartViewQueryPreview,
    SmartViewThreadItem, SmartViewWithCount,
};
use crate::mail::smart_views_ai::{
    generate_smart_view_from_prompt, suggest_classification_rules, GeneratedSmartView,
    RuleSuggestion,
};
use crate::mail::types::{MailThreadSummary, SmartCategory};
use crate::mail::MailService;

pub(crate) fn mail_list_smart_views_inner(
    service: &MailService,
    account_id: &str,
    include_hidden: bool,
) -> Result<Vec<SmartViewWithCount>, MailError> {
    service.list_smart_views(account_id, include_hidden)
}

pub(crate) fn mail_save_smart_view_inner(
    service: &MailService,
    input: &SmartViewInput,
) -> Result<SmartView, MailError> {
    service.save_smart_view(input)
}

pub(crate) fn mail_delete_smart_view_inner(
    service: &MailService,
    view_id: &str,
) -> Result<bool, MailError> {
    service.delete_smart_view(view_id)
}

pub(crate) fn mail_list_smart_view_threads_inner(
    service: &MailService,
    account_id: &str,
    view_id: &str,
    limit: u32,
    offset: u32,
) -> Result<Vec<SmartViewThreadItem>, MailError> {
    service.list_smart_view_threads(account_id, view_id, limit, offset)
}

pub(crate) fn mail_list_classification_rules_inner(
    service: &MailService,
    account_id: Option<&str>,
) -> Result<Vec<ClassificationRule>, MailError> {
    service.list_classification_rules(account_id)
}

pub(crate) fn mail_save_classification_rule_inner(
    service: &MailService,
    input: &ClassificationRuleInput,
) -> Result<ClassificationRule, MailError> {
    service.save_classification_rule(input)
}

pub(crate) fn mail_delete_classification_rule_inner(
    service: &MailService,
    rule_id: &str,
) -> Result<bool, MailError> {
    service.delete_classification_rule(rule_id)
}

pub(crate) fn mail_reclassify_thread_inner(
    service: &MailService,
    account_id: &str,
    thread_id: &str,
    category: SmartCategory,
) -> Result<MailThreadSummary, MailError> {
    service.reclassify_thread(account_id, thread_id, category)
}

pub(crate) fn mail_dismiss_thread_reminder_inner(
    service: &MailService,
    account_id: &str,
    thread_id: &str,
) -> Result<bool, MailError> {
    service.dismiss_thread_reminder(account_id, thread_id)
}

async fn run_blocking<T, F>(service: State<'_, Arc<MailService>>, f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&MailService) -> Result<T, MailError> + Send + 'static,
{
    let svc = Arc::clone(&service);
    tokio::task::spawn_blocking(move || f(&svc))
        .await
        .map_err(|e| format!("task join error: {e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn mail_list_smart_views(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    include_hidden: Option<bool>,
) -> Result<Vec<SmartViewWithCount>, String> {
    let show_hidden = include_hidden.unwrap_or(false);
    run_blocking(service, move |s| {
        mail_list_smart_views_inner(s, &account_id, show_hidden)
    })
    .await
}

#[tauri::command]
pub async fn mail_save_smart_view(
    service: State<'_, Arc<MailService>>,
    input: SmartViewInput,
) -> Result<SmartView, String> {
    run_blocking(service, move |s| mail_save_smart_view_inner(s, &input)).await
}

#[tauri::command]
pub async fn mail_delete_smart_view(
    service: State<'_, Arc<MailService>>,
    view_id: String,
) -> Result<bool, String> {
    run_blocking(service, move |s| mail_delete_smart_view_inner(s, &view_id)).await
}

#[tauri::command]
pub async fn mail_list_smart_view_threads(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    view_id: String,
    limit: Option<u32>,
    offset: Option<u32>,
) -> Result<Vec<SmartViewThreadItem>, String> {
    let lim = limit.unwrap_or(50);
    let off = offset.unwrap_or(0);
    run_blocking(service, move |s| {
        mail_list_smart_view_threads_inner(s, &account_id, &view_id, lim, off)
    })
    .await
}

#[tauri::command]
pub async fn mail_list_classification_rules(
    service: State<'_, Arc<MailService>>,
    account_id: Option<String>,
) -> Result<Vec<ClassificationRule>, String> {
    run_blocking(service, move |s| {
        mail_list_classification_rules_inner(s, account_id.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn mail_save_classification_rule(
    service: State<'_, Arc<MailService>>,
    input: ClassificationRuleInput,
) -> Result<ClassificationRule, String> {
    run_blocking(service, move |s| {
        mail_save_classification_rule_inner(s, &input)
    })
    .await
}

#[tauri::command]
pub async fn mail_delete_classification_rule(
    service: State<'_, Arc<MailService>>,
    rule_id: String,
) -> Result<bool, String> {
    run_blocking(service, move |s| {
        mail_delete_classification_rule_inner(s, &rule_id)
    })
    .await
}

#[tauri::command]
pub async fn mail_reclassify_thread(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    thread_id: String,
    category: SmartCategory,
) -> Result<MailThreadSummary, String> {
    run_blocking(service, move |s| {
        mail_reclassify_thread_inner(s, &account_id, &thread_id, category)
    })
    .await
}

#[tauri::command]
pub async fn mail_dismiss_thread_reminder(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    thread_id: String,
) -> Result<bool, String> {
    run_blocking(service, move |s| {
        mail_dismiss_thread_reminder_inner(s, &account_id, &thread_id)
    })
    .await
}

#[tauri::command]
pub async fn mail_preview_smart_view_query(
    service: State<'_, Arc<MailService>>,
    account_id: String,
    query: String,
    limit: Option<u32>,
) -> Result<SmartViewQueryPreview, String> {
    let lim = limit.unwrap_or(5);
    run_blocking(service, move |s| {
        s.preview_smart_view_query(&account_id, &query, lim)
    })
    .await
}

#[tauri::command]
pub async fn mail_generate_smart_view(
    sessions: State<'_, Arc<SessionManager>>,
    service: State<'_, Arc<MailService>>,
    prompt: String,
) -> Result<GeneratedSmartView, String> {
    generate_smart_view_from_prompt(&sessions, &service, &prompt)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn mail_suggest_classification_rules(
    sessions: State<'_, Arc<SessionManager>>,
    service: State<'_, Arc<MailService>>,
    account_id: String,
) -> Result<Vec<RuleSuggestion>, String> {
    suggest_classification_rules(&sessions, &service, &account_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn mail_reapply_classification_rules(
    service: State<'_, Arc<MailService>>,
    account_id: String,
) -> Result<usize, String> {
    run_blocking(service, move |s| {
        s.reapply_classification_rules(&account_id)
    })
    .await
}
