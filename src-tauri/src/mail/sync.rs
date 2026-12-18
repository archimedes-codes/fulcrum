//! Background sync workers (SSE push + 5-minute safety poll + outbox delivery),
//! `MailService` sync/outbox execution, and raw-message ingest pipeline.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::stream::{BoxStream, StreamExt};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::attention::AlertText;
use crate::mail::classify::{classify_smart_category, parse_auth_results};
use crate::mail::db::MailSyncState;
use crate::mail::error::MailError;
use crate::mail::jmap::MAX_INBOX_BOOTSTRAP_THREADS;
use crate::mail::provider::{ChangeSignal, MailProvider, SyncChangesOutcome, SyncDelta};
use crate::mail::sanitize::sanitize_email_html;
use crate::mail::service::{MailService, EVENT_NEW_MAIL, EVENT_OUTBOX_UPDATED, EVENT_SYNC_UPDATED};
use crate::mail::types::{
    AccountSyncStatus, MailMessage, MailSettings, OutboxEntry, OutboxStatus, RawMailMessage,
};

const OUTBOX_POLL_INTERVAL: Duration = Duration::from_secs(1);
const SAFETY_SYNC_INTERVAL: Duration = Duration::from_secs(300);
const MS_PER_DAY: i64 = 86_400_000;
const MAX_OUTBOX_ATTEMPTS: i64 = 3;
/// A thread wider than this is not backfilled (see `backfill_thread_membership`).
const MAX_BACKFILL_IDS_PER_THREAD: usize = 1_000;
/// Hard ceiling on the ids one delta sync backfills, across every thread.
const MAX_BACKFILL_IDS_PER_SYNC: usize = 2_000;
const OUTBOX_BASE_BACKOFF_MS: i64 = 5_000;

