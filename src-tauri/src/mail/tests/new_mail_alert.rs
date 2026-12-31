//! What the NEW-MAIL banner carries to the delivery seam — the sound id.
//!
//! A NEW file rather than more cases in `tests/sync.rs`, for the reason that file
//! states for its own existence: `tests/sync.rs` is the OUTBOX half of
//! `mail/sync.rs`, and this is the other half's notification path. Different
//! subject, different fixtures, and `tests/sync.rs` already carries a
//! `Harness` built around a failing-submission provider.
//!
//! WHY THIS IS A TEST AND NOT A COMMENT: the banner's `AlertText.sound` is the one
//! fact on this path that a user configures and nothing checks. It decides TWO
//! things at the transport, both of them audible:
//!
//! 1. [`alert_hints`](crate::attention::delivery::bus::alert_hints) — every id but
//!    `"system"` sends `suppress-sound: true`, so the id also chooses whether the
//!    notification server makes its OWN noise alongside ours;
//! 2. `delivery::production`'s cue — a non-empty, playable id means
//!    [`play_native`](crate::attention::sound::play_native) fires a clip.
//!
//! So a hardcoded id here is not cosmetic: it is the app making a sound the person
//! did not choose, and muting the server on their behalf while doing it.
//!
//! The seam is `MailService::set_notification_delivery`, which is what
//! `lib.rs` wires to the SAME production `Delivery` the Attention timer uses. The
//! test installs a recording closure there and drives a real delta sync through
//! `sync_account_now` — no bus, no window, no settings file.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use serde_json::Value;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

use crate::agent::EventSink;
use crate::attention::AlertText;
use crate::mail::auth::FileSecretStore;
use crate::mail::db::{MailDb, MailSyncState};
use crate::mail::error::MailError;
use crate::mail::provider::{ChangeSignal, MailProvider, SyncChangesOutcome, SyncDelta};
use crate::mail::service::MailService;
use crate::mail::types::{
    AccountSyncStatus, AuthKind, DiscoveredAccount, DraftInput, EmailAddress, MailAccount,
    MailMutation, Mailbox, ProviderCapabilities, ProviderKind, RawMailMessage, SavedDraft,
    SearchHit,
};

struct NoopSink;
impl EventSink for NoopSink {
    fn emit(&self, _event: &str, _payload: Value) {}
}

/// Every alert the delivery seam was handed, in order. The closure records and
/// returns nothing, which is exactly the `Delivery` shape
/// (`Arc<dyn Fn(&AlertText) + Send + Sync>`).
#[derive(Default)]
struct RecordedAlerts {
    alerts: Mutex<Vec<AlertText>>,
}

impl RecordedAlerts {
    fn recorded(&self) -> Vec<AlertText> {
        self.alerts.lock().unwrap().clone()
    }
}

/// One delta carrying a single new unread Inbox message: the exact shape
/// `notify_new_inbox_messages` alerts on.
///
/// `received_at` is a parameter and not a constant because the new-mail watermark
/// counts on it: two syncs carrying the SAME timestamp make the second one's
/// arrival indistinguishable from the first, and the count comes back 0.
fn delta_with_one_new_inbox_message(id: &str, received_at: i64) -> SyncDelta {
    SyncDelta {
        mailbox_state: "ms2".into(),
        thread_state: "ts2".into(),
        email_state: "es2".into(),
        upserted_mailboxes: vec![Mailbox {
            id: "mb_inbox".into(),
            account_id: "acc_1".into(),
            name: "Inbox".into(),
            parent_id: None,
            role: Some("inbox".into()),
            sort_order: 0,
            total_emails: 1,
            unread_emails: 1,
            total_threads: 1,
            unread_threads: 1,
        }],
        destroyed_mailbox_ids: Vec::new(),
        upserted_messages: vec![fixture_raw_msg(
            id,
            "t1",
            "boss@corp.example",
            "Standup in 5",
            received_at,
        )],
        destroyed_email_ids: Vec::new(),
        thread_email_map: Vec::new(),
    }
}

