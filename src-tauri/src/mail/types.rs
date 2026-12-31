//! Provider-agnostic Mail domain DTOs and settings.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Supported mail provider backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderKind {
    FastmailJmap,
}

/// Authentication mechanism for a connected mail account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AuthKind {
    #[serde(rename = "oauth")]
    OAuth,
    ApiToken,
}

/// Current sync/health state of a connected mail account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccountSyncStatus {
    Idle,
    Syncing,
    Error,
    AuthRequired,
    TempLocked,
}

/// Write-only account status DTO returned over IPC — carries zero token or
/// secret fields so credentials never cross to the WebView or Workers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailAccount {
    pub id: String,
    pub provider: ProviderKind,
    pub auth_kind: AuthKind,
    pub email: String,
    pub display_name: Option<String>,
    pub jmap_account_id: Option<String>,
    pub status: AccountSyncStatus,
    pub last_error: Option<String>,
    pub last_synced_at: Option<i64>,
    pub credential_backend: String,
}

/// Sender identity/alias belonging to a mail account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailIdentity {
    pub id: String,
    pub account_id: String,
    pub name: String,
    pub email: String,
    pub reply_to: Vec<EmailAddress>,
    pub text_signature: String,
    pub html_signature: String,
    pub may_delete: bool,
}

/// Provider-agnostic mailbox/folder descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mailbox {
    pub id: String,
    pub account_id: String,
    pub name: String,
    pub parent_id: Option<String>,
    pub role: Option<String>,
    pub sort_order: i64,
    pub total_emails: u64,
    pub unread_emails: u64,
    pub total_threads: u64,
    pub unread_threads: u64,
}

/// Deterministic header-based Smart Inbox bucket assigned on ingest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SmartCategory {
    People,
    Notifications,
    Newsletters,
    Invitations,
}

/// Parsed `Authentication-Results` verdicts for phishing inspection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthHeaderResult {
    pub spf: Option<String>,
    pub dkim: Option<String>,
    pub dmarc: Option<String>,
    pub raw: Option<String>,
}

/// RFC 5322 mailbox name + address pair.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailAddress {
    pub name: Option<String>,
    pub email: String,
}

/// Attachment metadata for an email part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailAttachment {
    pub blob_id: String,
    pub part_id: Option<String>,
    pub name: Option<String>,
    pub mime_type: String,
    pub size: u64,
    pub cid: Option<String>,
    pub is_inline: bool,
}

/// Sanitized, locally persisted email message ready for UI rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailMessage {
    pub id: String,
    pub account_id: String,
    pub thread_id: String,
    pub mailbox_ids: Vec<String>,
    pub from: Vec<EmailAddress>,
    pub to: Vec<EmailAddress>,
    pub cc: Vec<EmailAddress>,
    pub bcc: Vec<EmailAddress>,
    pub reply_to: Vec<EmailAddress>,
    pub subject: String,
    pub received_at: i64,
    pub sent_at: Option<i64>,
    pub preview: String,
    pub text_body: Option<String>,
    pub html_body_sanitized: Option<String>,
    pub has_remote_images: bool,
    pub is_seen: bool,
    pub is_flagged: bool,
    pub is_draft: bool,
    /// Whether the provider's `$junk` keyword is set on this message
    /// (RFC 8621 §4.1.1). Read from `keywords["$junk"]` only — `$notjunk` is a
    /// WRITE-side training signal and is never local state. A row synced before
    /// `mail_messages.is_junk` existed reads `false`, which is correct for every
    /// message that was not junk.
    pub is_junk: bool,
    pub smart_category: SmartCategory,
    pub auth_results: Option<AuthHeaderResult>,
    pub list_unsubscribe: Option<String>,
    /// The RFC 5322 `Message-ID` of this message, e.g. `<abc@fastmail.com>`.
    ///
    /// This is what a reply's `In-Reply-To` must name (RFC 5322 §3.6.4, RFC 5256
    /// §3) — NOT [`MailMessage::id`], which is the provider's local handle for the
    /// record (a JMAP `Email` id like `M1234`). Seeding a reply with the id is what
    /// made every reply this app sends appear as a new conversation in the
    /// recipient's client. `None` for a row ingested before this column existed.
    pub message_id: Option<String>,
    /// The `In-Reply-To` headers this message itself carries.
    pub in_reply_to: Vec<String>,
    /// The `References` chain this message itself carries; a reply appends
    /// [`MailMessage::message_id`] to it.
    pub references: Vec<String>,
    pub attachments: Vec<MailAttachment>,
}

