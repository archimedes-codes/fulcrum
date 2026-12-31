use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures_util::stream::{self, BoxStream};
use serde_json::Value;
use tempfile::TempDir;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::agent::EventSink;
use crate::mail::auth::FileSecretStore;
use crate::mail::db::{MailDb, MailSyncState};
use crate::mail::error::MailError;
use crate::mail::provider::{ChangeSignal, MailProvider, SyncChangesOutcome, SyncDelta};
use crate::mail::service::{
    MailService, EVENT_ACCOUNT_STATUS, EVENT_DRAFT_READY, EVENT_OUTBOX_UPDATED, EVENT_SYNC_UPDATED,
};
use crate::mail::sync::start_background_workers;
use crate::mail::types::{
    AccountSyncStatus, AuthKind, DiscoveredAccount, DraftInput, EmailAddress, MailAccount,
    MailMutation, MailSettings, Mailbox, OutboxStatus, ProviderCapabilities, ProviderKind,
    RawMailMessage, SavedDraft, SearchHit, SmartCategory,
};

#[derive(Default)]
struct RecordingSink {
    events: Mutex<Vec<(String, Value)>>,
}

impl RecordingSink {
    fn events_named(&self, name: &str) -> Vec<Value> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, p)| p.clone())
            .collect()
    }

    fn clear(&self) {
        self.events.lock().unwrap().clear();
    }
}

impl EventSink for RecordingSink {
    fn emit(&self, event: &str, payload: Value) {
        self.events
            .lock()
            .unwrap()
            .push((event.to_string(), payload));
    }
}

#[derive(Default)]
struct FakeProviderState {
    bootstrap_results: VecDeque<Result<SyncDelta, MailError>>,
    changes_results: VecDeque<Result<SyncChangesOutcome, MailError>>,
    search_hits: Vec<SearchHit>,
    remote_threads: HashMap<String, Vec<RawMailMessage>>,
    remote_emails: HashMap<String, RawMailMessage>,
    fetch_emails_calls: Vec<Vec<String>>,
    blobs: HashMap<String, Vec<u8>>,
    downloaded_blobs: Vec<String>,
    mutations: Vec<(Vec<String>, MailMutation)>,
    saved_drafts: Vec<DraftInput>,
    submitted_drafts: Vec<(String, String)>,
    bootstrap_calls: usize,
    changes_calls: usize,
    sse_rx: Option<mpsc::UnboundedReceiver<ChangeSignal>>,
}

struct FakeMailProvider {
    state: Mutex<FakeProviderState>,
}

impl FakeMailProvider {
    fn new(state: FakeProviderState) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(state),
        })
    }

    /// The id lists `fetch_emails` was asked for, in order.
    fn fetch_emails_calls(&self) -> Vec<Vec<String>> {
        self.state.lock().unwrap().fetch_emails_calls.clone()
    }
}

#[async_trait]
impl MailProvider for FakeMailProvider {
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            server_threads: true,
            delta_sync: true,
            push_events: true,
            search_snippets: true,
            identities: true,
            can_submit: true,
            batch_mutations: true,
        }
    }

    async fn discover(&self) -> Result<DiscoveredAccount, MailError> {
        Ok(DiscoveredAccount {
            jmap_account_id: "u1".into(),
            email: "alice@fastmail.com".into(),
            display_name: Some("Alice".into()),
            identities: Vec::new(),
            capabilities: self.capabilities(),
        })
    }

    async fn sync_mailboxes(&self) -> Result<(String, Vec<Mailbox>), MailError> {
        Ok(("m0".into(), Vec::new()))
    }

    async fn bootstrap_sync(
        &self,
        _since_ms: i64,
        _max_threads: u32,
    ) -> Result<SyncDelta, MailError> {
        let mut st = self.state.lock().unwrap();
        st.bootstrap_calls += 1;
        st.bootstrap_results
            .pop_front()
            .unwrap_or_else(|| Err(MailError::Protocol("no bootstrap fixture queued".into())))
    }

    async fn sync_changes(
        &self,
        _mailbox_state: &str,
        _thread_state: &str,
        _email_state: &str,
    ) -> Result<SyncChangesOutcome, MailError> {
        let mut st = self.state.lock().unwrap();
        st.changes_calls += 1;
        st.changes_results
            .pop_front()
            .unwrap_or_else(|| Err(MailError::Protocol("no sync_changes fixture queued".into())))
    }

    async fn fetch_thread(&self, thread_id: &str) -> Result<Vec<RawMailMessage>, MailError> {
        let st = self.state.lock().unwrap();
        Ok(st
            .remote_threads
            .get(thread_id)
            .cloned()
            .unwrap_or_default())
    }

    /// Serves the ids the delta sync wants backfilled from `remote_emails`;
    /// unknown ids are skipped, exactly as a server drops a destroyed email.
    async fn fetch_emails(&self, ids: &[String]) -> Result<Vec<RawMailMessage>, MailError> {
        let mut st = self.state.lock().unwrap();
        st.fetch_emails_calls.push(ids.to_vec());
        Ok(ids
            .iter()
            .filter_map(|id| st.remote_emails.get(id).cloned())
            .collect())
    }

    async fn search(
        &self,
        _query: &str,
        _mailbox_id: Option<&str>,
        _sort: crate::mail::types::MailSearchSort,
        _limit: u32,
    ) -> Result<Vec<SearchHit>, MailError> {
        Ok(self.state.lock().unwrap().search_hits.clone())
    }

    async fn apply_mutations(
        &self,
        email_ids: &[String],
        mutation: &MailMutation,
    ) -> Result<(), MailError> {
        self.state
            .lock()
            .unwrap()
            .mutations
            .push((email_ids.to_vec(), mutation.clone()));
        Ok(())
    }

    async fn save_draft(&self, draft: &DraftInput) -> Result<SavedDraft, MailError> {
        let mut st = self.state.lock().unwrap();
        st.saved_drafts.push(draft.clone());
        Ok(SavedDraft {
            draft_email_id: draft
                .draft_id
                .clone()
                .unwrap_or_else(|| format!("draft_{}", st.saved_drafts.len())),
            thread_id: draft.thread_id.clone().unwrap_or_else(|| "th_draft".into()),
            cleanup_warning: None,
        })
    }

    async fn delete_draft(&self, _email_id: &str) -> Result<(), MailError> {
        Ok(())
    }

    async fn submit_draft(
        &self,
        draft_email_id: &str,
        identity_id: &str,
    ) -> Result<String, MailError> {
        self.state
            .lock()
            .unwrap()
            .submitted_drafts
            .push((draft_email_id.to_string(), identity_id.to_string()));
        Ok("sub_1".into())
    }

    async fn upload_blob(&self, _mime_type: &str, _bytes: Vec<u8>) -> Result<String, MailError> {
        Ok("blob_up".into())
    }

    async fn download_blob(&self, blob_id: &str, _name: &str) -> Result<Vec<u8>, MailError> {
        let mut st = self.state.lock().unwrap();
        st.downloaded_blobs.push(blob_id.to_string());
        st.blobs
            .get(blob_id)
            .cloned()
            .ok_or_else(|| MailError::NotFound(format!("blob {blob_id}")))
    }

    async fn subscribe_changes(
        &self,
        _cancel: CancellationToken,
    ) -> Result<Option<BoxStream<'static, ChangeSignal>>, MailError> {
        let rx = self.state.lock().unwrap().sse_rx.take();
        Ok(rx.map(|rx| {
            Box::pin(stream::unfold(rx, |mut rx| async move {
                rx.recv().await.map(|sig| (sig, rx))
            })) as BoxStream<'static, ChangeSignal>
        }))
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

