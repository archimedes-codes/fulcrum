//! Silent background dispatch for interactive mail notification actions.
//!
//! When the user clicks an action button (e.g. Archive, Mark as read, Delete,
//! Star, Junk) on a desktop mail notification, the transport invokes an
//! [`ActionHandler`] directly in Rust without emitting `attention-alert-clicked`
//! or raising/focusing the window.

use std::collections::HashSet;
use std::sync::Arc;

use crate::agent::debuglog;
use crate::attention::{ActionHandler, AlertAction};
use crate::mail::service::MailService;
use crate::mail::types::{MailMutation, MailNotificationAction, MailSettings};

/// Parses a `"mail:<account_id>:<thread_id>"` click token into
/// `(account_id, thread_id)`, rejecting missing prefixes or empty segments.
pub fn parse_mail_click_token(token: &str) -> Option<(&str, &str)> {
    let rest = token.strip_prefix("mail:")?;
    let (account_id, thread_id) = rest.split_once(':')?;
    if account_id.is_empty() || thread_id.is_empty() {
        return None;
    }
    Some((account_id, thread_id))
}

/// Maps a [`MailNotificationAction`] to its corresponding [`MailMutation`].
pub fn mutation_for_action(action: MailNotificationAction) -> MailMutation {
    match action {
        MailNotificationAction::Archive => MailMutation::Archive,
        MailNotificationAction::MarkRead => MailMutation::MarkSeen { seen: true },
        MailNotificationAction::Trash => MailMutation::Trash,
        MailNotificationAction::Star => MailMutation::SetFlagged { flagged: true },
        MailNotificationAction::Junk => MailMutation::Junk { junk: true },
    }
}

/// Builds the ordered, deduplicated list of [`AlertAction`] buttons configured
/// in `settings.notification_actions`, following
/// [`MailNotificationAction::CANONICAL_ORDER`].
pub fn alert_actions_for_settings(settings: &MailSettings) -> Vec<AlertAction> {
    let enabled: HashSet<MailNotificationAction> =
        settings.notification_actions.iter().copied().collect();
    MailNotificationAction::CANONICAL_ORDER
        .iter()
        .copied()
        .filter(|action| enabled.contains(action))
        .map(|action| AlertAction {
            id: action.wire_id().to_string(),
            label: action.label().to_string(),
        })
        .collect()
}