impl MailService {
    /// Runs a bootstrap or incremental delta sync for `account_id`, classifying
    /// and sanitizing every message, persisting transactionally, and emitting
    /// `mail:sync-updated` and `mail:account-status`.
    pub async fn sync_account_now(&self, account_id: &str) -> Result<(), MailError> {
        let sync_lock = self.sync_lock_for(account_id);
        let _sync_guard = sync_lock.lock().await;

        let _ = self
            .db()
            .get_account(account_id)?
            .ok_or_else(|| MailError::NotFound(format!("mail account `{account_id}` not found")))?;

        self.set_and_emit_status(account_id, AccountSyncStatus::Syncing, None, None)?;

        let provider = match self.provider_for(account_id).await {
            Ok(p) => p,
            Err(err) => {
                self.record_sync_failure(account_id, &err);
                return Err(err);
            }
        };

        let settings = self.db().get_settings()?;
        let since_ms = current_time_ms().saturating_sub(i64::from(settings.sync_days) * MS_PER_DAY);
        let existing_state = self.db().get_sync_state(account_id)?;

        let fetch_result = match existing_state {
            Some(state) => match provider
                .sync_changes(
                    &state.mailbox_state,
                    &state.thread_state,
                    &state.email_state,
                )
                .await
            {
                Ok(SyncChangesOutcome::Delta(delta)) => Ok((delta, false)),
                Ok(SyncChangesOutcome::NeedsFullResync) => provider
                    .bootstrap_sync(since_ms, settings.max_bootstrap_threads)
                    .await
                    .map(|d| (d, true)),
                Err(err) => Err(err),
            },
            None => provider
                .bootstrap_sync(since_ms, settings.max_bootstrap_threads)
                .await
                .map(|d| (d, true)),
        };

        let (mut delta, full_resync) = match fetch_result {
            Ok(pair) => pair,
            Err(err) => {
                self.record_sync_failure(account_id, &err);
                return Err(err);
            }
        };

        // Delta path only: a bootstrap already fetched whole threads.
        if !full_resync {
            if let Err(err) = self
                .backfill_thread_membership(account_id, &provider, &mut delta)
                .await
            {
                // The reply in hand is still worth persisting, so a failed
                // backfill degrades to the previous behaviour rather than
                // discarding the delta that triggered it.
                crate::agent::debuglog::log(&format!(
                    "mail thread membership backfill failed: {err}"
                ));
            }
        }

        let (mut upserted_count, mut destroyed_count, mut synced_at) =
            self.apply_sync_delta(account_id, delta, full_resync, &settings)?;
        let mut effective_full_resync = full_resync;

        if full_resync {
            self.mark_inbox_repaired(account_id);
        } else if self.inbox_needs_repair(account_id)? {
            // An account bootstrapped before Inbox-first sync may still be missing
            // older Inbox threads crowded out by Archive/Sent volume. Run one
            // repair bootstrap after delta sync so the Inbox is complete.
            let repair_delta = match provider
                .bootstrap_sync(since_ms, settings.max_bootstrap_threads)
                .await
            {
                Ok(d) => d,
                Err(err) => {
                    self.record_sync_failure(account_id, &err);
                    return Err(err);
                }
            };
            (upserted_count, destroyed_count, synced_at) =
                self.apply_sync_delta(account_id, repair_delta, true, &settings)?;
            effective_full_resync = true;
            self.mark_inbox_repaired(account_id);
        }

        self.set_and_emit_status(account_id, AccountSyncStatus::Idle, None, Some(synced_at))?;
        self.sink().emit(
            EVENT_SYNC_UPDATED,
            json!({
                "accountId": account_id,
                "upsertedMessages": upserted_count,
                "destroyedMessages": destroyed_count,
                "fullResync": effective_full_resync,
                "syncedAt": synced_at,
            }),
        );

        // NEW MAIL, counted from `received_at` rather than from `upserted_count`.
        //
        // ORDER MATTERS: this runs AFTER the delta and the messages are committed,
        // so the watermark sees exactly what this sync wrote and nothing from the
        // next one. It also runs AFTER `set_and_emit_status`, so an alert cannot
        // claim mail arrived before the status says the sync finished.
        //
        // ⚠ GATED ON `notify_new_mail`, AND THE GATE HAS TO BE HERE RATHER THAN
        // DOWN AT THE COUNT. The watermark is STATE: `count_and_advance_…` moves it
        // forward as a side effect, so a count taken while the switch is off and
        // thrown away still CONSUMES the arrivals — and the next sync with the
        // switch on would report nothing for mail that arrived meanwhile. Skipping
        // the whole branch leaves the watermark where it was.
        //
        // WHY THE GATE BELONGS ON THE EVENT AND NOT IN THE RENDERER: the cue lives
        // in `useMailNewMailAlert`, which reads only the APP's
        // `attention_alerts_enabled` and holds no `MailSettings` handle — so the
        // mail switch had no way to reach it. The result was one toggle with two
        // owners and the audible half listening to neither: "New mail notifications"
        // off silenced the BANNER and left the SOUND running. Gating the emit
        // governs both, and it is the one place the two halves cannot drift apart.
        //
        // `Ok(None)` is the silent case and is NOT an error: it means the watermark
        // was seeded (a fresh install, or a `mail.db` upgraded by
        // `ensure_new_mail_watermark_column`) or there is no sync_state row yet.
        // Alerting on either would announce a mailbox the user has not seen change.
        // A failure is logged and swallowed rather than propagated: the sync itself
        // succeeded, and failing it over an alert would turn a cosmetic problem
        // into a mailbox that will not sync.
        if settings.notify_new_mail {
            match self.db().count_and_advance_new_mail_watermark(account_id) {
                Ok(Some(count)) if count > 0 => self.emit_new_mail(account_id, count, synced_at),
                Ok(_) => {}
                Err(err) => {
                    crate::agent::debuglog::log(&format!(
                        "new-mail watermark could not be read for {account_id}: {err}"
                    ));
                }
            }
        }
        Ok(())
    }

