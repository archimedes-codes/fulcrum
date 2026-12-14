//! Fastmail OAuth2: RFC 8414 discovery, RFC 7591 dynamic client registration,
//! RFC 8707 resource indicators, PKCE S256 over a loopback `OAuthCallbackServer`,
//! and a single-flight refreshing `TokenSource`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use super::callback::OAuthCallbackServer;
use super::secret_store::{SecretStore, StoredCredential};
use super::TokenSource;
use crate::mail::error::MailError;
use crate::mail::types::AuthKind;

pub const FASTMAIL_DISCOVERY_URL: &str =
    "https://api.fastmail.com/.well-known/oauth-authorization-server";
pub const FASTMAIL_OAUTH_SCOPE: &str = "urn:ietf:params:oauth:scope:mail offline_access";
pub const FASTMAIL_JMAP_RESOURCE: &str = "https://api.fastmail.com/jmap/session";
/// Refresh proactively when the access token expires within this window.
const REFRESH_SKEW_MS: i64 = 120_000;
const HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const HTTP_REQUEST_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct OAuthServerMetadata {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    #[serde(default)]
    pub registration_endpoint: Option<String>,
    #[serde(default)]
    pub revocation_endpoint: Option<String>,
    #[serde(default)]
    pub protected_resources: Vec<String>,
}

impl OAuthServerMetadata {
    /// Selects the RFC 8707 JMAP resource URI from discovery metadata,
    /// falling back to [`FASTMAIL_JMAP_RESOURCE`].
    pub fn jmap_resource(&self) -> String {
        self.protected_resources
            .iter()
            .find(|r| r.contains("/jmap/session"))
            .cloned()
            .unwrap_or_else(|| FASTMAIL_JMAP_RESOURCE.to_string())
    }
}

fn net<E: std::fmt::Display>(e: E) -> MailError {
    MailError::Network(e.to_string())
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A client that never follows redirects (tokens must not be replayed) and
/// bounds connect + total request time.
pub fn no_redirect_client() -> Result<reqwest::Client, MailError> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(HTTP_CONNECT_TIMEOUT)
        .timeout(HTTP_REQUEST_TIMEOUT)
        .build()
        .map_err(net)
}

/// A client for long-lived JMAP SSE streams: no redirects, bounded connect
/// timeout, and no total request timeout (read idleness is enforced per chunk).
pub fn sse_client() -> Result<reqwest::Client, MailError> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(HTTP_CONNECT_TIMEOUT)
        .build()
        .map_err(net)
}

pub(crate) fn require_https(url: &str) -> Result<(), MailError> {
    let parsed = url::Url::parse(url).map_err(|e| MailError::InvalidInput(e.to_string()))?;
    if parsed.scheme() == "https" {
        return Ok(());
    }
    #[cfg(test)]
    if parsed.scheme() == "http" && matches!(parsed.host_str(), Some("127.0.0.1" | "localhost")) {
        return Ok(());
    }
    Err(MailError::InvalidInput(format!(
        "endpoint must be https: {url}"
    )))
}

pub async fn discover_oauth_metadata(
    client: &reqwest::Client,
    discovery_url: &str,
) -> Result<OAuthServerMetadata, MailError> {
    require_https(discovery_url)?;
    let resp = client.get(discovery_url).send().await.map_err(net)?;
    if !resp.status().is_success() {
        return Err(MailError::Network(format!(
            "OAuth discovery failed: HTTP {}",
            resp.status()
        )));
    }
    let meta: OAuthServerMetadata = resp
        .json()
        .await
        .map_err(|e| MailError::Protocol(format!("bad discovery document: {e}")))?;
    require_https(&meta.authorization_endpoint)?;
    require_https(&meta.token_endpoint)?;
    if let Some(rev) = &meta.revocation_endpoint {
        require_https(rev)?;
    }
    Ok(meta)
}

#[derive(Deserialize)]
struct RegistrationResponse {
    client_id: String,
}

pub async fn register_dynamic_client(
    client: &reqwest::Client,
    registration_endpoint: &str,
    redirect_uri: &str,
) -> Result<String, MailError> {
    require_https(registration_endpoint)?;
    let body = serde_json::json!({
        "client_name": "Fulcrum",
        "software_id": "com.fulcrum.desktop",
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
        "scope": FASTMAIL_OAUTH_SCOPE,
    });
    let resp = client
        .post(registration_endpoint)
        .json(&body)
        .send()
        .await
        .map_err(net)?;
    if !resp.status().is_success() {
        return Err(MailError::Network(format!(
            "client registration failed: HTTP {}",
            resp.status()
        )));
    }
    let reg: RegistrationResponse = resp
        .json()
        .await
        .map_err(|e| MailError::Protocol(format!("bad registration response: {e}")))?;
    Ok(reg.client_id)
}

