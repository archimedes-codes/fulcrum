//! Single-turn tool-less LLM completion helper for inline Mail AI quick actions.
//!
//! Lives in its own child module of `agent::session` rather than extending
//! baselined `naming.rs` (2007/2007), while following the exact same
//! `effective_catalog` + `provider_factory` + `ModelRequest` + bounded
//! `ProviderEvent::TextDelta` stream-drain pattern.

use std::time::Duration;

use futures_util::StreamExt;
use tokio_util::sync::CancellationToken;

use crate::agent::errors::SessionError;
use crate::agent::harness::provider::{
    ChatMessage, ChatRole, FinishReason, MessageContent, ModelOptions, ModelRequest, ProviderEvent,
};
use crate::agent::harness::ModelKey;
use crate::config::load_settings;

use super::{resolve_composed_model, resolve_native_model, SessionManager};

/// Options for [`SessionManager::run_single_turn_stream`].
pub struct SingleTurnStreamOptions<'a> {
    pub model_override: Option<&'a str>,
    pub session_tag: &'a str,
    pub timeout: Duration,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
}

/// Completed outcome of [`SessionManager::run_single_turn_stream`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SingleTurnStreamResult {
    pub text: String,
    pub model_used: String,
    pub cut: bool,
}

/// Returns `true` when `base_url` points at a local loopback endpoint
/// (`localhost`, `127.*`, or `[::1]`) where local inference servers such as
/// Ollama or LM Studio legitimately run without an API key.
pub(crate) fn is_loopback_base_url(base_url: &str) -> bool {
    let lower = base_url.trim().to_ascii_lowercase();
    for prefix in ["http://localhost", "https://localhost"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.is_empty() || rest.starts_with(':') || rest.starts_with('/') {
                return true;
            }
        }
    }
    for prefix in ["http://127.", "https://127."] {
        if lower.starts_with(prefix) {
            return true;
        }
    }
    for prefix in ["http://[::1]", "https://[::1]"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.is_empty() || rest.starts_with(':') || rest.starts_with('/') {
                return true;
            }
        }
    }
    false
}

impl SessionManager {
    /// Runs a single-turn, tool-less completion against the resolved model and
    /// returns the collected assistant text.
    pub async fn run_single_turn(
        &self,
        system_prompt: &str,
        user_prompt: &str,
        model_override: Option<&str>,
        session_tag: &str,
        timeout: Duration,
    ) -> Result<String, SessionError> {
        self.run_single_turn_with_model_id(
            system_prompt,
            user_prompt,
            model_override,
            session_tag,
            timeout,
        )
        .await
        .map(|(text, _)| text)
    }

