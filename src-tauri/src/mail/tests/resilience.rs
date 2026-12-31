use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::agent::EventSink;
use crate::mail::auth::fastmail::no_redirect_client;
use crate::mail::auth::FileSecretStore;
use crate::mail::db::{MailDb, MailSyncState};
use crate::mail::error::MailError;
use crate::mail::jmap::client::{CORE, MAIL, SUBMISSION};
use crate::mail::provider::{ChangeSignal, MailProvider, SyncChangesOutcome, SyncDelta};
use crate::mail::service::MailService;
use crate::mail::sync::spawn_account_sync_worker;
use crate::mail::types::{
    AccountSyncStatus, AuthKind, DiscoveredAccount, DraftInput, EmailAddress, MailAccount,
    MailMutation, Mailbox, OutboxStatus, ProviderCapabilities, ProviderKind, RawMailMessage,
    SavedDraft, SearchHit,
};

struct NoopSink;
impl EventSink for NoopSink {
    fn emit(&self, _event: &str, _payload: Value) {}
}

#[derive(Default)]
struct ResilienceProviderState {
    bootstrap_results: VecDeque<Result<SyncDelta, MailError>>,
    changes_results: VecDeque<Result<SyncChangesOutcome, MailError>>,
    submit_results: VecDeque<Result<String, MailError>>,
    blobs: HashMap<String, Vec<u8>>,
    bootstrap_calls: usize,
    changes_calls: usize,
}

struct ResilienceProvider {
    state: Mutex<ResilienceProviderState>,
}

impl ResilienceProvider {
    fn new(state: ResilienceProviderState) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(state),
        })
    }
}

#[async_trait]
impl MailProvider for ResilienceProvider {
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            server_threads: true,
            delta_sync: true,
            push_events: false,
            search_snippets: false,
            identities: true,
            can_submit: true,
            batch_mutations: true,
        }
    }
    async fn discover(&self) -> Result<DiscoveredAccount, MailError> {
        unimplemented!()
    }
    async fn sync_mailboxes(&self) -> Result<(String, Vec<Mailbox>), MailError> {
        Ok(("m0".into(), vec![]))
    }
    async fn bootstrap_sync(&self, _s: i64, _m: u32) -> Result<SyncDelta, MailError> {
        let mut st = self.state.lock().unwrap();
        st.bootstrap_calls += 1;
        st.bootstrap_results
            .pop_front()
            .unwrap_or_else(|| Err(MailError::Network("no fixture".into())))
    }
    async fn sync_changes(
        &self,
        _m: &str,
        _t: &str,
        _e: &str,
    ) -> Result<SyncChangesOutcome, MailError> {
        let mut st = self.state.lock().unwrap();
        st.changes_calls += 1;
        st.changes_results
            .pop_front()
            .unwrap_or_else(|| Err(MailError::Network("no fixture".into())))
    }
    async fn fetch_thread(&self, _tid: &str) -> Result<Vec<RawMailMessage>, MailError> {
        Ok(vec![])
    }
    async fn fetch_emails(&self, _ids: &[String]) -> Result<Vec<RawMailMessage>, MailError> {
        Ok(vec![])
    }
    async fn search(
        &self,
        _q: &str,
        _mb: Option<&str>,
        _sort: crate::mail::types::MailSearchSort,
        _l: u32,
    ) -> Result<Vec<SearchHit>, MailError> {
        Ok(vec![])
    }
    async fn apply_mutations(&self, _ids: &[String], _m: &MailMutation) -> Result<(), MailError> {
        Ok(())
    }
    async fn save_draft(&self, _d: &DraftInput) -> Result<SavedDraft, MailError> {
        unimplemented!()
    }
    async fn delete_draft(&self, _e: &str) -> Result<(), MailError> {
        unimplemented!()
    }
    async fn submit_draft(&self, _d: &str, _i: &str) -> Result<String, MailError> {
        self.state
            .lock()
            .unwrap()
            .submit_results
            .pop_front()
            .unwrap_or_else(|| Ok("sub_ok".into()))
    }
    async fn upload_blob(&self, _m: &str, _b: Vec<u8>) -> Result<String, MailError> {
        Ok("b".into())
    }
    async fn download_blob(&self, blob_id: &str, _name: &str) -> Result<Vec<u8>, MailError> {
        self.state
            .lock()
            .unwrap()
            .blobs
            .get(blob_id)
            .cloned()
            .ok_or_else(|| MailError::NotFound(blob_id.into()))
    }
    async fn subscribe_changes(
        &self,
        _c: CancellationToken,
    ) -> Result<Option<BoxStream<'static, ChangeSignal>>, MailError> {
        Ok(None)
    }
}