fn fixture_mailbox(account_id: &str, id: &str, name: &str, role: Option<&str>) -> Mailbox {
    Mailbox {
        id: id.into(),
        account_id: account_id.into(),
        name: name.into(),
        parent_id: None,
        role: role.map(str::to_string),
        sort_order: 0,
        total_emails: 1,
        unread_emails: 1,
        total_threads: 1,
        unread_threads: 1,
    }
}

fn fixture_raw_msg(id: &str, thread_id: &str, from_email: &str, subject: &str) -> RawMailMessage {
    RawMailMessage {
        id: id.into(),
        thread_id: thread_id.into(),
        // BOTH mailboxes on purpose: the junk mirror must be a SET DIFFERENCE
        // (leave INBOX, keep everything else), and a wholesale-replacement
        // mirror passes an inbox-only fixture while corrupting this one. m1's
        // Archive call strips INBOX first, so it is m2 that actually exercises
        // the arm's INBOX `retain`.
        mailbox_ids: vec!["mb_inbox".into(), "mb_archive".into()],
        from: vec![EmailAddress {
            name: Some("Sender".into()),
            email: from_email.into(),
        }],
        to: vec![EmailAddress {
            name: Some("Alice".into()),
            email: "alice@fastmail.com".into(),
        }],
        cc: Vec::new(),
        bcc: Vec::new(),
        reply_to: Vec::new(),
        subject: subject.into(),
        received_at: 1_700_000_000_000,
        sent_at: Some(1_700_000_000_000),
        preview: "preview snippet".into(),
        text_body: Some(format!("Body for {subject}")),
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
        in_reply_to: Vec::new(),
        references: Vec::new(),
        has_calendar_part: false,
        attachments: Vec::new(),
    }
}

fn make_service(cap_bytes: Option<u64>) -> (TempDir, Arc<MailService>, Arc<RecordingSink>) {
    let dir = TempDir::new().unwrap();
    let db = Arc::new(MailDb::open(&dir.path().join("mail.db")).unwrap());
    let store = Arc::new(FileSecretStore::new(dir.path().join("email-auth.json")));
    let sink = Arc::new(RecordingSink::default());
    let mut svc = MailService::with_components(
        db,
        store,
        dir.path().join("mail-blobs"),
        dir.path().join("mail-workspace"),
        sink.clone(),
        reqwest::Client::new(),
    );
    if let Some(cap) = cap_bytes {
        svc = svc.with_blob_cache_cap_bytes(cap);
    }
    (dir, Arc::new(svc), sink)
}

