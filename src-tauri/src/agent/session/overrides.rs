//! Per-start session overrides (`SessionStartOverrides`) and model/thinking
//! resolution helpers shared by the coding surface and narrowed tenants
//! (Mail, Task Assistant, Chat).

use std::collections::HashMap;

use crate::agent::errors::SessionError;
use crate::agent::harness::{Model, ModelCatalog};
use crate::agent::policy::FilePolicy;
use crate::types::ContextUsage;

use super::{remembered_thinking_level, resolve_composed_model, resolve_native_model};

/// Per-start overrides allowing isolated tenants (Mail, Task Assistant, Chat)
/// to reuse `establish_worker_session` with a custom system prompt, narrowed
/// or opt-in tool allowlist, subagent/MCP switches, dedicated file policy,
/// model/thinking defaults, and zero Space registration.
#[derive(Clone)]
pub(super) struct SessionStartOverrides {
    pub(super) system_prompt: Option<String>,
    pub(super) enabled_tools: Option<Vec<String>>,
    pub(super) subagent_enabled: bool,
    /// A tenant's file-policy override. `None` ⇒ `settings.file_policy` verbatim.
    pub(super) file_policy: Option<FilePolicy>,
    /// Optional per-tenant model default (`"provider/id"`), tried ahead of
    /// `settings.default_model` on fresh session start. Unresolvable/stale keys
    /// degrade to the standard resolution chain rather than hard-failing.
    pub(super) default_model: Option<String>,
    /// Optional per-tenant thinking-level default, tried ahead of
    /// `remembered_thinking_level` and `settings.default_thinking_level` on
    /// fresh session start when supported by the resolved model.
    pub(super) default_thinking_level: Option<String>,
    /// Whether configured MCP servers are exposed to this Worker (`true` for
    /// coding sessions and legacy tenants; controlled by `settings.chat.allow_mcp`
    /// for Chat).
    pub(super) mcp_enabled: bool,
}

impl SessionStartOverrides {
    pub(super) fn default_main() -> Self {
        Self {
            system_prompt: None,
            enabled_tools: None,
            subagent_enabled: true,
            file_policy: None,
            default_model: None,
            default_thinking_level: None,
            mcp_enabled: true,
        }
    }
}

/// The resume context (`establish_worker_session`'s `resume` parameter): the
/// stored `session_id`, resolved `model`, stored `thinkingLevel`, desktop
/// `archived` flag (ADR 0016), stored `title`, `context_usage`, and `cost_usd`.
pub(super) struct ResumeCtx {
    pub(super) session_id: String,
    pub(super) model: Model,
    pub(super) stored_level: Option<String>,
    pub(super) archived: bool,
    pub(super) title: Option<String>,
    pub(super) context_usage: Option<ContextUsage>,
    pub(super) cost_usd: Option<f64>,
    pub(super) pending_handoff: bool,
}

/// Resolve a fresh session's model, preferring `override_model` (e.g.
/// `settings.chat.default_model`) when present and resolvable in `catalog`,
/// then falling back to `resolve_native_model(catalog, settings_default)`.
pub(super) fn resolve_override_model(
    catalog: &ModelCatalog,
    override_model: &Option<String>,
    settings_default: &Option<String>,
) -> Result<Model, SessionError> {
    if let Some(key) = override_model.as_deref() {
        if let Some(model) = resolve_composed_model(catalog, key) {
            return Ok(model);
        }
    }
    resolve_native_model(catalog, settings_default)
}

/// Resolve a session's thinking level, preferring `override_level` (if set and
/// supported by `model`), then the standard chain: remembered > stored >
/// `settings_default` > `None`.
pub(super) fn resolve_override_thinking_level(
    override_level: &Option<String>,
    remembered: &HashMap<String, String>,
    stored_level: &Option<String>,
    settings_default: &Option<String>,
    model: &Model,
) -> Option<String> {
    override_level
        .as_ref()
        .filter(|l| model.supports_thinking_level(l))
        .cloned()
        .or_else(|| remembered_thinking_level(remembered, model))
        .or_else(|| {
            stored_level
                .as_ref()
                .filter(|l| model.supports_thinking_level(l))
                .cloned()
        })
        .or_else(|| {
            settings_default
                .as_ref()
                .filter(|l| model.supports_thinking_level(l))
                .cloned()
        })
}