fn fixture_account(id: &str) -> MailAccount {
    MailAccount {
        id: id.into(),
        provider: ProviderKind::FastmailJmap,
        auth_kind: AuthKind::ApiToken,
        email: "alice@fastmail.com".into(),
        display_name: Some("Alice".into()),
        jmap_account_id: Some("u1".into()),
        status: AccountSyncStatus::Idle,
        last_error: None,
        last_synced_at: None,
        credential_backend: "file-0600".into(),
    }
}

fn fixture_raw(id: &str, thread_id: &str, subject: &str) -> RawMailMessage {
    RawMailMessage {
        id: id.into(),
        thread_id: thread_id.into(),
        mailbox_ids: vec!["mb_inbox".into()],
        from: vec![EmailAddress {
            name: Some("Alice".into()),
            email: "alice@example.com".into(),
        }],
        to: vec![],
        cc: vec![],
        bcc: vec![],
        reply_to: vec![],
        subject: subject.into(),
        received_at: 1_700_000_000_000,
        sent_at: None,
        preview: "preview".into(),
        text_body: Some("body".into()),
        html_body_raw: None,
        is_seen: false,
        is_flagged: false,
        is_draft: false,
        is_junk: false,
        auth_results_header: None,
        list_unsubscribe: None,
        list_id: None,
        precedence: None,
        auto_submitted: None,
        message_id: None,
        in_reply_to: vec![],
        references: vec![],
        has_calendar_part: false,
        attachments: vec![],
    }
}

fn make_service(cap: Option<u64>) -> (TempDir, Arc<MailService>) {
    let dir = TempDir::new().unwrap();
    let db = Arc::new(MailDb::open(&dir.path().join("mail.db")).unwrap());
    let store = Arc::new(FileSecretStore::new(dir.path().join("auth.json")));
    let mut svc = MailService::with_components(
        db,
        store,
        dir.path().join("mail-blobs"),
        dir.path().join("mail-workspace"),
        Arc::new(NoopSink),
        no_redirect_client().unwrap(),
    );
    if let Some(c) = cap {
        svc = svc.with_blob_cache_cap_bytes(c);
    }
    (dir, Arc::new(svc))
}

#[tokio::test]
async fn needs_full_resync_preserves_existing_cache_when_rebootstrap_fails() {
    let (_dir, service) = make_service(None);
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();
    let initial = SyncDelta {
        mailbox_state: "ms1".into(),
        thread_state: "ts1".into(),
        email_state: "es1".into(),
        upserted_mailboxes: vec![Mailbox {
            id: "mb_inbox".into(),
            account_id: "acc1".into(),
            name: "Inbox".into(),
            parent_id: None,
            role: Some("inbox".into()),
            sort_order: 0,
            total_emails: 1,
            unread_emails: 1,
            total_threads: 1,
            unread_threads: 1,
        }],
        destroyed_mailbox_ids: vec![],
        upserted_messages: vec![fixture_raw("m1", "t1", "Keep me")],
        destroyed_email_ids: vec![],
        thread_email_map: vec![],
    };
    let provider = ResilienceProvider::new(ResilienceProviderState {
        bootstrap_results: VecDeque::from([
            Ok(initial),
            Err(MailError::Network("offline during resync".into())),
        ]),
        changes_results: VecDeque::from([Ok(SyncChangesOutcome::NeedsFullResync)]),
        ..Default::default()
    });
    service.register_provider("acc1", provider).await;

    service.sync_account_now("acc1").await.unwrap();
    assert!(service.get_thread("acc1", "t1").unwrap().is_some());

    let err = service.sync_account_now("acc1").await.unwrap_err();
    assert!(matches!(err, MailError::Network(_)));
    // Local cache MUST remain intact because bootstrap failed before replacement!
    assert!(service.get_thread("acc1", "t1").unwrap().is_some());
}

