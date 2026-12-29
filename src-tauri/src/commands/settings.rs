//! The Settings IPC surface: the `#[tauri::command]` wrappers over the
//! `crate::config` service (the `settings.json` model + I/O live there —
//! this module is the IPC layer only) + the wire DTOs (`ModelDto`,
//! `KnownProviderDto`, `ProviderBudgetDto`, `ProviderBudgetDtoResponse`).

use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;
use tauri::State;

use crate::agent::harness::{tool_specs, Model};
use crate::agent::provider_auth::{budget, BudgetPoller};
use crate::agent::{SessionManager, SettingsError};
use crate::config::{load_settings, write_settings, KnownProvider, Settings, KNOWN_PROVIDERS};

/// Read the settings. Always succeeds (see `load_settings`); the `Result`
/// is kept for command-shape stability but is never `Err`.
#[tauri::command]
pub async fn get_settings(
    state: State<'_, Arc<SessionManager>>,
) -> Result<Settings, SettingsError> {
    Ok(load_settings(state.config_dir()))
}

/// Persist the settings (overwrites the file).
///
/// (Fulcrum T3) After a SUCCESSFUL write, the three live-reload fields are
/// PUSHED to every live Worker (`push_config_update`). This is the production
/// trigger for the `config-update` frame, and it is the reason the Worker was
/// allowed to stop reading `settings.json`: the per-turn
/// `PermissionContext::refresh` re-read (ADR 0030 Deviation 4) and the
/// per-dispatch `agentOverrides` re-read (ADR 0023) are replaced by this push,
/// so "edit Settings, it applies at the next prompt, no restart" still holds.
/// Without this call the frame exists and nothing sends it — every test of the
/// frame would pass while the property stayed broken.
///
/// BEST-EFFORT and deliberately unchecked: the file is already written by the
/// time the push runs, so a session whose Worker is mid-teardown must not turn
/// a SAVE that succeeded into an error the Settings UI reports. A Worker that
/// is not running has nothing to reload; it picks the values up from the
/// envelope when its next session starts.
#[tauri::command]
pub async fn save_settings(
    state: State<'_, Arc<SessionManager>>,
    settings: Settings,
) -> Result<(), SettingsError> {
    // The delivered-count is discarded: a save must not fail because a Worker
    // was mid-teardown (see the doc above).
    save_settings_and_push(&state, &settings).await.map(|_| ())
}

/// The `save_settings` body, factored out so the PUSH TRIGGER is testable:
/// `tauri::State` cannot be constructed in a unit test (the repo's own note in
/// `commands::update`'s tests records the same wall), and "the save actually
/// pushes" is exactly the property a green suite would otherwise fake. A test
/// calls THIS with a real `SessionManager` and a real attached Worker.
///
/// Returns the number of Workers the push reached — discarded by the command
/// (best-effort), asserted on by the test.
pub(crate) async fn save_settings_and_push(
    state: &Arc<SessionManager>,
    settings: &Settings,
) -> Result<usize, SettingsError> {
    write_settings(state.config_dir(), settings).map_err(SettingsError::SaveFailed)?;
    Ok(state.push_config_update(settings).await)
}

/// The effective catalog's models (the frontend's Default-model select +
/// the provider rows' discovery status).
/// `force_refresh` = a provider id whose discovery cache entry is bypassed
/// (the settings page's refresh affordance); `None` = cached.
#[tauri::command]
pub async fn list_models(
    state: State<'_, Arc<SessionManager>>,
    force_refresh: Option<String>,
) -> Result<Vec<ModelDto>, SettingsError> {
    // (issue #129) `execute_helpers = false`: the BOOT seed never spawns a
    // `!command` key helper; every interactive caller passes `true`.
    let catalog = state
        .effective_catalog(force_refresh.as_deref(), false)
        .await;
    // (#85) A refresh must reach LIVE sessions, not just new ones: the context
    // window is copied into each session's `AgentLoop` at spawn, so without this
    // a corrected window is invisible to every running session (and, since that
    // same window is the compaction threshold's input, the session silently
    // over-compacts). Scoped to the refreshed provider — a plain cached read
    // (`force_refresh: None`, the settings page's initial load) pushes nothing.
    if let Some(provider_id) = force_refresh.as_deref() {
        let refreshed: Vec<crate::agent::harness::catalog::Model> = catalog
            .models
            .iter()
            .filter(|m| m.provider == provider_id)
            .cloned()
            .collect();
        state.refresh_live_models(&refreshed).await;
    }
    Ok(catalog.models.iter().map(ModelDto::from).collect())
}

/// The camelCase wire shape (the `Model` struct itself is NOT renamed —
/// `capabilities_json` embeds composed keys, not `Model`, so a DTO here
/// is the safe choice over renaming the struct). Wire-out-only by design
/// (no `Deserialize` — the command only returns it).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelDto {
    pub id: String,
    pub provider: String,
    pub context_window: u32,
    pub supports_thinking: bool,
    pub thinking_levels: Vec<String>,
    /// The tool-support marker — the picker's REASON cue (an unselectable model on a
    /// supported wire is a different sentence from one with no tool support).
    pub supports_tools: bool,
    /// `Model::is_selectable()` — the STATE. Projected, never recomputed here: a second
    /// copy of the predicate is how a picker starts offering a model the catalog refuses.
    pub selectable: bool,
}

impl From<&Model> for ModelDto {
    fn from(m: &Model) -> Self {
        Self {
            id: m.id.clone(),
            provider: m.provider.clone(),
            context_window: m.context_window,
            supports_thinking: m.supports_thinking,
            thinking_levels: m.thinking_levels.clone(),
            supports_tools: m.supports_tools,
            selectable: m.is_selectable(),
        }
    }
}

/// The tool names a Session can be advertised, sorted (the Settings page's
/// enabled-tools checkbox list) — the COMPOSED set, both owners.
///
/// ADR 0102 §2.3 names this as one of the two read sites that must switch to the
/// composed set or the ownership claim is a slogan. The other is the engine's
/// `advertised_tool_specs`. Composition is `tool_specs()` (the crate's 19
/// **Engine tool**s) ++ [`crate::agent::host_tools::host_tool_specs`] (this repo's
/// 9 **Host tool**s) — the same two halves the engine composes onto a Session's
/// advertised set from `StartEnv.host_tools`. Reading only the crate's list here
/// silently omitted every host tool: the "advertised to the model, invisible to
/// Settings" split, and board verbs a user could not disable through
/// `enabled_tools`.
///
/// STATELESS (no `tauri::State` param — the command needs no state: BOTH halves are
/// free functions, and a host spec is a static description, not a handle on the
/// `Db`; the host tool's SUBSTANCE reaches the `Db` at call time, over the
/// `HostToolCall` frame). That is also why the frontend's `listTools()` wrapper and
/// `App.tsx`'s boot `Promise.all` do not move with this change.
#[tauri::command]
pub async fn list_tools() -> Result<Vec<String>, SettingsError> {
    let mut names: Vec<String> = tool_specs()
        .into_iter()
        .chain(crate::agent::host_tools::host_tool_specs())
        .map(|t| t.name)
        .collect();
    names.sort(); // deterministic UI order
    Ok(names)
}

/// The camelCase wire shape (the `KnownProvider` itself is NOT renamed —
/// a DTO, the `ModelDto` pattern). Wire-out-only by design (no
/// `Deserialize` — the command only returns it).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownProviderDto {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub api: String,
    pub key_url: String,
}

impl From<&KnownProvider> for KnownProviderDto {
    fn from(k: &KnownProvider) -> Self {
        Self {
            id: k.id.into(),
            name: k.name.into(),
            base_url: k.base_url.into(),
            api: k.api.as_str().into(),
            key_url: k.key_url.into(),
        }
    }
}

/// The known-providers catalog (the Settings' picker's data source —
/// ADR 0024). STATELESS (no `tauri::State` param — the `list_tools`
/// pattern: the command needs no state).
#[tauri::command]
pub async fn list_known_providers() -> Result<Vec<KnownProviderDto>, SettingsError> {
    Ok(KNOWN_PROVIDERS.iter().map(KnownProviderDto::from).collect())
}

/// The OFF check, run BEFORE `classify_server`.
///
/// `classify_server` returns `None` for three different reasons — `disabled:
/// true`, a legacy `type: "sse"`, and an entry with neither a `url` nor a
/// `command` — and both MCP commands below collapsed all three into "need a
/// `url` or a `command`". That sentence is FALSE about a deliberately
/// switched-off entry: it reports the user's own choice as a broken config.
/// `SettingsError::Other` renders `{0}` bare, so the sentence stands alone —
/// `InvalidMcpServer` would wrap it in "invalid MCP server entry (…)", which
/// is the very claim this check exists to stop making. The predicate mirrors
/// `classify_server`'s `as_bool() == Some(true)`, so a non-bool
/// `"disabled": "yes"` is NOT off — and the Settings row agrees.
///
/// `auth_mcp_server` shares this check, and its copy is REACHABLE without the
/// OAuth stack: the pre-check returns BEFORE `classify_server`, so a
/// `disabled: true` entry never reaches `authenticate_server`, never opens a
/// browser and never touches a socket. `auth_mcp_server` is a plain `async fn`
/// (the `test_mcp_server` precedent — `#[tauri::command]` does not prevent
/// direct invocation), so the second call site is pinned too, by
/// `the_off_precheck_runs_in_auth_mcp_server_too_before_any_oauth_call`. That
/// test matters because a shared helper invites exactly the copy-paste
/// regression it now catches: a pre-check pushed below `classify_server` here,
/// or dropped from this call site alone, leaves every `test_mcp_server` test
/// green.
fn disabled_mcp_server_error(entry: &Value) -> Option<SettingsError> {
    let off = entry
        .as_object()
        .and_then(|m| m.get("disabled"))
        .and_then(Value::as_bool)
        == Some(true);
    off.then(|| {
        SettingsError::Other("this server is switched off — turn it on to test it".to_string())
    })
}