    /// Runs a single-turn, tool-less completion and returns
    /// `(response_text, resolved_model_label)` so callers like
    /// `mail_translate_message` can accurately report `model_used`.
    pub async fn run_single_turn_with_model_id(
        &self,
        system_prompt: &str,
        user_prompt: &str,
        model_override: Option<&str>,
        session_tag: &str,
        timeout: Duration,
    ) -> Result<(String, String), SessionError> {
        let catalog = self.effective_catalog(None, true).await;
        let settings = load_settings(&self.config_dir);
        // LAZY fallback. The eager form of this line
        // (`unwrap_or(resolve_native_model(…)?)`) EVALUATES its argument before
        // choosing, and that argument carries a `?` — so a caller that named a
        // perfectly good `model_override` still paid the default resolution, and
        // failed with "no models available for the native session" whenever the
        // catalog has no default and no selectable model. A Mail quick action that
        // asked for an explicit model id is the case: the requested model EXISTS and
        // the call died on an unrelated absence. `map_or_else` evaluates the
        // fallback only when the override genuinely did not resolve, which keeps the
        // documented fallback behaviour and drops the spurious failure.
        let requested = model_override.map(str::trim).filter(|k| !k.is_empty());
        let model = match requested {
            Some(key) => resolve_composed_model(&catalog, key)
                .or_else(|| catalog.models.iter().find(|m| m.id == key).cloned())
                .map_or_else(
                    || resolve_native_model(&catalog, &settings.default_model),
                    Ok,
                ),
            None => resolve_native_model(&catalog, &settings.default_model),
        }?;
        let model_label = ModelKey::from(&model).to_string();
        if model.api_key.is_empty() && !is_loopback_base_url(&model.base_url) {
            return Err(SessionError::Command {
                error: format!("no configured API key for model `{model_label}`"),
            });
        }

        let mut messages = Vec::with_capacity(2);
        if !system_prompt.trim().is_empty() {
            messages.push(ChatMessage {
                role: ChatRole::System,
                content: MessageContent::Text(system_prompt.to_string()),
                tool_call_id: None,
                tool_calls: None,
            });
        }
        messages.push(ChatMessage {
            role: ChatRole::User,
            content: MessageContent::Text(user_prompt.to_string()),
            tool_call_id: None,
            tool_calls: None,
        });

        let request = ModelRequest {
            model: model.id.clone(),
            messages,
            tools: Vec::new(),
            options: ModelOptions {
                temperature: Some(0.0),
                max_tokens: None,
                reasoning_effort: None,
                stream: true,
            },
            session_id: Some(format!("mail-{session_tag}")),
        };

        let provider = (self.provider_factory)(&model);
        // The `timeout` bounds the WHOLE round trip, connection included. It used
        // to start AFTER `provider.complete(&request).await` returned, so the one
        // phase with a real network handshake in it — opening the stream — was the
        // only phase with no deadline. A provider that accepts the TCP connection
        // and then never sends response headers parked the caller indefinitely,
        // and the documented `timeout` never applied to it. `text` lives inside the
        // block because a caller that gets a deadline error gets no text back, and
        // the successful path is the only one that needs it.
        let (text, drained) = tokio::time::timeout(timeout, async {
            let mut stream =
                provider
                    .complete(&request)
                    .await
                    .map_err(|e| SessionError::Command {
                        error: e.to_string(),
                    })?;
            let mut text = String::new();
            let finish = loop {
                match stream.next().await {
                    Some(ProviderEvent::TextDelta(delta)) => text.push_str(&delta),
                    Some(ProviderEvent::Done(finish)) => break finish,
                    Some(ProviderEvent::Error(e)) => {
                        return Err(SessionError::Command {
                            error: e.to_string(),
                        });
                    }
                    Some(_) => {}
                    None => {
                        return Err(SessionError::Command {
                            error: "single-turn stream ended without a finish_reason".to_string(),
                        })
                    }
                }
            };
            Ok::<_, SessionError>((text, finish))
        })
        .await
        .map_err(|_| SessionError::Command {
            error: format!("single-turn request timed out after {timeout:?}"),
        })??;

        if drained == FinishReason::Error {
            return Err(SessionError::Command {
                error: "single-turn provider finished with error".to_string(),
            });
        }
        // A `Length` finish means the assistant message was CUT OFF mid-reply, and
        // every caller of this helper parses the text it gets back as a complete
        // JSON object (a triage label, a translation, a draft body). Returning the
        // clipped text would make the caller report a confidently wrong answer —
        // a half-written JSON payload either fails to parse or, worse, parses as a
        // truncated value. So truncation is an error, stated as truncation.
        if drained == FinishReason::Length {
            return Err(SessionError::Command {
                error: format!(
                    "single-turn response was truncated at the model's output limit after \
                     {} bytes (model `{model_label}`) — the reply is incomplete and was \
                     not returned; retry with a shorter prompt or a larger-output model",
                    text.len()
                ),
            });
        }

        Ok((text, model_label))
    }