    /// Emit `mail:new-mail` — the one event that means an ARRIVAL rather than a
    /// change (`service.rs` owns that distinction; this method only sends it).
    fn emit_new_mail(&self, account_id: &str, count: i64, synced_at: i64) {
        self.sink().emit(
            EVENT_NEW_MAIL,
            json!({
                "accountId": account_id,
                "count": count,
                "syncedAt": synced_at,
            }),
        );
        // NO CUE IS EMITTED FROM HERE, AND THAT IS A DELIBERATE OMITSION.
        //
        // The preset and the mute switch both live in the APP's `Settings`
        // (`attention_alert_sound`, `attention_alerts_enabled`), while this runs
        // against `MailSettings` — a different struct over a different table.
        // Threading a config handle into `MailService` for one string would couple
        // the mail store to the settings file, and copying the id into `mail.db`
        // would give the person two switches that can disagree about whether mail
        // makes noise.
        //
        // So this event carries the ARRIVAL and nothing else, and the renderer
        // decides what to play — where the app's settings, the focus state, and
        // `lib/alertSound.ts`'s preset map already live. See
        // `useMailNewMailAlert` for the listener, and
        // `src-tauri/src/mail/tests/new_mail_alert.rs` for the pin that keeps the
        // banner itself from becoming a second owner of the sound.
    }

    fn apply_sync_delta(
        &self,
        account_id: &str,
        delta: SyncDelta,
        full_resync: bool,
        settings: &MailSettings,
    ) -> Result<(usize, usize, i64), MailError> {
        let mut thread_list_ids: HashMap<String, Vec<String>> = HashMap::new();
        for raw in &delta.upserted_messages {
            let entry = thread_list_ids.entry(raw.thread_id.clone()).or_default();
            if let Some(list_id) = raw.list_id.as_ref().filter(|s| !s.trim().is_empty()) {
                entry.push(list_id.clone());
            }
        }

        let ingested: Vec<MailMessage> = delta
            .upserted_messages
            .into_iter()
            .map(|raw| ingest_raw_message(account_id, raw))
            .collect();
        let existing_ids = if !full_resync && settings.notify_new_mail && !ingested.is_empty() {
            let ids: Vec<String> = ingested.iter().map(|m| m.id.clone()).collect();
            self.db().existing_message_ids(account_id, &ids)?
        } else {
            HashSet::new()
        };
        let upserted_count = ingested.len();
        let destroyed_count = delta.destroyed_email_ids.len();
        let synced_at = current_time_ms();
        let new_sync_state = MailSyncState {
            account_id: account_id.to_string(),
            mailbox_state: delta.mailbox_state,
            thread_state: delta.thread_state,
            email_state: delta.email_state,
            updated_at_ms: synced_at,
        };

        if full_resync {
            self.db().replace_account_sync_cache(
                account_id,
                &delta.upserted_mailboxes,
                &ingested,
                &new_sync_state,
            )?;
        } else {
            if !delta.upserted_mailboxes.is_empty() {
                self.db()
                    .upsert_mailboxes(account_id, &delta.upserted_mailboxes)?;
            }
            if !delta.destroyed_mailbox_ids.is_empty() {
                self.db()
                    .delete_mailboxes(account_id, &delta.destroyed_mailbox_ids)?;
            }
            if !ingested.is_empty() {
                self.db()
                    .upsert_messages_and_rebuild_threads(account_id, &ingested)?;
            }
            if !delta.destroyed_email_ids.is_empty() {
                self.db()
                    .destroy_messages(account_id, &delta.destroyed_email_ids)?;
            }
            self.db().set_sync_state(&new_sync_state)?;
        }

        if !full_resync && settings.notify_new_mail && !ingested.is_empty() {
            self.notify_new_inbox_messages(account_id, &ingested, &existing_ids);
        }

        Ok((upserted_count, destroyed_count, synced_at))
    }

    fn inbox_needs_repair(&self, account_id: &str) -> Result<bool, MailError> {
        if self.has_repaired_inbox(account_id) {
            return Ok(false);
        }
        let mailboxes = self.db().list_mailboxes(account_id)?;
        let Some(inbox) = mailboxes.iter().find(|m| {
            m.role
                .as_deref()
                .is_some_and(|r| r.eq_ignore_ascii_case("inbox"))
        }) else {
            return Ok(false);
        };
        let expected = u32::try_from(inbox.total_threads)
            .unwrap_or(u32::MAX)
            .min(MAX_INBOX_BOOTSTRAP_THREADS);
        if expected == 0 {
            return Ok(false);
        }
        let local = self.db().count_threads_in_mailbox(account_id, &inbox.id)?;
        Ok(local < expected)
    }

