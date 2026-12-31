//! Unit tests for snooze storage, scheduler wakeup, sync auto-cancel,
//! `RestoreToInbox`, and `MailSettings` swipe/mark-read serde defaults.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use serde_json::Value;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

use crate::agent::EventSink;
use crate::attention::{AlertText, Delivery};
use crate::mail::auth::FileSecretStore;
use crate::mail::db::{MailDb, MailSyncState};
use crate::mail::error::MailError;
use crate::mail::local_mutate::apply_mutation_locally;
use crate::mail::provider::{ChangeSignal, MailProvider, SyncChangesOutcome, SyncDelta};
use crate::mail::service::{MailService, EVENT_SYNC_UPDATED};
use crate::mail::snooze::{next_snooze_sleep, WakePassOutcome};
use crate::mail::types::{
    AccountSyncStatus, AuthKind, DiscoveredAccount, DraftInput, EmailAddress, MailAccount,
    MailMarkReadMode, MailMessage, MailMutation, MailSettings, MailSwipeAction, Mailbox,
    ProviderCapabilities, ProviderKind, RawMailMessage, SavedDraft, SearchHit, SmartCategory,
};

struct RecordingSink {
    events: Mutex<Vec<(String, Value)>>,
}

impl RecordingSink {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            events: Mutex::new(Vec::new()),
        })
    }

    fn count(&self, name: &str) -> usize {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|(n, _)| n == name)
            .count()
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
    mutations: Vec<(Vec<String>, MailMutation)>,
    fail_mutations: bool,
    delta: Option<SyncDelta>,
}

struct FakeProvider {
    state: Mutex<FakeProviderState>,
}

impl FakeProvider {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(FakeProviderState::default()),
        })
    }

    fn set_fail_mutations(&self, fail: bool) {
        self.state.lock().unwrap().fail_mutations = fail;
    }

    fn set_delta(&self, delta: SyncDelta) {
        self.state.lock().unwrap().delta = Some(delta);
    }

    fn mutations(&self) -> Vec<(Vec<String>, MailMutation)> {
        self.state.lock().unwrap().mutations.clone()
    }
}

#[async_trait]
impl MailProvider for FakeProvider {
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
        let delta = self
            .state
            .lock()
            .unwrap()
            .delta
            .take()
            .expect("delta seeded");
        Ok(SyncChangesOutcome::Delta(delta))
    }
    async fn fetch_thread(&self, _thread_id: &str) -> Result<Vec<RawMailMessage>, MailError> {
        unimplemented!()
    }
    async fn fetch_emails(&self, _email_ids: &[String]) -> Result<Vec<RawMailMessage>, MailError> {
        Ok(Vec::new())
    }
    async fn search(
        &self,
        _query: &str,
        _mailbox_id: Option<&str>,
        _sort: crate::mail::types::MailSearchSort,
        _limit: u32,
    ) -> Result<Vec<SearchHit>, MailError> {
        unimplemented!()
    }
    async fn apply_mutations(
        &self,
        email_ids: &[String],
        mutation: &MailMutation,
    ) -> Result<(), MailError> {
        let mut st = self.state.lock().unwrap();
        if st.fail_mutations {
            return Err(MailError::Network("offline".into()));
        }
        st.mutations.push((email_ids.to_vec(), mutation.clone()));
        Ok(())
    }
    async fn save_draft(&self, _draft: &DraftInput) -> Result<SavedDraft, MailError> {
        unimplemented!()
    }
    async fn delete_draft(&self, _email_id: &str) -> Result<(), MailError> {
        unimplemented!()
    }
    async fn submit_draft(&self, _draft_id: &str, _identity_id: &str) -> Result<String, MailError> {
        unimplemented!()
    }
    async fn download_blob(&self, _blob_id: &str, _name: &str) -> Result<Vec<u8>, MailError> {
        unimplemented!()
    }
    async fn upload_blob(&self, _mime_type: &str, _bytes: Vec<u8>) -> Result<String, MailError> {
        unimplemented!()
    }
    async fn subscribe_changes(
        &self,
        _cancel: CancellationToken,
    ) -> Result<Option<BoxStream<'static, ChangeSignal>>, MailError> {
        Ok(None)
    }
}