#[tokio::test]
async fn bootstrap_sync_classifies_sanitizes_indexes_fts_and_emits_event() {
    let (_dir, service, sink) = make_service(None);
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();

    let mut newsletter = fixture_raw_msg("m1", "t1", "editor@digest.dev", "Weekly Rust Digest");
    newsletter.list_unsubscribe = Some("<https://digest.dev/unsub>".into());
    newsletter.auth_results_header =
        Some("mx.fastmail.com; spf=pass; dkim=pass; dmarc=pass".into());
    newsletter.html_body_raw = Some(
        r#"<div><script>alert('xss')</script><img src="https://track.test/pixel.gif"><p>Hello Rustaceans</p></div>"#
            .into(),
    );
    newsletter.text_body = Some("Hello Rustaceans quarterly kernel notes".into());

    let mut invite = fixture_raw_msg("m2", "t2", "bob@example.com", "Design Review");
    invite.has_calendar_part = true;

    let delta = SyncDelta {
        mailbox_state: "ms1".into(),
        thread_state: "ts1".into(),
        email_state: "es1".into(),
        upserted_mailboxes: vec![fixture_mailbox("acc1", "mb_inbox", "Inbox", Some("inbox"))],
        destroyed_mailbox_ids: Vec::new(),
        upserted_messages: vec![newsletter, invite],
        destroyed_email_ids: Vec::new(),
        thread_email_map: Vec::new(),
    };

    let provider = FakeMailProvider::new(FakeProviderState {
        bootstrap_results: VecDeque::from([Ok(delta)]),
        ..Default::default()
    });
    service.register_provider("acc1", provider).await;

    service.sync_account_now("acc1").await.unwrap();

    let t1 = service.get_thread("acc1", "t1").unwrap().unwrap();
    assert_eq!(t1.summary.smart_category, SmartCategory::Newsletters);
    let msg = &t1.messages[0];
    assert!(msg.has_remote_images);
    let html = msg.html_body_sanitized.as_deref().unwrap();
    assert!(!html.contains("<script"));
    assert!(html.contains("data-remote-src=\"https://track.test/pixel.gif\""));
    assert_eq!(
        msg.auth_results.as_ref().and_then(|a| a.dkim.as_deref()),
        Some("pass")
    );

    let t2 = service.get_thread("acc1", "t2").unwrap().unwrap();
    assert_eq!(t2.summary.smart_category, SmartCategory::Invitations);

    let hits = service
        .search("acc1", "kernel", None, false, false, 10)
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, "t1");

    let sync_events = sink.events_named(EVENT_SYNC_UPDATED);
    assert_eq!(sync_events.len(), 1);
    assert_eq!(sync_events[0]["accountId"], "acc1");
    assert_eq!(sync_events[0]["upsertedMessages"], 2);

    let acc = service.db().get_account("acc1").unwrap().unwrap();
    assert_eq!(acc.status, AccountSyncStatus::Idle);
    assert!(acc.last_synced_at.is_some());
}

/// A service holding sync state — so the next `sync_account_now` takes the delta
/// path — wired to a provider that answers one queued delta and serves `e1..e3`
/// of thread `t9` by id.
async fn delta_service(
    thread_email_map: Vec<(&str, Vec<String>)>,
) -> (TempDir, Arc<MailService>, Arc<FakeMailProvider>) {
    let (_dir, service, _sink) = make_service(None);
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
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
    let delta = SyncDelta {
        mailbox_state: "ms2".into(),
        thread_state: "ts2".into(),
        email_state: "es2".into(),
        upserted_mailboxes: Vec::new(),
        destroyed_mailbox_ids: Vec::new(),
        upserted_messages: vec![fixture_raw_msg("e3", "t9", "bob@example.com", "Re: Old")],
        destroyed_email_ids: Vec::new(),
        thread_email_map: thread_email_map
            .into_iter()
            .map(|(t, ids)| (t.to_string(), ids))
            .collect(),
    };
    let remote_emails = ["e1", "e2", "e3"]
        .iter()
        .map(|id| {
            (
                (*id).to_string(),
                fixture_raw_msg(id, "t9", "bob@example.com", "Old"),
            )
        })
        .collect();
    let provider = FakeMailProvider::new(FakeProviderState {
        changes_results: VecDeque::from([Ok(SyncChangesOutcome::Delta(delta))]),
        remote_emails,
        ..Default::default()
    });
    let handle = provider.clone();
    service.register_provider("acc1", provider).await;
    (_dir, service, handle)
}

/// A reply to a thread older than the local cache arrives with the provider's
/// `thread_email_map` naming the WHOLE membership. Only the new message comes in
/// `upserted_messages`, so without a backfill the local thread is created as a
/// one-message stub and the older history is missing forever.
#[tokio::test]
async fn delta_sync_backfills_missing_thread_membership() {
    let (_dir, service, _provider) =
        delta_service(vec![("t9", vec!["e1".into(), "e2".into(), "e3".into()])]).await;
    service.sync_account_now("acc1").await.unwrap();

    let thread = service.get_thread("acc1", "t9").unwrap().unwrap();
    let ids: Vec<String> = thread.messages.iter().map(|m| m.id.clone()).collect();
    assert_eq!(
        ids,
        vec!["e1".to_string(), "e2".to_string(), "e3".to_string()],
        "the whole membership of a changed thread must be local, not just its reply"
    );
}

