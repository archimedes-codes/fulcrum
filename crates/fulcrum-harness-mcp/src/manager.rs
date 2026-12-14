//! The MCP server manager (ADR 0018): one per `AgentLoop` (constructed with
//! the space `cwd`); `server → (def, state, client)`; lazy connect on first
//! use; `tools/list` cached per connection; `connect` / `status` / `auth` /
//! `close` actions. A failed connect is never silently dropped, but WHERE it
//! lands differs by transport: an HTTP failure becomes `Error { text }` (or
//! `NeedsAuth`) on the entry, so `status` reports it, while a STDIO failure
//! propagates with `?` instead and leaves the entry in `Connecting` — a
//! documented gap, `docs/features/mcp-known-gaps.md` ("A stdio connect failure
//! never reaches `McpState::Error`").
//!
//! The manager is SHARED as `Arc<McpManager>` (the harness holds it that way);
//! per-server state is behind per-entry mutexes (`std::sync::Mutex` for
//! `state`/`tools`, so the sync readers stay sync, `tokio::sync::Mutex` for
//! `client`) — which is what lets every receiver be `&self` and any number of
//! `call_tool`s be in flight concurrently. The client GUARD is never held
//! across a transport await (the `Arc<Client>` is cloned out first); holding
//! it would serialize same-server calls.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tokio_util::sync::CancellationToken;

use super::config::load_servers;
use super::http::{HttpClient, TokenProvider, TokenRefresher};
use super::oauth;
use super::stdio::StdioClient;
use super::types::{AuthSpec, McpState, ServerDef, ToolCallResult, ToolInfo};

/// A connected MCP server (a stdio or HTTP client — the unified interface
/// the manager routes `list_tools` / `call_tool` through).
enum Client {
    Stdio(StdioClient),
    Http(HttpClient),
}

