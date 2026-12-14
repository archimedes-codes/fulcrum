//! Mail AI session lifecycle and single-turn quick-action IPC commands.

use std::sync::Arc;

use tauri::State;

use crate::agent::{EventSink, SessionError, SessionInfo, SessionManager};
use crate::mail::ai_actions::{
    PhishingCheckResult, QuickDraftResult, ThreadSummaryResult, TranslationResult,
};
use crate::mail::db::MailSessionRecord;
use crate::mail::error::MailError;
use crate::mail::MailService;

pub(crate) async fn mail_start_session_inner(
    sessions: &SessionManager,
    sink: &Arc<dyn EventSink>,
    account_id: Option<String>,
    thread_id: Option<String>,
) -> Result<SessionInfo, SessionError> {
    sessions
        .start_mail_session(account_id, thread_id, sink)
        .await
}

pub(crate) async fn mail_resume_session_inner(
    sessions: &SessionManager,
    sink: &Arc<dyn EventSink>,
    session_id: &str,
) -> Result<SessionInfo, SessionError> {
    sessions.resume_mail_session(session_id, sink).await
}

pub(crate) fn mail_list_sessions_inner(
    service: &MailService,
    account_id: Option<&str>,
    thread_id: Option<&str>,
) -> Result<Vec<MailSessionRecord>, MailError> {
    service.db().list_mail_sessions(account_id, thread_id)
}

pub(crate) async fn mail_summarize_thread_inner(
    sessions: &SessionManager,
    service: &MailService,
    account_id: &str,
    thread_id: &str,
) -> Result<ThreadSummaryResult, MailError> {
    crate::mail::ai_actions::summarize_thread(sessions, service, account_id, thread_id).await
}

pub(crate) async fn mail_translate_message_inner(
    sessions: &SessionManager,
    service: &MailService,
    account_id: &str,
    message_id: &str,
    target_language: &str,
) -> Result<TranslationResult, MailError> {
    crate::mail::ai_actions::translate_message(
        sessions,
        service,
        account_id,
        message_id,
        target_language,
    )
    .await
}

pub(crate) async fn mail_check_phishing_inner(
    sessions: &SessionManager,
    service: &MailService,
    account_id: &str,
    message_id: &str,
) -> Result<PhishingCheckResult, MailError> {
    crate::mail::ai_actions::check_phishing(sessions, service, account_id, message_id).await
}

pub(crate) async fn mail_quick_draft_reply_inner(
    sessions: &SessionManager,
    service: &MailService,
    account_id: &str,
    thread_id: &str,
    instruction: &str,
) -> Result<QuickDraftResult, MailError> {
    crate::mail::ai_actions::quick_draft_reply(
        sessions,
        service,
        account_id,
        thread_id,
        instruction,
    )
    .await
}

#[tauri::command]
pub async fn mail_start_session(
    sink: State<'_, Arc<dyn EventSink>>,
    sessions: State<'_, Arc<SessionManager>>,
    account_id: Option<String>,
    thread_id: Option<String>,
) -> Result<SessionInfo, SessionError> {
    mail_start_session_inner(sessions.inner(), sink.inner(), account_id, thread_id).await
}

#[tauri::command]
pub async fn mail_resume_session(
    sink: State<'_, Arc<dyn EventSink>>,
    sessions: State<'_, Arc<SessionManager>>,
    session_id: String,
) -> Result<SessionInfo, SessionError> {
    mail_resume_session_inner(sessions.inner(), sink.inner(), &session_id).await
}

#[tauri::command]
pub async fn mail_list_sessions(
    service: State<'_, Arc<MailService>>,
    account_id: Option<String>,
    thread_id: Option<String>,
) -> Result<Vec<MailSessionRecord>, MailError> {
    let svc = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        mail_list_sessions_inner(&svc, account_id.as_deref(), thread_id.as_deref())
    })
    .await
    .map_err(|e| MailError::Io(e.to_string()))?
}