fn sample_mailboxes() -> Vec<Mailbox> {
    vec![
        Mailbox {
            id: "mb_inbox".into(),
            account_id: "acc1".into(),
            name: "Inbox".into(),
            parent_id: None,
            role: Some("inbox".into()),
            sort_order: 1,
            total_emails: 1,
            unread_emails: 0,
            total_threads: 1,
            unread_threads: 0,
        },
        Mailbox {
            id: "mb_archive".into(),
            account_id: "acc1".into(),
            name: "Archive".into(),
            parent_id: None,
            role: Some("archive".into()),
            sort_order: 2,
            total_emails: 0,
            unread_emails: 0,
            total_threads: 0,
            unread_threads: 0,
        },
        Mailbox {
            id: "mb_trash".into(),
            account_id: "acc1".into(),
            name: "Trash".into(),
            parent_id: None,
            role: Some("trash".into()),
            sort_order: 3,
            total_emails: 0,
            unread_emails: 0,
            total_threads: 0,
            unread_threads: 0,
        },
        Mailbox {
            id: "mb_sent".into(),
            account_id: "acc1".into(),
            name: "Sent".into(),
            parent_id: None,
            role: Some("sent".into()),
            sort_order: 4,
            total_emails: 0,
            unread_emails: 0,
            total_threads: 0,
            unread_threads: 0,
        },
        Mailbox {
            id: "mb_custom".into(),
            account_id: "acc1".into(),
            name: "Projects".into(),
            parent_id: None,
            role: None,
            sort_order: 5,
            total_emails: 0,
            unread_emails: 0,
            total_threads: 0,
            unread_threads: 0,
        },
    ]
}

fn sample_message(
    id: &str,
    thread_id: &str,
    mailbox_ids: Vec<&str>,
    received_at: i64,
) -> MailMessage {
    MailMessage {
        id: id.into(),
        account_id: "acc1".into(),
        thread_id: thread_id.into(),
        mailbox_ids: mailbox_ids.into_iter().map(str::to_string).collect(),
        from: vec![EmailAddress {
            name: Some("Alice".into()),
            email: "alice@example.com".into(),
        }],
        to: vec![EmailAddress {
            name: None,
            email: "me@example.com".into(),
        }],
        cc: Vec::new(),
        bcc: Vec::new(),
        reply_to: Vec::new(),
        subject: "Quarterly Review".into(),
        received_at,
        sent_at: Some(received_at),
        preview: "See attached".into(),
        text_body: Some("Body".into()),
        html_body_sanitized: None,
        has_remote_images: false,
        is_seen: true,
        is_flagged: false,
        is_draft: false,
        is_junk: false,
        smart_category: SmartCategory::People,
        auth_results: None,
        list_unsubscribe: None,
        message_id: Some(format!("<{id}@example.com>")),
        in_reply_to: Vec::new(),
        references: Vec::new(),
        attachments: Vec::new(),
    }
}

async fn setup_service() -> (
    TempDir,
    Arc<MailService>,
    Arc<FakeProvider>,
    Arc<RecordingSink>,
) {
    let dir = TempDir::new().unwrap();
    let db = Arc::new(MailDb::open_in_memory().unwrap());
    db.upsert_account(&MailAccount {
        id: "acc1".into(),
        provider: ProviderKind::FastmailJmap,
        auth_kind: AuthKind::ApiToken,
        email: "me@example.com".into(),
        display_name: Some("Me".into()),
        jmap_account_id: Some("u1".into()),
        status: AccountSyncStatus::Idle,
        last_error: None,
        last_synced_at: None,
        credential_backend: "file".into(),
    })
    .unwrap();
    db.replace_mailboxes("acc1", &sample_mailboxes()).unwrap();

    let sink = RecordingSink::new();
    let service = Arc::new(MailService::with_components(
        db,
        Arc::new(FileSecretStore::new(dir.path().join("auth.json"))),
        dir.path().join("blobs"),
        dir.path().join("ws"),
        sink.clone(),
        reqwest::Client::new(),
    ));
    let provider = FakeProvider::new();
    service.register_provider("acc1", provider.clone()).await;
    (dir, service, provider, sink)
}