/// Backfill is bounded: an over-large thread is skipped rather than allowed to
/// stall the delta sync that carried a perfectly normal reply.
#[tokio::test]
async fn delta_sync_skips_backfill_for_oversized_threads() {
    let huge: Vec<String> = (0..5_001).map(|i| format!("big{i}")).collect();
    let (_dir, service, provider) = delta_service(vec![
        ("huge", huge),
        ("t9", vec!["e1".into(), "e2".into(), "e3".into()]),
    ])
    .await;
    service.sync_account_now("acc1").await.unwrap();

    // The oversized thread is neither fetched nor persisted; the normal one is.
    assert!(service.db().get_thread("acc1", "huge").unwrap().is_none());
    assert_eq!(
        service
            .get_thread("acc1", "t9")
            .unwrap()
            .unwrap()
            .messages
            .len(),
        3
    );
    let asked: Vec<String> = provider
        .fetch_emails_calls()
        .concat()
        .iter()
        .filter(|id| id.starts_with("big"))
        .cloned()
        .collect();
    assert!(asked.is_empty(), "the oversized thread must not be fetched");
}

#[tokio::test]
async fn needs_full_resync_triggers_clean_rebootstrap() {
    let (_dir, service, _sink) = make_service(None);
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();

    let first_bootstrap = SyncDelta {
        mailbox_state: "ms1".into(),
        thread_state: "ts1".into(),
        email_state: "es1".into(),
        upserted_mailboxes: vec![fixture_mailbox("acc1", "mb_inbox", "Inbox", Some("inbox"))],
        destroyed_mailbox_ids: Vec::new(),
        upserted_messages: vec![fixture_raw_msg(
            "m_old",
            "t_old",
            "old@example.com",
            "Stale",
        )],
        destroyed_email_ids: Vec::new(),
        thread_email_map: Vec::new(),
    };
    let fresh_bootstrap = SyncDelta {
        mailbox_state: "ms2".into(),
        thread_state: "ts2".into(),
        email_state: "es2".into(),
        upserted_mailboxes: vec![fixture_mailbox("acc1", "mb_inbox", "Inbox", Some("inbox"))],
        destroyed_mailbox_ids: Vec::new(),
        upserted_messages: vec![fixture_raw_msg(
            "m_new",
            "t_new",
            "new@example.com",
            "Fresh",
        )],
        destroyed_email_ids: Vec::new(),
        thread_email_map: Vec::new(),
    };

    let provider = FakeMailProvider::new(FakeProviderState {
        bootstrap_results: VecDeque::from([Ok(first_bootstrap), Ok(fresh_bootstrap)]),
        changes_results: VecDeque::from([Ok(SyncChangesOutcome::NeedsFullResync)]),
        ..Default::default()
    });
    service.register_provider("acc1", provider.clone()).await;

    service.sync_account_now("acc1").await.unwrap();
    assert!(service.get_thread("acc1", "t_old").unwrap().is_some());

    // Second sync invokes sync_changes -> NeedsFullResync -> clean re-bootstrap.
    service.sync_account_now("acc1").await.unwrap();

    assert_eq!(provider.state.lock().unwrap().changes_calls, 1);
    assert_eq!(provider.state.lock().unwrap().bootstrap_calls, 2);
    assert!(service.get_thread("acc1", "t_old").unwrap().is_none());
    assert!(service.get_thread("acc1", "t_new").unwrap().is_some());
    let state = service.db().get_sync_state("acc1").unwrap().unwrap();
    assert_eq!(state.email_state, "es2");
}

#[tokio::test]
async fn queue_send_and_cancel_send_prevents_provider_submission() {
    let (_dir, service, sink) = make_service(None);
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();
    let provider = FakeMailProvider::new(FakeProviderState::default());
    service.register_provider("acc1", provider.clone()).await;

    let entry = service
        .queue_send("acc1", "draft_1", "id_1", "Hello", "bob@example.com")
        .unwrap();
    assert_eq!(entry.status, OutboxStatus::Queued);
    assert!(entry.send_at_ms > entry.created_at_ms);

    let cancelled = service.cancel_send(&entry.id).unwrap();
    assert!(cancelled);
    assert!(!service.cancel_send(&entry.id).unwrap());

    // Even well after send_at_ms, flushing delivers nothing.
    let sent = service
        .flush_due_outbox_once(entry.send_at_ms + 60_000)
        .await
        .unwrap();
    assert_eq!(sent, 0);
    assert!(provider.state.lock().unwrap().submitted_drafts.is_empty());

    let outbox_events = sink.events_named(EVENT_OUTBOX_UPDATED);
    assert_eq!(outbox_events.len(), 2);
    assert_eq!(outbox_events[0]["status"], "queued");
    assert_eq!(outbox_events[1]["status"], "cancelled");
}

#[tokio::test]
async fn flush_due_outbox_once_delivers_due_entry_and_emits_event() {
    let (_dir, service, sink) = make_service(None);
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();
    let provider = FakeMailProvider::new(FakeProviderState::default());
    service.register_provider("acc1", provider.clone()).await;

    let entry = service
        .queue_send("acc1", "draft_42", "id_7", "Ship it", "team@example.com")
        .unwrap();
    sink.clear();

    // Not due yet before send_at_ms.
    assert_eq!(
        service
            .flush_due_outbox_once(entry.send_at_ms - 1)
            .await
            .unwrap(),
        0
    );
    assert!(provider.state.lock().unwrap().submitted_drafts.is_empty());

    // Due at send_at_ms.
    assert_eq!(
        service
            .flush_due_outbox_once(entry.send_at_ms)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        provider.state.lock().unwrap().submitted_drafts,
        vec![("draft_42".to_string(), "id_7".to_string())]
    );
    let stored = service.db().get_outbox_entry(&entry.id).unwrap().unwrap();
    assert_eq!(stored.status, OutboxStatus::Sent);

    let outbox_events = sink.events_named(EVENT_OUTBOX_UPDATED);
    assert_eq!(outbox_events.len(), 1);
    assert_eq!(outbox_events[0]["status"], "sent");
}