/// Thread list row summary for the Mail thread list pane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailThreadSummary {
    pub id: String,
    pub account_id: String,
    pub subject: String,
    pub snippet: String,
    pub participants: Vec<EmailAddress>,
    pub last_received_at: i64,
    pub message_count: u32,
    pub unread_count: u32,
    pub is_flagged: bool,
    pub has_attachments: bool,
    pub smart_category: SmartCategory,
    pub mailbox_ids: Vec<String>,
}

/// Full thread detail returned when opening a conversation in the reading pane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailThreadDetail {
    pub summary: MailThreadSummary,
    pub messages: Vec<MailMessage>,
}

/// Attachment metadata carried on a composer draft (uploaded via `mail_upload_attachment`
/// or loaded back from an existing server draft).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftAttachment {
    pub blob_id: String,
    pub name: String,
    pub mime_type: String,
    pub size: u64,
}

/// Input payload for creating or updating a server draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftInput {
    pub draft_id: Option<String>,
    pub account_id: String,
    pub identity_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub thread_id: Option<String>,
    pub to: Vec<EmailAddress>,
    pub cc: Vec<EmailAddress>,
    pub bcc: Vec<EmailAddress>,
    pub subject: String,
    pub text_body: String,
    pub html_body: Option<String>,
    pub attachment_blob_ids: Vec<String>,
    #[serde(default)]
    pub attachments: Vec<DraftAttachment>,
}

/// State of a crash-safe SQLite Outbox entry (Undo Send / submission queue).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OutboxStatus {
    Queued,
    Sending,
    Sent,
    Cancelled,
    Failed,
}

/// Persistent outbox item powering crash-safe Undo Send.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutboxEntry {
    pub id: String,
    pub account_id: String,
    pub draft_email_id: String,
    pub identity_id: String,
    pub subject: String,
    pub to_summary: String,
    pub send_at_ms: i64,
    pub status: OutboxStatus,
    pub attempts: i64,
    pub last_error: Option<String>,
    pub created_at_ms: i64,
}

/// Reversible mutation applied to one or more emails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum MailMutation {
    MarkSeen {
        seen: bool,
    },
    SetFlagged {
        flagged: bool,
    },
    Archive,
    MoveToMailbox {
        #[serde(rename = "mailboxId")]
        mailbox_id: String,
    },
    Trash,
    /// Restore to Inbox while preserving Sent and custom mailbox memberships
    /// (flat JMAP patch adding Inbox and removing Archive/Trash).
    RestoreToInbox,
    /// Report spam (`junk: true`) or report not-spam (`junk: false`).
    ///
    /// ONE variant with a bool rather than `Junk`/`NotJunk`, because the wire patch is a
    /// MIRROR of itself: junking sets `$junk` and clears `$notjunk`; un-junking clears
    /// `$junk` and sets `$notjunk`. That symmetry is the IANA registry's mutual-exclusivity
    /// rule ("If more than one of them is set … the mail client MUST treat this as if
    /// neither of them is set"), and one arm keeps it in one place.
    Junk {
        junk: bool,
    },
}

/// Quick action icons shown on thread preview rows in Mail Mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MailPreviewAction {
    Archive,
    Trash,
    Star,
    MarkRead,
    Junk,
}

/// Configurable action button shown on new-mail and snooze desktop notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MailNotificationAction {
    Archive,
    MarkRead,
    Trash,
    Star,
    Junk,
}

impl MailNotificationAction {
    pub const CANONICAL_ORDER: [Self; 5] = [
        Self::Archive,
        Self::MarkRead,
        Self::Trash,
        Self::Star,
        Self::Junk,
    ];

    pub fn wire_id(self) -> &'static str {
        match self {
            Self::Archive => "mail:archive",
            Self::MarkRead => "mail:markRead",
            Self::Trash => "mail:trash",
            Self::Star => "mail:star",
            Self::Junk => "mail:junk",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Archive => "Archive",
            Self::MarkRead => "Mark as read",
            Self::Trash => "Delete",
            Self::Star => "Star",
            Self::Junk => "Junk",
        }
    }

    pub fn from_wire_id(id: &str) -> Option<Self> {
        match id {
            "mail:archive" => Some(Self::Archive),
            "mail:markRead" => Some(Self::MarkRead),
            "mail:trash" => Some(Self::Trash),
            "mail:star" => Some(Self::Star),
            "mail:junk" => Some(Self::Junk),
            _ => None,
        }
    }
}

