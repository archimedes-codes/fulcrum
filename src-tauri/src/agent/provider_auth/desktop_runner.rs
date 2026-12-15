//! The DESKTOP half of the `KeyHelperRunner` seam: the process-wide default
//! runner, installed once, and the reason it has to be installed at all.
//!
//! # What this file exists to prevent
//!
//! A provider row whose `api_key` starts with `!` is a KEY HELPER — the desktop
//! runs the command and uses its stdout as the bearer. That only works if SOMEONE
//! gave the engine a way to run a program, and the engine deliberately has no
//! default: `archimedes-codes-harness-core` carries no `tokio::process` and no
//! `libc` (mobile targets), so `key_helper::default_runner()` is a plain read of a
//! `OnceLock` that is EMPTY unless a host installs a runner.
//!
//! The install used to be a SIDE EFFECT of the umbrella's `provider_auth` facade:
//! every `resolve_bearer` / `resolve_bearer_at` / `key_helper::run` /
//! `budget::run_budget_tick` call went through a wrapper that called
//! `ensure_default_key_helper_runner()` before delegating. This manifest consumes
//! the engine from crates.io as six owner-named crates now, so that wrapper is
//! gone and NOTHING installs the runner on the resolve path.
//!
//! # Why the failure mode is SILENT, and why that is the whole argument
//!
//! Core maps the "no runner installed" `Err` to `None`, documented as "use the
//! row's static `api_key` as-is" (`core/src/provider_auth/mod.rs:106-107`), and
//! the desktop makes that literal at `session/mod.rs`'s `None =>
//! provider.api_key.clone()`. The error string is
//!
//! ```text
//! key helper execution is not available on this platform (no KeyHelperRunner installed)
//! ```
//!
//! and it reaches `debuglog`, not the user. So if this file's installer is never
//! called:
//!
//!   * NO compile error — every type still lines up;
//!   * NO error at the boundary — resolution never errors there by contract;
//!   * and every `!command` helper row quietly stops working. It does NOT "send a
//!     literal command string as an API key" — the mechanism is the ordinary
//!     STATIC-KEY FALLBACK, the same one a failing helper hits today. But a helper
//!     row's configured `api_key` IS its `!echo …` string, so the observable
//!     symptom looks like that, and that is exactly why it can be missed: a row
//!     that used to resolve to a real token starts resolving to its own command
//!     text, and nothing anywhere says so.
//!
//! Two blast radii, and one eager install covers both: the single production
//! resolve site (`session/mod.rs`), and `BudgetPoller`'s tick, which takes the
//! runner from its own guard and falls back to `key_helper::default_runner()`
//! (`core/src/provider_auth/budget.rs:921-924`). `BudgetPoller::with_key_helper_runner`
//! has ZERO callers repo-wide, so that fallback is not one of two paths — it is
//! the only one.

/// Install `ChildprocKeyHelperRunner` as the process-wide default key-helper
/// runner.
///
/// One line, delegated to `archimedes_codes_harness_coding::key_helper_runner::
/// ensure_default_key_helper_runner()`, which is the engine's own installer — this
/// file adds no behaviour and no state, it gives the desktop a named place to call
/// it from.
///
/// The module path is the DIRECT crate module, not `coding::harness::…`:
/// `key_helper_runner` is declared at `archimedes-codes-harness-coding`'s
/// `src/key_helper_runner.rs` and is NOT re-exported through `coding::harness`
/// (that module is `prompt` + `tool_specs`, four lines).
///
/// # Idempotence
///
/// Safe to call from more than one entry point. `install_default_runner` is a
/// `OnceLock::set` and it DISCARDS the `Result`
/// (`core/src/provider_auth/key_helper.rs:72-74`), so it is FIRST-WINS: the second
/// call is a no-op and cannot replace the first runner. That is also why a test
/// asserting the installed behaviour proves the DELEGATION and not the INSTALL —
/// see the smoke test in this file's `#[cfg(test)]` module.
pub fn install_desktop_key_helper_runner() {
    archimedes_codes_harness_coding::key_helper_runner::ensure_default_key_helper_runner();
}

#[cfg(test)]
mod tests {
    /// A SMOKE TEST of the delegation, and explicitly NOT the pin that the runner
    /// is installed.
    ///
    /// ⚠ THIS TEST CANNOT PROVE THE INSTALL, and reading its green as proof of the
    /// D3 claim would be a false green. Two reasons:
    ///
    ///   1. `install_default_runner` is FIRST-WINS with the `Result` discarded, and
    ///      there is no reset.
    ///   2. This test lives in the `fulcrum_lib` LIB-TEST BINARY, alongside
    ///      `src-tauri/src/agent/session/tests/mod.rs`'s
    ///      `resolve_substitutes_a_key_helper_bearer_into_models_and_discovery`,
    ///      which drives a `"!echo tok"` provider row through the same
    ///      `resolve_bearer`. libtest runs the tests in one binary concurrently on
    ///      separate threads, so whichever installs first wins — and this assertion
    ///      cannot tell which one that was. It would pass on a tree where this
    ///      file's installer was never called at all.
    ///
    /// What it DOES prove: the delegation compiles, the seam is wired, and
    /// `ChildprocKeyHelperRunner` really produces a helper's stdout through
    /// `resolve_bearer`. That is the umbrella's own
    /// `desktop_umbrella_auto_installs_key_helper_runner` re-expressed against the
    /// desktop's seam.
    ///
    /// The FRESH-PROCESS test — its own binary, with NO explicit install in it, so
    /// the only thing that could have installed the runner is the eager startup
    /// call — is what proves the install. Do not "simplify" that one into this
    /// test.
    #[cfg(unix)]
    #[tokio::test]
    async fn desktop_runner_delegates_to_the_coding_crate() {
        use crate::config::ProviderConfig;

        super::install_desktop_key_helper_runner();

        let dir = crate::test_support::ScratchDir::in_env_temp("desktop-runner-", "smoke");
        let row = ProviderConfig {
            id: "desktop-ok".to_string(),
            name: "Desktop runner smoke".to_string(),
            base_url: "https://gw.example/v1".to_string(),
            // A `!command` row: the helper's stdout is the bearer.
            api_key: "!echo desktop-ok".to_string(),
            api: "litellm".to_string(),
            key_url: None,
            // `"api_key"` is the auth mode whose arm runs the helper at all.
            auth_mode: "api_key".to_string(),
            headers: None,
            allow_insecure_http: false,
            use_gcloud_token_auth: false,
            oidc: None,
        };

        // The path is spelled through the module, not through `super::`: the
        // `resolve_bearer_at` re-export sits ~95 lines BELOW `mod desktop_runner;`
        // in `provider_auth/mod.rs`, and rustc's name resolution here rejected the
        // shorter form with E0425. Naming the module keeps this test independent of
        // where the re-export happens to sit in that file.
        let bearer = crate::agent::provider_auth::resolve_bearer_at(
            &row,
            &dir.path().join("provider-auth.json"),
            dir.path(),
            &reqwest::Client::new(),
            true, // execute_helpers — `false` short-circuits BEFORE the runner
        )
        .await;

        assert_eq!(
            bearer.as_deref(),
            Some("desktop-ok"),
            "the helper's stdout is the bearer. If this is `None`, the runner was not \
             installed and the row fell back to its static `api_key` (see this module's \
             header) — OR a sibling test in this binary installed first and this \
             assertion is not attributable to `install_desktop_key_helper_runner`. It \
             cannot tell you which, which is why it is a smoke test and not the pin."
        );
    }
}