    /// Enqueues a saved draft into the SQLite outbox with the Undo Send delay,
    /// wakes the outbox worker, and emits `mail:outbox-updated`.
    ///
    /// A draft that already has a live row is RE-ARMED IN PLACE rather than queued a
    /// second time (see [`MailDb::requeue_failed_outbox_for_retry`]). That is the
    /// Retry fix: minting a fresh UUID for every call left the failed row alive with
    /// its own Retry button, and since `submit_draft` creates a new
    /// `EmailSubmission` per call, pressing Retry twice sent the same message twice.
    ///
    /// A row that is `queued` or `sending` is NOT touched — that send is already in
    /// flight and re-arming it would reset another worker's state — so a second call
    /// for such a draft returns the existing row unchanged rather than racing it.
    pub fn queue_send(
        &self,
        account_id: &str,
        draft_email_id: &str,
        identity_id: &str,
        subject: &str,
        to_summary: &str,
    ) -> Result<OutboxEntry, MailError> {
        let _ = self
            .db()
            .get_account(account_id)?
            .ok_or_else(|| MailError::NotFound(format!("mail account `{account_id}` not found")))?;

        let settings = self.db().get_settings()?;
        let created_at_ms = current_time_ms();
        let send_at_ms = created_at_ms + i64::from(settings.undo_send_secs) * 1000;

        if let Some(existing) = self
            .db()
            .find_live_outbox_for_draft(account_id, draft_email_id)?
        {
            if existing.status == OutboxStatus::Failed {
                self.db()
                    .requeue_failed_outbox_for_retry(&existing.id, send_at_ms)?;
                if let Some(rearmed) = self.db().get_outbox_entry(&existing.id)? {
                    self.outbox_notify().notify_one();
                    self.emit_outbox_updated(&rearmed);
                    return Ok(rearmed);
                }
            }
            // Still queued or mid-flight: the send the caller is asking for is
            // already scheduled. Hand back that row rather than queueing a duplicate.
            return Ok(existing);
        }

        let entry = OutboxEntry {
            id: format!("outbox_{}", uuid::Uuid::new_v4().simple()),
            account_id: account_id.to_string(),
            draft_email_id: draft_email_id.to_string(),
            identity_id: identity_id.to_string(),
            subject: subject.to_string(),
            to_summary: to_summary.to_string(),
            send_at_ms,
            status: OutboxStatus::Queued,
            attempts: 0,
            last_error: None,
            created_at_ms,
        };
        self.db().enqueue_outbox(&entry)?;
        self.outbox_notify().notify_one();
        self.emit_outbox_updated(&entry);
        Ok(entry)
    }

    /// Cancels a `Queued` outbox item before submission, or RETIRES a `failed` one
    /// so the warning can be dismissed. Returns `false` when the row was in neither
    /// state (already sent, mid-submission, or gone).
    pub fn cancel_send(&self, outbox_id: &str) -> Result<bool, MailError> {
        let cancelled = self.db().cancel_outbox(outbox_id)?;
        if cancelled {
            if let Some(entry) = self.db().get_outbox_entry(outbox_id)? {
                self.emit_outbox_updated(&entry);
            }
        }
        Ok(cancelled)
    }

    pub fn list_active_outbox(
        &self,
        account_id: Option<&str>,
    ) -> Result<Vec<OutboxEntry>, MailError> {
        self.db().list_active_outbox(account_id)
    }

    /// Marks any outbox rows left in `sending` across an abrupt restart as
    /// `failed` and emits `mail:outbox-updated` for each recovered row.
    pub fn recover_stuck_sending_outbox(&self) -> Result<usize, MailError> {
        let recovered = self.db().recover_stuck_sending_outbox()?;
        for entry in &recovered {
            self.emit_outbox_updated(entry);
        }
        Ok(recovered.len())
    }