/// Test ONE MCP server definition (the Settings page's Test action, ADR
/// 0019): a one-shot bounded connect + `tools/list`. `Ok` = the tool
/// count; `Err` = the error text (surfaced verbatim in the row — a
/// `needs-auth` / a network failure). The entry is the `settings.json`
/// `mcpServers` entry VERBATIM (pi's shape — classified, not re-shaped).
#[tauri::command]
pub async fn test_mcp_server(name: Option<String>, entry: Value) -> Result<u32, SettingsError> {
    if let Some(err) = disabled_mcp_server_error(&entry) {
        return Err(err);
    }
    let def = archimedes_codes_harness_mcp::types::classify_server(&entry).ok_or_else(|| {
        SettingsError::InvalidMcpServer("need a `url` or a `command`".to_string())
    })?;
    let timeout = std::time::Duration::from_secs(10);
    archimedes_codes_harness_mcp::manager::test_server_with_identity(
        name.as_deref(),
        &def,
        Path::new("."),
        timeout,
        &crate::agent::client_identity(),
    )
    .await
    .map(|n| n as u32)
    .map_err(SettingsError::McpTestFailed)
}

/// Run interactive OAuth authentication for an MCP server (Settings UI).
#[tauri::command]
pub async fn auth_mcp_server(name: String, entry: Value) -> Result<String, SettingsError> {
    if let Some(err) = disabled_mcp_server_error(&entry) {
        return Err(err);
    }
    let def = archimedes_codes_harness_mcp::types::classify_server(&entry).ok_or_else(|| {
        SettingsError::InvalidMcpServer("need a `url` or a `command`".to_string())
    })?;
    // (T5/S3, edge E6) `authenticate_server` moved to `fulcrum-core` with `mcp`
    // and the browser-opening step became an injected `OpenRequester`, because
    // `crate::open` is `tauri` and cannot move. This is the seam's ONLY
    // out-of-`agent/` call site, so it is the one file outside `agent/` this
    // sub-step touches — the plan's acceptance line ("zero edits to the 20
    // outside-`agent/` files") cannot survive a signature change on a function
    // this file calls, and passing the desktop's own opener is the minimal edit
    // that keeps the behaviour: the Settings page's Authenticate button still
    // reaches `crate::open::open(url, None)`, the ONE External-open policy.
    archimedes_codes_harness_mcp::manager::authenticate_server_with_identity(
        &name,
        &def,
        crate::open::desktop_open_requester().as_ref(),
        &crate::agent::client_identity(),
    )
    .await
    .map_err(SettingsError::McpAuthFailed)
}

/// Test ONE Search provider: one canned query, reporting the hit count or the
/// error. Mirrors `test_mcp_server` — a 10 s bound, the error text
/// surfaced VERBATIM (it is the actionable one: a 401, a 429, a SearXNG
/// instance without `json` in `enabled_formats`).
#[tauri::command]
pub async fn test_search_provider(
    provider: String,
    settings: serde_json::Value,
) -> Result<usize, SettingsError> {
    use crate::agent::web::config::{WebConfig, SEARCH_PROVIDERS};
    use crate::config::WebSettings;

    if !SEARCH_PROVIDERS.contains(&provider.as_str()) {
        return Err(SettingsError::UnknownSearchProvider(
            provider,
            SEARCH_PROVIDERS.join(", "),
        ));
    }

    let web_settings: WebSettings = if let Some(web_val) = settings.get("web") {
        serde_json::from_value(web_val.clone()).unwrap_or_default()
    } else {
        serde_json::from_value(settings.clone()).unwrap_or_default()
    };

    let web_config = WebConfig::from_web_settings(Some(&web_settings));

    let providers = crate::agent::web::providers::registry::all_providers();
    let target = providers
        .iter()
        .find(|p| p.id() == provider)
        .ok_or_else(|| {
            SettingsError::UnknownSearchProvider(provider.clone(), SEARCH_PROVIDERS.join(", "))
        })?;

    if !target.is_available(&web_config) {
        return Err(SettingsError::SearchNotConfigured(provider));
    }

    let timeout = std::time::Duration::from_secs(10);
    let cancel = tokio_util::sync::CancellationToken::new();
    let opts = crate::agent::web::providers::types::SearchOpts {
        provider: Some(provider.clone()),
        ..Default::default()
    };

    let outcome = tokio::time::timeout(
        timeout,
        crate::agent::web::providers::registry::execute_search(
            &["fulcrum".to_string()],
            &opts,
            &web_config,
            &cancel,
        ),
    )
    .await
    .map_err(|_| SettingsError::SearchTimeout(provider))?
    .map_err(SettingsError::SearchFailed)?;

    Ok(outcome.results.len())
}

/// (ADR 0030 Task 5) Whether a `Sandboxed` `bash` can actually be confined
/// here: Linux + a kernel that enforces Landlock. Everywhere else `false`
/// (the sandbox module is not even compiled), and the tier FAILS CLOSED — so
/// Settings must grey the option out and say why rather than offer a choice
/// that only produces errors. STATELESS (the `list_tools` pattern).
#[tauri::command]
pub async fn shell_sandbox_available() -> Result<bool, SettingsError> {
    Ok(crate::agent::tools::shell_sandbox_available())
}

// ── the interactive provider login (issue #126, T5) ───────────────────────
//
// The Rust command surface for LiteLLM's three-tier interactive login. The flow
// LOGIC lives in `agent/provider_auth::{litellm_oauth, cli_sso}` (these commands
// are thin wrappers — the `auth_mcp_server` pattern: call the flow, map `Err` →
// `SettingsError::Other`, return the DTO), and the wire DTOs are declared THERE
// and re-exported HERE, so the type the flow produces and the type T8 renders are
// ONE type (the deviation from the plan's "declare the DTO in this module" is
// recorded in the commit message — a DTO declared in the IPC layer would force
// the flow module to depend on the IPC layer).
//
// STATELESS (no `tauri::State` — the `list_tools` pattern): the provider row's
// `baseUrl` comes from the renderer and the store path resolves inside via
// `provider_auth::store::auth_file_path()` (ruling R3: the platform DATA dir,
// beside `mcp-auth.json`). The flow functions take the path as a parameter, so
// the tests drive them against a scratch dir and nothing here can reach the real
// store from a test.

/// The login's wire steps, re-exported as this module's wire surface (the
/// `ModelDto` pattern: camelCase, Serialize-only). T8's TypeScript mirrors THIS.
pub use crate::agent::provider_auth::{ProviderLoginStep, TeamDto};

/// Run LiteLLM's PKCE DCR login (falling back to the CLI SSO device flow when
/// discovery or dynamic client registration is unavailable).
///
/// BLOCKS until the browser callback completes (up to 10 minutes) — the
/// `auth_mcp_server` shape, which T8's "signing in…" badge pattern already
/// assumes. Returns `Authenticated`, or the `DevicePending` step whose code the
/// UI shows while it polls [`provider_login_sso_poll`].
#[tauri::command]
pub async fn provider_login_oauth(
    provider_id: String,
    base_url: String,
) -> Result<ProviderLoginStep, SettingsError> {
    let cancel = tokio_util::sync::CancellationToken::new();
    // The ADR 0051 opener seam — `crate::open` is the ONE opener policy and it is
    // callable from Rust (the MCP OAuth flow's `production_open_browser`
    // precedent). NO opener plugin is added to Rust for this.
    let open_browser: Box<dyn Fn(&str) + Send + Sync> = Box::new(|url| {
        let _ = crate::open::open(url, None);
    });
    crate::agent::provider_auth::litellm_oauth::login_with_identity(
        &provider_id,
        &base_url,
        &crate::agent::provider_auth::store::auth_file_path(),
        &open_browser,
        &cancel,
        &crate::agent::client_identity(),
    )
    .await
    .map_err(SettingsError::Other)
}