#[tokio::test]
async fn download_attachment_caches_and_evicts_oldest_files_above_cap() {
    let (_dir, service, _sink) = make_service(Some(20));
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();

    let mut blobs = HashMap::new();
    blobs.insert("b1".into(), vec![1u8; 10]);
    blobs.insert("b2".into(), vec![2u8; 10]);
    blobs.insert("b3".into(), vec![3u8; 10]);

    let provider = FakeMailProvider::new(FakeProviderState {
        blobs,
        ..Default::default()
    });
    service.register_provider("acc1", provider.clone()).await;

    let first = service
        .download_attachment("acc1", "b1", "one.bin")
        .await
        .unwrap();
    assert_eq!(first.bytes, vec![1u8; 10]);
    assert!(first.file_path.exists());

    // Second fetch of b1 serves from cache without hitting provider again.
    let cached = service
        .download_attachment("acc1", "b1", "one.bin")
        .await
        .unwrap();
    assert_eq!(cached.bytes, vec![1u8; 10]);
    assert_eq!(provider.state.lock().unwrap().downloaded_blobs, vec!["b1"]);

    // Download b2 (total 20 bytes <= cap 20).
    let second = service
        .download_attachment("acc1", "b2", "two.bin")
        .await
        .unwrap();
    assert!(first.file_path.exists());
    assert!(second.file_path.exists());

    // Download b3 (total 30 bytes > cap 20 -> oldest b1 evicted from DB & disk).
    let third = service
        .download_attachment("acc1", "b3", "three.bin")
        .await
        .unwrap();
    assert!(
        !first.file_path.exists(),
        "evicted blob file must be deleted"
    );
    assert!(service.db().get_blob("acc1", "b1").unwrap().is_none());
    assert!(second.file_path.exists());
    assert!(third.file_path.exists());
}

#[tokio::test]
async fn save_draft_persists_via_provider_and_emits_draft_ready() {
    let (_dir, service, sink) = make_service(None);
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();
    let provider = FakeMailProvider::new(FakeProviderState::default());
    service.register_provider("acc1", provider.clone()).await;

    let draft = DraftInput {
        draft_id: None,
        account_id: "acc1".into(),
        identity_id: Some("id_1".into()),
        in_reply_to: None,
        references: Vec::new(),
        thread_id: Some("t9".into()),
        to: vec![EmailAddress {
            name: Some("Bob".into()),
            email: "bob@example.com".into(),
        }],
        cc: Vec::new(),
        bcc: Vec::new(),
        subject: "Re: Proposal".into(),
        text_body: "Looks good!".into(),
        html_body: None,
        attachment_blob_ids: Vec::new(),
        attachments: Vec::new(),
    };

    // UI auto-save (emit_ready = false) must NOT emit mail:draft-ready.
    let ui_saved = service.save_draft(&draft, false).await.unwrap();
    assert_eq!(ui_saved.draft_email_id, "draft_1");
    assert!(sink.events_named(EVENT_DRAFT_READY).is_empty());

    // Agent save (emit_ready = true) emits mail:draft-ready.
    let saved = service.save_draft(&draft, true).await.unwrap();
    assert_eq!(saved.draft_email_id, "draft_2");
    assert_eq!(saved.thread_id, "t9");

    let events = sink.events_named(EVENT_DRAFT_READY);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["accountId"], "acc1");
    assert_eq!(events[0]["draftEmailId"], "draft_2");
    assert_eq!(events[0]["threadId"], "t9");
    assert_eq!(events[0]["subject"], "Re: Proposal");
}

