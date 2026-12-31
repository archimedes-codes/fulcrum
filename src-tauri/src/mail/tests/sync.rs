//! Tests for the outbox half of `mail/sync.rs` (`queue_send`, `cancel_send`,
//! `flush_due_outbox_once`) — the mirror test child of that production unit.
//!
//! A NEW file rather than more cases in `tests/service.rs` for the reason that file
//! gives for its own splits: `tests/service.rs` sits one code line under the 1,000-line
//! test ratchet, and these cases are a different subject anyway. `tests/service.rs`
//! asks what the service does with a provider; these ask what the SUBMISSION QUEUE
//! does with a row — whether a draft can end up queued twice, and whether a failure
//! can ever be retired.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use serde_json::Value;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

use crate::agent::EventSink;
use crate::mail::auth::FileSecretStore;
use crate::mail::db::MailDb;
use crate::mail::error::MailError;
use crate::mail::provider::{ChangeSignal, MailProvider, SyncChangesOutcome, SyncDelta};
use crate::mail::service::{MailService, EVENT_OUTBOX_UPDATED};
use crate::mail::sync::ingest_raw_message;
use crate::mail::types::{
    AccountSyncStatus, AuthKind, DiscoveredAccount, DraftInput, EmailAddress, MailAccount,
    MailMessage, MailMutation, Mailbox, OutboxStatus, ProviderCapabilities, ProviderKind,
    RawMailMessage, SavedDraft, SearchHit,
};

struct NoopSink;
impl EventSink for NoopSink {
    fn emit(&self, _event: &str, _payload: Value) {}
}

/// Records what was handed to the provider, and can be told to fail the next
/// submission — which is how a row reaches the `failed` state the tests below start
/// from, rather than by writing the status into SQLite by hand.
#[derive(Default)]
struct OutboxProviderState {
    submit_results: VecDeque<MailError>,
    submitted: Vec<(String, String)>,
}

struct OutboxProvider {
    state: Mutex<OutboxProviderState>,
}

impl OutboxProvider {
    fn failing(times: usize) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(OutboxProviderState {
                submit_results: (0..times)
                    .map(|_| MailError::Protocol("503".into()))
                    .collect(),
                submitted: Vec::new(),
            }),
        })
    }

    fn submitted(&self) -> Vec<(String, String)> {
        self.state.lock().unwrap().submitted.clone()
    }
}

#[async_trait]
impl MailProvider for OutboxProvider {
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
        unimplemented!()
    }
    async fn bootstrap_sync(
        &self,
        _since_ms: i64,
        _max_threads: u32,
    ) -> Result<SyncDelta, MailError> {
        unimplemented!()
    }
    async fn sync_changes(
        &self,
        _m: &str,
        _t: &str,
        _e: &str,
    ) -> Result<SyncChangesOutcome, MailError> {
        unimplemented!()
    }
    async fn fetch_thread(&self, _id: &str) -> Result<Vec<RawMailMessage>, MailError> {
        unimplemented!()
    }
    async fn fetch_emails(&self, _ids: &[String]) -> Result<Vec<RawMailMessage>, MailError> {
        Ok(vec![])
    }
    async fn search(
        &self,
        _q: &str,
        _m: Option<&str>,
        _sort: crate::mail::types::MailSearchSort,
        _l: u32,
    ) -> Result<Vec<SearchHit>, MailError> {
        Ok(vec![])
    }
    async fn apply_mutations(&self, _i: &[String], _m: &MailMutation) -> Result<(), MailError> {
        Ok(())
    }
    async fn save_draft(&self, _d: &DraftInput) -> Result<SavedDraft, MailError> {
        unimplemented!()
    }
    async fn delete_draft(&self, _e: &str) -> Result<(), MailError> {
        Ok(())
    }
    async fn submit_draft(
        &self,
        draft_email_id: &str,
        identity_id: &str,
    ) -> Result<String, MailError> {
        let mut st = self.state.lock().unwrap();
        // A `Protocol` failure is PERMANENT, so the first failure moves the row to
        // `failed` immediately rather than into the transient backoff path.
        if let Some(err) = st.submit_results.pop_front() {
            return Err(err);
        }
        st.submitted
            .push((draft_email_id.to_string(), identity_id.to_string()));
        Ok("sub_ok".into())
    }
    async fn upload_blob(&self, _m: &str, _b: Vec<u8>) -> Result<String, MailError> {
        Ok("b".into())
    }
    async fn download_blob(&self, blob_id: &str, _n: &str) -> Result<Vec<u8>, MailError> {
        Ok(vec![blob_id.len() as u8])
    }
    async fn subscribe_changes(
        &self,
        _c: CancellationToken,
    ) -> Result<Option<BoxStream<'static, ChangeSignal>>, MailError> {
        Ok(None)
    }
}

