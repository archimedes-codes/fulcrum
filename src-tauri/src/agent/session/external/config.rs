//! External ACP harness config-option changes (`model` and `thought_level`)
//! and mid-session cross-harness switching.

use std::sync::Arc;

use serde_json::{json, Value};

use crate::agent::acp::discovery::is_acp_model;
use crate::agent::errors::SessionError;
use crate::agent::events::EventSink;
use crate::agent::harness::ModelKey;
use crate::config::load_settings;

use super::super::{
    native_capabilities, remembered_thinking_level, resolve_composed_model,
    synthesize_catalog_config_options, NativeConfigState, SessionManager,
};
use super::{set_pending_handoff_flag, with_image_capability};

impl SessionManager {
    /// Handle `set_config_option` when either the current session or the target
    /// model involves an external ACP harness. Returns `Ok(None)` for pure
    /// native-to-native changes.
    pub(in crate::agent::session) async fn try_set_config_option_external(
        &self,
        session_id: &str,
        config_id: &str,
        value: &str,
        sink: &Arc<dyn EventSink>,
    ) -> Result<Option<Vec<Value>>, SessionError> {
        let Some(db) = &self.driver.db else {
            return Ok(None);
        };
        let Some(row) = db
            .session(session_id)
            .map_err(|e| SessionError::Io(format!("failed to read session row: {e}")))?
        else {
            return Ok(None);
        };

        let current_live_acp = self.acp_manager.harness_id_of(session_id);
        let persisted_harness = db
            .session_harness(session_id)
            .ok()
            .flatten()
            .and_then(|b| b.harness_id);
        let current_harness = current_live_acp.clone().or(persisted_harness.clone());

        let catalog = self.effective_catalog(None, true).await;

        match config_id {
            "model" => {
                let Some(key) = ModelKey::parse(value) else {
                    return Ok(None);
                };
                let Some(target_model) = catalog
                    .models
                    .iter()
                    .find(|m| m.provider == key.provider && m.id == key.id)
                    .cloned()
                else {
                    return Ok(None);
                };

                let target_harness: Option<String> = if is_acp_model(&target_model) {
                    Some(target_model.provider.clone())
                } else {
                    None
                };

                // Pure native → native: let the existing native path run untouched.
                if current_harness.is_none() && target_harness.is_none() {
                    return Ok(None);
                }

                // Restricted tenants (Chat, Mail, Task Assistant, Scratchpad)
                // cannot enforce their tool/file policies through an external
                // ACP process.
                if target_harness.is_some() {
                    self.assert_unrestricted_for_external_harness(session_id)
                        .await?;
                }

                let stored_caps: Value =
                    serde_json::from_str(&row.capabilities_json).unwrap_or(Value::Null);
                let mut current_level = self
                    .with_session(session_id, |s| {
                        s.config_state
                            .as_ref()
                            .and_then(|c| c.thinking_level.clone())
                    })
                    .flatten()
                    .or_else(|| {
                        stored_caps
                            .get("thinkingLevel")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    });

                if let Some(level) = &current_level {
                    let valid = !target_model.thinking_levels.is_empty()
                        && target_model.supports_thinking_level(level);
                    if !valid {
                        current_level = remembered_thinking_level(
                            &load_settings(&self.config_dir).default_thinking_levels,
                            &target_model,
                        );
                    }
                }

                let mut caps = native_capabilities(&target_model, current_level.as_deref());
                let mut mark_handoff = false;

                if current_harness == target_harness {
                    // Same external ACP harness — forward live if running.
                    if current_live_acp.is_some() {
                        self.acp_manager
                            .set_config_option(session_id, "model", &target_model.id)
                            .await?;
                        if let Some(level) = &current_level {
                            self.acp_manager
                                .set_config_option(session_id, "thought_level", level)
                                .await?;
                        }
                        caps = with_image_capability(
                            caps,
                            self.acp_manager.supports_images(session_id),
                        );
                    }
                } else {
                    // Cross-harness switch! Tear down the old live backend cleanly
                    // while preserving the Fulcrum session row & transcript.
                    if current_live_acp.is_some() {
                        self.acp_manager.close(session_id).await;
                    } else if let Some(wm) = self.worker_manager.get() {
                        if wm.handle_for(session_id).is_some() {
                            let _ = wm.detach(session_id);
                            self.with_session_mut(session_id, |s| {
                                s.live = None;
                            });
                        }
                    }

                    db.set_session_harness(session_id, target_harness.as_deref(), None)
                        .map_err(|e| {
                            SessionError::Io(format!("failed to update session harness: {e}"))
                        })?;

                    let has_prior_messages = db
                        .messages_for(session_id)
                        .map(|m| !m.is_empty())
                        .unwrap_or(false);
                    if has_prior_messages {
                        mark_handoff = true;
                        set_pending_handoff_flag(&mut caps, true);
                    }
                }

                let _ = db.update_session_capabilities(session_id, &caps.to_string());
                if mark_handoff {
                    self.pending_handoffs
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .insert(session_id.to_string());
                }
                self.with_session_entry(session_id, |state| {
                    state.config_state = Some(NativeConfigState {
                        model: target_model.clone(),
                        thinking_level: current_level.clone(),
                    });
                    state.parked_native_handoff =
                        current_harness != target_harness && target_harness.is_none();
                });

                let options = synthesize_catalog_config_options(
                    &catalog,
                    &target_model,
                    current_level.as_deref(),
                )
                .ok_or_else(|| SessionError::Command {
                    error: "no config options available".to_string(),
                })?;
                sink.emit(
                    "session-update",
                    json!({
                        "sessionId": session_id,
                        "update": { "sessionUpdate": "config_option_update", "configOptions": options },
                    }),
                );
                Ok(Some(options))
            }
            "thought_level" => {
                if current_harness.is_none() {
                    return Ok(None);
                }
                if value.is_empty() {
                    return Err(SessionError::Command {
                        error: "a thinking level must be non-empty".to_string(),
                    });
                }
                if current_live_acp.is_some() {
                    self.acp_manager
                        .set_config_option(session_id, "thought_level", value)
                        .await?;
                }

                let stored_caps: Value =
                    serde_json::from_str(&row.capabilities_json).unwrap_or(Value::Null);
                let model = self
                    .with_session(session_id, |s| {
                        s.config_state.as_ref().map(|c| c.model.clone())
                    })
                    .flatten()
                    .or_else(|| {
                        stored_caps
                            .get("model")
                            .and_then(Value::as_str)
                            .and_then(|k| resolve_composed_model(&catalog, k))
                    })
                    .ok_or_else(|| SessionError::UnknownSession {
                        id: session_id.to_string(),
                    })?;

                let mut caps = native_capabilities(&model, Some(value));
                if current_live_acp.is_some() {
                    caps =
                        with_image_capability(caps, self.acp_manager.supports_images(session_id));
                }
                if stored_caps
                    .get("pendingHandoff")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    set_pending_handoff_flag(&mut caps, true);
                }
                let _ = db.update_session_capabilities(session_id, &caps.to_string());
                self.with_session_entry(session_id, |state| {
                    state.config_state = Some(NativeConfigState {
                        model: model.clone(),
                        thinking_level: Some(value.to_string()),
                    });
                });

                let options = synthesize_catalog_config_options(&catalog, &model, Some(value))
                    .ok_or_else(|| SessionError::Command {
                        error: "no config options available".to_string(),
                    })?;
                sink.emit(
                    "session-update",
                    json!({
                        "sessionId": session_id,
                        "update": { "sessionUpdate": "config_option_update", "configOptions": options },
                    }),
                );
                Ok(Some(options))
            }
            _ => Ok(None),
        }
    }
}