#[tokio::test]
async fn mutate_messages_updates_provider_db_and_emits_sync_updated() {
    let (_dir, service, sink) = make_service(None);
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();

    let delta = SyncDelta {
        mailbox_state: "ms1".into(),
        thread_state: "ts1".into(),
        email_state: "es1".into(),
        upserted_mailboxes: vec![
            fixture_mailbox("acc1", "mb_inbox", "Inbox", Some("inbox")),
            fixture_mailbox("acc1", "mb_archive", "Archive", Some("archive")),
            // Seeded with the bootstrap, NOT registered just before the junk
            // calls: the mirror arm is gated on `if let Some(junk_id)`, so an
            // absent junk role turns the whole arm into a no-op and every junk
            // assertion below would pass against an implementation that never ran.
            fixture_mailbox("acc1", "mb_junk", "Junk", Some("junk")),
        ],
        destroyed_mailbox_ids: Vec::new(),
        upserted_messages: vec![
            fixture_raw_msg("m1", "t1", "bob@example.com", "Hello"),
            // t1's summary `mailbox_ids` is the UNION over the thread's messages,
            // so a second message in t1 would widen that union and mask a
            // per-message disagreement. m2 therefore lives in its own thread, and
            // is never archived — see the junk assertions below.
            fixture_raw_msg("m2", "t2", "carol@example.com", "Second"),
        ],
        destroyed_email_ids: Vec::new(),
        thread_email_map: Vec::new(),
    };

    let provider = FakeMailProvider::new(FakeProviderState {
        bootstrap_results: VecDeque::from([Ok(delta)]),
        ..Default::default()
    });
    service.register_provider("acc1", provider.clone()).await;
    service.sync_account_now("acc1").await.unwrap();
    sink.clear();

    service
        .mutate_messages(
            "acc1",
            &["m1".into()],
            MailMutation::MarkSeen { seen: true },
        )
        .await
        .unwrap();
    service
        .mutate_messages("acc1", &["m1".into()], MailMutation::Archive)
        .await
        .unwrap();

    let thread = service.get_thread("acc1", "t1").unwrap().unwrap();
    assert_eq!(thread.summary.unread_count, 0);
    assert_eq!(thread.summary.mailbox_ids, vec!["mb_archive".to_string()]);

    // THE JUNK MIRROR, on a message that is in MORE THAN ONE mailbox (the
    // fixture's m1 starts in [inbox, archive]): junking must leave INBOX and
    // keep Archive — [archive, junk] sorted — not replace the set with [junk];
    // un-junking must then drop Junk and re-join INBOX, [archive, inbox].
    service
        .db()
        .upsert_mailboxes(
            "acc1",
            &[fixture_mailbox("acc1", "mb_junk", "Junk", Some("junk"))],
        )
        .unwrap();
    service
        .mutate_messages("acc1", &["m1".into()], MailMutation::Junk { junk: true })
        .await
        .unwrap();
    let thread = service.get_thread("acc1", "t1").unwrap().unwrap();
    assert_eq!(
        thread.summary.mailbox_ids,
        vec!["mb_archive".to_string(), "mb_junk".to_string()],
        "junking a multi-mailbox message must be a set difference, not a replacement"
    );
    // The mirror moves `is_junk` as well as the membership, or the local row
    // disagrees with the `$junk` keyword the wire wrote and the next delta snaps
    // the flag back. Asserted on the MESSAGE: the summary's `mailbox_ids` is a
    // union over the thread, so it cannot show a per-message disagreement.
    assert!(
        thread
            .messages
            .iter()
            .find(|m| m.id == "m1")
            .expect("m1 must be in the thread detail")
            .is_junk,
        "junking must set is_junk on the message, not only on the wire"
    );
    // m2 is in [inbox, archive] and is never archived, so junking it is the only
    // thing that exercises the arm's `retain(|id| id != inbox_id)`. m1 was
    // stripped of INBOX by Archive, so its own junk call cannot exercise it.
    service
        .mutate_messages("acc1", &["m2".into()], MailMutation::Junk { junk: true })
        .await
        .unwrap();
    let t2 = service.get_thread("acc1", "t2").unwrap().unwrap();
    assert_eq!(
        t2.messages
            .iter()
            .find(|m| m.id == "m2")
            .expect("m2 must be in the thread detail")
            .mailbox_ids,
        vec!["mb_archive".to_string(), "mb_junk".to_string()],
        "junking a message that still holds INBOX must drop INBOX and keep the rest"
    );
    service
        .mutate_messages("acc1", &["m1".into()], MailMutation::Junk { junk: false })
        .await
        .unwrap();
    let thread = service.get_thread("acc1", "t1").unwrap().unwrap();
    assert_eq!(
        thread.summary.mailbox_ids,
        vec!["mb_archive".to_string(), "mb_inbox".to_string()],
        "un-junking must leave Junk and re-join INBOX"
    );
    assert!(
        !thread
            .messages
            .iter()
            .find(|m| m.id == "m1")
            .expect("m1 must be in the thread detail")
            .is_junk,
        "un-junking must clear is_junk on the message"
    );

    // Five mutate_messages calls (MarkSeen, Archive, junk m1, junk m2, un-junk
    // m1) and five sync-updated emissions.
    assert_eq!(provider.state.lock().unwrap().mutations.len(), 5);
    assert_eq!(sink.events_named(EVENT_SYNC_UPDATED).len(), 5);
}

#[tokio::test]
async fn search_deduplicates_local_fts_and_remote_hits() {
    let (_dir, service, _sink) = make_service(None);
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();

    let local_delta = SyncDelta {
        mailbox_state: "ms1".into(),
        thread_state: "ts1".into(),
        email_state: "es1".into(),
        upserted_mailboxes: vec![fixture_mailbox("acc1", "mb_inbox", "Inbox", Some("inbox"))],
        destroyed_mailbox_ids: Vec::new(),
        upserted_messages: vec![fixture_raw_msg(
            "m1",
            "t1",
            "bob@example.com",
            "Invoice alpha",
        )],
        destroyed_email_ids: Vec::new(),
        thread_email_map: Vec::new(),
    };

    let mut remote_threads = HashMap::new();
    remote_threads.insert(
        "t2".into(),
        vec![fixture_raw_msg(
            "m2",
            "t2",
            "carol@example.com",
            "Invoice beta",
        )],
    );

    let provider = FakeMailProvider::new(FakeProviderState {
        bootstrap_results: VecDeque::from([Ok(local_delta)]),
        search_hits: vec![
            SearchHit {
                email_id: "m1".into(),
                thread_id: "t1".into(),
                subject_snippet: None,
                preview_snippet: None,
            },
            SearchHit {
                email_id: "m2".into(),
                thread_id: "t2".into(),
                subject_snippet: None,
                preview_snippet: None,
            },
        ],
        remote_threads,
        ..Default::default()
    });
    service.register_provider("acc1", provider).await;
    service.sync_account_now("acc1").await.unwrap();

    let hits = service
        .search("acc1", "Invoice", None, false, true, 10)
        .await
        .unwrap();
    let ids: Vec<&str> = hits.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, vec!["t1", "t2"]);
}

