//! The `commands/mail/messages.rs` test region, in ADR 0113's mirror child.
//!
//! Moved out of `messages.rs` when the draft read-back landed: the inline region plus
//! the new command pushed the file past the 700-code-line seed threshold, and the
//! ratchet's answer is a RELOCATION, not a raised number (the precedent two files
//! over is `tests/links.rs`, moved for the same reason by the Space-path gate).
//! Behaviour is unchanged — same region, same fixtures, same assertions, plus the
//! `mail_get_draft` cases that prompted the move.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use serde_json::Value;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

use crate::agent::EventSink;
use crate::commands::mail::messages::*;
use crate::mail::auth::FileSecretStore;
use crate::mail::db::MailDb;
use crate::mail::error::MailError;
use crate::mail::provider::{ChangeSignal, MailProvider, SyncChangesOutcome, SyncDelta};
use crate::mail::types::{
    AccountSyncStatus, AuthKind, DiscoveredAccount, DraftInput, EmailAddress, MailAccount,
    MailAttachment, MailIdentity, MailMessage, MailMutation, Mailbox, ProviderCapabilities,
    ProviderKind, RawMailMessage, SavedDraft, SearchHit, SmartCategory,
};
use crate::mail::MailService;

struct NoopSink;
impl EventSink for NoopSink {
    fn emit(&self, _event: &str, _payload: Value) {}
}

struct StubProvider {
    mutations: Mutex<Vec<(Vec<String>, MailMutation)>>,
    deleted: Mutex<Vec<String>>,
    /// What `fetch_emails` answers with — the by-id read `mail_get_draft` uses.
    drafts: Mutex<Vec<RawMailMessage>>,
}

#[async_trait]
impl MailProvider for StubProvider {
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
    async fn bootstrap_sync(&self, _s: i64, _m: u32) -> Result<SyncDelta, MailError> {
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
    async fn fetch_thread(&self, _tid: &str) -> Result<Vec<RawMailMessage>, MailError> {
        Ok(vec![])
    }
    async fn fetch_emails(&self, ids: &[String]) -> Result<Vec<RawMailMessage>, MailError> {
        let held = self.drafts.lock().unwrap();
        Ok(held
            .iter()
            .filter(|m| ids.contains(&m.id))
            .cloned()
            .collect())
    }
    async fn search(
        &self,
        _q: &str,
        _mb: Option<&str>,
        _sort: crate::mail::types::MailSearchSort,
        _l: u32,
    ) -> Result<Vec<SearchHit>, MailError> {
        Ok(vec![])
    }
    async fn apply_mutations(
        &self,
        email_ids: &[String],
        mutation: &MailMutation,
    ) -> Result<(), MailError> {
        self.mutations
            .lock()
            .unwrap()
            .push((email_ids.to_vec(), mutation.clone()));
        Ok(())
    }
    async fn save_draft(&self, draft: &DraftInput) -> Result<SavedDraft, MailError> {
        Ok(SavedDraft {
            draft_email_id: draft.draft_id.clone().unwrap_or_else(|| "draft_new".into()),
            thread_id: draft.thread_id.clone().unwrap_or_else(|| "t_new".into()),
            cleanup_warning: None,
        })
    }
    async fn delete_draft(&self, email_id: &str) -> Result<(), MailError> {
        self.deleted.lock().unwrap().push(email_id.to_string());
        Ok(())
    }
    async fn submit_draft(&self, _d: &str, _i: &str) -> Result<String, MailError> {
        Ok("sub_1".into())
    }
    async fn upload_blob(&self, _m: &str, _b: Vec<u8>) -> Result<String, MailError> {
        Ok("blob_1".into())
    }
    async fn download_blob(&self, _b: &str, _n: &str) -> Result<Vec<u8>, MailError> {
        Ok(b"hello-attachment".to_vec())
    }
    async fn subscribe_changes(
        &self,
        _c: CancellationToken,
    ) -> Result<Option<BoxStream<'static, ChangeSignal>>, MailError> {
        Ok(None)
    }
}