#[tokio::test]
async fn outbox_transient_errors_requeue_with_exponential_backoff_and_fail_after_3_attempts() {
    let (_dir, service) = make_service(None);
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();
    let provider = ResilienceProvider::new(ResilienceProviderState {
        submit_results: VecDeque::from([
            Err(MailError::Network("err 1".into())),
            Err(MailError::TemporaryAuthLocked("err 2".into())),
            Err(MailError::Network("err 3".into())),
        ]),
        ..Default::default()
    });
    service.register_provider("acc1", provider).await;

    let entry = service
        .queue_send("acc1", "d1", "id1", "Subj", "bob@example.com")
        .unwrap();
    let t0 = entry.send_at_ms;

    // Attempt 1 fails -> requeued with +5s backoff.
    assert_eq!(service.flush_due_outbox_once(t0).await.unwrap(), 0);
    let after1 = service.db().get_outbox_entry(&entry.id).unwrap().unwrap();
    assert_eq!(after1.status, OutboxStatus::Queued);
    assert_eq!(after1.attempts, 1);
    assert_eq!(after1.send_at_ms, t0 + 5_000);

    // Attempt 2 fails -> requeued with +10s backoff.
    assert_eq!(
        service
            .flush_due_outbox_once(after1.send_at_ms)
            .await
            .unwrap(),
        0
    );
    let after2 = service.db().get_outbox_entry(&entry.id).unwrap().unwrap();
    assert_eq!(after2.status, OutboxStatus::Queued);
    assert_eq!(after2.attempts, 2);
    assert_eq!(after2.send_at_ms, after1.send_at_ms + 10_000);

    // Attempt 3 fails -> permanently Failed.
    assert_eq!(
        service
            .flush_due_outbox_once(after2.send_at_ms)
            .await
            .unwrap(),
        0
    );
    let after3 = service.db().get_outbox_entry(&entry.id).unwrap().unwrap();
    assert_eq!(after3.status, OutboxStatus::Failed);
    assert_eq!(after3.attempts, 3);
}

#[tokio::test]
async fn download_attachment_uses_sha256_exempts_new_blob_and_disconnect_clears_blob_dir() {
    let (_dir, service) = make_service(Some(10));
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();
    let mut blobs = HashMap::new();
    blobs.insert("small".into(), vec![1u8; 8]);
    blobs.insert("../tricky/blob".into(), vec![2u8; 16]); // > cap (10)
    let provider = ResilienceProvider::new(ResilienceProviderState {
        blobs,
        ..Default::default()
    });
    service.register_provider("acc1", provider).await;

    let first = service
        .download_attachment("acc1", "small", "a.bin")
        .await
        .unwrap();
    let second = service
        .download_attachment("acc1", "../tricky/blob", "b.bin")
        .await
        .unwrap();
    // Filename is SHA-256 hex digest (64 hex chars + ".blob").
    let fname = second.file_path.file_name().unwrap().to_str().unwrap();
    assert_eq!(fname.len(), 64 + ".blob".len());
    assert!(fname.ends_with(".blob"));
    assert!(
        second.file_path.exists(),
        "newly written blob must not be evicted immediately"
    );
    assert!(!first.file_path.exists(), "older blob must be evicted");

    let account_blob_dir = second.file_path.parent().unwrap().to_path_buf();
    assert!(account_blob_dir.exists());
    service.disconnect_account("acc1").await.unwrap();
    assert!(
        !account_blob_dir.exists(),
        "disconnect_account must remove account blob dir"
    );
}

