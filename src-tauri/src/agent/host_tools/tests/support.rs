//! The Mail host-tool fixtures, shared by the `exec/mail.rs` test children.
//!
//! ADR 0113 names `tests/support.rs` as the ONE non-mirror child — the home for
//! fixtures several subjects share. These sat inline in `mail.rs` until the
//! untrusted-content cases landed and the file reached the test class's
//! 1,000-code-line gate; relocating the shared fixtures is the answer the ratchet
//! exists to force, and it moves no assertion. Everything here is `pub(super)`
//! because its consumers are siblings under `agent/host_tools::tests`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use serde_json::Value;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

use crate::agent::host_tools::HostToolContext;
use crate::agent::EventSink;
use crate::mail::auth::FileSecretStore;
use crate::mail::db::MailDb;
use crate::mail::error::MailError;
use crate::mail::provider::{ChangeSignal, MailProvider, SyncChangesOutcome, SyncDelta};
use crate::mail::service::MailService;
use crate::mail::types::{
    AccountSyncStatus, AuthHeaderResult, AuthKind, DiscoveredAccount, DraftInput, EmailAddress,
    MailAccount, MailAttachment, MailMessage, MailMutation, Mailbox, ProviderCapabilities,
    ProviderKind, RawMailMessage, SavedDraft, SearchHit, SmartCategory,
};
use crate::storage::Db;

#[derive(Default)]
pub(super) struct RecordingSink {
    pub(super) events: Mutex<Vec<(String, Value)>>,
}

impl RecordingSink {
    pub(super) fn events_named(&self, name: &str) -> Vec<Value> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, p)| p.clone())
            .collect()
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
pub(super) struct FakeProviderState {
    pub(super) search_hits: Vec<SearchHit>,
    pub(super) remote_threads: HashMap<String, Vec<RawMailMessage>>,
    pub(super) blobs: HashMap<String, Vec<u8>>,
    pub(super) mutations: Vec<(Vec<String>, MailMutation)>,
    pub(super) saved_drafts: Vec<DraftInput>,
}

pub(super) struct FakeMailProvider {
    pub(super) state: Mutex<FakeProviderState>,
}

impl FakeMailProvider {
    pub(super) fn new(state: FakeProviderState) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(state),
        })
    }
}

#[async_trait]
impl MailProvider for FakeMailProvider {
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            server_threads: true,
            delta_sync: true,
            push_events: false,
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
        Err(MailError::Protocol("unused".into()))
    }

    async fn sync_changes(
        &self,
        _mailbox_state: &str,
        _thread_state: &str,
        _email_state: &str,
    ) -> Result<SyncChangesOutcome, MailError> {
        Err(MailError::Protocol("unused".into()))
    }

    async fn fetch_thread(&self, thread_id: &str) -> Result<Vec<RawMailMessage>, MailError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .remote_threads
            .get(thread_id)
            .cloned()
            .unwrap_or_default())
    }

    async fn fetch_emails(&self, _ids: &[String]) -> Result<Vec<RawMailMessage>, MailError> {
        Ok(Vec::new())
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
            thread_id: draft
                .thread_id
                .clone()
                .unwrap_or_else(|| "th_draft_1".into()),
            cleanup_warning: None,
        })
    }

    async fn submit_draft(
        &self,
        _draft_email_id: &str,
        _identity_id: &str,
    ) -> Result<String, MailError> {
        panic!("agent host tools must never submit drafts directly");
    }

    async fn delete_draft(&self, _email_id: &str) -> Result<(), MailError> {
        // Destroy is irreversible, and no agent-facing mail tool exposes it — the
        // capability exists for the renderer's Discard button only. A panic here
        // is the same statement `submit_draft` makes: if a future tool ever wires
        // this up, this fake says so loudly instead of quietly allowing it.
        panic!("agent host tools must never delete drafts directly");
    }

    async fn upload_blob(&self, _mime_type: &str, _bytes: Vec<u8>) -> Result<String, MailError> {
        Ok("blob_up".into())
    }

    async fn download_blob(&self, blob_id: &str, _name: &str) -> Result<Vec<u8>, MailError> {
        self.state
            .lock()
            .unwrap()
            .blobs
            .get(blob_id)
            .cloned()
            .ok_or_else(|| MailError::NotFound(format!("blob `{blob_id}` not found")))
    }

    async fn subscribe_changes(
        &self,
        _cancel: CancellationToken,
    ) -> Result<Option<BoxStream<'static, ChangeSignal>>, MailError> {
        Ok(None)
    }
}

pub(super) struct MailHarness {
    pub(super) _dir: TempDir,
    pub(super) ctx: HostToolContext,
    pub(super) provider: Arc<FakeMailProvider>,
    pub(super) sink: Arc<RecordingSink>,
}