/// The same single new unread INBOX message, but flagged `$junk` — the exact
/// state the wire can produce (a `$junk` message sitting in Inbox) and the
/// exact state the suppression clause exists for. Everything about it is
/// banner-worthy EXCEPT that flag.
fn delta_with_one_new_inbox_junk_message(id: &str, received_at: i64) -> SyncDelta {
    let mut delta = delta_with_one_new_inbox_message(id, received_at);
    if let Some(msg) = delta.upserted_messages.first_mut() {
        msg.is_junk = true;
    }
    delta
}

fn fixture_raw_msg(
    id: &str,
    thread_id: &str,
    from_email: &str,
    subject: &str,
    received_at: i64,
) -> RawMailMessage {
    RawMailMessage {
        id: id.into(),
        thread_id: thread_id.into(),
        mailbox_ids: vec!["mb_inbox".into()],
        from: vec![EmailAddress {
            name: Some("Boss".into()),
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
        received_at,
        sent_at: Some(received_at),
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

struct NewMailProvider {
    /// One delta per `sync_changes` call, in order. A QUEUE and not an `Option`
    /// because the watermark needs a SEEDING sync before it can count anything
    /// (see `count_and_advance_new_mail_watermark`), and a single-shot provider
    /// cannot express "seed, then arrive".
    deltas: Mutex<VecDeque<SyncDelta>>,
}

#[async_trait]
impl MailProvider for NewMailProvider {
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            server_threads: true,
            delta_sync: true,
            push_events: false,
            search_snippets: false,
            identities: true,
            can_submit: false,
            batch_mutations: false,
        }
    }
    async fn discover(&self) -> Result<DiscoveredAccount, MailError> {
        unimplemented!()
    }
    async fn sync_mailboxes(&self) -> Result<(String, Vec<Mailbox>), MailError> {
        unimplemented!()
    }
    async fn bootstrap_sync(&self, _s: i64, _m: u32) -> Result<SyncDelta, MailError> {
        // Answers the SAME queue as `sync_changes`, and is NOT dead weight:
        // `apply_sync_delta` runs a repair bootstrap when `inbox_needs_repair` says
        // the Inbox is incomplete (`mail/sync.rs`), and a fixture that creates an
        // account and syncs it can land there. `unimplemented!()` turns that into a
        // panic in the middle of an unrelated assertion, which reads as a bug in
        // the code under test rather than a gap in the fixture.
        let mut slot = self.deltas.lock().unwrap();
        match slot.pop_front() {
            Some(delta) => Ok(delta),
            None => Ok(SyncDelta {
                mailbox_state: "ms".into(),
                thread_state: "ts".into(),
                email_state: "es".into(),
                upserted_mailboxes: Vec::new(),
                destroyed_mailbox_ids: Vec::new(),
                upserted_messages: Vec::new(),
                destroyed_email_ids: Vec::new(),
                thread_email_map: Vec::new(),
            }),
        }
    }
    async fn sync_changes(
        &self,
        _m: &str,
        _t: &str,
        _e: &str,
    ) -> Result<SyncChangesOutcome, MailError> {
        let mut slot = self.deltas.lock().unwrap();
        match slot.pop_front() {
            Some(delta) => Ok(SyncChangesOutcome::Delta(delta)),
            None => Ok(SyncChangesOutcome::NeedsFullResync),
        }
    }
    async fn fetch_thread(&self, _id: &str) -> Result<Vec<RawMailMessage>, MailError> {
        Ok(Vec::new())
    }
    async fn fetch_emails(&self, _ids: &[String]) -> Result<Vec<RawMailMessage>, MailError> {
        Ok(Vec::new())
    }
    async fn search(
        &self,
        _q: &str,
        _m: Option<&str>,
        _sort: crate::mail::types::MailSearchSort,
        _l: u32,
    ) -> Result<Vec<SearchHit>, MailError> {
        Ok(Vec::new())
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
    async fn submit_draft(&self, _e: &str, _i: &str) -> Result<String, MailError> {
        unimplemented!()
    }
    async fn upload_blob(&self, _mime: &str, _bytes: Vec<u8>) -> Result<String, MailError> {
        Err(MailError::NotFound("no uploads in this fixture".into()))
    }
    async fn download_blob(&self, _id: &str, _name: &str) -> Result<Vec<u8>, MailError> {
        Err(MailError::NotFound("no blobs in this fixture".into()))
    }
    async fn subscribe_changes(
        &self,
        _cancel: CancellationToken,
    ) -> Result<Option<BoxStream<'static, ChangeSignal>>, MailError> {
        Ok(None)
    }
}

/// A service wired to a delta provider, an Inbox mailbox, a sync state (so the
/// delta path is taken rather than a bootstrap) and a RECORDING delivery seam.
async fn harness_with_delivery() -> (TempDir, Arc<MailService>, Arc<RecordedAlerts>) {
    harness_with_delivery_for(seeding_then_arriving()).await
}

/// The same harness over an explicit delta queue, so a case can vary exactly
/// one field of the arrival (junk or not) without cloning the fixture stack.
async fn harness_with_delivery_for(
    deltas: VecDeque<SyncDelta>,
) -> (TempDir, Arc<MailService>, Arc<RecordedAlerts>) {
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
    // The sync state is what makes `sync_account_now` take the DELTA path; without
    // it the service bootstraps and `full_resync` suppresses the banner entirely.
    service
        .db()
        .set_sync_state(&MailSyncState {
            account_id: "acc_1".into(),
            mailbox_state: "ms1".into(),
            thread_state: "ts1".into(),
            email_state: "es1".into(),
            updated_at_ms: 1,
        })
        .unwrap();

    let provider = Arc::new(NewMailProvider {
        deltas: Mutex::new(deltas),
    });
    service.register_provider("acc_1", provider).await;

    let recorded = Arc::new(RecordedAlerts::default());
    let shared = recorded.clone();
    service.set_notification_delivery(Arc::new(move |text: &AlertText| {
        shared.alerts.lock().unwrap().push(text.clone());
    }));

    // ⚠ TWO syncs, and the first one exists ONLY to seed the watermark.
    //
    // `count_and_advance_new_mail_watermark` returns `Ok(None)` on a NULL watermark
    // — the seeding case, which deliberately reports nothing so a fresh install
    // does not announce every message it already holds. A fixture that syncs once
    // therefore never reaches the emit AT ALL, and any assertion about the emit
    // passes on nothing. That is a vacuous test, not a passing one.
    service.sync_account_now("acc_1").await.unwrap();
    service.sync_account_now("acc_1").await.unwrap();

    (dir, service, recorded)
}

/// The watermark's two-step: a sync that SEEDS the watermark from an existing
/// message, then a sync whose message is genuinely newer and therefore counted.
fn seeding_then_arriving() -> VecDeque<SyncDelta> {
    VecDeque::from([
        delta_with_one_new_inbox_message("e_seed", 1_700_000_000_000),
        delta_with_one_new_inbox_message("e_new", 1_700_000_100_000),
    ])
}

/// THE BUG THIS CLOSES. The banner hardcoded `sound: "pop"`, so EVERY arrival made
/// a noise the person never chose — including when Settings said `none`, which is
/// an explicit silence. The id is also what `alert_hints` reads to decide whether
/// the notification server is muted, so the hardcode decided that too.
///
/// The pinned behaviour: the banner does NOT hand the delivery seam a playable
/// clip id. Silence is `""` (ADR 0133: no hint is "server decides", and the app's
/// own cue is the only sound a chosen preset makes — the renderer plays it), and
/// `"system"` is preserved for the one id that is the server's to make.
///
/// ⚠ This test asserts ABSENCE of a clip id, not the presence of `"none"`: which
/// id the banner sends is the design decision recorded next to the change, and the
/// property that must never regress is "the banner is not the app's sound".
#[tokio::test]
async fn the_new_mail_banner_hands_the_delivery_seam_no_playable_clip_id() {
    let (_dir, service, recorded) = harness_with_delivery().await;

    // The same two-step seeding the helper above documents.
    service.sync_account_now("acc_1").await.unwrap();
    service.sync_account_now("acc_1").await.unwrap();

    // ⚠ TWO banners, and that is the fixture rather than a defect: the seeding sync
    // and the arriving sync each carry a message newer than the watermark, so each
    // one alerts. What matters below is that EVERY banner the seam saw carries no
    // clip id — asserting on one of them would leave the other unchecked, and the
    // bug this closes was a literal at a single site.
    let alerts = recorded.recorded();
    assert!(
        !alerts.is_empty(),
        "the fixture must deliver at least one banner, or this proves nothing about its sound"
    );

    let id = &alerts[alerts.len() - 1].sound;
    assert!(
        crate::attention::sound::preset_bytes(id).is_none(),
        "the banner must not hand the delivery seam a PLAYABLE clip id, got {id:?} — \
         a clip here is a sound the person did not choose, and it fires for every \
         arrival regardless of the Settings preset"
    );

    // Every banner on this path, not just the one above: the property is "the
    // banner is not the app's sound", and a second site would fail it too.
    for (index, alert) in alerts.iter().enumerate() {
        assert!(
            crate::attention::sound::preset_bytes(&alert.sound).is_none(),
            "banner #{index} carries the playable clip id {:?} — a clip here is a              sound the person did not choose, and it fires for every arrival              regardless of the Settings preset",
            alert.sound
        );
    }

    // The banner is still a banner: the text is composed, and the click token is
    // still routable. Only the SOUND changed.
    let last = alerts.last().unwrap();
    assert_eq!(last.title, "Boss");
    assert_eq!(last.body, "Standup in 5");
    assert!(
        last.click_token.starts_with("mail:acc_1:"),
        "the click token must stay routable, got {:?}",
        last.click_token
    );
}

/// THE BANNER SUPPRESSIONS JUNK. A `$junk` message sitting in Inbox — the wire
/// can produce exactly that — is news the new-mail COUNT deliberately silences,
/// and `notify_new_inbox_messages`' `!msg.is_junk` clause is what stops the
/// banner from shouting the same news out loud. That clause had no test: every
/// delta in this file arrived with `is_junk: false`, so deleting the clause left
/// the suite green while the banner would announce junk mail.
///
/// The test carries its OWN positive control (an otherwise identical arrival
/// WITHOUT the flag, which must fire), because an assertion of absence over a
/// harness that might deliver nothing at all proves nothing.
#[tokio::test]
async fn a_junk_flagged_arrival_does_not_fire_the_new_mail_banner() {
    // THE SCHEDULE. The harness runs two syncs before this body; the body runs
    // two more. No repair bootstrap fires anywhere in the run: after slot 1 is
    // stored, `inbox_needs_repair` compares expected (the Inbox mailbox's
    // `total_threads`, capped by `MAX_INBOX_BOOTSTRAP_THREADS`) against the
    // locally counted threads and gets 1 < 1 = false, so the queue is drawn
    // ONLY by the delta path — one slot per sync, in order. The two harness
    // syncs consume slots 1-2; the two body syncs consume 3-4; slot 5 below is
    // slack so the control cannot miss if the schedule ever shifts.
    //   sync 1 — slot 1, junk in Inbox: SEEDS the watermark, and this is the
    //            REDDENING half: `existing_ids` is computed BEFORE the upsert,
    //            so `e_junk` is not yet stored and passes the existence check —
    //            `!msg.is_junk` is the only thing between this arrival and a
    //            banner (the timestamp is the watermark's seed, not a counter);
    //   sync 2 — slot 2, the junk message again: now suppressed by the
    //            EXISTENCE check (`existing_ids` contains `e_junk`), same
    //            timestamp counts nothing — no banner either way;
    //   body sync 3 — slot 3, the junk message once more, same timestamp: the
    //            watermark counts nothing, and `!is_junk` is again the only
    //            thing between this re-arrival and a banner — Inbox membership
    //            does NOT exclude it, so the FLAG clause alone is under test;
    //   body sync 4 — slot 4, an ordinary unread Inbox message, NEWER: counts
    //            and must banner — the positive control.
    let (_dir, service, recorded) = harness_with_delivery_for(VecDeque::from([
        delta_with_one_new_inbox_junk_message("e_junk", 1_700_000_000_000),
        delta_with_one_new_inbox_junk_message("e_junk", 1_700_000_000_000),
        delta_with_one_new_inbox_junk_message("e_junk", 1_700_000_000_000),
        delta_with_one_new_inbox_message("e_ordinary", 1_700_000_100_000),
        delta_with_one_new_inbox_message("e_ordinary", 1_700_000_100_000),
    ]))
    .await;

    let after_junk_syncs = recorded.recorded();
    assert!(
        after_junk_syncs.is_empty(),
        "a $junk arrival must NOT fire the new-mail banner — the alert count \
         already silences it, and the banner is the same news out loud"
    );

    // THE CONTROL: one ordinary, newer arrival must banner, or the absence
    // above could pass on a harness that never delivers at all.
    // TWO control syncs: per the schedule above the first delivers the control
    // (slot 4); the second is the queue's slack — an empty queue answers
    // NeedsFullResync, whose bootstrap draws an EMPTY delta that banners
    // nothing, so the extra sync costs nothing if the schedule ever shifts.
    service.sync_account_now("acc_1").await.unwrap();
    service.sync_account_now("acc_1").await.unwrap();
    assert!(
        !recorded.recorded().is_empty(),
        "the control fixture must deliver: if it does not, the junk-suppression \
         assertion above is vacuous"
    );
}

/// THE SECOND HALF OF THE SAME BUG: `notifyNewMail` — the Mail section's own
/// "New mail notifications" switch — gates the BANNER (it is read at
/// `apply_sync_delta`'s two call sites) but was never consulted on the path that
/// reaches the renderer. The cue lives in `useMailNewMailAlert`, which reads only
/// the APP's `attention_alerts_enabled`, so turning the mail switch off used to
/// silence the banner and leave the sound running: one toggle, two owners, and the
/// half the person can hear did not listen.
///
/// The fix belongs at the emit, and this pins the CONTRACT rather than the
/// mechanism: with `notifyNewMail` off, `mail:new-mail` is not emitted, so a
/// listener cannot make noise from it. That is also why the frontend needs no new
/// input — the toggle governs the event, and the event is the cue's only trigger.
///
/// ⚠ This test asserts on the SINK, not on the delivery seam: the banner and the
/// event are two independent outputs of one sync, and only the event has a
/// renderer listening on the other end.
#[tokio::test]
async fn turning_off_new_mail_notifications_stops_the_event_the_cue_listens_to() {
    use crate::mail::service::EVENT_NEW_MAIL;
    use crate::mail::types::MailSettings;

    let dir = TempDir::new().unwrap();
    let db = Arc::new(MailDb::open(&dir.path().join("mail.db")).unwrap());
    let sink = Arc::new(NewMailRecordingSink::default());
    let service = Arc::new(MailService::with_components(
        db.clone(),
        Arc::new(FileSecretStore::new(dir.path().join("auth.json"))),
        dir.path().join("blobs"),
        dir.path().join("ws"),
        sink.clone(),
        reqwest::Client::new(),
    ));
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
    db.set_sync_state(&MailSyncState {
        account_id: "acc_1".into(),
        mailbox_state: "ms1".into(),
        thread_state: "ts1".into(),
        email_state: "es1".into(),
        updated_at_ms: 1,
    })
    .unwrap();
    // THE SWITCH UNDER TEST, off. Everything else stays at its default so the
    // arrival is genuinely new and the only difference from the passing case is
    // this one boolean.
    db.save_settings(&MailSettings {
        notify_new_mail: false,
        ..Default::default()
    })
    .unwrap();

    let provider = Arc::new(NewMailProvider {
        deltas: Mutex::new(seeding_then_arriving()),
    });
    service.register_provider("acc_1", provider).await;
    let recorded = Arc::new(RecordedAlerts::default());
    let shared = recorded.clone();
    service.set_notification_delivery(Arc::new(move |text: &AlertText| {
        shared.alerts.lock().unwrap().push(text.clone());
    }));

    // Seed the watermark first: without it the count path returns `None` and the
    // emit is never reached, which would make the assertion below pass on nothing.
    service.sync_account_now("acc_1").await.unwrap();
    service.sync_account_now("acc_1").await.unwrap();

    assert!(
        sink.events_named(EVENT_NEW_MAIL).is_empty(),
        "`notifyNewMail: false` must stop `mail:new-mail`, or the renderer keeps          making a noise for a switch the person turned off"
    );
    assert!(
        recorded.recorded().is_empty(),
        "and the banner must stay silent too — it was already gated, and this          asserts the two halves did not drift apart"
    );
}

/// The sink for the toggle test, which needs to READ events rather than drop them.
#[derive(Default)]
struct NewMailRecordingSink {
    events: Mutex<Vec<(String, Value)>>,
}

impl NewMailRecordingSink {
    fn events_named(&self, name: &str) -> Vec<Value> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, p)| p.clone())
            .collect()
    }
}

