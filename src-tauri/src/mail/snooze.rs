//! Thread snooze orchestration and background wakeup scheduler.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::attention::AlertText;
use crate::mail::error::MailError;
use crate::mail::service::{MailService, EVENT_SYNC_UPDATED};
use crate::mail::sync::current_time_ms;
use crate::mail::types::{MailMessage, MailMutation, MailSnoozeEntry};

/// Minimum backoff delay when a snooze wake pass encounters errors or still has
/// due rows remaining (prevents busy-looping while offline).
const SNOOZE_RETRY_BACKOFF: Duration = Duration::from_secs(20);

/// Summary of a single [`MailService::wake_due_snoozes_once`] pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WakePassOutcome {
    pub woken: usize,
    pub cancelled: usize,
    pub orphaned: usize,
    pub had_errors: bool,
}

impl MailService {
    /// Snoozes `thread_id` until `until_ms`, archiving any inbox-resident
    /// non-draft messages, persisting the snooze in `mail.db`, waking the
    /// scheduler, and emitting `mail:sync-updated`.
    pub async fn snooze_thread(
        &self,
        account_id: &str,
        thread_id: &str,
        until_ms: i64,
        no_reply: bool,
    ) -> Result<MailSnoozeEntry, MailError> {
        let detail = self
            .db()
            .get_thread(account_id, thread_id)?
            .ok_or_else(|| MailError::NotFound(format!("thread `{thread_id}` not found")))?;

        let since_ms = detail
            .messages
            .iter()
            .filter(|m| !m.is_draft)
            .map(|m| m.received_at)
            .max()
            .unwrap_or(detail.summary.last_received_at);

        let inbox_ids = self.db().inbox_mailbox_ids(account_id)?;
        let inbox_email_ids: Vec<String> = detail
            .messages
            .iter()
            .filter(|m| !m.is_draft && m.mailbox_ids.iter().any(|mb| inbox_ids.contains(mb)))
            .map(|m| m.id.clone())
            .collect();
        if !inbox_email_ids.is_empty() {
            self.mutate_messages(account_id, &inbox_email_ids, MailMutation::Archive)
                .await?;
        }

        let created_at = current_time_ms();
        self.db().upsert_snooze(
            account_id, thread_id, until_ms, since_ms, no_reply, created_at,
        )?;
        self.snooze_notify().notify_waiters();
        self.sink().emit(
            EVENT_SYNC_UPDATED,
            json!({
                "accountId": account_id,
                "syncedAt": created_at,
            }),
        );

        let refreshed_summary = self
            .db()
            .get_thread(account_id, thread_id)?
            .map(|d| d.summary)
            .unwrap_or(detail.summary);

        Ok(MailSnoozeEntry {
            account_id: account_id.to_string(),
            thread_id: thread_id.to_string(),
            until_ms,
            since_ms,
            no_reply,
            created_at,
            thread: refreshed_summary,
        })
    }

    /// Cancels a snooze row and optionally restores the thread's non-draft
    /// messages back to Inbox while preserving Sent/custom mailbox memberships.
    pub async fn unsnooze_thread(
        &self,
        account_id: &str,
        thread_id: &str,
        restore_to_inbox: bool,
    ) -> Result<(), MailError> {
        if restore_to_inbox {
            if let Some(detail) = self.db().get_thread(account_id, thread_id)? {
                let email_ids: Vec<String> = detail
                    .messages
                    .iter()
                    .filter(|m| !m.is_draft)
                    .map(|m| m.id.clone())
                    .collect();
                if !email_ids.is_empty() {
                    self.mutate_messages(account_id, &email_ids, MailMutation::RestoreToInbox)
                        .await?;
                }
            }
        }
        self.db().delete_snooze(account_id, thread_id)?;
        self.snooze_notify().notify_waiters();
        self.sink().emit(
            EVENT_SYNC_UPDATED,
            json!({
                "accountId": account_id,
                "syncedAt": current_time_ms(),
            }),
        );
        Ok(())
    }

    pub fn list_snoozes(&self, account_id: &str) -> Result<Vec<MailSnoozeEntry>, MailError> {
        self.db().list_snoozes(account_id)
    }

    /// Cancels snoozes for threads that received a newer non-draft message
    /// during a sync delta.
    pub(crate) fn cancel_answered_snoozes_for_delta(
        &self,
        account_id: &str,
        ingested: &[MailMessage],
    ) {
        let mut latest_by_thread: HashMap<&str, i64> = HashMap::new();
        for msg in ingested {
            if msg.is_draft {
                continue;
            }
            latest_by_thread
                .entry(msg.thread_id.as_str())
                .and_modify(|ts| *ts = (*ts).max(msg.received_at))
                .or_insert(msg.received_at);
        }
        if latest_by_thread.is_empty() {
            return;
        }
        let pairs: Vec<(String, i64)> = latest_by_thread
            .into_iter()
            .map(|(tid, ts)| (tid.to_string(), ts))
            .collect();
        match self.db().cancel_answered_snoozes(account_id, &pairs) {
            Ok(cancelled) if cancelled > 0 => {
                self.snooze_notify().notify_waiters();
            }
            Ok(_) => {}
            Err(err) => {
                crate::agent::debuglog::log(&format!(
                    "cancel_answered_snoozes failed for {account_id}: {err}"
                ));
            }
        }
    }