struct Harness {
    _dir: TempDir,
    service: Arc<MailService>,
}

impl Harness {
    async fn new(provider: Arc<OutboxProvider>) -> Self {
        let dir = TempDir::new().unwrap();
        let db = Arc::new(MailDb::open(&dir.path().join("mail.db")).unwrap());
        let service = Arc::new(MailService::with_components(
            db,
            Arc::new(FileSecretStore::new(dir.path().join("auth.json"))),
            dir.path().join("blobs"),
            dir.path().join("ws"),
            Arc::new(NoopSink),
            reqwest::Client::new(),
        ));
        service.register_provider("acc_1", provider).await;
        service
            .db()
            .upsert_account(&MailAccount {
                id: "acc_1".into(),
                provider: ProviderKind::FastmailJmap,
                auth_kind: AuthKind::ApiToken,
                email: "alice@fastmail.com".into(),
                display_name: None,
                jmap_account_id: Some("u1".into()),
                status: AccountSyncStatus::Idle,
                last_error: None,
                last_synced_at: None,
                credential_backend: "file".into(),
            })
            .unwrap();
        Self { _dir: dir, service }
    }
}

/// Drives a queued row to `failed` by flushing it past its undo window with a
/// provider that refuses the submission.
async fn drive_to_failed(h: &Harness, provider: &Arc<OutboxProvider>) -> String {
    let entry = h
        .service
        .queue_send("acc_1", "draft_1", "id_1", "Hello", "bob@example.com")
        .unwrap();
    h.service
        .flush_due_outbox_once(entry.send_at_ms + 60_000)
        .await
        .unwrap();
    let row = h.service.db().get_outbox_entry(&entry.id).unwrap().unwrap();
    assert_eq!(
        row.status,
        OutboxStatus::Failed,
        "the fixture must produce a genuinely failed row (provider failures queued: {})",
        provider.state.lock().unwrap().submit_results.len()
    );
    entry.id
}

/// THE BUG THIS CLOSES (round 2, P1). Retry called `queue_send`, which minted a
/// fresh UUID and never retired the failed row, and `submit_draft` creates a new
/// `EmailSubmission` per call — so Retry sent the same message once per press, with a
/// live Retry button on every row it left behind. Retrying now re-arms the failed row
/// in place, so ONE live row per draft is a property of the database rather than a
/// promise the UI keeps.
#[tokio::test]
async fn retrying_a_failed_send_requeues_the_row_instead_of_adding_a_second_one() {
    let provider = OutboxProvider::failing(1);
    let h = Harness::new(provider.clone()).await;
    let failed_id = drive_to_failed(&h, &provider).await;

    // The Retry the toast's button makes: the SAME draft id, again.
    let retried = h
        .service
        .queue_send("acc_1", "draft_1", "id_1", "Hello", "bob@example.com")
        .unwrap();

    assert_eq!(
        retried.id, failed_id,
        "a retry must re-arm the failed row, not mint a second live row for the same draft"
    );
    assert_eq!(retried.status, OutboxStatus::Queued);
    assert_eq!(retried.attempts, 0);
    assert_eq!(
        h.service.list_active_outbox(Some("acc_1")).unwrap().len(),
        1,
        "exactly one live row per draft"
    );

    // And the re-armed row does send, once.
    h.service
        .flush_due_outbox_once(retried.send_at_ms + 60_000)
        .await
        .unwrap();
    assert_eq!(
        provider.submitted(),
        vec![("draft_1".into(), "id_1".into())],
        "the retry delivers the message exactly once"
    );
    assert!(h
        .service
        .list_active_outbox(Some("acc_1"))
        .unwrap()
        .is_empty());
}

/// The duplicate is impossible even when the user presses Retry twice before the
/// worker wakes: the second press finds a `queued` row and is told that is already
/// scheduled, rather than racing a second submission of the same draft.
#[tokio::test]
async fn a_second_retry_while_the_row_is_queued_does_not_queue_another_send() {
    let provider = OutboxProvider::failing(1);
    let h = Harness::new(provider.clone()).await;
    let failed_id = drive_to_failed(&h, &provider).await;

    let first = h
        .service
        .queue_send("acc_1", "draft_1", "id_1", "Hello", "bob@example.com")
        .unwrap();
    let second = h
        .service
        .queue_send("acc_1", "draft_1", "id_1", "Hello", "bob@example.com")
        .unwrap();

    assert_eq!(first.id, failed_id);
    assert_eq!(second.id, failed_id, "still the one row");
    assert_eq!(
        h.service.list_active_outbox(Some("acc_1")).unwrap().len(),
        1
    );

    h.service
        .flush_due_outbox_once(first.send_at_ms + 60_000)
        .await
        .unwrap();
    assert_eq!(
        provider.submitted().len(),
        1,
        "two Retry presses must not become two submissions of one draft"
    );
}

