//! Integration tests for the `gcloud_adc` flow (issue #128, T4).
//!
//! Three things this file exists to make CI-red:
//!
//! 1. **Zero `gcloud` CLI subprocess** — MOVED to the engine crate in T8b/S8b.4,
//!    into that crate's own `#[cfg(test)]` source lints. IT HAS NO CITABLE PATH:
//!    `#[cfg(test)]` does not survive into a dependency, so nothing in this package
//!    can name the lint. It was
//!    a childproc-style source census reading the engine's
//!    `provider_auth/gcloud.rs` by PATH, and after T8b
//!    the desktop consumes that crate as a registry dependency, whose cargo checkout
//!    has no stable path at all — so the lint had to move with the source it
//!    lints. Nothing about the guarantee changed; only its home did.
//! 2. **The ADC path never touches the credential store** — the census half of
//!    this moved with (1) (`gcloud_rs_never_calls_store`). What stays HERE is the
//!    runtime assertion that a successful mint leaves the provider-auth file
//!    ABSENT, which is the desktop-side half of the same rule and reaches the
//!    whole call graph (a census cannot see a write reached from a different
//!    module; this one can). This is the flow's central security
//!    rule: the minted access token lives only in the 50-minute in-memory cache,
//!    never in a plaintext file beside the refresh token and client secret.
//! 3. **The dispatcher arm** — `resolve_bearer_at` with the ADC flow on serves the
//!    minted token, and degrades to `None` (the row's static key) on every failure
//!    instead of blanking a working key (interface §1).
//!
//! Hermeticity: every ADC file is a `ScratchDir` fixture and every token endpoint
//! is a `wiremock` URL. Nothing here reads the developer's real
//! `~/.config/gcloud/application_default_credentials.json`, and nothing POSTs a
//! refresh token to real Google.

use std::path::{Path, PathBuf};

use fulcrum_lib::agent::provider_auth::gcloud::{
    self, AdcCredential, AdcFileSource, TestAdcOverride,
};
use fulcrum_lib::agent::provider_auth::{resolve_bearer_at, ProviderCredential};
use fulcrum_lib::config::ProviderConfig;
use fulcrum_lib::test_support::ScratchDir;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

// ── the shared fixtures ───────────────────────────────────────────────────

/// The env-mutation lock: the SAME static the lib-test binary uses
/// (`test_support::ENV_LOCK` — `env_lock()` is `pub(crate)`, so an integration
/// test locks the mutex itself). A test that mutates the process environment must
/// not interleave with a sibling's read.
fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    fulcrum_lib::test_support::ENV_LOCK
        .lock()
        .unwrap_or_else(|p| p.into_inner())
}

