//! The MCP streamable-HTTP transport client (ADR 0018): one JSON-RPC 2.0
//! request per `POST` to the server `url`; the response is EITHER a JSON
//! object OR a `text/event-stream` SSE stream (`event:` / `data:` lines —
//! a `message` event carries the JSON-RPC response; a `ping` event is
//! ignored); a `Mcp-Session-Id` response header is stored + resent on
//! every subsequent request; `initialize` → `notifications/initialized`;
//! `tools/list`; `tools/call`.
//!
//! The request bound is IDLE-based (the `provider.rs` discipline): a
//! generous `connect_timeout` + a `read_timeout` (the time BETWEEN bytes —
//! a stalled provider ERRORS, a healthy slow stream that dribbles bytes
//! keeps flowing). Every operation races the TURN `CancellationToken`.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::types::{extract_tool_call_result, AuthSpec, HttpDef, ToolCallResult, ToolInfo};

const PROTOCOL_VERSION: &str = "2025-06-18";

/// A token provider for an OAuth server (the Task 5 seam — a closure that
/// returns the current valid token, if any; `None` = no token yet, so the
/// request goes out unauthenticated and a 401 → `needs-auth`).
pub type TokenProvider = Box<dyn Fn() -> Option<String> + Send + Sync>;

/// A REFRESH seam: run the `refresh_token` grant for this server and hand back
/// the rotated token, or `None` when there is nothing to refresh with.
///
/// WHY THE PROVIDER ALONE COULD NOT DO THIS. `usable_token_provider` decides
/// whether a refresh is needed ONCE, while building the `TokenProvider`
/// closure, and the closure it returns captures the resolved token BY VALUE
/// (`Some(Box::new(move || Some(token.clone())))`). So a provider is a
/// snapshot: re-reading it after a mid-session 401 returns the SAME expired
/// string, and replaying the request sends an identical, still-rejected
/// request. That is exactly the case a 401 retry exists for, which is why this
/// seam exists separately — the refresh decision has to be re-runnable.
///
/// # Why this is ASYNC, and why that is not a style choice
///
/// `oauth::refresh` awaits, so a sync seam would have to bridge the await — and
/// the only bridge available from inside a Tokio worker is `block_on`, which
/// PANICS there. Measured, not assumed: `Builder::new_current_thread().build()`
/// inside a spawned task on a multi-thread runtime dies with
///
/// ```text
/// Cannot start a runtime from within a runtime. This happens because a function
/// (like `block_on`) attempted to block the current thread while the thread is
/// being used to drive asynchronous tasks.
/// ```
///
/// so a sync seam would have turned every mid-session 401 into a panic instead
/// of a refresh. An earlier revision of this commit shipped exactly that.
///
/// The seam is therefore an `async fn` on a boxed future, and the caller AWAITS
/// it — `send_request_with_refresh` is already async, so nothing is blocked and
/// no second runtime is ever constructed.
///
/// `None` is the honest "cannot refresh": no refresh token stored, or the
/// ADR 0015 public-client guard (no `client_secret`) — both decided inside
/// `oauth::refresh`, which this must NOT duplicate.
pub type TokenRefresher = Box<
    dyn Fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send>>
        + Send
        + Sync,
>;

/// The `needs-auth` marker: what an OAuth server's 401 maps to, and what
/// `manager::ensure_connected` matches on to set `McpState::NeedsAuth`.
///
/// A constant because it is now COMPARED against in two places (the manager's
/// `Err(e) if e == "needs-auth"` arm and this module's retry), and a bare
/// literal in each would let one of them drift into a silent no-op — a retry
/// that never fires is indistinguishable from no retry at all.
pub const NEEDS_AUTH: &str = "needs-auth";

/// A connected streamable-HTTP MCP server.
///
/// Shareable (`Sync`, held behind an `Arc` by the manager): every receiver is
/// `&self`, and the only mutated state is interior — `next_id` (atomic) and
/// `session_id` (a lock, held only to read or write the id itself).
pub struct HttpClient {
    client: reqwest::Client,
    url: String,
    /// The `Mcp-Session-Id` (set by the server's `initialize` response —
    /// resent on every subsequent request). Behind a lock because a `&self`
    /// request path must WRITE it (the server first returns it on
    /// `initialize`); a concurrent call's update serializes against the read
    /// that decides this call's header.
    session_id: tokio::sync::Mutex<Option<String>>,
    /// The static `Authorization` header (a `Bearer` token / env-resolved
    /// token; `None` for an OAuth server — its token comes from the
    /// `get_token` provider per request).
    auth_header: Option<String>,
    /// An OAuth server's token provider (the Task 5 seam; `None` for a
    /// non-OAuth server).
    get_token: Option<TokenProvider>,
    /// The REFRESH seam (an OAuth server only; `None` when the server cannot be
    /// refreshed). See [`TokenRefresher`] for why a re-read of `get_token` is
    /// not enough: that closure is a snapshot taken while the connection was
    /// built, so it keeps returning the expired token that just earned the 401.
    refresh_token: Option<TokenRefresher>,
    /// An OAuth server (a 401 → the special `needs-auth` error, NOT a
    /// generic HTTP error).
    is_oauth: bool,
    /// The static (non-auth) headers (the `def.headers` — sent with every
    /// request).
    static_headers: BTreeMap<String, String>,
    next_id: std::sync::atomic::AtomicU64,
}

/// Build the `reqwest` client (the `provider.rs` IDLE-based bounds: a
/// generous `connect_timeout` + a `read_timeout` = the time BETWEEN bytes
/// on the body — a stalled server ERRORS `Retryable`-style, a healthy slow
/// stream that dribbles bytes keeps flowing).
fn build_client(read_timeout: Duration) -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .read_timeout(read_timeout)
        .build()
        .expect("the reqwest client builds")
}