/// A retired row must not come back. `list_active_outbox` selects
/// `status IN ('queued','sending','failed')`, and `MailService::open` runs on every
/// app start, so a row left `failed` reappears with its Retry button on the next
/// launch. Here the row is dismissed and the SAME database file is reopened, which is
/// the restart path the store's `loadInitial` reads through.
#[tokio::test]
async fn a_dismissed_failure_does_not_come_back_on_a_reload() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("mail.db");
    let account = |db: &MailDb| {
        db.upsert_account(&MailAccount {
            id: "acc_1".into(),
            provider: ProviderKind::FastmailJmap,
            auth_kind: AuthKind::ApiToken,
            email: "alice@fastmail.com".into(),
            display_name: None,
            jmap_account_id: Some("u1".into()),
            status: AccountSyncStatus::Idle,
            last_error: None,
            last_synced_at: None,
            credential_backend: "file".into(),
        })
        .unwrap();
    };
    {
        let db = MailDb::open(&path).unwrap();
        account(&db);
        db.enqueue_outbox(&crate::mail::types::OutboxEntry {
            id: "outbox_failed".into(),
            account_id: "acc_1".into(),
            draft_email_id: "draft_1".into(),
            identity_id: "id_1".into(),
            subject: "Hello".into(),
            to_summary: "bob@example.com".into(),
            send_at_ms: 1,
            status: OutboxStatus::Failed,
            attempts: 1,
            last_error: Some("503".into()),
            created_at_ms: 0,
        })
        .unwrap();
        assert_eq!(db.list_active_outbox(None).unwrap().len(), 1);
        assert!(db.cancel_outbox("outbox_failed").unwrap());
    }
    let reopened = MailDb::open(&path).unwrap();
    account(&reopened);
    let svc = MailService::with_components(
        Arc::new(reopened),
        Arc::new(FileSecretStore::new(dir.path().join("auth.json"))),
        dir.path().join("blobs"),
        dir.path().join("ws"),
        Arc::new(NoopSink),
        reqwest::Client::new(),
    );
    assert!(
        svc.list_active_outbox(None).unwrap().is_empty(),
        "a dismissed failure must not return with a live Retry button after a restart"
    );
}

/// The event the store keys its toast off. A dismissed row emits `cancelled`, which
/// `applyOutboxEvent` treats as REMOVE — so the toast actually goes away rather than
/// upserting the same `failed` entry again.
#[tokio::test]
async fn dismissing_a_failure_emits_the_event_that_removes_the_toast() {
    let provider = OutboxProvider::failing(1);
    let sink = Arc::new(RecordingSink::default());
    let dir = TempDir::new().unwrap();
    let db = Arc::new(MailDb::open(&dir.path().join("mail.db")).unwrap());
    let service = Arc::new(MailService::with_components(
        db,
        Arc::new(FileSecretStore::new(dir.path().join("auth.json"))),
        dir.path().join("blobs"),
        dir.path().join("ws"),
        sink.clone(),
        reqwest::Client::new(),
    ));
    service.register_provider("acc_1", provider.clone()).await;
    service
        .db()
        .upsert_account(&MailAccount {
            id: "acc_1".into(),
            provider: ProviderKind::FastmailJmap,
            auth_kind: AuthKind::ApiToken,
            email: "alice@fastmail.com".into(),
            display_name: None,
            jmap_account_id: Some("u1".into()),
            status: AccountSyncStatus::Idle,
            last_error: None,
            last_synced_at: None,
            credential_backend: "file".into(),
        })
        .unwrap();
    let entry = service
        .queue_send("acc_1", "draft_1", "id_1", "Hello", "bob@example.com")
        .unwrap();
    service
        .flush_due_outbox_once(entry.send_at_ms + 60_000)
        .await
        .unwrap();
    sink.clear();

    assert!(service.cancel_send(&entry.id).unwrap());

    let events = sink.events_named(EVENT_OUTBOX_UPDATED);
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0]["status"], "cancelled",
        "the store removes the row on `cancelled`, so a dismissal must emit it"
    );
}

