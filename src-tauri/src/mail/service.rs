//! Provider-agnostic `MailService` facade shared by Tauri IPC commands and
//! Agent host tools.
//!
//! Every state change updates `mail.db`, pushes to the active [`MailProvider`],
//! and emits lightweight Tauri events via [`EventSink`]. Sync and outbox
//! delivery bodies live in the sibling [`crate::mail::sync`] module.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicI64;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use futures_util::stream::BoxStream;
use serde_json::json;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::agent::EventSink;
use crate::attention::Delivery;
use crate::mail::auth::fastmail::{
    no_redirect_client, run_fastmail_oauth_flow, FASTMAIL_DISCOVERY_URL,
};
use crate::mail::auth::{
    CompositeSecretStore, FastmailOAuthTokenSource, FileSecretStore, KeyringSecretStore,
    SecretStore, StaticBearerToken, StoredCredential, TokenSource,
};
use crate::mail::blobs::sanitize_path_segment;
pub use crate::mail::blobs::DownloadedAttachment;
use crate::mail::db::MailDb;
use crate::mail::error::MailError;
use crate::mail::jmap::{JmapProvider, FASTMAIL_SESSION_URL};
use crate::mail::provider::{ChangeSignal, MailProvider};
use crate::mail::sync::{current_time_ms, ingest_raw_message};
use crate::mail::types::{
    AccountSyncStatus, AuthKind, DraftInput, MailAccount, MailIdentity, MailMessage, MailMutation,
    MailSettings, MailThreadDetail, MailThreadSummary, Mailbox, ProviderKind, SavedDraft,
    SmartCategory,
};
use crate::storage::Db;

pub const EVENT_SYNC_UPDATED: &str = "mail:sync-updated";
pub const EVENT_ACCOUNT_STATUS: &str = "mail:account-status";
pub const EVENT_OUTBOX_UPDATED: &str = "mail:outbox-updated";
pub const EVENT_DRAFT_READY: &str = "mail:draft-ready";
/// NEW MAIL ARRIVED — the one event that means an arrival rather than a change.
///
/// DELIBERATELY DISTINCT FROM `mail:sync-updated`, whose `upsertedMessages` is an
/// UPSERT count: a delta sync that re-writes 40 already-known messages reports 40,
/// and `ON CONFLICT DO UPDATE` leaves `changes()` unable to tell an arrival from a
/// rewrite. Alerting on that count would chime on every background re-sync.
/// `mail:new-mail` is emitted only when `received_at` proves messages arrived, so
/// its payload count is honest and a listener can alert on it directly.
pub const EVENT_NEW_MAIL: &str = "mail:new-mail";

const OAUTH_FLOW_TIMEOUT: Duration = Duration::from_secs(300);
/// How long `shutdown()` waits for tracked sync tasks to finish before aborting
/// the rest. `pub(crate)` because a test must derive its own ceiling from THIS
/// number rather than hand-copy a second one: the drain assertion used to be
/// `elapsed < 4 s` against a 2.5 s cap, i.e. a FIXED 1.5 s margin, and a runner
/// that stalls the drain by more than that read as "shutdown is broken"
/// (registered in the desktop's `docs/agents/flake-registry.md` against CI run
/// `47621511422`, macOS, whose sibling `pull_request` run `47621517844` passed
/// the same leg at the identical commit). Deriving the ceiling makes the margin
/// scale with the production value instead of drifting away from it — and it is
/// still an ELAPSED assertion, because "does shutdown actually abort a hung task"
/// has no other witness.
pub(crate) const SHUTDOWN_DRAIN_TIMEOUT: Duration = Duration::from_millis(2500);

type AccountLockMap = std::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>;