#[tokio::test]
async fn custom_session_url_persists_across_provider_reconnect_and_shutdown_aborts_hung_tasks() {
    let server = MockServer::start().await;
    let base = server.uri();
    let session_doc = json!({
        "apiUrl": format!("{base}/api"),
        "downloadUrl": format!("{base}/dl/{{accountId}}/{{blobId}}/{{name}}?type={{type}}"),
        "uploadUrl": format!("{base}/up/{{accountId}}/"),
        "eventSourceUrl": format!("{base}/events?types={{types}}&closeafter={{closeafter}}&ping={{ping}}"),
        "username": "custom@example.com",
        "primaryAccounts": { MAIL: "u1", SUBMISSION: "u1" },
        "capabilities": { CORE: {}, MAIL: {}, SUBMISSION: {} }
    });
    Mock::given(method("GET"))
        .and(path("/custom-jmap-session"))
        .respond_with(ResponseTemplate::new(200).set_body_json(session_doc))
        .expect(2) // once on connect_api_token, once on fresh MailService::provider_for
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "methodResponses": [["Identity/get", {"list": []}, "c0"]]
        })))
        .mount(&server)
        .await;

    let (dir, service) = make_service(None);
    let custom_url = format!("{base}/custom-jmap-session");
    let acc = service
        .connect_api_token("tok-123".into(), Some(custom_url.clone()))
        .await
        .unwrap();
    assert_eq!(
        service
            .db()
            .get_account_session_url(&acc.id)
            .unwrap()
            .as_deref(),
        Some(custom_url.as_str())
    );

    // Reopen a fresh MailService sharing the same DB/store — provider_for must use persisted custom_url!
    let fresh = Arc::new(MailService::with_components(
        Arc::new(MailDb::open(&dir.path().join("mail.db")).unwrap()),
        Arc::new(FileSecretStore::new(dir.path().join("auth.json"))),
        dir.path().join("mail-blobs"),
        dir.path().join("mail-workspace"),
        Arc::new(NoopSink),
        no_redirect_client().unwrap(),
    ));
    let _reconnected = fresh.provider_for(&acc.id).await.unwrap();

    // Per-account worker stops cleanly on disconnect, and shutdown aborts hung tasks within ~3s.
    spawn_account_sync_worker(
        fresh.clone(),
        acc.id.clone(),
        &tokio::runtime::Handle::current(),
    );
    fresh.disconnect_account(&acc.id).await.unwrap();

    let hung = tokio::spawn(async {
        std::future::pending::<()>().await;
    });
    fresh.track_task(&tokio::runtime::Handle::current(), hung);
    let start = tokio::time::Instant::now();
    fresh.shutdown().await;
    // THE CEILING IS DERIVED, not hand-copied. It used to be a literal 4 s
    // against a 2.5 s cap — a FIXED 1.5 s margin, so a runner that stalled the
    // drain past it read as a broken abort even though the abort worked. Deriving
    // it from the production constant makes the margin scale with that value, so
    // the two cannot drift apart, and the assertion stays an ELAPSED one because
    // "does shutdown abort a hung task" has no other witness.
    //
    // 3x the cap = 7.5 s of headroom over a 2.5 s drain. The old shape allowed
    // 1.5 s. Registered against CI run `47621511422` (macOS, `push`), which the
    // sibling `pull_request` run `47621517844` passed at the identical commit —
    // one tree, three green legs, one red.
    let ceiling = crate::mail::service::SHUTDOWN_DRAIN_TIMEOUT * 3;
    assert!(
        start.elapsed() < ceiling,
        "shutdown must abort hung tasks after {:?} cap, took {:?} (ceiling {:?})",
        crate::mail::service::SHUTDOWN_DRAIN_TIMEOUT,
        start.elapsed(),
        ceiling
    );
}