/// The `commands/settings.rs` restore guard (the restore happens even when an
/// assertion panics). Caller must hold `env_lock()`.
struct RestoreEnv(&'static str, Option<std::ffi::OsString>);
impl Drop for RestoreEnv {
    fn drop(&mut self) {
        match self.1.take() {
            // SAFETY: the `ENV_LOCK` is still held at drop time (this guard is
            // declared after the `_lock` guard and outlives it in reverse); no
            // other thread mutates the environment concurrently.
            Some(v) => unsafe { std::env::set_var(self.0, v) },
            None => unsafe { std::env::remove_var(self.0) },
        }
    }
}

/// Set `key` for the rest of the test. Caller must hold `env_lock()`.
fn set_env(key: &'static str, value: &str) -> RestoreEnv {
    let prev = std::env::var_os(key);
    // SAFETY: the `ENV_LOCK` is held by the caller.
    unsafe { std::env::set_var(key, value) };
    RestoreEnv(key, prev)
}

/// Unset `key` for the rest of the test. Caller must hold `env_lock()`.
fn remove_env(key: &'static str) -> RestoreEnv {
    let prev = std::env::var_os(key);
    // SAFETY: the `ENV_LOCK` is held by the caller.
    unsafe { std::env::remove_var(key) };
    RestoreEnv(key, prev)
}

/// The mint cache and the ADC override are PROCESS-GLOBAL (one mint per
/// `(client_id, refresh_token)` for the whole app), so a test that counts
/// exchanges must own them. `ENV_LOCK` serialises against every sibling that
/// installs an override or mutates the ADC env; the guard restores on panic.
///
/// The FIELD DECLARATION ORDER IS LOAD-BEARING and must not be reverted by a
/// formatting or cleanup pass: fields drop in declaration order, so `_override`
/// (the core guard that restores the saved process-global override) MUST be
/// declared BEFORE `_lock`. Reversing them releases `ENV_LOCK` first and lets
/// a sibling acquire the lock and install its own override before this
/// struct's `_override` guard restores its stale saved state over the
/// sibling's new one.
struct AdcSerial {
    // Drop first: restore the process-global override while ENV_LOCK is held.
    _override: gcloud::TestAdcOverrideGuard,

    // Drop last: release ENV_LOCK only after the override guard this struct owns has restored.
    _lock: std::sync::MutexGuard<'static, ()>,
}

/// Take the ADC flow's globals for one test, with NO ADC file installed (the
/// override REPLACES discovery, so this means "no ADC file exists" — the
/// developer's real file is unreachable).
fn adc_serial() -> AdcSerial {
    let _lock = env_lock();
    gcloud::cache_clear();
    let _override = gcloud::set_test_adc_override(TestAdcOverride {
        adc_file: AdcFileSource::Explicit(None),
        token_endpoint: None,
    });
    AdcSerial { _override, _lock }
}

/// Source-level DECLARATION-ORDER guard for `AdcSerial` — not a runtime race
/// reproduction (the historical flake was never reproduced). Rust drops struct
/// fields in declaration order, so the override-restoring guard must be declared
/// BEFORE the `ENV_LOCK` guard; this test reads this file's own source
/// (`include_str!`) and pins that order. Every search anchor is assembled from
/// fragments with `concat!` (at compile time) so no complete needle appears as
/// a literal in this self-included body, and the search is scoped to the
/// extracted struct block so neither self-inclusion nor the constructor can
/// produce a false pass.
#[test]
fn adc_serial_restores_the_override_while_holding_the_env_lock() {
    let source = include_str!("provider_gcloud_adc.rs");

    let header = concat!("struct ", "AdcSerial {");
    let need_override = concat!("_override: gcloud::", "TestAdcOverrideGuard,");
    let need_lock = concat!("_lock: std::sync::MutexGuard<'static,", " ()>,");
    let header_start = source
        .find(header)
        .unwrap_or_else(|| panic!("cannot find the {header:?} declaration in this file's source"));
    let after_header = &source[header_start..];
    // The current struct has no nested braces, so the first line whose only
    // content is a closing brace closes it; isolate exactly that block. The
    // search is line-ending-independent (no CRLF-sensitive "\n}\n" literal).
    let close = after_header
        .find("\n}")
        .unwrap_or_else(|| panic!("the {header:?} struct block has no closing brace line"));
    let block = &after_header[..close];

    // The current struct shape is the header line, the two field lines, and
    // their two comment lines. The exact field occurrence and ordering
    // assertions below fail closed on an empty or mis-cut slice (zero
    // occurrences, or no `override_pos < lock_pos`), so no separate line-count
    // floor is needed — and a floor over the extracted block would wrongly count
    // the header line and the comment lines, making the test red for comment
    // removal that does not violate the ordering invariant.

    let override_count = block.matches(need_override).count();
    assert_eq!(
        override_count, 1,
        "expected exactly one `{need_override}` field line inside the struct block, found {override_count}"
    );
    let lock_count = block.matches(need_lock).count();
    assert_eq!(
        lock_count, 1,
        "expected exactly one `{need_lock}` field line inside the struct block, found {lock_count}"
    );

    let override_pos = block.find(need_override).unwrap();
    let lock_pos = block.find(need_lock).unwrap();
    assert!(
        override_pos < lock_pos,
        "AdcSerial declares the ENV_LOCK guard before the override guard: reversing these fields drops the lock first, releasing ENV_LOCK before the core override guard restores its saved state, so a sibling that acquires ENV_LOCK in between can have its new override overwritten by stale state"
    );
}

/// A scratch `authorized_user` ADC file with a UNIQUE refresh token, so its cache
/// key cannot collide with a sibling test's even if a clear were skipped.
fn scratch_adc(dir: &Path, tag: &str) -> PathBuf {
    let path = dir.join(format!("adc-{tag}.json"));
    std::fs::write(
        &path,
        serde_json::json!({
            "type": "authorized_user",
            "client_id": format!("it-{tag}-client"),
            "client_secret": "it-client-secret",
            "refresh_token": format!("it-{tag}-refresh"),
            "quota_project_id": "fulcrum-it"
        })
        .to_string(),
    )
    .unwrap();
    path
}

/// A `ProviderConfig` for the dispatcher tests (T1's fixture shape + T2a's and
/// T4's additive fields).
fn provider(id: &str, auth_mode: &str, api_key: &str, gcloud_flag: bool) -> ProviderConfig {
    ProviderConfig {
        id: id.to_string(),
        name: format!("Provider {id}"),
        base_url: "https://gw.example/v1".to_string(),
        api_key: api_key.to_string(),
        api: "litellm".to_string(),
        key_url: None,
        auth_mode: auth_mode.to_string(),
        headers: None,
        allow_insecure_http: false,
        use_gcloud_token_auth: gcloud_flag,
        // (issue #127) The mechanical additive grow: no OIDC login on this fixture.
        oidc: None,
    }
}

/// A `wiremock` server minting `token` for any POST.
async fn mount_token_server(token: &str) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "access_token": token,
            "expires_in": 3599,
            "token_type": "Bearer"
        })))
        .mount(&server)
        .await;
    server
}