/// Configurable action triggered by a horizontal swipe gesture on a thread row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MailSwipeAction {
    None,
    Archive,
    Snooze,
    Trash,
    MarkRead,
    Star,
    Junk,
}

/// Display order for messages inside an opened thread.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MailThreadMessageOrder {
    #[default]
    OldestFirst,
    NewestFirst,
}

/// Sort order for mail search results.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MailSearchSort {
    #[default]
    Newest,
    Oldest,
    Relevance,
}

impl MailSearchSort {
    /// Applies date ordering in-place after merging local and remote hits.
    /// `Relevance` preserves the local BM25 ranking ahead of remote hits.
    pub fn sort_summaries(self, threads: &mut [MailThreadSummary]) {
        match self {
            Self::Newest => threads.sort_by(|a, b| {
                b.last_received_at
                    .cmp(&a.last_received_at)
                    .then_with(|| a.id.cmp(&b.id))
            }),
            Self::Oldest => threads.sort_by(|a, b| {
                a.last_received_at
                    .cmp(&b.last_received_at)
                    .then_with(|| a.id.cmp(&b.id))
            }),
            Self::Relevance => {}
        }
    }
}

/// User-defined named email signature stored in `mail_settings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailSignature {
    pub id: String,
    pub name: String,
    pub body: String,
}

/// Timing policy for automatically marking an opened thread as read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MailMarkReadMode {
    Immediately,
    After2s,
    Manually,
}

/// Persisted snooze entry paired with its thread summary for the Snoozed view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailSnoozeEntry {
    pub account_id: String,
    pub thread_id: String,
    pub until_ms: i64,
    pub since_ms: i64,
    pub no_reply: bool,
    pub created_at: i64,
    pub thread: MailThreadSummary,
}

const DEFAULT_UNDO_SEND_SECS: u32 = 8;
const DEFAULT_SYNC_DAYS: u32 = 90;
const DEFAULT_MAX_BOOTSTRAP_THREADS: u32 = 500;
const DEFAULT_BLOB_CACHE_MB: u32 = 256;
pub const DEFAULT_WAITING_REMINDER_DAYS: u32 = 3;

fn default_waiting_reminder_days() -> u32 {
    DEFAULT_WAITING_REMINDER_DAYS
}

fn default_undo_send_secs() -> u32 {
    DEFAULT_UNDO_SEND_SECS
}

fn default_sync_days() -> u32 {
    DEFAULT_SYNC_DAYS
}

fn default_max_bootstrap_threads() -> u32 {
    DEFAULT_MAX_BOOTSTRAP_THREADS
}

fn default_blob_cache_mb() -> u32 {
    DEFAULT_BLOB_CACHE_MB
}

fn default_notify_new_mail() -> bool {
    true
}

fn default_mark_read_on_view() -> bool {
    true
}

fn default_preview_actions() -> Vec<MailPreviewAction> {
    vec![
        MailPreviewAction::Archive,
        MailPreviewAction::Star,
        MailPreviewAction::MarkRead,
        MailPreviewAction::Junk,
    ]
}

fn default_notification_actions() -> Vec<MailNotificationAction> {
    vec![
        MailNotificationAction::Archive,
        MailNotificationAction::MarkRead,
    ]
}

fn default_swipe_right() -> MailSwipeAction {
    MailSwipeAction::Archive
}

fn default_swipe_left() -> MailSwipeAction {
    MailSwipeAction::Snooze
}

fn default_swipe_left_full() -> MailSwipeAction {
    MailSwipeAction::Trash
}

pub const DEFAULT_ANSWER_TOKEN_LIMIT: u32 = 10_000;

fn default_mark_read_mode() -> MailMarkReadMode {
    MailMarkReadMode::Immediately
}

fn default_answer_token_limit() -> u32 {
    DEFAULT_ANSWER_TOKEN_LIMIT
}