#[tauri::command]
pub async fn mail_summarize_thread(
    sessions: State<'_, Arc<SessionManager>>,
    service: State<'_, Arc<MailService>>,
    account_id: String,
    thread_id: String,
) -> Result<ThreadSummaryResult, MailError> {
    mail_summarize_thread_inner(sessions.inner(), service.inner(), &account_id, &thread_id).await
}

#[tauri::command]
pub async fn mail_translate_message(
    sessions: State<'_, Arc<SessionManager>>,
    service: State<'_, Arc<MailService>>,
    account_id: String,
    message_id: String,
    target_language: String,
) -> Result<TranslationResult, MailError> {
    mail_translate_message_inner(
        sessions.inner(),
        service.inner(),
        &account_id,
        &message_id,
        &target_language,
    )
    .await
}

#[tauri::command]
pub async fn mail_check_phishing(
    sessions: State<'_, Arc<SessionManager>>,
    service: State<'_, Arc<MailService>>,
    account_id: String,
    message_id: String,
) -> Result<PhishingCheckResult, MailError> {
    mail_check_phishing_inner(sessions.inner(), service.inner(), &account_id, &message_id).await
}

#[tauri::command]
pub async fn mail_quick_draft_reply(
    sessions: State<'_, Arc<SessionManager>>,
    service: State<'_, Arc<MailService>>,
    account_id: String,
    thread_id: String,
    instruction: String,
) -> Result<QuickDraftResult, MailError> {
    mail_quick_draft_reply_inner(
        sessions.inner(),
        service.inner(),
        &account_id,
        &thread_id,
        &instruction,
    )
    .await
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::Arc;

    use futures_util::stream::{self, BoxStream};
    use serde_json::Value;
    use tempfile::TempDir;

    use super::*;
    use crate::agent::harness::provider::{
        FinishReason, ModelRequest, Provider, ProviderError, ProviderEvent,
    };
    use crate::agent::harness::{Model, ModelCatalog};
    use crate::agent::worker::client::{WorkerError, WorkerHandle};
    use crate::agent::worker::manager::{WorkerFactory, WorkerManager};
    use crate::commands::history::session_recency_rows_filtered;
    use crate::mail::auth::FileSecretStore;
    use crate::mail::db::MailDb;
    use crate::mail::types::{
        AccountSyncStatus, AuthKind, EmailAddress, MailAccount, MailMessage, ProviderKind,
        SmartCategory,
    };
    use crate::storage::Db;

    struct NoopSink;
    impl EventSink for NoopSink {
        fn emit(&self, _event: &str, _payload: Value) {}
    }

    struct FixtureFactory;
    impl WorkerFactory for FixtureFactory {
        fn spawn(&self) -> Result<WorkerHandle, WorkerError> {
            let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .expect("repo root")
                .join("target/debug/fake_worker");
            WorkerHandle::spawn(&path)
        }
    }

    struct StaticJsonProvider(String);

    #[async_trait::async_trait]
    impl Provider for StaticJsonProvider {
        async fn complete(
            &self,
            _req: &ModelRequest,
        ) -> Result<BoxStream<'static, ProviderEvent>, ProviderError> {
            Ok(Box::pin(stream::iter(vec![
                ProviderEvent::TextDelta(self.0.clone()),
                ProviderEvent::Done(FinishReason::Stop),
            ])))
        }
    }

    struct SeededEnv {
        _dir: TempDir,
        sm: Arc<SessionManager>,
        db: Arc<Db>,
        mail: Arc<MailService>,
        sink: Arc<dyn EventSink>,
    }

    fn seeded_env(json_reply: &str) -> SeededEnv {
        let dir = TempDir::new().expect("tempdir");
        let db = Arc::new(Db::open(&dir.path().join("archimedes.db")).unwrap());
        let mail_db = Arc::new(MailDb::open(&dir.path().join("mail.db")).unwrap());
        let store = Arc::new(FileSecretStore::new(dir.path().join("auth.json")));
        let blobs = dir.path().join("mail-blobs");
        let mail_workspace = dir.path().join("mail-workspace");
        // The Chat tenant's parent dir (ADR 0135). `chat-workspace/` is joined onto
        // it by the tenant and created by its START path, so this fixture hands over
        // the parent and nothing else — the same value `lib.rs` passes to
        // `with_chat_workspace`, which is the same `app_data_dir` it passes here.
        let app_data_dir = dir.path().to_path_buf();
        std::fs::create_dir_all(&blobs).unwrap();
        std::fs::create_dir_all(&mail_workspace).unwrap();
        let sink: Arc<dyn EventSink> = Arc::new(NoopSink);
        let mail = Arc::new(MailService::with_components(
            mail_db,
            store,
            blobs,
            mail_workspace,
            sink.clone(),
            reqwest::Client::new(),
        ));
        mail.db()
            .upsert_account(&MailAccount {
                id: "acc_1".into(),
                provider: ProviderKind::FastmailJmap,
                auth_kind: AuthKind::ApiToken,
                email: "alice@fastmail.com".into(),
                display_name: Some("Alice".into()),
                jmap_account_id: Some("u1".into()),
                status: AccountSyncStatus::Idle,
                last_error: None,
                last_synced_at: None,
                credential_backend: "file".into(),
            })
            .unwrap();
        mail.db()
            .upsert_messages_and_rebuild_threads(
                "acc_1",
                &[MailMessage {
                    id: "m1".into(),
                    account_id: "acc_1".into(),
                    thread_id: "t1".into(),
                    mailbox_ids: vec!["mb_inbox".into()],
                    from: vec![EmailAddress {
                        name: Some("Bob".into()),
                        email: "bob@example.com".into(),
                    }],
                    to: vec![],
                    cc: vec![],
                    bcc: vec![],
                    reply_to: vec![],
                    subject: "Hello".into(),
                    received_at: 1_700_000_000_000,
                    sent_at: None,
                    preview: "Bonjour".into(),
                    text_body: Some("Bonjour".into()),
                    html_body_sanitized: None,
                    has_remote_images: false,
                    is_seen: false,
                    is_flagged: false,
                    is_draft: false,
                    smart_category: SmartCategory::People,
                    auth_results: None,
                    list_unsubscribe: None,
                    message_id: None,
                    in_reply_to: vec![],
                    references: vec![],
                    attachments: vec![],
                }],
            )
            .unwrap();

        let reply = json_reply.to_string();
        let mut sm = SessionManager::new(dir.path().to_path_buf());
        sm.attach_db(db.clone());
        sm.set_catalog(ModelCatalog {
            models: vec![Model {
                id: "m1".into(),
                provider: "fake".into(),
                base_url: "http://fake".into(),
                api_key: "sk-test".into(),
                context_window: 128_000,
                cost_per_mtok_in: 0.0,
                cost_per_mtok_out: 0.0,
                supports_tools: true,
                supports_thinking: false,
                thinking_levels: vec![],
                api: Some("openai-completions".into()),
            }],
            default_model: Some("fake/m1".into()),
            compaction: crate::agent::harness::catalog::CompactionConfig::default(),
        });
        sm.set_sink(sink.clone());
        sm.set_provider_factory(move |_m| Box::new(StaticJsonProvider(reply.clone())));
        sm.attach_mail_service(mail.clone());
        // The Chat tenant's second marker (its private workspace), so this fixture
        // can start a Chat Session and the filter has something to hide it with.
        sm.attach_chat_workspace(app_data_dir);
        let sm = Arc::new(sm);
        let wm = {
            let m = sm.clone();
            let m2 = sm.clone();
            Arc::new(WorkerManager::new(
                Arc::new(FixtureFactory),
                Arc::new(move |s, c, p| m.on_worker_crash(&s, c, p)),
                Arc::new(move |s, b, e| m2.on_worker_event(&s, b, e)),
                Arc::new(|_s| None),
            ))
        };
        sm.attach_worker_manager(wm);
        SeededEnv {
            _dir: dir,
            sm,
            db,
            mail,
            sink,
        }
    }

    #[tokio::test]
    async fn mail_ai_session_lifecycle_and_detached_filtering_parity() {
        let SeededEnv {
            _dir,
            sm,
            db,
            mail,
            sink,
        } = seeded_env("{}");
        let space_dir = TempDir::new().unwrap();

        let coding = sm
            .start_session(space_dir.path().to_path_buf(), &sink)
            .await
            .unwrap();
        let mail_sess =
            mail_start_session_inner(&sm, &sink, Some("acc_1".into()), Some("t1".into()))
                .await
                .unwrap();

        let listed_mail = mail_list_sessions_inner(&mail, Some("acc_1"), Some("t1")).unwrap();
        assert_eq!(listed_mail.len(), 1);
        assert_eq!(listed_mail[0].session_id, mail_sess.session_id);
        assert_eq!(listed_mail[0].kind, "mail_sidecar");

        // Equal-key-set parity between list_sessions(true) and session_recency_rows_filtered.
        // ONE narrowed tenant is in play — Mail, started above — so the equality is
        // asserted against a list with a Mail-owned row removed and one coding row
        // left, not against two empty sets agreeing with each other. (Chat used to be
        // the second tenant here; this build has no Chat mode.)
        let listed_ids: HashSet<String> = sm
            .list_sessions(true)
            .await
            .unwrap()
            .into_iter()
            .map(|s| s.session_id)
            .collect();
        let recency_ids: HashSet<String> = session_recency_rows_filtered(
            &db,
            Some(mail.as_ref()),
            sm.chat_workspace_cwd_keys().as_deref(),
        )
        .unwrap()
        .into_iter()
        .map(|r| r.session_id)
        .collect();
        assert_eq!(listed_ids, recency_ids);
        assert!(listed_ids.contains(&coding.session_id));
        assert!(!listed_ids.contains(&mail_sess.session_id));
        assert_eq!(
            listed_ids.len(),
            1,
            "the surviving set is exactly the coding row — a parity check whose two \
             sets are both EMPTY proves nothing: {listed_ids:?}"
        );

        sm.close_session(&mail_sess.session_id).await.unwrap();
        let resumed = mail_resume_session_inner(&sm, &sink, &mail_sess.session_id)
            .await
            .unwrap();
        assert_eq!(resumed.session_id, mail_sess.session_id);

        let _ = sm.close_session(&mail_sess.session_id).await;
        let _ = sm.close_session(&coding.session_id).await;
    }

    #[tokio::test]
    async fn mail_ai_quick_action_inner_commands_roundtrip() {
        let e1 =
            seeded_env(r#"{"summary":"Greeting","keyPoints":["Says hello"],"actionItems":[]}"#);
        let sum = mail_summarize_thread_inner(&e1.sm, &e1.mail, "acc_1", "t1")
            .await
            .unwrap();
        assert_eq!(sum.summary, "Greeting");

        let e2 = seeded_env(r#"{"translatedText":"Hello"}"#);
        let tr = mail_translate_message_inner(&e2.sm, &e2.mail, "acc_1", "m1", "English")
            .await
            .unwrap();
        assert_eq!(tr.translated_text, "Hello");
        assert_eq!(tr.model_used, "fake/m1");

        let e3 = seeded_env(r#"{"riskLevel":"low","summary":"Looks safe","signals":[]}"#);
        let ph = mail_check_phishing_inner(&e3.sm, &e3.mail, "acc_1", "m1")
            .await
            .unwrap();
        assert_eq!(ph.risk_level, "low");

        let e4 = seeded_env(r#"{"subject":"Re: Hello","textBody":"Hi Bob!"}"#);
        let dr = mail_quick_draft_reply_inner(&e4.sm, &e4.mail, "acc_1", "t1", "Say hi back")
            .await
            .unwrap();
        assert_eq!(dr.text_body, "Hi Bob!");
    }
}