    /// Submits every `Queued` outbox entry whose `send_at_ms <= now_ms`.
    /// Transient `Network`/`TemporaryAuthLocked` failures re-queue with
    /// exponential backoff (`5s * 2^attempts`, max 3 attempts).
    /// Returns the number of entries successfully submitted.
    pub async fn flush_due_outbox_once(&self, now_ms: i64) -> Result<usize, MailError> {
        let due = self.db().due_outbox_entries(now_ms)?;
        let mut sent_count = 0usize;

        for entry in due {
            if !self.db().mark_outbox_sending(&entry.id)? {
                continue;
            }
            let submit_res = match self.provider_for(&entry.account_id).await {
                Ok(provider) => {
                    provider
                        .submit_draft(&entry.draft_email_id, &entry.identity_id)
                        .await
                }
                Err(err) => Err(err),
            };
            match submit_res {
                Ok(_) => {
                    self.db().mark_outbox_sent(&entry.id)?;
                    sent_count += 1;
                }
                Err(err) => {
                    let next_attempts = entry.attempts.saturating_add(1);
                    let is_transient = matches!(
                        err,
                        MailError::Network(_) | MailError::TemporaryAuthLocked(_)
                    );
                    if is_transient && next_attempts < MAX_OUTBOX_ATTEMPTS {
                        let shift = entry.attempts.clamp(0, 10) as u32;
                        let backoff_ms = OUTBOX_BASE_BACKOFF_MS.saturating_mul(1i64 << shift);
                        let retry_at = now_ms.saturating_add(backoff_ms);
                        self.db().requeue_outbox_with_backoff(
                            &entry.id,
                            retry_at,
                            &err.to_string(),
                        )?;
                    } else {
                        self.db().mark_outbox_failed(&entry.id, &err.to_string())?;
                    }
                }
            }
            if let Some(updated) = self.db().get_outbox_entry(&entry.id)? {
                self.emit_outbox_updated(&updated);
            }
        }

        Ok(sent_count)
    }

    /// Fetches membership a delta sync was told about but did not receive.
    ///
    /// `thread_email_map` names a changed thread's FULL membership, while
    /// `upserted_messages` carries only what actually changed. For a thread
    /// outside the local cache — older than `sync_days`, or past the bootstrap
    /// cap — that leaves a thread holding nothing but the new reply, and remote
    /// search will not repair it because it short-circuits on any locally
    /// existing thread. So the ids the local DB has never seen are fetched and
    /// appended to the ingest set.
    ///
    /// Bounded twice over: a thread larger than [`MAX_BACKFILL_IDS_PER_THREAD`]
    /// is skipped and a sync fetches at most [`MAX_BACKFILL_IDS_PER_SYNC`], so
    /// one 5,000-message thread cannot stall the sync that delivered a reply.
    async fn backfill_thread_membership(
        &self,
        account_id: &str,
        provider: &Arc<dyn MailProvider>,
        delta: &mut SyncDelta,
    ) -> Result<(), MailError> {
        if delta.thread_email_map.is_empty() {
            return Ok(());
        }
        let arriving: HashSet<&str> = delta
            .upserted_messages
            .iter()
            .map(|m| m.id.as_str())
            .collect();
        let thread_ids: Vec<String> = delta
            .thread_email_map
            .iter()
            .map(|(t, _)| t.clone())
            .collect();
        let stored = self
            .db()
            .stored_message_ids_for_threads(account_id, &thread_ids)?;

        let mut missing: Vec<String> = Vec::new();
        let mut queued: HashSet<String> = HashSet::new();
        for (thread_id, email_ids) in &delta.thread_email_map {
            if email_ids.len() > MAX_BACKFILL_IDS_PER_THREAD {
                continue;
            }
            let have = stored.get(thread_id);
            for id in email_ids {
                if missing.len() >= MAX_BACKFILL_IDS_PER_SYNC {
                    break;
                }
                let local = arriving.contains(id.as_str())
                    || have.is_some_and(|h| h.iter().any(|s| s == id));
                if local || queued.contains(id) {
                    continue;
                }
                queued.insert(id.clone());
                missing.push(id.clone());
            }
        }
        if missing.is_empty() {
            return Ok(());
        }
        delta
            .upserted_messages
            .extend(provider.fetch_emails(&missing).await?);
        Ok(())
    }