/// A token endpoint that refuses everything (the revoked-refresh-token shape).
async fn failing_token_server() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(400).set_body_json(serde_json::json!({"error": "invalid_grant"})),
        )
        .mount(&server)
        .await;
    server
}

/// Install an override pointing at `adc_file` + `endpoint` (the caller's
/// `AdcSerial` owns the serialization).
fn install(adc_file: AdcFileSource, endpoint: Option<String>) -> gcloud::TestAdcOverrideGuard {
    gcloud::set_test_adc_override(TestAdcOverride {
        adc_file,
        token_endpoint: endpoint,
    })
}

/// The TTL the tests use — the 50-minute production constant is pinned by name
/// (`gcloud::CACHE_TTL_MS`), never waited out.
const TEST_TTL: std::time::Duration = std::time::Duration::from_secs(3600);

// ── 1./2. the two source censuses: MOVED to the engine crate in T8b/S8b.4 ──
//
// `gcloud_rs_never_spawns_a_subprocess` and `gcloud_rs_never_calls_store` now live
// in the engine's own `#[cfg(test)]` source lints, beside the `gcloud.rs` they lint.
// There is NO PATH from here that names them — two separate reasons, and neither is
// fixable by finding a better spelling: `#[cfg(test)]` does not survive into a
// dependency, and the engine's source is not on a stable path either. They read
// that `gcloud.rs` by PATH from here, and that
// is the read a registry dependency makes impossible: a cargo checkout lands under
// `~/.cargo/registry/src/<index>/<name>-<version>/`, so no path from the desktop can
// name the engine's source after T8b — not a relative path, not an absolute one,
// and not a "keep a copy on both sides" hack (the engine-side copy would have
// nothing to point at either, once the desktop is not its workspace).
//
// Deleting the two tests here without moving them would have been the silent half
// of this task: no compile error, no red test, just a guarantee that stopped being
// policed. The engine-side lints record the windows-gating
// decision that came with them (the `#[cfg(not(windows))]` gates were DROPPED, on
// purpose) and re-derive the vacuity floors over that crate's own tree.
//
// The private `production_region` scanner this file grew for those two lints is
// gone with them — the engine has ONE such scanner
// (a `#[cfg(test)]`-gated production-region reader inside `archimedes-codes-harness-core`,
// shared with `childproc`'s own census; also unreachable from here, and reachable
// only behind a feature this manifest does not request) and a moved lint must not leave a stale
// second definition behind on the wrong side of the boundary.

// ── 3. the runtime never-persist assertion ────────────────────────────────