#[tokio::test]
async fn sync_errors_map_auth_status_and_emit_account_status() {
    let (_dir, service, sink) = make_service(None);
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();

    let provider = FakeMailProvider::new(FakeProviderState {
        bootstrap_results: VecDeque::from([
            Err(MailError::TemporaryAuthLocked("locked".into())),
            Err(MailError::AuthRequired("revoked".into())),
        ]),
        ..Default::default()
    });
    service.register_provider("acc1", provider).await;

    let err1 = service.sync_account_now("acc1").await.unwrap_err();
    assert!(matches!(err1, MailError::TemporaryAuthLocked(_)));
    assert_eq!(
        service.db().get_account("acc1").unwrap().unwrap().status,
        AccountSyncStatus::TempLocked
    );

    let err2 = service.sync_account_now("acc1").await.unwrap_err();
    assert!(matches!(err2, MailError::AuthRequired(_)));
    assert_eq!(
        service.db().get_account("acc1").unwrap().unwrap().status,
        AccountSyncStatus::AuthRequired
    );
    assert!(!sink.events_named(EVENT_ACCOUNT_STATUS).is_empty());
}

#[tokio::test]
async fn background_workers_react_to_sse_and_shutdown_cleanly() {
    let (_dir, service, _sink) = make_service(None);
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();

    let (sse_tx, sse_rx) = mpsc::unbounded_channel();
    let initial = SyncDelta {
        mailbox_state: "ms1".into(),
        thread_state: "ts1".into(),
        email_state: "es1".into(),
        upserted_mailboxes: vec![fixture_mailbox("acc1", "mb_inbox", "Inbox", Some("inbox"))],
        destroyed_mailbox_ids: Vec::new(),
        upserted_messages: vec![fixture_raw_msg("m1", "t1", "bob@example.com", "Initial")],
        destroyed_email_ids: Vec::new(),
        thread_email_map: Vec::new(),
    };
    let push_delta = SyncDelta {
        mailbox_state: "ms2".into(),
        thread_state: "ts2".into(),
        email_state: "es2".into(),
        upserted_mailboxes: Vec::new(),
        destroyed_mailbox_ids: Vec::new(),
        upserted_messages: vec![fixture_raw_msg("m2", "t2", "bob@example.com", "Pushed")],
        destroyed_email_ids: Vec::new(),
        thread_email_map: Vec::new(),
    };

    let provider = FakeMailProvider::new(FakeProviderState {
        bootstrap_results: VecDeque::from([Ok(initial)]),
        changes_results: VecDeque::from([Ok(SyncChangesOutcome::Delta(push_delta))]),
        sse_rx: Some(sse_rx),
        ..Default::default()
    });
    service.register_provider("acc1", provider).await;

    start_background_workers(service.clone(), tokio::runtime::Handle::current());

    // Wait for initial sync to finish, then send an SSE ChangeSignal.
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            if service.get_thread("acc1", "t1").unwrap().is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("initial background sync should complete");

    sse_tx
        .send(ChangeSignal {
            account_id: "acc1".into(),
            changed_types: vec!["Email".into()],
        })
        .unwrap();

    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            if service.get_thread("acc1", "t2").unwrap().is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("SSE push signal should trigger delta sync");

    service.shutdown().await;
}

#[test]
fn mail_service_open_sets_workspace_dir_and_settings_round_trip() {
    let dir = TempDir::new().unwrap();
    let sink = Arc::new(RecordingSink::default());
    let svc = MailService::open(dir.path(), sink).unwrap();
    assert_eq!(svc.mail_workspace_dir(), dir.path().join("mail-workspace"));
    assert!(svc.mail_workspace_dir().is_dir());

    let mut settings = svc.get_settings().unwrap();
    assert_eq!(settings, MailSettings::default());
    settings.undo_send_secs = 15;
    svc.save_settings(&settings).unwrap();
    assert_eq!(svc.get_settings().unwrap().undo_send_secs, 15);
    assert!(svc.mail_sidecar_session_ids().unwrap().is_empty());
    assert!(svc.list_active_outbox(None).unwrap().is_empty());
}

#[tokio::test]
async fn connect_api_token_rejects_empty_and_disconnect_cleans_up_account() {
    let (_dir, service, sink) = make_service(None);
    let err = service
        .connect_api_token("   ".into(), None)
        .await
        .unwrap_err();
    assert!(matches!(err, MailError::InvalidInput(_)));

    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();
    assert_eq!(service.list_accounts().unwrap().len(), 1);
    service.disconnect_account("acc1").await.unwrap();
    assert!(service.list_accounts().unwrap().is_empty());

    let events = sink.events_named(EVENT_ACCOUNT_STATUS);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["accountId"], "acc1");
    assert_eq!(events[0]["disconnected"], true);
}