/// Run the direct OIDC PKCE login for a provider row (Settings UI; the button
/// itself is T8's — this is the command it calls, issue #127).
///
/// `config` is the row's `oidc` object VERBATIM (`{ issuer, clientId, scope?,
/// redirectPorts? }`) rather than a re-read of the saved settings: the flow must
/// run against the exact values the user is looking at, and load-patch-save would
/// round-trip a stale copy.
///
/// BLOCKS until the browser callback completes (up to 10 minutes) — the
/// `auth_mcp_server` shape. `Ok` is the `"{providerId}: authenticated"` string;
/// `Err` is one of the three OIDC `SettingsError` kinds, and an
/// `oidc_auth_failed` message carries the authorize URL when no callback port
/// could bind (ADR 0018's manual-completion path).
#[tauri::command]
pub async fn provider_login_oidc(
    provider_id: String,
    config: Value,
) -> Result<String, SettingsError> {
    // The ADR 0051 opener seam — `crate::open` is the ONE opener policy, and the
    // second argument is `cwd`, so `None` means URL pass-through (a path-join can
    // never mangle an authorize URL).
    let open_browser: Box<dyn Fn(&str) + Send + Sync> = Box::new(|url| {
        let _ = crate::open::open(url, None);
    });
    provider_login_oidc_with(
        &provider_id,
        config,
        &crate::agent::provider_auth::store::auth_file_path(),
        &open_browser,
    )
    .await
}

/// The command's tested CORE (all four artifacts injected: the id, the config,
/// the STORE PATH, the opener). The `#[tauri::command]` wrapper above is the thin
/// shell that supplies the production store path and the real opener — the
/// `auth_mcp_server` / `authenticate_server` split, so NO test path can reach
/// `crate::open::open` or the real data-dir store (ruling R3: the real store is
/// `dirs::data_dir()/archimedes/provider-auth.json`; a test passes a scratch path).
pub(crate) async fn provider_login_oidc_with(
    provider_id: &str,
    config: Value,
    store_path: &Path,
    open_browser: &(dyn Fn(&str) + Send + Sync),
) -> Result<String, SettingsError> {
    use crate::agent::provider_auth::{oidc, store};
    let oidc_config: crate::config::OidcConfig = serde_json::from_value(config)
        .map_err(|e| SettingsError::InvalidOidcConfig(e.to_string()))?;
    let cancel = tokio_util::sync::CancellationToken::new();
    let session = oidc::authenticate_oidc(&oidc_config, &cancel, open_browser)
        .await
        .map_err(SettingsError::OidcAuthFailed)?;
    let credential = oidc::credential_from_session(&session, &oidc_config);
    store::store_credential(
        store_path,
        provider_id,
        store::ProviderCredential::Oidc(credential),
    )
    .map_err(SettingsError::OidcStoreFailed)?;
    Ok(format!("{provider_id}: authenticated"))
}

/// One device-flow poll TICK (the legacy CLI SSO tier): `GET
/// {base}/sso/cli/poll/{login_id}` with the `x-litellm-cli-poll-secret` header.
///
/// ONE tick, deliberately — the 2 s cadence (`cli_sso::SSO_POLL_INTERVAL`) is
/// driven by T8's timer so the user code stays on screen and the invoke never
/// blocks (plan §4f). `team_id` is the SECOND poll that IS the team-selection
/// round-trip (the proxy reads the choice as a `?team_id=` query param on this
/// SAME endpoint — verified against LiteLLM's source; there is no team-choice
/// POST for a desktop client): pass `None` for a plain tick, or the chosen id
/// after a `ChooseTeam` step (or use [`provider_login_sso_choose_team`], which is
/// the same request with the id required).
///
/// An expired/unknown session (`400`) or a rejected secret (`403`) is TERMINAL:
/// the error text says to restart the login, and the UI must stop polling.
///
/// `provider_id` is required (DEVIATION from the plan's §4f signature, which
/// omitted it): the store is keyed by PROVIDER id (`resolve_bearer` looks the row
/// up by `provider.id`), so a credential stored under the device `login_id` could
/// never be served. The UI has the id in hand — it started the login for a row.
#[tauri::command]
pub async fn provider_login_sso_poll(
    provider_id: String,
    login_id: String,
    poll_secret: String,
    base_url: String,
    team_id: Option<String>,
) -> Result<ProviderLoginStep, SettingsError> {
    let client = crate::agent::provider_auth::cli_sso::poll_client();
    let session = crate::agent::provider_auth::cli_sso::DeviceSession {
        login_id: login_id.clone(),
        poll_secret: poll_secret.clone(),
        user_code: String::new(),
        expires_in: None,
        verification_uri_complete: None,
    };
    let outcome = crate::agent::provider_auth::cli_sso::poll_once(
        &base_url,
        &session,
        team_id.as_deref(),
        &client,
    )
    .await
    .map_err(SettingsError::Other)?;
    device_step_from_outcome(&base_url, &provider_id, &login_id, &poll_secret, outcome)
}

/// The interactive team choice (a `TeamDto` from the last `ChooseTeam` step):
/// ONE re-poll with `?team_id=<id>` — the verified wire.
#[tauri::command]
pub async fn provider_login_sso_choose_team(
    provider_id: String,
    login_id: String,
    poll_secret: String,
    base_url: String,
    team_id: String,
) -> Result<ProviderLoginStep, SettingsError> {
    let client = crate::agent::provider_auth::cli_sso::poll_client();
    let session = crate::agent::provider_auth::cli_sso::DeviceSession {
        login_id: login_id.clone(),
        poll_secret: poll_secret.clone(),
        user_code: String::new(),
        expires_in: None,
        verification_uri_complete: None,
    };
    let outcome =
        crate::agent::provider_auth::cli_sso::choose_team(&base_url, &session, &team_id, &client)
            .await
            .map_err(SettingsError::Other)?;
    device_step_from_outcome(&base_url, &provider_id, &login_id, &poll_secret, outcome)
}

/// Paste a token from `{base}/sso/key/generate`. With `mint_virtual_key`, FIRST
/// `POST {base}/key/generate` with `Authorization: Bearer <token>` and an EMPTY
/// `{}` body (the verified mint wire) and store the minted key; ANY mint failure
/// degrades to storing the pasted token (a virtual-key generation failure must
/// never fail the paste).
#[tauri::command]
pub async fn provider_login_paste_token(
    provider_id: String,
    base_url: String,
    token: String,
    mint_virtual_key: bool,
) -> Result<ProviderLoginStep, SettingsError> {
    let client = crate::agent::provider_auth::cli_sso::poll_client();
    crate::agent::provider_auth::cli_sso::store_pasted(
        &base_url,
        &provider_id,
        &token,
        mint_virtual_key,
        &crate::agent::provider_auth::store::auth_file_path(),
        &client,
    )
    .await
    .map(|_| ProviderLoginStep::Authenticated)
    .map_err(SettingsError::Other)
}

/// Turn one device-flow poll outcome into the step T8 renders, storing the
/// credential when the flow is ready. The `poll_secret` is re-carried on the
/// interactive steps so the UI can round-trip it (it is a bearer for the poll
/// endpoint and it dies with the session — the same trust level as an MCP server
/// entry holding its headers).
fn device_step_from_outcome(
    base_url: &str,
    provider_id: &str,
    login_id: &str,
    poll_secret: &str,
    outcome: crate::agent::provider_auth::cli_sso::PollOutcome,
) -> Result<ProviderLoginStep, SettingsError> {
    use crate::agent::provider_auth::cli_sso::PollOutcome;
    match outcome {
        PollOutcome::Ready { .. } => {
            crate::agent::provider_auth::cli_sso::store_device_token(
                &crate::agent::provider_auth::store::auth_file_path(),
                provider_id,
                base_url,
                &outcome,
            )
            .map_err(SettingsError::Other)?;
            Ok(ProviderLoginStep::Authenticated)
        }
        PollOutcome::NeedsTeam(teams) => Ok(ProviderLoginStep::ChooseTeam {
            login_id: login_id.to_string(),
            poll_secret: poll_secret.to_string(),
            teams: teams
                .into_iter()
                .map(|t| TeamDto {
                    team_id: t.team_id,
                    team_alias: t.team_alias,
                })
                .collect(),
        }),
        // Still waiting on the browser leg: the step re-carries the code + link
        // so a renderer can keep them on screen (the UI holds the state; the
        // command stays stateless). `userCode` is EMPTY here on purpose — the
        // proxy never echoes the code back on a poll (it is issued by `start`
        // only, §11a), so the renderer keeps the one it was given rather than
        // blanking it with a fabricated value.
        PollOutcome::Pending => Ok(ProviderLoginStep::DevicePending {
            login_id: login_id.to_string(),
            poll_secret: poll_secret.to_string(),
            user_code: String::new(),
            verification_url: crate::agent::provider_auth::cli_sso::verification_url(
                base_url, login_id,
            ),
        }),
    }
}

// ── the spend/budget read (issue #132, T7) ─────────────────────────────────
//
// The DTO + command T8's Settings section consumes. The POLLING lives in
// `agent::provider_auth::budget` (the refresher loop's add-on owns the cadence
// and the denial memory); this module only reshapes the ledger into the wire and
// offers the one-hop on-demand refresh. The bearer is T1's resolver, reached
// through `run_budget_tick` — this command re-resolves NO credential itself
// (interface §4).