/// Core orchestrator owning `mail.db`, credential storage, attachment blob LRU
/// cache, the isolated `mail-workspace/` directory, active providers, and
/// background sync/outbox workers.
pub struct MailService {
    db: Arc<MailDb>,
    secret_store: Arc<dyn SecretStore>,
    blobs_dir: PathBuf,
    mail_workspace_dir: PathBuf,
    sink: Arc<dyn EventSink>,
    providers: tokio::sync::RwLock<HashMap<String, Arc<dyn MailProvider>>>,
    token_sources: tokio::sync::RwLock<HashMap<String, Arc<dyn TokenSource>>>,
    provider_locks: AccountLockMap,
    sync_locks: AccountLockMap,
    sync_cancel: CancellationToken,
    account_cancels: std::sync::Mutex<HashMap<String, CancellationToken>>,
    inbox_repaired_accounts: std::sync::Mutex<HashSet<String>>,
    sync_tasks: tokio::sync::Mutex<Vec<JoinHandle<()>>>,
    outbox_notify: Arc<tokio::sync::Notify>,
    http: reqwest::Client,
    pub(crate) last_blob_access_ms: AtomicI64,
    /// The desktop `Db` handle. Mail Session cleanup on disconnect asks it which
    /// Sessions this mail account owns — a session question, not a mail one, so it
    /// is answered against the app database rather than through the mail one.
    ///
    /// `pub(crate)` for the same reason `last_blob_access_ms` is: the verbs that
    /// use it live in the sibling subject module [`crate::mail::fulcrum_sessions`],
    /// and a private field is not reachable from a sibling.
    pub(crate) fulcrum_db: OnceLock<Arc<Db>>,
    notification_delivery: OnceLock<Delivery>,
    #[cfg(test)]
    pub(crate) blob_cache_cap_override: Option<u64>,
}

impl MailService {
    /// Opens `<app_data_dir>/mail.db`, ensures `<app_data_dir>/mail-blobs/` and
    /// `<app_data_dir>/mail-workspace/` exist, and wires OS-keyring + `0600`
    /// file fallback credential storage.
    pub fn open(app_data_dir: &Path, sink: Arc<dyn EventSink>) -> Result<Self, MailError> {
        let db = Arc::new(MailDb::open(&app_data_dir.join("mail.db"))?);
        let blobs_dir = app_data_dir.join("mail-blobs");
        let mail_workspace_dir = app_data_dir.join("mail-workspace");
        std::fs::create_dir_all(&blobs_dir).map_err(|e| MailError::Io(e.to_string()))?;
        std::fs::create_dir_all(&mail_workspace_dir).map_err(|e| MailError::Io(e.to_string()))?;

        let secret_store: Arc<dyn SecretStore> = Arc::new(CompositeSecretStore::new(
            Arc::new(KeyringSecretStore),
            Arc::new(FileSecretStore::new(app_data_dir.join("email-auth.json"))),
        ));
        Ok(Self::with_components(
            db,
            secret_store,
            blobs_dir,
            mail_workspace_dir,
            sink,
            no_redirect_client()?,
        ))
    }

    /// Constructs a `MailService` from explicit dependencies (used by `open`
    /// and unit tests with `FileSecretStore` + `FakeMailProvider`).
    pub fn with_components(
        db: Arc<MailDb>,
        secret_store: Arc<dyn SecretStore>,
        blobs_dir: PathBuf,
        mail_workspace_dir: PathBuf,
        sink: Arc<dyn EventSink>,
        http: reqwest::Client,
    ) -> Self {
        Self {
            db,
            secret_store,
            blobs_dir,
            mail_workspace_dir,
            sink,
            providers: tokio::sync::RwLock::new(HashMap::new()),
            token_sources: tokio::sync::RwLock::new(HashMap::new()),
            provider_locks: std::sync::Mutex::new(HashMap::new()),
            sync_locks: std::sync::Mutex::new(HashMap::new()),
            sync_cancel: CancellationToken::new(),
            account_cancels: std::sync::Mutex::new(HashMap::new()),
            inbox_repaired_accounts: std::sync::Mutex::new(HashSet::new()),
            sync_tasks: tokio::sync::Mutex::new(Vec::new()),
            outbox_notify: Arc::new(tokio::sync::Notify::new()),
            http,
            last_blob_access_ms: AtomicI64::new(0),
            fulcrum_db: OnceLock::new(),
            notification_delivery: OnceLock::new(),
            #[cfg(test)]
            blob_cache_cap_override: None,
        }
    }

    /// Attaches the desktop `Db` handle for Mail Session cleanup on disconnect.
    pub fn with_fulcrum_db(self, db: Arc<Db>) -> Self {
        let _ = self.fulcrum_db.set(db);
        self
    }

    /// Registers the desktop notification delivery channel used when delta sync
    /// receives new unread inbox messages.
    pub fn set_notification_delivery(&self, delivery: Delivery) {
        let _ = self.notification_delivery.set(delivery);
    }

