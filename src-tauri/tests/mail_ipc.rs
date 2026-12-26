//! Headless Mail IPC command-surface integration tests via `tauri::test::MockRuntime`.
//!
//! Linux-gated with `#![cfg(target_os = "linux")]` for the same upstream
//! `MockRuntime` macOS SIGSEGV reason documented in `tests/ipc.rs`; platform-neutral
//! coverage of every command's `_inner` function runs unconditionally on all OSes
//! inside `commands::mail::{accounts,messages}::tests`.

#![cfg(target_os = "linux")]

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tauri::Manager;
use tempfile::TempDir;

use fulcrum_lib::mail::db::MailSessionRecord;
use fulcrum_lib::mail::types::{
    AccountSyncStatus, AuthKind, MailAccount, MailSettings, Mailbox, OutboxEntry, ProviderKind,
};
use fulcrum_lib::mail::MailService;
use fulcrum_lib::storage::Db;
use fulcrum_lib::types::SessionInfo;
use fulcrum_lib::{run_event_callback, setup_dirs_with_factory};

struct TestMailApp {
    handle: tauri::AppHandle<tauri::test::MockRuntime>,
    webview: tauri::WebviewWindow<tauri::test::MockRuntime>,
    thread: Option<std::thread::JoinHandle<()>>,
    _dir: TempDir,
}

impl Drop for TestMailApp {
    fn drop(&mut self) {
        let _ = self.webview.close();
        if let Some(th) = self.thread.take() {
            let _ = th.join();
        }
    }
}