/// Kept next to the tests above because it is the premise they all rest on: a
/// permanent provider failure lands the row in `failed` (not the transient backoff),
/// and `recover_stuck_sending_outbox` can put a row there too after a crash.
#[tokio::test]
async fn a_permanent_provider_failure_leaves_a_retryable_failed_row() {
    let provider = OutboxProvider::failing(1);
    let h = Harness::new(provider.clone()).await;
    let id = drive_to_failed(&h, &provider).await;
    let row = h.service.db().get_outbox_entry(&id).unwrap().unwrap();
    assert_eq!(row.status, OutboxStatus::Failed);
    assert!(row.last_error.is_some(), "the toast renders lastError");
    // The draft the row names is untouched — dismissal and failure are about the
    // queue row, never about destroying the user's message.
    assert_eq!(row.draft_email_id, "draft_1");
}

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

/// THE FLAG COPY THROUGH INGEST. The `RawMailMessage → MailMessage` conversion in
/// `ingest_raw_message` copies `is_junk` alongside `is_seen`/`is_flagged`/
/// `is_draft` — a copy that nothing asserted: the db round-trip test builds a
/// `MailMessage` with `is_junk = true` directly, bypassing ingest, so dropping
/// the field from the copy left the suite green while every synced `$junk`
/// message silently read as NOT junk forever (Junk badge stays full, the
/// banner-count exclusion never fires).
///
/// ⚠ Why not the `$junk` keyword parse itself: `parse_email` lives in the
/// private `jmap::parse` module (`mod parse;`, not `pub`), so this file cannot
/// call it. The parse line is pinned instead in `jmap/parse.rs`'s own
/// `#[cfg(test)] mod tests`, for proximity: the keyword-extraction contract and
/// its regression pin stay in one file. A `jmap/sync/tests`-style
/// `bootstrap_sync` fixture could also cover the keyword at wire level (it does
/// drive `parse_email` over `wiremock` and asserts a parsed flag), but the
/// inline pin was preferred. What IS assertable here is that the parsed flag
/// SURVIVES the conversion that every provider's messages flow through before
/// storage.
#[test]
fn ingest_copies_the_provider_junk_flag_onto_the_stored_message() {
    let junked = raw_fixture("e_junk");
    assert!(
        junked.is_junk,
        "fixture sanity: the raw message must arrive flagged"
    );
    let stored: MailMessage = ingest_raw_message("acc_1", junked);
    assert!(
        stored.is_junk,
        "ingest_raw_message dropped the provider's junk flag: a $junk message \
         would persist as NOT junk and reappear in every junk-aware filter"
    );

    // The negative half, so the assertion above cannot pass on an unconditional
    // `true`: an ordinary message must keep `false` through the same conversion.
    let mut ordinary = raw_fixture("e_ordinary");
    ordinary.is_junk = false;
    let stored_ordinary = ingest_raw_message("acc_1", ordinary);
    assert!(
        !stored_ordinary.is_junk,
        "an ordinary message must not come out of ingest flagged as junk"
    );
}

/// A minimal `RawMailMessage` in the shape a provider delta delivers: one
/// unread, non-draft message in an Inbox membership.
fn raw_fixture(id: &str) -> RawMailMessage {
    RawMailMessage {
        id: id.into(),
        thread_id: format!("t_{id}"),
        mailbox_ids: vec!["mb_inbox".into()],
        from: vec![EmailAddress {
            name: None,
            email: "sender@example.com".into(),
        }],
        to: vec![EmailAddress {
            name: None,
            email: "alice@fastmail.com".into(),
        }],
        cc: Vec::new(),
        bcc: Vec::new(),
        reply_to: Vec::new(),
        subject: "Subject".into(),
        received_at: 1_700_000_000_000,
        sent_at: Some(1_700_000_000_000),
        preview: "preview".into(),
        text_body: Some("body".into()),
        html_body_raw: None,
        is_seen: false,
        is_flagged: false,
        is_draft: false,
        is_junk: true,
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

/// The ingest step used to DROP all three threading headers on the floor: the
/// provider parsed them, `MailMessage` had nowhere to put them, and every reply
/// was therefore seeded with the JMAP email id instead of the RFC 5322
/// Message-ID. `ingest_raw_message` is the only place they can survive.
#[test]
fn ingest_raw_message_carries_the_threading_headers() {
    let mut raw = raw_fixture("e1");
    raw.is_junk = false;
    raw.message_id = Some("<m1@fastmail.com>".into());
    raw.in_reply_to = vec!["<m0@example.com>".into()];
    raw.references = vec!["<root@example.com>".into(), "<m0@example.com>".into()];
    let msg = ingest_raw_message("acc1", raw);
    assert_eq!(msg.message_id.as_deref(), Some("<m1@fastmail.com>"));
    assert_eq!(msg.in_reply_to, vec!["<m0@example.com>".to_string()]);
    assert_eq!(
        msg.references,
        vec![
            "<root@example.com>".to_string(),
            "<m0@example.com>".to_string()
        ]
    );
}