/// User-configurable mail behavior and local cache bounds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailSettings {
    #[serde(default = "default_undo_send_secs")]
    pub undo_send_secs: u32,
    #[serde(default)]
    pub translation_model: Option<String>,
    #[serde(default = "default_sync_days")]
    pub sync_days: u32,
    #[serde(default = "default_max_bootstrap_threads")]
    pub max_bootstrap_threads: u32,
    #[serde(default = "default_blob_cache_mb")]
    pub blob_cache_mb: u32,
    /// Opt-in automatic heuristic Space suggestions during sync/thread open.
    /// Defaults to `false` so emails are only auto-linked via explicit Space
    /// rules unless the user asks to check Spaces or enables heuristics.
    #[serde(default)]
    pub auto_suggest_spaces: bool,
    /// Send desktop notifications when delta sync brings in new unread inbox mail.
    #[serde(default = "default_notify_new_mail")]
    pub notify_new_mail: bool,
    /// Action buttons shown on single-email desktop notifications.
    #[serde(default = "default_notification_actions")]
    pub notification_actions: Vec<MailNotificationAction>,
    /// Automatically mark an unread conversation as read when opened.
    #[serde(default = "default_mark_read_on_view")]
    pub mark_read_on_view: bool,
    /// Lowercased sender domains whose remote images are allowed automatically.
    #[serde(default)]
    pub remote_image_allowed_domains: Vec<String>,
    /// Whether remote images load by default for senders not on the allowlist.
    /// Defaults to `false` so remote content stays opt-in per message.
    #[serde(default)]
    pub remote_images_enabled_by_default: bool,
    /// Quick-action icons shown on the right side of thread preview rows.
    #[serde(default = "default_preview_actions")]
    pub preview_actions: Vec<MailPreviewAction>,
    /// Action triggered by swiping right on a thread row.
    #[serde(default = "default_swipe_right")]
    pub swipe_right: MailSwipeAction,
    /// Action triggered by a short left swipe on a thread row.
    #[serde(default = "default_swipe_left")]
    pub swipe_left: MailSwipeAction,
    /// Action triggered by a full left swipe on a thread row.
    #[serde(default = "default_swipe_left_full")]
    pub swipe_left_full: MailSwipeAction,
    /// Whether mouse-drag swipe gestures are enabled on desktop pointers.
    #[serde(default)]
    pub swipe_mouse_enabled: bool,
    /// 3-way timing policy for marking an opened conversation as read.
    #[serde(default = "default_mark_read_mode")]
    pub mark_read_mode: MailMarkReadMode,
    /// Opt-in "Write like me" voice sampling from the user's recent sent mail.
    #[serde(default)]
    pub write_like_me: bool,
    /// Maximum output tokens requested for compose-assist completions.
    #[serde(default = "default_answer_token_limit")]
    pub answer_token_limit: u32,
    /// Optional model override for Mail AI compose assist.
    #[serde(default)]
    pub mail_ai_model: Option<String>,
    /// Last target language selected for inline compose translation.
    #[serde(default)]
    pub last_translate_language: Option<String>,
    /// Remote provider hostnames the user has explicitly acknowledged for
    /// sending "Write like me" voice excerpts.
    #[serde(default)]
    pub voice_acknowledged_hosts: Vec<String>,
    /// Opt-in Learn-Once AI Classifier for unknown incoming senders (default off).
    #[serde(default)]
    pub learn_once_ai_classifier: bool,
    /// Default sender identity ID for each mail account. Missing entries keep the
    /// legacy first-identity behavior; an ID must also belong to that account.
    #[serde(default)]
    pub default_identity_ids: HashMap<String, String>,
    /// Default wait window in days for outgoing `is:waiting` reminders (clamped 1..=30).
    #[serde(default = "default_waiting_reminder_days")]
    pub waiting_reminder_days: u32,
    /// User-defined named email signatures available in the composer.
    #[serde(default)]
    pub signatures: Vec<MailSignature>,
    /// Default signature ID mapped per sender identity ID (`identity_id -> signature_id`).
    /// An empty string explicitly disables signatures for that identity (overriding any
    /// synced provider signature); an absent key falls back to the synced provider signature.
    #[serde(default)]
    pub identity_signature_ids: HashMap<String, String>,
    /// Display order for messages inside an opened thread (`oldestFirst` or `newestFirst`).
    #[serde(default)]
    pub thread_message_order: MailThreadMessageOrder,
}