    pub(crate) fn notification_delivery(&self) -> Option<&Delivery> {
        self.notification_delivery.get()
    }

    #[cfg(test)]
    pub fn with_blob_cache_cap_bytes(mut self, max_bytes: u64) -> Self {
        self.blob_cache_cap_override = Some(max_bytes);
        self
    }

    /// Injects a pre-built `MailProvider` for `account_id`.
    pub async fn register_provider(
        &self,
        account_id: impl Into<String>,
        provider: Arc<dyn MailProvider>,
    ) {
        self.providers
            .write()
            .await
            .insert(account_id.into(), provider);
    }

    pub fn db(&self) -> &Arc<MailDb> {
        &self.db
    }

    pub(crate) fn blobs_dir(&self) -> &Path {
        &self.blobs_dir
    }

    pub fn mail_workspace_dir(&self) -> &Path {
        &self.mail_workspace_dir
    }

    pub fn sink(&self) -> &Arc<dyn EventSink> {
        &self.sink
    }

    pub(crate) fn sync_cancel(&self) -> CancellationToken {
        self.sync_cancel.clone()
    }

    pub(crate) fn account_sync_token(&self, account_id: &str) -> CancellationToken {
        let mut cancels = self
            .account_cancels
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(prev) = cancels.remove(account_id) {
            prev.cancel();
        }
        let child = self.sync_cancel.child_token();
        cancels.insert(account_id.to_string(), child.clone());
        child
    }

    pub(crate) fn sync_lock_for(&self, account_id: &str) -> Arc<tokio::sync::Mutex<()>> {
        lock_for_account(&self.sync_locks, account_id)
    }

    pub(crate) fn has_repaired_inbox(&self, account_id: &str) -> bool {
        self.inbox_repaired_accounts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(account_id)
    }

    pub(crate) fn mark_inbox_repaired(&self, account_id: &str) {
        self.inbox_repaired_accounts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(account_id.to_string());
    }

    pub(crate) fn outbox_notify(&self) -> Arc<tokio::sync::Notify> {
        self.outbox_notify.clone()
    }

    pub(crate) fn track_task(
        self: &Arc<Self>,
        handle: &tokio::runtime::Handle,
        task: JoinHandle<()>,
    ) {
        if let Ok(mut guard) = self.sync_tasks.try_lock() {
            guard.retain(|h| !h.is_finished());
            guard.push(task);
        } else {
            let svc = self.clone();
            handle.spawn(async move {
                let mut guard = svc.sync_tasks.lock().await;
                guard.retain(|h| !h.is_finished());
                guard.push(task);
            });
        }
    }