async fn seeded_service() -> (TempDir, Arc<MailService>, Arc<StubProvider>) {
    let dir = TempDir::new().expect("tempdir");
    let db = Arc::new(MailDb::open(&dir.path().join("mail.db")).expect("mail db"));
    let store = Arc::new(FileSecretStore::new(dir.path().join("auth.json")));
    let blobs = dir.path().join("mail-blobs");
    let ws = dir.path().join("mail-workspace");
    std::fs::create_dir_all(&blobs).unwrap();
    std::fs::create_dir_all(&ws).unwrap();
    let svc = Arc::new(MailService::with_components(
        db,
        store,
        blobs,
        ws,
        Arc::new(NoopSink),
        reqwest::Client::new(),
    ));
    svc.db()
        .upsert_account(&MailAccount {
            id: "acc_1".into(),
            provider: ProviderKind::FastmailJmap,
            auth_kind: AuthKind::ApiToken,
            email: "alice@fastmail.com".into(),
            display_name: Some("Alice".into()),
            jmap_account_id: Some("u1".into()),
            status: AccountSyncStatus::Idle,
            last_error: None,
            last_synced_at: None,
            credential_backend: "file".into(),
        })
        .unwrap();
    svc.db()
        .replace_mailboxes(
            "acc_1",
            &[Mailbox {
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
        )
        .unwrap();
    svc.db()
        .upsert_messages_and_rebuild_threads(
            "acc_1",
            &[MailMessage {
                id: "m1".into(),
                account_id: "acc_1".into(),
                thread_id: "t1".into(),
                mailbox_ids: vec!["mb_inbox".into()],
                from: vec![EmailAddress {
                    name: Some("Bob".into()),
                    email: "bob@example.com".into(),
                }],
                to: vec![],
                cc: vec![],
                bcc: vec![],
                reply_to: vec![],
                subject: "Release checklist".into(),
                received_at: 1_700_000_000_000,
                sent_at: None,
                preview: "Everything is green".into(),
                text_body: Some("Everything is green for shipping".into()),
                html_body_sanitized: None,
                has_remote_images: false,
                is_seen: false,
                is_flagged: false,
                is_draft: false,
                is_junk: false,
                smart_category: SmartCategory::People,
                auth_results: None,
                list_unsubscribe: None,
                message_id: None,
                in_reply_to: vec![],
                references: vec![],
                attachments: vec![],
            }],
        )
        .unwrap();

    let provider = Arc::new(StubProvider {
        drafts: Mutex::new(Vec::new()),
        mutations: Mutex::new(vec![]),
        deleted: Mutex::new(vec![]),
    });
    svc.register_provider("acc_1", provider.clone()).await;
    (dir, svc, provider)
}

#[tokio::test]
async fn messages_inner_commands_cover_read_search_mutate_draft_outbox_and_attachment() {
    let (_dir, svc, provider) = seeded_service().await;

    let mailboxes = mail_list_mailboxes_inner(&svc, "acc_1").unwrap();
    assert_eq!(mailboxes.len(), 1);
    assert_eq!(mailboxes[0].id, "mb_inbox");

    let threads = mail_list_threads_inner(
        &svc,
        "acc_1",
        Some("mb_inbox"),
        Some(SmartCategory::People),
        Some(20),
        Some(0),
    )
    .unwrap();
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].id, "t1");

    let detail = mail_get_thread_inner(&svc, "acc_1", "t1")
        .unwrap()
        .expect("thread exists");
    assert_eq!(detail.messages.len(), 1);

    let hits = mail_search_inner(&svc, "acc_1", "shipping", None, Some(false), Some(10))
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, "t1");

    mail_mutate_messages_inner(
        &svc,
        "acc_1",
        &["m1".to_string()],
        MailMutation::MarkSeen { seen: true },
    )
    .await
    .unwrap();
    assert_eq!(provider.mutations.lock().unwrap().len(), 1);
    assert!(
        mail_get_thread_inner(&svc, "acc_1", "t1")
            .unwrap()
            .unwrap()
            .messages[0]
            .is_seen
    );

    let saved = mail_save_draft_inner(
        &svc,
        &DraftInput {
            draft_id: None,
            account_id: "acc_1".into(),
            identity_id: Some("id_1".into()),
            in_reply_to: None,
            references: vec![],
            thread_id: Some("t1".into()),
            to: vec![EmailAddress {
                name: None,
                email: "bob@example.com".into(),
            }],
            cc: vec![],
            bcc: vec![],
            subject: "Re: Release checklist".into(),
            text_body: "Ship it!".into(),
            html_body: None,
            attachment_blob_ids: vec![],
            attachments: vec![],
        },
    )
    .await
    .unwrap();
    assert_eq!(saved.draft_email_id, "draft_new");

    let entry = mail_queue_send_inner(
        &svc,
        "acc_1",
        &saved.draft_email_id,
        "id_1",
        "Re: Release checklist",
        "bob@example.com",
    )
    .unwrap();
    assert_eq!(
        mail_list_outbox_inner(&svc, Some("acc_1")).unwrap().len(),
        1
    );
    assert!(mail_cancel_send_inner(&svc, &entry.id).unwrap());
    assert!(mail_list_outbox_inner(&svc, Some("acc_1"))
        .unwrap()
        .is_empty());

    let downloaded = mail_download_attachment_inner(&svc, "acc_1", "blob_1", "notes.txt")
        .await
        .unwrap();
    assert_eq!(downloaded.bytes, b"hello-attachment");
    assert!(downloaded.file_path.exists());
}

