//! Thin custom JMAP (RFC 8620/8621) client and the Fastmail `MailProvider`.

use std::sync::Arc;

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use tokio_util::sync::CancellationToken;

use crate::mail::auth::fastmail::sse_client;
use crate::mail::auth::TokenSource;
use crate::mail::error::MailError;
use crate::mail::provider::{ChangeSignal, MailProvider, SyncChangesOutcome, SyncDelta};
use crate::mail::types::{
    DiscoveredAccount, DraftInput, MailMutation, MailSearchSort, Mailbox, ProviderCapabilities,
    RawMailMessage, SavedDraft, SearchHit,
};

pub mod client;
#[cfg(test)]
mod mock_server;
mod mutate;
mod parse;
pub mod sse;
mod sync;

pub use client::{JmapClient, JmapSession};
pub use sse::spawn_jmap_sse_stream;
pub(crate) use sync::MAX_INBOX_BOOTSTRAP_THREADS;

/// Default Fastmail session discovery URL.
pub const FASTMAIL_SESSION_URL: &str = "https://api.fastmail.com/.well-known/jmap";

pub struct JmapProvider {
    client: JmapClient,
}

impl JmapProvider {
    /// Discover the session and bind to the account.
    pub async fn connect(
        local_account_id: impl Into<String>,
        http: reqwest::Client,
        tokens: Arc<dyn TokenSource>,
        session_url: &str,
    ) -> Result<Self, MailError> {
        Ok(Self {
            client: JmapClient::connect(local_account_id, http, tokens, session_url).await?,
        })
    }
}

#[async_trait]
impl MailProvider for JmapProvider {
    fn capabilities(&self) -> ProviderCapabilities {
        let has_submission = self.client.session.supports_submission();
        ProviderCapabilities {
            server_threads: true,
            delta_sync: true,
            push_events: true,
            search_snippets: true,
            identities: has_submission,
            can_submit: has_submission,
            batch_mutations: true,
        }
    }

    async fn discover(&self) -> Result<DiscoveredAccount, MailError> {
        let identities = if self.client.session.supports_submission() {
            self.client.identities().await?
        } else {
            Vec::new()
        };
        let display_name = identities
            .first()
            .map(|i| i.name.clone())
            .filter(|n| !n.is_empty());
        Ok(DiscoveredAccount {
            jmap_account_id: self.client.account_id()?.to_string(),
            email: self.client.session.username.clone(),
            display_name,
            identities,
            capabilities: self.capabilities(),
        })
    }

    async fn sync_mailboxes(&self) -> Result<(String, Vec<Mailbox>), MailError> {
        self.client.mailbox_get().await
    }

    async fn bootstrap_sync(
        &self,
        since_ms: i64,
        max_threads: u32,
    ) -> Result<SyncDelta, MailError> {
        self.client.bootstrap_sync(since_ms, max_threads).await
    }

    async fn sync_changes(
        &self,
        mailbox_state: &str,
        thread_state: &str,
        email_state: &str,
    ) -> Result<SyncChangesOutcome, MailError> {
        self.client
            .sync_changes(mailbox_state, thread_state, email_state)
            .await
    }

    async fn fetch_thread(&self, thread_id: &str) -> Result<Vec<RawMailMessage>, MailError> {
        self.client.fetch_thread(thread_id).await
    }

    async fn fetch_emails(&self, ids: &[String]) -> Result<Vec<RawMailMessage>, MailError> {
        self.client.fetch_emails(ids).await
    }

    async fn search(
        &self,
        query: &str,
        mailbox_id: Option<&str>,
        sort: MailSearchSort,
        limit: u32,
    ) -> Result<Vec<SearchHit>, MailError> {
        self.client.search(query, mailbox_id, sort, limit).await
    }

    async fn apply_mutations(
        &self,
        email_ids: &[String],
        mutation: &MailMutation,
    ) -> Result<(), MailError> {
        self.client.apply_mutations(email_ids, mutation).await
    }

    async fn save_draft(&self, draft: &DraftInput) -> Result<SavedDraft, MailError> {
        self.client.save_draft(draft).await
    }

    async fn delete_draft(&self, email_id: &str) -> Result<(), MailError> {
        self.client.delete_draft(email_id).await
    }