#[tokio::test]
async fn delta_sync_repairs_incomplete_local_inbox_once() {
    let (_dir, service) = make_service(None);
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();

    // Seed an existing local cache that only has 1 of 3 Inbox threads (e.g.
    // synced before Inbox-first bootstrap).
    let incomplete_inbox = Mailbox {
        id: "mb_inbox".into(),
        account_id: "acc1".into(),
        name: "Inbox".into(),
        parent_id: None,
        role: Some("inbox".into()),
        sort_order: 0,
        total_emails: 3,
        unread_emails: 1,
        total_threads: 3,
        unread_threads: 1,
    };
    service
        .db()
        .upsert_mailboxes("acc1", std::slice::from_ref(&incomplete_inbox))
        .unwrap();
    service
        .db()
        .upsert_messages_and_rebuild_threads(
            "acc1",
            &[crate::mail::sync::ingest_raw_message(
                "acc1",
                fixture_raw("e1", "t1", "Recent"),
            )],
        )
        .unwrap();
    service
        .db()
        .set_sync_state(&MailSyncState {
            account_id: "acc1".into(),
            mailbox_state: "ms1".into(),
            thread_state: "ts1".into(),
            email_state: "es1".into(),
            updated_at_ms: 1,
        })
        .unwrap();

    let empty_delta = SyncDelta {
        mailbox_state: "ms1".into(),
        thread_state: "ts1".into(),
        email_state: "es1".into(),
        upserted_mailboxes: vec![incomplete_inbox.clone()],
        destroyed_mailbox_ids: vec![],
        upserted_messages: vec![],
        destroyed_email_ids: vec![],
        thread_email_map: vec![],
    };
    let repair_bootstrap = SyncDelta {
        mailbox_state: "ms2".into(),
        thread_state: "ts2".into(),
        email_state: "es2".into(),
        upserted_mailboxes: vec![incomplete_inbox],
        destroyed_mailbox_ids: vec![],
        upserted_messages: vec![
            fixture_raw("e1", "t1", "Recent"),
            fixture_raw("e2", "t2", "Older Inbox 1"),
            fixture_raw("e3", "t3", "Older Inbox 2"),
        ],
        destroyed_email_ids: vec![],
        thread_email_map: vec![],
    };
    let second_delta_inbox = Mailbox {
        id: "mb_inbox".into(),
        account_id: "acc1".into(),
        name: "Inbox".into(),
        parent_id: None,
        role: Some("inbox".into()),
        sort_order: 0,
        total_emails: 4,
        unread_emails: 1,
        total_threads: 4,
        unread_threads: 1,
    };
    let second_delta = SyncDelta {
        mailbox_state: "ms3".into(),
        thread_state: "ts3".into(),
        email_state: "es3".into(),
        upserted_mailboxes: vec![second_delta_inbox],
        destroyed_mailbox_ids: vec![],
        upserted_messages: vec![],
        destroyed_email_ids: vec![],
        thread_email_map: vec![],
    };

    let provider = ResilienceProvider::new(ResilienceProviderState {
        changes_results: VecDeque::from([
            Ok(SyncChangesOutcome::Delta(empty_delta)),
            Ok(SyncChangesOutcome::Delta(second_delta)),
        ]),
        bootstrap_results: VecDeque::from([Ok(repair_bootstrap)]),
        ..Default::default()
    });
    service.register_provider("acc1", provider.clone()).await;

    // First sync runs delta, sees local Inbox has 1 < 3 threads, and triggers
    // a one-shot repair bootstrap that recovers t2 and t3.
    service.sync_account_now("acc1").await.unwrap();
    assert_eq!(provider.state.lock().unwrap().changes_calls, 1);
    assert_eq!(provider.state.lock().unwrap().bootstrap_calls, 1);
    assert_eq!(
        service
            .db()
            .count_threads_in_mailbox("acc1", "mb_inbox")
            .unwrap(),
        3
    );

    // Second sync does NOT loop into another bootstrap even if server count
    // still exceeds local count.
    service.sync_account_now("acc1").await.unwrap();
    assert_eq!(provider.state.lock().unwrap().changes_calls, 2);
    assert_eq!(provider.state.lock().unwrap().bootstrap_calls, 1);
}