/// The Discard path, end to end below the `#[tauri::command]` wrapper: the
/// draft id the renderer holds is the one handed to the provider, and the
/// account is what selects WHICH provider gets it. Destroy is irreversible, so
/// a command that quietly deleted a different id — or an id for an account the
/// caller did not name — would be unrecoverable.
#[tokio::test]
async fn delete_draft_inner_destroys_the_named_draft_on_the_named_account() {
    let (_dir, svc, provider) = seeded_service().await;

    mail_delete_draft_inner(&svc, "acc_1", "draft_9")
        .await
        .unwrap();
    assert_eq!(provider.deleted.lock().unwrap().as_slice(), ["draft_9"]);

    // An account with no provider behind it is an error, not a silent success:
    // "discarded" must never be reported for a draft nobody destroyed.
    assert!(matches!(
        mail_delete_draft_inner(&svc, "acc_missing", "draft_9").await,
        Err(MailError::NotFound(_))
    ));
    assert_eq!(
        provider.deleted.lock().unwrap().len(),
        1,
        "the failed call must not have destroyed anything"
    );
}

/// A `RawMailMessage` shaped the way the JMAP `Email/get` behind
/// `fetch_emails` answers for a real draft — every field a repair must not lose
/// populated, because a field left empty here would hide a mapping bug.
fn stored_draft() -> RawMailMessage {
    RawMailMessage {
        id: "draft_1".into(),
        thread_id: "t_1".into(),
        mailbox_ids: vec!["mb_drafts".into()],
        from: vec![EmailAddress {
            name: Some("Alice".into()),
            email: "alice@fastmail.com".into(),
        }],
        to: vec![EmailAddress {
            name: Some("Bob".into()),
            email: "bob@example.com".into(),
        }],
        cc: vec![EmailAddress {
            name: None,
            email: "cc@example.com".into(),
        }],
        bcc: vec![EmailAddress {
            name: None,
            email: "bcc@example.com".into(),
        }],
        reply_to: vec![],
        subject: "Re: Release checklist".into(),
        received_at: 1_700_000_000_000,
        sent_at: None,
        preview: "Ship it".into(),
        text_body: Some("Ship it, and here is the long body.".into()),
        html_body_raw: Some("<p>Ship it</p><script>alert(1)</script>".into()),
        is_seen: true,
        is_flagged: false,
        is_draft: true,
        is_junk: false,
        auth_results_header: None,
        list_unsubscribe: None,
        list_id: None,
        precedence: None,
        auto_submitted: None,
        message_id: Some("<draft1@fastmail.com>".into()),
        in_reply_to: vec!["<orig@example.com>".into()],
        references: vec!["<root@example.com>".into(), "<orig@example.com>".into()],
        has_calendar_part: false,
        attachments: vec![MailAttachment {
            blob_id: "blob_att_1".into(),
            part_id: Some("a1".into()),
            name: Some("notes.pdf".into()),
            mime_type: "application/pdf".into(),
            size: 1024,
            cid: None,
            is_inline: false,
        }],
    }
}