    async fn submit_draft(
        &self,
        draft_email_id: &str,
        identity_id: &str,
    ) -> Result<String, MailError> {
        self.client.submit_draft(draft_email_id, identity_id).await
    }

    async fn upload_blob(&self, mime_type: &str, bytes: Vec<u8>) -> Result<String, MailError> {
        self.client.upload_blob(mime_type, bytes).await
    }

    async fn download_blob(&self, blob_id: &str, name: &str) -> Result<Vec<u8>, MailError> {
        self.client.download_blob(blob_id, name).await
    }

    async fn subscribe_changes(
        &self,
        cancel: CancellationToken,
    ) -> Result<Option<BoxStream<'static, ChangeSignal>>, MailError> {
        let c = &self.client;
        Ok(Some(spawn_jmap_sse_stream(
            c.session.event_source_url.clone(),
            c.local_account_id.clone(),
            c.tokens.clone(),
            sse_client()?,
            cancel,
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::client::test_support::{api_ok, session_json, FakeTokens};
    use super::*;
    use crate::mail::auth::fastmail::no_redirect_client;
    use serde_json::json;
    use wiremock::matchers::{body_string_contains, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn jmap_provider_discovers_and_lists_mailboxes_via_trait() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/.well-known/jmap"))
            .respond_with(ResponseTemplate::new(200).set_body_json(session_json(&server.uri())))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api"))
            .and(body_string_contains("urn:ietf:params:jmap:submission"))
            .and(body_string_contains("Identity/get"))
            .respond_with(api_ok(json!([
                ["Identity/get", {"list": [{"id": "id1", "name": "Alice", "email": "me@example.com"}]}, "c0"]
            ])))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api"))
            .and(body_string_contains("Mailbox/get"))
            .respond_with(api_ok(json!([
                ["Mailbox/get", {"state": "m1", "list": [{"id": "mb1", "name": "Inbox", "role": "inbox"}]}, "c0"]
            ])))
            .mount(&server)
            .await;

        let provider: Box<dyn MailProvider> = Box::new(
            JmapProvider::connect(
                "acc",
                no_redirect_client().unwrap(),
                FakeTokens::new(),
                &format!("{}/.well-known/jmap", server.uri()),
            )
            .await
            .unwrap(),
        );
        let caps = provider.capabilities();
        assert!(caps.server_threads && caps.delta_sync && caps.push_events && caps.can_submit);

        let discovered = provider.discover().await.unwrap();
        assert_eq!(discovered.jmap_account_id, "u1");
        assert_eq!(discovered.email, "me@example.com");
        assert_eq!(discovered.display_name.as_deref(), Some("Alice"));
        assert_eq!(discovered.identities.len(), 1);

        let (state, mailboxes) = provider.sync_mailboxes().await.unwrap();
        assert_eq!(state, "m1");
        assert_eq!(mailboxes.len(), 1);
        assert_eq!(mailboxes[0].role.as_deref(), Some("inbox"));
    }

    #[tokio::test]
    async fn jmap_provider_without_submission_capability_disables_submit_and_identities() {
        let server = MockServer::start().await;
        let mut ro_session = session_json(&server.uri());
        ro_session["capabilities"]
            .as_object_mut()
            .unwrap()
            .remove(client::SUBMISSION);
        ro_session["primaryAccounts"]
            .as_object_mut()
            .unwrap()
            .remove(client::SUBMISSION);
        Mock::given(method("GET"))
            .and(path("/ro-session"))
            .respond_with(ResponseTemplate::new(200).set_body_json(ro_session))
            .mount(&server)
            .await;

        let provider = JmapProvider::connect(
            "acc",
            no_redirect_client().unwrap(),
            FakeTokens::new(),
            &format!("{}/ro-session", server.uri()),
        )
        .await
        .unwrap();
        let caps = provider.capabilities();
        assert!(!caps.can_submit);
        assert!(!caps.identities);
        let discovered = provider.discover().await.unwrap();
        assert!(discovered.identities.is_empty());
        assert!(matches!(
            provider.submit_draft("d1", "id1").await,
            Err(MailError::Protocol(_))
        ));
    }
}
