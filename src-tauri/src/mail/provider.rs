//! Provider-agnostic asynchronous mail backend trait (`MailProvider`).

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use tokio_util::sync::CancellationToken;

use crate::mail::error::MailError;
use crate::mail::types::{
    DiscoveredAccount, DraftInput, MailMutation, MailSearchSort, Mailbox, ProviderCapabilities,
    RawMailMessage, SavedDraft, SearchHit,
};

/// Result of an incremental delta sync request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncChangesOutcome {
    /// Incremental state delta applied cleanly on top of previous state tokens.
    Delta(SyncDelta),
    /// Server reported `cannotCalculateChanges` (or state expired); caller must
    /// discard old sync state and re-run `bootstrap_sync`.
    NeedsFullResync,
}

/// Incremental or bootstrap batch of mailbox/thread/email changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncDelta {
    pub mailbox_state: String,
    pub thread_state: String,
    pub email_state: String,
    pub upserted_mailboxes: Vec<Mailbox>,
    pub destroyed_mailbox_ids: Vec<String>,
    pub upserted_messages: Vec<RawMailMessage>,
    pub destroyed_email_ids: Vec<String>,
    pub thread_email_map: Vec<(String, Vec<String>)>,
}

/// Lightweight push notification delivered by `subscribe_changes` (e.g. JMAP
/// EventSource SSE) indicating which object types changed on the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeSignal {
    pub account_id: String,
    pub changed_types: Vec<String>,
}

/// Provider-agnostic mail transport boundary implemented by Fastmail JMAP first
/// and extensible to Gmail API, Microsoft Graph, or IMAP later.
#[async_trait]
pub trait MailProvider: Send + Sync {
    fn capabilities(&self) -> ProviderCapabilities;

    async fn discover(&self) -> Result<DiscoveredAccount, MailError>;

    async fn sync_mailboxes(&self) -> Result<(String, Vec<Mailbox>), MailError>;

    async fn bootstrap_sync(&self, since_ms: i64, max_threads: u32)
        -> Result<SyncDelta, MailError>;

    async fn sync_changes(
        &self,
        mailbox_state: &str,
        thread_state: &str,
        email_state: &str,
    ) -> Result<SyncChangesOutcome, MailError>;

    async fn fetch_thread(&self, thread_id: &str) -> Result<Vec<RawMailMessage>, MailError>;

    /// Fetches raw messages by id, chunked however the transport requires.
    ///
    /// This is on the trait rather than left as a transport-inherent helper
    /// because the delta sync path calls it: `thread_email_map` names a changed
    /// thread's full membership, and the older messages in it are exactly what a
    /// local-first client does not have yet.
    async fn fetch_emails(&self, ids: &[String]) -> Result<Vec<RawMailMessage>, MailError>;

    async fn search(
        &self,
        query: &str,
        mailbox_id: Option<&str>,
        sort: MailSearchSort,
        limit: u32,
    ) -> Result<Vec<SearchHit>, MailError>;

    async fn apply_mutations(
        &self,
        email_ids: &[String],
        mutation: &MailMutation,
    ) -> Result<(), MailError>;

    async fn save_draft(&self, draft: &DraftInput) -> Result<SavedDraft, MailError>;

    /// Destroy a draft on the provider. The DELETE half of "Discard": autosave
    /// means a discarded composer left a full, sendable draft behind on the
    /// server, so deleting one is a capability a provider must expose rather than
    /// something the UI can paper over by forgetting about it.
    async fn delete_draft(&self, email_id: &str) -> Result<(), MailError>;

    async fn submit_draft(
        &self,
        draft_email_id: &str,
        identity_id: &str,
    ) -> Result<String, MailError>;

    async fn upload_blob(&self, mime_type: &str, bytes: Vec<u8>) -> Result<String, MailError>;

    async fn download_blob(&self, blob_id: &str, name: &str) -> Result<Vec<u8>, MailError>;

    async fn subscribe_changes(
        &self,
        cancel: CancellationToken,
    ) -> Result<Option<BoxStream<'static, ChangeSignal>>, MailError>;
}