/// The same rule from OUTSIDE: a successful mint leaves the provider-auth store
/// exactly as it found it — ABSENT. This test reddens instantly if anyone ever
/// routes the ADC token through `store::save` / `store_credential`, wherever in
/// the call graph that happens (a census cannot see a write reached from a
/// different module; this one can).
#[tokio::test]
async fn minting_a_token_never_writes_the_provider_auth_store() {
    let _serial = adc_serial();
    let adc_dir = ScratchDir::in_env_temp("gcloud-adc-", "nopersist");
    let adc = scratch_adc(&adc_dir, "nopersist");
    // Installed so the ambient candidates are never even STAT-ed (the developer's
    // real ADC file stays out of this test), even though the seam below takes the
    // path and the endpoint explicitly.
    let _override = install(AdcFileSource::Explicit(Some(adc.clone())), None);
    // The store's home (a scratch stand-in for the platform data dir — the path
    // INJECTION discipline the store itself is built on) and the config dir, both
    // watched.
    let watched = ScratchDir::in_env_temp("gcloud-adc-", "watched");
    let store_file = watched.join("fulcrum/provider-auth.json");
    let before = watched_listing(watched.path());

    let endpoint = mount_token_server("ya29.never-persisted").await.uri();
    let minted =
        gcloud::token_for_paths(Some(&adc), &endpoint, TEST_TTL, &reqwest::Client::new()).await;
    assert_eq!(
        minted.as_deref(),
        Some("ya29.never-persisted"),
        "the mint itself must work (an empty test would pass this assertion)"
    );

    assert!(
        !store_file.exists(),
        "the ADC flow wrote the provider-auth store: {}",
        store_file.display()
    );
    assert!(
        !watched.join("fulcrum").exists(),
        "the ADC flow created the store's directory"
    );
    // And NOTHING at all appeared in the watched dir — the strongest form: no
    // file anywhere, not merely none at the store's path.
    assert_eq!(
        watched_listing(watched.path()),
        before,
        "the ADC flow wrote something to disk it should not have"
    );
    // The ADC file itself is READ, never rewritten (discovery is read-only).
    let after = std::fs::read_to_string(&adc).unwrap();
    assert!(
        after.contains("authorized_user"),
        "the ADC fixture was rewritten: {after}"
    );
}