impl Default for MailSettings {
    fn default() -> Self {
        Self {
            undo_send_secs: DEFAULT_UNDO_SEND_SECS,
            translation_model: None,
            sync_days: DEFAULT_SYNC_DAYS,
            max_bootstrap_threads: DEFAULT_MAX_BOOTSTRAP_THREADS,
            blob_cache_mb: DEFAULT_BLOB_CACHE_MB,
            auto_suggest_spaces: false,
            notify_new_mail: true,
            notification_actions: default_notification_actions(),
            mark_read_on_view: true,
            remote_image_allowed_domains: Vec::new(),
            remote_images_enabled_by_default: false,
            preview_actions: default_preview_actions(),
            swipe_right: default_swipe_right(),
            swipe_left: default_swipe_left(),
            swipe_left_full: default_swipe_left_full(),
            swipe_mouse_enabled: false,
            mark_read_mode: default_mark_read_mode(),
            write_like_me: false,
            answer_token_limit: DEFAULT_ANSWER_TOKEN_LIMIT,
            mail_ai_model: None,
            last_translate_language: None,
            voice_acknowledged_hosts: Vec::new(),
            learn_once_ai_classifier: false,
            default_identity_ids: HashMap::new(),
            waiting_reminder_days: DEFAULT_WAITING_REMINDER_DAYS,
            signatures: Vec::new(),
            identity_signature_ids: HashMap::new(),
            thread_message_order: MailThreadMessageOrder::default(),
        }
    }
}

/// Feature capability flags advertised by a [`crate::mail::provider::MailProvider`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCapabilities {
    pub server_threads: bool,
    pub delta_sync: bool,
    pub push_events: bool,
    pub search_snippets: bool,
    pub identities: bool,
    pub can_submit: bool,
    pub batch_mutations: bool,
}

/// Account metadata discovered during initial provider handshake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredAccount {
    pub jmap_account_id: String,
    pub email: String,
    pub display_name: Option<String>,
    pub identities: Vec<MailIdentity>,
    pub capabilities: ProviderCapabilities,
}

/// Unsanitized message payload returned by a `MailProvider` prior to local
/// HTML sanitization, Smart Inbox classification, and `mail.db` persistence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawMailMessage {
    pub id: String,
    pub thread_id: String,
    pub mailbox_ids: Vec<String>,
    pub from: Vec<EmailAddress>,
    pub to: Vec<EmailAddress>,
    pub cc: Vec<EmailAddress>,
    pub bcc: Vec<EmailAddress>,
    pub reply_to: Vec<EmailAddress>,
    pub subject: String,
    pub received_at: i64,
    pub sent_at: Option<i64>,
    pub preview: String,
    pub text_body: Option<String>,
    pub html_body_raw: Option<String>,
    pub is_seen: bool,
    pub is_flagged: bool,
    pub is_draft: bool,
    pub is_junk: bool,
    pub auth_results_header: Option<String>,
    pub list_unsubscribe: Option<String>,
    pub list_id: Option<String>,
    pub precedence: Option<String>,
    pub auto_submitted: Option<String>,
    pub message_id: Option<String>,
    pub in_reply_to: Vec<String>,
    pub references: Vec<String>,
    pub has_calendar_part: bool,
    pub attachments: Vec<MailAttachment>,
}

/// Single remote search hit returned by a provider's search endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub email_id: String,
    pub thread_id: String,
    pub subject_snippet: Option<String>,
    pub preview_snippet: Option<String>,
}