#[test]
fn mail_settings_serde_defaults_cover_swipe_and_mark_read_mode() {
    let from_empty: MailSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(from_empty, MailSettings::default());
    assert_eq!(from_empty.swipe_right, MailSwipeAction::Archive);
    assert_eq!(from_empty.swipe_left, MailSwipeAction::Snooze);
    assert_eq!(from_empty.swipe_left_full, MailSwipeAction::Trash);
    assert!(!from_empty.swipe_mouse_enabled);
    assert_eq!(from_empty.mark_read_mode, MailMarkReadMode::Immediately);
    assert!(from_empty.mark_read_on_view);

    let json = serde_json::to_value(&from_empty).unwrap();
    assert_eq!(json["swipeRight"], "archive");
    assert_eq!(json["swipeLeft"], "snooze");
    assert_eq!(json["swipeLeftFull"], "trash");
    assert_eq!(json["swipeMouseEnabled"], false);
    assert_eq!(json["markReadMode"], "immediately");
}

#[test]
fn restore_to_inbox_local_mutation_preserves_sent_and_custom_mailboxes() {
    let mailboxes = sample_mailboxes();
    let mut msg = sample_message(
        "m1",
        "t1",
        vec!["mb_archive", "mb_sent", "mb_custom"],
        1_000,
    );
    apply_mutation_locally(&mut msg, &MailMutation::RestoreToInbox, &mailboxes);
    assert!(msg.mailbox_ids.contains(&"mb_inbox".to_string()));
    assert!(msg.mailbox_ids.contains(&"mb_sent".to_string()));
    assert!(msg.mailbox_ids.contains(&"mb_custom".to_string()));
    assert!(!msg.mailbox_ids.contains(&"mb_archive".to_string()));
    assert!(!msg.mailbox_ids.contains(&"mb_trash".to_string()));
}

#[tokio::test]
async fn snooze_upsert_list_due_and_wake_restores_marks_unseen_and_notifies() {
    let (_dir, service, provider, sink) = setup_service().await;
    let alerts: Arc<Mutex<Vec<AlertText>>> = Arc::new(Mutex::new(Vec::new()));
    let alerts_cap = alerts.clone();
    let delivery: Delivery = Arc::new(move |alert: &AlertText| {
        alerts_cap.lock().unwrap().push(alert.clone());
    });
    service.set_notification_delivery(delivery);

    service
        .db()
        .upsert_messages_and_rebuild_threads(
            "acc1",
            &[sample_message("m1", "t1", vec!["mb_inbox"], 1_000)],
        )
        .unwrap();

    let entry = service
        .snooze_thread("acc1", "t1", 5_000, false)
        .await
        .unwrap();
    assert_eq!(entry.until_ms, 5_000);
    assert_eq!(entry.since_ms, 1_000);
    assert_eq!(service.list_snoozes("acc1").unwrap().len(), 1);
    assert_eq!(service.db().next_snooze_due_ms().unwrap(), Some(5_000));
    assert!(service.db().list_due_snoozes(4_999).unwrap().is_empty());
    assert_eq!(service.db().list_due_snoozes(5_000).unwrap().len(), 1);

    // Snoozing archived the inbox message.
    assert_eq!(
        provider.mutations(),
        vec![(vec!["m1".to_string()], MailMutation::Archive)]
    );

    let outcome = service.wake_due_snoozes_once(5_000).await;
    assert_eq!(
        outcome,
        WakePassOutcome {
            woken: 1,
            cancelled: 0,
            orphaned: 0,
            had_errors: false,
        }
    );
    assert!(service.list_snoozes("acc1").unwrap().is_empty());
    assert_eq!(
        provider.mutations(),
        vec![
            (vec!["m1".to_string()], MailMutation::Archive),
            (vec!["m1".to_string()], MailMutation::RestoreToInbox),
            (
                vec!["m1".to_string()],
                MailMutation::MarkSeen { seen: false }
            ),
        ]
    );
    let thread = service.get_thread("acc1", "t1").unwrap().unwrap();
    assert!(thread.summary.mailbox_ids.contains(&"mb_inbox".to_string()));
    assert_eq!(thread.summary.unread_count, 1);
    assert!(sink.count(EVENT_SYNC_UPDATED) >= 2);

    let delivered = alerts.lock().unwrap();
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0].title, "Snoozed email returned");
    assert_eq!(delivered[0].body, "Quarterly Review");
    assert_eq!(delivered[0].click_token, "mail:acc1:t1");
    assert!(delivered[0].sound.is_empty());
}