    /// Processes all due snoozes (`until_ms <= now_ms`). Transient provider
    /// failures leave the snooze row intact and set `had_errors = true` so the
    /// background loop retries with backoff rather than dropping the snooze.
    pub async fn wake_due_snoozes_once(&self, now_ms: i64) -> WakePassOutcome {
        let mut outcome = WakePassOutcome::default();
        let due = match self.db().list_due_snoozes(now_ms) {
            Ok(rows) => rows,
            Err(err) => {
                crate::agent::debuglog::log(&format!("list_due_snoozes failed: {err}"));
                outcome.had_errors = true;
                return outcome;
            }
        };
        if due.is_empty() {
            return outcome;
        }
        let settings = self.db().get_settings().unwrap_or_default();

        for row in due {
            let detail = match self.db().get_thread(&row.account_id, &row.thread_id) {
                Ok(Some(d)) => d,
                Ok(None) => {
                    let _ = self.db().delete_snooze(&row.account_id, &row.thread_id);
                    outcome.orphaned += 1;
                    continue;
                }
                Err(err) => {
                    crate::agent::debuglog::log(&format!(
                        "snooze wake get_thread failed for {}:{}: {err}",
                        row.account_id, row.thread_id
                    ));
                    outcome.had_errors = true;
                    continue;
                }
            };

            let latest_received = detail
                .messages
                .iter()
                .filter(|m| !m.is_draft)
                .map(|m| m.received_at)
                .max()
                .unwrap_or(detail.summary.last_received_at);
            let inbox_ids = self
                .db()
                .inbox_mailbox_ids(&row.account_id)
                .unwrap_or_default();
            let in_inbox = detail
                .summary
                .mailbox_ids
                .iter()
                .any(|mb| inbox_ids.contains(mb));

            if latest_received > row.since_ms && (row.no_reply || in_inbox) {
                if self
                    .db()
                    .delete_snooze(&row.account_id, &row.thread_id)
                    .is_ok()
                {
                    outcome.cancelled += 1;
                } else {
                    outcome.had_errors = true;
                }
                continue;
            }

            let non_draft_ids: Vec<String> = detail
                .messages
                .iter()
                .filter(|m| !m.is_draft)
                .map(|m| m.id.clone())
                .collect();

            if !non_draft_ids.is_empty() {
                if let Err(err) = self
                    .mutate_messages(
                        &row.account_id,
                        &non_draft_ids,
                        MailMutation::RestoreToInbox,
                    )
                    .await
                {
                    crate::agent::debuglog::log(&format!(
                        "snooze wake restore failed for {}:{}: {err}",
                        row.account_id, row.thread_id
                    ));
                    outcome.had_errors = true;
                    continue;
                }
                if let Err(err) = self
                    .mutate_messages(
                        &row.account_id,
                        &non_draft_ids,
                        MailMutation::MarkSeen { seen: false },
                    )
                    .await
                {
                    crate::agent::debuglog::log(&format!(
                        "snooze wake mark-unseen failed for {}:{}: {err}",
                        row.account_id, row.thread_id
                    ));
                    outcome.had_errors = true;
                    continue;
                }
            }

            if let Err(err) = self.db().delete_snooze(&row.account_id, &row.thread_id) {
                crate::agent::debuglog::log(&format!(
                    "snooze wake delete failed for {}:{}: {err}",
                    row.account_id, row.thread_id
                ));
                outcome.had_errors = true;
                continue;
            }

            self.sink().emit(
                EVENT_SYNC_UPDATED,
                json!({
                    "accountId": row.account_id,
                    "syncedAt": current_time_ms(),
                }),
            );

            if settings.notify_new_mail {
                if let Some(deliver) = self.notification_delivery() {
                    let subject = if detail.summary.subject.trim().is_empty() {
                        "(no subject)".to_string()
                    } else {
                        detail.summary.subject.trim().to_string()
                    };
                    deliver(&AlertText {
                        title: "Snoozed email returned".into(),
                        body: subject,
                        click_token: format!("mail:{}:{}", row.account_id, row.thread_id),
                        sound: String::new(),
                        actions: crate::attention::delivery::actions::alert_actions_for_settings(
                            &settings,
                        ),
                    });
                }
            }

            outcome.woken += 1;
        }

        outcome
    }
}

/// Computes the next sleep interval for [`run_snooze_loop`], clamping to
/// [`SNOOZE_RETRY_BACKOFF`] whenever the previous wake pass hit errors or due
/// rows remain after the pass so offline failures never busy-loop.
pub(crate) fn next_snooze_sleep(
    outcome: WakePassOutcome,
    next_due_ms: Result<Option<i64>, MailError>,
    now_ms: i64,
) -> Option<Duration> {
    if outcome.had_errors {
        return Some(SNOOZE_RETRY_BACKOFF);
    }
    match next_due_ms {
        Ok(Some(due_ms)) => {
            let remaining_ms = due_ms.saturating_sub(now_ms);
            if remaining_ms <= 0 {
                Some(SNOOZE_RETRY_BACKOFF)
            } else {
                Some(Duration::from_millis(remaining_ms as u64))
            }
        }
        Ok(None) => None,
        Err(_) => Some(SNOOZE_RETRY_BACKOFF),
    }
}

/// Background worker that wakes due snoozed threads and sleeps until the next
/// scheduled wakeup or an early `snooze_notify` signal.
pub async fn run_snooze_loop(service: Arc<MailService>, cancel: CancellationToken) {
    loop {
        if cancel.is_cancelled() {
            break;
        }
        let outcome = service.wake_due_snoozes_once(current_time_ms()).await;

        let notified = service.snooze_notify().notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        let next_due = service.db().next_snooze_due_ms();
        let sleep_dur = next_snooze_sleep(outcome, next_due, current_time_ms());

        match sleep_dur {
            Some(dur) => {
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => break,
                    _ = &mut notified => {}
                    _ = tokio::time::sleep(dur) => {}
                }
            }
            None => {
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => break,
                    _ = &mut notified => {}
                }
            }
        }
    }
}