fn build_mail_app(use_production_exit: bool) -> TestMailApp {
    let dir = TempDir::new().expect("tempdir for mail ipc test");
    let config_dir = dir.path().to_path_buf();
    let app_data_dir = dir.path().to_path_buf();

    let app = mock_builder()
        .invoke_handler(tauri::generate_handler![
            fulcrum_lib::commands::mail::accounts::mail_list_accounts,
            fulcrum_lib::commands::mail::accounts::mail_list_identities,
            fulcrum_lib::commands::mail::accounts::mail_connect_fastmail_oauth,
            fulcrum_lib::commands::mail::accounts::mail_connect_api_token,
            fulcrum_lib::commands::mail::accounts::mail_disconnect_account,
            fulcrum_lib::commands::mail::accounts::mail_sync_now,
            fulcrum_lib::commands::mail::accounts::mail_get_settings,
            fulcrum_lib::commands::mail::accounts::mail_save_settings,
            fulcrum_lib::commands::mail::messages::mail_list_mailboxes,
            fulcrum_lib::commands::mail::messages::mail_list_threads,
            fulcrum_lib::commands::mail::messages::mail_get_thread,
            fulcrum_lib::commands::mail::messages::mail_search,
            fulcrum_lib::commands::mail::messages::mail_mutate_messages,
            fulcrum_lib::commands::mail::messages::mail_save_draft,
            fulcrum_lib::commands::mail::messages::mail_queue_send,
            fulcrum_lib::commands::mail::messages::mail_cancel_send,
            fulcrum_lib::commands::mail::messages::mail_list_outbox,
            fulcrum_lib::commands::mail::messages::mail_download_attachment,
            fulcrum_lib::commands::mail::ai::mail_start_session,
            fulcrum_lib::commands::mail::ai::mail_resume_session,
            fulcrum_lib::commands::mail::ai::mail_list_sessions,
            fulcrum_lib::commands::mail::ai::mail_summarize_thread,
            fulcrum_lib::commands::mail::ai::mail_translate_message,
            fulcrum_lib::commands::mail::ai::mail_check_phishing,
            fulcrum_lib::commands::mail::ai::mail_quick_draft_reply,
            fulcrum_lib::commands::history::list_sessions,
            fulcrum_lib::commands::history::session_recency,
        ])
        .setup(move |app| {
            setup_dirs_with_factory(app, config_dir.clone(), app_data_dir.clone(), None)
        })
        .build(tauri::generate_context!())
        .expect("mail mock app should build");

    let handle = app.handle().clone();
    let thread = std::thread::spawn(move || {
        if use_production_exit {
            app.run(run_event_callback);
        } else {
            app.run(|_h, _e| {});
        }
    });

    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while std::time::Instant::now() < deadline {
        if handle.try_state::<Arc<MailService>>().is_some()
            && handle
                .try_state::<Arc<fulcrum_lib::agent::SessionManager>>()
                .is_some()
            && handle
                .try_state::<Arc<dyn fulcrum_lib::agent::EventSink>>()
                .is_some()
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(
        handle.try_state::<Arc<MailService>>().is_some()
            && handle
                .try_state::<Arc<fulcrum_lib::agent::SessionManager>>()
                .is_some(),
        "MailService and SessionManager must be managed state after setup_dirs_with_factory"
    );

    let webview = handle
        .get_webview_window("main")
        .expect("main webview window exists");

    TestMailApp {
        handle,
        webview,
        thread: Some(thread),
        _dir: dir,
    }
}

async fn invoke_raw(
    webview: &tauri::WebviewWindow<tauri::test::MockRuntime>,
    cmd: &str,
    body: Value,
) -> Result<Value, Value> {
    let webview = webview.clone();
    let cmd = cmd.to_string();
    tokio::task::spawn_blocking(move || {
        get_ipc_response(
            &webview,
            InvokeRequest {
                cmd,
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: "tauri://localhost".parse().unwrap(),
                body: InvokeBody::Json(body),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
    })
    .await
    .expect("invoke task")
    .map(|b| b.deserialize::<Value>().expect("JSON response"))
}

async fn invoke_ok(
    webview: &tauri::WebviewWindow<tauri::test::MockRuntime>,
    cmd: &str,
    body: Value,
) -> Value {
    invoke_raw(webview, cmd, body)
        .await
        .unwrap_or_else(|e| panic!("command `{cmd}` failed: {e}"))
}

#[tokio::test]
async fn mail_ipc_settings_accounts_and_error_envelope_roundtrip() {
    let app = build_mail_app(false);

    let accounts: Vec<MailAccount> =
        serde_json::from_value(invoke_ok(&app.webview, "mail_list_accounts", json!({})).await)
            .expect("accounts deserialize");
    assert!(accounts.is_empty());

    let defaults: MailSettings =
        serde_json::from_value(invoke_ok(&app.webview, "mail_get_settings", json!({})).await)
            .expect("settings deserialize");
    assert_eq!(defaults, MailSettings::default());

    let updated = MailSettings {
        undo_send_secs: 12,
        ..defaults
    };
    invoke_ok(
        &app.webview,
        "mail_save_settings",
        json!({ "settings": updated }),
    )
    .await;

    let reloaded: MailSettings =
        serde_json::from_value(invoke_ok(&app.webview, "mail_get_settings", json!({})).await)
            .expect("reloaded settings deserialize");
    assert_eq!(reloaded.undo_send_secs, 12);

    let mailboxes: Vec<Mailbox> = serde_json::from_value(
        invoke_ok(
            &app.webview,
            "mail_list_mailboxes",
            json!({ "accountId": "missing" }),
        )
        .await,
    )
    .expect("mailboxes deserialize");
    assert!(mailboxes.is_empty());

    let outbox: Vec<OutboxEntry> = serde_json::from_value(
        invoke_ok(
            &app.webview,
            "mail_list_outbox",
            json!({ "accountId": null }),
        )
        .await,
    )
    .expect("outbox deserialize");
    assert!(outbox.is_empty());

    let err = invoke_raw(
        &app.webview,
        "mail_connect_api_token",
        json!({ "token": "   ", "sessionUrl": null }),
    )
    .await
    .expect_err("blank token must fail");
    assert_eq!(err["kind"], "invalid_input");
    assert!(
        err["message"].as_str().is_some_and(|m| !m.is_empty()),
        "ADR 0063 error message must be non-empty"
    );
}

#[test]
fn exit_run_event_and_relaunch_teardown_shutdown_mail_service() {
    let mut app = build_mail_app(true);
    let service = app.handle.state::<Arc<MailService>>().inner().clone();

    // Relaunch teardown helper calls shutdown_mail + WorkerManager::reap_all synchronously
    // (matching `tests/ipc.rs::the_relaunch_teardown_flushes_the_buffered_rows`).
    fulcrum_lib::commands::update::drain_batch_and_reap_workers(&app.handle);
    // Closing window triggers RunEvent::Exit -> run_event_callback -> shutdown_mail.
    let _ = app.webview.close();
    if let Some(th) = app.thread.take() {
        th.join().expect("mock run thread joins cleanly");
    }

    // Verify shutdown is idempotent on a fresh runtime after both teardown hooks ran.
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("current-thread runtime")
        .block_on(service.shutdown());
}

#[tokio::test]
async fn mail_ai_ipc_surface_and_detached_session_filtering_roundtrip() {
    let app = build_mail_app(false);

    let initial: Vec<MailSessionRecord> = serde_json::from_value(
        invoke_ok(
            &app.webview,
            "mail_list_sessions",
            json!({ "accountId": null, "threadId": null }),
        )
        .await,
    )
    .expect("mail sessions deserialize");
    assert!(initial.is_empty());

    // Starting a mail session with no connected account returns a structured ADR 0063 error.
    let start_err = invoke_raw(
        &app.webview,
        "mail_start_session",
        json!({ "accountId": null, "threadId": null }),
    )
    .await
    .expect_err("no account connected must error");
    assert!(start_err["kind"].as_str().is_some_and(|k| !k.is_empty()));
    assert!(start_err["message"].as_str().is_some_and(|m| !m.is_empty()));

    // Missing thread/message quick actions return ADR 0063 `not_found`.
    for (cmd, body) in [
        (
            "mail_summarize_thread",
            json!({ "accountId": "acc_1", "threadId": "missing" }),
        ),
        (
            "mail_translate_message",
            json!({ "accountId": "acc_1", "messageId": "missing", "targetLanguage": "English" }),
        ),
        (
            "mail_check_phishing",
            json!({ "accountId": "acc_1", "messageId": "missing" }),
        ),
        (
            "mail_quick_draft_reply",
            json!({ "accountId": "acc_1", "threadId": "missing", "instruction": "Say thanks" }),
        ),
    ] {
        let err = invoke_raw(&app.webview, cmd, body)
            .await
            .expect_err("missing mail item must error");
        assert_eq!(err["kind"], "not_found", "unexpected kind for `{cmd}`");
    }

    // Seed one coding session and one mail_sidecar session and verify BOTH list_sessions
    // and session_recency exclude the mail_sidecar session over IPC (ADR 0132).
    let db = app.handle.state::<Arc<Db>>().inner().clone();
    let mail = app.handle.state::<Arc<MailService>>().inner().clone();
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
    for id in ["sess_coding", "sess_mail_sidecar"] {
        db.record_session(&SessionInfo {
            session_id: id.into(),
            cwd: app._dir.path().to_path_buf(),
            capabilities: json!({ "loadSession": true }),
            config_options: None,
            archived: false,
            title: None,
            context_usage: None,
            cost_usd: None,
            is_subagent: false,
        })
        .unwrap();
    }
    mail.db()
        .record_mail_session("sess_mail_sidecar", "acc_1", "t1", "mail_sidecar")
        .unwrap();

    let sessions: Vec<SessionInfo> = serde_json::from_value(
        invoke_ok(
            &app.webview,
            "list_sessions",
            json!({ "includeArchived": true }),
        )
        .await,
    )
    .expect("list_sessions deserialize");
    assert_eq!(
        sessions
            .iter()
            .map(|s| s.session_id.as_str())
            .collect::<Vec<_>>(),
        vec!["sess_coding"]
    );

    let recency = invoke_ok(&app.webview, "session_recency", json!({})).await;
    let recency_ids: Vec<&str> = recency
        .as_array()
        .expect("recency array")
        .iter()
        .filter_map(|v| v["sessionId"].as_str())
        .collect();
    assert_eq!(recency_ids, vec!["sess_coding"]);

    let mail_sessions: Vec<MailSessionRecord> = serde_json::from_value(
        invoke_ok(
            &app.webview,
            "mail_list_sessions",
            json!({ "accountId": "acc_1", "threadId": "t1" }),
        )
        .await,
    )
    .expect("mail_list_sessions deserialize");
    assert_eq!(mail_sessions.len(), 1);
    assert_eq!(mail_sessions[0].session_id, "sess_mail_sidecar");
}