/// ADR 0132's disconnect leak.
///
/// `MailDb::delete_account` cascades `mail_sessions`; `fulcrum.db` has no
/// foreign key to it, and EVERY reader that hides a Mail Session reads the
/// `mail_sidecar` marker in `mail.db`. So without an explicit delete the
/// Fulcrum row survives UNMARKED — indistinguishable from an ordinary coding
/// Session in the sidebar and in Settings -> Detached, and resumable with the
/// full coding toolset.
#[tokio::test]
async fn disconnect_account_deletes_its_mail_sidecar_sessions_from_fulcrum_db() {
    use crate::storage::Db;
    use crate::types::SessionInfo;

    let dir = TempDir::new().unwrap();
    let app_db = Arc::new(Db::open(&dir.path().join("fulcrum.db")).unwrap());
    let sink = Arc::new(RecordingSink::default());
    let service = Arc::new(
        MailService::with_components(
            Arc::new(MailDb::open(&dir.path().join("mail.db")).unwrap()),
            Arc::new(FileSecretStore::new(dir.path().join("email-auth.json"))),
            dir.path().join("mail-blobs"),
            dir.path().join("mail-workspace"),
            sink,
            reqwest::Client::new(),
        )
        .with_fulcrum_db(app_db.clone()),
    );

    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();
    service
        .db()
        .upsert_account(&fixture_account("acc2"))
        .unwrap();

    let record = |id: &str, cwd: &str| {
        app_db
            .record_session(&SessionInfo {
                session_id: id.into(),
                cwd: std::path::PathBuf::from(cwd),
                capabilities: serde_json::json!({}),
                config_options: None,
                archived: false,
                title: None,
                context_usage: None,
                cost_usd: None,
                is_subagent: false,
            })
            .unwrap();
    };
    record("ses_sidecar", "/tmp/mail-workspace");
    record("ses_handoff", "/tmp/mail-workspace");
    record("ses_coding", "/tmp/some-space");
    service
        .db()
        .record_mail_session("ses_sidecar", "acc1", "t1", "mail_sidecar")
        .unwrap();
    service
        .db()
        .record_mail_session("ses_handoff", "acc1", "t1", "space_handoff")
        .unwrap();

    service.disconnect_account("acc1").await.unwrap();

    let survivors: Vec<String> = app_db
        .list_sessions(true)
        .unwrap()
        .into_iter()
        .map(|r| r.id)
        .collect();
    assert!(
        !survivors.contains(&"ses_sidecar".to_string()),
        "a disconnected account's Mail Session must not survive in fulcrum.db: {survivors:?}"
    );
    // A `space_handoff` row records a real CODING Session the user opened from an
    // email. That Session outlives the mail account that seeded it, and deleting
    // its transcript because an unrelated account was removed is data loss.
    assert!(
        survivors.contains(&"ses_handoff".to_string()),
        "a space_handoff coding Session must survive its mail account's disconnect: {survivors:?}"
    );
    assert!(survivors.contains(&"ses_coding".to_string()));

    // The marker rows themselves are gone with the account (the cascade), so the
    // handoff row is now exactly the unmarked-but-legitimate shape the `cwd`
    // backstop is built to leave alone: its cwd is not the mail workspace.
    assert!(service
        .db()
        .list_mail_sessions(Some("acc1"), None)
        .unwrap()
        .is_empty());

    // And a service with NO fulcrum.db wired still disconnects cleanly — the
    // cleanup is skipped, not an error, because there is nothing to clean.
    let (bare_dir, bare, _bare_sink) = make_service(None);
    bare.db().upsert_account(&fixture_account("acc9")).unwrap();
    bare.disconnect_account("acc9").await.unwrap();
    assert!(bare.list_accounts().unwrap().is_empty());
    drop(bare_dir);
}

/// `MailService::search` now moves its local FTS read onto the blocking pool
/// ITSELF rather than asking each caller to wrap it. Two things that placement
/// must not break, and neither is visible from a caller-level test:
///   * a LOCAL-only search still needs no registered provider — the early return
///     happens before `provider_for`, so an unconnected account answers from the
///     index alone; and
///   * the offloaded read answers the same rows the inline `search_fts` answers,
///     including `unseen_only`, which is applied PRE-`LIMIT` in SQL and must not
///     degrade into a post-LIMIT retain on the other side of the thread hop.
#[tokio::test]
async fn search_offloads_local_fts_and_answers_without_any_registered_provider() {
    let (_dir, service, _sink) = make_service(None);
    service
        .db()
        .upsert_account(&fixture_account("acc1"))
        .unwrap();

    let mut seen_msg = fixture_raw_msg("e2", "t_seen", "bob@example.com", "Budget Archive");
    seen_msg.is_seen = true;
    let unseen_msg = fixture_raw_msg("e1", "t_unseen", "bob@example.com", "Budget Review");
    service
        .db()
        .upsert_messages_and_rebuild_threads(
            "acc1",
            &[
                crate::mail::sync::ingest_raw_message("acc1", unseen_msg),
                crate::mail::sync::ingest_raw_message("acc1", seen_msg),
            ],
        )
        .unwrap();

    // No provider is registered on this service at all — a local search must
    // still answer, and must still answer after the pool hop.
    let all = service
        .search("acc1", "Budget", None, false, false, 10)
        .await
        .expect("local search needs no provider");
    assert_eq!(all.len(), 2, "both threads match the term: {all:?}");

    let unseen = service
        .search("acc1", "Budget", None, true, false, 10)
        .await
        .expect("unseen_only search needs no provider");
    let ids: Vec<&str> = unseen.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["t_unseen"],
        "the seen thread must be filtered in SQL"
    );
}