    pub(crate) async fn subscribe_account_changes(
        &self,
        account_id: &str,
        cancel: CancellationToken,
    ) -> Result<Option<BoxStream<'static, ChangeSignal>>, MailError> {
        self.provider_for(account_id)
            .await?
            .subscribe_changes(cancel)
            .await
    }

    /// Runs Fastmail OAuth2 PKCE, stores the credential, discovers the account
    /// and identities, caches the `JmapProvider`, and emits `mail:account-status`.
    pub async fn connect_fastmail_oauth(
        &self,
        cancel: CancellationToken,
    ) -> Result<MailAccount, MailError> {
        let cred = run_fastmail_oauth_flow(
            &self.http,
            FASTMAIL_DISCOVERY_URL,
            |url| {
                let _ = crate::open::open(url, None);
            },
            cancel,
            OAUTH_FLOW_TIMEOUT,
        )
        .await?;

        let account_id = format!("mail_{}", uuid::Uuid::new_v4().simple());
        self.secret_store.set(&account_id, &cred)?;
        let tokens: Arc<dyn TokenSource> = Arc::new(FastmailOAuthTokenSource::new(
            account_id.clone(),
            self.secret_store.clone(),
            self.http.clone(),
        ));
        self.finalize_jmap_connection(account_id, AuthKind::OAuth, tokens, FASTMAIL_SESSION_URL)
            .await
    }

    /// Validates a Fastmail API token, stores the credential, discovers the
    /// account and identities, and emits `mail:account-status`.
    pub async fn connect_api_token(
        &self,
        token: String,
        session_url: Option<String>,
    ) -> Result<MailAccount, MailError> {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return Err(MailError::InvalidInput(
                "API token must not be empty".into(),
            ));
        }

        let account_id = format!("mail_{}", uuid::Uuid::new_v4().simple());
        self.secret_store.set(
            &account_id,
            &StoredCredential {
                auth_kind: AuthKind::ApiToken,
                access_token: trimmed.to_string(),
                refresh_token: None,
                expires_at_ms: None,
                client_id: None,
                token_endpoint: None,
                revocation_endpoint: None,
                resource: None,
            },
        )?;

        let tokens: Arc<dyn TokenSource> = Arc::new(StaticBearerToken::new(
            account_id.clone(),
            self.secret_store.clone(),
        ));
        let url = session_url
            .as_deref()
            .filter(|u| !u.trim().is_empty())
            .unwrap_or(FASTMAIL_SESSION_URL);
        self.finalize_jmap_connection(account_id, AuthKind::ApiToken, tokens, url)
            .await
    }

    async fn finalize_jmap_connection(
        &self,
        account_id: String,
        auth_kind: AuthKind,
        tokens: Arc<dyn TokenSource>,
        session_url: &str,
    ) -> Result<MailAccount, MailError> {
        let provider = match JmapProvider::connect(
            account_id.clone(),
            self.http.clone(),
            tokens.clone(),
            session_url,
        )
        .await
        {
            Ok(p) => Arc::new(p),
            Err(err) => {
                let _ = self.secret_store.delete(&account_id);
                return Err(err);
            }
        };

        let discovered = match provider.discover().await {
            Ok(d) => d,
            Err(err) => {
                let _ = self.secret_store.delete(&account_id);
                return Err(err);
            }
        };

        let account = MailAccount {
            id: account_id.clone(),
            provider: ProviderKind::FastmailJmap,
            auth_kind,
            email: discovered.email,
            display_name: discovered.display_name,
            jmap_account_id: Some(discovered.jmap_account_id),
            status: AccountSyncStatus::Idle,
            last_error: None,
            last_synced_at: None,
            credential_backend: self.secret_store.backend_name().to_string(),
        };
        self.db.upsert_account(&account)?;
        self.db.set_account_session_url(&account.id, session_url)?;
        self.db
            .replace_identities(&account.id, &discovered.identities)?;
        self.token_sources
            .write()
            .await
            .insert(account.id.clone(), tokens);
        self.providers
            .write()
            .await
            .insert(account.id.clone(), provider);
        self.emit_account_status(&account);
        Ok(account)
    }

    /// Cancels the account's sync worker, best-effort revokes tokens via the
    /// live `TokenSource`, drops the cached provider, deletes DB rows and
    /// cached blobs on disk, and emits `mail:account-status`.
    pub async fn disconnect_account(&self, account_id: &str) -> Result<(), MailError> {
        if let Some(tok) = self
            .account_cancels
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(account_id)
        {
            tok.cancel();
        }
        self.inbox_repaired_accounts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(account_id);
        let live_tokens = self.token_sources.write().await.remove(account_id);
        if let Some(src) = live_tokens {
            let _ = src.revoke().await;
        } else {
            match self.db.get_account(account_id)?.map(|a| a.auth_kind) {
                Some(AuthKind::OAuth) => {
                    let src = FastmailOAuthTokenSource::new(
                        account_id,
                        self.secret_store.clone(),
                        self.http.clone(),
                    );
                    let _ = src.revoke().await;
                }
                _ => {
                    let src = StaticBearerToken::new(account_id, self.secret_store.clone());
                    let _ = src.revoke().await;
                }
            }
        }
        let _ = self.secret_store.delete(account_id);
        self.providers.write().await.remove(account_id);
        self.provider_locks
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(account_id);
        self.sync_locks
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(account_id);
        // ADR 0132: a Mail Session is a row in `fulcrum.db` AND a
        // `mail_sidecar` row here, and the two databases have no shared foreign
        // key. `delete_account` cascades ONLY the `mail.db` side, so without this
        // step the `fulcrum.db` row survives with nothing left to mark it as a
        // Mail Session — every reader that filters Mail Sessions by
        // `mail_sidecar_session_ids()` then sees an ordinary-looking Session and
        // the disconnected account's Mail Sessions leak into the sidebar and
        // Settings → Detached. Runs BEFORE `delete_account` for exactly that
        // reason: after the cascade the id list is gone.
        self.delete_mail_sidecar_sessions(account_id);
        self.db.delete_account(account_id)?;
        let account_blob_dir = self.blobs_dir.join(sanitize_path_segment(account_id));
        let _ = tokio::fs::remove_dir_all(&account_blob_dir).await;
        self.sink.emit(
            EVENT_ACCOUNT_STATUS,
            json!({ "accountId": account_id, "disconnected": true }),
        );
        Ok(())
    }

    pub fn list_accounts(&self) -> Result<Vec<MailAccount>, MailError> {
        self.db.list_accounts()
    }

    pub fn list_identities(&self, account_id: &str) -> Result<Vec<MailIdentity>, MailError> {
        self.db.list_identities(account_id)
    }

    pub fn list_mailboxes(&self, account_id: &str) -> Result<Vec<Mailbox>, MailError> {
        self.db.list_mailboxes(account_id)
    }

    pub fn list_threads(
        &self,
        account_id: &str,
        mailbox_id: Option<&str>,
        smart_category: Option<SmartCategory>,
        limit: u32,
        offset: u32,
    ) -> Result<Vec<MailThreadSummary>, MailError> {
        let threads =
            self.db
                .list_threads(account_id, mailbox_id, smart_category, limit, offset)?;
        Ok(threads)
    }

    pub fn get_thread(
        &self,
        account_id: &str,
        thread_id: &str,
    ) -> Result<Option<MailThreadDetail>, MailError> {
        let Some(detail) = self.db.get_thread(account_id, thread_id)? else {
            return Ok(None);
        };
        Ok(Some(detail))
    }

    /// Searches local FTS5 first and optionally augments with remote JMAP
    /// search when `remote` is `true`, deduplicating results by `thread_id`.
    ///
    /// The local read runs on the blocking pool ([`Self::search_local`]) because
    /// it takes `mail.db`'s `StdMutex<Connection>` — the same lock the sync worker
    /// writes under — and this is `async`. Both callers (the `mail_search` IPC
    /// command and the `search_mail` host tool) get that for free from here rather
    /// than each wrapping it in their own dialect.
    pub async fn search(
        &self,
        account_id: &str,
        query: &str,
        mailbox_id: Option<&str>,
        unseen_only: bool,
        remote: bool,
        limit: u32,
    ) -> Result<Vec<MailThreadSummary>, MailError> {
        let mut results = {
            let account_id = account_id.to_string();
            let query = query.to_string();
            let mailbox_id = mailbox_id.map(str::to_string);
            let db = self.db.clone();
            tauri::async_runtime::spawn_blocking(move || {
                db.search_fts(
                    &account_id,
                    &query,
                    mailbox_id.as_deref(),
                    unseen_only,
                    limit,
                )
            })
            .await
            .map_err(|e| MailError::Io(e.to_string()))??
        };
        if !remote || results.len() >= limit as usize {
            return Ok(results);
        }

        let mut seen: HashSet<String> = results.iter().map(|t| t.id.clone()).collect();
        let provider = self.provider_for(account_id).await?;
        for hit in provider.search(query, mailbox_id, limit).await? {
            if results.len() >= limit as usize {
                break;
            }
            if !seen.insert(hit.thread_id.clone()) {
                continue;
            }
            if let Some(detail) = self.db.get_thread(account_id, &hit.thread_id)? {
                if !unseen_only || detail.summary.unread_count > 0 {
                    results.push(detail.summary);
                }
                continue;
            }
            let raw_msgs = provider.fetch_thread(&hit.thread_id).await?;
            let ingested: Vec<MailMessage> = raw_msgs
                .into_iter()
                .map(|raw| ingest_raw_message(account_id, raw))
                .collect();
            if !ingested.is_empty() {
                self.db
                    .upsert_messages_and_rebuild_threads(account_id, &ingested)?;
                if let Some(detail) = self.db.get_thread(account_id, &hit.thread_id)? {
                    if !unseen_only || detail.summary.unread_count > 0 {
                        results.push(detail.summary);
                    }
                }
            }
        }
        Ok(results)
    }

    /// Applies `mutation` to `email_ids` on the provider, reflects the change
    /// in `mail.db`, and emits `mail:sync-updated`.
    pub async fn mutate_messages(
        &self,
        account_id: &str,
        email_ids: &[String],
        mutation: MailMutation,
    ) -> Result<(), MailError> {
        if email_ids.is_empty() {
            return Ok(());
        }
        self.provider_for(account_id)
            .await?
            .apply_mutations(email_ids, &mutation)
            .await?;

        let mailboxes = self.db.list_mailboxes(account_id)?;
        let mut messages = self.db.get_messages_by_ids(account_id, email_ids)?;
        for msg in &mut messages {
            apply_mutation_locally(msg, &mutation, &mailboxes);
        }
        if !messages.is_empty() {
            self.db
                .upsert_messages_and_rebuild_threads(account_id, &messages)?;
        }
        self.sink.emit(
            EVENT_SYNC_UPDATED,
            json!({
                "accountId": account_id,
                "mutatedIds": email_ids,
                "syncedAt": current_time_ms(),
            }),
        );
        Ok(())
    }

    /// Saves a draft on the provider and emits `mail:draft-ready` only when
    /// `emit_ready` is `true` (agent-created drafts, never UI auto-saves).
    pub async fn save_draft(
        &self,
        draft: &DraftInput,
        emit_ready: bool,
    ) -> Result<SavedDraft, MailError> {
        let saved = self
            .provider_for(&draft.account_id)
            .await?
            .save_draft(draft)
            .await?;
        if emit_ready {
            self.sink.emit(
                EVENT_DRAFT_READY,
                json!({
                    "accountId": draft.account_id,
                    "draftEmailId": saved.draft_email_id,
                    "threadId": saved.thread_id,
                    "subject": draft.subject,
                    "to": draft.to,
                    "cc": draft.cc,
                    "bcc": draft.bcc,
                    "textBody": draft.text_body,
                    "htmlBody": draft.html_body,
                    "identityId": draft.identity_id,
                }),
            );
        }
        Ok(saved)
    }

    /// Destroy a server draft: the DELETE half of "Discard".
    ///
    /// Takes `account_id` for the same reason every other mutating mail service
    /// method does — the provider is chosen by account, and a draft id is only
    /// unique within one account. `mail.db` holds no draft table to resolve an
    /// email id back to an account from, so the caller (the composer, which knows
    /// the account it is drafting on) supplies it.
    ///
    /// Nothing is deleted locally, because nothing is stored locally: autosave
    /// wrote the draft to Fastmail and only Fastmail.
    pub async fn delete_draft(&self, account_id: &str, email_id: &str) -> Result<(), MailError> {
        self.provider_for(account_id)
            .await?
            .delete_draft(email_id)
            .await
    }

    pub fn get_settings(&self) -> Result<MailSettings, MailError> {
        self.db.get_settings()
    }

    pub fn save_settings(&self, settings: &MailSettings) -> Result<(), MailError> {
        self.db.save_settings(settings)
    }

    pub fn mail_sidecar_session_ids(&self) -> Result<HashSet<String>, MailError> {
        self.db.mail_sidecar_session_ids()
    }

    /// Cancels all background sync/outbox workers, awaits their exit up to a
    /// 2.5s deadline, and aborts any remaining tasks so shutdown never hangs.
    pub async fn shutdown(&self) {
        self.sync_cancel.cancel();
        let cancels = std::mem::take(
            &mut *self
                .account_cancels
                .lock()
                .unwrap_or_else(|p| p.into_inner()),
        );
        for (_, tok) in cancels {
            tok.cancel();
        }
        self.outbox_notify.notify_waiters();
        let mut tasks = std::mem::take(&mut *self.sync_tasks.lock().await);
        let deadline = tokio::time::Instant::now() + SHUTDOWN_DRAIN_TIMEOUT;
        let mut idx = 0;
        while idx < tasks.len() {
            let now = tokio::time::Instant::now();
            if now >= deadline {
                break;
            }
            if tokio::time::timeout(deadline - now, &mut tasks[idx])
                .await
                .is_err()
            {
                break;
            }
            idx += 1;
        }
        for handle in tasks.into_iter().skip(idx) {
            handle.abort();
        }
    }

    pub(crate) async fn provider_for(
        &self,
        account_id: &str,
    ) -> Result<Arc<dyn MailProvider>, MailError> {
        if let Some(existing) = self.providers.read().await.get(account_id).cloned() {
            return Ok(existing);
        }
        let acct_lock = lock_for_account(&self.provider_locks, account_id);
        let _guard = acct_lock.lock().await;
        if let Some(existing) = self.providers.read().await.get(account_id).cloned() {
            return Ok(existing);
        }
        let account = self
            .db
            .get_account(account_id)?
            .ok_or_else(|| MailError::NotFound(format!("mail account `{account_id}` not found")))?;
        let session_url = self
            .db
            .get_account_session_url(&account.id)?
            .unwrap_or_else(|| FASTMAIL_SESSION_URL.to_string());

        let tokens: Arc<dyn TokenSource> = match account.auth_kind {
            AuthKind::OAuth => Arc::new(FastmailOAuthTokenSource::new(
                account.id.clone(),
                self.secret_store.clone(),
                self.http.clone(),
            )),
            AuthKind::ApiToken => Arc::new(StaticBearerToken::new(
                account.id.clone(),
                self.secret_store.clone(),
            )),
        };
        let provider: Arc<dyn MailProvider> = Arc::new(
            JmapProvider::connect(
                account.id.clone(),
                self.http.clone(),
                tokens.clone(),
                &session_url,
            )
            .await?,
        );
        // Re-verify the account was not disconnected while connecting.
        if self.db.get_account(account_id)?.is_none() {
            return Err(MailError::NotFound(format!(
                "mail account `{account_id}` was disconnected"
            )));
        }
        self.token_sources
            .write()
            .await
            .insert(account.id.clone(), tokens);
        self.providers
            .write()
            .await
            .insert(account.id, provider.clone());
        Ok(provider)
    }

    pub(crate) fn emit_account_status(&self, account: &MailAccount) {
        self.sink.emit(
            EVENT_ACCOUNT_STATUS,
            json!({
                "accountId": account.id,
                "status": account.status,
                "lastError": account.last_error,
                "lastSyncedAt": account.last_synced_at,
                "account": account,
            }),
        );
    }
}