/// ONE budget figure row the Settings page can render (or hide). Wire-out only
/// (the `ModelDto` pattern: camelCase, `Serialize`-only — no `Deserialize`).
///
/// `entitled` is the load-bearing UI discriminator: `true` means the hop was
/// attempted and READ BACK data. A hop the key may not read is omitted from the
/// wire entirely rather than sent as an `entitled: false` row — "not offered" is
/// the ABSENCE of a row, which is the frontend's existing empty-state pattern
/// and can never be mistaken for a failure the user must react to.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderBudgetDto {
    /// Which endpoint this row describes: `"key"` | `"user"` | `"team"`.
    pub level: String,
    /// The request was attempted and read back data (the entitlement signal).
    pub entitled: bool,
    /// The row's label: the user id or the team alias (`None` for the key row,
    /// whose alias the proxy does not name here).
    pub label: Option<String>,
    pub spend: Option<f64>,
    pub max_budget: Option<f64>,
    /// `maxBudget - spend` — only when BOTH are known and the budget is
    /// positive (an unlimited key has no remaining to show).
    pub remaining: Option<f64>,
    /// The ISO8601 budget-reset instant as the proxy reported it.
    pub budget_reset_at: Option<String>,
}

/// One provider's budget rows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderBudgetDtoResponse {
    pub provider_id: String,
    pub rows: Vec<ProviderBudgetDto>,
}

/// The facts → wire mapping. A `None` fact (denied, rate-limited, unreachable,
/// or never polled) contributes NO row; a team list contributes one row each.
///
/// **Why this is a function and not the `impl From<&BudgetFacts> for
/// Vec<ProviderBudgetDto>` it used to be (T7/S7.2).** `BudgetFacts` now lives in
/// `archimedes-codes-harness-core`, so that impl would name a foreign trait (`From`) with a
/// foreign type on the left (`&BudgetFacts`) and only `Vec` — also foreign —
/// before any local type: `E0117`, the orphan rule. Moving a type across a
/// package boundary therefore forbids the desktop from implementing a `From`
/// conversion *for* it. A plain function is the same mapping with the same body;
/// `Vec::from(&f)` becomes `budget_rows(&f)`. Behaviour is identical (both call
/// sites and the pin test below run the same code).
fn budget_rows(facts: &crate::agent::provider_auth::budget::BudgetFacts) -> Vec<ProviderBudgetDto> {
    use crate::agent::provider_auth::budget::BudgetFacts as Facts;
    let mut rows: Vec<ProviderBudgetDto> = Vec::new();
    let Facts { key, user, teams } = facts;
    if let Some(key) = key {
        rows.push(ProviderBudgetDto {
            level: crate::agent::provider_auth::budget::BudgetEndpoint::KeyInfo
                .level()
                .to_string(),
            entitled: true,
            label: None,
            spend: key.spend,
            max_budget: key.max_budget,
            remaining: key.remaining,
            budget_reset_at: key.budget_reset_at.clone(),
        });
    }
    if let Some(user) = user {
        rows.push(ProviderBudgetDto {
            level: crate::agent::provider_auth::budget::BudgetEndpoint::UserInfo
                .level()
                .to_string(),
            entitled: true,
            label: user.user_id.clone(),
            spend: user.spend,
            max_budget: user.max_budget,
            remaining: user.remaining,
            budget_reset_at: user.budget_reset_at.clone(),
        });
    }
    for team in teams {
        rows.push(ProviderBudgetDto {
            level: crate::agent::provider_auth::budget::BudgetEndpoint::TeamInfo
                .level()
                .to_string(),
            entitled: true,
            label: team.team_alias.clone().or_else(|| team.team_id.clone()),
            spend: team.spend,
            max_budget: team.max_budget,
            remaining: team.remaining,
            budget_reset_at: team.budget_reset_at.clone(),
        });
    }
    rows
}