impl EventSink for NewMailRecordingSink {
    fn emit(&self, event: &str, payload: Value) {
        self.events
            .lock()
            .unwrap()
            .push((event.to_string(), payload));
    }
}

/// The counter-pin for the test above: if the banner sends an id that IS playable,
/// the seam plays a clip. This proves the assertion above is load-bearing rather
/// than vacuous — a hardcoded `"pop"` fails it, and so would any future regression.
#[test]
fn the_silence_rule_and_a_clip_id_are_distinguishable_at_the_player() {
    // `preset_bytes` is the same lookup `play_native` uses to decide whether there
    // is anything to play, so it is the right instrument for "would this sound?".
    for clip in ["pop", "chime", "mention", "alert"] {
        assert!(
            crate::attention::sound::preset_bytes(clip).is_some(),
            "{clip:?} is a shipped clip and must read as playable"
        );
    }
    for silent in ["", "none", "system", "Pop"] {
        assert!(
            crate::attention::sound::preset_bytes(silent).is_none(),
            "{silent:?} must NOT read as playable — it is the app's silence or the server's job"
        );
    }
}

#[tokio::test]
async fn single_arrival_carries_configured_actions_and_multi_arrival_summary_has_none() {
    use crate::attention::AlertAction;
    use crate::mail::types::{MailNotificationAction, MailSettings};

    let multi_delta = SyncDelta {
        mailbox_state: "ms3".into(),
        thread_state: "ts3".into(),
        email_state: "es3".into(),
        upserted_mailboxes: vec![Mailbox {
            id: "mb_inbox".into(),
            account_id: "acc_1".into(),
            name: "Inbox".into(),
            parent_id: None,
            role: Some("inbox".into()),
            sort_order: 0,
            total_emails: 1,
            unread_emails: 1,
            total_threads: 1,
            unread_threads: 1,
        }],
        destroyed_mailbox_ids: Vec::new(),
        upserted_messages: vec![
            fixture_raw_msg("e_m1", "t_m1", "a@example.com", "First", 1_700_000_200_000),
            fixture_raw_msg("e_m2", "t_m2", "b@example.com", "Second", 1_700_000_300_000),
        ],
        destroyed_email_ids: Vec::new(),
        thread_email_map: Vec::new(),
    };

    let (_dir, service, recorded) = harness_with_delivery_for(VecDeque::from([
        delta_with_one_new_inbox_message("e_seed", 1_700_000_000_000),
        delta_with_one_new_inbox_message("e_single", 1_700_000_100_000),
        multi_delta,
        delta_with_one_new_inbox_message("e_custom", 1_700_000_400_000),
    ]))
    .await;

    // Default settings: single arrival carries Archive + Mark as read.
    let alerts_after_single = recorded.recorded();
    let single_alert = alerts_after_single
        .last()
        .expect("single arrival must deliver an alert");
    assert_eq!(
        single_alert.actions,
        vec![
            AlertAction {
                id: "mail:archive".into(),
                label: "Archive".into(),
            },
            AlertAction {
                id: "mail:markRead".into(),
                label: "Mark as read".into(),
            },
        ]
    );

    // Multi-arrival collapsed summary ("2 new emails") must carry NO actions.
    service.sync_account_now("acc_1").await.unwrap();
    let alerts_after_multi = recorded.recorded();
    let multi_alert = alerts_after_multi
        .last()
        .expect("multi arrival must deliver summary alert");
    assert_eq!(multi_alert.title, "2 new emails");
    assert!(
        multi_alert.actions.is_empty(),
        "collapsed multi-email summary must not carry per-thread action buttons"
    );

    // Custom configured actions (Star + Trash) appear in canonical order.
    service
        .db()
        .save_settings(&MailSettings {
            notification_actions: vec![MailNotificationAction::Star, MailNotificationAction::Trash],
            ..Default::default()
        })
        .unwrap();
    service.sync_account_now("acc_1").await.unwrap();
    let alerts_after_custom = recorded.recorded();
    let custom_alert = alerts_after_custom
        .last()
        .expect("custom-settings single arrival must deliver alert");
    assert_eq!(
        custom_alert.actions,
        vec![
            AlertAction {
                id: "mail:trash".into(),
                label: "Delete".into(),
            },
            AlertAction {
                id: "mail:star".into(),
                label: "Star".into(),
            },
        ]
    );
}