/// The names inside a dir (sorted), for the "nothing appeared" assertion.
fn watched_listing(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .map(|e| {
            e.unwrap_or_else(|e| panic!("cannot read an entry of {}: {e}", dir.display()))
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    out.sort();
    out
}

// ── 4. the failure keeps the old token (integration mirror) ───────────────

/// A failed exchange returns `None` (the caller serves the static key) and the
/// previously minted token SURVIVES in the cache — a transient Google outage must
/// not cost a still-valid token. The outward behaviour is `None` either way, so
/// the cache contents are what carries the claim (the documented test seam).
#[tokio::test]
async fn exchange_failure_keeps_the_previous_token() {
    let _serial = adc_serial();
    let adc_dir = ScratchDir::in_env_temp("gcloud-adc-", "keep");
    let adc = scratch_adc(&adc_dir, "keep");
    let ok = mount_token_server("ya29.integration-kept").await;
    let bad = failing_token_server().await;
    let client = reqwest::Client::new();

    assert_eq!(
        gcloud::token_for_paths(Some(&adc), &ok.uri(), TEST_TTL, &client)
            .await
            .as_deref(),
        Some("ya29.integration-kept")
    );
    // A DIFFERENT endpoint that fails: the mint is served from the cache while it
    // is fresh, so force the refetch with a TTL that has already elapsed.
    let _override = install(AdcFileSource::Explicit(Some(adc.clone())), Some(bad.uri()));
    assert_eq!(
        gcloud::token_for_paths(Some(&adc), &bad.uri(), std::time::Duration::ZERO, &client).await,
        None,
        "a failed exchange never invents a token"
    );
    let snapshot = gcloud::cache_snapshot();
    assert_eq!(
        snapshot
            .iter()
            .map(|(_, token)| token.as_str())
            .collect::<Vec<_>>(),
        vec!["ya29.integration-kept"],
        "a failed refetch must leave the held token in the cache"
    );
}

// ── 5. the dispatcher arm ─────────────────────────────────────────────────

/// The `gcloud_adc` arm in `resolve_bearer_at` serves the minted token (the row's
/// static key is REPLACED, not appended to).
#[tokio::test]
async fn resolve_bearer_serves_the_minted_adc_token() {
    let _serial = adc_serial();
    let adc_dir = ScratchDir::in_env_temp("gcloud-adc-", "arm");
    let adc = scratch_adc(&adc_dir, "arm");
    let endpoint = mount_token_server("ya29.arm-token").await.uri();
    let _override = install(AdcFileSource::Explicit(Some(adc)), Some(endpoint));

    let store_dir = ScratchDir::in_env_temp("gcloud-adc-", "store");
    let auth_file = store_dir.join("provider-auth.json");
    let got = resolve_bearer_at(
        &provider("gw", "gcloud_adc", "static-key", false),
        &auth_file,
        &store_dir,
        &reqwest::Client::new(),
        true,
    )
    .await;
    assert_eq!(
        got.as_deref(),
        Some("ya29.arm-token"),
        "the ADC token is the effective bearer"
    );
    assert!(
        !auth_file.exists(),
        "the arm must not persist the token it just minted"
    );
}

/// `useGcloudTokenAuth: true` enables the flow on an ordinary `api_key` row (the
/// spec's "enable via the `use_gcloud_token_auth` setting" — `authMode` is not the
/// only door).
#[tokio::test]
async fn the_gcloud_flag_enables_the_arm_on_an_api_key_row() {
    let _serial = adc_serial();
    let adc_dir = ScratchDir::in_env_temp("gcloud-adc-", "flag");
    let adc = scratch_adc(&adc_dir, "flag");
    let endpoint = mount_token_server("ya29.flag-token").await.uri();
    let _override = install(AdcFileSource::Explicit(Some(adc)), Some(endpoint));

    let store_dir = ScratchDir::in_env_temp("gcloud-adc-", "store");
    let got = resolve_bearer_at(
        &provider("gw", "api_key", "static-key", true),
        &store_dir.join("provider-auth.json"),
        &store_dir,
        &reqwest::Client::new(),
        true,
    )
    .await;
    assert_eq!(got.as_deref(), Some("ya29.flag-token"));
}

/// The `service_account` rejection, at the arm boundary: the row degrades to `None`
/// (= the static key) and the diagnostic names the fix. The diagnostic is asserted
/// through the debug log (the ADC path never surfaces an error at the boundary, so
/// the log is the only place a user can learn why).
#[allow(clippy::await_holding_lock)] // the debuglog target is process-global
#[tokio::test]
async fn resolve_bearer_degrades_on_a_service_account_and_logs_the_fix() {
    let _serial = adc_serial();
    let adc_dir = ScratchDir::in_env_temp("gcloud-adc-", "service");
    let adc = adc_dir.join("adc.json");
    std::fs::write(
        &adc,
        serde_json::json!({
            "type": "service_account",
            "client_email": "svc@project.iam.gserviceaccount.com",
            "private_key": "-----BEGIN PRIVATE KEY-----",
            "token_uri": "https://oauth2.googleapis.com/token"
        })
        .to_string(),
    )
    .unwrap();
    let _override = install(AdcFileSource::Explicit(Some(adc)), None);

    // The log dir is this test's own (the `commands/sessions.rs` shape) so the
    // assertion never reads a sibling's lines, and it is disabled on the way out.
    let log_dir = ScratchDir::in_env_temp("gcloud-adc-", "log");
    struct RestoreDebuglog;
    impl Drop for RestoreDebuglog {
        fn drop(&mut self) {
            fulcrum_lib::agent::debuglog::init(false, None);
        }
    }
    let _log = RestoreDebuglog;
    fulcrum_lib::agent::debuglog::init(true, Some(log_dir.to_path_buf()));

    let store_dir = ScratchDir::in_env_temp("gcloud-adc-", "store");
    let got = resolve_bearer_at(
        &provider("gw", "gcloud_adc", "static-key", false),
        &store_dir.join("provider-auth.json"),
        &store_dir,
        &reqwest::Client::new(),
        true,
    )
    .await;
    assert_eq!(
        got, None,
        "a rejected ADC file degrades to the static key — never a blank, never an Err"
    );
    let logged = std::fs::read_to_string(log_dir.join("supervisor.log"))
        .expect("the rejection was logged (a silent ADC failure is undebuggable)");
    assert!(
        logged.contains("service_account"),
        "the diagnostic must name the offending type:\n{logged}"
    );
    assert!(
        logged.contains("gcloud auth application-default login"),
        "the diagnostic must name the fix the user can run:\n{logged}"
    );
}

/// The boundary never errors: no ADC file at all + a row with NO static key →
/// `None` (the "serve the empty static key" answer the caller already handles),
/// and no request is attempted.
#[tokio::test]
async fn resolve_bearer_never_errors_at_the_boundary() {
    let _serial = adc_serial();
    // The override installs NO adc file (the override replaces discovery, so this
    // is "no ADC file exists") and no endpoint (so the real Google endpoint would
    // be used — which proves the call returns before the network by still
    // finishing promptly).
    let store_dir = ScratchDir::in_env_temp("gcloud-adc-", "store");
    let got = resolve_bearer_at(
        &provider("gw", "gcloud_adc", "", false),
        &store_dir.join("provider-auth.json"),
        &store_dir,
        &reqwest::Client::new(),
        true,
    )
    .await;
    assert_eq!(
        got, None,
        "absent ADC + no static key is `None`, not an error"
    );
}

/// The env precedence, at the dispatcher (`LITELLM_GCLOUD_TOKEN_AUTH` beats the
/// row's flag in both directions; an unrecognised value defers to the row).
#[allow(clippy::await_holding_lock)] // the override + the env are process-global
#[tokio::test]
async fn env_override_beats_the_provider_flag() {
    let _lock = env_lock();
    let adc_dir = ScratchDir::in_env_temp("gcloud-adc-", "env");
    let adc = scratch_adc(&adc_dir, "env");
    let server = mount_token_server("ya29.env-token").await;
    let _override = install(
        AdcFileSource::Explicit(Some(adc.clone())),
        Some(server.uri()),
    );
    let store_dir = ScratchDir::in_env_temp("gcloud-adc-", "store");
    let auth_file = store_dir.join("provider-auth.json");
    let client = reqwest::Client::new();

    let hits = || async { server.received_requests().await.unwrap_or_default().len() };

    // `=1` on a row that did NOT opt in → the arm fires.
    gcloud::cache_clear();
    let _on = set_env("LITELLM_GCLOUD_TOKEN_AUTH", "1");
    let got = resolve_bearer_at(
        &provider("gw-env-on", "api_key", "static-key", false),
        &auth_file,
        &store_dir,
        &client,
        true,
    )
    .await;
    assert_eq!(
        got.as_deref(),
        Some("ya29.env-token"),
        "`=1` enables the flow for every row"
    );
    assert!(
        hits().await >= 1,
        "the mint actually hit the token endpoint"
    );
    drop(_on);

    // `=false` on a row that DID opt in → the arm does not fire (no new request).
    gcloud::cache_clear();
    let before = hits().await;
    let _off = set_env("LITELLM_GCLOUD_TOKEN_AUTH", "false");
    let got = resolve_bearer_at(
        &provider("gw-env-off", "gcloud_adc", "static-key", true),
        &auth_file,
        &store_dir,
        &client,
        true,
    )
    .await;
    assert_eq!(
        got, None,
        "`=false` refuses the flow even for an opted-in row"
    );
    assert_eq!(
        hits().await,
        before,
        "a refused flow must not touch the token endpoint"
    );
    drop(_off);

    // An unrecognised value → the row decides (a typo must not silently disable a
    // configured flow).
    gcloud::cache_clear();
    let _typo = set_env("LITELLM_GCLOUD_TOKEN_AUTH", "yes-please");
    let got = resolve_bearer_at(
        &provider("gw-env-typo", "api_key", "static-key", true),
        &auth_file,
        &store_dir,
        &client,
        true,
    )
    .await;
    assert_eq!(
        got.as_deref(),
        Some("ya29.env-token"),
        "an unrecognised env value defers to the provider flag"
    );
    drop(_typo);
    gcloud::cache_clear();
}

/// With the env UNSET and the row's flag off, the ADC flow is invisible: a plain
/// `api_key` row is served by the default arm and the token endpoint is never
/// contacted. (The env is process-global state, so the unset is explicit — a
/// developer's exported `LITELLM_GCLOUD_TOKEN_AUTH` must not leak in here.)
#[tokio::test]
async fn an_ordinary_row_never_touches_the_adc_flow() {
    // `adc_serial()` ALREADY holds `ENV_LOCK` (it is a non-reentrant
    // `std::sync::Mutex` — locking it twice in one thread deadlocks, which is the
    // one way this suite can hang), so the env guard is taken without a second
    // lock here.
    let _serial = adc_serial();
    let _unset = remove_env("LITELLM_GCLOUD_TOKEN_AUTH");
    let adc_dir = ScratchDir::in_env_temp("gcloud-adc-", "off");
    let adc = scratch_adc(&adc_dir, "off");
    let server = mount_token_server("ya29.unwanted").await;
    let _override = install(AdcFileSource::Explicit(Some(adc)), Some(server.uri()));
    let store_dir = ScratchDir::in_env_temp("gcloud-adc-", "store");

    let got = resolve_bearer_at(
        &provider("gw", "api_key", "static-key", false),
        &store_dir.join("provider-auth.json"),
        &store_dir,
        &reqwest::Client::new(),
        true,
    )
    .await;
    assert_eq!(got, None, "an `api_key` row is the default arm's");
    assert_eq!(
        server.received_requests().await.unwrap_or_default().len(),
        0,
        "the ADC flow must not run for a row that did not ask"
    );
}

/// The ADC flow does not consume the `execute_helpers` gate: with the seeding flag
/// `false` (the "app startup spawns nothing" path) the ADC arm still runs, because
/// it is a POST and not a subprocess.
#[tokio::test]
async fn the_adc_arm_runs_even_with_execute_helpers_false() {
    let _serial = adc_serial();
    let adc_dir = ScratchDir::in_env_temp("gcloud-adc-", "seed");
    let adc = scratch_adc(&adc_dir, "seed");
    let endpoint = mount_token_server("ya29.seeded").await.uri();
    let _override = install(AdcFileSource::Explicit(Some(adc)), Some(endpoint));
    let store_dir = ScratchDir::in_env_temp("gcloud-adc-", "store");

    let got = resolve_bearer_at(
        &provider("gw", "gcloud_adc", "static-key", false),
        &store_dir.join("provider-auth.json"),
        &store_dir,
        &reqwest::Client::new(),
        false,
    )
    .await;
    assert_eq!(
        got.as_deref(),
        Some("ya29.seeded"),
        "the seeding gate gates SUBPROCESSES, not the native exchange"
    );
}

// ── 6. the real discovery path (env var, scratch HOME) ────────────────────

/// The `GOOGLE_APPLICATION_CREDENTIALS` leg, end-to-end through the PRODUCTION
/// discovery function (`token`, not the `*_for_paths` seam) — with the env pointed
/// at a scratch file and `HOME` pointed at an empty scratch dir, so the developer's
/// real ADC file cannot be the thing under test.
#[allow(clippy::await_holding_lock)] // the env is process-global
#[tokio::test]
async fn token_discovers_the_adc_file_named_by_the_env_var() {
    // `adc_serial()` holds `ENV_LOCK` for the whole span (see the note in
    // `an_ordinary_row_never_touches_the_adc_flow` — a second `env_lock()` in the
    // same thread would deadlock).
    let _serial = adc_serial();
    let adc_dir = ScratchDir::in_env_temp("gcloud-adc-", "envvar");
    let adc = scratch_adc(&adc_dir, "envvar");
    let empty_home = ScratchDir::in_env_temp("gcloud-adc-", "home");
    let endpoint = mount_token_server("ya29.from-env-var").await.uri();
    // The override carries ONLY the endpoint: with `adc_file: None` in the
    // override... it would replace discovery, so instead install nothing and let
    // the env drive discovery (the endpoint override is what keeps this off the
    // real Google).
    let _override = install(AdcFileSource::Discover, Some(endpoint));
    let _env = set_env(gcloud::ADC_ENV_VAR, &adc.display().to_string());
    let _home = set_env("HOME", &empty_home.display().to_string());

    let got = gcloud::token(&adc_dir, &reqwest::Client::new()).await;
    assert_eq!(
        got.as_deref(),
        Some("ya29.from-env-var"),
        "the env-named ADC file must be found by the production discovery path"
    );
}

/// The same path with NO ADC file anywhere (env unset, `HOME` an empty scratch
/// dir): `None`, and the config dir untouched. `config_dir` is in the signature
/// for interface symmetry — the ADC file never lives there, and this pins that no
/// stray file appears in it.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn token_is_none_when_no_adc_file_exists_anywhere() {
    let _lock = env_lock();
    gcloud::cache_clear();
    let empty_home = ScratchDir::in_env_temp("gcloud-adc-", "home");
    let config_dir = ScratchDir::in_env_temp("gcloud-adc-", "config");
    let _env = remove_env(gcloud::ADC_ENV_VAR);
    let _home = set_env("HOME", &empty_home.display().to_string());
    let _unset_toggle = remove_env("LITELLM_GCLOUD_TOKEN_AUTH");

    let got = gcloud::token(config_dir.path(), &reqwest::Client::new()).await;
    assert_eq!(got, None, "no ADC file anywhere is a plain miss");
    assert!(
        watched_listing(config_dir.path()).is_empty(),
        "the ADC flow wrote into the app's config dir"
    );
}

// ── 7. the refresher's `gcloud_adc` route ─────────────────────────────────

/// The store refresher's `flow = "gcloud_adc"` arm is a LABEL route: an ADC
/// credential carries the user's ADC file, not a minted token, so the loop
/// returns it UNCHANGED rather than trying to rotate something it cannot rotate
/// (and never persists a minted ADC token).
#[tokio::test]
async fn the_refresher_passes_a_gcloud_adc_credential_through_unchanged() {
    let cred =
        ProviderCredential::OAuth(fulcrum_lib::agent::provider_auth::store::OAuthCredential {
            flow: "gcloud_adc".to_string(),
            access_token: "ya29.stored".to_string(),
            refresh_token: Some("adc-refresh".to_string()),
            expires_at: Some(1_700_000_000_000),
            base_url: "https://gw.example/v1".to_string(),
            client_id: Some("client".to_string()),
            token_endpoint: None,
            resource: None,
        });
    let client = reqwest::Client::new();
    let next = fulcrum_lib::agent::provider_auth::refresh(&cred, &client)
        .await
        .expect("the gcloud_adc route is a no-op, never an error");
    assert_eq!(
        next, cred,
        "an ADC credential is returned byte-for-byte unchanged"
    );
}

// ── 8. the constants the spec pins by name ────────────────────────────────

/// The numbers the spec fixes (50 minutes, Google's fixed endpoint, the
/// `authorized_user` shape) — pinned so a well-meaning "tidy-up" reddens here.
#[test]
fn the_spec_pinned_constants() {
    assert_eq!(gcloud::CACHE_TTL_MS, 50 * 60 * 1000, "the 50-minute cache");
    assert_eq!(
        gcloud::TOKEN_ENDPOINT,
        "https://oauth2.googleapis.com/token",
        "the fixed endpoint (no discovery)"
    );
    assert_eq!(gcloud::ADC_ENV_VAR, "GOOGLE_APPLICATION_CREDENTIALS");

    // A 50-minute cache inside Google's 60-minute token lifetime is the whole
    // safety argument for not reading `expires_in` — record it as a number.
    // WHY 50 minutes and not 60: Google access tokens live 3599 s, so a
    // 50-minute ceiling is the whole safety argument for never reading
    // `expires_in` — the cache can only ever serve a token with at least 10
    // minutes of life left. Asserted through a binding (not a literal) so clippy
    // sees a runtime comparison: the NUMBER is the reason, and widening the TTL to
    // 60 would silently start serving expired tokens.
    let google_token_lifetime_ms = 60 * 60 * 1000;
    assert!(
        gcloud::CACHE_TTL_MS < google_token_lifetime_ms,
        "the cache TTL must stay below Google's own token lifetime"
    );
}

/// `parse_adc` is the module's validation surface and the `service_account`
/// rejection is its reason for existing — asserted from OUTSIDE the crate so the
/// integration surface (what `commands/` and T5/T6 will call) is what is pinned.
#[test]
fn parse_adc_rejects_a_service_account_from_outside_the_crate() {
    let err = gcloud::parse_adc(
        r#"{"type":"service_account","client_email":"svc@x.iam","private_key":"k"}"#,
        Path::new("/scratch/adc.json"),
    )
    .expect_err("a service account is never a usable ADC credential");
    let msg = gcloud::describe_error(&err, Some(Path::new("/scratch/adc.json")));
    assert!(msg.contains("service_account"), "{msg}");
    assert!(
        msg.contains("gcloud auth application-default login"),
        "{msg}"
    );

    // And the happy shape parses.
    let dir = ScratchDir::in_env_temp("gcloud-adc-", "parse");
    let adc = scratch_adc(&dir, "parse");
    let contents = std::fs::read_to_string(&adc).unwrap();
    let cred: AdcCredential = gcloud::parse_adc(&contents, &adc).expect("a valid file parses");
    assert_eq!(cred.client_id, "it-parse-client");
    assert_eq!(cred.source, adc);
}
