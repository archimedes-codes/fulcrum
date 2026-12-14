//! Desktop `provider_auth` facade over [`fulcrum_harness_core::provider_auth`].
//!
//! Re-exports the full `provider_auth` surface at its historical desktop path
//! while automatically installing [`fulcrum_harness_coding::key_helper_runner::ChildprocKeyHelperRunner`]
//! as the process-wide default [`KeyHelperRunner`] on first use of
//! [`resolve_bearer`], [`resolve_bearer_at`], [`run_budget_tick`],
//! [`run_key_helper`], [`key_helper::run`], or [`budget::run_budget_tick`].
//!
//! Mobile builds depend on `fulcrum-harness-core` directly (never this
//! umbrella crate), so mobile stays fail-closed on `!command` helpers with zero
//! subprocess dependencies.

use std::path::Path;
use std::sync::{Arc, Mutex};

use fulcrum_harness_coding::key_helper_runner::ensure_default_key_helper_runner;

pub use fulcrum_harness_core::provider_auth::{
    adc_file_path, auth_file_path, authenticate_oidc, classify_status, cli_sso,
    credential_from_session, describe_error, gcloud, gcloud_token, gcloud_token_auth_enabled,
    is_expiring_soon, litellm_oauth, litellm_oauth_login, load, now_epoch_millis, oidc, parse_adc,
    poll_all, poll_key_info, poll_team_info, poll_user_info, remove_credential,
    resolve_bearer_at_with_runner, save, should_probe, store, store_credential, AdcCredential,
    BudgetEndpoint, BudgetFacts, BudgetPoller, DenialMemory, KeyBudget, KeyHelperOutput,
    KeyHelperRunner, OAuthCredential, OidcCredential, OidcSession, PollStatus, ProviderAuthStore,
    ProviderCredential, ProviderLoginStep, ProviderSource, TeamBudget, TeamDto, UserBudget,
    BUDGET_POLL_INTERVAL_MILLIS, REFRESH_LEAD_MILLIS,
};

/// Desktop `key_helper` module facade that auto-installs
/// `ChildprocKeyHelperRunner` when [`run`] is called.
pub mod key_helper {
    use fulcrum_harness_coding::key_helper_runner::ensure_default_key_helper_runner;
    pub use fulcrum_harness_core::provider_auth::key_helper::{
        install_default_runner, run_with_optional_runner, run_with_runner,
        run_with_timeout_and_runner, KeyHelperOutput, KeyHelperRunner, HELPER_TIMEOUT,
        MAX_HELPER_OUTPUT_BYTES, REJECTED_INTERPRETERS, REJECTED_METACHARACTERS,
    };

    /// Run a `!command` key helper using the installed desktop
    /// `ChildprocKeyHelperRunner` by default.
    pub async fn run(api_key: &str) -> Result<String, String> {
        ensure_default_key_helper_runner();
        fulcrum_harness_core::provider_auth::key_helper::run(api_key).await
    }
}

/// Desktop `budget` module facade that auto-installs `ChildprocKeyHelperRunner`
/// when [`run_budget_tick`] is called.
pub mod budget {
    use std::sync::{Arc, Mutex};

    use fulcrum_harness_coding::key_helper_runner::ensure_default_key_helper_runner;
    pub use fulcrum_harness_core::provider_auth::budget::{
        classify_status, poll_all, poll_key_info, poll_team_info, poll_user_info, should_probe,
        BudgetEndpoint, BudgetFacts, BudgetPoller, DenialMemory, KeyBudget, PollStatus,
        ProviderSource, TeamBudget, UserBudget, BUDGET_POLL_INTERVAL_MILLIS,
    };

    pub async fn run_budget_tick(
        poller: &Arc<Mutex<BudgetPoller>>,
        client: &reqwest::Client,
        force: Option<&str>,
        execute_helpers: bool,
    ) {
        ensure_default_key_helper_runner();
        fulcrum_harness_core::provider_auth::budget::run_budget_tick(
            poller,
            client,
            force,
            execute_helpers,
        )
        .await
    }
}

pub async fn run_key_helper(api_key: &str) -> Result<String, String> {
    key_helper::run(api_key).await
}

pub async fn run_budget_tick(
    poller: &Arc<Mutex<BudgetPoller>>,
    client: &reqwest::Client,
    force: Option<&str>,
    execute_helpers: bool,
) {
    budget::run_budget_tick(poller, client, force, execute_helpers).await
}

pub async fn resolve_bearer(
    provider: &fulcrum_harness_core::config_types::ProviderConfig,
    config_dir: &Path,
    client: &reqwest::Client,
    execute_helpers: bool,
) -> Option<String> {
    ensure_default_key_helper_runner();
    fulcrum_harness_core::provider_auth::resolve_bearer(
        provider,
        config_dir,
        client,
        execute_helpers,
    )
    .await
}

pub async fn resolve_bearer_at(
    provider: &fulcrum_harness_core::config_types::ProviderConfig,
    auth_file: &Path,
    config_dir: &Path,
    client: &reqwest::Client,
    execute_helpers: bool,
) -> Option<String> {
    ensure_default_key_helper_runner();
    fulcrum_harness_core::provider_auth::resolve_bearer_at(
        provider,
        auth_file,
        config_dir,
        client,
        execute_helpers,
    )
    .await
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[tokio::test]
    async fn desktop_umbrella_auto_installs_key_helper_runner() {
        let out = super::run_key_helper("!echo desktop-ok").await.unwrap();
        assert_eq!(out, "desktop-ok");
    }
}