    fn set_and_emit_status(
        &self,
        account_id: &str,
        status: AccountSyncStatus,
        last_error: Option<&str>,
        last_synced_at: Option<i64>,
    ) -> Result<(), MailError> {
        self.db()
            .update_account_status(account_id, status, last_error, last_synced_at)?;
        if let Some(account) = self.db().get_account(account_id)? {
            self.emit_account_status(&account);
        }
        Ok(())
    }

    fn record_sync_failure(&self, account_id: &str, err: &MailError) {
        let status = match err {
            MailError::AuthRequired(_) => AccountSyncStatus::AuthRequired,
            MailError::TemporaryAuthLocked(_) => AccountSyncStatus::TempLocked,
            _ => AccountSyncStatus::Error,
        };
        let msg = err.to_string();
        let _ = self.set_and_emit_status(account_id, status, Some(&msg), None);
    }

    fn emit_outbox_updated(&self, entry: &OutboxEntry) {
        self.sink().emit(
            EVENT_OUTBOX_UPDATED,
            json!({
                "accountId": entry.account_id,
                "outboxId": entry.id,
                "status": entry.status,
                "entry": entry,
            }),
        );
    }

    fn notify_new_inbox_messages(
        &self,
        account_id: &str,
        ingested: &[MailMessage],
        existing_ids: &HashSet<String>,
    ) {
        let Some(deliver) = self.notification_delivery() else {
            return;
        };
        let Ok(inbox_ids) = self.db().inbox_mailbox_ids(account_id) else {
            return;
        };
        if inbox_ids.is_empty() {
            return;
        }
        let mut new_unread: Vec<&MailMessage> = ingested
            .iter()
            .filter(|msg| {
                !existing_ids.contains(&msg.id)
                    && !msg.is_seen
                    && !msg.is_draft
                    // ⚠ Junk must be excluded from the BANNER too, not just from
                    // the watermark count: inbox membership is the only reason a
                    // junked message is currently excluded here, and a spam
                    // message that lands in Inbox with `$junk` set would pass.
                    // Without this the banner would still fire on mail the count
                    // already silenced.
                    && !msg.is_junk
                    && msg.mailbox_ids.iter().any(|mb| inbox_ids.contains(mb))
            })
            .collect();
        if new_unread.is_empty() {
            return;
        }
        new_unread.sort_by_key(|a| std::cmp::Reverse(a.received_at));
        let newest = new_unread[0];
        let sender = newest
            .from
            .first()
            .and_then(|a| {
                a.name
                    .as_deref()
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                    .or(Some(a.email.as_str()))
            })
            .unwrap_or("New email");
        let subject = if newest.subject.trim().is_empty() {
            if newest.preview.trim().is_empty() {
                "(no subject)"
            } else {
                newest.preview.trim()
            }
        } else {
            newest.subject.trim()
        };
        let (title, body) = if new_unread.len() == 1 {
            (sender.to_string(), subject.to_string())
        } else {
            (
                format!("{} new emails", new_unread.len()),
                format!("{sender}: {subject}"),
            )
        };
        let alert = AlertText {
            title,
            body,
            click_token: format!("mail:{account_id}:{}", newest.thread_id),
            // ⚠ NO CLIP ID HERE, AND THE ABSENCE IS THE FIX — do not "restore" it.
            //
            // This field used to be hardcoded `"pop"`, which made the banner the
            // app's SOUND rather than its banner: `delivery::production` reads the
            // same id twice — `alert_hints` to decide whether to mute the
            // notification server, and `sound::play_native` to decide whether to
            // play a clip. A literal `"pop"` therefore made EVERY arrival audible
            // with a clip the person never chose, including when Settings said
            // `none` (an explicit silence), and it muted the server on their behalf
            // while doing it.
            //
            // The chosen preset is played ONCE, by the renderer: `useMailNewMailAlert`
            // reads `attention_alert_sound` at event time and gates it on the window
            // being unfocused and the mute switch being on. That is the half that
            // knows the person's choice — this struct is over a different table
            // (`mail.db`'s `MailSettings`) and, per the note at the `EVENT_NEW_MAIL`
            // emit, threading the app's config in here was explicitly refused.
            //
            // `""` is the id that means "the app makes no sound of its own for this
            // alert", and `""` is NOT the same request as `"system"`: `alert_hints`
            // sends `suppress-sound: true` for everything but `"system"`, so `""`
            // keeps the desktop quiet and leaves the one audible cue to the renderer
            // (which is what makes `none` silence, and a preset sound once).
            sound: String::new(),
        };
        deliver(&alert);
    }
}