impl Client {
    /// `tools/list` (the `timeout` is the stdio bound; an HTTP client uses
    /// its own `read_timeout` — the `timeout` is ignored).
    async fn list_tools(
        &self,
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<Vec<ToolInfo>, String> {
        match self {
            Client::Stdio(c) => c.list_tools(timeout, cancel).await,
            Client::Http(c) => c.list_tools(cancel).await,
        }
    }

    /// `tools/call` (the `timeout` is the stdio bound; an HTTP client uses
    /// its own `read_timeout` — the `timeout` is ignored).
    async fn call_tool(
        &self,
        name: &str,
        args: &Value,
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<ToolCallResult, String> {
        match self {
            Client::Stdio(c) => c.call_tool(name, args, timeout, cancel).await,
            Client::Http(c) => c.call_tool(name, args, cancel).await,
        }
    }
}

/// A manager's per-server entry (the def + the connection state + the
/// connected client (if any) + the cached `tools/list`).
///
/// The three mutable fields are individually locked, and the split is
/// load-bearing:
/// - `state` / `tools` are `std::sync::Mutex`es because `status_lines` and
///   `state_of` read `state` from a SYNC `&self` method and must never await —
///   every lock scope on these two is await-free;
/// - `client` is a `tokio::sync::Mutex` over an `Arc<Client>`: it is the
///   lazy-connect serializer (a second concurrent caller waits at it, sees
///   `Some`, and returns), and its guard is NEVER held across a transport
///   await — `call_tool` / `list_tools` clone the `Arc` out and drop the guard
///   first, so calls on the SAME server run concurrently too (the stdio
///   pending map routes replies by id; the HTTP `session_id` + `next_id` are
///   internally serialized).
struct ServerEntry {
    def: ServerDef,
    state: std::sync::Mutex<McpState>,
    client: tokio::sync::Mutex<Option<Arc<Client>>>,
    tools: std::sync::Mutex<Option<Vec<ToolInfo>>>,
}

/// The MCP server manager (one per `AgentLoop`, shared as `Arc<McpManager>`).
pub struct McpManager {
    servers: BTreeMap<String, ServerEntry>,
    project_cwd: PathBuf,
    /// The credentials file (`mcp-auth.json`). Production: `oauth::auth_file_path()`.
    /// A field, not a call, so a test can drive the token paths against a temp
    /// file instead of the developer's stored tokens (issue #68 — the read that
    /// T4 left pointed at the real path).
    auth_file: PathBuf,
    /// (T5/S3, edge E6) The "open this URL in the OS" seam — see
    /// [`super::OpenRequester`]. The desktop injects an impl that calls
    /// `crate::open::open`; [`McpManager::new`] defaults to
    /// [`super::NoOpenRequester`], so an unwired construction opens nothing
    /// rather than guessing.
    open_requester: Arc<dyn super::OpenRequester>,
}

impl McpManager {
    /// Create a manager (load the servers from the config — Task 1's
    /// `load_servers`: global `~/.pi/agent/mcp.json` + the desktop
    /// `mcpServers` layer (ADR 0019) + project `<cwd>/.pi/mcp.json`).
    ///
    /// (Fulcrum T3) The third parameter is the PACKAGED desktop map, not a
    /// settings dir: `None` = no desktop layer, which is what `config_dir:
    /// None` meant before, and what a settings file with no `mcpServers` key
    /// also produced. The Worker now never opens `settings.json` to build its
    /// MCP set — the map rode the `start` envelope.
    ///
    /// The `~/.pi/agent/mcp.json` and project `<cwd>/.pi/mcp.json` layers are
    /// UNTOUCHED and still read from disk: those are the user's pi-agent files,
    /// not desktop config, and the status file records them as out of scope.
    pub fn new(
        home_dir: PathBuf,
        project_cwd: PathBuf,
        desktop_mcp_servers: Option<&std::collections::HashMap<String, Value>>,
    ) -> Self {
        // (ADR 0019) The desktop layer, verbatim from the envelope. Merged at
        // global precedence (project > desktop > global).
        let servers = load_servers(&home_dir, &project_cwd, desktop_mcp_servers)
            .into_iter()
            .map(|(name, def)| {
                (
                    name,
                    ServerEntry {
                        def,
                        state: std::sync::Mutex::new(McpState::Disconnected),
                        client: tokio::sync::Mutex::new(None),
                        tools: std::sync::Mutex::new(None),
                    },
                )
            })
            .collect();
        Self {
            servers,
            project_cwd,
            auth_file: oauth::auth_file_path(),
            // The safe default (see the field doc). Every production site wires
            // the real opener through [`McpManager::with_open_requester`].
            open_requester: Arc::new(super::NoOpenRequester),
        }
    }

    /// Inject the "open this URL in the OS" seam (T5/S3, edge E6).
    ///
    /// The builder shape is the house rule for a desktop dependency the crate
    /// must not name (the `with_auth_file` precedent further down this impl):
    /// the constructor signature stays frozen — fixtures outside the move set
    /// call `McpManager::new` positionally — and the seam arrives as a second
    /// step.
    ///
    /// Production wires this at every construction site that can reach the
    /// `auth` action: `AgentLoop::new` and `AgentLoop::set_desktop_config` (the
    /// two sites the harness rebuilds the manager at) both take the desktop's
    /// `crate::open::open` impl.
    pub fn with_open_requester(mut self, open_requester: Arc<dyn super::OpenRequester>) -> Self {
        self.open_requester = open_requester;
        self
    }

    /// Point the credentials read/write at a specific file (the test seam —
    /// every token test injects a temp path so it never touches the developer's
    /// `mcp-auth.json`).
    #[cfg(test)]
    pub(crate) fn with_auth_file(mut self, auth_file: PathBuf) -> Self {
        self.auth_file = auth_file;
        self
    }

    /// A server's current state (`None` = no such server). For callers that must
    /// report WHY a server was unavailable, not just that it was.
    ///
    /// Returns an OWNED clone (the state lives behind a `std::sync::Mutex`, so
    /// there is no reference to hand out) and stays SYNC — a caller must be able
    /// to ask this from a sync path (see `status_lines`).
    pub fn state_of(&self, name: &str) -> Option<McpState> {
        self.servers.get(name).map(|entry| {
            entry
                .state
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone()
        })
    }

    /// The server names (for the tests / the `status` action).
    pub fn server_names(&self) -> Vec<String> {
        self.servers.keys().cloned().collect()
    }

    /// The `mcp({})` / `action: "status"` output: `<name>: <state>[
    /// (<error>)]` per server, or `No MCP servers configured.` when empty.
    pub fn status_lines(&self) -> Vec<String> {
        if self.servers.is_empty() {
            return vec!["No MCP servers configured.".to_string()];
        }
        self.servers
            .iter()
            .map(|(name, entry)| {
                let state = entry.state.lock().unwrap_or_else(|p| p.into_inner());
                match &*state {
                    McpState::Error { text } => format!("{name}: error ({text})"),
                    other => format!("{name}: {other:?}"),
                }
            })
            .collect()
    }

    /// Lazy connect (the first `list_tools` / `call_tool` connects; a
    /// `NeedsAuth` / `Error` state is NOT auto-retried — an explicit
    /// `connect` / `auth` is required).
    ///
    /// The per-entry `client` lock is the connect serializer: a second
    /// concurrent caller waits at it, sees `Some`, and returns `Ok(())` — the
    /// same "the second call reuses the connection" the `&mut`-serialized
    /// manager gave, now without serializing the CALLS (the guard is dropped
    /// before any transport await by the callers).
    async fn ensure_connected(
        &self,
        name: &str,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<(), String> {
        let entry = self
            .servers
            .get(name)
            .ok_or_else(|| format!("unknown MCP server: {name}"))?;
        // The `NeedsAuth` / `Error` guard. The state lock is READ and released
        // BEFORE the client lock is taken — the client lock is the only manager
        // lock ever held across an await, and this keeps the two from nesting on
        // the guard path (`status_lines` then never blocks on a connect).
        {
            let state = entry.state.lock().unwrap_or_else(|p| p.into_inner());
            if matches!(*state, McpState::NeedsAuth | McpState::Error { .. }) {
                return Err(format!(
                    "the server is in a {state:?} state (use the `connect` / `auth` action)",
                    state = *state
                ));
            }
        }
        // Held across the connect (the ONLY manager lock held across an await —
        // the connect never re-enters the manager's own locks).
        let mut client_guard = entry.client.lock().await;
        if client_guard.is_some() {
            return Ok(()); // already connected (a raced second caller lands here).
        }
        *entry.state.lock().unwrap_or_else(|p| p.into_inner()) = McpState::Connecting;
        let client = match &entry.def {
            ServerDef::Stdio(def) => {
                Client::Stdio(StdioClient::connect(def, &self.project_cwd, timeout, cancel).await?)
            }
            ServerDef::Http(def) => {
                // An OAuth server: a `TokenProvider` (the stored token, if
                // any; `None` → a 401 → `NeedsAuth`).
                // An OAuth server: the token seam (the stored token, if any;
                // `None` → a 401 → `NeedsAuth`) AND the refresh seam, which is
                // what lets a mid-session expiry recover instead of ending in
                // `NeedsAuth`. Built together because the provider is a snapshot
                // and cannot repair itself.
                let seams = if matches!(def.auth, AuthSpec::OAuth { .. }) {
                    usable_token_seams(name, &self.auth_file).await
                } else {
                    None
                };
                let (get_token, refresher) = match seams {
                    Some((provider, refresher)) => (Some(provider), Some(refresher)),
                    None => (None, None),
                };
                let mut http = match HttpClient::connect(def, timeout, cancel, get_token).await {
                    Ok(c) => c,
                    Err(e) if e == "needs-auth" => {
                        *entry.state.lock().unwrap_or_else(|p| p.into_inner()) =
                            McpState::NeedsAuth;
                        return Err("the server requires authentication (use the `auth` action)"
                            .to_string());
                    }
                    Err(e) => {
                        *entry.state.lock().unwrap_or_else(|p| p.into_inner()) =
                            McpState::Error { text: e.clone() };
                        return Err(e);
                    }
                };
                if let Some(refresher) = refresher {
                    http.with_token_refresher(refresher);
                }
                Client::Http(http)
            }
        };
        *client_guard = Some(Arc::new(client));
        *entry.state.lock().unwrap_or_else(|p| p.into_inner()) = McpState::Connected;
        Ok(())
    }

    /// `tools/list` (lazy connect; the result is cached per connection).
    pub async fn list_tools(
        &self,
        name: &str,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<Vec<ToolInfo>, String> {
        self.ensure_connected(name, cancel, timeout).await?;
        let entry = self.servers.get(name).expect("the server exists");
        // The cache read (clone under the std lock, released before the call).
        {
            let tools = entry.tools.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(tools) = &*tools {
                return Ok(tools.clone());
            }
        }
        let client_guard = entry.client.lock().await;
        let Some(client) = client_guard.as_ref() else {
            return Err("the server is not connected".to_string());
        };
        // Clone the OWNED `Arc` out — the guard's borrow is done with it.
        let client = Arc::clone(client);
        // MUST release the lock BEFORE the call await: holding it would
        // serialize same-server `tools/list`s (and deadlock a caller that needs
        // this entry while a list is in flight).
        drop(client_guard);
        // Routed through `Client` (the transport seam) on the OWNED Arc — the
        // manager holds no lock here, so the two arms await concurrently with
        // any other call.
        let tools = client.list_tools(timeout, cancel).await?;
        // A concurrent second `list_tools` races here benignly (last writer
        // wins, both wrote the same shape).
        *entry.tools.lock().unwrap_or_else(|p| p.into_inner()) = Some(tools.clone());
        Ok(tools)
    }

    /// `tools/call` (lazy connect).
    ///
    /// `&self`: the client is cloned out of the entry's lock and the guard is
    /// dropped BEFORE the transport await, so any number of calls — same
    /// server or different servers — are in flight together.
    pub async fn call_tool(
        &self,
        name: &str,
        tool: &str,
        args: &Value,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<ToolCallResult, String> {
        self.ensure_connected(name, cancel, timeout).await?;
        let entry = self.servers.get(name).expect("the server exists");
        let client_guard = entry.client.lock().await;
        let Some(client) = client_guard.as_ref() else {
            return Err("the server is not connected".to_string());
        };
        // Clone the OWNED `Arc` out — the guard's borrow is done with it.
        let client = Arc::clone(client);
        // MUST release the lock BEFORE the call await (the load-bearing move —
        // otherwise the held guard serializes every call to this server, and a
        // second call on the same entry could never get through).
        drop(client_guard);
        // Routed through `Client` (the transport seam) on the OWNED Arc: the
        // manager holds NO lock across this await, so this call and any other —
        // same server or a different one — are in flight together.
        client.call_tool(tool, args, timeout, cancel).await
    }

    /// Eagerly connect a server (the `connect` action). An OAuth server in
    /// `NeedsAuth` is NOT authenticated here (the `auth` action is).
    pub async fn connect(
        &self,
        name: &str,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<String, String> {
        self.ensure_connected(name, cancel, timeout).await?;
        Ok(format!("{name}: connected"))
    }

    /// Run the interactive OAuth flow for a server (the `auth` action).
    /// Stores the resulting token in `mcp-auth.json` (so a subsequent
    /// `connect` / `call` uses it) and drops the connection so the NEXT use
    /// reconnects with the fresh token — no reconnect happens here.
    pub async fn authenticate(
        &self,
        name: &str,
        cancel: &CancellationToken,
    ) -> Result<String, String> {
        // Clone FIRST: `self.authenticate_with(…, &self.auth_file)` would borrow
        // `*self` (the receiver) and the field at once under the same borrow
        // family.
        let auth_file = self.auth_file.clone();
        self.authenticate_with(name, cancel, &auth_file).await
    }

    /// The body of `authenticate` with the credentials path injected (the test
    /// seam — a test writes a temp `mcp-auth.json`, never the developer's).
    async fn authenticate_with(
        &self,
        name: &str,
        cancel: &CancellationToken,
        auth_file: &Path,
    ) -> Result<String, String> {
        // Check it's an OAuth server + run the flow (the `def` borrow ends
        // at the block's end, so we can mutate `entry` after).
        {
            let entry = self
                .servers
                .get(name)
                .ok_or_else(|| format!("unknown MCP server: {name}"))?;
            let ServerDef::Http(def) = &entry.def else {
                return Err(format!("{name} is not an HTTP server (no OAuth)"));
            };
            if !matches!(def.auth, AuthSpec::OAuth { .. }) {
                return Err(format!("{name} is not an OAuth server"));
            }
            // The auth server URL (the config's `authorizationServerUrl`).
            let auth_server_url = match &def.auth {
                AuthSpec::OAuth {
                    authorization_server_url,
                    ..
                } => authorization_server_url.clone(),
                _ => None,
            };
            // The production `open_browser` (the platform default browser,
            // fire-and-forget; a failure is non-fatal — the URL is in the
            // result). (T5/S3, E6) This is no longer a hard-coded function: the
            // opener arrives on the manager as the `OpenRequester` seam, because
            // the desktop's `crate::open` names `tauri` and cannot move here.
            let open_requester = self.open_requester.clone();
            let open_browser: Box<dyn Fn(&str) + Send + Sync> = Box::new(move |url: &str| {
                let _ = open_requester.open(url);
            });
            let stored =
                oauth::authenticate(def, auth_server_url.as_deref(), cancel, &open_browser)
                    .await
                    .map_err(|e| format!("{name}: {e}"))?;
            // Store the credentials (so a subsequent `connect` / `call` uses
            // the token). Merged into the file as it is on disk NOW — the flow
            // above took a browser round trip, and anything another writer
            // saved meanwhile (another Worker's refresh, the Settings page)
            // must survive.
            oauth::store_credentials(auth_file, name, stored)?;
        }
        // Authenticated: drop the connection AND the state so the next
        // `ensure_connected` reconnects with the stored token (a `NeedsAuth`
        // state is never auto-retried, so leaving it here would keep the
        // server dead for the rest of the session), and drop the cached
        // `tools/list` (the tool set can change with the identity — and
        // `ensure_connected` does not clear it).
        if let Some(entry) = self.servers.get(name) {
            *entry.client.lock().await = None;
            *entry.state.lock().unwrap_or_else(|p| p.into_inner()) = McpState::Disconnected;
            *entry.tools.lock().unwrap_or_else(|p| p.into_inner()) = None;
        }
        Ok(format!("{name}: authenticated"))
    }

    /// Session teardown: kill the stdio children (dropping a `StdioClient`
    /// kills the child via `kill_on_drop`) + clear the state.
    ///
    /// `&self` (so the teardown works on the shared `Arc<McpManager>` handle):
    /// writing `None` drops the entry's last `Arc<Client>`, which is what fires
    /// `kill_on_drop` for the stdio child — the same teardown semantics the
    /// `&mut` version had. The `await`s are on the per-entry client lock.
    pub async fn close_all(&self) {
        for entry in self.servers.values() {
            *entry.client.lock().await = None;
            *entry.state.lock().unwrap_or_else(|p| p.into_inner()) = McpState::Disconnected;
            *entry.tools.lock().unwrap_or_else(|p| p.into_inner()) = None;
        }
    }
}

/// The stored token for a server, **refreshed first when it is expired**
/// (issue #68). A refresh is async and needs an HTTP client, and the
/// `TokenProvider` seam is a sync closure called per request — so the refresh
/// happens HERE, before the closure is built, and the closure captures the
/// token that survived.
///
/// `None` = nothing usable (no stored entry, or an expired token whose refresh
/// failed or is forbidden by the ADR 0015 public-client guard). The request
/// then goes out unauthenticated and the server's 401 marks the entry
/// `NeedsAuth` — the honest fallback, and the same path a missing token already
/// takes.
///
/// A FREE function (not a method): `ensure_connected` calls it while `entry`
/// (a `self.servers` borrow) and `def` (an `entry.def` borrow) are live, so a
/// `&self` receiver would be a double borrow.
///
/// CANCELLATION: this future sits inside the `mcp` tool arm's `select!` against
/// the TURN token (`harness/loop/tools.rs`), so a Stop drops it wherever it
/// happens to be — including between "the auth server consumed our refresh
/// token" and "we persisted the rotated one". The refresh is therefore run on a
/// DETACHED task that owns its persist (see [`refresh_and_persist`]): dropping
/// this future cannot drop that task, so a completed rotation is always written.
/// The token seam AND the refresh seam, built together.
///
/// Both halves exist because a `TokenProvider` is a SNAPSHOT: it resolves the
/// token once, while the connection is built, and hands back that same value on
/// every later read. A request that outlives the token's TTL therefore cannot be
/// repaired by re-reading it — the replay would send the identical expired token
/// and be rejected identically. The refresher is what re-runs the expiry check
/// and the grant.
///
/// The refresher re-reads the credentials FILE rather than reusing the
/// `stored` entry captured at connect time: a `refresh` in another Worker (or
/// the Settings page's `auth`) may have rotated the refresh token since, and
/// spending a consumed one is what lands a server in `NeedsAuth` for no reason.
async fn usable_token_seams(
    server_name: &str,
    auth_file: &Path,
) -> Option<(TokenProvider, TokenRefresher)> {
    let mut map = oauth::load_credentials(auth_file);
    let stored = map.remove(server_name)?;
    let token = if stored.is_expired(oauth::now_epoch_secs()) {
        eprintln!("mcp: {server_name}'s stored token is expired — trying the refresh_token grant");
        // The ADR 0015 guard lives INSIDE `oauth::refresh` (a client with no
        // secret returns `None` before it touches the network) — this call site
        // must not grow its own copy of that decision.
        refresh_and_persist(stored, server_name.to_string(), auth_file.to_path_buf()).await?
    } else {
        stored.token
    };
    let provider: TokenProvider = {
        let token = token.clone();
        Box::new(move || Some(token.clone()))
    };
    // The refresher: an async seam, so the grant is AWAITED on the caller's own
    // runtime. It is deliberately NOT a `block_on` bridge — that panics inside a
    // Tokio worker ("Cannot start a runtime from within a runtime", measured),
    // which would turn every mid-session 401 into a crash.
    let name = server_name.to_string();
    let path = auth_file.to_path_buf();
    let refresher: TokenRefresher = Box::new(move || {
        let name = name.clone();
        let path = path.clone();
        Box::pin(async move {
            let mut map = oauth::load_credentials(&path);
            let Some(fresh) = map.remove(&name) else {
                // The entry is GONE (another Worker's teardown, or a manual edit).
                // Nothing to spend, so this is the honest "cannot refresh".
                return None;
            };
            if !fresh.is_expired(oauth::now_epoch_secs()) {
                // Someone already refreshed it — hand back the live token and skip
                // the grant rather than spending a refresh token that did not need
                // spending.
                return Some(fresh.token);
            }
            refresh_and_persist(fresh, name, path).await
        })
    });
    Some((provider, refresher))
}

/// Run the `refresh_token` grant for `stored` and PERSIST the result, on a task
/// the caller cannot cancel — the invariant is that **a completed rotation is
/// never dropped on the floor**.
///
/// Why it has to be a task and not just an `.await`: the caller is cancellable
/// by construction (the `mcp` tool arm races the whole flow against the turn
/// token), so any `await` inside this function is a place a Stop can strand it.
/// A `tokio::spawn`ed task is detached — dropping our `JoinHandle` does not
/// abort it — so the refresh runs to completion and writes its own result even
/// when the tool call that asked for it was cancelled. The caller still awaits
/// the join, because on the normal path it needs the new token for this
/// connection; the detached task is what makes that await safe to abandon.
///
/// The alternative the review offered — "await the refresh uncancellably" — is
/// not available from here: the `select!` is the caller's, and it drops this
/// future on a Stop no matter what this function does. Detaching achieves the
/// same guarantee (the rotation survives) with BETTER stop-latency (a Stop
/// returns immediately; the write lands a moment later). The margin that decides
/// how often this code runs at all is documented on
/// [`oauth::TOKEN_EXPIRY_MARGIN_SECS`], including why the grant is not raced
/// against a cancel token and why "return the stored token on cancel" is not an
/// option.
///
/// Honest limits of the detach:
/// - it needs a runtime that outlives the call (true in production: the Worker's
///   `new_multi_thread` runtime, `run_worker`; the tests use the `multi_thread`
///   flavour), and
/// - the caller no longer sees the token if it was dropped — which is fine, the
///   tool call it served is gone; the NEXT connect reads the persisted token.
///
/// And one the detach makes slightly more likely: the write can land AFTER a
/// newer write for the SAME server (an `auth` that finished while this grant was
/// still in flight). The merge keeps every OTHER server's entry; this server's
/// entry is last-writer-wins, so the worst case is one server holding the older
/// of two valid tokens — which costs a refresh (or, if the auth server revoked
/// it, one `auth`), never a torn file and never another server's credentials.
///
/// And because the task is detached, its FAILURE is invisible by construction:
/// nobody else holds the handle, so `refresh_and_persist` is the one place that
/// can notice the task died, and it reports every way that can happen (see
/// [`refresh_failure_note`]) — a silent `None` here is exactly the "lost a
/// rotation without anyone knowing" the detach was meant to end.
async fn refresh_and_persist(
    stored: oauth::StoredAuth,
    server_name: String,
    auth_file: PathBuf,
) -> Option<String> {
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
    else {
        // Not a lost rotation (nothing was spent yet), but it is why this
        // session will not refresh, and that is worth one line.
        eprintln!("mcp: {server_name}: building the refresh client failed — the stored token stays as it is");
        return None;
    };
    // `server_name` moves into the task, so the report gets its own copy.
    let reported_name = server_name.clone();
    let task = tokio::spawn(async move {
        let refreshed = oauth::refresh(&stored, &client).await?;
        let token = refreshed.token.clone();
        // Merge into the LIVE file, not a snapshot taken before this round trip
        // (a concurrent `auth` may have replaced this very entry in the
        // meantime). A failed WRITE must not throw away a token we just earned:
        // use it for this connection and let the next attempt retry the write.
        if let Err(e) = oauth::store_credentials(&auth_file, &server_name, refreshed) {
            eprintln!("mcp: persisting the refreshed token failed: {e}");
        }
        Some(token)
    });
    report_refresh_join(&reported_name, task.await)
}

/// Await the detached refresh task and return its token, printing the reason
/// when there is none. Split from [`refresh_and_persist`] so the three ways an
/// awaited detached task can end are testable without a network round trip.
fn report_refresh_join(
    server_name: &str,
    outcome: Result<Option<String>, tokio::task::JoinError>,
) -> Option<String> {
    if let Some(note) = refresh_failure_note(server_name, &outcome) {
        eprintln!("{note}");
    }
    // The value contract with the caller is unchanged: a token, or `None`.
    // `unwrap_or_default` is that `None` — including for `Err`, where the task
    // died (panicked, or the runtime went away before it finished) and there is
    // nothing to hand back. The REPORT of why is the whole point of this
    // function and is already printed above; `refresh_failure_note` names each
    // arm separately, which is what `ok().flatten()` never did.
    outcome.unwrap_or_default()
}

/// The line explaining a detached refresh that produced no token, or `None`
/// when it produced one (a success is silent).
///
/// Every arm is named separately on purpose. `task.await.ok().flatten()` — the
/// shape this replaced — mapped BOTH the panic and the plain failed refresh to
/// `None` and printed nothing, so a panic in the detached task (the one place
/// the code runs a third party's JSON through `parse_token_response`) was
/// indistinguishable from "the auth server said no", from a log that said
/// nothing at all.
fn refresh_failure_note(
    server_name: &str,
    outcome: &Result<Option<String>, tokio::task::JoinError>,
) -> Option<String> {
    match outcome {
        Ok(Some(_)) => None,
        Ok(None) => Some(format!(
            "mcp: {server_name}'s refresh returned no token (the ADR 0015 public-client \
             guard, or a failed grant) — connecting unauthenticated, so a 401 will mark the \
             server as needing auth"
        )),
        Err(e) if e.is_panic() => Some(format!(
            "mcp: {server_name}'s detached refresh task DIED (a panic — the rotation it may \
             already have earned was not persisted); the stored token is unchanged and the \
             next connect retries"
        )),
        Err(e) => Some(format!(
            "mcp: {server_name}'s detached refresh task never completed ({e}) — the runtime \
             went away before it finished, so nothing was persisted"
        )),
    }
}

/// A one-shot test of a server definition (the Settings page's Test
/// action, ADR 0019): build a FRESH client (bypassing the manager's
/// entries — the manager is per-session, the Settings page is not),
/// `tools/list` (bounded by `timeout`), drop the client (a stdio child is
/// `kill_on_drop`). `Ok` = the tool count; `Err` = the error text (a
/// `needs-auth` / a network failure) surfaced verbatim.
pub async fn test_server(
    server_name: Option<&str>,
    def: &ServerDef,
    project_cwd: &Path,
    timeout: Duration,
) -> Result<usize, String> {
    let cancel = CancellationToken::new();
    let tools = match def {
        ServerDef::Stdio(def) => {
            let client = StdioClient::connect(def, project_cwd, timeout, &cancel).await?;
            let tools = client.list_tools(timeout, &cancel).await?;
            drop(client); // kill the child.
            tools
        }
        ServerDef::Http(def) => {
            // An OAuth server: the stored token for this server, if any
            // (refreshed first when expired — the same seam the manager uses;
            // `test_server` is a free function with no manager, so the real
            // credentials path is correct here).
            let seams = match (server_name, &def.auth) {
                (Some(n), AuthSpec::OAuth { .. }) => {
                    usable_token_seams(n, &oauth::auth_file_path()).await
                }
                _ => None,
            };
            let (get_token, refresher) = match seams {
                Some((p, r)) => (Some(p), Some(r)),
                None => (None, None),
            };
            let mut http = HttpClient::connect(def, timeout, &cancel, get_token).await?;
            if let Some(refresher) = refresher {
                http.with_token_refresher(refresher);
            }
            let client = http;
            let tools = client.list_tools(&cancel).await?;
            drop(client);
            tools
        }
    };
    Ok(tools.len())
}

/// Run the interactive OAuth flow for a server from outside an agent session
/// (e.g. from the Settings UI). Stores the resulting token in `mcp-auth.json`.
///
/// (T5/S3, E6) `open_requester` is now a parameter. This free function has no
/// manager to hold the seam, and its one production caller is the desktop's
/// `commands::settings::auth_mcp_server` — which passes the same
/// `crate::open::open` impl the manager gets. Passing it in (rather than leaving
/// a hard-coded opener here) is what keeps the crate `tauri`-free; desktop →
/// crate is the allowed direction.
pub async fn authenticate_server(
    server_name: &str,
    def: &ServerDef,
    open_requester: &dyn crate::OpenRequester,
) -> Result<String, String> {
    let ServerDef::Http(http_def) = def else {
        return Err(format!("{server_name} is not an HTTP server (no OAuth)"));
    };
    if !matches!(http_def.auth, AuthSpec::OAuth { .. }) {
        return Err(format!("{server_name} is not an OAuth server"));
    }
    let auth_server_url = match &http_def.auth {
        AuthSpec::OAuth {
            authorization_server_url,
            ..
        } => authorization_server_url.clone(),
        _ => None,
    };
    let cancel = CancellationToken::new();
    let open_browser: Box<dyn Fn(&str) + Send + Sync> = Box::new(|url: &str| {
        // Fire-and-forget, exactly as the pre-seam `production_open_browser`
        // was (`let _ = crate::open::open(url, None)`).
        let _ = open_requester.open(url);
    });
    let stored = oauth::authenticate(http_def, auth_server_url.as_deref(), &cancel, &open_browser)
        .await
        .map_err(|e| format!("{server_name}: {e}"))?;
    // Merged into the live file (see `oauth::store_credentials`) — the flow
    // above just spent a browser round trip, and a Worker's token refresh may
    // have written other entries in that window.
    oauth::store_credentials(&oauth::auth_file_path(), server_name, stored)?;
    Ok(format!("{server_name}: authenticated"))
}

#[cfg(test)]
mod tests {
    use super::super::types::{HttpDef, StdioDef};
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A temp `home_dir` + `project_cwd` with a `mcp.json` (a helper for the
    /// tests). Writes to the paths `load_servers` reads: `<home>/.pi/agent/
    /// mcp.json` (global) + `<project_cwd>/.pi/mcp.json` (project).
    fn manager_with(
        home_json: &str,
        project_json: Option<&str>,
    ) -> (McpManager, tempfile::TempDir) {
        let dir = tempfile::tempdir().expect("a temp dir");
        let home_dir = dir.path().to_path_buf();
        let project_cwd = dir.path().to_path_buf();
        let global_path = home_dir.join(".pi/agent/mcp.json");
        std::fs::create_dir_all(global_path.parent().expect("a parent dir"))
            .expect("creates the dir");
        std::fs::write(&global_path, home_json).expect("writes the home mcp.json");
        if let Some(p) = project_json {
            let project_path = project_cwd.join(".pi/mcp.json");
            std::fs::create_dir_all(project_path.parent().expect("a parent dir"))
                .expect("creates the dir");
            std::fs::write(&project_path, p).expect("writes the project mcp.json");
        }
        (McpManager::new(home_dir, project_cwd, None), dir)
    }

    /// A `mcp.json` with a single stdio server (the fake binary).
    fn stdio_server_json(bin: &std::path::Path) -> String {
        serde_json::json!({
            "mcpServers": { "a": { "command": bin.display().to_string() } }
        })
        .to_string()
    }

    #[test]
    fn status_no_servers() {
        let (manager, _dir) = manager_with("", None);
        assert_eq!(manager.status_lines(), vec!["No MCP servers configured."]);
    }

    #[test]
    fn status_lists_the_servers_disconnected() {
        let (manager, _dir) = manager_with(
            r#"{ "mcpServers": { "a": { "url": "http://x" }, "b": { "command": "echo" } } }"#,
            None,
        );
        assert_eq!(
            manager.status_lines(),
            vec!["a: Disconnected", "b: Disconnected"]
        );
    }

    #[test]
    fn status_shows_the_error_state() {
        let (manager, _dir) = manager_with(
            r#"{ "mcpServers": { "a": { "url": "http://127.0.0.1:1/mcp" } } }"#,
            None,
        );
        // A connect to a dead port → an `Error` state.
        let cancel = CancellationToken::new();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let result = rt
            .block_on(manager.connect("a", &cancel, Duration::from_secs(2)))
            .expect_err("a dead port is an error");
        assert!(!result.is_empty(), "the error is non-empty: {result}");
        // The status is `error (...)`.
        let line = manager.status_lines()[0].clone();
        assert!(line.starts_with("a: error ("), "an error state: {line}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn lazy_connect_then_reuse() {
        // A stdio server (the fake binary) — the first `call_tool` connects,
        // the second reuses (no reconnect).
        // The WORKSPACE ROOT's `target/debug` via the crate's ONE resolver
        // (T5/S3, Step A-bis): `CARGO_MANIFEST_DIR.parent()` was the repo root
        // while this file lived in `src-tauri/` and is `crates/` now, so the
        // pre-S3 spelling here would have spawned an ENOENT path — and this
        // spawner has no vacuity guard, so nothing but
        // `childproc::target_debug_dir_is_where_cargo_actually_builds` catches it.
        let bin =
            fulcrum_harness_core::test_support::target_debug_dir().join("fake_mcp_stdio_core");
        let (manager, _dir) = manager_with(&stdio_server_json(&bin), None);
        assert_eq!(manager.server_names(), vec!["a"]);
        // The first `call_tool` connects (lazy).
        let cancel = CancellationToken::new();
        let r = manager
            .call_tool(
                "a",
                "echo",
                &serde_json::json!({ "text": "hi" }),
                &cancel,
                Duration::from_secs(5),
            )
            .await
            .expect("the first call connects + calls");
        assert_eq!(r.text, "hi");
        // The state is now `Connected`.
        assert_eq!(manager.status_lines(), vec!["a: Connected"]);
        // The second `call_tool` reuses (no reconnect) — it still works.
        let r = manager
            .call_tool(
                "a",
                "echo",
                &serde_json::json!({ "text": "again" }),
                &cancel,
                Duration::from_secs(5),
            )
            .await
            .expect("the second call reuses the connection");
        assert_eq!(r.text, "again");
        manager.close_all().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn test_server_a_stdio_server_reports_the_tool_count() {
        // (ADR 0019) The Settings page's Test action: a one-shot connect +
        // `tools/list` (the fake binary — three canned tools).
        // The WORKSPACE ROOT's `target/debug` via the crate's ONE resolver
        // (T5/S3, Step A-bis): `CARGO_MANIFEST_DIR.parent()` was the repo root
        // while this file lived in `src-tauri/` and is `crates/` now, so the
        // pre-S3 spelling here would have spawned an ENOENT path — and this
        // spawner has no vacuity guard, so nothing but
        // `childproc::target_debug_dir_is_where_cargo_actually_builds` catches it.
        let bin =
            fulcrum_harness_core::test_support::target_debug_dir().join("fake_mcp_stdio_core");
        let def = ServerDef::Stdio(StdioDef {
            command: bin.display().to_string(),
            args: vec![],
            env: std::collections::BTreeMap::new(),
            cwd: None,
        });
        let count = test_server(
            None,
            &def,
            std::path::Path::new("."),
            Duration::from_secs(5),
        )
        .await
        .expect("the fake server answers");
        assert_eq!(count, 3);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn test_server_a_dead_port_is_an_error() {
        let def = ServerDef::Http(HttpDef {
            url: "http://127.0.0.1:1/mcp".to_string(),
            headers: std::collections::BTreeMap::new(),
            auth: AuthSpec::None,
        });
        let result = test_server(
            None,
            &def,
            std::path::Path::new("."),
            Duration::from_secs(2),
        )
        .await;
        assert!(result.is_err(), "a dead port is an error");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn close_all_disconnects() {
        // The WORKSPACE ROOT's `target/debug` via the crate's ONE resolver
        // (T5/S3, Step A-bis): `CARGO_MANIFEST_DIR.parent()` was the repo root
        // while this file lived in `src-tauri/` and is `crates/` now, so the
        // pre-S3 spelling here would have spawned an ENOENT path — and this
        // spawner has no vacuity guard, so nothing but
        // `childproc::target_debug_dir_is_where_cargo_actually_builds` catches it.
        let bin =
            fulcrum_harness_core::test_support::target_debug_dir().join("fake_mcp_stdio_core");
        let (manager, _dir) = manager_with(&stdio_server_json(&bin), None);
        let cancel = CancellationToken::new();
        manager
            .connect("a", &cancel, Duration::from_secs(5))
            .await
            .expect("connects");
        assert_eq!(manager.status_lines(), vec!["a: Connected"]);
        manager.close_all().await;
        // `close_all` → `Disconnected` (the client is dropped — the stdio
        // child is killed via `kill_on_drop`).
        assert_eq!(manager.status_lines(), vec!["a: Disconnected"]);
    }

    /// A raw-HTTP server that answers every request with a `401` (an OAuth
    /// server that requires a token — `None` → a 401 → `NeedsAuth`).
    async fn start_401_server() -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let addr = listener.local_addr().expect("the listener has an address");
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    return;
                };
                tokio::spawn(async move {
                    // Drain the request (headers + a bit of the body — a 401
                    // doesn't care about the body).
                    let mut buf = [0u8; 8192];
                    let _ = stream.read(&mut buf).await;
                    let response =
                        "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}";
                    let _ = stream.write_all(response.as_bytes()).await;
                });
            }
        });
        (format!("http://{addr}/mcp"), handle)
    }

    /// A minimal OAuth auth server for the `client_credentials` grant: the
    /// well-known metadata (pointing at its own `/token`) + a token endpoint.
    /// `client_credentials` is the one grant that needs NO browser and NO local
    /// callback, so this is all `oauth::authenticate` talks to.
    async fn start_auth_server() -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let addr = listener.local_addr().expect("the listener has an address");
        let base = format!("http://{addr}");
        let base_inner = base.clone();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    return;
                };
                let base = base_inner.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 8192];
                    let _ = stream.read(&mut buf).await;
                    let request = String::from_utf8_lossy(&buf).to_string();
                    let path = request
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .split_whitespace()
                        .nth(1)
                        .unwrap_or_default()
                        .to_string();
                    // Route by the request path (the same shape as the
                    // `oauth.rs` mock).
                    let body = if path.starts_with("/.well-known") {
                        serde_json::json!({
                            "authorization_endpoint": format!("{base}/authorize"),
                            "token_endpoint": format!("{base}/token"),
                        })
                        .to_string()
                    } else if path.starts_with("/token") {
                        serde_json::json!({
                            "access_token": "mock-access-token",
                            "expires_in": 3600,
                        })
                        .to_string()
                    } else {
                        "{}".to_string()
                    };
                    let status = if path.starts_with("/.well-known") || path.starts_with("/token") {
                        "200 OK"
                    } else {
                        "404 Not Found"
                    };
                    let response = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                });
            }
        });
        (base, handle)
    }

    /// (T5/S3, edge E6) The `OpenRequester` seam pin — THE test that keeps the
    /// MCP OAuth flow's browser step from silently landing on
    /// [`super::NoOpenRequester`].
    ///
    /// # Why a test and not a grep
    ///
    /// The seam's failure mode is silent by construction: `McpManager::new`
    /// defaults to `NoOpenRequester` (the safe default — it opens nothing), the
    /// call site discards the `Result` exactly as the pre-seam `let _ =
    /// crate::open::open(url, None)` did, and the flow still reports a usable
    /// error with the authorization URL in it. So an unwired manager does not
    /// crash and does not look broken; it just never opens a browser, and the
    /// OAuth flow hangs until the 5-minute callback timeout. A source grep would
    /// prove the wiring exists; this proves it is REACHED, which is the half a
    /// grep cannot see.
    ///
    /// # What it drives
    ///
    /// A real `authorization_code` flow through the real
    /// [`McpManager::authenticate`] — the `auth` action's own entry point — over
    /// a loopback mock auth server. The injected requester RECORDS the URL and
    /// then plays the browser (parse `redirect_uri` + `state`, GET the callback
    /// with a `code`), which is what lets the flow complete at all.
    ///
    /// # Verified non-vacuous
    ///
    /// Drop the `.with_open_requester(…)` from the manager (or make
    /// `authenticate_with` build its closure from `NoOpenRequester` instead of
    /// `self.open_requester`) and this fails: the callback is never hit, so
    /// `authenticate` returns `Err("the OAuth callback failed: …")`. The
    /// assertions below then fail on the recorded URL being empty rather than on
    /// a timeout, because the callback wait races the same failure.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_auth_action_opens_the_browser_through_the_seam() {
        use std::sync::Mutex;

        /// Records every URL the manager hands the seam, and plays the browser
        /// so the flow can finish (the same trick `oauth.rs`'s own
        /// `the_full_authorization_code_flow` uses for its `open_browser` seam).
        struct RecordingOpener {
            seen: Arc<Mutex<Vec<String>>>,
        }

        impl super::super::OpenRequester for RecordingOpener {
            fn open(&self, url: &str) -> Result<(), String> {
                self.seen.lock().unwrap().push(url.to_string());
                // Simulate the browser: hit the callback with a `code` + the
                // echoed `state`, so `callback.wait` resolves.
                let query = url.split('?').nth(1).unwrap_or_default();
                let mut redirect_uri = String::new();
                let mut state = String::new();
                for pair in query.split('&') {
                    let mut kv = pair.splitn(2, '=');
                    let k = kv.next().unwrap_or_default();
                    let v = kv.next().unwrap_or_default();
                    if k == "redirect_uri" {
                        redirect_uri = url_decode(v);
                    } else if k == "state" {
                        state = url_decode(v);
                    }
                }
                let callback_url = format!("{redirect_uri}?code=mock-code&state={state}");
                tokio::spawn(async move {
                    let client = reqwest::Client::new();
                    let _ = client.get(callback_url).send().await;
                });
                Ok(())
            }
        }

        let (auth_base, auth_server) = start_auth_server().await;
        // `manager_with` returns the manager + the temp dir it was built over;
        // the dir must outlive the manager, so the binding keeps both alive.
        let (manager, _dir) = manager_with(
            &serde_json::json!({
                "mcpServers": { "a": {
                    // A pre-registered `clientId` skips DCR, so the mock only
                    // needs the well-known metadata + the token endpoint.
                    "url": "http://127.0.0.1:1/mcp",
                    "auth": {
                        "clientId": "cid",
                        "clientSecret": "sec",
                        "authorizationServerUrl": auth_base,
                    },
                } }
            })
            .to_string(),
            None,
        );
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let auth_file = _dir.path().join("mcp-auth.json");
        let manager = Arc::new(
            manager
                .with_auth_file(auth_file.clone())
                .with_open_requester(Arc::new(RecordingOpener { seen: seen.clone() })),
        );

        let cancel = CancellationToken::new();
        // Bounded, so a BROKEN wiring fails in seconds rather than in the
        // callback's own 5-minute window. `oauth::authenticate` races the
        // callback wait against `cancel`, so if the seam never opens the browser
        // nothing hits the callback and this token ends the wait at 20 s with an
        // `Err`, which the `expect` below turns into the failure. The happy path
        // finishes in well under a second, so the timer never fires when the
        // wiring is correct; it exists purely so the RED case is cheap.
        let watchdog = cancel.clone();
        let _watchdog = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(20)).await;
            watchdog.cancel();
        });
        let result = manager
            .authenticate("a", &cancel)
            .await
            .expect("the authorization_code flow completes THROUGH the seam");
        assert_eq!(result, "a: authenticated");

        let opened = seen.lock().unwrap().clone();
        assert_eq!(
            opened.len(),
            1,
            "the `auth` action opened the browser EXACTLY once, through the \
             injected `OpenRequester` — zero means the manager fell back to \
             `NoOpenRequester` (the wiring is broken), more than one means it \
             opened twice"
        );
        let url = &opened[0];
        // The URL is the real authorization URL, not a placeholder: PKCE and
        // the loopback callback are both in it, which is only true if the seam
        // was handed the same string the pre-seam `production_open_browser` got.
        assert!(
            url.starts_with(&format!("{auth_base}/authorize?")),
            "the seam received the authorization endpoint: {url}"
        );
        assert!(
            url.contains("code_challenge=") && url.contains("code_challenge_method=S256"),
            "the URL carries the PKCE challenge (this is the flow's real URL): {url}"
        );
        assert!(
            url.contains("redirect_uri=http%3A%2F%2F127.0.0.1") && url.contains("state="),
            "the URL carries the loopback callback + the state: {url}"
        );
        // And the flow really finished: the token landed in the injected file.
        assert_eq!(
            oauth::load_credentials(&auth_file)
                .get("a")
                .map(|s| s.token.as_str()),
            Some("mock-access-token"),
            "the code the simulated browser delivered was exchanged for a token"
        );
        auth_server.abort();
    }

    /// (T5/S3, E6) The DEFAULT is a real default: a manager built with the plain
    /// `new` opens nothing rather than reaching for something. Pinned because
    /// `NoOpenRequester` returning `Ok` is what makes an unwired manager quiet,
    /// and the next reader needs to know that is a decision.
    #[test]
    fn an_unwired_manager_opens_nothing() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use super::super::OpenRequester as _;

        struct CountingOpener {
            hits: AtomicUsize,
        }
        impl super::super::OpenRequester for CountingOpener {
            fn open(&self, _url: &str) -> Result<(), String> {
                self.hits.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
        }

        let counter = Arc::new(CountingOpener {
            hits: AtomicUsize::new(0),
        });
        let manager = {
            let (m, _dir) = manager_with("{}", None);
            let _ = _dir;
            m.with_open_requester(counter.clone())
        };
        // The injected impl is STORED on the manager, and the manager is still
        // shared the way the harness shares it (`Arc<McpManager>`, with the
        // `auth` future spawned — so the seam must be `Send + Sync` for the
        // manager to remain so at all). That is the observable half of "the
        // field holds the injected impl"; the other half — that the field is
        // actually CONSULTED — is
        // `the_auth_action_opens_the_browser_through_the_seam` above.
        fn assert_send_sync_shared<T: Send + Sync>(_: &Arc<T>) {}
        let manager = Arc::new(manager);
        assert_send_sync_shared(&manager);
        // The field exists and holds the injected impl — the observable proof is
        // that the seam type is object-safe and storable on the manager at all,
        // plus the default's own contract:
        assert!(
            super::super::NoOpenRequester
                .open("https://example/authorize")
                .is_ok(),
            "`NoOpenRequester` reports `Ok` — an unwired manager must not read \
             as a failure at the `let _ =` call site, which is what keeps the \
             fire-and-forget behaviour identical to the pre-seam direct open"
        );
        assert_eq!(
            counter.hits.load(Ordering::Relaxed),
            0,
            "constructing a manager opens nothing"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn authenticating_clears_the_needs_auth_state() {
        // Issue #46: after the `auth` action reports `authenticated`, the
        // server must be reconnectable — a `NeedsAuth` state is never
        // auto-retried, so leaving it set keeps the server dead for the rest
        // of the session.
        //
        // Honest caveat: this test injects the credentials FILE path (via
        // `authenticate_with`, so it never writes the developer's real
        // `mcp-auth.json`). The READ side is injected too, since T7:
        // `ensure_connected` goes through `usable_token_provider(name,
        // &self.auth_file)`, so a manager built with `with_auth_file` would
        // read the same temp file. This test does NOT do that — it leaves the
        // manager on the real `oauth::auth_file_path()` and only asserts on what
        // `authenticate_with` WROTE, so step 6 is exact and step 7 asserts only
        // that the guard stopped firing. What this shape still cannot see: the
        // token the reconnect actually SENDS. `HttpClient::send_request` maps a
        // 401 on an OAuth server to `needs-auth` whether or not an
        // `Authorization` header went out, so the branch and its message are the
        // same either way — proving "the token from the injected file reached the
        // wire" needs the `with_auth_file` seam on this manager plus a
        // header-recording server (as `an_expired_token_is_refreshed…` does).
        let (mcp_url, mcp_server) = start_401_server().await;
        let (auth_base, auth_server) = start_auth_server().await;
        let (manager, _dir) = manager_with(
            &serde_json::json!({
                "mcpServers": { "a": {
                    "url": mcp_url,
                    "auth": {
                        "grantType": "client_credentials",
                        "clientId": "test-cid",
                        "authorizationServerUrl": auth_base,
                    },
                } }
            })
            .to_string(),
            None,
        );
        let cancel = CancellationToken::new();

        // Drive the server into the stuck state (a 401 → `NeedsAuth`).
        let r = manager
            .call_tool(
                "a",
                "echo",
                &serde_json::json!({}),
                &cancel,
                Duration::from_secs(2),
            )
            .await;
        assert!(r.is_err(), "a 401 → an error: {r:?}");
        assert_eq!(manager.status_lines(), vec!["a: NeedsAuth"]);

        // Authenticate (the injected credentials path — never the real one).
        let dir = tempfile::tempdir().expect("a temp dir");
        let auth_file = dir.path().join("mcp-auth.json");
        let result = manager
            .authenticate_with("a", &cancel, &auth_file)
            .await
            .expect("the client_credentials flow completes");
        assert_eq!(result, "a: authenticated");

        // The stuck state is gone: the entry is reconnectable, not `NeedsAuth`.
        assert_eq!(
            manager.status_lines(),
            vec!["a: Disconnected"],
            "auth leaves the server reconnectable, not stuck in NeedsAuth"
        );

        // The fresh token landed in the injected file.
        assert_eq!(
            oauth::load_credentials(&auth_file)
                .get("a")
                .map(|s| s.token.as_str()),
            Some("mock-access-token")
        );

        // The guard no longer fires: the 401 fake still answers `401` to
        // everything, so this attempt fails — but with a REAL connect attempt,
        // not the "not auto-retried" rejection.
        let r = manager
            .call_tool(
                "a",
                "echo",
                &serde_json::json!({}),
                &cancel,
                Duration::from_secs(2),
            )
            .await;
        let Err(e) = r else {
            panic!("the 401 server still rejects: {r:?}");
        };
        assert!(
            !e.contains("the server is in a"),
            "the not-auto-retried guard must not fire after auth: {e}"
        );
        assert!(
            e.contains("requires authentication"),
            "a real connect attempt was made: {e}"
        );
        assert_eq!(
            manager.status_lines(),
            vec!["a: NeedsAuth"],
            "a rejected reconnect re-marks NeedsAuth honestly"
        );

        mcp_server.abort();
        auth_server.abort();
    }

    /// A minimal auth server for the `refresh_token` grant: the well-known
    /// metadata (its own `/token`) + a token endpoint that answers per
    /// `succeeds` and RECORDS every form field it received (so a test can prove
    /// the `refresh_token` grant was used, and — with the request counter — that
    /// no request was made at all).
    ///
    /// The counter counts EVERY request to the auth server: a successful
    /// `oauth::refresh` makes TWO (the `discover` well-known GET, then the
    /// `/token` POST) — so it is only ever asserted at `0` (proof that nothing
    /// touched the network).
    async fn start_refresh_server(
        succeeds: bool,
    ) -> (
        String,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        std::sync::Arc<std::sync::atomic::AtomicU32>,
        tokio::task::JoinHandle<()>,
    ) {
        start_refresh_server_with(succeeds, Duration::ZERO).await
    }

    /// `start_refresh_server` with a `delay` on the `/token` answer (the
    /// cancelled-refresh test needs the grant to still be in flight when the
    /// caller is dropped).
    async fn start_refresh_server_with(
        succeeds: bool,
        delay: Duration,
    ) -> (
        String,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        std::sync::Arc<std::sync::atomic::AtomicU32>,
        tokio::task::JoinHandle<()>,
    ) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let addr = listener.local_addr().expect("the listener has an address");
        let base = format!("http://{addr}");
        let base_inner = base.clone();
        let recorded: std::sync::Arc<std::sync::Mutex<Vec<String>>> =
            std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded_inner = recorded.clone();
        let counter: std::sync::Arc<std::sync::atomic::AtomicU32> =
            std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let counter_inner = counter.clone();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    return;
                };
                let base = base_inner.clone();
                let recorded = recorded_inner.clone();
                let counter = counter_inner.clone();
                tokio::spawn(async move {
                    use tokio::io::AsyncReadExt;
                    // Read the whole request (headers + body — the form body
                    // follows the header block, so a single `read` is not
                    // enough).
                    let mut data = Vec::new();
                    let mut buf = [0u8; 8192];
                    loop {
                        let Ok(n) = stream.read(&mut buf).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        data.extend_from_slice(&buf[..n]);
                        if data.windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    }
                    let header_end = match data.windows(4).position(|w| w == b"\r\n\r\n") {
                        Some(p) => p,
                        None => return,
                    };
                    let headers = String::from_utf8_lossy(&data[..header_end + 4]).to_string();
                    let mut body = data[header_end + 4..].to_vec();
                    let content_length = headers
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                        })
                        .unwrap_or(0);
                    while body.len() < content_length {
                        let Ok(n) = stream.read(&mut buf).await else {
                            break;
                        };
                        if n == 0 {
                            break;
                        }
                        body.extend_from_slice(&buf[..n]);
                    }
                    counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let path = headers
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .split_whitespace()
                        .nth(1)
                        .unwrap_or_default()
                        .to_string();
                    let (status, body) = if path.starts_with("/.well-known") {
                        (
                            "200 OK",
                            serde_json::json!({
                                "authorization_endpoint": format!("{base}/authorize"),
                                "token_endpoint": format!("{base}/token"),
                            })
                            .to_string(),
                        )
                    } else if path.starts_with("/token") {
                        // Record every decoded `k=v` form field.
                        let body_str = String::from_utf8_lossy(&body).to_string();
                        for pair in body_str.split('&') {
                            let mut kv = pair.splitn(2, '=');
                            let k = kv.next().unwrap_or_default();
                            let v = kv.next().unwrap_or_default();
                            recorded
                                .lock()
                                .unwrap()
                                .push(format!("{}={}", k, url_decode(v)));
                        }
                        if succeeds {
                            if !delay.is_zero() {
                                // Hold the grant open (the auth server HAS
                                // consumed the refresh token by now — the
                                // rotated one is in this pending response).
                                tokio::time::sleep(delay).await;
                            }
                            (
                                "200 OK",
                                serde_json::json!({
                                    "access_token": "refreshed-access-token",
                                    "refresh_token": "rotated-refresh",
                                    "expires_in": 3600,
                                })
                                .to_string(),
                            )
                        } else {
                            ("400 Bad Request", "{}".to_string())
                        }
                    } else {
                        ("404 Not Found", "{}".to_string())
                    };
                    let response = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                });
            }
        });
        (base, recorded, counter, handle)
    }

    /// Percent-decode a form field (the `oauth.rs` mock's decoder).
    fn url_decode(s: &str) -> String {
        let bytes = s.as_bytes();
        let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                let hex = &s[i + 1..i + 3];
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).to_string()
    }

    /// An MCP-over-HTTP server that accepts a request only when its
    /// `Authorization` header carries `accepted` — everything else gets a `401`
    /// (which `HttpClient::send_request` maps to `needs-auth` because the def is
    /// OAuth). This is the "the stale token is dead, the fresh one works"
    /// scenario. Records every `Authorization` value it saw.
    async fn start_token_gated_server(
        accepted: &str,
    ) -> (
        String,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        tokio::task::JoinHandle<()>,
    ) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let addr = listener.local_addr().expect("the listener has an address");
        let accepted = accepted.to_string();
        let seen: std::sync::Arc<std::sync::Mutex<Vec<String>>> =
            std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen_inner = seen.clone();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    return;
                };
                let accepted = accepted.clone();
                let seen = seen_inner.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 8192];
                    let _ = stream.read(&mut buf).await;
                    let request = String::from_utf8_lossy(&buf).to_string();
                    let authorization = request
                        .lines()
                        .find(|l| l.to_lowercase().starts_with("authorization:"))
                        .map(|l| l.trim().to_string())
                        .unwrap_or_default();
                    seen.lock().unwrap().push(authorization.clone());
                    // Accept ONLY a header carrying the expected token. (Assert
                    // with `contains` in the tests: the client sends an OAuth
                    // token with no `Bearer ` prefix today — out of scope here.)
                    let (status, body) = if authorization.contains(accepted.as_str()) {
                        (
                            "200 OK",
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": 1,
                                "result": {
                                    "protocolVersion": "2025-06-18",
                                    "capabilities": {},
                                    "serverInfo": { "name": "fake", "version": "0" },
                                },
                            })
                            .to_string(),
                        )
                    } else {
                        ("401 Unauthorized", "{}".to_string())
                    };
                    let response = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                });
            }
        });
        (format!("http://{addr}/mcp"), seen, handle)
    }

    /// A stored-credentials file holding one entry (the refresh tests' setup).
    fn write_credentials(auth_file: &std::path::Path, entry: oauth::StoredAuth) {
        let mut map: std::collections::BTreeMap<String, oauth::StoredAuth> =
            std::collections::BTreeMap::new();
        map.insert("a".to_string(), entry);
        oauth::save_credentials(auth_file, &map).expect("writes the credentials");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn an_expired_token_is_refreshed_and_persisted_instead_of_needs_auth() {
        // Issue #68: an `mcp-auth.json` entry whose `expires_at` has passed is
        // refreshed + re-persisted on the next connect, instead of sending the
        // dead token and dropping the server into `NeedsAuth`.
        let (mcp_url, mcp_seen, mcp_server) =
            start_token_gated_server("refreshed-access-token").await;
        let (auth_base, auth_fields, _auth_counter, auth_server) = start_refresh_server(true).await;
        let dir = tempfile::tempdir().expect("a temp dir");
        let auth_file = dir.path().join("mcp-auth.json");
        write_credentials(
            &auth_file,
            oauth::StoredAuth {
                client_id: "cid".into(),
                client_secret: Some("sec".into()),
                token: "stale-access-token".into(),
                refresh_token: Some("stale-refresh".into()),
                expires_at: Some(oauth::now_epoch_secs() - 10),
                auth_server_url: auth_base.clone(),
                scope: None,
            },
        );
        let (mut manager, _dir) = manager_with(
            &serde_json::json!({
                "mcpServers": { "a": {
                    "url": mcp_url,
                    "auth": { "clientId": "cid", "clientSecret": "sec" },
                } }
            })
            .to_string(),
            None,
        );
        manager = manager.with_auth_file(auth_file.clone());
        let cancel = CancellationToken::new();

        manager
            .connect("a", &cancel, Duration::from_secs(5))
            .await
            .expect("the expired token is refreshed and the connect succeeds");
        assert_eq!(manager.status_lines(), vec!["a: Connected"]);

        // The FRESH token was the one sent (never the stale one). Assert with
        // `contains` — the OAuth header framing is out of this task's scope.
        let seen = mcp_seen.lock().unwrap().join("\n");
        assert!(
            seen.contains("refreshed-access-token"),
            "the refreshed token is the one sent: {seen}"
        );
        assert!(
            !seen.contains("stale-access-token"),
            "the stale token must not be sent: {seen}"
        );

        // Exactly ONE `refresh_token` grant was used (the recorded vec is only
        // written by `/token`, so one occurrence = one grant — the auth-server
        // request counter is 2 here: the `discover` GET + this POST).
        let fields = auth_fields.lock().unwrap().clone();
        assert_eq!(
            fields
                .iter()
                .filter(|f| f.as_str() == "grant_type=refresh_token")
                .count(),
            1,
            "exactly one refresh_token grant: {fields:?}"
        );
        assert!(
            fields.contains(&"refresh_token=stale-refresh".to_string()),
            "the stored refresh token was exchanged: {fields:?}"
        );

        // The refresh was PERSISTED (the next session does not re-run the flow).
        let persisted = oauth::load_credentials(&auth_file);
        let stored = persisted.get("a").expect("the entry is still there");
        assert_eq!(stored.token, "refreshed-access-token");
        assert_eq!(stored.refresh_token.as_deref(), Some("rotated-refresh"));
        assert!(
            stored
                .expires_at
                .is_some_and(|at| at > oauth::now_epoch_secs()),
            "the new expiry is in the future: {:?}",
            stored.expires_at
        );

        mcp_server.abort();
        auth_server.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_refresh_cancelled_mid_flight_still_persists_the_rotation() {
        // Finding 2: `usable_token_provider` runs inside the `mcp` tool arm's
        // `select!` against the TURN token, so a Stop drops this future
        // wherever it happens to be — including after the auth server has
        // consumed our refresh token and answered with a ROTATED one. Losing
        // that response leaves a dead token on disk and the server in
        // `NeedsAuth` (a full browser flow). The refresh therefore runs on a
        // detached task that writes its own result: dropping the caller cannot
        // drop the task.
        //
        // The auth server holds its `/token` answer open, so the caller is
        // guaranteed to be dropped while the grant is in flight.
        let (auth_base, auth_fields, _counter, auth_server) =
            start_refresh_server_with(true, Duration::from_millis(400)).await;
        let dir = tempfile::tempdir().expect("a temp dir");
        let auth_file = dir.path().join("mcp-auth.json");
        write_credentials(
            &auth_file,
            oauth::StoredAuth {
                client_id: "cid".into(),
                client_secret: Some("sec".into()),
                token: "stale-access-token".into(),
                refresh_token: Some("stale-refresh".into()),
                expires_at: Some(oauth::now_epoch_secs() - 10),
                auth_server_url: auth_base.clone(),
                scope: None,
            },
        );

        // Cancel the turn the flow is racing against, exactly the way the tool
        // arm does: `select!` on the turn token drops the provider future while
        // the grant is in flight, and the discarded branch's value is gone. The
        // stop is triggered by the auth server RECORDING the `/token` POST (not
        // by a sleep), so the grant is provably in flight when the caller dies.
        let turn = CancellationToken::new();
        let auth_file_for_call = auth_file.clone();
        let stopper = {
            let turn = turn.clone();
            let fields = auth_fields.clone();
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            tokio::spawn(async move {
                loop {
                    let sent = fields
                        .lock()
                        .unwrap()
                        .contains(&"grant_type=refresh_token".to_string());
                    if sent {
                        break;
                    }
                    assert!(
                        std::time::Instant::now() < deadline,
                        "the refresh grant was never attempted"
                    );
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                turn.cancel();
            })
        };
        let call = async move {
            tokio::select! {
                provider = usable_token_seams("a", &auth_file_for_call) => {
                    let _ = provider;
                    panic!("the refresh finished before the Stop — the drop was not mid-flight")
                }
                _ = turn.cancelled() => {}
            }
        };
        // The caller is dropped at the end of this statement, mid-refresh.
        call.await;
        stopper.await.expect("the stopper ran");
        // The Stop returned immediately (the caller did NOT wait for the grant,
        // which is still being held open), and nothing has been written yet.
        let fields_dropped = auth_fields.lock().unwrap().clone();
        assert!(
            fields_dropped.contains(&"grant_type=refresh_token".to_string()),
            "the refresh grant was in flight when the caller was dropped: {fields_dropped:?}"
        );
        assert_eq!(
            oauth::load_credentials(&auth_file)
                .get("a")
                .map(|s| s.token.as_str()),
            Some("stale-access-token"),
            "nothing is written before the response arrives"
        );

        // The detached task finishes the job the dropped caller could not: the
        // rotation lands, and the file stays a complete document.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let stored = oauth::load_credentials(&auth_file);
            if stored.get("a").map(|s| s.token.as_str()) == Some("refreshed-access-token") {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the cancelled-in-flight refresh never persisted its rotation"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let persisted = oauth::load_credentials(&auth_file);
        let stored = persisted.get("a").expect("the entry is still there");
        assert_eq!(stored.refresh_token.as_deref(), Some("rotated-refresh"));
        assert!(
            stored
                .expires_at
                .is_some_and(|at| at > oauth::now_epoch_secs()),
            "the new expiry is in the future: {:?}",
            stored.expires_at
        );

        auth_server.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_refresh_persist_does_not_clobber_an_entry_another_writer_saved() {
        // Finding 1's lost update, end to end: `map` used to be a snapshot taken
        // BEFORE the refresh round trip, so anything another writer saved during
        // that round trip — the Settings page's `auth`, another Worker's
        // refresh — was renamed away by our save. The persist now merges into
        // the file as it is on disk when the write happens.
        let (auth_base, auth_fields, _counter, auth_server) =
            start_refresh_server_with(true, Duration::from_millis(400)).await;
        let dir = tempfile::tempdir().expect("a temp dir");
        let auth_file = dir.path().join("mcp-auth.json");
        write_credentials(
            &auth_file,
            oauth::StoredAuth {
                client_id: "cid".into(),
                client_secret: Some("sec".into()),
                token: "stale-access-token".into(),
                refresh_token: Some("stale-refresh".into()),
                expires_at: Some(oauth::now_epoch_secs() - 10),
                auth_server_url: auth_base.clone(),
                scope: None,
            },
        );
        let file_for_call = auth_file.clone();
        let call =
            tokio::spawn(async move { usable_token_seams("a", &file_for_call).await.is_some() });

        // The other writer lands INSIDE the refresh's round trip (the same
        // window the snapshot used to straddle): a fresh token for a DIFFERENT
        // server, written through the same persist path the Settings page uses.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let sent = auth_fields
                .lock()
                .unwrap()
                .contains(&"grant_type=refresh_token".to_string());
            if sent {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the refresh grant was never attempted"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        oauth::store_credentials(
            &auth_file,
            "settings-page",
            oauth::StoredAuth {
                client_id: "cid-b".into(),
                client_secret: Some("sec-b".into()),
                token: "settings-token".into(),
                refresh_token: None,
                expires_at: Some(oauth::now_epoch_secs() + 3600),
                auth_server_url: auth_base.clone(),
                scope: None,
            },
        )
        .expect("the other writer saves");

        assert!(call.await.expect("the provider task runs"));

        let stored = oauth::load_credentials(&auth_file);
        assert_eq!(
            stored.get("a").map(|s| s.token.as_str()),
            Some("refreshed-access-token"),
            "our refresh landed"
        );
        assert_eq!(
            stored.get("settings-page").map(|s| s.token.as_str()),
            Some("settings-token"),
            "the entry another writer saved during the round trip survives"
        );

        auth_server.abort();
    }

    /// A `JoinError` from a task that really panicked (the runtime reports a
    /// panic; `JoinError` has no public constructor, so this is the only honest
    /// way to obtain one).
    async fn a_panicked_task() -> tokio::task::JoinError {
        let task = tokio::spawn(async move {
            panic!("the detached refresh blew up");
            #[allow(unreachable_code)]
            Some("never".to_string())
        });
        task.await.expect_err("a panicking task yields a JoinError")
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_died_refresh_task_is_named_rather_than_silently_none() {
        // Finding: `task.await.ok().flatten()` mapped a PANIC in the detached
        // refresh task to `None` — identical to "the auth server said no" — and
        // printed nothing. The detach's whole justification is that a rotation
        // is never lost silently, so a task that dies has to say so.
        //
        // Driven with REAL `JoinError`s rather than a mock: `is_panic()` /
        // `is_cancelled()` are what the code branches on, and only a real error
        // proves the branch is reached.
        let panicked = a_panicked_task().await;
        assert!(panicked.is_panic(), "the fixture is a panic");
        let note = refresh_failure_note("linear", &Err(panicked))
            .expect("a dead task is reported, not swallowed");
        assert!(
            note.contains("linear"),
            "the line names the server it belongs to: {note}"
        );
        assert!(
            note.to_lowercase().contains("panic"),
            "the line says the task DIED rather than failing a grant: {note}"
        );

        // The other way a detached task ends without a token: the runtime went
        // away (an aborted task yields the cancelled `JoinError`).
        let task = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(3600)).await;
            Some("never".to_string())
        });
        task.abort();
        let aborted = task.await.expect_err("an aborted task yields a JoinError");
        assert!(aborted.is_cancelled(), "the fixture is a cancellation");
        let note = refresh_failure_note("linear", &Err(aborted))
            .expect("a cancelled task is reported too");
        assert!(note.contains("linear"), "the line names the server: {note}");

        // A refresh that simply returned `None` (the ADR 0015 public-client
        // guard, or a rejected grant) is logged ONCE as well — the caller's
        // `None` is otherwise indistinguishable from all of the above.
        let note =
            refresh_failure_note("linear", &Ok(None)).expect("a no-token refresh is reported");
        assert!(note.contains("linear"), "the line names the server: {note}");
        assert!(
            note.contains("unauthenticated") || note.contains("NeedsAuth"),
            "the line says what happens next: {note}"
        );

        // A SUCCESS stays silent (this runs on the routine connect path).
        assert!(
            refresh_failure_note("linear", &Ok(Some("tok".to_string()))).is_none(),
            "a refresh that produced a token prints nothing"
        );

        // And `report_refresh_join` (the function the spawn site actually calls)
        // returns the token on success and `None` on every failure — the value
        // contract the caller depends on is unchanged by the added logging.
        assert_eq!(
            report_refresh_join("linear", Ok(Some("tok".to_string()))).as_deref(),
            Some("tok")
        );
        let quiet = a_panicked_task().await;
        assert!(report_refresh_join("whisper", Ok(None)).is_none());
        assert!(report_refresh_join("whisper", Err(quiet)).is_none());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_spawn_site_reports_through_the_shared_helper() {
        // The WIRING pin. `refresh_failure_note` is only worth anything if the
        // detached task's join goes through it, and that is exactly the line a
        // later "simplification" would restore to `task.await.ok().flatten()` —
        // the tests above would stay green while the panic went back to being
        // silent. So: read the spawn site's own source and require the call.
        //
        // Scoped to `refresh_and_persist`'s body (not the file), because the
        // file legitimately awaits other tasks. A source scan is a blunt
        // instrument: it catches the revert, it does not prove the call is
        // reached at runtime — which is what the real-`JoinError` test above is
        // for. Both halves are here on purpose.
        let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/manager.rs"))
            .expect("the manager source is readable from a test");
        let start = src
            .find("async fn refresh_and_persist(")
            .expect("refresh_and_persist exists");
        // The function ends at the first `\n}` (column 0) after its head.
        let end = src[start..]
            .find("\n}")
            .expect("refresh_and_persist has a closing brace");
        let body = &src[start..start + end];
        // Vacuity guard: finding the `tokio::spawn` proves the captured region
        // really is the function with the detached task (and reaches its join),
        // rather than an empty or mis-sliced slice that would pass any `!`
        // assertion for free.
        assert!(
            body.contains("tokio::spawn"),
            "the scanned region of `refresh_and_persist` ({end} bytes) does not contain the \
             detached task — the slice is wrong, so the checks below would prove nothing"
        );
        assert!(
            body.contains("report_refresh_join"),
            "`refresh_and_persist` must join through `report_refresh_join`, which is where \
             the dead-task line is printed"
        );
        assert!(
            !body.contains("ok().flatten()"),
            "`ok().flatten()` is the shape that discarded the JoinError — if the body still \
             contains it, a panic in the detached task is silent again"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_failed_refresh_lands_in_needs_auth() {
        // A refresh that fails (the auth server rejects it) degrades to the
        // existing fallback: no token → a 401 → `NeedsAuth` → the `auth`
        // action. And a failed refresh WRITES NOTHING (a transient auth-server
        // outage must not destroy a possibly-reusable refresh token).
        let (mcp_url, _mcp_seen, mcp_server) =
            start_token_gated_server("refreshed-access-token").await;
        let (auth_base, auth_fields, _counter, auth_server) = start_refresh_server(false).await;
        let dir = tempfile::tempdir().expect("a temp dir");
        let auth_file = dir.path().join("mcp-auth.json");
        write_credentials(
            &auth_file,
            oauth::StoredAuth {
                client_id: "cid".into(),
                client_secret: Some("sec".into()),
                token: "stale-access-token".into(),
                refresh_token: Some("stale-refresh".into()),
                expires_at: Some(oauth::now_epoch_secs() - 10),
                auth_server_url: auth_base.clone(),
                scope: None,
            },
        );
        let (mut manager, _dir) = manager_with(
            &serde_json::json!({
                "mcpServers": { "a": {
                    "url": mcp_url,
                    "auth": { "clientId": "cid", "clientSecret": "sec" },
                } }
            })
            .to_string(),
            None,
        );
        manager = manager.with_auth_file(auth_file.clone());
        let cancel = CancellationToken::new();

        let r = manager.connect("a", &cancel, Duration::from_secs(5)).await;
        assert!(r.is_err(), "a failed refresh → an error: {r:?}");
        let e = r.unwrap_err();
        assert!(
            e.contains("requires authentication"),
            "the existing needs-auth message: {e}"
        );
        assert_eq!(
            manager.status_lines(),
            vec!["a: NeedsAuth"],
            "a failed refresh still degrades to NeedsAuth"
        );

        // A refresh WAS attempted (no exact request count — `oauth::refresh`
        // makes two calls: the well-known `discover` + the `/token` POST).
        let fields = auth_fields.lock().unwrap().clone();
        assert!(
            fields.contains(&"grant_type=refresh_token".to_string()),
            "the refresh_token grant was attempted: {fields:?}"
        );
        assert!(
            fields.contains(&"refresh_token=stale-refresh".to_string()),
            "with the stored refresh token: {fields:?}"
        );

        // The credentials file is UNCHANGED (a failed refresh writes nothing).
        let kept = oauth::load_credentials(&auth_file);
        assert_eq!(
            kept.get("a").map(|s| s.token.as_str()),
            Some("stale-access-token"),
            "a failed refresh must not touch the stored entry"
        );

        mcp_server.abort();
        auth_server.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_token_without_an_expiry_is_never_refreshed() {
        // PASSING BEFORE the implementation too, on purpose: it pins behaviour
        // that must NOT regress — an entry with `expires_at: None` is never
        // refreshed (no round trip, no downgrade of a working token). Do not
        // "fix" it into asserting a refresh.
        let (mcp_url, _mcp_seen, mcp_server) = start_token_gated_server("stale-access-token").await;
        let (auth_base, auth_fields, counter, auth_server) = start_refresh_server(true).await;
        let dir = tempfile::tempdir().expect("a temp dir");
        let auth_file = dir.path().join("mcp-auth.json");
        write_credentials(
            &auth_file,
            oauth::StoredAuth {
                client_id: "cid".into(),
                client_secret: Some("sec".into()),
                token: "stale-access-token".into(),
                refresh_token: Some("stale-refresh".into()),
                expires_at: None,
                auth_server_url: auth_base.clone(),
                scope: None,
            },
        );
        let (mut manager, _dir) = manager_with(
            &serde_json::json!({
                "mcpServers": { "a": {
                    "url": mcp_url,
                    "auth": { "clientId": "cid", "clientSecret": "sec" },
                } }
            })
            .to_string(),
            None,
        );
        manager = manager.with_auth_file(auth_file.clone());
        let cancel = CancellationToken::new();

        manager
            .connect("a", &cancel, Duration::from_secs(5))
            .await
            .expect("the stored token works");
        assert_eq!(manager.status_lines(), vec!["a: Connected"]);
        assert_eq!(
            counter.load(std::sync::atomic::Ordering::Relaxed),
            0,
            "expires_at: None never spends a refresh round trip"
        );
        assert!(auth_fields.lock().unwrap().is_empty());

        mcp_server.abort();
        auth_server.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_public_client_is_never_auto_refreshed_end_to_end() {
        // The ADR 0015 guard at the CALL SITE (`oauth.rs` covers the guard
        // inside `refresh` itself). PASSING BEFORE the implementation too, on
        // purpose — it pins that a public client (no `clientSecret`) makes ZERO
        // auth-server requests: the guard short-circuits before `discover`, so
        // the degradation lands on the interactive flow, never a token POST the
        // auth server would reject with `invalid_client`.
        let (mcp_url, _mcp_seen, mcp_server) =
            start_token_gated_server("refreshed-access-token").await;
        let (auth_base, _auth_fields, counter, auth_server) = start_refresh_server(true).await;
        let dir = tempfile::tempdir().expect("a temp dir");
        let auth_file = dir.path().join("mcp-auth.json");
        write_credentials(
            &auth_file,
            oauth::StoredAuth {
                client_id: "cid".into(),
                client_secret: None,
                token: "stale-access-token".into(),
                refresh_token: Some("stale-refresh".into()),
                expires_at: Some(oauth::now_epoch_secs() - 10),
                auth_server_url: auth_base.clone(),
                scope: None,
            },
        );
        let (mut manager, _dir) = manager_with(
            // No `clientSecret` — the def and the stored entry tell the same
            // story (a pre-registered PUBLIC client).
            &serde_json::json!({
                "mcpServers": { "a": {
                    "url": mcp_url,
                    "auth": { "clientId": "cid" },
                } }
            })
            .to_string(),
            None,
        );
        manager = manager.with_auth_file(auth_file.clone());
        let cancel = CancellationToken::new();

        let r = manager.connect("a", &cancel, Duration::from_secs(5)).await;
        assert!(r.is_err(), "a public client's dead token → an error: {r:?}");
        assert_eq!(manager.status_lines(), vec!["a: NeedsAuth"]);
        assert_eq!(
            counter.load(std::sync::atomic::Ordering::Relaxed),
            0,
            "the ADR 0015 guard short-circuits before discover — zero auth-server calls"
        );

        mcp_server.abort();
        auth_server.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_needs_auth_server_is_not_auto_retried() {
        // An OAuth server that answers with a 401 → `NeedsAuth`. A
        // subsequent `call_tool` is NOT auto-retried (an explicit `auth` is
        // required).
        let (url, server) = start_401_server().await;
        let (manager, _dir) = manager_with(
            &serde_json::json!({
                "mcpServers": { "a": { "url": url, "auth": "oauth" } }
            })
            .to_string(),
            None,
        );
        let cancel = CancellationToken::new();
        // The first `call_tool` tries to connect (a 401 → `NeedsAuth`).
        let r = manager
            .call_tool(
                "a",
                "echo",
                &serde_json::json!({}),
                &cancel,
                Duration::from_secs(2),
            )
            .await;
        assert!(r.is_err(), "a 401 → an error: {r:?}");
        assert_eq!(manager.status_lines(), vec!["a: NeedsAuth"]);
        // A subsequent `call_tool` is NOT auto-retried (a `NeedsAuth` state).
        let r = manager
            .call_tool(
                "a",
                "echo",
                &serde_json::json!({}),
                &cancel,
                Duration::from_secs(2),
            )
            .await;
        let Err(e) = r else {
            panic!("a `NeedsAuth` state is not auto-retried (should be an error)");
        };
        assert!(
            e.contains("NeedsAuth"),
            "a `NeedsAuth` state is not auto-retried: {e}"
        );
        server.abort();
    }

    /// A `mcp.json` with TWO stdio servers (`a` + `b`), each a separate
    /// instance of the fake binary with its OWN `--name=` label — so every
    /// answer carries the label of the instance that produced it.
    fn two_stdio_server_json(bin: &std::path::Path) -> String {
        serde_json::json!({
            "mcpServers": {
                "a": { "command": bin.display().to_string(), "args": ["--name=A"] },
                "b": { "command": bin.display().to_string(), "args": ["--name=B"] },
            }
        })
        .to_string()
    }

    /// The REAL manager seams survive being awaited on a MULTI-THREAD runtime —
    /// the shape that panicked, and the reason the refresher seam is async.
    ///
    /// A review of this commit was right that a sync refresher bridging the async
    /// grant with `block_on` is a PANIC rather than a workaround: building and
    /// blocking a runtime inside a Tokio worker dies with "Cannot start a runtime
    /// from within a runtime" (measured — a
    /// `Builder::new_current_thread().build()` in a spawned task on a 2-thread
    /// runtime panics with that exact text). An earlier revision of this commit
    /// shipped exactly that, and the HTTP-layer test could not see it because its
    /// refresher was a stub that never built a runtime.
    ///
    /// This awaits the REAL seam on the caller's own multi-thread runtime — the
    /// production shape, since `send_request_with_refresh` runs inside a worker.
    /// A regression back to a `block_on` bridge reddens HERE, on the real seam,
    /// instead of only in a live session.
    ///
    /// The store holds an UNEXPIRED token, so the refresher takes the
    /// "already refreshed" path and spends no grant: the point is the await, not
    /// the network.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_real_seams_are_awaitable_on_a_multi_thread_runtime() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let auth_file = dir.path().join("mcp-auth.json");
        let stored = oauth::StoredAuth {
            client_id: "cid".into(),
            client_secret: Some("sec".into()),
            token: "live-token".into(),
            refresh_token: Some("rt".into()),
            // Comfortably in the future: the refresher must hand this back
            // WITHOUT running a grant (which would need a reachable auth server).
            expires_at: Some(oauth::now_epoch_secs() + 3600),
            auth_server_url: "https://auth.invalid".into(),
            scope: None,
        };
        oauth::store_credentials(&auth_file, "a", stored).expect("the store writes");

        let (provider, refresher) = usable_token_seams("a", &auth_file)
            .await
            .expect("the seams build");
        assert_eq!(
            provider().as_deref(),
            Some("live-token"),
            "the provider hands back the stored token"
        );

        // THE AWAIT. Reaching the assertion below at all IS the test: a nested
        // runtime panics before any value exists, so a `block_on` regression fails
        // here rather than returning a wrong token.
        let rotated = refresher().await;
        assert_eq!(
            rotated.as_deref(),
            Some("live-token"),
            "the refresher returns the live token and spends no grant when the token \
             is not expired"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn two_call_tools_on_different_servers_are_in_flight_concurrently() {
        // The acceptance test for the `&self` receiver lower: TWO `call_tool`s
        // on TWO DIFFERENT servers through ONE shared manager are in flight at
        // the same time.
        //
        // Why this proves overlap WITHOUT any timing: each server holds its
        // `hold` request unanswered until its `release` arrives (the fake's
        // order-independent pairing). The test spawns both holds as independent
        // tasks and only THEN sends both releases from the main task — so a
        // held call can only complete while the other held call is still
        // waiting, and neither release could have been sent before both spawns
        // were issued. A `&mut self` receiver could not express this shape at
        // all: the two spawns would both need to borrow the manager mutably,
        // and the main task's `release` would be a borrow error while the holds
        // are outstanding. That is the compile-side half of the proof.
        // The WORKSPACE ROOT's `target/debug` via the crate's ONE resolver
        // (T5/S3, Step A-bis): `CARGO_MANIFEST_DIR.parent()` was the repo root
        // while this file lived in `src-tauri/` and is `crates/` now, so the
        // pre-S3 spelling here would have spawned an ENOENT path — and this
        // spawner has no vacuity guard, so nothing but
        // `childproc::target_debug_dir_is_where_cargo_actually_builds` catches it.
        let bin =
            fulcrum_harness_core::test_support::target_debug_dir().join("fake_mcp_stdio_core");
        let (manager, _dir) = manager_with(&two_stdio_server_json(&bin), None);
        // Never touch the developer's real `mcp-auth.json` (both servers are
        // stdio, so nothing reads it — but the seam is the house rule).
        let manager =
            std::sync::Arc::new(manager.with_auth_file(_dir.path().join("mcp-auth.json")));
        assert_eq!(manager.server_names(), vec!["a", "b"]);
        let cancel = CancellationToken::new();
        let hold_bound = Duration::from_secs(10);

        // 1. Both servers answer an `echo` (the two lazy connects, both on the
        //    shared `&self` handle — the label prefix proves which answered).
        for (name, expected) in [("a", "A:hi"), ("b", "B:hi")] {
            let r = manager
                .call_tool(
                    name,
                    &format!("{name}_echo"),
                    &serde_json::json!({ "text": "hi" }),
                    &cancel,
                    Duration::from_secs(5),
                )
                .await
                .expect("the echo answers");
            assert_eq!(r.text, expected, "the labelled server answered");
            assert!(!r.is_error);
        }

        // 2. BOTH holds, spawned as independent tasks over their own `Arc`
        //    handles of the SAME manager. Neither can complete on its own —
        //    each waits for its server's `release`.
        let handle_a = {
            let manager = std::sync::Arc::clone(&manager);
            let cancel = cancel.clone();
            tokio::spawn(async move {
                manager
                    .call_tool("a", "a_hold", &serde_json::json!({}), &cancel, hold_bound)
                    .await
            })
        };
        let handle_b = {
            let manager = std::sync::Arc::clone(&manager);
            let cancel = cancel.clone();
            tokio::spawn(async move {
                manager
                    .call_tool("b", "b_hold", &serde_json::json!({}), &cancel, hold_bound)
                    .await
            })
        };

        // 3. NOW — while both holds are outstanding — release each server from
        //    the main task, on the manager's own handle.
        let ra = manager
            .call_tool(
                "a",
                "a_release",
                &serde_json::json!({}),
                &cancel,
                Duration::from_secs(5),
            )
            .await
            .expect("a's release is answered");
        let rb = manager
            .call_tool(
                "b",
                "b_release",
                &serde_json::json!({}),
                &cancel,
                Duration::from_secs(5),
            )
            .await
            .expect("b's release is answered");
        assert_eq!(ra.text, "A:released");
        assert_eq!(rb.text, "B:released");
        assert!(!ra.is_error && !rb.is_error);

        // 4. Both holds completed — each by the server that HELD it (the label
        //    prefix is the routing proof: `A:released` can only come from
        //    server `a`).
        let ha = handle_a
            .await
            .expect("task a runs")
            .expect("a's hold completes");
        let hb = handle_b
            .await
            .expect("task b runs")
            .expect("b's hold completes");
        assert_eq!(ha.text, "A:released", "a's hold answered from a");
        assert_eq!(hb.text, "B:released", "b's hold answered from b");
        assert!(!ha.is_error && !hb.is_error);

        // The handle is still usable afterwards, on the same non-`mut` binding.
        let r = manager
            .call_tool(
                "a",
                "a_echo",
                &serde_json::json!({ "text": "hi" }),
                &cancel,
                Duration::from_secs(5),
            )
            .await
            .expect("the manager still works after the burst");
        assert_eq!(r.text, "A:hi");

        // Teardown resets BOTH entries (and `close_all` is `&self` + await, so
        // it runs on the shared handle with no `&mut` of the manager).
        manager.close_all().await;
        assert_eq!(
            manager.status_lines(),
            vec!["a: Disconnected", "b: Disconnected"]
        );
    }
}