/// THE BUG THIS CLOSES (round 2, highest damage). The outbox's "Edit draft"
/// seeded the composer from an `OutboxEntry`, which has no body at all — so the
/// composer opened EMPTY, and one keystroke autosaved that empty body against the
/// real `draftId` while the supersede path destroyed the draft it replaced. The
/// message was destroyed on the recovery path offered after a failed send.
///
/// The read-back is the fix, so this asserts it carries EVERYTHING: body text,
/// the sanitized body, Cc and Bcc (not just To), the attachment blob, and the
/// reply headers — plus the `draftId` itself, without which the next save mints a
/// second draft instead of replacing this one.
#[tokio::test]
async fn get_draft_inner_returns_the_full_saved_draft_for_repair() {
    let (_dir, svc, provider) = seeded_service().await;
    provider.drafts.lock().unwrap().push(stored_draft());
    svc.db()
        .replace_identities(
            "acc_1",
            &[MailIdentity {
                id: "id_alice".into(),
                account_id: "acc_1".into(),
                name: "Alice".into(),
                email: "alice@fastmail.com".into(),
                reply_to: vec![],
                text_signature: String::new(),
                html_signature: String::new(),
                may_delete: false,
            }],
        )
        .unwrap();

    let draft = mail_get_draft_inner(&svc, "acc_1", "draft_1")
        .await
        .unwrap();

    assert_eq!(
        draft.draft_id.as_deref(),
        Some("draft_1"),
        "the next save must supersede this draft, not mint another"
    );
    assert_eq!(draft.account_id, "acc_1");
    assert_eq!(draft.subject, "Re: Release checklist");
    assert_eq!(
        draft.text_body, "Ship it, and here is the long body.",
        "the body is the whole point of the read-back"
    );
    assert_eq!(
        draft.html_body.as_deref(),
        Some("<p>Ship it</p>"),
        "the stored html is re-saved SANITIZED, the same way every other draft path does it"
    );
    assert_eq!(
        draft
            .cc
            .iter()
            .map(|a| a.email.as_str())
            .collect::<Vec<_>>(),
        ["cc@example.com"],
        "Cc must survive a repair — losing it silently changes who receives the resend"
    );
    assert_eq!(
        draft
            .bcc
            .iter()
            .map(|a| a.email.as_str())
            .collect::<Vec<_>>(),
        ["bcc@example.com"],
        "Bcc likewise"
    );
    assert_eq!(
        draft
            .to
            .iter()
            .map(|a| a.email.as_str())
            .collect::<Vec<_>>(),
        ["bob@example.com"]
    );
    assert_eq!(
        draft.attachment_blob_ids,
        vec!["blob_att_1".to_string()],
        "an attachment reference lost here is an attachment the resend does not have"
    );
    assert_eq!(draft.attachments.len(), 1);
    assert_eq!(draft.attachments[0].blob_id, "blob_att_1");
    assert_eq!(draft.attachments[0].name, "notes.pdf");
    assert_eq!(
        draft.in_reply_to.as_deref(),
        Some("<orig@example.com>"),
        "reply headers must survive, or the repaired send starts a NEW conversation"
    );
    assert_eq!(
        draft.references,
        vec![
            "<root@example.com>".to_string(),
            "<orig@example.com>".to_string()
        ]
    );
    assert_eq!(draft.thread_id.as_deref(), Some("t_1"));
    assert_eq!(
        draft.identity_id.as_deref(),
        Some("id_alice"),
        "the draft's own From resolves back to the identity that wrote it"
    );
}

/// A draft that is not on the server, and a message that is not a draft, are both
/// refused. Editing the wrong thing here is not a cosmetic error: the save that
/// follows DESTROYS the id it was given, so an id the store cannot confirm is a
/// draft must never reach an editable composer.
#[tokio::test]
async fn get_draft_inner_refuses_an_unknown_id_and_a_non_draft() {
    let (_dir, svc, provider) = seeded_service().await;

    assert!(matches!(
        mail_get_draft_inner(&svc, "acc_1", "draft_missing").await,
        Err(MailError::NotFound(_))
    ));

    let mut not_a_draft = stored_draft();
    not_a_draft.id = "draft_inbox".into();
    not_a_draft.is_draft = false;
    provider.drafts.lock().unwrap().push(not_a_draft);
    assert!(matches!(
        mail_get_draft_inner(&svc, "acc_1", "draft_inbox").await,
        Err(MailError::InvalidInput(_))
    ));
}

#[tokio::test]
async fn upload_attachment_inner_uploads_blob_and_returns_metadata() {
    let (_dir, svc, _provider) = seeded_service().await;
    let uploaded = crate::commands::mail::messages::mail_upload_attachment_inner(
        &svc,
        "acc_1",
        "notes.txt",
        "text/plain",
        b"hello attachment".to_vec(),
    )
    .await
    .unwrap();
    assert!(!uploaded.blob_id.is_empty());
    assert_eq!(uploaded.name, "notes.txt");
    assert_eq!(uploaded.mime_type, "text/plain");
    assert_eq!(uploaded.size, 16);
}