#[tokio::test]
async fn wake_cleans_up_orphaned_snooze_when_thread_deleted() {
    let (_dir, service, _provider, _sink) = setup_service().await;
    service
        .db()
        .upsert_snooze("acc1", "missing_thread", 2_000, 1_000, false, 1_500)
        .unwrap();

    let outcome = service.wake_due_snoozes_once(3_000).await;
    assert_eq!(
        outcome,
        WakePassOutcome {
            woken: 0,
            cancelled: 0,
            orphaned: 1,
            had_errors: false,
        }
    );
    assert!(service.db().list_due_snoozes(10_000).unwrap().is_empty());
}

#[tokio::test]
async fn wake_retains_snooze_and_signals_backoff_on_provider_error() {
    let (_dir, service, provider, _sink) = setup_service().await;
    service
        .db()
        .upsert_messages_and_rebuild_threads(
            "acc1",
            &[sample_message("m1", "t1", vec!["mb_archive"], 1_000)],
        )
        .unwrap();
    service
        .db()
        .upsert_snooze("acc1", "t1", 2_000, 1_000, false, 1_500)
        .unwrap();
    provider.set_fail_mutations(true);

    let outcome = service.wake_due_snoozes_once(3_000).await;
    assert!(outcome.had_errors);
    assert_eq!(outcome.woken, 0);
    // Snooze row must remain for retry.
    assert_eq!(service.list_snoozes("acc1").unwrap().len(), 1);

    // Backoff helper clamps to retry floor on error or remaining due rows.
    let err_sleep = next_snooze_sleep(outcome, Ok(Some(2_000)), 3_000).unwrap();
    assert!(err_sleep >= Duration::from_secs(15) && err_sleep <= Duration::from_secs(30));

    let stuck_due_sleep =
        next_snooze_sleep(WakePassOutcome::default(), Ok(Some(2_000)), 3_000).unwrap();
    assert!(stuck_due_sleep >= Duration::from_secs(15));

    let future_sleep =
        next_snooze_sleep(WakePassOutcome::default(), Ok(Some(8_000)), 3_000).unwrap();
    assert_eq!(future_sleep, Duration::from_millis(5_000));
    assert_eq!(
        next_snooze_sleep(WakePassOutcome::default(), Ok(None), 3_000),
        None
    );
}

#[tokio::test]
async fn wake_cancels_no_reply_snooze_silently_when_reply_arrived() {
    let (_dir, service, provider, _sink) = setup_service().await;
    service
        .db()
        .upsert_messages_and_rebuild_threads(
            "acc1",
            &[
                sample_message("m1", "t1", vec!["mb_archive"], 1_000),
                sample_message("m2", "t1", vec!["mb_archive"], 2_500),
            ],
        )
        .unwrap();
    service
        .db()
        .upsert_snooze("acc1", "t1", 3_000, 1_000, true, 1_200)
        .unwrap();

    let outcome = service.wake_due_snoozes_once(3_000).await;
    assert_eq!(
        outcome,
        WakePassOutcome {
            woken: 0,
            cancelled: 1,
            orphaned: 0,
            had_errors: false,
        }
    );
    assert!(service.list_snoozes("acc1").unwrap().is_empty());
    assert!(provider.mutations().is_empty());
}