/// The per-provider spend/budget rows (T8's read; the Settings-page MOUNT fetch,
/// not an App-boot fetch).
///
/// `force_refresh = Some(provider_id)` runs ONE on-demand poll of that provider
/// first (the row's refresh affordance); `None` serves the poller's latest
/// facts, which the refresher loop re-arms every
/// [`crate::agent::provider_auth::budget::BUDGET_POLL_INTERVAL_MILLIS`].
///
/// THE degrade contract (interface §1): this command NEVER errors because an
/// endpoint was unentitled — that row is simply absent (and the denial memory
/// keeps the hop quiet). A poller that is not managed at all (a test app built
/// through the `setup_dirs*` test seams, which start no loop) answers
/// `Ok(vec![])`: "nothing offered", never an error the UI would have to explain.
/// `force_refresh` on a provider the poller does not know is likewise a no-op,
/// not an error.
///
/// STATELESS apart from the ledger handle: no `tauri::State<Arc<SessionManager>>`
/// (the `list_tools` precedent — the command needs no session state, only the
/// managed ledger, which it reads through `AppHandle::try_state` BECAUSE that is
/// what makes the absent-ledger degrade expressible: a `State<_>` parameter for
/// state a test app never manages would fail the invoke instead of answering
/// `Ok(vec![])`.
#[tauri::command]
pub async fn get_provider_budget(
    app: tauri::AppHandle,
    force_refresh: Option<String>,
) -> Result<Vec<ProviderBudgetDtoResponse>, SettingsError> {
    use tauri::Manager as _;
    let poller = match app.try_state::<Arc<std::sync::Mutex<BudgetPoller>>>() {
        Some(managed) => managed.inner().clone(),
        // No ledger managed ⇒ no loop ⇒ no facts. The empty answer IS the
        // degrade (a Settings section that renders nothing beats an error).
        None => return Ok(Vec::new()),
    };

    if let Some(provider_id) = force_refresh.as_deref() {
        // ONE bounded client for the on-demand hop (the discovery ladder's
        // shape). `execute_helpers = false`: an on-demand budget read is reached
        // from the Settings page, and interface §4's seeding gate says a read
        // must not spawn a `!command` key helper — a helper-keyed row simply
        // reports no budget until the background loop (which passes `true`)
        // fills it in.
        let client = reqwest::Client::new();
        budget::run_budget_tick(&poller, &client, Some(provider_id), false).await;
    }

    // The rows come from the ledger snapshot taken under a SHORT lock (no
    // `await` inside it — the loop writes the same mutex).
    let provider_ids: Vec<String> = match poller.lock() {
        Ok(guard) => guard.provider_ids(),
        Err(poisoned) => poisoned.into_inner().provider_ids(),
    };
    let mut out = Vec::with_capacity(provider_ids.len());
    for provider_id in provider_ids {
        let rows: Vec<ProviderBudgetDto> = match poller.lock() {
            Ok(guard) => guard
                .facts(&provider_id)
                .map(budget_rows)
                .unwrap_or_default(),
            Err(poisoned) => poisoned
                .into_inner()
                .facts(&provider_id)
                .map(budget_rows)
                .unwrap_or_default(),
        };
        out.push(ProviderBudgetDtoResponse { provider_id, rows });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    // ── the budget DTO wire shape (issue #132) ──────────────────────────────

    /// The facts → wire mapping, pinned as the CONTRACT T8 renders against:
    /// camelCase keys, one row per entitled hop, and an unentitled hop ABSENT
    /// (never an `entitled: false` row a UI would render as a failure).
    #[test]
    fn provider_budget_rows_are_camelcase_and_only_cover_entitled_hops() {
        use crate::agent::provider_auth::budget::{BudgetFacts, KeyBudget, TeamBudget};

        let facts = BudgetFacts {
            key: Some(KeyBudget {
                spend: Some(2.5),
                max_budget: Some(10.0),
                remaining: Some(7.5),
                budget_reset_at: Some("2026-01-01T00:00:00Z".into()),
            }),
            // The user hop was DENIED ⇒ `None` ⇒ no row at all.
            user: None,
            teams: vec![TeamBudget {
                team_id: Some("team-a".into()),
                team_alias: Some("Research".into()),
                spend: Some(100.0),
                max_budget: Some(500.0),
                remaining: Some(400.0),
                budget_reset_at: None,
            }],
        };
        let rows: Vec<ProviderBudgetDto> = budget_rows(&facts);
        let response = ProviderBudgetDtoResponse {
            provider_id: "gw".into(),
            rows,
        };
        let json = serde_json::to_value(&response).expect("serializes");

        assert_eq!(json["providerId"], "gw", "camelCase on the envelope");
        assert_eq!(
            json["rows"].as_array().expect("rows").len(),
            2,
            "the denied user hop contributes NO row: {json}"
        );
        let key = &json["rows"][0];
        assert_eq!(key["level"], "key");
        assert_eq!(key["entitled"], true, "a read-back hop IS entitled");
        assert_eq!(key["maxBudget"], 10.0);
        assert_eq!(key["budgetResetAt"], "2026-01-01T00:00:00Z");
        assert_eq!(key["remaining"], 7.5);
        assert_eq!(key["label"], serde_json::Value::Null, "no invented label");
        let team = &json["rows"][1];
        assert_eq!(team["level"], "team");
        assert_eq!(
            team["label"], "Research",
            "a team row is labelled by its alias (the id is the fallback)"
        );
        assert_eq!(team["budgetResetAt"], serde_json::Value::Null);

        // The empty ledger: no facts at all ⇒ an empty row set (the UI's
        // not-offered state), never an error and never a placeholder row.
        let empty: Vec<ProviderBudgetDto> = budget_rows(&BudgetFacts::default());
        assert!(empty.is_empty(), "nothing read ⇒ nothing rendered");
    }

    // ── the interactive-login wire DTOs (issue #126) ───────────────────────

    #[test]
    fn provider_login_step_serializes_camelcase_with_a_status_tag() {
        // T8 renders each variant off the `status` tag, so the tag name and the
        // camelCase field names ARE the contract. Serialize-only (the command
        // never receives this).
        let json = |step: &ProviderLoginStep| serde_json::to_value(step).expect("serializes");

        let auth = json(&ProviderLoginStep::Authenticated);
        assert_eq!(
            auth["status"], "authenticated",
            "the unit tag is camelCased"
        );
        assert_eq!(
            auth.as_object().expect("an object").len(),
            1,
            "a unit variant carries only its tag: {auth}"
        );

        let pending = json(&ProviderLoginStep::DevicePending {
            login_id: "cli-abc".into(),
            poll_secret: "secret".into(),
            user_code: "ABCD-EFGH".into(),
            verification_url: "https://gw/sso/key/generate?source=litellm-cli&key=cli-abc".into(),
        });
        assert_eq!(pending["status"], "devicePending", "the tag is camelCase");
        assert_eq!(pending["loginId"], "cli-abc");
        assert_eq!(pending["pollSecret"], "secret");
        assert_eq!(pending["userCode"], "ABCD-EFGH", "the code the user reads");
        assert_eq!(
            pending["verificationUrl"],
            "https://gw/sso/key/generate?source=litellm-cli&key=cli-abc"
        );

        let choose = json(&ProviderLoginStep::ChooseTeam {
            login_id: "cli-abc".into(),
            poll_secret: "secret".into(),
            teams: vec![TeamDto {
                team_id: "team-a".into(),
                team_alias: "Alpha".into(),
            }],
        });
        assert_eq!(choose["status"], "chooseTeam");
        assert_eq!(choose["loginId"], "cli-abc");
        assert_eq!(choose["teams"][0]["teamId"], "team-a");
        assert_eq!(choose["teams"][0]["teamAlias"], "Alpha");
    }

    #[test]
    fn team_dto_serializes_camelcase() {
        let json = serde_json::to_value(TeamDto {
            team_id: "t".into(),
            team_alias: "Alias".into(),
        })
        .expect("serializes");
        assert_eq!(json["teamId"], "t");
        assert_eq!(json["teamAlias"], "Alias");
        // Exactly two keys — a stray field would be a wire change T8 must opt into.
        assert_eq!(json.as_object().expect("an object").len(), 2);
    }

    #[tokio::test]
    async fn list_tools_lists_the_engine_tools_and_the_host_tools_together() {
        // The command is stateless (no `tauri::State` param — it cannot be
        // constructed in a unit test, and it needs no state: BOTH halves of the
        // composed list are free functions), so it is called directly.
        let names = list_tools().await.expect("the composed tool list builds");
        // Sorted (deterministic UI order).
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
        // The ENGINE tools — the crate's 19.
        for name in ["bash", "read", "edit", "write", "subagent"] {
            assert!(
                names.iter().any(|n| n == name),
                "missing engine tool {name} in {names:?}"
            );
        }
        // The HOST tools — the desktop's eight, and the half this assertion exists
        // for. ADR 0102 §2.3: read the crate's `tool_specs()` alone and Settings
        // silently omits every host tool, which splits the surface into "advertised
        // to the model, invisible to Settings" and makes the host verbs
        // un-disableable through `enabled_tools`. A SUBSET-shaped assertion here is
        // the whole point — the pre-ADR-0102 version of this test passed with all
        // of them missing, because it named no host verb.
        //
        // THIS LOOP IS THE ONLY THING THAT NOTICES A NEW HOST VERB REACHING SETTINGS.
        // The loop above is a subset check and the length check below is COMPUTED from
        // `host_tool_specs().len()`, so a verb added to the specs passes both without
        // this list being touched — which is exactly how `mark_done` would have slipped
        // in un-noticed. Every new host verb goes here.
        //
        // `specstream_search` is the ninth, and it is the one a person most needs this
        // loop for: it is the only verb in the list that SPENDS MONEY per call ($5 per
        // 1,000 searches at the vendor's metered rate), so a verb the model is
        // advertised that Settings cannot see is a metered door no one can shut. ADR
        // 0121's own Consequences name `enabled_tools` as the working control for a
        // Host verb, because `narrow` cannot filter one and a `permission:` block
        // naming one is parsed and never enforced.
        for name in concat!(
            "mark_done specstream_search list_mailboxes search_mail get_conversation ",
            "get_message_attachment save_mail_draft organize_mail"
        )
        .split_whitespace()
        {
            assert!(
                names.iter().any(|n| n == name),
                "missing HOST tool {name} in {names:?} — a tool the model is \
                 advertised that Settings cannot see cannot be disabled"
            );
        }
        // The two halves are DISJOINT and BOTH are counted: the length is the sum,
        // so a host spec that shadowed an engine name (which the engine refuses at
        // compose time) shows up here as a doubled name, and a dropped half as a
        // short list. Neither is visible to the two loops above.
        assert_eq!(
            names.len(),
            tool_specs().len() + crate::agent::host_tools::host_tool_specs().len(),
            "the Settings list is the engine's specs ++ the desktop's host specs, \
             each name once"
        );
    }

    #[tokio::test]
    async fn list_known_providers_returns_the_20_templates() {
        // The command is stateless (no `tauri::State` param — the `list_tools`
        // pattern), so it is called directly.
        let providers = list_known_providers()
            .await
            .expect("the catalog is built-in");
        assert_eq!(providers.len(), 23, "the builtin catalog has 23 templates");
        // Every `api` is a harness wire API (ADR 0024).
        for p in &providers {
            assert!(
                matches!(
                    p.api.as_str(),
                    "openai-completions" | "anthropic-messages" | "openai-responses"
                ),
                "unknown wire api {:?} for {:?}",
                p.api,
                p.id
            );
            assert!(
                p.base_url.starts_with("https://") || p.base_url.starts_with("http://localhost:"),
                "a builtin template is https or local loopback: {:?}",
                p.base_url
            );
            assert!(
                !p.key_url.is_empty(),
                "every template has a key URL: {:?}",
                p.id
            );
        }
        // The `id`s are unique.
        let mut ids: Vec<&str> = providers.iter().map(|p| p.id.as_str()).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n, "duplicate provider id in {ids:?}");
    }

    #[tokio::test]
    async fn list_known_providers_templates_match_the_zcode_catalog() {
        // Spot-checks: the ZCode catalog's values (base URLs / key URLs /
        // wire apis VERBATIM from `templateRules`).
        let providers = list_known_providers().await.unwrap();
        let by_id: HashMap<String, &KnownProviderDto> =
            providers.iter().map(|p| (p.id.clone(), p)).collect();
        let anthropic = &by_id["anthropic"];
        assert_eq!(anthropic.base_url, "https://api.anthropic.com/v1");
        assert_eq!(anthropic.api, "anthropic-messages");
        let openai = &by_id["openai"];
        assert_eq!(openai.api, "openai-responses");
        let zai = &by_id["zai"];
        assert_eq!(zai.base_url, "https://api.z.ai/api/anthropic");
        let deepseek = &by_id["deepseek"];
        assert_eq!(deepseek.base_url, "https://api.deepseek.com/anthropic");
        let alibaba_intl = &by_id["alibaba-intl"];
        assert_eq!(
            alibaba_intl.base_url,
            "https://dashscope-intl.aliyuncs.com/compatible-mode/v1"
        );
        assert_eq!(alibaba_intl.api, "openai-completions");
    }

    #[test]
    fn test_mcp_server_an_invalid_entry_is_an_error() {
        // (ADR 0019) The Test action on a malformed entry (neither a `url`
        // nor a `command`) is an error, not a connect attempt.
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let result = rt
            .block_on(test_mcp_server(
                None,
                serde_json::json!({ "headers": { "a": "b" } }),
            ))
            .expect_err("a malformed entry is an error");
        assert!(
            result.to_string().contains("invalid"),
            "the error names the problem: {result}"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn test_mcp_server_a_valid_stdio_entry_reports_the_tool_count() {
        // (ADR 0019) A valid stdio entry (the fake binary — three canned
        // tools) round-trips the count through the command.
        // The WORKSPACE ROOT's `target/debug` (the cargo root moved to the repo
        // root with the T4 `[workspace]`).
        let bin = {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .expect("the src-tauri package has a parent (the repo root)");
            root.join("target/debug/fake_mcp_stdio")
        };
        let count = test_mcp_server(
            None,
            serde_json::json!({ "command": bin.display().to_string() }),
        )
        .await
        .expect("the fake server answers");
        assert_eq!(count, 3);
    }

    /// (ADR 0030 Task 5) The Settings grey-out's source: on Linux it is the
    /// kernel probe's answer (the SAME signal `exec_bash` fails closed on —
    /// a UI that offered a tier the executor refuses would be a lie, and
    /// hiding a working one equally wrong); off Linux it is `false`
    /// unconditionally, because the sandbox is not compiled in there.
    #[tokio::test]
    async fn shell_sandbox_available_mirrors_the_kernel_probe() {
        let available = shell_sandbox_available().await.expect("stateless");
        #[cfg(target_os = "linux")]
        assert_eq!(
            available,
            crate::agent::tools::sandbox::landlock_available(),
            "on Linux the command reports the kernel's Landlock support"
        );
        #[cfg(not(target_os = "linux"))]
        assert!(!available, "off Linux there is no sandbox to offer");
    }

    #[test]
    fn list_models_dto_mapping() {
        // The `Model` struct itself is NOT `#[serde(rename_all)]` (it is
        // embedded in composed `capabilities_json` keys), so the
        // `list_models` command returns the explicit camelCase `ModelDto`
        // projection — the serialized output must carry `contextWindow`
        // (NOT `context_window`).
        let model = crate::agent::harness::Model {
            id: "m/1".into(),
            provider: "tama".into(),
            base_url: "https://tama.wizards.town/v1".into(),
            api_key: "k".into(),
            context_window: 99999,
            cost_per_mtok_in: 0.0,
            cost_per_mtok_out: 0.0,
            supports_tools: true,
            supports_thinking: true,
            thinking_levels: vec!["low".to_string()],
            api: Some("openai-completions".into()),
        };
        let dto = ModelDto::from(&model);
        let v = serde_json::to_value(&dto).unwrap();
        assert_eq!(v["id"], "m/1");
        assert_eq!(v["provider"], "tama");
        assert_eq!(v["contextWindow"], 99999);
        assert_eq!(v["supportsThinking"], true);
        assert_eq!(v["thinkingLevels"], serde_json::json!(["low"]));
        // The two selectability facts (issue #9): the REASON marker and the
        // STATE, both projected from the model.
        assert_eq!(v["supportsTools"], true);
        assert_eq!(v["selectable"], true);
        // NOT snake_case on the wire.
        assert!(v.get("context_window").is_none());
        assert!(v.get("supports_tools").is_none());

        // The same fixture minus tool support: `selectable` must follow
        // `Model::is_selectable()`, so it flips with the marker — proof the DTO
        // projects the catalog's predicate instead of emitting a constant `true`.
        // (`.clone()` on the base: the fixture is reused by the wire-half case
        // below, which would otherwise be a use-after-move.)
        let unselectable = crate::agent::harness::Model {
            supports_tools: false,
            ..model.clone()
        };
        let v = serde_json::to_value(ModelDto::from(&unselectable)).unwrap();
        assert_eq!(
            v["supportsTools"], false,
            "the reason cue tracks the marker"
        );
        assert_eq!(
            v["selectable"], false,
            "a model with no tool support is never selectable"
        );

        // The OTHER half of `Model::is_selectable()` — the WIRE. `is_selectable()`
        // is `supports_tools && api parses to a supported WireApi`, and the two
        // halves render DIFFERENT sentences in the picker ("no tool support
        // advertised" vs "unsupported wire"), so each needs its own witness. The
        // case above pins the tool half; this pins the wire half: tools ARE
        // advertised, the api does not parse.
        //
        // Without this, the `"unsupported wire"` note string has no witness at ANY
        // layer — the frontend derives it from `selectable === false &&
        // supportsTools !== false`, and the only projection test so far produced
        // `selectable: false` together with `supportsTools: false`, i.e. exactly
        // the OTHER arm.
        //
        // `google-generative-ai` is a real api string a hand-edited
        // `settings.json` can carry (a provider the harness has no wire for) —
        // `WireApi::parse` answers `None`, so `is_selectable()` is false on the
        // wire half ALONE. `api: None` (a metadata-less `Model`) is the same arm
        // and is what the engine's own doc-comment calls the permissive case.
        let wrong_wire = crate::agent::harness::Model {
            supports_tools: true,
            api: Some("google-generative-ai".into()),
            ..model
        };
        let v = serde_json::to_value(ModelDto::from(&wrong_wire)).unwrap();
        assert_eq!(
            v["supportsTools"], true,
            "the tool marker is untouched by the wire half — the picker reads it \
             to choose WHICH sentence to print"
        );
        assert_eq!(
            v["selectable"], false,
            "an unparseable api is not one of the four `WireApi` values, so the \
             wire half fails on its own"
        );

        // `api: None` (metadata-less) is the same arm, asserted so a future
        // `Model.api` default cannot quietly become selectable: the engine keeps a
        // `None` api UNSELECTABLE on purpose.
        let no_api = crate::agent::harness::Model {
            api: None,
            ..wrong_wire
        };
        let v = serde_json::to_value(ModelDto::from(&no_api)).unwrap();
        assert_eq!(v["supportsTools"], true);
        assert_eq!(
            v["selectable"], false,
            "a metadata-less model is not selectable on the wire half either"
        );
    }

    #[tokio::test]
    async fn test_search_provider_unknown_provider_names_valid_set() {
        let err = test_search_provider("unknown_engine".into(), serde_json::json!({}))
            .await
            .expect_err("unknown provider must fail");
        assert!(
            err.to_string().contains(
                "Valid providers: brave, tavily, perplexity, searxng, keenable, duckduckgo"
            ),
            "error should list valid providers: {err}"
        );
    }

    /// `PERPLEXITY_API_KEY` restore guard (the `test_support` `ENV_LOCK`
    /// pattern — copy of the private `RestoreEnv` in `agent/web/config.rs`'s
    /// test module; the restore happens even when an assertion panics).
    struct RestoreEnv(&'static str, Option<std::ffi::OsString>);
    impl Drop for RestoreEnv {
        fn drop(&mut self) {
            match self.1.take() {
                // SAFETY: the `ENV_LOCK` is still held at drop time (this
                // guard is declared after the `_lock` guard and outlives it
                // in reverse); no other thread mutates the env concurrently.
                Some(v) => unsafe { std::env::set_var(self.0, v) },
                None => unsafe { std::env::remove_var(self.0) },
            }
        }
    }

    /// Unset `key` for the rest of the test, returning the guard that puts
    /// the previous value back. Caller must hold `env_lock()`.
    fn remove_env(key: &'static str) -> RestoreEnv {
        let prev = std::env::var_os(key);
        // SAFETY: `ENV_LOCK` is held by caller.
        unsafe { std::env::remove_var(key) };
        RestoreEnv(key, prev)
    }

    // The `ENV_LOCK` (`std::sync::Mutex`) is held across this test's `await`
    // point INTENTIONALLY: `test_search_provider` reads
    // `PERPLEXITY_API_KEY` through `WebConfig::from_web_settings`
    // (`agent/web/config.rs:60`), so the env must stay cleared for the whole
    // call — and a sibling test's read of that var mid-mutation would see
    // the wrong value (the `test_support` `ENV_LOCK` pattern).
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn test_search_provider_unconfigured_provider_is_err() {
        // Temporarily clear any env vars that could configure perplexity —
        // UNDER the env lock, because this is an unlocked-writer race against
        // the `agent::web::config` tests, which read and write the same
        // `PERPLEXITY_API_KEY` while holding it.
        let _lock = crate::test_support::env_lock();
        let _restore = remove_env("PERPLEXITY_API_KEY");
        let result = test_search_provider(
            "perplexity".into(),
            serde_json::json!({
                "web": {
                    "perplexityApiKey": ""
                }
            }),
        )
        .await;
        let err = result.expect_err("unconfigured provider must fail");
        assert_eq!(
            err.to_string(),
            "Search provider 'perplexity' is not configured with an API key or URL"
        );
    }

    // The `ENV_LOCK` (`std::sync::Mutex`) is held across this test's `await`
    // point INTENTIONALLY: `test_search_provider` reads `KEENABLE_API_KEY`
    // through `WebConfig::from_web_settings`, so the var must stay cleared for
    // the whole call — and `remove_env`'s `unsafe` is only sound while the lock
    // is held, since the parallel harness runs sibling env-mutating tests
    // concurrently (`test_support::ENV_LOCK`). Measured in this binary, those
    // siblings are: the `HOME` mutators `commands/agents.rs` and `open.rs`, and
    // `agent/session/tests/mod.rs`, which mutates env too but NOT `HOME` — its
    // six calls are `LITELLM_GCLOUD_TOKEN_AUTH` (4) and `T2_TEST_HEADER` (2).
    // Any of them writing while this test's `remove_env` is in flight is the
    // unlocked-writer race the lock exists to prevent.
    //
    // Note the precedent above names a race this test does NOT have: its comment
    // still points at `agent/web/config.rs`, which T5/S2 moved into the crate, so
    // the tests that read and write these vars by name now run in the CRATE's CI,
    // not in this binary. What is true HERE is the weaker and still load-bearing
    // claim: this test clears a PROCESS-GLOBAL var, so it takes the shared lock
    // like every other env-mutating test in the binary.
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn test_search_provider_unconfigured_keenable_is_err() {
        // Temporarily clear any env var that could configure keenable — UNDER
        // the env lock, because clearing it is an unlocked-writer mutation of
        // process state the sibling tests above share.
        let _lock = crate::test_support::env_lock();
        let _restore = remove_env("KEENABLE_API_KEY");
        let result = test_search_provider(
            "keenable".into(),
            serde_json::json!({
                "web": {
                    "keenableApiKey": ""
                }
            }),
        )
        .await;
        let err = result.expect_err("unconfigured provider must fail");
        assert_eq!(
            err.to_string(),
            "Search provider 'keenable' is not configured with an API key or URL"
        );
    }

    // ── the direct OIDC login command (issue #127) ──────────────────────────
    //
    // Driven through `provider_login_oidc_with` — the four-artifact core (id,
    // config, STORE PATH, opener) — against a wiremock IdP, so NOTHING on this
    // path can reach `crate::open::open` or the real data-dir store (ruling R3).

    use crate::agent::provider_auth::{oidc, store, ProviderCredential};
    use crate::config::OidcConfig;

    /// What an injected opener was handed (so a test can assert what a real
    /// browser WOULD have opened).
    #[derive(Default)]
    struct Opener {
        urls: std::sync::Mutex<Vec<String>>,
    }

    /// Percent-encode a callback URL value (a tiny local copy — a test must not
    /// reach into a private helper of the flow module).
    fn url_encode(s: &str) -> String {
        let mut out = String::new();
        for b in s.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                    out.push(b as char)
                }
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
        out
    }

    /// The opener seam that SIMULATES the browser (no real browser is ever
    /// launched): parse `redirect_uri` + `state` out of the authorize URL and GET
    /// the loopback callback with a `code`.
    ///
    /// SPAWN-DON'T-FOLLOW, the rule `mcp::oauth` / `litellm_oauth` state verbatim:
    /// this closure is called from INSIDE the flow, whose task then waits for the
    /// very callback this leg triggers — joining here would deadlock the login
    /// against its own browser. The handle is stashed so the test can await it
    /// before it ends (ADR 0078's census).
    #[derive(Default)]
    struct SimulatedBrowser {
        opener: Opener,
        tasks: std::sync::Mutex<Vec<tokio::task::JoinHandle<()>>>,
    }

    impl SimulatedBrowser {
        /// The `open_browser` closure to inject.
        fn seam(self: &std::sync::Arc<Self>) -> impl Fn(&str) + Send + Sync {
            let this = self.clone();
            move |url: &str| {
                this.opener.urls.lock().unwrap().push(url.to_string());
                let url = url.to_string();
                let handle = tokio::spawn(async move {
                    let Ok(parsed) = url::Url::parse(&url) else {
                        return;
                    };
                    let get = |name: &str| {
                        parsed
                            .query_pairs()
                            .find(|(k, _)| k == name)
                            .map(|(_, v)| v.to_string())
                    };
                    let (Some(redirect_uri), Some(state)) = (get("redirect_uri"), get("state"))
                    else {
                        return;
                    };
                    let callback = format!(
                        "{redirect_uri}?code={}&state={}",
                        url_encode("mock-code"),
                        url_encode(&state)
                    );
                    let Ok(client) = reqwest::Client::builder()
                        .redirect(reqwest::redirect::Policy::none())
                        .build()
                    else {
                        return;
                    };
                    // The GET that a browser's redirect would be; the flow's
                    // callback server is its listener.
                    let _ = client.get(callback).send().await;
                });
                this.tasks.lock().unwrap().push(handle);
            }
        }

        /// Await every leg the simulated browser started (the census tail).
        async fn settle(&self) {
            let tasks: Vec<_> = self.tasks.lock().unwrap().drain(..).collect();
            for task in tasks {
                let _ = task.await;
            }
        }
    }

    /// A fake IdP: discovery + a `/token` endpoint answering an `id_token` whose
    /// `iss` is the mock's own URI (so the claims validate) and whose `nonce` is
    /// the value the login sent (echoed from the token form — the flow re-sends it
    /// for exactly this reason, see `exchange_code`'s form comment).
    async fn fake_idp(sub: &str) -> (wiremock::MockServer, OidcConfig) {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::path(
            "/.well-known/openid-configuration",
        ))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "issuer": server.uri(),
                "authorization_endpoint": format!("{}/authorize", server.uri()),
                "token_endpoint": format!("{}/token", server.uri()),
            })),
        )
        .mount(&server)
        .await;
        let issuer = server.uri();
        let sub = sub.to_string();
        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .and(wiremock::matchers::path("/token"))
            .respond_with(move |req: &wiremock::Request| {
                let form = String::from_utf8_lossy(&req.body).to_string();
                let nonce = form
                    .split("nonce=")
                    .nth(1)
                    .and_then(|rest| rest.split('&').next())
                    .unwrap_or_default()
                    .to_string();
                let now = archimedes_codes_harness_mcp::oauth::now_epoch_secs();
                let token = oidc::build_test_id_token(&serde_json::json!({
                    "iss": issuer,
                    "aud": ["fulcrum"],
                    "sub": sub,
                    "exp": now + 3600,
                    "nonce": nonce,
                }));
                wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "access_token": "access-1",
                    "id_token": token,
                    "refresh_token": "refresh-1",
                    "expires_in": 3600,
                }))
            })
            .mount(&server)
            .await;
        let config = OidcConfig {
            issuer: server.uri(),
            client_id: "fulcrum".to_string(),
            scope: None,
            redirect_ports: vec![],
        };
        (server, config)
    }

    #[tokio::test]
    async fn provider_login_oidc_rejects_a_bad_config() {
        // The `invalid_oidc_config` kind is the wire contract T8 renders, and a
        // rejected payload runs NOTHING: no browser, no store write.
        let scratch = crate::test_support::ScratchDir::in_env_temp("provider-oidc-", "bad-cfg");
        let browser = std::sync::Arc::<SimulatedBrowser>::default();
        let err = provider_login_oidc_with(
            "gw",
            serde_json::json!({ "clientId": "c" }),
            &scratch.path().join("provider-auth.json"),
            &browser.seam(),
        )
        .await
        .expect_err("an oidc block with no issuer is invalid");
        assert_eq!(err.kind(), "invalid_oidc_config", "{err}");
        assert!(
            browser.opener.urls.lock().unwrap().is_empty(),
            "a rejected config never opens a browser"
        );
        assert!(
            !scratch.path().join("provider-auth.json").exists(),
            "a rejected config never writes the store"
        );
    }

    #[tokio::test]
    async fn provider_login_oidc_completes_and_persists() {
        // The command's E2E against a fake IdP: the VALIDATED `id_token` lands in
        // the store as `{"type":"oidc","flow":"oidc",…}` with the validated `sub`,
        // and the Ok payload is the `"{providerId}: authenticated"` string.
        let scratch = crate::test_support::ScratchDir::in_env_temp("provider-oidc-", "complete");
        let store_path = scratch.path().join("provider-auth.json");
        let (_server, config) = fake_idp("alice").await;
        let browser = std::sync::Arc::<SimulatedBrowser>::default();
        let seam = browser.seam();
        let ok = provider_login_oidc_with(
            "gw",
            serde_json::to_value(&config).expect("a config serializes"),
            &store_path,
            &seam,
        )
        .await
        .expect("the login completes");
        browser.settle().await;
        assert_eq!(ok, "gw: authenticated", "the auth_mcp_server Ok shape");
        let urls = browser.opener.urls.lock().unwrap().clone();
        assert_eq!(urls.len(), 1, "the browser was handed ONE url: {urls:?}");
        let url = &urls[0];
        for want in [
            "response_type=code",
            "code_challenge_method=S256",
            "client_id=fulcrum",
            "nonce=",
            "state=",
            "scope=openid",
            "redirect_uri=http%3A%2F%2F127.0.0.1",
        ] {
            assert!(
                url.contains(want),
                "the authorize URL carries `{want}`: {url}"
            );
        }
        let loaded = store::load(&store_path);
        let stored = loaded
            .providers
            .get("gw")
            .expect("the credential is stored under the PROVIDER id");
        let ProviderCredential::Oidc(cred) = stored else {
            panic!("the stored credential is not an oidc one: {stored:?}");
        };
        assert_eq!(cred.flow, "oidc", "the refresh dispatcher's arm key");
        assert_eq!(cred.sub, "alice", "the VALIDATED sub anchors the row");
        assert_eq!(cred.client_id.as_deref(), Some("fulcrum"));
        assert_eq!(cred.refresh_token.as_deref(), Some("refresh-1"));
        assert!(
            cred.token_endpoint.is_some(),
            "a refresh needs no re-discovery"
        );
        let expires_at = cred.expires_at.expect("expires_in became millis");
        assert!(
            expires_at > store::now_epoch_millis() + 3_500_000,
            "{expires_at}"
        );
        assert_eq!(cred.scope.as_deref(), Some("openid"), "the effective scope");
        // The wire shape T8 + the store's per-entry tolerance depend on.
        let on_disk = std::fs::read_to_string(&store_path).expect("the store is readable");
        assert!(
            on_disk.contains("\"type\":\"oidc\"") || on_disk.contains("\"type\": \"oidc\""),
            "{on_disk}"
        );
        assert!(
            on_disk.contains("\"flow\":\"oidc\"") || on_disk.contains("\"flow\": \"oidc\""),
            "{on_disk}"
        );
        // `code_verifier` NEVER reaches the store (the invariant the plan pins):
        // the file holds tokens, never the PKCE secret.
        assert!(
            !on_disk.contains("code_verifier"),
            "the store leaks a verifier"
        );
    }

    #[tokio::test]
    async fn provider_login_oidc_surfaces_the_manual_url_when_the_callback_fails() {
        // ADR 0018's constraint: a login that cannot complete AUTOMATICALLY tells
        // the user WHERE to authorize manually instead of hanging or dead-ending.
        // The fast, deterministic way to make the callback leg fail (no 10-minute
        // wait, no root, no portability assumption) is a browser leg that answers
        // the callback with a MISMATCHED `state` — the CSRF guard rejects it
        // immediately, and the flow's error text must carry the authorize URL.
        let scratch = crate::test_support::ScratchDir::in_env_temp("provider-oidc-", "manual");
        let (_server, config) = fake_idp("alice").await;
        let urls = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let legs = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        // An opener that completes the callback with the WRONG state: the callback
        // server refuses it (constant time) and the flow fails NOW rather than in
        // ten minutes.
        let broken = {
            let urls = urls.clone();
            let legs = legs.clone();
            move |url: &str| {
                urls.lock().unwrap().push(url.to_string());
                let url = url.to_string();
                let handle = tokio::spawn(async move {
                    let Ok(parsed) = url::Url::parse(&url) else {
                        return;
                    };
                    let get = |name: &str| {
                        parsed
                            .query_pairs()
                            .find(|(k, _)| k == name)
                            .map(|(_, v)| v.to_string())
                    };
                    let (Some(redirect_uri), Some(state)) = (get("redirect_uri"), get("state"))
                    else {
                        return;
                    };
                    let _ = state; // deliberately NOT echoed — the guard must fire
                    let callback = format!(
                        "{redirect_uri}?code={}&state={}",
                        url_encode("c"),
                        url_encode("not-the-state")
                    );
                    let Ok(client) = reqwest::Client::builder()
                        .redirect(reqwest::redirect::Policy::none())
                        .build()
                    else {
                        return;
                    };
                    let _ = client.get(callback).send().await;
                });
                legs.lock().unwrap().push(handle);
            }
        };
        let err = provider_login_oidc_with(
            "gw",
            serde_json::to_value(&config).expect("a config serializes"),
            &scratch.path().join("provider-auth.json"),
            &broken,
        )
        .await
        .expect_err("a callback with a mismatched state fails the login");
        assert_eq!(err.kind(), "oidc_auth_failed", "{err}");
        let message = err.to_string();
        assert!(
            message.contains("authorize manually at:"),
            "the failure carries the manual-completion path (ADR 0018): {message}"
        );
        assert!(
            message.contains("code_challenge_method=S256"),
            "the URL handed to the user is the REAL authorize URL: {message}"
        );
        assert_eq!(urls.lock().unwrap().len(), 1, "one browser hand-off");
        // Drain the handles FIRST so no `MutexGuard` is held across an `await`
        // (clippy's `await_holding_lock` — the guard would otherwise live for the
        // whole loop body).
        let legs: Vec<_> = legs.lock().unwrap().drain(..).collect();
        for leg in legs {
            let _ = leg.await;
        }
        assert!(
            !scratch.path().join("provider-auth.json").exists(),
            "a failed login stores nothing"
        );
    }

    #[tokio::test]
    async fn provider_login_oidc_reports_a_store_write_failure_separately() {
        // `oidc_store_failed` exists so the UI can say "you ARE logged in, I could
        // not save it" instead of "login failed". Force it by naming a store path
        // that cannot be written: the scratch dir itself.
        let scratch = crate::test_support::ScratchDir::in_env_temp("provider-oidc-", "store");
        let (_server, config) = fake_idp("alice").await;
        let browser = std::sync::Arc::<SimulatedBrowser>::default();
        let err = provider_login_oidc_with(
            "gw",
            serde_json::to_value(&config).expect("a config serializes"),
            // A DIRECTORY as the store path: the atomic stage/rename cannot publish
            // over it, so the write fails while the login itself succeeded.
            scratch.path(),
            &browser.seam(),
        )
        .await
        .expect_err("a store that cannot be written is an error");
        browser.settle().await;
        assert_eq!(err.kind(), "oidc_store_failed", "{err}");
    }

    // ── a switched-off MCP server says so (the `classify_server` `None` fan-in) ──

    #[tokio::test]
    async fn a_disabled_server_is_reported_as_off_not_as_a_malformed_entry() {
        // `classify_server` returns `None` for THREE causes, and the command said
        // "need a `url` or a `command`" for all three — a sentence that is FALSE
        // about this entry, which has a `url` and was switched off on purpose.
        // `test_mcp_server` is stateless (the `list_tools` precedent), so it is
        // called directly; the pre-check returns before the connect, so no socket.
        let err = test_mcp_server(
            None,
            serde_json::json!({"url": "https://x/mcp", "disabled": true}),
        )
        .await
        .expect_err("a switched-off server is not a successful test");
        let message = err.to_string();
        assert!(
            message.contains("switched off"),
            "the row must name the real cause: {message}"
        );
        // THE HALF THAT MAKES THIS A REAL PIN: without it, the old sentence
        // ("need a `url` or a `command`") satisfies a bare `is_err()`.
        assert!(
            !message.contains("url"),
            "the user's own choice must not be reported as a broken config: {message}"
        );
        assert!(
            !message.starts_with("invalid MCP server entry"),
            "`Other` renders bare; wrapping it re-asserts the defect: {message}"
        );
    }

    #[tokio::test]
    async fn a_malformed_entry_still_names_the_two_keys_it_wants() {
        // The contrast pair: the OFF pre-check must not swallow the GENUINE
        // malformed case, which is the only thing the `classify_server` sentence
        // is actually true about.
        let err = test_mcp_server(None, serde_json::json!({}))
            .await
            .expect_err("an entry with neither key is malformed");
        let message = err.to_string();
        assert!(message.contains("url"), "{message}");
        assert!(message.contains("command"), "{message}");
    }

    #[tokio::test]
    async fn a_non_bool_disabled_is_not_off() {
        // The predicate mirrors `classify_server`'s `as_bool() == Some(true)`, so
        // a non-bool `"disabled": "yes"` is NOT off — and the Settings row agrees.
        // NO `url` and NO `command` here on purpose: a valid `url` would classify
        // successfully and the command would attempt a REAL 10-second connect, so
        // the fixture stays malformed to keep this test off the network and reach
        // the `url`/`command` sentence.
        let err = test_mcp_server(None, serde_json::json!({"disabled": "yes"}))
            .await
            .expect_err("a malformed entry is malformed whatever `disabled` says");
        let message = err.to_string();
        assert!(message.contains("url"), "{message}");
        assert!(
            !message.contains("switched off"),
            "a non-bool `disabled` is ON, not off: {message}"
        );
    }

    #[tokio::test]
    async fn the_off_precheck_runs_in_auth_mcp_server_too_before_any_oauth_call() {
        // THE SECOND CALL SITE, PINNED. `disabled_mcp_server_error` is called by
        // BOTH MCP commands, and a shared helper invites exactly this regression:
        // pushing the pre-check BELOW `classify_server` in `auth_mcp_server` (or
        // dropping it there) leaves every `test_mcp_server` test green. The valid
        // `url` is here for PLAUSIBILITY, not classification: a well-formed entry
        // cannot be waved off as a pass earned by a broken fixture. The pin bites
        // on ORDER — `disabled` short-circuits `classify_server` at mcp/types.rs:280
        // BEFORE the `url` arm at :286 — so only the off-check can answer it; without
        // it a `disabled` entry with a good `url` gets the `url`/`command` sentence.
        // The pre-check returns BEFORE `authenticate_server`, so no OAuth stack,
        // no browser and no socket is involved — the timing assertion below is
        // the proof of that, and `kind()` is `other`, never `mcp_auth_failed`.
        let started = std::time::Instant::now();
        let err = auth_mcp_server(
            "off-server".to_string(),
            serde_json::json!({"url": "https://x/mcp", "disabled": true}),
        )
        .await
        .expect_err("a switched-off server is not an authenticated server");
        let elapsed = started.elapsed();
        let message = err.to_string();
        assert!(
            message.contains("switched off"),
            "the auth row must name the real cause: {message}"
        );
        assert!(
            !message.contains("url"),
            "the user's own choice must not be reported as a broken config: {message}"
        );
        assert!(
            !message.starts_with("invalid MCP server entry"),
            "`Other` renders bare; wrapping it re-asserts the defect: {message}"
        );
        assert_eq!(err.kind(), "other", "{message}");
        // A connect would cost the 10 s timeout; the pre-check costs microseconds.
        assert!(
            elapsed < std::time::Duration::from_secs(1),
            "the pre-check must answer before any network work: {elapsed:?}"
        );
    }
}