/// `(code_verifier, S256 code_challenge)`.
pub fn generate_pkce() -> (String, String) {
    let verifier = random_token(32);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

pub fn generate_state() -> String {
    random_token(16)
}

fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
}

#[derive(Deserialize)]
struct OAuthErrorBody {
    #[serde(default)]
    error: String,
    #[serde(default)]
    temporary: bool,
}

async fn token_request(
    client: &reqwest::Client,
    endpoint: &str,
    form: &[(&str, &str)],
) -> Result<TokenResponse, MailError> {
    require_https(endpoint)?;
    let resp = client.post(endpoint).form(form).send().await.map_err(net)?;
    let status = resp.status();
    if status.is_success() {
        return resp
            .json()
            .await
            .map_err(|e| MailError::Protocol(format!("bad token response: {e}")));
    }
    let text = resp.text().await.unwrap_or_default();
    if status == reqwest::StatusCode::BAD_REQUEST || status == reqwest::StatusCode::UNAUTHORIZED {
        if let Ok(body) = serde_json::from_str::<OAuthErrorBody>(&text) {
            if body.error == "invalid_grant" {
                return Err(if body.temporary {
                    MailError::TemporaryAuthLocked("Fastmail temporarily locked the grant".into())
                } else {
                    MailError::AuthRequired("refresh token rejected (invalid_grant)".into())
                });
            }
        }
        return Err(MailError::AuthRequired(format!(
            "token endpoint rejected request: HTTP {status}"
        )));
    }
    Err(MailError::Network(format!("token endpoint: HTTP {status}")))
}

pub async fn run_fastmail_oauth_flow(
    client: &reqwest::Client,
    discovery_url: &str,
    open_browser: impl Fn(&str) + Send + Sync,
    cancel: CancellationToken,
    timeout: Duration,
) -> Result<StoredCredential, MailError> {
    // THE CANCEL GATE, and it is at the TOP because `cancel` is otherwise consulted
    // exactly ONCE, in `callback.wait` below — which is AFTER discovery, dynamic
    // client registration and PKCE. A pre-cancelled token therefore changed nothing:
    // the flow still spent real HTTP against a REAL discovery host, still registered a
    // REAL OAuth client, and still reached `open_browser`.
    //
    // MEASURED, not inferred, with the gate deleted and the production opener
    // instrumented: `commands::mail::accounts`'s
    // `connect_validation_disconnect_and_sync_errors_inner` — a UNIT test — fired
    // `open_browser` with a live `https://api.fastmail.com/oauth/authorize?...` URL
    // carrying a `client_id` Fastmail had just issued it. With the gate the same call
    // returns in ~0.01 s and touches no socket; without it the leg takes seconds and
    // opens a tab. (It does NOT hang for `OAUTH_FLOW_TIMEOUT`: `callback.wait` also
    // sees the cancelled token, so the wait ends at once — the tab is the damage, not
    // the stall.)
    //
    // Checked before ANY I/O so "cancelled" means cancelled: no round-trip, no
    // registration, and above all no tab.
    if cancel.is_cancelled() {
        return Err(MailError::Cancelled);
    }
    let meta = discover_oauth_metadata(client, discovery_url).await?;
    let registration = meta
        .registration_endpoint
        .as_deref()
        .ok_or_else(|| MailError::Protocol("server offers no dynamic registration".into()))?;
    let resource = meta.jmap_resource();
    let callback = OAuthCallbackServer::bind().await?;
    let redirect_uri = callback.redirect_uri().to_string();
    // RFC 8252 §7.3: register the port-agnostic loopback redirect.
    let client_id =
        register_dynamic_client(client, registration, "http://127.0.0.1/callback").await?;
    let (verifier, challenge) = generate_pkce();
    let state = generate_state();
    let mut auth_url = url::Url::parse(&meta.authorization_endpoint)
        .map_err(|e| MailError::Protocol(format!("bad authorization endpoint: {e}")))?;
    auth_url
        .query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", &client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("scope", FASTMAIL_OAUTH_SCOPE)
        .append_pair("resource", &resource)
        .append_pair("state", &state)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    open_browser(auth_url.as_str());
    let result = callback
        .wait(&state, Some(&meta.issuer), timeout, &cancel)
        .await?;
    let tokens = token_request(
        client,
        &meta.token_endpoint,
        &[
            ("grant_type", "authorization_code"),
            ("code", &result.code),
            ("code_verifier", &verifier),
            ("client_id", &client_id),
            ("redirect_uri", &redirect_uri),
            ("resource", &resource),
        ],
    )
    .await?;
    Ok(StoredCredential {
        auth_kind: AuthKind::OAuth,
        access_token: tokens.access_token,
        refresh_token: tokens.refresh_token,
        expires_at_ms: tokens
            .expires_in
            .map(|s| now_ms().saturating_add(s.saturating_mul(1000))),
        client_id: Some(client_id),
        token_endpoint: Some(meta.token_endpoint),
        revocation_endpoint: meta.revocation_endpoint,
        resource: Some(resource),
    })
}

