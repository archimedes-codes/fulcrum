//! Model discovery for external ACP harnesses.
//!
//! Probes an enabled [`ExternalHarnessConfig`] by spawning it, running
//! `initialize` + `session/new` under a bounded timeout, extracting its
//! advertised models and thinking levels, and tearing the probe process down.
//! Results are cached in `EffectiveCatalog`'s shared `ProviderDiscovery` map
//! so subsequent catalog reads are instant unless `force_refresh` names the
//! harness id.

use std::collections::HashMap;
use std::time::Duration;

use archimedes_codes_harness_worker::harness::{
    DiscoveredMeta, Model, ProviderDiscovery, DEFAULT_CONTEXT_WINDOW,
};

use crate::config::{ExternalHarnessConfig, Settings};

use super::client::{AcpClient, AcpClientCallbacks};
use super::protocol::{extract_discovered_models, DiscoveredAcpModel};

const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// `base_url` prefix identifying `Model` rows backed by an external ACP harness.
///
/// We discriminate ACP models by `base_url` rather than `Model.api` because
/// `archimedes_codes_harness_worker::harness::Model::is_selectable()` requires a parseable `WireApi`
/// (e.g. `"openai-completions"`). Setting `api` to a valid wire keeps ACP
/// models selectable in `ModelCatalog::selectable()` and `ModelDto.selectable`.
pub const ACP_BASE_URL_PREFIX: &str = "acp://";

/// Returns `true` if `model` is routed to an external ACP harness.
pub fn is_acp_model(model: &Model) -> bool {
    model.base_url.starts_with(ACP_BASE_URL_PREFIX)
}

/// Probe an external ACP harness for its advertised models and thinking levels.
pub async fn probe_acp_harness(
    harness: &ExternalHarnessConfig,
) -> Result<Vec<DiscoveredAcpModel>, String> {
    let cwd = std::env::temp_dir();
    let client = AcpClient::spawn(
        &harness.command,
        &harness.args,
        &harness.env,
        &cwd,
        AcpClientCallbacks::default(),
    )
    .map_err(|e| e.to_string())?;

    let probe = async {
        client.initialize().await.map_err(|e| e.to_string())?;
        let created = client.session_new(&cwd).await.map_err(|e| e.to_string())?;
        let models = extract_discovered_models(&created);
        client.close_and_kill(Some(&created.session_id)).await;
        Ok::<Vec<DiscoveredAcpModel>, String>(models)
    };

    match tokio::time::timeout(PROBE_TIMEOUT, probe).await {
        Ok(res) => res,
        Err(_) => {
            client.close_and_kill(None).await;
            Err(format!("timed out probing ACP harness '{}'", harness.id))
        }
    }
}

/// Convert discovered ACP models (or static fallback IDs) into
/// `ProviderDiscovery` entries.
pub fn to_discovered_entries(
    discovered: &[DiscoveredAcpModel],
    static_fallback: &[String],
) -> HashMap<String, DiscoveredMeta> {
    if !discovered.is_empty() {
        return discovered
            .iter()
            .map(|m| {
                let mut meta = DiscoveredMeta::default();
                if !m.thinking_levels.is_empty() {
                    meta.supports_thinking = Some(true);
                    meta.thinking_levels = Some(m.thinking_levels.clone());
                }
                (m.id.clone(), meta)
            })
            .collect();
    }
    static_fallback
        .iter()
        .filter(|id| !id.trim().is_empty())
        .map(|id| (id.clone(), DiscoveredMeta::default()))
        .collect()
}

/// Append models from all enabled `settings.external_harnesses` into
/// `user_models` (and register their ids in `shadowed`).
///
/// Called from `EffectiveCatalog::resolve_with`. When `settings.external_harnesses`
/// is empty, this is a zero-cost no-op that spawns nothing.
pub async fn append_external_harness_models(
    settings: &Settings,
    force_refresh: Option<&str>,
    cache: &mut HashMap<String, ProviderDiscovery>,
    user_models: &mut Vec<Model>,
    shadowed: &mut Vec<String>,
) {
    for harness in &settings.external_harnesses {
        if !harness.enabled || harness.id.trim().is_empty() || harness.command.trim().is_empty() {
            continue;
        }
        let cache_key = format!("acp:{}", harness.id);
        let entry = cache.entry(cache_key).or_default();
        let bypass = force_refresh == Some(harness.id.as_str());

        if !entry.succeeded || bypass {
            match probe_acp_harness(harness).await {
                Ok(discovered) => {
                    entry.models = to_discovered_entries(&discovered, &harness.models);
                    entry.succeeded = true;
                }
                Err(err) => {
                    crate::agent::debuglog::log(&format!(
                        "acp-discovery: failed for '{}': {err}",
                        harness.id
                    ));
                    entry.models = to_discovered_entries(&[], &harness.models);
                    entry.succeeded = !entry.models.is_empty();
                }
            }
        }

        shadowed.push(harness.id.clone());
        for (id, meta) in &entry.models {
            user_models.push(Model {
                id: id.clone(),
                provider: harness.id.clone(),
                base_url: format!("{ACP_BASE_URL_PREFIX}{}", harness.id),
                api_key: String::new(),
                context_window: meta.context_window.unwrap_or(DEFAULT_CONTEXT_WINDOW),
                cost_per_mtok_in: 0.0,
                cost_per_mtok_out: 0.0,
                supports_tools: true,
                supports_thinking: meta.supports_thinking.unwrap_or(false),
                thinking_levels: meta.thinking_levels.clone().unwrap_or_default(),
                api: Some("openai-completions".to_string()),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_discovered_entries_prefers_dynamic_and_falls_back_to_static() {
        let dyn_models = vec![DiscoveredAcpModel {
            id: "gemini-4-neon".to_string(),
            name: "Gemini 4 Neon".to_string(),
            thinking_levels: vec!["low".to_string(), "high".to_string()],
        }];
        let entries = to_discovered_entries(&dyn_models, &["fallback-1".to_string()]);
        assert_eq!(entries.len(), 1);
        let meta = entries.get("gemini-4-neon").unwrap();
        assert_eq!(meta.supports_thinking, Some(true));
        assert_eq!(
            meta.thinking_levels,
            Some(vec!["low".to_string(), "high".to_string()])
        );

        let fallback = to_discovered_entries(&[], &["fallback-1".to_string(), " ".to_string()]);
        assert_eq!(fallback.len(), 1);
        assert!(fallback.contains_key("fallback-1"));
    }

    #[test]
    fn synthesized_acp_model_is_selectable_in_catalog() {
        let model = Model {
            id: "gemini-4-neon".to_string(),
            provider: "antigravity".to_string(),
            base_url: format!("{ACP_BASE_URL_PREFIX}antigravity"),
            api_key: String::new(),
            context_window: DEFAULT_CONTEXT_WINDOW,
            cost_per_mtok_in: 0.0,
            cost_per_mtok_out: 0.0,
            supports_tools: true,
            supports_thinking: true,
            thinking_levels: vec!["low".to_string(), "high".to_string()],
            api: Some("openai-completions".to_string()),
        };
        assert!(is_acp_model(&model));
        assert!(
            model.is_selectable(),
            "ACP models must satisfy Model::is_selectable() so catalog.selectable() includes them"
        );
    }
}