#[tokio::test]
async fn sync_delta_auto_cancels_snooze_on_incoming_reply_even_when_notifications_off() {
    let (_dir, service, provider, _sink) = setup_service().await;
    let settings = MailSettings {
        notify_new_mail: false,
        ..Default::default()
    };
    service.save_settings(&settings).unwrap();

    service
        .db()
        .upsert_messages_and_rebuild_threads(
            "acc1",
            &[sample_message("m1", "t1", vec!["mb_archive"], 1_000)],
        )
        .unwrap();
    service
        .db()
        .set_sync_state(&MailSyncState {
            account_id: "acc1".into(),
            mailbox_state: "ms1".into(),
            thread_state: "ts1".into(),
            email_state: "es1".into(),
            updated_at_ms: 1_000,
        })
        .unwrap();
    service
        .db()
        .upsert_snooze("acc1", "t1", 9_000, 1_000, false, 1_200)
        .unwrap();

    provider.set_delta(SyncDelta {
        mailbox_state: "ms1".into(),
        thread_state: "ts2".into(),
        email_state: "es2".into(),
        upserted_mailboxes: Vec::new(),
        destroyed_mailbox_ids: Vec::new(),
        upserted_messages: vec![RawMailMessage {
            id: "m2".into(),
            thread_id: "t1".into(),
            mailbox_ids: vec!["mb_inbox".into()],
            from: vec![EmailAddress {
                name: Some("Alice".into()),
                email: "alice@example.com".into(),
            }],
            to: vec![],
            cc: vec![],
            bcc: vec![],
            reply_to: vec![],
            subject: "Re: Quarterly Review".into(),
            received_at: 2_000,
            sent_at: Some(2_000),
            preview: "Got it".into(),
            text_body: Some("Got it".into()),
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
            message_id: Some("<m2@example.com>".into()),
            in_reply_to: vec!["<m1@example.com>".into()],
            references: vec!["<m1@example.com>".into()],
            has_calendar_part: false,
            attachments: vec![],
        }],
        destroyed_email_ids: Vec::new(),
        thread_email_map: Vec::new(),
    });

    service.sync_account_now("acc1").await.unwrap();
    assert!(service.list_snoozes("acc1").unwrap().is_empty());
}

#[tokio::test]
async fn unsnooze_with_restore_to_inbox_preserves_sent_and_without_restore_leaves_archive() {
    let (_dir, service, provider, _sink) = setup_service().await;
    service
        .db()
        .upsert_messages_and_rebuild_threads(
            "acc1",
            &[
                sample_message("m1", "t1", vec!["mb_archive", "mb_sent"], 1_000),
                sample_message("m2", "t2", vec!["mb_archive"], 1_000),
            ],
        )
        .unwrap();
    service
        .db()
        .upsert_snooze("acc1", "t1", 5_000, 1_000, false, 1_100)
        .unwrap();
    service
        .db()
        .upsert_snooze("acc1", "t2", 6_000, 1_000, false, 1_100)
        .unwrap();

    service.unsnooze_thread("acc1", "t1", true).await.unwrap();
    service.unsnooze_thread("acc1", "t2", false).await.unwrap();

    assert!(service.list_snoozes("acc1").unwrap().is_empty());
    assert_eq!(
        provider.mutations(),
        vec![(vec!["m1".to_string()], MailMutation::RestoreToInbox)]
    );
    let t1 = service.get_thread("acc1", "t1").unwrap().unwrap();
    assert!(t1.summary.mailbox_ids.contains(&"mb_inbox".to_string()));
    assert!(t1.summary.mailbox_ids.contains(&"mb_sent".to_string()));
    assert!(!t1.summary.mailbox_ids.contains(&"mb_archive".to_string()));

    let t2 = service.get_thread("acc1", "t2").unwrap().unwrap();
    assert_eq!(t2.summary.mailbox_ids, vec!["mb_archive".to_string()]);
}

#[tokio::test]
async fn unsnooze_preserves_snooze_row_when_provider_restore_fails() {
    let (_dir, service, provider, _sink) = setup_service().await;
    service
        .db()
        .upsert_messages_and_rebuild_threads(
            "acc1",
            &[sample_message("m1", "t1", vec!["mb_archive"], 1_000)],
        )
        .unwrap();
    service
        .db()
        .upsert_snooze("acc1", "t1", 5_000, 1_000, false, 1_100)
        .unwrap();

    provider.set_fail_mutations(true);
    let result = service.unsnooze_thread("acc1", "t1", true).await;
    assert!(result.is_err());

    let remaining = service.list_snoozes("acc1").unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].thread_id, "t1");
}
