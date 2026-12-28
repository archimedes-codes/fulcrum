//! Smart Views, Reminders, and Learned Classification Rules domain DTOs and
//! `MailService` orchestration.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::mail::classify::{classify_with_rules, parse_auth_results, ClassificationSignals};
use crate::mail::error::MailError;
use crate::mail::sanitize::sanitize_email_html;
use crate::mail::service::{MailService, EVENT_SYNC_UPDATED};
use crate::mail::types::{MailMessage, MailThreadSummary, RawMailMessage, SmartCategory};

/// Saved dynamic Smart View query displayed in the Mail sidebar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartView {
    pub id: String,
    pub account_id: Option<String>,
    pub name: String,
    pub icon: String,
    pub query: String,
    pub sort_order: i64,
    pub is_builtin: bool,
    pub is_hidden: bool,
    pub created_at_ms: i64,
}

/// Smart View paired with its live sidebar badge count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartViewWithCount {
    #[serde(flatten)]
    pub view: SmartView,
    pub badge_count: u32,
}

/// Input payload for creating or updating a Smart View.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartViewInput {
    pub id: Option<String>,
    pub account_id: Option<String>,
    pub name: String,
    pub icon: String,
    pub query: String,
    pub sort_order: Option<i64>,
    pub is_hidden: Option<bool>,
}

/// Deterministic local classification rule stored in `mail_classification_rules`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassificationRule {
    pub id: String,
    pub account_id: Option<String>,
    pub match_type: String,
    pub match_value: String,
    pub target_category: SmartCategory,
    pub source: String,
    pub reason: Option<String>,
    pub enabled: bool,
    pub created_at_ms: i64,
    pub last_matched_at_ms: Option<i64>,
}

/// Input payload for creating or updating a classification rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassificationRuleInput {
    pub id: Option<String>,
    pub account_id: Option<String>,
    pub match_type: String,
    pub match_value: String,
    pub target_category: SmartCategory,
    pub source: Option<String>,
    pub reason: Option<String>,
    pub enabled: Option<bool>,
}

/// Active reminder metadata attached to a Smart View thread row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadReminderInfo {
    pub kind: String,
    pub summary: Option<String>,
    pub due_at_ms: Option<i64>,
    pub last_message_id: String,
    pub updated_at_ms: i64,
    pub waiting_days: Option<u32>,
}

/// Thread summary paired with its optional active reminder metadata (returned by
/// `mail_list_smart_view_threads` so `MailThreadSummary` keeps its exact wire shape).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartViewThreadItem {
    pub thread: MailThreadSummary,
    pub reminder: Option<ThreadReminderInfo>,
}

/// Live preview result for an unsaved Smart View query in the modal editor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartViewQueryPreview {
    pub total_count: u32,
    pub sample_threads: Vec<MailThreadSummary>,
}

/// Recent Inbox sender not yet matched by any enabled Layer 1 classification rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UncoveredSenderCandidate {
    pub sender_email: String,
    pub sender_name: Option<String>,
    pub sender_domain: String,
    pub message_count: u32,
    pub sample_subject: String,
    pub sample_snippet: String,
    pub current_category: SmartCategory,
}

/// Rule-aware ingest helper used by `sync.rs` so `sync.rs` stays under its
/// file-size baseline while persisting `ClassificationSignals` into `headers_json`.
pub(crate) fn ingest_raw_messages_with_rules(
    db: &crate::mail::db::MailDb,
    account_id: &str,
    raw_messages: Vec<RawMailMessage>,
) -> Vec<(MailMessage, ClassificationSignals)> {
    let rules = db
        .list_classification_rules(Some(account_id))
        .unwrap_or_default();
    raw_messages
        .into_iter()
        .map(|raw| ingest_single_with_rules(account_id, raw, &rules))
        .collect()
}