/// Identifier pair returned after saving a draft on the provider.
///
/// `cleanup_warning` is how a PARTIAL success reaches the caller as data. JMAP
/// drafts are immutable, so replacing one is two calls: create the replacement,
/// then destroy the original. When the second call's outcome cannot be read — the
/// response was lost, the connection died — the replacement EXISTS and the caller
/// must adopt it, but it must also learn that the superseded draft may still be
/// sitting in Drafts as a sendable duplicate. Returning a bare error made that
/// combination unrepresentable (`SavedDraft` is the `Ok` type), so the id survived
/// only as prose inside an error string and every caller kept using the id of a
/// draft that had just been destroyed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedDraft {
    pub draft_email_id: String,
    pub thread_id: String,
    /// Set when the draft WAS saved and only the post-save cleanup is unresolved.
    /// `None` means the save is complete as far as this app can tell.
    #[serde(default)]
    pub cleanup_warning: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mail_settings_default_matches_plan_bounds() {
        let defaults = MailSettings::default();
        assert_eq!(defaults.undo_send_secs, 8);
        assert_eq!(defaults.translation_model, None);
        assert_eq!(defaults.sync_days, 90);
        assert_eq!(defaults.max_bootstrap_threads, 500);
        assert_eq!(defaults.blob_cache_mb, 256);
        assert!(
            !defaults.remote_images_enabled_by_default,
            "remote images must be opt-in by default"
        );

        let value = serde_json::to_value(&defaults).expect("serialize MailSettings");
        assert_eq!(value["undoSendSecs"], 8);
        assert!(value["translationModel"].is_null());
        assert_eq!(value["syncDays"], 90);
        assert_eq!(value["maxBootstrapThreads"], 500);
        assert_eq!(value["blobCacheMb"], 256);
        assert_eq!(
            value["remoteImagesEnabledByDefault"], false,
            "default serialization must use camelCase remoteImagesEnabledByDefault"
        );

        let from_empty: MailSettings =
            serde_json::from_str("{}").expect("empty object deserializes with defaults");
        assert_eq!(from_empty, defaults);
        assert!(
            !from_empty.remote_images_enabled_by_default,
            "a missing JSON field must deserialize to false"
        );
    }

    #[test]
    fn mail_settings_default_sender_is_empty_and_backwards_compatible() {
        let defaults = MailSettings::default();
        assert!(defaults.default_identity_ids.is_empty());

        let from_old_settings: MailSettings = serde_json::from_str(r#"{"undoSendSecs":15}"#)
            .expect("settings saved before default senders exist still deserialize");
        assert_eq!(from_old_settings.undo_send_secs, 15);
        assert!(from_old_settings.default_identity_ids.is_empty());
    }

    #[test]
    fn mail_account_dto_uses_camel_case_and_exposes_zero_secret_fields() {
        let account = MailAccount {
            id: "acc_1".into(),
            provider: ProviderKind::FastmailJmap,
            auth_kind: AuthKind::OAuth,
            email: "alice@fastmail.com".into(),
            display_name: Some("Alice".into()),
            jmap_account_id: Some("u1234".into()),
            status: AccountSyncStatus::Idle,
            last_error: None,
            last_synced_at: Some(1_700_000_000_000),
            credential_backend: "keyring".into(),
        };

        let value = serde_json::to_value(&account).expect("serialize MailAccount");
        let obj = value.as_object().expect("MailAccount must be JSON object");

        assert_eq!(value["provider"], "fastmailJmap");
        assert_eq!(value["authKind"], "oauth");
        assert_eq!(value["displayName"], "Alice");
        assert_eq!(value["jmapAccountId"], "u1234");
        assert_eq!(value["status"], "idle");
        assert_eq!(value["lastSyncedAt"], 1_700_000_000_000i64);
        assert_eq!(value["credentialBackend"], "keyring");

        for forbidden in [
            "token",
            "accessToken",
            "refreshToken",
            "apiToken",
            "secret",
            "password",
            "credential",
        ] {
            assert!(
                !obj.contains_key(forbidden),
                "MailAccount must never expose secret key `{forbidden}`"
            );
        }
    }

    #[test]
    fn mail_mutation_serializes_with_camel_case_tag_and_fields() {
        let mv = MailMutation::MoveToMailbox {
            mailbox_id: "mb_archive".into(),
        };
        let value = serde_json::to_value(&mv).expect("serialize MailMutation");
        assert_eq!(value["kind"], "moveToMailbox");
        assert_eq!(value["mailboxId"], "mb_archive");

        let roundtrip: MailMutation =
            serde_json::from_value(value).expect("deserialize MailMutation");
        assert_eq!(roundtrip, mv);
    }

    #[test]
    fn junk_mutation_serializes_as_camel_case_tag_with_bool_field() {
        for junk in [true, false] {
            let mv = MailMutation::Junk { junk };
            let value = serde_json::to_value(&mv).expect("serialize MailMutation::Junk");
            assert_eq!(value["kind"], "junk", "the tag must be the variant name");
            assert_eq!(value["junk"], junk, "the bool rides under its own name");

            let roundtrip: MailMutation =
                serde_json::from_value(value).expect("deserialize MailMutation::Junk");
            assert_eq!(roundtrip, mv);
        }
    }
}