/// Converts a provider `RawMailMessage` into a locally persistable `MailMessage`
/// by running the deterministic Smart Inbox classifier, RFC 8601
/// `Authentication-Results` parser, and `ammonia` HTML sanitizer.
pub(crate) fn ingest_raw_message(account_id: &str, raw: RawMailMessage) -> MailMessage {
    let mut headers: Vec<(String, String)> = Vec::new();
    if let Some(v) = &raw.list_unsubscribe {
        headers.push(("List-Unsubscribe".to_string(), v.clone()));
    }
    if let Some(v) = &raw.list_id {
        headers.push(("List-Id".to_string(), v.clone()));
    }
    if let Some(v) = &raw.precedence {
        headers.push(("Precedence".to_string(), v.clone()));
    }
    if let Some(v) = &raw.auto_submitted {
        headers.push(("Auto-Submitted".to_string(), v.clone()));
    }

    let from_email = raw.from.first().map(|a| a.email.as_str()).unwrap_or("");
    let smart_category = classify_smart_category(from_email, &headers, raw.has_calendar_part);
    let auth_results = raw
        .auth_results_header
        .as_deref()
        .map(|h| parse_auth_results(Some(h)));

    let (html_body_sanitized, has_remote_images) = match raw.html_body_raw.as_deref() {
        Some(raw_html) => {
            let sanitized = sanitize_email_html(raw_html);
            (Some(sanitized.html), sanitized.has_remote_images)
        }
        None => (None, false),
    };

    MailMessage {
        id: raw.id,
        account_id: account_id.to_string(),
        thread_id: raw.thread_id,
        mailbox_ids: raw.mailbox_ids,
        from: raw.from,
        to: raw.to,
        cc: raw.cc,
        bcc: raw.bcc,
        reply_to: raw.reply_to,
        subject: raw.subject,
        received_at: raw.received_at,
        sent_at: raw.sent_at,
        preview: raw.preview,
        text_body: raw.text_body,
        html_body_sanitized,
        has_remote_images,
        is_seen: raw.is_seen,
        is_flagged: raw.is_flagged,
        is_draft: raw.is_draft,
        is_junk: raw.is_junk,
        smart_category,
        auth_results,
        list_unsubscribe: raw.list_unsubscribe,
        // The three threading headers used to be dropped HERE: the provider parsed
        // them, this struct had no fields for them, and so every reply the composer
        // seeded fell back to `id` — the JMAP email id — for `In-Reply-To`.
        message_id: raw.message_id,
        in_reply_to: raw.in_reply_to,
        references: raw.references,
        attachments: raw.attachments,
    }
}

/// Spawns the outbox submission worker and a per-account SSE + safety-poll sync
/// worker for every currently registered mail account.
///
/// All spawned tasks stop cleanly when [`MailService::shutdown`] cancels the
/// service's `CancellationToken`.
pub fn start_background_workers(service: Arc<MailService>, handle: tokio::runtime::Handle) {
    let cancel = service.sync_cancel();
    let outbox_service = service.clone();
    let outbox_cancel = cancel.clone();
    let outbox_handle = handle.spawn(async move {
        run_outbox_loop(outbox_service, outbox_cancel).await;
    });
    service.track_task(&handle, outbox_handle);

    if let Ok(accounts) = service.list_accounts() {
        for account in accounts {
            spawn_account_sync_worker(service.clone(), account.id, &handle);
        }
    }
}