fn apply_mutation_locally(msg: &mut MailMessage, mutation: &MailMutation, mailboxes: &[Mailbox]) {
    let role_id = |role: &str| {
        mailboxes
            .iter()
            .find(|mb| mb.role.as_deref() == Some(role))
            .map(|mb| mb.id.clone())
    };
    match mutation {
        MailMutation::MarkSeen { seen } => msg.is_seen = *seen,
        MailMutation::SetFlagged { flagged } => msg.is_flagged = *flagged,
        MailMutation::MoveToMailbox { mailbox_id } => msg.mailbox_ids = vec![mailbox_id.clone()],
        MailMutation::Archive => {
            if let Some(archive_id) = role_id("archive") {
                msg.mailbox_ids = vec![archive_id];
            } else if let Some(inbox_id) = role_id("inbox") {
                msg.mailbox_ids.retain(|id| id != &inbox_id);
            }
        }
        MailMutation::Trash => {
            if let Some(trash_id) = role_id("trash") {
                msg.mailbox_ids = vec![trash_id];
            } else {
                msg.mailbox_ids.clear();
            }
        }
        MailMutation::Junk { junk } => {
            if *junk {
                // A SET DIFFERENCE, not an assignment: the wire patch removes only
                // INBOX, so replacing `mailbox_ids` wholesale here would disagree
                // with it for a message in more than one mailbox — the drift the
                // Archive comment in `mutate.rs` records.
                if let Some(junk_id) = role_id("junk") {
                    if let Some(inbox_id) = role_id("inbox") {
                        msg.mailbox_ids.retain(|id| id != &inbox_id);
                    }
                    if !msg.mailbox_ids.contains(&junk_id) {
                        msg.mailbox_ids.push(junk_id);
                    }
                }
                msg.is_junk = true;
            } else {
                // A GUESS — the wire arm's comment says so too: INBOX is the
                // ecosystem convention and the pre-junk mailbox was destroyed by
                // the move and is not recoverable locally.
                if let Some(junk_id) = role_id("junk") {
                    msg.mailbox_ids.retain(|id| id != &junk_id);
                }
                if let Some(inbox_id) = role_id("inbox") {
                    if !msg.mailbox_ids.contains(&inbox_id) {
                        msg.mailbox_ids.push(inbox_id);
                    }
                }
                msg.is_junk = false;
            }
        }
    }
}

fn lock_for_account(map: &AccountLockMap, account_id: &str) -> Arc<tokio::sync::Mutex<()>> {
    let mut guard = map.lock().unwrap_or_else(|p| p.into_inner());
    guard
        .entry(account_id.to_string())
        .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}