pub(super) async fn setup_harness(state: FakeProviderState) -> MailHarness {
    let dir = TempDir::new().expect("temp dir");
    let db = Arc::new(Db::open(&dir.path().join("app.db")).expect("app db"));
    let mail_db = Arc::new(MailDb::open(&dir.path().join("mail.db")).expect("mail db"));
    let secret_store = Arc::new(FileSecretStore::new(dir.path().join("email-auth.json")));
    let blobs_dir = dir.path().join("mail-blobs");
    let ws_dir = dir.path().join("mail-workspace");
    std::fs::create_dir_all(&blobs_dir).expect("blobs dir");
    std::fs::create_dir_all(&ws_dir).expect("ws dir");

    let sink = Arc::new(RecordingSink::default());
    let mail = Arc::new(MailService::with_components(
        mail_db,
        secret_store,
        blobs_dir,
        ws_dir,
        sink.clone(),
        reqwest::Client::new(),
    ));

    let account = MailAccount {
        id: "acc_1".into(),
        provider: ProviderKind::FastmailJmap,
        auth_kind: AuthKind::ApiToken,
        email: "alice@fastmail.com".into(),
        display_name: Some("Alice".into()),
        jmap_account_id: Some("u1".into()),
        status: AccountSyncStatus::Idle,
        last_error: None,
        last_synced_at: Some(1_700_000_000_000),
        credential_backend: "file-0600".into(),
    };
    mail.db().upsert_account(&account).expect("upsert account");
    mail.db()
        .replace_mailboxes(
            "acc_1",
            &[
                Mailbox {
                    id: "mb_inbox".into(),
                    account_id: "acc_1".into(),
                    name: "Inbox".into(),
                    parent_id: None,
                    role: Some("inbox".into()),
                    sort_order: 0,
                    total_emails: 12,
                    unread_emails: 3,
                    total_threads: 10,
                    unread_threads: 2,
                },
                Mailbox {
                    id: "mb_archive".into(),
                    account_id: "acc_1".into(),
                    name: "Archive".into(),
                    parent_id: None,
                    role: Some("archive".into()),
                    sort_order: 1,
                    total_emails: 40,
                    unread_emails: 0,
                    total_threads: 30,
                    unread_threads: 0,
                },
            ],
        )
        .expect("seed mailboxes");

    let provider = FakeMailProvider::new(state);
    mail.register_provider("acc_1", provider.clone()).await;

    MailHarness {
        _dir: dir,
        ctx: HostToolContext {
            db,
            mail: Some(mail),
        },
        provider,
        sink,
    }
}

pub(super) fn sample_message(
    id: &str,
    thread_id: &str,
    subject: &str,
    body: &str,
    seen: bool,
) -> MailMessage {
    MailMessage {
        id: id.into(),
        account_id: "acc_1".into(),
        thread_id: thread_id.into(),
        mailbox_ids: vec!["mb_inbox".into()],
        from: vec![EmailAddress {
            name: Some("Bob".into()),
            email: "bob@example.com".into(),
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
        preview: body.chars().take(80).collect(),
        text_body: Some(body.into()),
        html_body_sanitized: None,
        has_remote_images: false,
        is_seen: seen,
        is_flagged: false,
        is_draft: false,
        is_junk: false,
        smart_category: SmartCategory::People,
        auth_results: Some(AuthHeaderResult {
            spf: Some("pass".into()),
            dkim: Some("pass".into()),
            dmarc: Some("pass".into()),
            raw: Some("mx.fastmail.com; spf=pass; dkim=pass; dmarc=pass".into()),
        }),
        list_unsubscribe: None,
        message_id: None,
        in_reply_to: vec![],
        references: vec![],
        attachments: vec![MailAttachment {
            blob_id: "blob_txt".into(),
            part_id: Some("1".into()),
            name: Some("notes.txt".into()),
            mime_type: "text/plain".into(),
            size: 42,
            cid: None,
            is_inline: false,
        }],
    }
}

/// Builds a minimal valid single-page PDF 1.4 containing `text` so
/// `pdf_extract::extract_text_from_mem` can decode it in-memory.
pub(super) fn minimal_pdf_with_text(text: &str) -> Vec<u8> {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)");
    let stream = format!("BT\n/F1 12 Tf\n72 720 Td\n({escaped}) Tj\nET\n");
    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");

    let mut offsets = vec![0usize];
    let objects = [
        "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_string(),
        "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".to_string(),
        "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n".to_string(),
        format!(
            "4 0 obj\n<< /Length {} >>\nstream\n{stream}endstream\nendobj\n",
            stream.len()
        ),
        "5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_string(),
    ];
    for obj in &objects {
        offsets.push(pdf.len());
        pdf.extend_from_slice(obj.as_bytes());
    }
    let xref_offset = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes());
    for off in offsets.iter().skip(1) {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            offsets.len()
        )
        .as_bytes(),
    );
    pdf
}