/// Refreshing OAuth token source; refreshes are serialized (single-flight) so
/// a rotated refresh token is never spent twice.
pub struct FastmailOAuthTokenSource {
    account_id: String,
    store: Arc<dyn SecretStore>,
    client: reqwest::Client,
    refresh_lock: Mutex<()>,
    revoked: AtomicBool,
}

impl FastmailOAuthTokenSource {
    pub fn new(
        account_id: impl Into<String>,
        store: Arc<dyn SecretStore>,
        client: reqwest::Client,
    ) -> Self {
        Self {
            account_id: account_id.into(),
            store,
            client,
            refresh_lock: Mutex::new(()),
            revoked: AtomicBool::new(false),
        }
    }

    fn load(&self) -> Result<StoredCredential, MailError> {
        if self.revoked.load(Ordering::SeqCst) {
            return Err(MailError::AuthRequired(
                "credential has been revoked".into(),
            ));
        }
        self.store
            .get(&self.account_id)?
            .ok_or_else(|| MailError::AuthRequired("no stored credential".into()))
    }

    fn is_fresh(cred: &StoredCredential) -> bool {
        match cred.expires_at_ms {
            Some(at) => at - now_ms() > REFRESH_SKEW_MS,
            None => true,
        }
    }

    /// `stale` is the access token the caller found unusable; if another task
    /// already replaced it while we waited for the lock, reuse that result.
    async fn refresh(&self, stale: &str) -> Result<String, MailError> {
        let _guard = self.refresh_lock.lock().await;
        if self.revoked.load(Ordering::SeqCst) {
            return Err(MailError::AuthRequired(
                "credential has been revoked".into(),
            ));
        }
        let mut cred = self.load()?;
        if cred.access_token != stale && Self::is_fresh(&cred) {
            return Ok(cred.access_token);
        }
        let (Some(refresh), Some(endpoint), Some(client_id)) = (
            cred.refresh_token.clone(),
            cred.token_endpoint.clone(),
            cred.client_id.clone(),
        ) else {
            return Err(MailError::AuthRequired("no refresh token stored".into()));
        };
        let resource = cred
            .resource
            .as_deref()
            .unwrap_or(FASTMAIL_JMAP_RESOURCE)
            .to_string();
        let tokens = token_request(
            &self.client,
            &endpoint,
            &[
                ("grant_type", "refresh_token"),
                ("refresh_token", &refresh),
                ("client_id", &client_id),
                ("resource", &resource),
            ],
        )
        .await?;
        if self.revoked.load(Ordering::SeqCst) {
            return Err(MailError::AuthRequired(
                "credential has been revoked".into(),
            ));
        }
        cred.access_token = tokens.access_token;
        if let Some(rotated) = tokens.refresh_token {
            cred.refresh_token = Some(rotated);
        }
        cred.expires_at_ms = tokens
            .expires_in
            .map(|s| now_ms().saturating_add(s.saturating_mul(1000)));
        if cred.resource.is_none() {
            cred.resource = Some(resource);
        }
        // Persist (incl. any rotated refresh token) BEFORE handing out the token.
        self.store.set(&self.account_id, &cred)?;
        Ok(cred.access_token)
    }
}

#[async_trait]
impl TokenSource for FastmailOAuthTokenSource {
    async fn access_token(&self) -> Result<String, MailError> {
        let cred = self.load()?;
        if Self::is_fresh(&cred) {
            return Ok(cred.access_token);
        }
        self.refresh(&cred.access_token).await
    }

    async fn force_refresh(&self, rejected_token: &str) -> Result<String, MailError> {
        if self.revoked.load(Ordering::SeqCst) {
            return Err(MailError::AuthRequired(
                "credential has been revoked".into(),
            ));
        }
        self.refresh(rejected_token).await
    }

    async fn revoke(&self) -> Result<(), MailError> {
        self.revoked.store(true, Ordering::SeqCst);
        let _guard = self.refresh_lock.lock().await;
        if let Ok(Some(cred)) = self.store.get(&self.account_id) {
            if let (Some(endpoint), Some(client_id)) = (&cred.revocation_endpoint, &cred.client_id)
            {
                if require_https(endpoint).is_ok() {
                    let token = cred.refresh_token.as_deref().unwrap_or(&cred.access_token);
                    // Best effort: a failed revocation must not block local sign-out.
                    let _ = self
                        .client
                        .post(endpoint)
                        .form(&[("token", token), ("client_id", client_id.as_str())])
                        .send()
                        .await;
                }
            }
        }
        self.store.delete(&self.account_id)
    }
}