    /// Runs a strictly tool-less, streaming single-turn completion with
    /// cooperative cancellation and per-delta callback.
    ///
    /// Unlike [`Self::run_single_turn_with_model_id`], `FinishReason::Length`
    /// returns `Ok(SingleTurnStreamResult { text, model_used, cut: true })` so
    /// streaming prose callers (such as compose assist) can keep partial text
    /// and surface a truncation hint instead of discarding the draft.
    pub async fn run_single_turn_stream<F>(
        &self,
        system_prompt: &str,
        user_prompt: &str,
        opts: SingleTurnStreamOptions<'_>,
        cancel: CancellationToken,
        mut on_delta: F,
    ) -> Result<SingleTurnStreamResult, SessionError>
    where
        F: FnMut(&str) + Send,
    {
        if cancel.is_cancelled() {
            return Err(SessionError::Command {
                error: "cancelled".to_string(),
            });
        }

        let catalog = self.effective_catalog(None, true).await;
        let settings = load_settings(&self.config_dir);
        let requested = opts.model_override.map(str::trim).filter(|k| !k.is_empty());
        let model = match requested {
            Some(key) => resolve_composed_model(&catalog, key)
                .or_else(|| catalog.models.iter().find(|m| m.id == key).cloned())
                .map_or_else(
                    || resolve_native_model(&catalog, &settings.default_model),
                    Ok,
                ),
            None => resolve_native_model(&catalog, &settings.default_model),
        }?;
        let model_label = ModelKey::from(&model).to_string();
        if model.api_key.is_empty() && !is_loopback_base_url(&model.base_url) {
            return Err(SessionError::Command {
                error: format!("no configured API key for model `{model_label}`"),
            });
        }

        let mut messages = Vec::with_capacity(2);
        if !system_prompt.trim().is_empty() {
            messages.push(ChatMessage {
                role: ChatRole::System,
                content: MessageContent::Text(system_prompt.to_string()),
                tool_call_id: None,
                tool_calls: None,
            });
        }
        messages.push(ChatMessage {
            role: ChatRole::User,
            content: MessageContent::Text(user_prompt.to_string()),
            tool_call_id: None,
            tool_calls: None,
        });

        let request = ModelRequest {
            model: model.id.clone(),
            messages,
            tools: Vec::new(),
            options: ModelOptions {
                temperature: opts.temperature,
                max_tokens: opts.max_tokens,
                reasoning_effort: None,
                stream: true,
            },
            session_id: Some(format!("mail-{}", opts.session_tag)),
        };

        let provider = (self.provider_factory)(&model);
        let timeout = opts.timeout;
        let (text, finish) = tokio::time::timeout(timeout, async {
            let mut stream = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    return Err(SessionError::Command {
                        error: "cancelled".to_string(),
                    });
                }
                res = provider.complete(&request) => {
                    res.map_err(|e| SessionError::Command {
                        error: e.to_string(),
                    })?
                }
            };
            let mut text = String::new();
            let finish = loop {
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => {
                        return Err(SessionError::Command {
                            error: "cancelled".to_string(),
                        });
                    }
                    evt = stream.next() => {
                        match evt {
                            Some(ProviderEvent::TextDelta(delta)) => {
                                if !delta.is_empty() {
                                    on_delta(&delta);
                                    text.push_str(&delta);
                                }
                            }
                            Some(ProviderEvent::Done(finish)) => break finish,
                            Some(ProviderEvent::Error(e)) => {
                                return Err(SessionError::Command {
                                    error: e.to_string(),
                                });
                            }
                            Some(_) => {}
                            None => {
                                return Err(SessionError::Command {
                                    error: "single-turn stream ended without a finish_reason"
                                        .to_string(),
                                });
                            }
                        }
                    }
                }
            };
            Ok::<_, SessionError>((text, finish))
        })
        .await
        .map_err(|_| SessionError::Command {
            error: format!("single-turn request timed out after {timeout:?}"),
        })??;

        if finish == FinishReason::Error {
            return Err(SessionError::Command {
                error: "single-turn provider finished with error".to_string(),
            });
        }

        Ok(SingleTurnStreamResult {
            text,
            model_used: model_label,
            cut: finish == FinishReason::Length,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use futures_util::stream::{self, BoxStream};
    use tempfile::TempDir;

    use crate::agent::harness::provider::{
        ChatRole, FinishReason, ModelRequest, Provider, ProviderError, ProviderEvent,
    };
    use crate::agent::harness::{Model, ModelCatalog};
    use crate::agent::SessionManager;

    struct ScriptedProvider {
        chunks: Vec<ProviderEvent>,
        delay: Option<Duration>,
        /// Stalls BEFORE the stream is returned, which is the phase the timeout
        /// used not to cover (opening the connection).
        connect_delay: Option<Duration>,
        seen: Arc<Mutex<Vec<ModelRequest>>>,
    }

    #[async_trait::async_trait]
    impl Provider for ScriptedProvider {
        async fn complete(
            &self,
            req: &ModelRequest,
        ) -> Result<BoxStream<'static, ProviderEvent>, ProviderError> {
            self.seen.lock().unwrap().push(req.clone());
            let chunks = self.chunks.clone();
            let delay = self.delay;
            if let Some(connect) = self.connect_delay {
                tokio::time::sleep(connect).await;
            }
            let s = stream::unfold(
                (chunks.into_iter(), delay),
                |(mut iter, delay)| async move {
                    if let Some(d) = delay {
                        tokio::time::sleep(d).await;
                    }
                    iter.next().map(|evt| (evt, (iter, None)))
                },
            );
            Ok(Box::pin(s))
        }
    }

    /// One-line constructor so adding a field to the fixture is a one-line edit
    /// at the call sites.
    fn scripted(
        chunks: Vec<ProviderEvent>,
        delay: Option<Duration>,
        connect_delay: Option<Duration>,
        seen: Arc<Mutex<Vec<ModelRequest>>>,
    ) -> ScriptedProvider {
        ScriptedProvider {
            chunks,
            delay,
            connect_delay,
            seen,
        }
    }

    fn two_model_catalog() -> ModelCatalog {
        let mk = |id: &str| Model {
            id: id.to_string(),
            provider: "fake".to_string(),
            base_url: "http://fake".to_string(),
            api_key: "sk-test".to_string(),
            context_window: 128_000,
            cost_per_mtok_in: 0.0,
            cost_per_mtok_out: 0.0,
            supports_tools: true,
            supports_thinking: false,
            thinking_levels: Vec::new(),
            api: Some("openai-completions".to_string()),
        };
        ModelCatalog {
            models: vec![mk("default-model"), mk("fast-translate")],
            default_model: Some("fake/default-model".to_string()),
            compaction: crate::agent::harness::catalog::CompactionConfig::default(),
        }
    }

    #[tokio::test]
    async fn run_single_turn_drains_text_deltas_and_honors_model_override_and_session_tag() {
        let dir = TempDir::new().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_clone = seen.clone();

        let mut sm = SessionManager::new(dir.path().to_path_buf());
        sm.set_catalog(two_model_catalog());
        sm.set_provider_factory(move |_m: &Model| {
            Box::new(scripted(
                vec![
                    ProviderEvent::TextDelta("{\"ok\":".into()),
                    ProviderEvent::TextDelta("true}".into()),
                    ProviderEvent::Done(FinishReason::Stop),
                ],
                None,
                None,
                seen_clone.clone(),
            ))
        });

        let (text, model_used) = sm
            .run_single_turn_with_model_id(
                "System instructions",
                "User payload",
                Some("fake/fast-translate"),
                "translate",
                Duration::from_secs(5),
            )
            .await
            .expect("single turn succeeds");

        assert_eq!(text, r#"{"ok":true}"#);
        assert_eq!(model_used, "fake/fast-translate");

        let reqs = seen.lock().unwrap();
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0].model, "fast-translate");
        assert!(reqs[0].tools.is_empty());
        assert!(reqs[0].options.stream);
        assert_eq!(reqs[0].session_id.as_deref(), Some("mail-translate"));
        assert_eq!(reqs[0].messages.len(), 2);
        assert_eq!(reqs[0].messages[0].role, ChatRole::System);
        assert_eq!(reqs[0].messages[1].role, ChatRole::User);
    }

    #[tokio::test]
    async fn run_single_turn_errors_on_timeout_and_provider_error() {
        let dir = TempDir::new().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_clone = seen.clone();

        let mut sm = SessionManager::new(dir.path().to_path_buf());
        sm.set_catalog(two_model_catalog());
        sm.set_provider_factory(move |_m: &Model| {
            Box::new(scripted(
                vec![ProviderEvent::Done(FinishReason::Stop)],
                Some(Duration::from_millis(250)),
                None,
                seen_clone.clone(),
            ))
        });

        let err = sm
            .run_single_turn("sys", "user", None, "slow", Duration::from_millis(25))
            .await
            .expect_err("timeout must error");
        assert!(err.to_string().to_lowercase().contains("timed out"));

        let seen2 = Arc::new(Mutex::new(Vec::new()));
        let mut sm2 = SessionManager::new(dir.path().to_path_buf());
        sm2.set_catalog(two_model_catalog());
        sm2.set_provider_factory(move |_m: &Model| {
            Box::new(scripted(
                vec![ProviderEvent::Error(ProviderError::Fatal(
                    "upstream 502".into(),
                ))],
                None,
                None,
                seen2.clone(),
            ))
        });
        let err2 = sm2
            .run_single_turn("sys", "user", None, "err", Duration::from_secs(5))
            .await
            .expect_err("provider error must surface");
        assert!(err2.to_string().contains("502"));
    }

    /// A `Length` finish means the reply was CUT OFF, and every caller parses the
    /// returned text as a complete JSON payload. Returning the clipped text would
    /// surface a confidently wrong answer, so truncation is an error.
    #[tokio::test]
    async fn run_single_turn_rejects_a_length_finish_instead_of_returning_clipped_text() {
        let dir = TempDir::new().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let mut sm = SessionManager::new(dir.path().to_path_buf());
        sm.set_catalog(two_model_catalog());
        sm.set_provider_factory(move |_m: &Model| {
            Box::new(scripted(
                vec![
                    ProviderEvent::TextDelta("{\"label\":\"indu".into()),
                    ProviderEvent::Done(FinishReason::Length),
                ],
                None,
                None,
                seen.clone(),
            ))
        });

        let err = sm
            .run_single_turn("sys", "user", None, "triage", Duration::from_secs(5))
            .await
            .expect_err("a truncated reply must not be returned as if complete");
        let msg = err.to_string();
        assert!(msg.contains("truncated"), "unexpected message: {msg}");
        assert!(msg.contains("output limit"), "unexpected message: {msg}");
    }

    /// The `timeout` used to start AFTER `complete()` resolved, so the connect
    /// phase — the one with a real handshake — had no deadline at all and a
    /// provider that accepted a connection then went silent parked the caller.
    #[tokio::test]
    async fn run_single_turn_timeout_covers_the_provider_connect_phase() {
        let dir = TempDir::new().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let mut sm = SessionManager::new(dir.path().to_path_buf());
        sm.set_catalog(two_model_catalog());
        sm.set_provider_factory(move |_m: &Model| {
            Box::new(scripted(
                vec![ProviderEvent::Done(FinishReason::Stop)],
                None,
                Some(Duration::from_millis(400)),
                seen.clone(),
            ))
        });

        let err = sm
            .run_single_turn(
                "sys",
                "user",
                None,
                "slow-connect",
                Duration::from_millis(40),
            )
            .await
            .expect_err("a stalled connect must hit the timeout");
        assert!(
            err.to_string().to_lowercase().contains("timed out"),
            "expected a timeout, got: {err}"
        );
    }

    /// A `model_override` that DOES resolve must not depend on the default model
    /// existing. The eager `unwrap_or(resolve_native_model(…)?)` evaluated the
    /// fallback — a `?` — before choosing, so this call failed on an unrelated
    /// absence of any selectable default.
    #[tokio::test]
    async fn run_single_turn_uses_a_resolved_override_when_no_default_model_exists() {
        let dir = TempDir::new().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let mut catalog = two_model_catalog();
        // No default, and nothing selectable: `resolve_native_model` fails here.
        catalog.default_model = None;
        for model in &mut catalog.models {
            model.supports_tools = false;
        }
        let mut sm = SessionManager::new(dir.path().to_path_buf());
        sm.set_catalog(catalog);
        sm.set_provider_factory(move |_m: &Model| {
            Box::new(scripted(
                vec![
                    ProviderEvent::TextDelta("translated".into()),
                    ProviderEvent::Done(FinishReason::Stop),
                ],
                None,
                None,
                seen.clone(),
            ))
        });

        let (text, model_used) = sm
            .run_single_turn_with_model_id(
                "",
                "payload",
                Some("fast-translate"),
                "translate",
                Duration::from_secs(5),
            )
            .await
            .expect("an explicitly named model must resolve without a default");
        assert_eq!(text, "translated");
        assert_eq!(model_used, "fake/fast-translate");

        // And with NO override the same catalog still reports the real problem.
        let err = sm
            .run_single_turn("", "payload", None, "translate", Duration::from_secs(5))
            .await
            .expect_err("no override and no default is a genuine failure");
        assert!(err.to_string().contains("no models"), "{err}");
    }
}