/// Constructs an [`ActionHandler`] that executes mail notification button
/// actions silently in the background via [`MailService::mutate_messages`].
///
/// The handler never emits `attention-alert-clicked` and never raises or
/// focuses the main window.
pub fn build_mail_action_handler(mail_service: Arc<MailService>) -> ActionHandler {
    Arc::new(move |token: &str, action_id: &str| {
        let Some(action) = MailNotificationAction::from_wire_id(action_id) else {
            return;
        };
        let Some((account_id, thread_id)) = parse_mail_click_token(token) else {
            debuglog::log(&format!(
                "attention: mail action {action_id:?} ignored — click token is not a mail thread"
            ));
            return;
        };
        let account_id = account_id.to_string();
        let thread_id = thread_id.to_string();
        let mutation = mutation_for_action(action);
        let service = mail_service.clone();

        // The Linux signal thread is a plain OS thread without a Tokio context,
        // whereas tests run inside `#[tokio::test]`. Prefer the ambient runtime
        // when present and fall back to Tauri's global async runtime handle.
        let spawn_fut = async move {
            let detail = match service.db().get_thread(&account_id, &thread_id) {
                Ok(Some(detail)) => detail,
                Ok(None) => {
                    debuglog::log(&format!(
                        "attention: mail action {action:?} skipped — thread not found"
                    ));
                    return;
                }
                Err(err) => {
                    debuglog::log(&format!(
                        "attention: mail action {action:?} failed to load thread: {err}"
                    ));
                    return;
                }
            };
            let email_ids: Vec<String> = detail
                .messages
                .iter()
                .filter(|msg| !msg.is_draft)
                .map(|msg| msg.id.clone())
                .collect();
            if email_ids.is_empty() {
                return;
            }
            if let Err(err) = service
                .mutate_messages(&account_id, &email_ids, mutation)
                .await
            {
                debuglog::log(&format!(
                    "attention: mail action {action:?} mutation failed: {err}"
                ));
            }
        };

        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(spawn_fut);
        } else {
            tauri::async_runtime::spawn(spawn_fut);
        }
    })
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use async_trait::async_trait;
    use futures_util::stream::BoxStream;
    use serde_json::Value;
    use tempfile::TempDir;
    use tokio_util::sync::CancellationToken;

    use super::*;
    use crate::agent::EventSink;
    use crate::mail::auth::FileSecretStore;
    use crate::mail::db::MailDb;
    use crate::mail::error::MailError;
    use crate::mail::provider::{ChangeSignal, MailProvider, SyncChangesOutcome, SyncDelta};
    use crate::mail::types::{
        AccountSyncStatus, AuthKind, DiscoveredAccount, DraftInput, EmailAddress, MailAccount,
        MailMessage, Mailbox, ProviderCapabilities, ProviderKind, RawMailMessage, SavedDraft,
        SearchHit, SmartCategory,
    };

    #[test]
    fn parse_mail_click_token_accepts_valid_and_rejects_malformed() {
        assert_eq!(
            parse_mail_click_token("mail:acc_1:thread_42"),
            Some(("acc_1", "thread_42"))
        );
        // Thread IDs may legitimately contain colons; only the first separator splits account/thread.
        assert_eq!(
            parse_mail_click_token("mail:acc_1:thread:with:colons"),
            Some(("acc_1", "thread:with:colons"))
        );
        assert_eq!(parse_mail_click_token("ses-123"), None);
        assert_eq!(parse_mail_click_token("mail:"), None);
        assert_eq!(parse_mail_click_token("mail::thread_1"), None);
        assert_eq!(parse_mail_click_token("mail:acc_1:"), None);
        assert_eq!(parse_mail_click_token("mail:acc_1"), None);
    }

    #[test]
    fn mutation_for_action_maps_all_five_actions() {
        assert_eq!(
            mutation_for_action(MailNotificationAction::Archive),
            MailMutation::Archive
        );
        assert_eq!(
            mutation_for_action(MailNotificationAction::MarkRead),
            MailMutation::MarkSeen { seen: true }
        );
        assert_eq!(
            mutation_for_action(MailNotificationAction::Trash),
            MailMutation::Trash
        );
        assert_eq!(
            mutation_for_action(MailNotificationAction::Star),
            MailMutation::SetFlagged { flagged: true }
        );
        assert_eq!(
            mutation_for_action(MailNotificationAction::Junk),
            MailMutation::Junk { junk: true }
        );
    }

    #[test]
    fn alert_actions_for_settings_preserves_canonical_order_and_deduplicates() {
        let settings = MailSettings {
            notification_actions: vec![
                MailNotificationAction::Junk,
                MailNotificationAction::Archive,
                MailNotificationAction::Junk,
                MailNotificationAction::Star,
            ],
            ..Default::default()
        };
        let actions = alert_actions_for_settings(&settings);
        assert_eq!(
            actions,
            vec![
                AlertAction {
                    id: "mail:archive".into(),
                    label: "Archive".into(),
                },
                AlertAction {
                    id: "mail:star".into(),
                    label: "Star".into(),
                },
                AlertAction {
                    id: "mail:junk".into(),
                    label: "Junk".into(),
                },
            ]
        );

        let empty = MailSettings {
            notification_actions: Vec::new(),
            ..Default::default()
        };
        assert!(alert_actions_for_settings(&empty).is_empty());
    }

    struct NoopSink;
    impl EventSink for NoopSink {
        fn emit(&self, _event: &str, _payload: Value) {}
    }

    struct RecordingProvider {
        mutations: Mutex<Vec<(Vec<String>, MailMutation)>>,
    }

    #[async_trait]
    impl MailProvider for RecordingProvider {
        fn capabilities(&self) -> ProviderCapabilities {
            ProviderCapabilities {
                server_threads: true,
                delta_sync: true,
                push_events: false,
                search_snippets: false,
                identities: true,
                can_submit: false,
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
        async fn apply_mutations(
            &self,
            ids: &[String],
            mutation: &MailMutation,
        ) -> Result<(), MailError> {
            self.mutations
                .lock()
                .unwrap()
                .push((ids.to_vec(), mutation.clone()));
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
            unimplemented!()
        }
        async fn download_blob(&self, _id: &str, _name: &str) -> Result<Vec<u8>, MailError> {
            unimplemented!()
        }
        async fn subscribe_changes(
            &self,
            _cancel: CancellationToken,
        ) -> Result<Option<BoxStream<'static, ChangeSignal>>, MailError> {
            Ok(None)
        }
    }

    fn seed_message(id: &str, is_draft: bool) -> MailMessage {
        MailMessage {
            id: id.into(),
            account_id: "acc_1".into(),
            thread_id: "thr_1".into(),
            mailbox_ids: vec!["mb_inbox".into()],
            from: vec![EmailAddress {
                name: Some("Sender".into()),
                email: "sender@example.com".into(),
            }],
            to: vec![EmailAddress {
                name: Some("Alice".into()),
                email: "alice@fastmail.com".into(),
            }],
            cc: Vec::new(),
            bcc: Vec::new(),
            reply_to: Vec::new(),
            subject: "Hello".into(),
            received_at: 1_700_000_000_000,
            sent_at: Some(1_700_000_000_000),
            preview: "Preview".into(),
            text_body: Some("Body".into()),
            html_body_sanitized: None,
            has_remote_images: false,
            is_seen: false,
            is_flagged: false,
            is_draft,
            is_junk: false,
            smart_category: SmartCategory::People,
            auth_results: None,
            list_unsubscribe: None,
            message_id: None,
            in_reply_to: Vec::new(),
            references: Vec::new(),
            attachments: Vec::new(),
        }
    }

    #[tokio::test]
    async fn background_handler_mutates_non_draft_messages_in_thread() {
        let dir = TempDir::new().unwrap();
        let db = Arc::new(MailDb::open(&dir.path().join("mail.db")).unwrap());
        let service = Arc::new(MailService::with_components(
            db.clone(),
            Arc::new(FileSecretStore::new(dir.path().join("auth.json"))),
            dir.path().join("blobs"),
            dir.path().join("ws"),
            Arc::new(NoopSink),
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
        db.upsert_mailboxes(
            "acc_1",
            &[
                Mailbox {
                    id: "mb_inbox".into(),
                    account_id: "acc_1".into(),
                    name: "Inbox".into(),
                    parent_id: None,
                    role: Some("inbox".into()),
                    sort_order: 0,
                    total_emails: 2,
                    unread_emails: 1,
                    total_threads: 1,
                    unread_threads: 1,
                },
                Mailbox {
                    id: "mb_archive".into(),
                    account_id: "acc_1".into(),
                    name: "Archive".into(),
                    parent_id: None,
                    role: Some("archive".into()),
                    sort_order: 1,
                    total_emails: 0,
                    unread_emails: 0,
                    total_threads: 0,
                    unread_threads: 0,
                },
            ],
        )
        .unwrap();
        db.upsert_messages_and_rebuild_threads(
            "acc_1",
            &[seed_message("m_real", false), seed_message("m_draft", true)],
        )
        .unwrap();

        let provider = Arc::new(RecordingProvider {
            mutations: Mutex::new(Vec::new()),
        });
        service.register_provider("acc_1", provider.clone()).await;

        let handler = build_mail_action_handler(service.clone());
        handler("mail:acc_1:thr_1", "mail:markRead");

        // Wait briefly for the spawned task to finish.
        for _ in 0..20 {
            if !provider.mutations.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        let recorded = provider.mutations.lock().unwrap().clone();
        assert_eq!(
            recorded,
            vec![(
                vec!["m_real".to_string()],
                MailMutation::MarkSeen { seen: true }
            )]
        );
        let detail = db.get_thread("acc_1", "thr_1").unwrap().unwrap();
        let real = detail.messages.iter().find(|m| m.id == "m_real").unwrap();
        assert!(real.is_seen);
    }
}