pub(crate) fn ingest_single_with_rules(
    account_id: &str,
    raw: RawMailMessage,
    rules: &[ClassificationRule],
) -> (MailMessage, ClassificationSignals) {
    let signals = ClassificationSignals::from_raw(&raw);
    let headers = signals.to_headers(raw.list_unsubscribe.as_deref());
    let from_email = raw.from.first().map(|a| a.email.as_str()).unwrap_or("");
    let (smart_category, _matched_rule) = classify_with_rules(
        from_email,
        &raw.subject,
        &headers,
        raw.has_calendar_part,
        rules,
    );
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

    let msg = MailMessage {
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
        message_id: raw.message_id,
        in_reply_to: raw.in_reply_to,
        references: raw.references,
        attachments: raw.attachments,
    };
    (msg, signals)
}

impl MailService {
    pub fn list_smart_views(
        &self,
        account_id: &str,
        include_hidden: bool,
    ) -> Result<Vec<SmartViewWithCount>, MailError> {
        self.db()
            .list_smart_views_with_counts(account_id, current_time_ms(), include_hidden)
    }

    pub fn save_smart_view(&self, input: &SmartViewInput) -> Result<SmartView, MailError> {
        let view = self.db().save_smart_view(input)?;
        if let Some(account_id) = input.account_id.as_deref() {
            self.emit_smart_views_updated(account_id);
        } else if let Ok(accounts) = self.db().list_accounts() {
            for acc in accounts {
                self.emit_smart_views_updated(&acc.id);
            }
        }
        Ok(view)
    }

    pub fn delete_smart_view(&self, view_id: &str) -> Result<bool, MailError> {
        let deleted = self.db().delete_smart_view(view_id)?;
        if deleted {
            if let Ok(accounts) = self.db().list_accounts() {
                for acc in accounts {
                    self.emit_smart_views_updated(&acc.id);
                }
            }
        }
        Ok(deleted)
    }

    pub fn list_smart_view_threads(
        &self,
        account_id: &str,
        view_id: &str,
        limit: u32,
        offset: u32,
    ) -> Result<Vec<SmartViewThreadItem>, MailError> {
        self.db()
            .list_smart_view_threads(account_id, view_id, limit, offset, current_time_ms())
    }

    pub fn list_classification_rules(
        &self,
        account_id: Option<&str>,
    ) -> Result<Vec<ClassificationRule>, MailError> {
        self.db().list_classification_rules(account_id)
    }

    pub fn save_classification_rule(
        &self,
        input: &ClassificationRuleInput,
    ) -> Result<ClassificationRule, MailError> {
        let rule = self.db().save_classification_rule(input)?;
        if let Some(account_id) = rule.account_id.as_deref() {
            let _ = self.db().reapply_classification_rules(account_id)?;
            self.emit_smart_views_updated(account_id);
        } else if let Ok(accounts) = self.db().list_accounts() {
            for acc in accounts {
                let _ = self.db().reapply_classification_rules(&acc.id)?;
                self.emit_smart_views_updated(&acc.id);
            }
        }
        Ok(rule)
    }

    pub fn delete_classification_rule(&self, rule_id: &str) -> Result<bool, MailError> {
        let deleted = self.db().delete_classification_rule(rule_id)?;
        if deleted {
            if let Ok(accounts) = self.db().list_accounts() {
                for acc in accounts {
                    let _ = self.db().reapply_classification_rules(&acc.id)?;
                    self.emit_smart_views_updated(&acc.id);
                }
            }
        }
        Ok(deleted)
    }

    pub fn reclassify_thread(
        &self,
        account_id: &str,
        thread_id: &str,
        category: SmartCategory,
    ) -> Result<MailThreadSummary, MailError> {
        let summary = self
            .db()
            .reclassify_thread(account_id, thread_id, category)?;
        self.emit_smart_views_updated(account_id);
        Ok(summary)
    }

    pub fn dismiss_thread_reminder(
        &self,
        account_id: &str,
        thread_id: &str,
    ) -> Result<bool, MailError> {
        let dismissed =
            self.db()
                .dismiss_thread_reminder(account_id, thread_id, current_time_ms())?;
        if dismissed {
            self.emit_smart_views_updated(account_id);
        }
        Ok(dismissed)
    }

    pub(crate) fn emit_smart_views_updated(&self, account_id: &str) {
        self.sink().emit(
            EVENT_SYNC_UPDATED,
            json!({
                "accountId": account_id,
                "syncedAt": current_time_ms(),
            }),
        );
    }
}

fn current_time_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