/// Spawns a background SSE + 5-minute safety-poll sync worker for a single
/// account (called on boot and when a new account is connected at runtime).
pub fn spawn_account_sync_worker(
    service: Arc<MailService>,
    account_id: String,
    handle: &tokio::runtime::Handle,
) {
    let cancel = service.account_sync_token(&account_id);
    let worker_service = service.clone();
    let jh = handle.spawn(async move {
        run_account_sync_loop(worker_service, account_id, cancel).await;
    });
    service.track_task(handle, jh);
}

async fn run_outbox_loop(service: Arc<MailService>, cancel: CancellationToken) {
    let _ = service.recover_stuck_sending_outbox();
    let notify = service.outbox_notify();
    let mut tick = tokio::time::interval(OUTBOX_POLL_INTERVAL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => break,
            _ = notify.notified() => {
                let _ = service.flush_due_outbox_once(current_time_ms()).await;
            }
            _ = tick.tick() => {
                let _ = service.flush_due_outbox_once(current_time_ms()).await;
            }
        }
    }
}

async fn run_account_sync_loop(
    service: Arc<MailService>,
    account_id: String,
    cancel: CancellationToken,
) {
    if cancel.is_cancelled() {
        return;
    }
    tokio::select! {
        biased;
        _ = cancel.cancelled() => return,
        _ = service.sync_account_now(&account_id) => {}
    }

    let mut safety_interval = tokio::time::interval(SAFETY_SYNC_INTERVAL);
    safety_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // Consume the immediate first tick so the safety poll runs 5 minutes after startup sync.
    safety_interval.tick().await;

    let mut sse_stream = tokio::select! {
        biased;
        _ = cancel.cancelled() => return,
        res = service.subscribe_account_changes(&account_id, cancel.child_token()) => {
            res.ok().flatten()
        }
    };

    loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => break,
            maybe_signal = next_signal(&mut sse_stream), if sse_stream.is_some() => {
                match maybe_signal {
                    Some(_signal) => {
                        tokio::select! {
                            biased;
                            _ = cancel.cancelled() => break,
                            _ = service.sync_account_now(&account_id) => {}
                        }
                    }
                    None => {
                        sse_stream = None;
                    }
                }
            }
            _ = safety_interval.tick() => {
                if !matches!(service.db().get_account(&account_id), Ok(Some(_))) {
                    break;
                }
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => break,
                    _ = service.sync_account_now(&account_id) => {}
                }
                if sse_stream.is_none() && !cancel.is_cancelled() {
                    sse_stream = tokio::select! {
                        biased;
                        _ = cancel.cancelled() => break,
                        res = service.subscribe_account_changes(&account_id, cancel.child_token()) => {
                            res.ok().flatten()
                        }
                    };
                }
            }
        }
    }
}

async fn next_signal(
    stream: &mut Option<BoxStream<'static, ChangeSignal>>,
) -> Option<ChangeSignal> {
    match stream.as_mut() {
        Some(s) => s.next().await,
        None => None,
    }
}

pub(crate) fn current_time_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::types::EmailAddress;

    fn raw(id: &str) -> RawMailMessage {
        RawMailMessage {
            id: id.into(),
            thread_id: "t1".into(),
            mailbox_ids: vec!["mb_inbox".into()],
            from: vec![EmailAddress {
                name: None,
                email: "a@example.com".into(),
            }],
            to: vec![],
            cc: vec![],
            bcc: vec![],
            reply_to: vec![],
            subject: "S".into(),
            received_at: 1,
            sent_at: None,
            preview: "p".into(),
            text_body: Some("b".into()),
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
            message_id: Some("<m1@fastmail.com>".into()),
            in_reply_to: vec!["<m0@example.com>".into()],
            references: vec!["<root@example.com>".into(), "<m0@example.com>".into()],
            has_calendar_part: false,
            attachments: vec![],
        }
    }

    /// The ingest step used to DROP all three threading headers on the floor: the
    /// provider parsed them, `MailMessage` had nowhere to put them, and every reply
    /// was therefore seeded with the JMAP email id instead of the RFC 5322
    /// Message-ID. `ingest_raw_message` is the only place they can survive.
    #[test]
    fn ingest_raw_message_carries_the_threading_headers() {
        let msg = ingest_raw_message("acc1", raw("e1"));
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
}