impl HttpClient {
    /// Connect: the `initialize` handshake (with `timeout`, raced against
    /// `cancel`), then `notifications/initialized` (no response expected).
    /// A 401 on an OAuth server → the special `needs-auth` error (the
    /// manager marks the server `NeedsAuth`; the `authenticate` action,
    /// Task 5, is how the token is obtained).
    pub async fn connect(
        def: &HttpDef,
        timeout: Duration,
        cancel: &CancellationToken,
        get_token: Option<TokenProvider>,
    ) -> Result<Self, String> {
        // The static `Authorization` header: a `Bearer` token (literal or
        // env-resolved — a missing / empty env var is a connect error);
        // `None` for an OAuth server (its token comes from `get_token`).
        let auth_header = match &def.auth {
            AuthSpec::None => None,
            AuthSpec::Bearer { token, env_var } => {
                let t = token
                    .clone()
                    .or_else(|| env_var.as_ref().and_then(|v| std::env::var(v).ok()));
                match t {
                    Some(t) if !t.is_empty() => Some(format!("Bearer {t}")),
                    _ => {
                        if env_var.is_some() {
                            return Err(format!(
                                "the {} env var is not set (a Bearer token is required)",
                                env_var.as_deref().unwrap_or_default()
                            ));
                        }
                        None
                    }
                }
            }
            AuthSpec::OAuth { .. } => None,
        };
        let client = build_client(timeout);
        let http = HttpClient {
            client,
            url: def.url.clone(),
            session_id: tokio::sync::Mutex::new(None),
            auth_header,
            get_token,
            refresh_token: None,
            is_oauth: matches!(def.auth, AuthSpec::OAuth { .. }),
            static_headers: def.headers.clone(),
            next_id: std::sync::atomic::AtomicU64::new(1),
        };
        // The `initialize` handshake (a 401 on an OAuth server is the
        // special `needs-auth` error — see `send_request`).
        http.send_request(
            "initialize",
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": { "name": "archimedes", "version": env!("CARGO_PKG_VERSION") },
            }),
            cancel,
        )
        .await?;
        // `notifications/initialized` (NO response expected — best-effort;
        // a 4xx/5xx here is not fatal — the server may already be ready).
        let _ = http.send_notification("notifications/initialized").await;
        Ok(http)
    }

    /// Attach the refresh seam (an OAuth server's only way to recover from a
    /// mid-session 401 — see [`TokenRefresher`]).
    ///
    /// A setter rather than a fifth `connect` parameter for the same reason the
    /// module's other seams are optional: the handshake needs only the provider,
    /// and a caller that has no refresh capability (a test, a non-OAuth server)
    /// simply never calls this, leaving the retry to fall back to `needs-auth`.
    pub fn with_token_refresher(&mut self, refresh: TokenRefresher) -> &mut Self {
        self.refresh_token = Some(refresh);
        self
    }

    /// `send_request` with ONE refresh-and-replay on a 401, which is what a
    /// SHORT-LIVED access token needs.
    ///
    /// WHY THIS EXISTS. The token is captured when the connection is built, so a
    /// request that outlives the token's TTL is answered 401 — and the old shape
    /// returned `needs-auth` there, sending a person back through a browser flow
    /// every few minutes on a server whose tokens live 300 s, with a valid refresh
    /// token already in the store. `needs-auth` is still the answer when there is
    /// nothing to refresh WITH; it is simply no longer the answer to "your token
    /// expired mid-session".
    ///
    /// THE REFRESH IS A GRANT, NOT A RE-READ. Re-reading `get_token` and replaying
    /// looks like a fix and is not: that closure captures the resolved token by
    /// value while the connection is built, so the replay sends the SAME expired
    /// token and is rejected identically. This calls [`TokenRefresher`], which
    /// re-runs the expiry check and the `refresh_token` grant, and replays with
    /// the ROTATED token.
    ///
    /// BOUNDED TO ONE ATTEMPT, deliberately. A server that keeps answering 401 has
    /// either revoked the client or is rejecting the credential for a reason a
    /// refresh cannot fix, and replaying in a loop would hammer an auth server
    /// with a grant it will keep refusing. One retry, then `needs-auth`, which is
    /// the honest "go authenticate" signal the manager already maps to
    /// `McpState::NeedsAuth`.
    ///
    /// NOT APPLIED TO THE HANDSHAKE. `connect`'s `initialize` is where a first-ever
    /// unauthenticated call is supposed to produce `needs-auth` — retrying there
    /// would turn "you have never authorized this server" into a wasted grant.
    /// The retry is for requests that SUCCEEDED once and then lost their token.
    async fn send_request_with_refresh(
        &self,
        method: &str,
        params: Value,
        cancel: &CancellationToken,
    ) -> Result<Value, String> {
        match self.send_request(method, params.clone(), cancel).await {
            Err(e) if e == NEEDS_AUTH && self.is_oauth => {
                // Run the grant FIRST. Without a refresher there is nothing to
                // replay with, so the original `needs-auth` stands.
                let Some(refresher) = &self.refresh_token else {
                    return Err(e);
                };
                // AWAITED, never blocked: the seam is an async fn precisely so
                // this cannot become a nested-runtime panic (see
                // [`TokenRefresher`]).
                let Some(rotated) = refresher().await else {
                    return Err(NEEDS_AUTH.to_string());
                };
                // Replay under the ROTATED token. `send_request` reads the
                // provider per request, so the rotated value has to be visible to
                // it: hand the request its own provider rather than mutating
                // shared state a concurrent call is also reading.
                self.send_request_with_token(method, params, &rotated, cancel)
                    .await
            }
            other => other,
        }
    }

    /// One JSON-RPC request (a `POST` with the request body; the response
    /// is a JSON object OR an SSE stream — `read_sse_response` handles the
    /// latter): `Ok(result)` / `Err` (a JSON-RPC `error`, a 401 →
    /// `needs-auth` (OAuth) / HTTP error, a timeout, a cancel).
    ///
    /// CONCURRENT-SAFE: `&self` — the shared state is `next_id` (atomic) and
    /// `session_id`, and the `session_id` lock is held ONLY to read or write
    /// the id itself (never across the `send` / body awaits), so a concurrent
    /// call's `session_id` update simply serializes against this call's read.
    /// The response is matched by this request's own `id`, so no per-call
    /// interleaving hazard exists.
    async fn send_request(
        &self,
        method: &str,
        params: Value,
        cancel: &CancellationToken,
    ) -> Result<Value, String> {
        self.send_request_inner(method, params, None, cancel).await
    }

    /// [`Self::send_request`] with an EXPLICIT token for this one request — the
    /// replay path. `override_token` is `Some` only for the retry, so the shared
    /// provider is never mutated: a concurrent call reads the same `get_token`
    /// and must not see this request's rotated value, and this request must not
    /// have to wait for anyone.
    async fn send_request_with_token(
        &self,
        method: &str,
        params: Value,
        token: &str,
        cancel: &CancellationToken,
    ) -> Result<Value, String> {
        self.send_request_inner(method, params, Some(token.to_string()), cancel)
            .await
    }

    /// The one implementation. `override_token` `Some` = send exactly this as the
    /// `Authorization` value (prefixed by [`Self::authorization_value`], so the
    /// scheme rule stays in one place); `None` = consult the provider.
    async fn send_request_inner(
        &self,
        method: &str,
        params: Value,
        override_token: Option<String>,
        cancel: &CancellationToken,
    ) -> Result<Value, String> {
        let id = self
            .next_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let body = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let mut req = self.client.post(&self.url);
        req = req.header("Content-Type", "application/json");
        req = req.header("Accept", "application/json, text/event-stream");
        {
            // The lock is released before the request is sent (the header is
            // an owned clone by then).
            let session = self.session_id.lock().await;
            if let Some(sid) = session.as_ref() {
                req = req.header("Mcp-Session-Id", sid);
            }
        }
        // The `Authorization` header: the static `Bearer` token, else (an
        // OAuth server) the current token from the provider (the Task 5
        // seam — `None` = unauthenticated → a 401 → `needs-auth`).
        let auth = match override_token {
            // The retry's rotated token. The static header still wins, matching
            // the provider path's precedence.
            Some(t) => self.auth_header.clone().or(Some(t)),
            None => self
                .auth_header
                .clone()
                .or_else(|| self.get_token.as_ref().and_then(|f| f())),
        };
        if let Some(a) = Self::authorization_value(&auth) {
            req = req.header("Authorization", a);
        }
        for (k, v) in self.static_headers.iter() {
            req = req.header(k.as_str(), v.as_str());
        }
        let resp = tokio::select! {
            r = req.json(&body).send() => r,
            _ = cancel.cancelled() => return Err("cancelled".to_string()),
        }
        .map_err(|e| e.to_string())?;
        // The `Mcp-Session-Id` response header (stored + resent on every
        // subsequent request). The clone takes the value OUT of the header map
        // so the `session_id` lock is never held across an await.
        let sid = resp
            .headers()
            .get("Mcp-Session-Id")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        if let Some(sid) = sid {
            *self.session_id.lock().await = Some(sid);
        }
        let status = resp.status();
        if status.as_u16() == 401 {
            if self.is_oauth {
                // The special `needs-auth` marker (the manager marks the
                // server `NeedsAuth`; `authenticate`, Task 5, is the fix).
                return Err("needs-auth".to_string());
            }
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("HTTP 401: {text}"));
        }
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("HTTP {status}: {text}"));
        }
        let ct = resp
            .headers()
            .get("Content-Type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        if ct.contains("text/event-stream") {
            // An SSE stream: read until a `message` event whose `data` is a
            // JSON-RPC response for this `id`.
            return self.read_sse_response(resp, id, cancel).await;
        }
        // A JSON response.
        let v: Value = resp.json().await.map_err(|e| e.to_string())?;
        Self::response_to_result(&v)
    }

    /// A JSON-RPC response (a `result` → `Ok(result)`; an `error` →
    /// `Err(error.message)`).
    fn response_to_result(v: &Value) -> Result<Value, String> {
        let Some(resp) = v.as_object() else {
            return Err("the response is not a JSON object".to_string());
        };
        if let Some(e) = resp.get("error").and_then(Value::as_object) {
            let code = e.get("code").and_then(Value::as_i64).unwrap_or(-1);
            let message = e.get("message").and_then(Value::as_str).unwrap_or_default();
            return Err(format!("{message} (code {code})"));
        }
        Ok(resp.get("result").cloned().unwrap_or(Value::Null))
    }

    /// Read the response body (a `text/event-stream` SSE stream — `event:` /
    /// `data:` lines; a `message` event carries the JSON-RPC response; a
    /// `ping` / other event is ignored) and return the JSON-RPC `result` for
    /// `id`. The body is read whole (`resp.bytes()` — bounded by the
    /// `read_timeout` / a `Content-Length`; a `ping`-only stream that never
    /// delivers the `message` event times out on the `read_timeout`). Raced
    /// against `cancel`.
    async fn read_sse_response(
        &self,
        resp: reqwest::Response,
        id: u64,
        cancel: &CancellationToken,
    ) -> Result<Value, String> {
        // Read the body (raced against `cancel`).
        let body = tokio::select! {
            b = resp.bytes() => b,
            _ = cancel.cancelled() => return Err("cancelled".to_string()),
        }
        .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&body);
        // Parse the SSE events (`event:` / `data:` lines; an empty line ends
        // an event).
        let mut event: Option<String> = None;
        let mut data: Vec<String> = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                // An empty line: the event is complete.
                let data_text = data.join("\n");
                data.clear();
                if event.as_deref() == Some("message") && !data_text.is_empty() {
                    if let Ok(v) = serde_json::from_str::<Value>(&data_text) {
                        if v.get("id").and_then(Value::as_u64) == Some(id) {
                            return Self::response_to_result(&v);
                        }
                    }
                }
                event = None;
            } else if let Some(rest) = line.strip_prefix("event:") {
                event = Some(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("data:") {
                data.push(rest.trim().to_string());
            }
        }
        // The stream ended without a `message` event for `id`.
        Err("the SSE stream ended before a response".to_string())
    }

    /// The `Authorization` header VALUE for one request: the scheme prefix,
    /// applied exactly once.
    ///
    /// THE BUG THIS EXISTS TO PREVENT, observed live against a real MCP server.
    /// `connect` builds the STATIC `AuthSpec::Bearer` header as
    /// `format!("Bearer {t}")`, but the OAuth `TokenProvider` closure yields a
    /// BARE token (`manager::usable_token_provider` closes over `stored.token`,
    /// a raw JWT) — and this helper did not exist, so both send paths attached
    /// it VERBATIM. Measured with one valid token against a spec-strict server:
    /// `Authorization: <token>` → `401 no bearer token`, `Bearer <token>` →
    /// `200 OK`, `Bearer Bearer <token>` → `401`. The OAuth flow itself
    /// COMPLETED (DCR, PKCE, callback and token exchange all succeeded and the
    /// token was stored) and every request after it still 401'd → `needs-auth`,
    /// so the user was asked to authenticate again forever. The stored
    /// credential was never wrong; the header was.
    ///
    /// WHY IT IS A FUNCTION AND NOT `format!` AT EACH SITE. `send_request` and
    /// `send_notification` each build this header independently, so the defect
    /// was in TWO places and a fix to either alone would have left the other
    /// sending a bare token. That same split is what produced the bug: one
    /// branch knew about the prefix and the other did not. Deriving it in one
    /// place is what keeps the two from drifting again — and it makes the
    /// doubling case impossible rather than merely untested.
    ///
    /// IDEMPOTENT ON PURPOSE. A token that ALREADY carries a scheme passes
    /// through unchanged, so a provider that hands over a formatted value cannot
    /// produce `Bearer Bearer <t>` — which a strict server rejects exactly as
    /// hard as the bare form. The comparison looks at the first
    /// SPACE-DELIMITED token only, so a token whose VALUE happens to contain the
    /// word "bearer" is not mistaken for a scheme.
    ///
    /// `None` and an empty value both mean "send no header at all": an empty
    /// `Authorization: ` is not a credential, and sending one is worse than
    /// sending nothing because it reads as an attempted authentication.
    fn authorization_value(auth: &Option<String>) -> Option<String> {
        let token = auth.as_deref()?;
        if token.trim().is_empty() {
            return None;
        }
        let has_scheme = token
            .split_whitespace()
            .next()
            .is_some_and(|first| first.eq_ignore_ascii_case("bearer"));
        if has_scheme {
            Some(token.to_string())
        } else {
            Some(format!("Bearer {token}"))
        }
    }

    /// A notification (NO `id` — no response expected; best-effort).
    pub async fn send_notification(&self, method: &str) -> Result<(), String> {
        let body = json!({ "jsonrpc": "2.0", "method": method });
        let mut req = self.client.post(&self.url);
        req = req.header("Content-Type", "application/json");
        req = req.header("Accept", "application/json, text/event-stream");
        {
            // The lock covers only the header read (released before the send).
            let session = self.session_id.lock().await;
            if let Some(sid) = session.as_ref() {
                req = req.header("Mcp-Session-Id", sid);
            }
        }
        if let Some(a) = Self::authorization_value(
            &self
                .auth_header
                .clone()
                .or_else(|| self.get_token.as_ref().and_then(|f| f())),
        ) {
            req = req.header("Authorization", a);
        }
        for (k, v) in self.static_headers.iter() {
            req = req.header(k.as_str(), v.as_str());
        }
        let _resp = req.json(&body).send().await.map_err(|e| e.to_string())?;
        // A 2xx/204/202 = success (a notification has no response body); a
        // 4xx/5xx is NOT fatal (best-effort).
        Ok(())
    }

    /// `tools/list` → the server's tools (name + description +
    /// `inputSchema`).
    pub async fn list_tools(&self, cancel: &CancellationToken) -> Result<Vec<ToolInfo>, String> {
        let result = self
            .send_request_with_refresh("tools/list", json!({}), cancel)
            .await?;
        Ok(result
            .get("tools")
            .and_then(Value::as_array)
            .map(|tools| {
                tools
                    .iter()
                    .filter_map(|t| {
                        Some(ToolInfo {
                            name: t.get("name")?.as_str()?.to_string(),
                            description: t
                                .get("description")
                                .and_then(Value::as_str)
                                .map(str::to_string),
                            input_schema: t.get("inputSchema").cloned().unwrap_or(Value::Null),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    /// `tools/call` → the normalized result (the `content[]` text joined +
    /// the non-text count + `isError`).
    pub async fn call_tool(
        &self,
        name: &str,
        args: &Value,
        cancel: &CancellationToken,
    ) -> Result<ToolCallResult, String> {
        let result = self
            .send_request_with_refresh(
                "tools/call",
                json!({ "name": name, "arguments": args }),
                cancel,
            )
            .await?;
        Ok(extract_tool_call_result(&result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Build a raw HTTP response (a status line + headers + a `Content-Length`
    /// + a body).
    fn http_response(status: &str, headers: &str, body: &str) -> String {
        format!(
            "{status}\r\n{headers}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
    }

    /// A raw HTTP server: reads the request (headers + body), applies the
    /// handler (raw request bytes → raw response bytes + whether to
    /// dribble the body in 50 ms chunks), and records the request headers
    /// (for the session-id test).
    /// The test server's handler (a raw request → a raw response + whether to
    /// dribble the body).
    type TestHandler = Box<dyn Fn(&str, &str) -> (String, bool) + Send>;

    /// Handle the requests on a connection (keep-alive — until the client
    /// closes it).
    async fn handle_connection(
        stream: &mut tokio::net::TcpStream,
        handler: &Mutex<TestHandler>,
        recorded: &Mutex<Vec<String>>,
    ) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut buf = [0u8; 8192];
        loop {
            let mut data = Vec::new();
            // Read the request headers (until `\r\n\r\n`).
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                let Ok(n) = stream.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return; // the client closed the connection.
                }
                data.extend_from_slice(&buf[..n]);
            }
            let header_end = data.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
            let headers = String::from_utf8_lossy(&data[..header_end + 4]).to_string();
            let content_length = headers
                .lines()
                .find_map(|l| {
                    l.to_lowercase()
                        .strip_prefix("content-length:")
                        .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                })
                .unwrap_or(0);
            let mut body = data[header_end + 4..].to_vec();
            while body.len() < content_length {
                let Ok(n) = stream.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    break;
                }
                body.extend_from_slice(&buf[..n]);
            }
            let body_str = String::from_utf8_lossy(&body).to_string();
            recorded.lock().unwrap().push(headers.clone());
            let (response, dribble) = handler.lock().unwrap()(&headers, &body_str);
            if dribble {
                // Dribble ONLY the body (the headers go out immediately — a
                // real SSE server sends the headers at once and then streams
                // the body). Split at the header/body boundary (`\r\n\r\n`).
                let bytes_all = response.as_bytes();
                let sep = bytes_all
                    .windows(4)
                    .position(|w| w == b"\r\n\r\n")
                    .unwrap_or(0);
                if stream.write_all(&bytes_all[..sep + 4]).await.is_err() {
                    return;
                }
                let bytes = bytes_all[sep + 4..].to_vec();
                let mut i = 0;
                while i < bytes.len() {
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                    let end = (i + 1).min(bytes.len());
                    if stream.write_all(&bytes[i..end]).await.is_err() {
                        return;
                    }
                    i = end;
                }
            } else if stream.write_all(response.as_bytes()).await.is_err() {
                return;
            }
        }
    }

    fn http_server(
        listener: tokio::net::TcpListener,
        handler: Arc<Mutex<TestHandler>>,
        recorded: Arc<Mutex<Vec<String>>>,
    ) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    return;
                };
                handle_connection(&mut stream, &handler, &recorded).await;
            }
        })
    }

    /// A `HttpDef` (a URL + an optional auth).
    fn http_def(url: &str, auth: AuthSpec) -> HttpDef {
        HttpDef {
            url: url.to_string(),
            headers: Default::default(),
            auth,
        }
    }

    fn cancel() -> CancellationToken {
        CancellationToken::new()
    }

    /// A canned `tools/list` / `tools/call` result (a `Value`).
    fn canned_result(method: &str, v: &Value) -> Value {
        match method {
            "initialize" => json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "serverInfo": { "name": "fake-http", "version": "0.1.0" }
            }),
            "tools/list" => json!({
                "tools": [{ "name": "echo", "description": "echo", "inputSchema": { "type": "object" } }]
            }),
            "tools/call" => {
                let t = v["params"]["arguments"]["text"]
                    .as_str()
                    .unwrap_or_default();
                json!({ "content": [{ "type": "text", "text": t }] })
            }
            _ => json!({}),
        }
    }

    /// A handler that answers with a JSON response.
    fn json_handler(extra_headers: &'static str) -> TestHandler {
        Box::new(move |_h, body| {
            let v: Value = serde_json::from_str(body).expect("a JSON body");
            let method = v["method"].as_str().unwrap_or_default();
            let id = v["id"].clone();
            let result = canned_result(method, &v);
            let resp = json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string();
            (
                http_response(
                    "HTTP/1.1 200 OK",
                    &format!("Content-Type: application/json{extra_headers}"),
                    &resp,
                ),
                false,
            )
        })
    }

    /// A handler that answers with an SSE response.
    fn sse_handler(dribble: bool) -> TestHandler {
        Box::new(move |_h, body| {
            let v: Value = serde_json::from_str(body).expect("a JSON body");
            let method = v["method"].as_str().unwrap_or_default();
            let id = v["id"].clone();
            let result = canned_result(method, &v);
            let resp = json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string();
            (
                http_response(
                    "HTTP/1.1 200 OK",
                    "Content-Type: text/event-stream",
                    &format!("event: message\r\ndata: {resp}\r\n\r\n"),
                ),
                dribble,
            )
        })
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn http_json_response_round_trip() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let addr = listener.local_addr().expect("the listener has an address");
        let handler: Arc<Mutex<TestHandler>> = Arc::new(Mutex::new(json_handler("")));
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let server = http_server(listener, handler, recorded.clone());
        let client = HttpClient::connect(
            &http_def(&format!("http://{addr}/mcp"), AuthSpec::None),
            Duration::from_secs(5),
            &cancel(),
            None,
        )
        .await
        .expect("the handshake completes");
        let tools = client
            .list_tools(&cancel())
            .await
            .expect("tools/list answers");
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "echo");
        let r = client
            .call_tool("echo", &json!({ "text": "hi" }), &cancel())
            .await
            .expect("the call answers");
        assert_eq!(r.text, "hi");
        assert!(!r.is_error);
        server.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn http_sse_response_round_trip() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let addr = listener.local_addr().expect("the listener has an address");
        let handler: Arc<Mutex<TestHandler>> = Arc::new(Mutex::new(sse_handler(false)));
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let server = http_server(listener, handler, recorded.clone());
        let client = HttpClient::connect(
            &http_def(&format!("http://{addr}/mcp"), AuthSpec::None),
            Duration::from_secs(5),
            &cancel(),
            None,
        )
        .await
        .expect("the handshake completes");
        let r = client
            .call_tool("echo", &json!({ "text": "sse" }), &cancel())
            .await
            .expect("the SSE call answers");
        assert_eq!(r.text, "sse");
        server.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn http_session_id_is_resent() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let addr = listener.local_addr().expect("the listener has an address");
        // A JSON handler that ALSO sets a `Mcp-Session-Id` response header.
        let handler: Arc<Mutex<TestHandler>> =
            Arc::new(Mutex::new(json_handler("\r\nMcp-Session-Id: sess-123")));
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let server = http_server(listener, handler, recorded.clone());
        let client = HttpClient::connect(
            &http_def(&format!("http://{addr}/mcp"), AuthSpec::None),
            Duration::from_secs(5),
            &cancel(),
            None,
        )
        .await
        .expect("the handshake completes");
        let _ = client
            .list_tools(&cancel())
            .await
            .expect("tools/list answers");
        // The recorded requests: the 2nd (tools/list) MUST carry the
        // `Mcp-Session-Id: sess-123` header (the 1st — initialize — set it).
        let headers = recorded.lock().unwrap().clone();
        assert!(headers.len() >= 2, "at least 2 requests were recorded");
        assert!(
            headers[1]
                .to_lowercase()
                .contains("mcp-session-id: sess-123"),
            "the 2nd request resends the session id, got:\n{}",
            headers[1]
        );
        server.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn http_401_on_an_oauth_server_is_needs_auth() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let addr = listener.local_addr().expect("the listener has an address");
        // A server that answers with a 401 (an OAuth server — the special
        // `needs-auth` marker, NOT a generic HTTP error).
        let handler: Arc<Mutex<TestHandler>> = Arc::new(Mutex::new(Box::new(|_h, _body| {
            (
                http_response(
                    "HTTP/1.1 401 Unauthorized",
                    "Content-Type: application/json",
                    "{}",
                ),
                false,
            )
        })));
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let server = http_server(listener, handler, recorded.clone());
        let r = HttpClient::connect(
            &http_def(
                &format!("http://{addr}/mcp"),
                AuthSpec::OAuth {
                    grant_type: Some("authorization_code".into()),
                    client_id: None,
                    client_secret: None,
                    scope: None,
                    redirect_uri: None,
                    client_name: None,
                    authorization_server_url: None,
                },
            ),
            Duration::from_secs(5),
            &cancel(),
            None, // no token yet → unauthenticated → the 401.
        )
        .await;
        match r {
            Err(e) => assert_eq!(e, "needs-auth", "a 401 on an OAuth server is `needs-auth`"),
            Ok(_) => panic!("a 401 on an OAuth server should be an error, not Ok"),
        }
        server.abort();
    }

    /// A handler that responds quickly to `initialize` / `tools/list` (JSON)
    /// but DRIBBLES the `tools/call` response (an SSE `message` event in 50 ms
    /// chunks — a healthy slow stream, under the `read_timeout`).
    fn slow_handler() -> TestHandler {
        Box::new(move |_h, body| {
            let v: Value = serde_json::from_str(body).expect("a JSON body");
            let method = v["method"].as_str().unwrap_or_default();
            let id = v["id"].clone();
            let result = canned_result(method, &v);
            let resp = json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string();
            if method == "tools/call" {
                // Dribble the `tools/call` response (an SSE `message` event).
                (
                    http_response(
                        "HTTP/1.1 200 OK",
                        "Content-Type: text/event-stream",
                        &format!("event: message\r\ndata: {resp}\r\n\r\n"),
                    ),
                    true,
                )
            } else {
                // A fast JSON response (the handshake / `tools/list`).
                (
                    http_response("HTTP/1.1 200 OK", "Content-Type: application/json", &resp),
                    false,
                )
            }
        })
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn http_a_slow_sse_stream_completes() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let addr = listener.local_addr().expect("the listener has an address");
        // A handler that DRIBBLES the `tools/call` response (a `message` event
        // in 50 ms chunks — a healthy slow stream, under the `read_timeout`)
        // but answers the handshake quickly.
        let handler: Arc<Mutex<TestHandler>> = Arc::new(Mutex::new(slow_handler()));
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let server = http_server(listener, handler, recorded.clone());
        // A short `read_timeout` (1 s) — the dribble (50 ms/byte) is well
        // under it, so the stream completes. 1 s, not the original 200 ms:
        // CI runners under full-suite load produced a single scheduling gap
        // over 200 ms (macOS, run 38750373114 — "error decoding response
        // body" = the read idle bound firing on a healthy stream), and the
        // test's POINT is only that the dribble stays under the bound —
        // 20× headroom proves it as well as 4× did, and stops the coin
        // flip. The bound stays SMALL on purpose: it must stay far below
        // what a genuinely hung stream would take to trip some OTHER test.
        let client = HttpClient::connect(
            &http_def(&format!("http://{addr}/mcp"), AuthSpec::None),
            Duration::from_secs(1),
            &cancel(),
            None,
        )
        .await
        .expect("the handshake completes");
        let r = client
            .call_tool("echo", &json!({ "text": "slow" }), &cancel())
            .await
            .expect("the slow SSE stream completes (the idle bound does not cut it)");
        assert_eq!(r.text, "slow");
        server.abort();
    }

    /// Poll the harness's request recorder until at least `want` requests have
    /// been RECORDED. A recorded request proves the server READ it (the record
    /// at `handle_connection` precedes the response write), which is the
    /// ARRIVAL PROOF the cancel phases need — a cancel that fires before the
    /// request arrives is the SEND arm (`:164`), never the READ arm (`:235`).
    /// Returns whether the threshold was reached before `limit`, so the caller
    /// FAILS LOUDLY on a miss instead of hanging on an un-armed cancel.
    async fn wait_for_recorded(
        recorded: &Arc<Mutex<Vec<String>>>,
        want: usize,
        limit: Duration,
    ) -> bool {
        let deadline = tokio::time::Instant::now() + limit;
        loop {
            if recorded.lock().unwrap().len() >= want {
                return true;
            }
            if tokio::time::Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// A server for the SEND-arm cancel phase: it answers the `initialize`
    /// handshake and `notifications/initialized` FAST (JSON, via
    /// `canned_result`) — so the client reaches `tools/call` — and then NEVER
    /// ANSWERS the `tools/call`: it records the request and awaits a 6 s sleep
    /// before writing a SINGLE response byte.
    ///
    /// Why this fixture is test-local rather than a `TestHandler` over
    /// `http_server`: the harness handler is a SYNC
    /// `Box<dyn Fn(&str, &str) -> (String, bool) + Send>` — it cannot
    /// `tokio::time::sleep` (a nested runtime panics) and `std::thread::sleep`
    /// is forbidden here (it would occupy one of this runtime's 4 worker
    /// threads for the whole stall). The stall is an `await` inside the spawned
    /// server task, which means the fixture owns its request read (the same
    /// `\r\n\r\n` + `Content-Length` discipline `handle_connection` uses).
    ///
    /// The 6 s stall EXCEEDS the client's hardcoded 5 s `connect_timeout`
    /// (`build_client` :58) on purpose, so the fixture can never turn the
    /// observable into a timeout; the cancel lands ~100 ms after the request is
    /// recorded, so the stall is never waited out — it only has to outlive the
    /// assertion.
    fn unanswered_call_server(
        listener: tokio::net::TcpListener,
        recorded: Arc<Mutex<Vec<String>>>,
    ) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut buf = [0u8; 8192];
            'accept: loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    return;
                };
                let mut data = Vec::new();
                loop {
                    // The request headers (until `\r\n\r\n`).
                    while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                        let Ok(n) = stream.read(&mut buf).await else {
                            continue 'accept;
                        };
                        if n == 0 {
                            continue 'accept; // the client closed the connection.
                        }
                        data.extend_from_slice(&buf[..n]);
                    }
                    let header_end = data.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
                    let headers = String::from_utf8_lossy(&data[..header_end + 4]).to_string();
                    let content_length = headers
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                        })
                        .unwrap_or(0);
                    let mut body = data[header_end + 4..].to_vec();
                    while body.len() < content_length {
                        let Ok(n) = stream.read(&mut buf).await else {
                            continue 'accept;
                        };
                        if n == 0 {
                            break;
                        }
                        body.extend_from_slice(&buf[..n]);
                    }
                    let consumed = (header_end + 4 + content_length).min(data.len());
                    data = data[consumed..].to_vec();
                    let body_str = String::from_utf8_lossy(&body).to_string();
                    recorded.lock().unwrap().push(headers);
                    let v: Value = serde_json::from_str(&body_str).unwrap_or(Value::Null);
                    let method = v["method"].as_str().unwrap_or_default().to_string();
                    if method == "tools/call" {
                        // NEVER answered — not one response byte is written.
                        tokio::time::sleep(Duration::from_secs(6)).await;
                        return;
                    }
                    let resp = json!({
                        "jsonrpc": "2.0",
                        "id": v["id"].clone(),
                        "result": canned_result(&method, &v)
                    })
                    .to_string();
                    let resp =
                        http_response("HTTP/1.1 200 OK", "Content-Type: application/json", &resp);
                    if stream.write_all(resp.as_bytes()).await.is_err() {
                        return;
                    }
                }
            }
        })
    }

    /// The mid-flight cancel observable: the EXACT string `"cancelled"`,
    /// produced by two `tokio::select!` arms — the SEND arm (`:164`, racing
    /// `req.json(&body).send()`) and the SSE READ arm (`:235`, racing
    /// `resp.bytes()` inside `read_sse_response`). Both arms return the
    /// IDENTICAL `Err`, so NO assertion can tell them apart; each phase below
    /// therefore makes its own arm the ONLY reachable one and states the
    /// argument in place. (The stdio sibling pins the same string —
    /// `stdio.rs:222` / the pin at `stdio.rs:484`.)
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn http_cancel_mid_request_returns_err_cancelled() {
        // ── phase (a) — the SEND arm (`:164`): the response NEVER starts ──
        {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("the listener binds");
            let addr = listener.local_addr().expect("the listener has an address");
            let recorded = Arc::new(Mutex::new(Vec::new()));
            let server = unanswered_call_server(listener, recorded.clone());
            // The `read_timeout` (the `timeout` arg — `build_client` :59) is
            // 10 s: LONG, so NOTHING but the cancel can end the call (the
            // fixture stalls 6 s, the `connect_timeout` is 5 s — a short read
            // bound here would let a timeout masquerade as the observable).
            let client = HttpClient::connect(
                &http_def(&format!("http://{addr}/mcp"), AuthSpec::None),
                Duration::from_secs(10),
                &cancel(),
                None,
            )
            .await
            .expect("the handshake completes (the fixture answers it fast)");
            let c = cancel();
            let gate_recorded = recorded.clone();
            let gate_token = c.clone();
            let gate = tokio::spawn(async move {
                // Arrival proof FIRST (a RECORDED request means the server
                // READ the `tools/call`), then 100 ms inside the stall, THEN
                // cancel. The bool is returned, not asserted in this task, so
                // a gate miss fails the TEST instead of hanging it.
                let arrived = wait_for_recorded(&gate_recorded, 3, Duration::from_secs(10)).await;
                tokio::time::sleep(Duration::from_millis(100)).await;
                gate_token.cancel();
                arrived
            });
            let started = tokio::time::Instant::now();
            let r = client
                .call_tool("echo", &json!({ "text": "never" }), &c)
                .await;
            let elapsed = started.elapsed();
            let arrived = gate.await.expect("the cancel gate is not cancelled");
            let rec = recorded.lock().unwrap().clone();
            server.abort();
            // THE ARM ARGUMENT (as built): the `tools/call` was RECORDED (it
            // arrived) and this fixture writes NO response byte before its
            // 6 s stall, so `send()` (:162) had nothing to resolve on — and
            // `read_sse_response` (holding the :235 arm) is only ever entered
            // from a RESOLVED response whose `Content-Type` is
            // `text/event-stream` (:195), so the READ arm was structurally
            // unreachable. Only :164 could have returned. A gate miss would
            // mean the cancel fired before arrival, so this FAILS LOUDLY.
            assert!(
                arrived,
                "the `tools/call` was recorded BEFORE the cancel was armed (a \
                 pre-arrival cancel is the READ arm, not the SEND arm); got {} \
                 request(s):\n{}",
                rec.len(),
                rec.join("\n---\n")
            );
            // The observable is the CANCEL, not a timeout: 100 ms of gate +
            // the stall (6 s) and the read bound (10 s) are all far above the
            // elapsed time, and 50 ms is the floor the gate's own poll leaves.
            assert!(
                elapsed < Duration::from_secs(3),
                "the cancel won the race (a timeout would take >= 5 s), got {elapsed:?}"
            );
            match r {
                Err(e) => assert_eq!(
                    e, "cancelled",
                    "a mid-request cancel errors the exact string `cancelled` (the SEND arm, :164)"
                ),
                Ok(v) => panic!("a cancelled tools/call must be an Err, got Ok({v:?})"),
            }
        }

        // ── phase (b) — the SSE READ arm (`:235`): headers in, body mid-flight ──
        {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("the listener binds");
            let addr = listener.local_addr().expect("the listener has an address");
            let handler: Arc<Mutex<TestHandler>> = Arc::new(Mutex::new(slow_handler()));
            let recorded = Arc::new(Mutex::new(Vec::new()));
            let server = http_server(listener, handler, recorded.clone());
            // THE `read_timeout` FOR THIS TEST: 20 s (the `timeout` arg IS the
            // reqwest `read_timeout` — `build_client` :59). It must be LONG —
            // LONGER THAN THE WHOLE DRIBBLE (14.95 s, see below) — because the
            // read side of `resp.bytes()` (:234) has to still be PENDING when
            // the cancel fires: a SHORT bound would end the read with a
            // timeout and the cancel arm would never be reached. (The dribble
            // writes a byte every 50 ms, so the IDLE bound never trips on a
            // healthy stream — that is `http_a_slow_sse_stream_completes`'s
            // territory; here the bound only has to stay out of the way.)
            let client = HttpClient::connect(
                &http_def(&format!("http://{addr}/mcp"), AuthSpec::None),
                Duration::from_secs(20),
                &cancel(),
                None,
            )
            .await
            .expect("the handshake completes");
            let c = cancel();
            let gate_recorded = recorded.clone();
            let gate_token = c.clone();
            let gate = tokio::spawn(async move {
                // GATE 1 — arrival: the `tools/call` request is RECORDED (the
                // 3rd request: initialize, the notification, then the call).
                // A cancel before this point would be the SEND arm (:164)
                // while claiming the READ arm — the false positive this gate
                // exists to rule out.
                let arrived = wait_for_recorded(&gate_recorded, 3, Duration::from_secs(10)).await;
                // GATE 2 — the headers are on the wire, and the client has
                // retired its `send()` future. `handle_connection` writes the
                // SSE headers (:414) in the SAME iteration that recorded the
                // request, before any 50 ms/byte chunk, so the headers are
                // provably written; the 1 s then absorbs that single write AND
                // lets the client observe the headers and enter
                // `read_sse_response` — `tokio::select!` picks RANDOMLY when
                // both arms are ready, so the margin must cover the
                // send()→read transition, not just the server's write.
                tokio::time::sleep(Duration::from_millis(1000)).await;
                gate_token.cancel();
                arrived
            });
            let started = tokio::time::Instant::now();
            // 200 bytes of text → a 299-byte SSE body (`event: message\r\n` +
            // `data: ` + the 95-byte JSON-RPC envelope + the 200-byte text +
            // `\r\n\r\n`) → a 14.95 s DRIBBLE (50 ms/byte, `handle_connection`
            // :417-424 — the harness sleeps BETWEEN bytes). The cancel lands
            // ~1 s in, so ~14 s of body is STILL dribbling: `resp.bytes()`
            // (which resolves only at the END of the body) was provably still
            // pending — the cancel sits ~15× inside the dribble.
            let text = "d".repeat(200);
            let r = client.call_tool("echo", &json!({ "text": text }), &c).await;
            let elapsed = started.elapsed();
            let arrived = gate.await.expect("the cancel gate is not cancelled");
            let rec = recorded.lock().unwrap().clone();
            server.abort();
            assert!(
                arrived,
                "the `tools/call` was recorded BEFORE the cancel was armed (a \
                 pre-arrival cancel is the SEND arm :164, not the READ arm); got \
                 {} request(s):\n{}",
                rec.len(),
                rec.join("\n---\n")
            );
            // THE ARM ARGUMENT (as built): arrival (gate 1) + the SSE headers
            // written and observed with a 1 s margin (gate 2) + ~14 s of body
            // still to dribble ⇒ the ONLY live arm at the cancel is the
            // `resp.bytes()` select at :233-236. The elapsed bounds pin that
            // the cancel was neither premature (>= 900 ms: it could not fire
            // before its own 1 s gate) nor late enough for the read to finish
            // (< 5 s: a COMPLETED read would have returned `Ok`).
            assert!(
                elapsed >= Duration::from_millis(900),
                "the cancel fired only after its 1 s post-arrival gate, got {elapsed:?}"
            );
            // The UPPER bound is deliberately generous, and its number is
            // DERIVED, not guessed: the arrival gate above is itself bounded at
            // 10 s, and the cancel fires 1 s after arrival, so the observable
            // cannot legitimately arrive later than ~11 s. 12 s is that bound
            // plus slack. A TIGHT ceiling (the 5 s this shipped as during
            // development) adds nothing the `match` below does not already
            // prove — a completed read returns `Ok`, which the `match` rejects —
            // and it would flake on a loaded machine, because `arrival` waits
            // for THREE recorded requests (handshake + notification + call) and
            // under full-suite load the arrival alone can exceed a tight
            // ceiling and redden a correct test. That is the wall-clock-flake
            // class AGENTS.md records for `Reasoning.test.tsx` and for this
            // module's own `http_a_slow_sse_stream_completes`.
            assert!(
                elapsed < Duration::from_secs(12),
                "the cancel won a ~15 s dribble (a completed read would be Ok), got {elapsed:?}"
            );
            match r {
                Err(e) => assert_eq!(
                    e, "cancelled",
                    "a cancel during the SSE body read errors the exact string `cancelled` (the READ arm, :235)"
                ),
                Ok(v) => panic!("a cancelled tools/call must be an Err, got Ok({v:?})"),
            }
        }
    }

    /// Every decision `response_to_result` (`:207`) can make, pinned at the
    /// unit level (an in-module test calls the private fn directly — no
    /// listener), then the two server-facing variants pinned THROUGH THE WIRE
    /// (the JSON transport and the SSE transport), so the shape logic is
    /// pinned at both levels without duplicating the round-trip tests.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn http_response_to_result_shape_branches() {
        // ── the unit-level branches (the function at :207-220) ──
        // A top-level NON-object (`as_object` fails) — the `else` at :208-210.
        for not_object in [
            json!([1, 2]),
            json!("a string"),
            json!(7),
            json!(null),
            json!(true),
        ] {
            assert_eq!(
                HttpClient::response_to_result(&not_object),
                Err("the response is not a JSON object".to_string()),
                "a top-level non-object is the `the response is not a JSON object` error"
            );
        }
        // An `error` object with code + message — the exact `format!` shape at
        // :215 (`"{message} (code {code})"`), byte-exact including the space.
        assert_eq!(
            HttpClient::response_to_result(&json!({
                "jsonrpc": "2.0", "id": 1,
                "error": { "code": -32601, "message": "no such tool" }
            })),
            Err("no such tool (code -32601)".to_string()),
            "an error object formats as `<message> (code <n>)`"
        );
        // An `error` object MISSING `message` — the `unwrap_or_default()`
        // branch at :214: the message is `""`, so the string LEADS with the
        // space the `format!` puts between them.
        assert_eq!(
            HttpClient::response_to_result(&json!({
                "jsonrpc": "2.0", "id": 1, "error": { "code": 1 }
            })),
            Err(" (code 1)".to_string()),
            "an error without a message is the empty-message shape ` (code <n>)`"
        );
        // An `error` object MISSING `code` — the `unwrap_or(-1)` branch at :213.
        assert_eq!(
            HttpClient::response_to_result(&json!({
                "jsonrpc": "2.0", "id": 1, "error": { "message": "b" }
            })),
            Err("b (code -1)".to_string()),
            "an error without a code reports `code -1`"
        );
        // THE FLOAT-`code` QUIRK — PINNED BY DECISION (§1.2 of the plan: the
        // vet record forbids leaving this corner undecided, so it is PINNED,
        // not excluded). A server sending a NON-INTEGER code: `Value::as_i64`
        // FAILS on a JSON float (`serde_json`'s documented semantics), so
        // `unwrap_or(-1)` at :213 kicks in and the code reports `-1` — EXACTLY
        // as if `code` were absent. This tree's decision; if the shape logic is
        // ever reworked to preserve a float code, THIS PIN BREAKS LOUDLY, which
        // is the point of pinning it.
        assert_eq!(
            HttpClient::response_to_result(&json!({
                "jsonrpc": "2.0", "id": 1,
                "error": { "code": 1.5, "message": "b" }
            })),
            Err("b (code -1)".to_string()),
            "a float `code` is not an i64, so it collapses to `code -1` (the pinned quirk)"
        );
        // A `result` present → `Ok(cloned result)` (the `.cloned()` at :217).
        let result = json!({ "tools": [{ "name": "echo" }] });
        assert_eq!(
            HttpClient::response_to_result(&json!({
                "jsonrpc": "2.0", "id": 2, "result": result
            })),
            Ok(result.clone()),
            "a `result` is returned cloned"
        );
        // A `result` ABSENT (and no `error`) → the `unwrap_or(Value::Null)`
        // branch at :217. NOTE: an `error` that is NOT an object (a string)
        // falls through the `.and_then(Value::as_object)` at :212 to here — so
        // it is `Ok(Null)`, NOT an error; pinned as part of the same branch.
        assert_eq!(
            HttpClient::response_to_result(&json!({ "jsonrpc": "2.0", "id": 3 })),
            Ok(Value::Null),
            "a response with no `result` is `Ok(Value::Null)`"
        );
        assert_eq!(
            HttpClient::response_to_result(&json!({
                "jsonrpc": "2.0", "id": 3, "error": "a malformed string error"
            })),
            Ok(Value::Null),
            "a NON-object `error` is not an error at all — it falls through to `Ok(Null)`"
        );

        // ── the two server-facing variants, THROUGH THE WIRE ──
        // A server that answers the `initialize` handshake normally (so the
        // transport itself is proven good) and then answers `tools/list` with a
        // JSON-RPC `error` — the error must surface from `list_tools` in the
        // SAME shape the unit calls pinned. `sse` picks the transport.
        let error_handler = |sse: bool| -> TestHandler {
            Box::new(move |_h: &str, body: &str| {
                let v: Value = serde_json::from_str(body).expect("a JSON body");
                let method = v["method"].as_str().unwrap_or_default();
                let id = v["id"].clone();
                let payload = if method == "initialize" {
                    json!({ "jsonrpc": "2.0", "id": id, "result": canned_result(method, &v) })
                } else {
                    json!({
                        "jsonrpc": "2.0", "id": id,
                        "error": { "code": -32601, "message": "no such tool" }
                    })
                }
                .to_string();
                if sse {
                    (
                        http_response(
                            "HTTP/1.1 200 OK",
                            "Content-Type: text/event-stream",
                            &format!("event: message\r\ndata: {payload}\r\n\r\n"),
                        ),
                        false,
                    )
                } else {
                    (
                        http_response(
                            "HTTP/1.1 200 OK",
                            "Content-Type: application/json",
                            &payload,
                        ),
                        false,
                    )
                }
            })
        };
        for (transport, sse) in [("JSON", false), ("SSE", true)] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("the listener binds");
            let addr = listener.local_addr().expect("the listener has an address");
            let handler: Arc<Mutex<TestHandler>> = Arc::new(Mutex::new(error_handler(sse)));
            let recorded = Arc::new(Mutex::new(Vec::new()));
            let server = http_server(listener, handler, recorded);
            let client = HttpClient::connect(
                &http_def(&format!("http://{addr}/mcp"), AuthSpec::None),
                Duration::from_secs(5),
                &cancel(),
                None,
            )
            .await
            .expect("the handshake completes (the server answers `initialize` fine)");
            let r = client.list_tools(&cancel()).await;
            server.abort();
            assert_eq!(
                r,
                Err("no such tool (code -32601)".to_string()),
                "a JSON-RPC `error` arriving over the {transport} transport surfaces in the pinned shape"
            );
        }
    }

    /// The `Bearer` prefix ON THE WIRE for an **OAuth** server — the token
    /// arrives through the `TokenProvider` closure rather than the static
    /// `Authorization` header, and the two used to be built by different code
    /// (`connect` wraps the static one in `format!("Bearer {t}")`; the closure's
    /// value was attached VERBATIM in both `send_request` and
    /// `send_notification`).
    ///
    /// THE FAILURE THIS PINS IS REAL AND WAS OBSERVED LIVE. Against a
    /// spec-strict MCP server, a raw JWT in `Authorization` is rejected with
    /// `401 no bearer token` — measured three ways against one such server with
    /// one valid token: `<token>` → 401, `Bearer <token>` → 200, `Bearer Bearer
    /// <token>` → 401. So the OAuth flow COMPLETES (DCR, PKCE, callback, token
    /// exchange all succeed and the token is stored) and every request AFTER it
    /// still 401s → `needs-auth` → the user is asked to authenticate again,
    /// forever. The stored credential was never the problem; the header was.
    ///
    /// Why no existing test caught it: the static-header test above
    /// (`http_bearer_prefix_on_the_wire_for_a_static_header_spec`) pins the
    /// OTHER branch and its own docblock disclaims this one ("NOT the OAuth
    /// path, which is `http_401_on_an_oauth_server_is_needs_auth`'s
    /// territory") — but that test only drives `get_token: None`, so it asserts
    /// the 401 MAPPING and never reads the `Authorization` header on the
    /// success path. Nothing in the suite ever asserted what an OAuth token
    /// looks like on the wire.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn http_oauth_token_carries_the_bearer_prefix_on_the_wire() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let addr = listener.local_addr().expect("the listener has an address");
        let handler: Arc<Mutex<TestHandler>> = Arc::new(Mutex::new(json_handler("")));
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let server = http_server(listener, handler, recorded.clone());
        // The provider hands over a BARE token — exactly what
        // `manager::usable_token_provider` closes over (`stored.token`, a raw
        // JWT from `mcp-auth.json`). The prefix is the transport's job.
        let get_token: TokenProvider = Box::new(|| Some("oauth-access-token".to_string()));
        let client = HttpClient::connect(
            &http_def(
                &format!("http://{addr}/mcp"),
                AuthSpec::OAuth {
                    grant_type: Some("authorization_code".into()),
                    client_id: None,
                    client_secret: None,
                    scope: None,
                    redirect_uri: None,
                    client_name: None,
                    authorization_server_url: None,
                },
            ),
            Duration::from_secs(5),
            &cancel(),
            Some(get_token),
        )
        .await
        .expect("the handshake completes");
        let _ = client
            .list_tools(&cancel())
            .await
            .expect("tools/list answers");
        let headers = recorded.lock().unwrap().clone();
        server.abort();
        assert!(
            headers.len() >= 3,
            "the handshake + the notification + tools/list were recorded, got {}",
            headers.len()
        );
        // THE PREFIX, on EVERY request — `send_request` AND `send_notification`
        // each build this header independently, so a fix applied to only one of
        // them leaves the other sending a bare token (the notification's
        // identical code path is why this loop is not just `headers[0]`).
        // Compared on the LOWERCASED line, as the static test does: the header
        // NAME's casing is reqwest's, and what is pinned is the `bearer ` prefix
        // plus the token.
        for (i, h) in headers.iter().enumerate() {
            let lower = h.to_lowercase();
            assert!(
                lower.contains("authorization: bearer oauth-access-token"),
                "request {i} must carry `Authorization: Bearer <token>` — a bare token is \
                 rejected by a spec-strict server (`401 no bearer token`), which sends the \
                 user back through the whole auth flow. Got:\n{h}"
            );
            // And NOT doubled: `Bearer Bearer <t>` is as rejected as the bare
            // form, so a fix that wrapped BOTH the static and the provider
            // branch would fail here rather than quietly.
            assert!(
                !lower.contains("authorization: bearer bearer"),
                "request {i} doubles the prefix, which is rejected just as hard. Got:\n{h}"
            );
        }
    }

    /// The 401 retry test's refresher is a STUB, which is right for an HTTP-layer
    /// test — it isolates the transport's replay behaviour from the grant. What it
    /// does NOT cover is the MANAGER's seam, and that gap is why a `block_on`
    /// bridge in the refresher survived to review: the stub never built a runtime,
    /// so nothing panicked here. The manager-side test that does
    /// (`the_real_seams_run_on_a_multi_thread_runtime_without_a_nested_runtime` in
    /// `manager.rs`) awaits the REAL seam on a multi-thread runtime, which is the
    /// production shape and the one that panics on a nested runtime.
    /// A 401 on a MID-SESSION request refreshes and replays instead of ending in
    /// `needs-auth`.
    ///
    /// THE GAP THIS CLOSES, and why it was worth closing. The stored token is
    /// read ONCE, when the connection is built (`manager::usable_token_provider`
    /// at the single `ensure_connected` call site), and a 401 on a later request
    /// mapped straight to `needs-auth` — so a server with a SHORT-LIVED access
    /// token made a person re-authorize every few minutes inside one session while
    /// a good refresh token sat in the store. Observed live against a real MCP
    /// server whose tokens carry a 300-second TTL: `needs-auth` on every tool call
    /// long after a successful authorize, while `status` still read `Connected`
    /// (that state is set by the handshake and never re-validated per call).
    ///
    /// THE DISCRIMINATOR IS THE METHOD, NOT A REQUEST COUNT. An earlier draft of
    /// this test rejected "the 2nd request" and PASSED WITH NO FIX: the 2nd
    /// request is `notifications/initialized`, whose response `connect` discards
    /// (`let _ = http.send_notification(…)`), so its 401 was swallowed and
    /// `tools/list` was never rejected at all. Keying on `method == "tools/list"`
    /// is what makes the pin able to fail.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn http_a_mid_session_401_refreshes_and_replays_the_request() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let addr = listener.local_addr().expect("the listener has an address");
        // Reject EXACTLY `tools/list`, once — the handshake and the notification
        // succeed, so `connect` returns Ok and the rejection lands on the call a
        // person actually made. `saw` counts EVERY `tools/list` the server
        // received, which is the wire-level proof of a replay: incrementing only
        // on the rejecting branch would make the count structurally unable to
        // reach 2 (a first draft of this test did exactly that and asserted
        // against a counter that could never move).
        let sent = Arc::new(Mutex::new(0u32));
        let s = sent.clone();
        let handler: Arc<Mutex<TestHandler>> = Arc::new(Mutex::new(Box::new(move |_h, body| {
            let v: Value = serde_json::from_str(body).expect("a JSON body");
            let method = v["method"].as_str().unwrap_or_default();
            if method == "tools/list" {
                let mut g = s.lock().unwrap();
                *g += 1;
                let attempt = *g;
                drop(g);
                if attempt == 1 {
                    return (
                        http_response(
                            "HTTP/1.1 401 Unauthorized",
                            "Content-Type: application/json",
                            r#"{"error":"invalid_token"}"#,
                        ),
                        false,
                    );
                }
            }
            let id = v["id"].clone();
            let result = canned_result(method, &v);
            let resp = json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string();
            (
                http_response("HTTP/1.1 200 OK", "Content-Type: application/json", &resp),
                false,
            )
        })));
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let server = http_server(listener, handler, recorded.clone());

        // Every read of the store is counted: a retry that RE-READS the credential
        // is what a refresh looks like from here. The pre-fix shape reads it once
        // per request but never revisits after a 401, so the count alone is not
        // the assertion — the server's `sent` count and the outcome are.
        let reads = Arc::new(Mutex::new(0u32));
        let r = reads.clone();
        let get_token: TokenProvider = Box::new(move || {
            *r.lock().unwrap() += 1;
            Some("a-token".to_string())
        });
        let mut client = HttpClient::connect(
            &http_def(
                &format!("http://{addr}/mcp"),
                AuthSpec::OAuth {
                    grant_type: Some("authorization_code".into()),
                    client_id: None,
                    client_secret: None,
                    scope: None,
                    redirect_uri: None,
                    client_name: None,
                    authorization_server_url: None,
                },
            ),
            Duration::from_secs(5),
            &cancel(),
            Some(get_token),
        )
        .await
        .expect("the handshake succeeds — only `tools/list` is rejected");
        // THE REFRESHER, and this is the part an earlier draft of this test left
        // out. Without one the retry correctly declines to replay — there is
        // nothing to replay WITH — so the test would be asserting that a client
        // with no refresh capability recovers, which is the opposite of the rule.
        // The returned value is what the replay must carry, so `rotated-token`
        // being the wire token on attempt 2 is the assertion that the GRANT ran
        // rather than the same expired token being resent.
        let grants = Arc::new(Mutex::new(0u32));
        let g = grants.clone();
        client.with_token_refresher(Box::new(move || {
            let g = g.clone();
            Box::pin(async move {
                *g.lock().unwrap() += 1;
                Some("rotated-token".to_string())
            })
        }));

        let outcome = client.list_tools(&cancel()).await;
        let server_saw = *sent.lock().unwrap();
        server.abort();

        // (1) THE REPLAY, at the wire: the server saw `tools/list` TWICE. The
        // pre-fix shape sends it once, gets its 401, and returns `needs-auth`.
        assert_eq!(
            server_saw, 2,
            "the rejected `tools/list` must be REPLAYED once after the refresh, so the \
             server saw it twice. It saw {server_saw} time(s) — 1 means the 401 ended \
             the call instead of being retried. Outcome: {outcome:?}"
        );
        // (2) AND the call SUCCEEDS rather than surfacing `needs-auth`.
        assert!(
            outcome.is_ok(),
            "a mid-session 401 that is refreshable must not surface `needs-auth` — \
             that is what made a 5-minute token cost a person a browser flow every \
             few minutes. Got: {outcome:?}"
        );
        let tools = outcome.expect("the retry succeeded");
        assert_eq!(tools.len(), 1, "the replayed call returns the tool set");
        // (3) THE GRANT RAN, and the replay carried the ROTATED token — proving
        // this is a refresh and not the same expired credential sent twice.
        // Compared on the lowercased line, as the Bearer tests do.
        assert_eq!(
            *grants.lock().unwrap(),
            1,
            "the refresher must run exactly once for one replay"
        );
        let header = recorded
            .lock()
            .unwrap()
            .iter()
            .filter(|h| {
                h.to_lowercase()
                    .contains("authorization: bearer rotated-token")
            })
            .count();
        assert!(
            header >= 1,
            "the replay must carry the REFRESHED token on the wire, not the expired              one — a resend of the same token is rejected identically and would make              this retry cosmetic. Requests carrying the rotated token: {header}. \nAll \n---\n{}",
            recorded.lock().unwrap().join("\n---\n")
        );
    }

    /// The `Bearer` prefix ON THE WIRE for a static-header auth spec. Every
    /// other test here runs `AuthSpec::None` or `AuthSpec::OAuth`, so nothing
    /// pinned that the `format!("Bearer {t}")` built at connect time (`:86`)
    /// actually lands as an `Authorization` request header (`:157` in
    /// `send_request`, `:281` in `send_notification`).
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn http_bearer_prefix_on_the_wire_for_a_static_header_spec() {
        // A literal token (NOT the `env_var` branch — that is a connect-time
        // resolution decision, not a wire byte, and is out of scope here; and
        // NOT the OAuth path, which is `http_401_on_an_oauth_server_is_needs_auth`'s
        // territory).
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let addr = listener.local_addr().expect("the listener has an address");
        let handler: Arc<Mutex<TestHandler>> = Arc::new(Mutex::new(json_handler("")));
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let server = http_server(listener, handler, recorded.clone());
        let client = HttpClient::connect(
            &http_def(
                &format!("http://{addr}/mcp"),
                AuthSpec::Bearer {
                    token: Some("s3cr3t-token".to_string()),
                    env_var: None,
                },
            ),
            Duration::from_secs(5),
            &cancel(),
            None,
        )
        .await
        .expect("the handshake completes");
        let _ = client
            .list_tools(&cancel())
            .await
            .expect("tools/list answers");
        let _ = client
            .call_tool("echo", &json!({ "text": "auth" }), &cancel())
            .await
            .expect("tools/call answers");
        let headers = recorded.lock().unwrap().clone();
        server.abort();
        // 3 id-bearing requests + the `notifications/initialized` notification
        // — the pin below covers ALL of them, so a leak on ANY request fails.
        assert!(
            headers.len() >= 3,
            "the handshake + the notification + tools/list + tools/call were recorded, got {}",
            headers.len()
        );
        // The `initialize` request (index 0) carries the prefix. Compared on the
        // LOWERCASED header line (the session-id test's pattern at :605-610):
        // the header NAME's casing on the wire is reqwest's, and the compare
        // pins the `bearer ` PREFIX + the token, not reqwest's spelling.
        let initialize = headers[0].to_lowercase();
        assert!(
            initialize.contains("authorization: bearer s3cr3t-token"),
            "the initialize request carries `Authorization: Bearer <token>` on the wire, got:\n{}",
            headers[0]
        );
        // EVERY request of the connection carries it (the header is fixed at
        // connect time and re-attached per request — `:152-157` and the
        // notification's identical path at `:276-282`).
        for (i, h) in headers.iter().enumerate() {
            assert!(
                h.to_lowercase()
                    .contains("authorization: bearer s3cr3t-token"),
                "request {i} also carries the `Bearer` prefix, got:\n{h}"
            );
        }

        // ── the negative control: `AuthSpec::None` sends NO `Authorization` ──
        // Its OWN server + client (a fresh connection, so the recorder can only
        // hold this client's bytes).
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let addr = listener.local_addr().expect("the listener has an address");
        let handler: Arc<Mutex<TestHandler>> = Arc::new(Mutex::new(json_handler("")));
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let server = http_server(listener, handler, recorded.clone());
        let client = HttpClient::connect(
            &http_def(&format!("http://{addr}/mcp"), AuthSpec::None),
            Duration::from_secs(5),
            &cancel(),
            None,
        )
        .await
        .expect("the handshake completes");
        let _ = client
            .list_tools(&cancel())
            .await
            .expect("tools/list answers");
        let headers = recorded.lock().unwrap().clone();
        server.abort();
        assert!(
            headers.len() >= 2,
            "the unauthenticated connection recorded its requests, got {}",
            headers.len()
        );
        for (i, h) in headers.iter().enumerate() {
            assert!(
                !h.to_lowercase().contains("authorization:"),
                "an `AuthSpec::None` connection sends NO `Authorization` header at all, but request {i} carries one:\n{h}"
            );
        }
    }

    /// The exact BYTES of the requests this client puts on the wire — the
    /// request line, the headers this crate sets, the JSON-RPC body, and the
    /// id sequence. The other tests assert on BEHAVIOUR (a round-trip, a
    /// resend, a 401); nothing pinned the bytes themselves, so a change to the
    /// construction at `:141-160` that kept behaviour intact would have been
    /// invisible.
    ///
    /// **What "byte-exact" claims, and what it does NOT** (the honest scope):
    /// - **Claimed:** the compact JSON body, byte for byte; and NAMED header
    ///   substrings (`POST /mcp HTTP/1.1`, `content-type:`, `accept:`,
    ///   `x-custom:`) matched as substrings of the recorded request.
    /// - **NOT claimed:** the `Host:` header, reqwest's `Content-Length:`, and
    ///   the ORDER of headers on the wire — those are reqwest/hyper's output,
    ///   not this crate's, and may move with a reqwest bump. Nothing here pins
    ///   them.
    /// - **The body IS deterministic in this tree,** because `serde_json`
    ///   1.0.151 (locked) has `preserve_order` OFF, so `Map` is a `BTreeMap`
    ///   and a given `Value` serializes in SORTED key order — byte-identical
    ///   run to run. (Note: that means the bytes follow the MAP's sorted order,
    ///   NOT the `json!` literal order — the keys of the body are written in
    ///   `jsonrpc,id,method,params` order in the source and arrive as
    ///   `id,jsonrpc,method,params`.)
    /// - **The pin is version-coupled:** the first body embeds
    ///   `env!("CARGO_PKG_VERSION")` (the `initialize` `clientInfo.version`),
    ///   so a version bump breaks this test LOUDLY and on purpose — a bump
    ///   forces the re-pin to happen with eyes open.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn http_exact_request_bytes_on_the_wire() {
        // Bodies are NOT what `recorded` holds (it stores the request line +
        // headers — `handle_connection` pushes `headers.clone()`), so the
        // bodies ride out through the handler closure on their own recorder.
        // Still the existing harness — no second server abstraction.
        let bodies: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let bodies_in = bodies.clone();
        let handler: TestHandler = Box::new(move |_headers, body| {
            bodies_in.lock().unwrap().push(body.to_string());
            let v: Value = serde_json::from_str(body).expect("a JSON body");
            let method = v["method"].as_str().unwrap_or_default();
            let id = v["id"].clone();
            let resp = json!({ "jsonrpc": "2.0", "id": id, "result": canned_result(method, &v) })
                .to_string();
            (
                http_response("HTTP/1.1 200 OK", "Content-Type: application/json", &resp),
                false,
            )
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let addr = listener.local_addr().expect("the listener has an address");
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let server = http_server(listener, Arc::new(Mutex::new(handler)), recorded.clone());
        // A DIRECT `HttpDef` literal: `http_def` hardcodes EMPTY headers, and
        // this test's whole point includes the static-header loop at `:160`.
        let mut def = http_def(&format!("http://{addr}/mcp"), AuthSpec::None);
        def.headers = BTreeMap::from([("X-Custom".to_string(), "v1".to_string())]);
        let client = HttpClient::connect(&def, Duration::from_secs(5), &cancel(), None)
            .await
            .expect("the handshake completes");
        let _ = client
            .list_tools(&cancel())
            .await
            .expect("tools/list answers");
        let _ = client
            .call_tool("echo", &json!({ "text": "bytes" }), &cancel())
            .await
            .expect("tools/call answers");
        let headers = recorded.lock().unwrap().clone();
        let bodies = bodies.lock().unwrap().clone();
        server.abort();

        // initialize, notifications/initialized, tools/list, tools/call.
        assert_eq!(
            headers.len(),
            4,
            "four requests on one connection, got {}:\n{}",
            headers.len(),
            headers.join("\n---\n")
        );
        assert_eq!(bodies.len(), 4, "four bodies captured");

        // ── the request line (the URL path is test-controlled) ──
        for (i, h) in headers.iter().enumerate() {
            assert!(
                h.starts_with("POST /mcp HTTP/1.1\r\n"),
                "request {i} is a `POST` to the def's path, got: {h}"
            );
        }
        // ── the headers THIS crate sets (named substrings, lowercased: the
        // wire casing is reqwest's; the compare pins the value, not the case) ──
        for (i, h) in headers.iter().enumerate() {
            let low = h.to_lowercase();
            assert!(
                low.contains("content-type: application/json"),
                "request {i} declares the JSON content type (:144), got: {h}"
            );
            assert!(
                low.contains("accept: application/json, text/event-stream"),
                "request {i} advertises both response shapes (:145), got: {h}"
            );
            assert!(
                low.contains("x-custom: v1"),
                "request {i} carries the def's static header — the `static_headers` \
                 loop at :160 runs on EVERY request, got: {h}"
            );
        }
        // ── the session id is LEARNED, so the first request cannot carry it ──
        assert!(
            !headers[0].to_lowercase().contains("mcp-session-id:"),
            "the first request cannot resend a session id it has not learned yet, got: {}",
            headers[0]
        );
        // (the resend itself is `http_session_id_is_resent`'s — not duplicated here)

        // ── the id sequence: 1 (initialize), NONE (the notification), 2, 3 ──
        let parsed: Vec<Value> = bodies
            .iter()
            .map(|b| serde_json::from_str(b).expect("a JSON-RPC body"))
            .collect();
        assert_eq!(parsed[0]["method"], "initialize");
        assert_eq!(parsed[0]["id"], json!(1));
        assert_eq!(parsed[1]["method"], "notifications/initialized");
        assert!(
            parsed[1].get("id").is_none(),
            "a notification carries NO id (:269 builds `{{jsonrpc, method}}` only), got: {}",
            bodies[1]
        );
        assert_eq!(
            parsed[1].get("params"),
            None,
            "a notification carries no params"
        );
        assert_eq!(parsed[2]["method"], "tools/list");
        assert_eq!(parsed[2]["id"], json!(2));
        assert_eq!(parsed[3]["method"], "tools/call");
        assert_eq!(parsed[3]["id"], json!(3));

        // ── the body SHAPES (the contract, not just the bytes) ──
        assert_eq!(parsed[0]["jsonrpc"], "2.0");
        assert_eq!(parsed[0]["params"]["protocolVersion"], PROTOCOL_VERSION);
        assert_eq!(parsed[0]["params"]["clientInfo"]["name"], "archimedes");
        assert_eq!(
            parsed[0]["params"]["clientInfo"]["version"],
            env!("CARGO_PKG_VERSION"),
            "the version on the wire is the CRATE's version, read the way production \
             reads it — never a hardcoded literal"
        );
        assert_eq!(
            parsed[2]["params"],
            json!({}),
            "tools/list sends EMPTY params"
        );
        assert_eq!(
            parsed[3]["params"],
            json!({ "name": "echo", "arguments": { "text": "bytes" } }),
            "tools/call params are `{{name, arguments}}` — the arguments are NOT \
             flattened into params (that shape is the contract)"
        );

        // ── the BYTES of the first body, pinned ──
        // Sorted-key order (the `BTreeMap` `Map` — `preserve_order` off), which
        // is why `id` leads. If this breaks, diff the two strings: a version
        // bump changes `clientInfo.version` and is the EXPECTED reason.
        let expected_first = format!(
            "{{\"id\":1,\"jsonrpc\":\"2.0\",\"method\":\"initialize\",\"params\":{{\"capabilities\":{{}},\"clientInfo\":{{\"name\":\"archimedes\",\"version\":\"{}\"}},\"protocolVersion\":\"{}\"}}}}",
            env!("CARGO_PKG_VERSION"),
            PROTOCOL_VERSION
        );
        assert_eq!(
            bodies[0], expected_first,
            "the initialize body is pinned byte-for-byte (version-coupled — see the \
             test's doc comment)"
        );
    }
}
