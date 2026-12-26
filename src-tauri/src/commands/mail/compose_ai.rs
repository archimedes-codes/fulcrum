//! Streaming Mail compose-assist IPC commands.

use std::sync::Arc;

use tauri::ipc::Channel;
use tauri::State;

use crate::agent::SessionManager;
use crate::mail::compose_ai::{
    self, ComposeAssistEvent, ComposeAssistRequest, TestAiWritingResult,
};
use crate::mail::error::MailError;
use crate::mail::MailService;

#[tauri::command]
pub async fn mail_compose_assist(
    sessions: State<'_, Arc<SessionManager>>,
    service: State<'_, Arc<MailService>>,
    request: ComposeAssistRequest,
    on_event: Channel<ComposeAssistEvent>,
) -> Result<(), MailError> {
    compose_ai::run_compose_assist(&sessions, &service, request, move |event| {
        let _ = on_event.send(event);
    })
    .await
}

#[tauri::command]
pub async fn mail_cancel_compose_assist(
    service: State<'_, Arc<MailService>>,
    request_id: String,
) -> Result<(), MailError> {
    service.compose_cancel().cancel(&request_id);
    Ok(())
}

#[tauri::command]
pub async fn mail_test_ai_writing(
    sessions: State<'_, Arc<SessionManager>>,
    model_override: Option<String>,
) -> Result<TestAiWritingResult, MailError> {
    compose_ai::test_ai_writing(&sessions, model_override.as_deref()).await
}
