//! The session-naming PASS — two-stage async session titling with wire isolation
//! (ADR 0086, amending ADR 0037). In two halves:
//!
//! 1. The PRIMITIVES (pi's `generateTitle`, decomposed and extended): what text
//!    feeds the title prompt (first exchange for Stage 1, up to 5 interactions for
//!    Stage 2), how the model's answer is cleaned, which thinking level the
//!    request asks for, and which model the `sessionNamingModel` override names —
//!    pure functions, so each rule is testable on its own. They live in
//!    `naming/prompt.rs`; this file is the other half. (`user_only_excerpt` is
//!    the one primitive the ADR 0111 prompt-time trigger needed, so it stayed
//!    here next to its only caller.)
//! 2. The WIRE-UP: the guard ladder `stage_and_excerpt` sits on, reached from
//!    three triggers — `maybe_name_session` (the `agent_end` hook the router
//!    calls, plus ADR 0088's two nudges) and `maybe_name_session_from_prompt`
//!    (ADR 0111: the first message titles the session from its own `text`, since
//!    every other trigger needs the turn to have ended) — and the `name_session`
//!    task they spawn (the model call with `{id}-title` wire isolation, atomic
//!    `title_stage` transition in SQLite, `session-titled` emit, and per-session
//!    bookkeeping).
//!
//! Like `router.rs`, this is a CHILD module of `session`, so it may see the
//! parent's private items (the `SessionManager` fields, the naming bookkeep‐
//! ing map) with no visibility widening.

mod prompt;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex as StdMutex;
use std::time::Duration;

use futures_util::StreamExt;
use serde_json::json;

use crate::agent::diagnostics;
use crate::agent::events::EventSink;
use crate::agent::harness::catalog::Model;
use crate::agent::harness::provider::transport::TITLE_SESSION_SUFFIX;
use crate::agent::harness::provider::{
    ChatMessage, ChatRole, FinishReason, MessageContent, ModelOptions, ModelRequest, ProviderEvent,
};
use crate::agent::harness::SessionStore;
use crate::config::{load_settings, Settings};
use crate::storage::Db;
use crate::text::{cap_chars, clean_title};

use super::{EffectiveCatalog, ProviderFactory, SessionManager, SessionState};
// The wire-up half reads the primitives half. A plain private import, not a
// re-export: `naming.rs` is the only consumer and nothing outside the module
// tree reaches these through this path.
use prompt::{
    count_user_interactions, first_exchange_text, multi_turn_exchange_text, resolve_naming_model,
    resolve_naming_reasoning, title_prompt, EXCERPT_CAP,
};

/// The title's hard cap (pi: 80).
pub(crate) const TITLE_MAX_CHARS: usize = 80;
/// Consecutive title-request failures tolerated before naming stops
/// (pi: 3).
pub(crate) const MAX_FAILURES: u32 = 3;

/// The USER half of an excerpt, from text the caller holds directly (the
/// prompt-time trigger — see `maybe_name_session_from_prompt`).
///
/// Mirrors `first_exchange_text` exactly on the two things that make an excerpt
/// comparable: the `"User: "` label and the `EXCERPT_CAP` bound. A blank message
/// yields `None`, so a whitespace-only prompt spends no request and no slot of
/// the failure budget.
pub(crate) fn user_only_excerpt(text: &str) -> Option<String> {
    let body = text.trim();
    if body.is_empty() {
        return None;
    }
    Some(format!("User: {}", cap_chars(body, EXCERPT_CAP)))
}

/// Guard 6 as a decision: which stage transition this transcript earns, and
/// the excerpt to ask for. `None` means "decline this turn" — the caller
/// returns without counting a failure or claiming `in_flight`.
///
/// `seed_user_text` is the prompt-time trigger's stand-in for a transcript the
/// Worker has not written yet, and it is consulted in exactly ONE arm: stage 0
/// with zero interactions, which is the state a session is in the moment its
/// first prompt is sent. It deliberately does NOT override the
/// `interactions >= 1` arm — once the transcript has landed, the real exchange
/// (user line AND the assistant reply) is strictly better evidence than the
/// prompt alone, and the prompt-time trigger on a later message must not
/// downgrade it.
fn stage_and_excerpt(
    title_stage: i64,
    messages: &[ChatMessage],
    interactions: usize,
    seed_user_text: Option<&str>,
) -> Option<(i64, i64, String)> {
    if title_stage == 0 {
        if interactions >= 1 {
            let exchange = first_exchange_text(messages)?;
            return Some((0, 1, exchange));
        }
        // The FIRST prompt: nothing is persisted yet, so the caller's text IS
        // the excerpt. `None` from the seed (a blank message, or the `agent_end`
        // trigger, which has no seed) declines exactly as it always did.
        let exchange = user_only_excerpt(seed_user_text?)?;
        return Some((0, 1, exchange));
    }
    if title_stage == 1 && interactions >= 5 {
        let exchange = multi_turn_exchange_text(messages, 5)?;
        return Some((1, 2, exchange));
    }
    None
}

// ── The naming pass (the `agent_end` hook + the request) ──────────────────

/// How long the title request's stream may run before the task gives up on
/// it. The adapters bound themselves (`transport::build_client`'s connect +
/// read timeouts), so this is the backstop for a stream that dribbles for
/// ever without ever finishing — a naming pass must not hold a session's
/// `in_flight` flag open indefinitely.
const NAME_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// The per-session naming bookkeeping: `fails` counts REQUEST failures only
/// (a guard that merely declines is NOT a failure — pi's handler returns
/// from its guards without touching `failCount`); `in_flight` keeps two
/// `agent_end`s from spawning two requests for the same session.
#[derive(Debug, Default, Clone)]
pub(crate) struct NamingState {
    pub(crate) fails: u32,
    pub(crate) in_flight: bool,
}

/// Everything one title request needs, OWNED (the `subagent::dispatch_native`
/// shape — no `Arc<SessionManager>` back-pointer), so the task outlives the
/// router call that spawned it without touching the manager again.
pub(crate) struct NamingRequest {
    session_id: String,
    db: Arc<Db>,
    from_stage: i64,
    to_stage: i64,
    /// `None` when no sink was ever wired (`set_sink`): the EMIT is skipped,
    /// the WRITE is not — a title still deserves persisting.
    sink: Option<Arc<dyn EventSink>>,
    provider_factory: ProviderFactory,
    /// The effective-catalog supplier, read for the `sessionNamingModel`
    /// override ONLY (no override → never resolved: the common case pays no
    /// discovery round-trip).
    catalog: EffectiveCatalog,
    /// The session's own model (the `config_state` mirror, read at spawn
    /// time) — pi's `ctx.model`, and the override's fallback.
    session_model: Model,
    /// Read ONCE by `maybe_name_session` (the `record_session` precedent for
    /// the sync `load_settings`), so the master switch and the two naming
    /// settings cannot disagree mid-flight.
    settings: Settings,
    /// The conversation excerpt, read WITH the guards (the sync half): the
    /// task never re-reads the transcript, so the prompt always matches the
    /// transcript the guards accepted.
    exchange: String,
    state: Arc<StdMutex<HashMap<String, SessionState>>>,
}

/// How the title stream ended, before the answer is judged.
enum Drain {
    /// The stream reached `Done` (the reason decides success or failure).
    Done(FinishReason),
    /// No usable answer: a `ProviderEvent::Error`, a stream that stopped
    /// with no `Done` at all, or the timeout.
    Failed(String),
}

impl SessionManager {
    /// The `agent_end` hook (the port of pi's `session-name` handler):
    /// guard, then fire-and-forget. Never blocks the router — the model call
    /// is spawned, and every guard is a sync map or row read.
    ///
    /// Every early return consumes NOTHING: no failure counted, no
    /// `in_flight` set. `in_flight` is set at the last moment (step 7),
    /// because a guard that returned AFTER setting it would strand the
    /// session in `in_flight` for ever — the very state the exit teardown
    /// exists to clear.
    pub(crate) fn maybe_name_session(&self, session_id: &str) {
        self.name_session_if_due(session_id, None);
    }

    /// The PROMPT-TIME trigger: title the session from the message the user has
    /// just sent, without waiting for the turn to close.
    ///
    /// Why a second trigger is needed at all. `agent_end` is the only other
    /// stage-1 hook, and a long-running first turn never reaches it while the
    /// user is watching: measured live, a 74-minute implement-mode first turn
    /// sat at `title_stage = 0` with `agent_end` never fired. The ADR 0088
    /// nudge inside `send_prompt` cannot cover this case either — it reads
    /// `native_messages`, which the Worker populates asynchronously from store
    /// frames, so the message being sent right now is not in it yet (its own
    /// comment says so: "this prompt's own user row is invisible to the nudge").
    ///
    /// So this pass takes the excerpt from `text`, the argument the caller
    /// already holds. Every other guard is the SAME ladder: the master switch,
    /// the row, `is_subagent`, `title_stage`, the failure budget, the `in_flight`
    /// claim, and ADR 0086's `WHERE title_stage = ?` write. It is therefore safe
    /// to over-call, and it is called on EVERY prompt for exactly that reason —
    /// a prompt that arrives while a title is already in flight declines at the
    /// claim, and one that arrives after stage 1 landed declines at the row.
    pub(crate) fn maybe_name_session_from_prompt(&self, session_id: &str, text: &str) {
        self.name_session_if_due(session_id, Some(text));
    }

    /// The shared ladder. `seed_user_text` is `Some` only for the prompt-time
    /// trigger, and only ever feeds guard 6 — see `stage_and_excerpt`.
    fn name_session_if_due(&self, session_id: &str, seed_user_text: Option<&str>) {
        // 1. The master switch, and the two per-request settings read in the
        //    same breath (one `load_settings` for all three).
        let settings = load_settings(&self.config_dir);
        if !settings.session_naming_enabled {
            return;
        }
        // 2. No `Db` → no row to write (persistence is a no-op without it).
        let Some(db) = self.driver.db.clone() else {
            return;
        };
        // 3. The row. A missing row is pi's "ephemeral session" guard (with
        //    nothing to name, there is nothing to do); a SUBAGENT row is
        //    the same idea (a subagent's transcript is hidden —
        //    `list_sessions` filters `is_subagent = 0` — so naming it is
        //    meaningless); a row at title_stage >= 2 has settled its title
        //    (ADR 0086 two-stage lifecycle). A read failure declines this
        //    turn and the next `agent_end` retries.
        let Ok(Some(row)) = db.session(session_id) else {
            return;
        };
        if row.is_subagent || row.title_stage >= 2 {
            return;
        }
        // 4. The bookkeeping: the failure budget spent (pi's
        //    `failCount >= 3`), or one of our requests still running. READ
        //    ONLY (see the note above). The relay takes the `sessions` lock and
        //    releases it before returning — no guard survives this call.
        if self.naming_state(session_id, |state| {
            state.is_some_and(|s| s.in_flight || s.fails >= MAX_FAILURES)
        }) {
            return;
        }
        // 5. The session's own model — the live `config_state` mirror, the
        //    same source `set_config_option` re-synthesizes from. Absent
        //    (a session that never resolved one) → nothing to ask.
        let Some(session_model) = self
            .with_session(session_id, |row| {
                row.config_state.as_ref().map(|c| c.model.clone())
            })
            .flatten()
        else {
            return;
        };
        // 6. The excerpt. Load the transcript and count user interactions
        //    to determine whether to generate a Stage 1 title (turn 1) or
        //    Stage 2 settled title (interaction 5).
        let Ok(messages) = SessionStore::new(db.clone()).load_messages(session_id) else {
            return;
        };
        let interactions = count_user_interactions(&messages);
        let Some((from_stage, to_stage, exchange)) =
            stage_and_excerpt(row.title_stage, &messages, interactions, seed_user_text)
        else {
            return;
        };
        // A spawn needs a runtime. The router runs on a Worker pump task in
        // production; declining when there is none (the `sudo_exec` cleanup
        // precedent) is checked BEFORE the claim so a declined pass never
        // leaves `in_flight` set.
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        // 7. Claim the session (the write lock RE-CHECKS step 4: the router
        //    is per-session today, and a second caller would otherwise slip
        //    through the gap between the read and the claim). The relay owns
        //    the `None => insert` arm (the entry is born WITH the claim, exactly
        //    as the standalone naming map's entry was born before the merge) and
        //    holds the lock for
        //    the check-and-set only — the `spawn` below runs with no guard.
        let claimed = self.claim_naming(session_id, |state| {
            if state.in_flight || state.fails >= MAX_FAILURES {
                false
            } else {
                state.in_flight = true;
                true
            }
        });
        if !claimed {
            return;
        }
        let request = NamingRequest {
            session_id: session_id.to_string(),
            db,
            from_stage,
            to_stage,
            // The sink is the EMIT's source only — its absence costs the
            // push, never the title.
            sink: self.sink.get().cloned(),
            provider_factory: self.provider_factory.clone(),
            catalog: EffectiveCatalog {
                config_dir: self.config_dir.clone(),
                cache: self.discovery_cache.clone(),
                base: self.catalog.clone(),
            },
            session_model,
            settings,
            exchange,
            state: self.sessions.clone(),
        };
        handle.spawn(name_session(request));
    }
}

/// One title request, running as the fire-and-forget task `maybe_name_session`
/// spawned. Everything it needs is OWNED (`NamingRequest`), the provider is
/// built inside the task (the factory takes a `&Model`, and the model may be
/// the override, not the session's own), and the outcome is one conditional
/// SQL write plus one emit — never a UI error on a failure path.
pub(crate) async fn name_session(request: NamingRequest) {
    // `in_flight` is cleared on EVERY exit — every early return included —
    // by this guard, which is why no return path below clears it by hand.
    let _claimed = InFlightClaim {
        session_id: request.session_id.clone(),
        state: request.state.clone(),
    };
    let session_id = request.session_id.as_str();

    // pi's `settingsModel ?? ctx.model`: the override resolved against the
    // EFFECTIVE catalog (the settings' providers + live discovery — the same
    // core `effective_catalog` uses), falling back to the session's own model
    // when the key names nothing (pi never errors on a bad override). With
    // no override we do NOT resolve at all: no discovery round-trip for the
    // common case, and a blank key is "unset" (`resolve_naming_model`'s own
    // rule), so it costs nothing either.
    let model = match request.settings.session_naming_model.as_deref() {
        Some(key) if !key.trim().is_empty() => {
            let catalog = request.catalog.resolve(None).await;
            resolve_naming_model(&catalog, key).unwrap_or_else(|| request.session_model.clone())
        }
        _ => request.session_model.clone(),
    };

    // Auth: an unconfigured model is a SKIP, not a failure (pi's
    // `hasConfiguredAuth` guard — naming must not nag, and must not burn the
    // budget, over a provider the user never configured). It is not SILENT any
    // more (#143): a user who set no key and gets no title needs the log line
    // to learn that is why, but it still consumes nothing.
    if model.api_key.is_empty() {
        diagnostics::record(&format!(
            "session-name: no configured auth for model {}; skipping the title request for {session_id}",
            model.id
        ));
        return;
    }

    let reasoning_effort =
        resolve_naming_reasoning(&model, request.settings.session_naming_reasoning.as_deref());

    let model_request = ModelRequest {
        // The BARE id, NOT the composed `provider/id` key — the wire wants
        // the model's own name (`compact.rs::summarize` does the same).
        model: model.id.clone(),
        messages: vec![ChatMessage {
            role: ChatRole::User,
            content: MessageContent::Text(title_prompt(&request.exchange)),
            tool_call_id: None,
            tool_calls: None,
        }],
        tools: Vec::new(),
        options: ModelOptions {
            temperature: Some(0.0),
            max_tokens: None,
            reasoning_effort,
            stream: true,
        },
        // ADR 0086 wire isolation: the {id}-title pseudo-session id ensures
        // LiteLLM / proxy transport attaches an isolated x-litellm-session-id
        // and a unique x-request-id for title generation.
        session_id: Some(format!("{session_id}{TITLE_SESSION_SUFFIX}")),
    };

    let provider = (request.provider_factory)(&model);
    let mut stream = match provider.complete(&model_request).await {
        Ok(stream) => stream,
        Err(e) => {
            diagnostics::record(&format!(
                "session-name: the title request failed for {session_id}: {e}"
            ));
            note_failure(&request.state, session_id);
            return;
        }
    };
    // Drain the stream (the `compact.rs::summarize` shape): the text deltas
    // accumulate, `Done` ends it, and anything else that ends the stream is
    // a FAILURE — a truncated answer is not a partial success. The
    // non-text events are IGNORED: a thinking delta is not a title, and a
    // title request that somehow calls a tool has answered nothing.
    let mut text = String::new();
    let drained = tokio::time::timeout(NAME_REQUEST_TIMEOUT, async {
        while let Some(event) = stream.next().await {
            match event {
                ProviderEvent::TextDelta(delta) => text.push_str(&delta),
                ProviderEvent::Done(finish) => return Drain::Done(finish),
                ProviderEvent::Error(e) => return Drain::Failed(e.to_string()),
                _ => {}
            }
        }
        Drain::Failed("the title stream ended without a finish_reason".to_string())
    })
    .await;
    let drained = match drained {
        Ok(outcome) => outcome,
        Err(_) => Drain::Failed(format!(
            "the title request timed out after {NAME_REQUEST_TIMEOUT:?}"
        )),
    };
    let finish = match drained {
        Drain::Done(finish) => finish,
        Drain::Failed(why) => {
            diagnostics::record(&format!("session-name: {why} for {session_id}"));
            note_failure(&request.state, session_id);
            return;
        }
    };
    // `Done(Error)` is the provider's own "the stream ended badly".
    // For `Done(Length)`, only accept the cleaned title if it has at least 2 words
    // and contains no newlines; otherwise treat truncation as a failure.
    if finish == FinishReason::Error {
        diagnostics::record(&format!(
            "session-name: the title answer had an error ({finish:?}) for {session_id}"
        ));
        note_failure(&request.state, session_id);
        return;
    }
    let cleaned = clean_title(&text, Some(TITLE_MAX_CHARS));
    if finish == FinishReason::Length {
        let is_valid = match &cleaned {
            Some(title) => {
                let word_count = title.split_whitespace().count();
                word_count >= 2 && !text.trim().contains('\n') && !title.contains('\n')
            }
            None => false,
        };
        if !is_valid {
            diagnostics::record(&format!(
                "session-name: the title answer was truncated ({finish:?}) with no valid title for {session_id}"
            ));
            note_failure(&request.state, session_id);
            return;
        }
    }
    let Some(title) = cleaned else {
        // An answer that cleans to nothing is pi's `if (!title) onFailure()`:
        // writing `""` would label the session with nothing.
        diagnostics::record(&format!(
            "session-name: the model answered with no usable title for {session_id}"
        ));
        note_failure(&request.state, session_id);
        return;
    };
    // The write is CONDITIONAL in SQL (`WHERE title_stage = ?`), which guarantees
    // the two-stage lifecycle 0 -> 1 -> 2. If the stage changed mid-flight (or
    // the row vanished), the write is dropped harmlessly without counting as a failure.
    match request.db.set_session_title_stage(
        session_id,
        &title,
        request.from_stage,
        request.to_stage,
    ) {
        Ok(true) => {
            note_success(&request.state, session_id);
            // The push (Task 5's UI reads it: a live session's title arrives
            // by event because the boot `list_sessions` predates it).
            if let Some(sink) = request.sink.as_ref() {
                sink.emit(
                    "session-titled",
                    json!({ "sessionId": session_id, "title": title }),
                );
            }
        }
        Ok(false) => {}
        Err(e) => {
            diagnostics::record(&format!(
                "session-name: failed to write title for {session_id}: {e}"
            ));
            note_failure(&request.state, session_id);
        }
    }
}

/// The `in_flight` flag's owner: cleared on EVERY exit of `name_session`,
/// including a panic (a `Drop` runs while unwinding) — which is why the flag
/// is never cleared by hand at the return sites.
///
/// Holds the `SessionManager`'s merged per-session map (finding 13): the
/// naming bookkeeping is the row's `naming` slice, so "no entry" now means
/// either no row at all OR a row whose `naming` slice was cleared — and BOTH
/// are the torn-down signal the no-op rule below is about.
struct InFlightClaim {
    session_id: String,
    state: Arc<StdMutex<HashMap<String, SessionState>>>,
}

impl Drop for InFlightClaim {
    fn drop(&mut self) {
        // A MISSING entry is not re-created: the session was torn down while
        // the request was in flight (`on_session_exited_expected` /
        // `handle_crash` cleared the `naming` slice), and reviving it would
        // resurrect state for a session that no longer exists.
        if let Some(state) = self
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_mut(&self.session_id)
            .and_then(|row| row.naming.as_mut())
        {
            state.in_flight = false;
        }
    }
}

/// Count one REQUEST failure — the only kind that counts (a guard that
/// declines is not one) — and log the give-up line exactly once, on the way
/// IN to the limit (`==`, not `>=`, so the line is not repeated by every
/// later attempt: pi notifies once for the same reason).
///
/// An entry that is GONE is not re-created (the same rule `InFlightClaim`
/// follows): the session was torn down while this request was in flight, and
/// a late failure must not leave state behind for a session that is over.
fn note_failure(state: &StdMutex<HashMap<String, SessionState>>, session_id: &str) {
    if let Some(state) = state
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get_mut(session_id)
        .and_then(|row| row.naming.as_mut())
    {
        state.fails += 1;
        if state.fails == MAX_FAILURES {
            diagnostics::record(&format!(
                "session-name: naming failed {MAX_FAILURES} times for {session_id}; \
                 check the model configuration or set sessionNamingModel"
            ));
        }
    }
}

/// A title that landed clears the failure budget: a session that recovered
/// is not a session that gave up.
fn note_success(state: &StdMutex<HashMap<String, SessionState>>, session_id: &str) {
    if let Some(state) = state
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get_mut(session_id)
        .and_then(|row| row.naming.as_mut())
    {
        state.fails = 0;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashSet, VecDeque};
    use std::sync::{Arc, Mutex as StdMutex};

    use futures_util::stream::{self, BoxStream, StreamExt};
    use tokio::sync::{mpsc, Mutex, Notify};

    use super::prompt::{
        clean_ask_selection, count_user_interactions, first_exchange_text, message_text,
        multi_turn_exchange_text, resolve_naming_model, resolve_naming_reasoning, title_prompt,
        unrecognized_reasoning_log, EXCERPT_CAP,
    };
    use super::{note_failure, MAX_FAILURES, TITLE_MAX_CHARS};
    use super::{NamingState, SessionManager};
    use crate::agent::events::RpcEvent;
    use crate::agent::harness::catalog::{Model, ModelCatalog};
    use crate::agent::harness::model_key::ModelKey;
    use crate::agent::harness::provider::{
        ChatMessage, ChatRole, FinishReason, MessageContent, ModelRequest, Provider, ProviderError,
        ProviderEvent, ToolCall,
    };
    use crate::agent::harness::SessionStore;
    use crate::agent::session::tests::{
        level_test_model, open_db, temp_config_dir, write_settings_json, TestSink,
    };
    use crate::agent::session::{LiveWorkerSession, NativeConfigState};
    use crate::agent::tools::{ContentBlock, ImageRef};
    use crate::agent::worker::client::WorkerInboundEvent;
    use crate::storage::Db;
    use crate::test_support::ScratchDir;
    use crate::text::clean_title;
    use crate::types::SessionInfo;
    use serde_json::{json, Value};

    // ── Test doubles ───────────────────────────────────────────────────────

    /// A `ChatMessage` literal (the `compact.rs` tests' `text_msg` shape,
    /// widened to every role the excerpt rule discriminates on).
    fn msg(role: ChatRole, content: MessageContent) -> ChatMessage {
        ChatMessage {
            role,
            content,
            tool_call_id: None,
            tool_calls: None,
        }
    }

    fn text(role: ChatRole, t: &str) -> ChatMessage {
        msg(role, MessageContent::Text(t.to_string()))
    }

    fn user(t: &str) -> ChatMessage {
        text(ChatRole::User, t)
    }

    fn assistant(t: &str) -> ChatMessage {
        text(ChatRole::Assistant, t)
    }

    /// A catalog `Model` literal (`tests::level_test_model`'s shape;
    /// that helper is private to `session::tests` and is widened by
    /// R1, which is the task that needs it FROM `naming.rs`).
    fn test_model(provider: &str, id: &str, levels: &[&str]) -> Model {
        Model {
            id: id.to_string(),
            provider: provider.to_string(),
            base_url: String::new(),
            api_key: "k".to_string(),
            context_window: 128_000,
            cost_per_mtok_in: 0.0,
            cost_per_mtok_out: 0.0,
            supports_tools: true,
            supports_thinking: !levels.is_empty(),
            thinking_levels: levels.iter().map(|s| s.to_string()).collect(),
            api: Some("openai-completions".to_string()),
        }
    }

    fn catalog_of(models: Vec<Model>) -> ModelCatalog {
        ModelCatalog {
            models,
            ..ModelCatalog::default()
        }
    }

    /// The resolved model's identity as its composed key (so a failure names
    /// BOTH sides — the key asked for and the model that came back).
    fn key_of(m: &Model) -> String {
        ModelKey::from(m).to_string()
    }

    // ── `message_text` (the "text blocks only" rule) ───────────────────────

    #[test]
    fn a_blocks_message_joins_its_text_parts_and_skips_images() {
        let content = MessageContent::Blocks(vec![
            ContentBlock::Text {
                text: "First".into(),
            },
            // pi's filter is `b?.type === "text" && typeof b.text ===
            // "string"` — an image block carries no text, so it is not a
            // segment and (crucially) does not consume a `\n` of the join.
            ContentBlock::Image {
                image: ImageRef {
                    data: "aGVsbG8=".into(),
                    mime_type: "image/png".into(),
                },
            },
            ContentBlock::Text {
                text: "Second".into(),
            },
        ]);
        assert_eq!(message_text(&content), "First\nSecond");
    }

    #[test]
    fn a_text_message_is_verbatim_and_empty_blocks_are_empty() {
        assert_eq!(
            message_text(&MessageContent::Text("  raw  ".to_string())),
            "  raw  "
        );
        assert_eq!(message_text(&MessageContent::Blocks(vec![])), "");
    }

    // ── `first_exchange_text` (what feeds the prompt) ──────────────────────

    #[test]
    fn the_user_line_alone_is_a_complete_excerpt() {
        // The assistant side is OPTIONAL: a turn whose assistant output was
        // all tool calls still names from the user text (pi's
        // `conversationText` is non-empty on the user line alone).
        assert_eq!(
            first_exchange_text(&[user("How do I fix this bug?")]),
            Some("User: How do I fix this bug?".to_string())
        );
    }

    #[test]
    fn the_first_exchange_is_both_lines_in_role_order() {
        assert_eq!(
            first_exchange_text(&[user("How do I fix this bug?"), assistant("Here is how.")]),
            Some("User: How do I fix this bug?\nAssistant: Here is how.".to_string())
        );
    }

    #[test]
    fn only_the_first_message_of_each_side_is_taken() {
        let got = first_exchange_text(&[
            user("first question"),
            user("a second question"),
            assistant("first answer"),
            assistant("a second answer"),
        ])
        .expect("a user line exists");
        assert_eq!(got, "User: first question\nAssistant: first answer");
    }

    #[test]
    fn an_assistant_message_before_any_user_is_ignored() {
        // pi sets `foundAssistant` only when `foundUser` is already true, so
        // a preamble assistant row (a restored context, a subagent's echo)
        // can never be the excerpt's first line.
        assert_eq!(
            first_exchange_text(&[assistant("A preamble"), user("Real q"), assistant("Real a")]),
            Some("User: Real q\nAssistant: Real a".to_string())
        );
    }

    #[test]
    fn system_and_tool_rows_are_ignored() {
        // Only the two roles pi keeps (`msg.role !== "user" && !==
        // "assistant"` → continue): a system prompt is not something the user
        // is working on, and a tool result is machine output.
        let mut tool_row = msg(ChatRole::Tool, MessageContent::Text("tool output".into()));
        tool_row.tool_call_id = Some("call_1".into());
        assert_eq!(
            first_exchange_text(&[
                msg(
                    ChatRole::System,
                    MessageContent::Text("You are a helpful agent".into())
                ),
                user("q"),
                tool_row,
                assistant("a"),
            ]),
            Some("User: q\nAssistant: a".to_string())
        );
    }

    #[test]
    fn an_assistant_turn_of_only_tool_calls_still_names_from_the_user_text() {
        let mut calls = assistant("");
        calls.tool_calls = Some(vec![ToolCall {
            id: "call_1".into(),
            name: "bash".into(),
            arguments: json!({ "command": "ls" }),
            defect: None,
        }]);
        assert_eq!(
            first_exchange_text(&[user("list the files"), calls]),
            Some("User: list the files".to_string())
        );
    }

    #[test]
    fn each_side_is_capped_at_the_excerpt_cap_in_chars() {
        // 500 is the CAP, not a truncation marker: nothing is appended, and
        // the cap counts CHARS of the text (the `"<Role>: "` label sits
        // outside it, exactly as pi's `"User: " + userText` builds it).
        let got = first_exchange_text(&[user(&"a".repeat(600)), assistant(&"b".repeat(600))])
            .expect("a user line exists");
        let mut lines = got.split('\n');
        let user_line = lines.next().expect("the user line");
        let asst_line = lines.next().expect("the assistant line");
        assert_eq!(
            user_line.strip_prefix("User: ").unwrap().chars().count(),
            EXCERPT_CAP
        );
        assert_eq!(
            asst_line
                .strip_prefix("Assistant: ")
                .unwrap()
                .chars()
                .count(),
            EXCERPT_CAP
        );
        assert!(lines.next().is_none(), "exactly two lines: {got:?}");
    }

    #[test]
    fn a_multi_byte_excerpt_is_capped_without_splitting_a_code_point() {
        // `é` is two bytes, so 500 CHARS is 1000 bytes: a byte-slice cap
        // would either cut the title in half or panic mid-character. The
        // multi-byte spelling must survive to the cap boundary.
        let got = first_exchange_text(&[user(&"é".repeat(600))]).expect("a user line exists");
        let body = got.strip_prefix("User: ").unwrap();
        assert_eq!(body.chars().count(), EXCERPT_CAP);
        assert_eq!(body, "é".repeat(EXCERPT_CAP));
    }

    #[test]
    fn blank_user_text_is_not_an_exchange() {
        // A blank row is not a candidate at all — pi locks `foundUser` on a
        // whitespace-only first message and then bails at its own
        // `conversationText.trim()` guard, so the session would never be
        // named; here the first NON-EMPTY user text wins instead.
        assert_eq!(first_exchange_text(&[user(""), assistant("a")]), None);
        assert_eq!(first_exchange_text(&[user("   \n\t ")]), None);
        assert_eq!(
            first_exchange_text(&[user("   "), user("real question")]),
            Some("User: real question".to_string())
        );
    }

    #[test]
    fn no_messages_yield_nothing() {
        assert_eq!(first_exchange_text(&[]), None);
    }

    // ── `title_prompt` (pi's copy, verbatim) ───────────────────────────────

    #[test]
    fn the_prompt_is_pis_copy_with_the_excerpt_between_the_tags() {
        // Pinned as a whole string: the wording is what the model is tuned on
        // (a re-word is a silent quality change no test would otherwise see),
        // and the excerpt sits BETWEEN the tags with no extra blank lines.
        let exchange = "User: q\nAssistant: a";
        assert_eq!(
            title_prompt(exchange),
            [
                "Generate a concise title (3-8 words) for this conversation.",
                "The title should capture what the user is working on.",
                "Return only the title, nothing else.",
                "",
                "<conversation>",
                exchange,
                "</conversation>",
            ]
            .join("\n")
        );
        assert!(title_prompt(exchange)
            .contains(&format!("<conversation>\n{exchange}\n</conversation>")));
    }

    // ── `clean_title` (how the answer is cleaned) ─────────────────────────
    //
    // The cleaner ITSELF (`crate::text::clean_title`) and its `cap_chars` moved
    // to the crate-root leaf module, and their tests moved with them — one
    // owner per rule. What stays here is the session namer's own CAP POLICY:
    // the two tests below assert `TITLE_MAX_CHARS`'s value, which is this
    // module's constant and stays in this module.

    #[test]
    fn a_long_answer_is_capped_at_the_title_max_in_chars() {
        let got = clean_title(&"a".repeat(200), Some(TITLE_MAX_CHARS)).expect("text survives");
        assert_eq!(got.chars().count(), TITLE_MAX_CHARS);
    }

    #[test]
    fn a_multi_byte_title_is_capped_at_chars_not_bytes() {
        // 80 multi-byte chars are >80 BYTES: the cap is 80 CHARS (a byte cap
        // would fit fewer characters, or panic on a byte-slice boundary).
        let got = clean_title(&"é".repeat(200), Some(TITLE_MAX_CHARS)).expect("text survives");
        assert_eq!(got.chars().count(), TITLE_MAX_CHARS);
        assert_eq!(got, "é".repeat(TITLE_MAX_CHARS));
        assert_eq!(
            clean_title(&"é".repeat(80), Some(TITLE_MAX_CHARS))
                .expect("text survives")
                .chars()
                .count(),
            80
        );
    }

    // ── `resolve_naming_reasoning` (decision 3) ────────────────────────────

    #[test]
    fn an_absent_or_blank_level_omits_the_key() {
        // Omitting is the default here: `ModelOptions.reasoning_effort: None`
        // already means "no thinking", so pi's `minimal` default would ADD
        // cost rather than ask for nothing.
        let m = test_model("tama", "m1", &["off", "low", "high", "xhigh"]);
        assert_eq!(resolve_naming_reasoning(&m, None), None);
        assert_eq!(resolve_naming_reasoning(&m, Some("")), None);
        assert_eq!(resolve_naming_reasoning(&m, Some("   ")), None);
    }

    #[test]
    fn an_advertised_level_is_forwarded() {
        let m = test_model("tama", "m1", &["off", "low", "high", "xhigh"]);
        assert_eq!(
            resolve_naming_reasoning(&m, Some("low")).as_deref(),
            Some("low")
        );
    }

    #[test]
    fn the_match_tolerates_case_and_padding_and_keeps_the_models_spelling() {
        let m = test_model("tama", "m1", &["off", "low", "high", "xhigh"]);
        assert_eq!(
            resolve_naming_reasoning(&m, Some(" LOW ")).as_deref(),
            Some("low"),
            "the padding is trimmed and the case folded to find the match"
        );
        // The MODEL's spelling goes on the wire — the provider's vocabulary,
        // not the user's typo-corrected one (`ModelOptions.reasoning_effort`
        // is forwarded verbatim by every adapter).
        let odd = test_model("tama", "m2", &["xHigh"]);
        assert_eq!(
            resolve_naming_reasoning(&odd, Some("  XHIGH ")).as_deref(),
            Some("xHigh")
        );
    }

    #[test]
    fn a_level_the_model_does_not_advertise_is_never_sent_and_is_logged() {
        let m = test_model("tama", "m1", &["off", "low", "high", "xhigh"]);
        assert_eq!(resolve_naming_reasoning(&m, Some("turbo")), None);
        // The exact line (the `{raw:?}` keeps the quotes, so a blank or a
        // near-miss is readable in the log).
        assert_eq!(
            unrecognized_reasoning_log("turbo"),
            r#"session-name: ignoring unrecognized reasoning "turbo""#
        );
    }

    #[test]
    fn an_advertised_off_is_forwarded() {
        // THE DELIBERATE DEVIATION from pi, which excludes `off` from its
        // fixed list because there it is a fourth spelling of "unset". Here
        // the vocabulary is the model's own, and this app's providers
        // advertise `off` / `none` to MEAN "no thinking" — the model says it
        // understands the token, so honour it.
        let m = test_model("tama", "m1", &["off", "low", "high"]);
        assert_eq!(
            resolve_naming_reasoning(&m, Some("off")).as_deref(),
            Some("off")
        );
    }

    #[test]
    fn a_model_that_advertises_no_levels_never_gets_one() {
        // The `remembered_thinking_level` rule, NOT `supports_thinking_level`'s
        // soft-pass: an unverifiable level is never sent.
        let m = test_model("tama", "m1", &[]);
        for raw in ["low", "high", "off", "turbo"] {
            assert_eq!(resolve_naming_reasoning(&m, Some(raw)), None, "{raw:?}");
        }
    }

    // ── `resolve_naming_model` (the override's resolution order) ───────────

    #[test]
    fn the_exact_composed_key_resolves() {
        let c = catalog_of(vec![
            test_model("tama", "m1", &[]),
            test_model("other", "m2", &[]),
        ]);
        assert_eq!(
            resolve_naming_model(&c, "tama/m1")
                .as_ref()
                .map(key_of)
                .as_deref(),
            Some("tama/m1")
        );
    }

    #[test]
    fn a_differently_cased_key_still_resolves() {
        // `resolve_composed_model` matches with `==` and would MISS this
        // silently — a hand-edited setting's casing is not the provider's.
        let c = catalog_of(vec![test_model("tama", "m1", &[])]);
        assert_eq!(
            resolve_naming_model(&c, "TAMA/m1")
                .as_ref()
                .map(key_of)
                .as_deref(),
            Some("tama/m1")
        );
        assert_eq!(
            resolve_naming_model(&c, "tama/M1")
                .as_ref()
                .map(key_of)
                .as_deref(),
            Some("tama/m1")
        );
    }

    #[test]
    fn a_padded_key_resolves() {
        let c = catalog_of(vec![test_model("tama", "m1", &[])]);
        assert_eq!(
            resolve_naming_model(&c, " tama/m1 ")
                .as_ref()
                .map(key_of)
                .as_deref(),
            Some("tama/m1")
        );
    }

    #[test]
    fn a_thinking_suffix_on_a_composed_key_is_stripped() {
        // `"provider/id:<level>"` is the form the model picker writes.
        let c = catalog_of(vec![test_model("tama", "m1", &["low", "xhigh"])]);
        assert_eq!(
            resolve_naming_model(&c, "tama/m1:xhigh")
                .as_ref()
                .map(key_of)
                .as_deref(),
            Some("tama/m1")
        );
    }

    #[test]
    fn a_bare_id_with_a_suffix_still_resolves() {
        // The suffix strip must NOT require a `/`: `ModelRef::parse` returns
        // `None` for a key without one, so pre-stripping with it would lose
        // every bare-id override that carries a level.
        let c = catalog_of(vec![test_model("tama", "m1", &["high"])]);
        assert_eq!(
            resolve_naming_model(&c, "m1:high")
                .as_ref()
                .map(key_of)
                .as_deref(),
            Some("tama/m1")
        );
    }

    #[test]
    fn a_unique_bare_id_resolves() {
        let c = catalog_of(vec![
            test_model("tama", "m1", &[]),
            test_model("other", "m2", &[]),
        ]);
        assert_eq!(
            resolve_naming_model(&c, "m1")
                .as_ref()
                .map(key_of)
                .as_deref(),
            Some("tama/m1")
        );
    }

    #[test]
    fn an_ambiguous_bare_id_resolves_to_nothing() {
        // A bare id must be UNIQUE across providers: guessing one of two is
        // how a naming request ends up on the wrong provider.
        let c = catalog_of(vec![
            test_model("tama", "m1", &[]),
            test_model("other", "m1", &[]),
        ]);
        assert_eq!(resolve_naming_model(&c, "m1"), None);
        // …while the composed key disambiguates the same two models.
        assert_eq!(
            resolve_naming_model(&c, "other/m1")
                .as_ref()
                .map(key_of)
                .as_deref(),
            Some("other/m1")
        );
    }

    #[test]
    fn an_unknown_key_resolves_to_nothing() {
        let c = catalog_of(vec![test_model("tama", "m1", &[])]);
        assert_eq!(resolve_naming_model(&c, "tama/nope"), None);
        assert_eq!(resolve_naming_model(&c, "nope"), None);
    }

    #[test]
    fn a_blank_key_resolves_to_nothing() {
        // pi's `resolveModel` trims and rejects blank BEFORE matching, so a
        // `sessionNamingModel: "   "` falls back to the session's own model
        // instead of matching whatever the catalog's first entry is.
        let c = catalog_of(vec![test_model("tama", "m1", &[])]);
        assert_eq!(resolve_naming_model(&c, ""), None);
        assert_eq!(resolve_naming_model(&c, "   "), None);
        assert_eq!(resolve_naming_model(&c, "\t\n"), None);
    }

    #[test]
    fn a_key_that_is_only_a_suffix_resolves_to_nothing() {
        // The stripped form is EMPTY, and pi's `if (prefix)` guard is what
        // keeps `":high"` from matching the whole catalog on an empty string.
        let c = catalog_of(vec![test_model("tama", "m1", &[])]);
        assert_eq!(resolve_naming_model(&c, ":high"), None);
    }

    #[test]
    fn a_model_id_containing_a_colon_matches_before_any_stripping() {
        // A model id may itself contain `:` (a gateway's namespaced form), so
        // rung 1 sees the WHOLE key first: stripping the "level" off
        // `tama/ns:v4:fast` would look for a model that is not in the catalog.
        let c = catalog_of(vec![test_model("tama", "ns:v4:fast", &[])]);
        assert_eq!(
            resolve_naming_model(&c, "tama/ns:v4:fast")
                .as_ref()
                .map(key_of)
                .as_deref(),
            Some("tama/ns:v4:fast")
        );
        // And with a real level appended, the strip recovers the same model.
        assert_eq!(
            resolve_naming_model(&c, "tama/ns:v4:fast:xhigh")
                .as_ref()
                .map(key_of)
                .as_deref(),
            Some("tama/ns:v4:fast")
        );
    }

    // ── The naming pass (Task 4: the `agent_end` hook) ─────────────────────
    //
    // The tests drive the ROUTER's `agent_end` arm (`route_event`), not
    // `maybe_name_session` directly — the hook and the guards are the
    // feature. No `Arc<SessionManager>` is involved: `maybe_name_session`
    // takes `&self` and the spawned task owns every input it needs.
    //
    // The awaits are the provider's `Notify`, never a sleep. On a
    // current-thread runtime a task woken by `notify_waiters()` is polled
    // only AFTER the naming task returns `Pending` or COMPLETES, and every
    // await the naming task takes after `complete()` is immediately-ready
    // (an uncontended `tokio` mutex, an in-memory stream) — so the notify
    // also means that request's DB write / emit / bookkeeping have already
    // happened. The negative assertions are the mirror image: a freshly
    // spawned task does not run AT ALL until the test yields, so
    // `drain_tasks()` is what makes "no provider call" mean something.

    /// What the scripted provider does with one request.
    #[derive(Clone)]
    enum Script {
        /// Replay these events, then end the stream.
        Events(Vec<ProviderEvent>),
        /// Never answer (`complete()` itself pends — the `loop.rs`
        /// `ScriptedProvider`'s `None` script precedent): the request stays
        /// IN FLIGHT, which is what the `in_flight` guard test needs.
        Pending,
        /// `complete()` itself returns `Err` — the request never became a
        /// stream at all. Distinct from `error()`, whose failure arrives
        /// INSIDE an already-open stream; the two end at different
        /// diagnostics of the naming pass.
        Refused(String),
    }

    impl Script {
        /// A stream that answers with `text` and stops cleanly.
        fn answering(text: &str) -> Self {
            Script::Events(vec![
                ProviderEvent::TextDelta(text.to_string()),
                ProviderEvent::Done(FinishReason::Stop),
            ])
        }

        /// A stream that reports a mid-stream error (the request failure
        /// the budget counts).
        fn error(msg: &str) -> Self {
            Script::Events(vec![ProviderEvent::Error(ProviderError::Fatal(
                msg.to_string(),
            ))])
        }
    }

    /// The provider-side state, SHARED by every provider the factory builds
    /// (the factory runs per request, so the script queue and the recorded
    /// requests live behind `Arc`s).
    struct ProviderState {
        /// Every request the naming task sent, in order.
        requests: Mutex<Vec<ModelRequest>>,
        /// The scripted answers, consumed one per call; the LAST repeats
        /// (the `loop.rs` `ScriptedProvider`'s semantics).
        scripts: StdMutex<VecDeque<Script>>,
        /// Fired on EVERY `complete()` call.
        started: Notify,
        /// Run at the top of every `complete()` (the row-deleted-mid-flight
        /// test deletes the session row from here).
        on_call: StdMutex<Option<Box<dyn Fn() + Send + Sync>>>,
    }

    impl ProviderState {
        fn new(scripts: Vec<Script>) -> Self {
            Self {
                requests: Mutex::new(Vec::new()),
                scripts: StdMutex::new(scripts.into()),
                started: Notify::new(),
                on_call: StdMutex::new(None),
            }
        }

        /// The next script (the last entry repeats once the queue is down
        /// to one, so a three-failure test needs only one entry).
        fn next_script(&self) -> Script {
            let mut queue = self.scripts.lock().unwrap_or_else(|p| p.into_inner());
            if queue.len() > 1 {
                queue.pop_front().expect("len > 1")
            } else {
                queue
                    .front()
                    .cloned()
                    .unwrap_or_else(|| Script::Events(Vec::new()))
            }
        }
    }

    /// The title-request `Provider` double. The crate has NO shared mock
    /// that records the request (`ScriptedProvider` / `FailingProvider` /
    /// `CannedProvider` are private to their own test modules and none
    /// keeps the `ModelRequest`), and the request's shape is half of what
    /// this task must pin.
    struct RecordingProvider {
        state: Arc<ProviderState>,
    }

    #[async_trait::async_trait]
    impl Provider for RecordingProvider {
        async fn complete(
            &self,
            req: &ModelRequest,
        ) -> Result<BoxStream<'static, ProviderEvent>, ProviderError> {
            if let Some(on_call) = self
                .state
                .on_call
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .as_ref()
            {
                on_call();
            }
            self.state.requests.lock().await.push(req.clone());
            self.state.started.notify_waiters();
            match self.state.next_script() {
                Script::Events(events) => Ok(stream::iter(events).boxed()),
                Script::Pending => futures_util::future::pending().await,
                Script::Refused(msg) => Err(ProviderError::Fatal(msg)),
            }
        }
    }

    /// The naming-pass harness: a `SessionManager` wired EXACTLY as the
    /// production seam is (`attach_db` / `set_catalog` / `set_sink` /
    /// `set_provider_factory` are all `&mut self`, so they run before any
    /// `Arc` — and no `Arc` is needed at all).
    struct Harness {
        manager: SessionManager,
        db: Arc<Db>,
        /// The config dir (the `settings.json` home) and the session `cwd`.
        /// A `ScratchDir` (#96 task 04): the dir — and the SQLite file inside
        /// it — is removed when the harness drops.
        ///
        /// FIELD POSITION IS LOAD-BEARING. Struct fields drop in DECLARATION
        /// order, so `dir` must stay AFTER `manager` and `db`: `db` is an open
        /// SQLite connection whose FILE LIVES INSIDE `dir`. Unix tolerates
        /// unlinking a directory entry out from under an open file, so a wrong
        /// order would keep the suite green HERE — but Windows does not allow
        /// removing a directory containing an open file, `Drop` swallows the
        /// failure (`let _ = …`), and the dir leaks. Do not reorder these
        /// fields.
        dir: ScratchDir,
        /// The sink's receiver — `None` when `set_sink` was never called
        /// (the "a title is still persisted with nobody listening" case).
        rx: Option<mpsc::UnboundedReceiver<Value>>,
        provider: Arc<ProviderState>,
        /// The session's own model (the catalog's `tama/m1`).
        model: Model,
    }

    /// Build the harness, optionally WITHOUT a sink. The catalog carries a
    /// second model (`tama/m2`) so the `sessionNamingModel` override has
    /// something to resolve to that is NOT the session's own model; the
    /// settings configure no providers, so `EffectiveCatalog::resolve`
    /// merges the base alone — no discovery, no network.
    fn harness_with_sink(scripts: Vec<Script>, with_sink: bool) -> Harness {
        let dir = temp_config_dir();
        let db = open_db(&dir);
        let model = level_test_model("tama", "m1", &["off", "low", "high", "xhigh"]);
        let mut manager = SessionManager::new(dir.to_path_buf());
        manager.attach_db(db.clone());
        manager.set_catalog(ModelCatalog {
            models: vec![
                model.clone(),
                level_test_model("tama", "m2", &["off", "low", "high", "xhigh"]),
            ],
            ..ModelCatalog::default()
        });
        let rx = with_sink.then(|| {
            let (tx, rx) = mpsc::unbounded_channel();
            manager.set_sink(Arc::new(TestSink { tx }));
            rx
        });
        let provider = Arc::new(ProviderState::new(scripts));
        let shared = provider.clone();
        // The closure goes in DIRECTLY (`set_provider_factory` takes
        // `impl Fn(…)`, not a `ProviderFactory`).
        manager.set_provider_factory(move |_model: &Model| {
            Box::new(RecordingProvider {
                state: shared.clone(),
            }) as Box<dyn Provider>
        });
        Harness {
            manager,
            db,
            dir,
            rx,
            provider,
            model,
        }
    }

    fn harness(scripts: Vec<Script>) -> Harness {
        harness_with_sink(scripts, true)
    }

    impl Harness {
        fn model(&self) -> Model {
            self.model.clone()
        }

        /// Record the `sessions` row — guard 3 reads it, and its two
        /// columns ARE two guards (`title_stage`, `is_subagent`). The row is born
        /// with stage 0 and no title (`record_session` never writes one), so an
        /// existing title is written through the feature's own writer.
        fn record_row(&self, id: &str, title: Option<&str>, is_subagent: bool) {
            self.db
                .record_session(&SessionInfo {
                    session_id: id.to_string(),
                    cwd: self.dir.to_path_buf(),
                    capabilities: json!({}),
                    config_options: None,
                    archived: false,
                    title: None,
                    context_usage: None,
                    cost_usd: None,
                    is_subagent,
                })
                .expect("the row records");
            if let Some(title) = title {
                self.db
                    .set_session_title(id, title)
                    .expect("the title writes");
            }
        }

        /// Seed the live config mirror (the row's `config_state` slice) —
        /// guard 5's model source. A child module sees the parent's privates, so
        /// the test seeds the slice directly instead of spawning a Worker.
        fn seed_config(&self, id: &str, model: &Model) {
            self.manager.with_session_entry(id, |row| {
                row.config_state = Some(NativeConfigState {
                    model: model.clone(),
                    thinking_level: None,
                });
            });
        }

        /// Write the first exchange into `native_messages` — guard 6's
        /// excerpt source (the SAME table the loop persists to).
        fn seed_transcript(&self, id: &str) {
            let store = SessionStore::new(self.db.clone());
            store
                .insert_message(
                    id,
                    0,
                    "user",
                    &serde_json::to_string(&user("Port the session namer")).unwrap(),
                )
                .expect("the user row writes");
            store
                .insert_message(
                    id,
                    1,
                    "assistant",
                    &serde_json::to_string(&assistant("Here is how.")).unwrap(),
                )
                .expect("the assistant row writes");
        }

        /// The fully-seeded main session: row + config mirror + transcript.
        /// Without all three the guards early-return and every "the
        /// provider was called" assertion would fail for the wrong reason.
        fn seed_session(&self, id: &str) {
            self.record_row(id, None, false);
            self.seed_config(id, &self.model());
            self.seed_transcript(id);
        }

        /// Drive the router's hook (the real one, `is_subagent` included).
        fn agent_end(&self, id: &str, is_subagent: bool) {
            self.manager.route_event(
                id,
                is_subagent,
                WorkerInboundEvent::Event(RpcEvent::agent_end {
                    messages: vec![],
                    will_retry: false,
                }),
            );
        }

        /// Install a hook run at the top of every `complete()`.
        fn set_on_call<F>(&mut self, f: F)
        where
            F: Fn() + Send + Sync + 'static,
        {
            *self
                .provider
                .on_call
                .lock()
                .unwrap_or_else(|p| p.into_inner()) = Some(Box::new(f));
        }

        /// The session's naming bookkeeping (`None` = no entry ever made, or the
        /// row's `naming` slice was cleared by a teardown).
        fn state_of(&self, id: &str) -> Option<NamingState> {
            self.manager
                .with_session(id, |row| row.naming.clone())
                .flatten()
        }

        fn has_naming_entry(&self, id: &str) -> bool {
            self.manager
                .with_session(id, |row| row.naming.is_some())
                .unwrap_or(false)
        }

        /// Await the provider's "a request arrived" notify.
        async fn await_request(&self) {
            self.provider.started.notified().await;
        }

        async fn request_count(&self) -> usize {
            self.provider.requests.lock().await.len()
        }

        /// The exactly-one request the naming task sent.
        async fn one_request(&self) -> ModelRequest {
            let requests = self.provider.requests.lock().await;
            assert_eq!(requests.len(), 1, "exactly one title request");
            requests[0].clone()
        }

        /// Every frame the sink recorded (`TestSink` records EVERY emit as
        /// `{ "event", "payload" }`). Drains the receiver, so a test calls
        /// this or `titled`, not both.
        fn emitted(&mut self) -> Vec<Value> {
            let Some(rx) = self.rx.as_mut() else {
                return Vec::new();
            };
            let mut out = Vec::new();
            while let Ok(frame) = rx.try_recv() {
                out.push(frame);
            }
            out
        }

        /// The `session-titled` payloads, in order.
        fn titled(&mut self) -> Vec<Value> {
            self.emitted()
                .iter()
                .filter(|frame| frame["event"] == json!("session-titled"))
                .map(|frame| frame["payload"].clone())
                .collect()
        }

        fn stored_title(&self, id: &str) -> Option<String> {
            self.db
                .session(id)
                .expect("the row reads")
                .expect("the row exists")
                .title
        }

        fn stored_stage(&self, id: &str) -> i64 {
            self.db
                .session(id)
                .expect("the row reads")
                .expect("the row exists")
                .title_stage
        }

        fn seed_multi_interaction_transcript(&self, id: &str, interaction_count: usize) {
            let store = SessionStore::new(self.db.clone());
            let start_seq = store.load_messages(id).map(|m| m.len()).unwrap_or(0);
            for i in 0..interaction_count {
                store
                    .insert_message(
                        id,
                        (start_seq + i * 2) as u64,
                        "user",
                        &serde_json::to_string(&user(&format!("User message {}", i + 1))).unwrap(),
                    )
                    .expect("the user row writes");
                store
                    .insert_message(
                        id,
                        (start_seq + i * 2 + 1) as u64,
                        "assistant",
                        &serde_json::to_string(&assistant(&format!("Assistant message {}", i + 1)))
                            .unwrap(),
                    )
                    .expect("the assistant row writes");
            }
        }

        fn set_stage(&self, id: &str, stage: i64) {
            let row = self
                .db
                .session(id)
                .expect("the row reads")
                .expect("the row exists");
            let title = row.title.as_deref().unwrap_or("Test Title");
            self.db
                .set_session_title_stage(id, title, row.title_stage, stage)
                .expect("the stage writes");
        }
    }

    /// Let every task the router spawned run to its next await point — the
    /// NEGATIVE assertions need it (without a yield, "the provider was never
    /// called" would pass vacuously on a current-thread runtime).
    async fn drain_tasks() {
        for _ in 0..3 {
            tokio::task::yield_now().await;
        }
    }
    // ── The PROMPT-TIME trigger (title the FIRST message) ──────────────────
    //
    // The user's first message is the moment they decide what a session is
    // about, and it is the one text they typed themselves. Waiting for the
    // turn to CLOSE before naming it is wrong on the sessions that matter
    // most: an implement-mode turn runs subagents for an hour, so the first
    // `agent_end` — and with it the only stage-1 trigger — never arrives
    // while the user is looking at an untitled row. Measured live: a 74-minute
    // first turn, `title_stage = 0`, `agent_end` never fired.
    //
    // The excerpt source is the problem this trigger solves. Guard 6 reads
    // `native_messages`, which the WORKER writes asynchronously via store
    // frames, so at send time the message just typed is NOT there yet — the
    // existing `send_prompt` nudge is documented as a no-op on the first
    // prompt for exactly this reason ("this prompt's own user row is invisible
    // to the nudge"). The prompt-time pass therefore takes the excerpt from
    // the `text` argument the caller already holds.

    /// Seed the row + `config_state` but NO transcript rows — the state a
    /// brand-new session is in when its very first prompt is sent.
    impl Harness {
        fn seed_fresh_session(&self, id: &str) {
            self.record_row(id, None, false);
            self.seed_config(id, &self.model());
        }

        /// Drive the prompt-time hook (the real one).
        fn prompt(&self, id: &str, text: &str) {
            self.manager.maybe_name_session_from_prompt(id, text);
        }

        /// Wait for the title request BOUNDED. The shared `await_request`
        /// waits on a `Notify` forever, so against an unimplemented trigger it
        /// HANGS the suite — and a hang is not a red. 5 s is far outside the
        /// in-memory scripted provider's cost, so it can only trip on absence.
        async fn await_prompt_request(&self) {
            let wait = tokio::time::timeout(
                std::time::Duration::from_secs(5),
                self.provider.started.notified(),
            );
            assert!(
                wait.await.is_ok(),
                "no title request was sent within 5 s — the prompt-time trigger                  never fired (not slow: the scripted provider answers in-memory)"
            );
        }
    }

    #[tokio::test]
    async fn the_very_first_prompt_titles_the_session_from_its_own_text() {
        // The user's words, verbatim: a new session, one message, no reply
        // yet, and the title must already be on its way.
        let h = harness(vec![Script::answering("Affection For Scat")]);
        let id = "s_prompt_first";
        h.seed_fresh_session(id);

        h.prompt(id, "I like poop");
        h.await_prompt_request().await;

        let req = h.one_request().await;
        assert_eq!(
            req.session_id.as_deref(),
            Some(format!("{id}-title").as_str()),
            "the title request rides ADR 0086's isolated pseudo-session"
        );
        let prompt_text = match &req.messages[0].content {
            MessageContent::Text(t) => t,
            _ => panic!("expected a text prompt"),
        };
        assert!(
            prompt_text.contains("User: I like poop"),
            "the excerpt is the user's OWN message verbatim — there is no \
             assistant row to pair it with yet; got {prompt_text:?}"
        );
        assert_eq!(h.stored_title(id).as_deref(), Some("Affection For Scat"));
        assert_eq!(h.stored_stage(id), 1, "stage 1, from the first prompt");
    }

    #[tokio::test]
    async fn a_blank_first_prompt_titles_nothing() {
        // The counterpart, so the test above is not just "any text works".
        // An empty message has nothing to name, and spending a request (and a
        // slot of the 3-failure budget) on it would be worse than no title.
        let h = harness(vec![Script::answering("Should Never Be Asked")]);
        let id = "s_prompt_blank";
        h.seed_fresh_session(id);

        h.prompt(id, "   \n  ");
        drain_tasks().await;

        assert_eq!(
            h.request_count().await,
            0,
            "a blank message is not an excerpt"
        );
        assert_eq!(h.stored_title(id), None, "and nothing is written");
    }

    #[tokio::test]
    async fn a_session_that_already_has_a_title_is_not_retitled_by_a_prompt() {
        // The prompt-time trigger must not churn titles on every message.
        // Stage 1 is the guard that does this work; the same pass fired from
        // the SECOND prompt of an already-titled session must be a no-op.
        let h = harness(vec![Script::answering("Only Once")]);
        let id = "s_prompt_once";
        h.seed_fresh_session(id);

        h.prompt(id, "first message");
        h.await_prompt_request().await;
        assert_eq!(h.stored_stage(id), 1);

        h.prompt(id, "second message");
        drain_tasks().await;

        assert_eq!(
            h.request_count().await,
            1,
            "the second prompt asks again, NOT"
        );
        assert_eq!(h.stored_title(id).as_deref(), Some("Only Once"));
    }

    #[tokio::test]
    async fn the_prompt_trigger_fires_on_a_transcript_seeded_session_too() {
        // THE non-vacuity pin for the test above. That one runs on an empty
        // transcript, where the inherited guard ladder declines for the
        // `interactions == 0` reason — so it would pass identically against a
        // trigger that does nothing at all. Here the transcript DOES carry a
        // user row and the stage is still 0, so the ladder reaches guard 6 and
        // the ONLY thing between "titled" and "not titled" is the trigger.
        let h = harness(vec![Script::answering("From A Seeded Row")]);
        let id = "s_prompt_seeded";
        h.seed_session(id); // row + config_state + a user/assistant exchange

        h.prompt(id, "carry on with the port");
        h.await_prompt_request().await;

        assert_eq!(h.stored_stage(id), 1);
        assert_eq!(h.stored_title(id).as_deref(), Some("From A Seeded Row"));

        // AND the excerpt is the REAL exchange, not the prompt. This is the
        // pin for "the seed substitutes, it never overrides": the seeded
        // transcript carries a user line and an assistant reply, and those are
        // better evidence than the one message being sent. Reordering the arms
        // in `stage_and_excerpt` so the seed wins reddens this and nothing else.
        let req = h.one_request().await;
        let prompt_text = match &req.messages[0].content {
            MessageContent::Text(t) => t,
            _ => panic!("expected a text prompt"),
        };
        assert!(
            prompt_text.contains("User: Port the session namer")
                && prompt_text.contains("Assistant: Here is how."),
            "a landed transcript wins over the prompt; got {prompt_text:?}"
        );
        assert!(
            !prompt_text.contains("carry on with the port"),
            "the prompt text must NOT displace the real exchange; got {prompt_text:?}"
        );
    }

    #[tokio::test]
    async fn the_first_agent_end_titles_the_session_once() {
        let mut h = harness(vec![Script::Events(vec![
            // The answer arrives in two deltas AND wrapped in quotes: the
            // stored title is the joined, cleaned one.
            ProviderEvent::TextDelta("\"Porting".to_string()),
            ProviderEvent::TextDelta(" the session namer\"".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ])]);
        let id = "arch_first";
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;

        // One request, in the shape the harness uses elsewhere: the BARE
        // model id (NOT the composed key — `compact.rs::summarize`), the
        // wire-isolated `{id}-title` pseudo-session id (ADR 0086, unlike pi's
        // fresh `randomUUID`), no tools, temperature 0, and pi's prompt
        // wrapping the first exchange.
        let requests = h.provider.requests.lock().await;
        assert_eq!(requests.len(), 1);
        let req = &requests[0];
        assert_eq!(req.model, "m1");
        assert_eq!(
            req.session_id.as_deref(),
            Some(format!("{id}-title").as_str())
        );
        assert!(req.tools.is_empty());
        assert_eq!(req.options.temperature, Some(0.0));
        // NO cap: a bounded `max_tokens` starves a reasoning route (ADR 0109).
        assert_eq!(req.options.max_tokens, None);
        assert!(req.options.stream);
        assert_eq!(
            req.messages,
            vec![msg(
                ChatRole::User,
                MessageContent::Text(title_prompt(
                    "User: Port the session namer\nAssistant: Here is how."
                )),
            )]
        );
        drop(requests);

        assert_eq!(
            h.stored_title(id).as_deref(),
            Some("Porting the session namer"),
            "one quote layer stripped, the deltas joined verbatim"
        );
        assert_eq!(
            h.titled(),
            vec![json!({ "sessionId": id, "title": "Porting the session namer" })],
            "exactly one `session-titled`, and nothing else emitted"
        );

        // A second `agent_end` in the same session asks again? No — the row
        // carries a title now (guard 3), so the provider is never reached.
        h.agent_end(id, false);
        drain_tasks().await;
        assert_eq!(h.request_count().await, 1);
    }

    #[tokio::test]
    async fn a_row_that_already_carries_a_title_never_calls_the_provider() {
        let mut h = harness(vec![Script::answering("never")]);
        let id = "arch_titled";
        h.record_row(id, Some("Chosen by the user"), false);
        h.seed_config(id, &h.model());
        h.seed_transcript(id);

        h.agent_end(id, false);
        drain_tasks().await;

        assert_eq!(h.request_count().await, 0);
        assert_eq!(
            h.stored_title(id).as_deref(),
            Some("Chosen by the user"),
            "the existing title is untouched"
        );
        assert!(h.titled().is_empty());
    }

    #[tokio::test]
    async fn a_subagent_frame_never_calls_the_provider() {
        // The ROUTER-level guard: the frame says `is_subagent`, so naming is
        // not even asked (the hook is `!is_subagent && agent_end`).
        let mut h = harness(vec![Script::answering("never")]);
        let id = "arch_child_frame";
        h.seed_session(id);

        h.agent_end(id, true);
        drain_tasks().await;

        assert_eq!(h.request_count().await, 0);
        assert_eq!(h.stored_title(id), None);
        assert!(h.titled().is_empty());
    }

    #[tokio::test]
    async fn a_subagent_row_never_calls_the_provider() {
        // The ROW-level guard (pi skips ephemeral sessions; a subagent's
        // transcript is hidden from `list_sessions`, so naming it is
        // meaningless) — and it holds even when the frame does not say so.
        let h = harness(vec![Script::answering("never")]);
        let id = "arch_child_row";
        h.record_row(id, None, true);
        h.seed_config(id, &h.model());
        h.seed_transcript(id);

        h.agent_end(id, false);
        drain_tasks().await;

        assert_eq!(h.request_count().await, 0);
        assert_eq!(h.stored_title(id), None);
    }

    #[tokio::test]
    async fn naming_disabled_in_settings_never_calls_the_provider() {
        let h = harness(vec![Script::answering("never")]);
        let id = "arch_disabled";
        // The camelCase wire shape (`Settings` is `rename_all = "camelCase"`).
        write_settings_json(&h.dir, json!({ "sessionNamingEnabled": false }));
        h.seed_session(id);

        h.agent_end(id, false);
        drain_tasks().await;

        assert_eq!(h.request_count().await, 0);
        assert_eq!(h.stored_title(id), None);
    }

    #[tokio::test]
    async fn a_model_without_an_api_key_calls_nothing_and_counts_no_failure() {
        let mut h = harness(vec![Script::answering("never")]);
        let id = "arch_unconfigured";
        h.record_row(id, None, false);
        let mut unconfigured = h.model();
        unconfigured.api_key = String::new();
        h.seed_config(id, &unconfigured);
        h.seed_transcript(id);

        h.agent_end(id, false);
        drain_tasks().await;

        // pi's `hasConfiguredAuth` guard: a silent skip, never a failure and
        // never a UI notification.
        assert_eq!(h.request_count().await, 0);
        let state = h.state_of(id).expect("the pass ran");
        assert_eq!(state.fails, 0, "an unconfigured model is NOT a failure");
        assert!(!state.in_flight, "the early exit still cleared the flag");
        assert_eq!(h.stored_title(id), None);
        assert!(h.emitted().is_empty());
    }

    #[tokio::test]
    async fn three_request_failures_stop_naming_for_the_session() {
        let mut h = harness(vec![Script::error("the endpoint is down")]);
        let id = "arch_failing";
        h.seed_session(id);

        for expected in 1..=MAX_FAILURES {
            h.agent_end(id, false);
            h.await_request().await;
            let state = h.state_of(id).expect("the pass ran");
            assert_eq!(state.fails, expected, "one failure per failed request");
            assert!(
                !state.in_flight,
                "the failure path still clears `in_flight`"
            );
        }

        // The budget is spent: the next `agent_end` spawns nothing at all.
        h.agent_end(id, false);
        drain_tasks().await;
        assert_eq!(h.request_count().await, MAX_FAILURES as usize);
        // And a request failure is INVISIBLE: nothing written, nothing
        // emitted (the stderr log line is the only trace).
        assert_eq!(h.stored_title(id), None);
        assert!(
            h.emitted().is_empty(),
            "a failing provider emits NOTHING — no UI error"
        );
    }

    // ── The naming pass's diagnostics reach the ALWAYS-ON log (issue #143) ───
    //
    // A declined title is invisible in a shipped build: there is no terminal,
    // and a Worker-stderr route does not exist for a pass that runs in the
    // SUPERVERVISOR (ADR 0037). These tests are the proof that the lines land in
    // `diagnostics.log` — the file a supporter can read WITHOUT the user having
    // set `ARCHIMEDES_DEBUG` (ADR 0110); `FULCRUM_DEBUG` is GONE. They asserted
    // `supervisor.log` before, and that was true only of a build the user opted
    // into; in the build a user actually runs, the pass was silent.
    //
    // Both tests own TWO scratch dirs: the harness's (the private `config_dir`
    // + SQLite) and the LOG dir. They must stay separate: `diagnostics::init`
    // points the process-global target at whatever it is handed, and the
    // harness's dir is a config dir full of a live SQLite file, not a log
    // target.

    /// Restores the global diagnostics target to UNARMED on scope exit —
    /// INCLUDING on a panicking assertion, which the plain "call `init(None)`
    /// last" shape does not (the `commands/sessions.rs` / `tests` guard, the
    /// same reason the engine's own diagnostics tests keep the teardown).
    ///
    /// UNARMED, not merely redirected: the channel writes nowhere until a host
    /// arms it, so leaving it aimed at a scratch dir that is about to be removed
    /// would hand the next test an unwritable target.
    struct DisableDiagnosticsOnExit;
    impl Drop for DisableDiagnosticsOnExit {
        fn drop(&mut self) {
            crate::agent::diagnostics::init(None);
        }
    }

    /// The `#[allow(clippy::await_holding_lock)]` is INTENTIONAL (the
    /// `tests` / `commands/sessions.rs` precedent): the guard holds the
    /// process-global diagnostics target for the whole test, so a sibling's
    /// `diagnostics::init` cannot repoint it between the spawn and the read.
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn a_title_request_failure_is_written_to_the_always_on_log() {
        // The order is the `commands/sessions.rs` one and it is load-bearing:
        // the lock is declared FIRST so it outlives both, and `_disable`
        // BEFORE the dir so it drops AFTER it (locals drop in reverse) — the
        // global `DIR` is cleared before the dir it names is removed.
        let _lock = crate::test_support::env_lock();
        let log_dir = ScratchDir::in_env_temp("naming-log-", "log");
        let _disable = DisableDiagnosticsOnExit;
        crate::agent::diagnostics::init(Some(log_dir.to_path_buf()));

        // `Script::Refused` is the arm where `complete()` itself returns `Err`
        // — the "the title request failed" diagnostic (a stream that errors
        // MID-flight reports through the drain instead, with its own line).
        let h = harness(vec![Script::Refused("the endpoint is down".to_string())]);
        let id = "arch_logged_failure";
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;

        let content = std::fs::read_to_string(log_dir.join("diagnostics.log"))
            .expect("a failed title request writes to the always-on log with NO env var set");
        // The FULL line, not a substring of the session id: the text is the
        // durable handle a supporter greps for (several of these sentences are
        // quoted in the docs), and the error's `Display` is what names the
        // cause — the one fact #143's reporter was missing.
        assert!(
            content.contains(
                "session-name: the title request failed for arch_logged_failure: \
                 fatal: the endpoint is down"
            ),
            "the failure line is in diagnostics.log:\n{content}"
        );
    }

    /// Same lock-across-await rationale as the test above (and the same
    /// `#[allow]`).
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn an_unconfigured_model_logs_the_skip_and_counts_no_failure() {
        let _lock = crate::test_support::env_lock();
        let log_dir = ScratchDir::in_env_temp("naming-log-", "log");
        let _disable = DisableDiagnosticsOnExit;
        crate::agent::diagnostics::init(Some(log_dir.to_path_buf()));

        let h = harness(vec![Script::answering("never")]);
        let id = "arch_logged_skip";
        h.record_row(id, None, false);
        let mut unconfigured = h.model();
        unconfigured.api_key = String::new();
        h.seed_config(id, &unconfigured);
        h.seed_transcript(id);

        h.agent_end(id, false);
        drain_tasks().await;

        let content = std::fs::read_to_string(log_dir.join("diagnostics.log"))
            .expect("the skip is logged too — a silent decline is the bug");
        assert!(
            content.contains(
                "session-name: no configured auth for model m1; skipping the title \
                 request for arch_logged_skip"
            ),
            "the skip line is in diagnostics.log:\n{content}"
        );
        // And it is still a SKIP, not a failure: the guard's consumption rule
        // is unchanged (`a_model_without_an_api_key_calls_nothing_and_counts_no_failure`
        // pins the same property without the log).
        let state = h.state_of(id).expect("the pass ran");
        assert_eq!(state.fails, 0, "an unconfigured model is NOT a failure");
        assert!(!state.in_flight, "the early exit still cleared the flag");
    }

    /// The migration MOVED these lines; it did not duplicate them.
    ///
    /// The separation is the whole reason the engine grew a second channel
    /// (fulcrum ADR / ADR 0110): `supervisor.log` is the `ARCHIMEDES_DEBUG`
    /// protocol transcript — every `→`/`←` frame, prompts included — and it
    /// stays opt-in. A naming line written to BOTH would mean a user who
    /// opted into the transcript is the only one whose refusals are recorded
    /// twice, and a user who did not would still get nothing from the file
    /// that matters. So: the line is in `diagnostics.log`, and the transcript
    /// file is NOT CREATED at all by a naming pass that never opted in.
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn a_naming_failure_writes_the_transcript_no_line_and_no_file() {
        let _lock = crate::test_support::env_lock();
        let log_dir = ScratchDir::in_env_temp("naming-log-", "log");
        let _disable = DisableDiagnosticsOnExit;
        crate::agent::diagnostics::init(Some(log_dir.to_path_buf()));

        let h = harness(vec![Script::Refused("the endpoint is down".to_string())]);
        let id = "arch_not_transcribed";
        h.seed_session(id);
        h.agent_end(id, false);
        h.await_request().await;

        assert!(
            std::fs::read_to_string(log_dir.join("diagnostics.log"))
                .expect("the always-on line lands")
                .contains("the title request failed for arch_not_transcribed"),
            "the always-on half of the assertion"
        );
        assert!(
            !log_dir.join("supervisor.log").exists(),
            "a naming failure creates NO protocol-log file: the transcript stays \
             opt-in, and a refusal that appears in both channels means the \
             separation was implemented by duplication"
        );
    }

    #[tokio::test]
    async fn a_truncated_answer_is_a_failure_and_writes_nothing() {
        let mut h = harness(vec![Script::Events(vec![
            ProviderEvent::TextDelta("   ".to_string()),
            ProviderEvent::Done(FinishReason::Length),
        ])]);
        let id = "arch_truncated";
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;

        // A cut-off answer with no usable title parsed before truncation is an error.
        assert_eq!(h.state_of(id).expect("the pass ran").fails, 1);
        assert_eq!(h.stored_title(id), None);
        assert!(h.emitted().is_empty());
    }

    #[tokio::test]
    async fn a_truncated_answer_with_trailing_newline_is_accepted() {
        let mut h = harness(vec![Script::Events(vec![
            ProviderEvent::TextDelta("Porting the session namer\n".to_string()),
            ProviderEvent::Done(FinishReason::Length),
        ])]);
        let id = "arch_truncated_trailing_newline";
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;

        assert_eq!(h.state_of(id).expect("the pass ran").fails, 0);
        assert_eq!(
            h.stored_title(id).as_deref(),
            Some("Porting the session namer")
        );
        assert_eq!(
            h.titled(),
            vec![json!({ "sessionId": id, "title": "Porting the session namer" })]
        );
    }

    #[tokio::test]
    async fn a_truncated_answer_with_valid_title_is_accepted() {
        let mut h = harness(vec![Script::Events(vec![
            ProviderEvent::TextDelta("Porting the session namer".to_string()),
            ProviderEvent::Done(FinishReason::Length),
        ])]);
        let id = "arch_truncated_accepted";
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;

        assert_eq!(h.state_of(id).expect("the pass ran").fails, 0);
        assert_eq!(
            h.stored_title(id).as_deref(),
            Some("Porting the session namer")
        );
        assert_eq!(
            h.titled(),
            vec![json!({ "sessionId": id, "title": "Porting the session namer" })]
        );
    }

    #[tokio::test]
    async fn a_truncated_answer_with_single_word_is_treated_as_failure() {
        let mut h = harness(vec![Script::Events(vec![
            ProviderEvent::TextDelta("Porting".to_string()),
            ProviderEvent::Done(FinishReason::Length),
        ])]);
        let id = "arch_truncated_single_word";
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;

        assert_eq!(h.state_of(id).expect("the pass ran").fails, 1);
        assert_eq!(h.stored_title(id), None);
        assert!(h.emitted().is_empty());
    }

    #[tokio::test]
    async fn a_truncated_answer_with_newlines_is_treated_as_failure() {
        let mut h = harness(vec![Script::Events(vec![
            ProviderEvent::TextDelta("Here is the title:\nPorting the session".to_string()),
            ProviderEvent::Done(FinishReason::Length),
        ])]);
        let id = "arch_truncated_newline";
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;

        assert_eq!(h.state_of(id).expect("the pass ran").fails, 1);
        assert_eq!(h.stored_title(id), None);
        assert!(h.emitted().is_empty());
    }

    #[tokio::test]
    async fn reasoning_effort_present_omits_max_tokens() {
        let h = harness(vec![Script::answering("Porting the session namer")]);
        let id = "arch_reasoning_effort";
        write_settings_json(&h.dir, json!({ "sessionNamingReasoning": "low" }));
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;

        let req = h.one_request().await;
        assert_eq!(req.options.reasoning_effort.as_deref(), Some("low"));
        assert_eq!(req.options.max_tokens, None);
    }

    #[tokio::test]
    async fn a_stream_that_ends_without_a_done_is_a_failure() {
        // No `Done` at all (the provider's stream just stops): the same
        // "a truncated answer is an error" rule.
        let h = harness(vec![Script::Events(vec![ProviderEvent::TextDelta(
            "Porting the session namer".to_string(),
        )])]);
        let id = "arch_no_done";
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;

        assert_eq!(h.state_of(id).expect("the pass ran").fails, 1);
        assert_eq!(h.stored_title(id), None);
    }

    #[tokio::test]
    async fn an_answer_that_cleans_to_nothing_is_a_failure() {
        // A model that answers with whitespace only: writing `""` into
        // `sessions.title` would label the session with nothing, so it
        // counts as a failure (pi's `if (!title) onFailure()`).
        let mut h = harness(vec![Script::answering("  \n  ")]);
        let id = "arch_blank_answer";
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;

        assert_eq!(h.state_of(id).expect("the pass ran").fails, 1);
        assert_eq!(h.stored_title(id), None);
        assert!(h.emitted().is_empty());
    }

    #[tokio::test]
    async fn a_request_in_flight_blocks_a_second() {
        // The provider never answers, so the first request is STILL in
        // flight when the second `agent_end` arrives (a completed first
        // request would have written a title, and guard 3 — not guard 4 —
        // would be what stopped the second one).
        let h = harness(vec![Script::Pending]);
        let id = "arch_in_flight";
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;
        assert!(
            h.state_of(id).expect("the pass ran").in_flight,
            "the request is in flight"
        );

        h.agent_end(id, false);
        drain_tasks().await;
        assert_eq!(h.request_count().await, 1, "one request per session");
    }

    #[tokio::test]
    async fn an_empty_transcript_names_nothing_and_leaves_naming_armed() {
        let h = harness(vec![Script::answering("Porting the session namer")]);
        let id = "arch_no_transcript";
        h.record_row(id, None, false);
        h.seed_config(id, &h.model());
        // …and NO transcript yet (the store frames ride a different outbound
        // path than the `RpcEvent` stream, so this is a real ordering).

        h.agent_end(id, false);
        drain_tasks().await;

        assert_eq!(h.request_count().await, 0);
        assert!(
            !h.state_of(id).is_some_and(|s| s.in_flight || s.fails != 0),
            "a declined pass consumes nothing: no entry, or a pristine one"
        );

        // The transcript arrives later — the NEXT `agent_end` names the
        // session (this is why the excerpt guard retries instead of giving
        // up).
        h.seed_transcript(id);
        h.agent_end(id, false);
        h.await_request().await;
        assert_eq!(h.request_count().await, 1);
        assert_eq!(
            h.stored_title(id).as_deref(),
            Some("Porting the session namer")
        );
    }

    #[tokio::test]
    async fn the_naming_model_override_resolves_through_the_effective_catalog() {
        let h = harness(vec![Script::answering("Porting the session namer")]);
        let id = "arch_override";
        // The picker's own `"provider/id:<level>"` form, resolved by the
        // EFFECTIVE catalog (base + settings providers) inside the task.
        write_settings_json(&h.dir, json!({ "sessionNamingModel": "tama/m2:xhigh" }));
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;

        let req = h.one_request().await;
        assert_eq!(req.model, "m2", "the override's BARE id goes on the wire");
        assert_eq!(
            req.session_id.as_deref(),
            Some(format!("{id}-title").as_str()),
            "the request belongs to the isolated title session"
        );
        assert_eq!(
            h.stored_title(id).as_deref(),
            Some("Porting the session namer")
        );
    }

    #[tokio::test]
    async fn an_unknown_naming_model_falls_back_to_the_sessions_own_model() {
        // pi's `settingsModel ?? ctx.model`: a typo'd override is not an
        // error and not a failure — the session is titled with its own model.
        let h = harness(vec![Script::answering("Porting the session namer")]);
        let id = "arch_unknown_override";
        write_settings_json(&h.dir, json!({ "sessionNamingModel": "tama/ghost" }));
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;

        assert_eq!(h.one_request().await.model, "m1");
        assert_eq!(h.state_of(id).expect("the pass ran").fails, 0);
        assert_eq!(
            h.stored_title(id).as_deref(),
            Some("Porting the session namer")
        );
    }

    #[tokio::test]
    async fn a_reasoning_level_the_model_does_not_advertise_is_dropped() {
        let h = harness(vec![Script::answering("Porting the session namer")]);
        let id = "arch_bad_level";
        write_settings_json(&h.dir, json!({ "sessionNamingReasoning": "turbo" }));
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;

        assert_eq!(
            h.one_request().await.options.reasoning_effort,
            None,
            "an unverifiable level is never sent (decision 3)"
        );
    }

    #[tokio::test]
    async fn a_row_deleted_mid_flight_writes_nothing_and_counts_no_failure() {
        let mut h = harness(vec![Script::answering("Porting the session namer")]);
        let id = "arch_vanished";
        h.seed_session(id);
        // The row disappears between the guard read and the write (a close
        // racing the request): the conditional UPDATE matches no row.
        let db = h.db.clone();
        let vanished = id.to_string();
        h.set_on_call(move || {
            db.delete_session(&vanished).expect("the row deletes");
        });

        h.agent_end(id, false);
        h.await_request().await;

        // pi's race guard: a title with no row to hold it is dropped, and it
        // is NOT counted as a failure (nothing went wrong with naming).
        let state = h.state_of(id).expect("the pass ran");
        assert_eq!(state.fails, 0);
        assert!(!state.in_flight);
        assert!(
            h.emitted().is_empty(),
            "nothing is emitted for a row that is gone"
        );
    }

    #[tokio::test]
    async fn a_session_with_no_sink_still_persists_its_title() {
        // `set_sink` never called: the sink is the EMIT's source, not the
        // title's — a title still deserves persisting.
        let mut h = harness_with_sink(vec![Script::answering("Porting the session namer")], false);
        let id = "arch_no_sink";
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;

        assert_eq!(
            h.stored_title(id).as_deref(),
            Some("Porting the session namer")
        );
        assert_eq!(h.state_of(id).expect("the pass ran").fails, 0);
        assert!(h.emitted().is_empty(), "and nothing to emit to");
    }

    /// Seed the naming entry (mid-flight, two failures deep) and the `live`
    /// slice the clean-exit teardown requires (it early-returns for a
    /// session that is not live).
    fn seed_teardown(h: &Harness, id: &str) {
        h.manager.with_session_entry(id, |row| {
            row.live = Some(LiveWorkerSession {
                cwd: h.dir.to_path_buf(),
                close_kind: Arc::new(StdMutex::new(None)),
                pending_turn: Arc::new(StdMutex::new(None)),
                cancel_requested: Arc::new(StdMutex::new(false)),
                disposition: Arc::new(StdMutex::new(None)),
                pending_modal_ids: StdMutex::new(HashSet::new()),
            });
            row.naming = Some(NamingState {
                fails: 2,
                in_flight: true,
            });
        });
    }

    #[test]
    fn a_clean_exit_leaves_no_naming_entry() {
        // `close_session` reaches this site through the Worker's EXPECTED
        // `Exited`, so it is the ONE teardown for both a close and a clean
        // self-exit.
        let h = harness(vec![Script::answering("never")]);
        let id = "arch_closing";
        seed_teardown(&h, id);

        h.manager.on_session_exited_expected(id);

        assert!(
            !h.has_naming_entry(id),
            "a closed session leaves no naming state behind"
        );
    }

    #[test]
    fn a_crash_leaves_no_naming_entry() {
        // A crashed-then-resumed session re-uses the SAME id: a stale
        // `in_flight` would block naming forever and a stale
        // `fails == MAX_FAILURES` would silently kill it — so the UNEXPECTED
        // `Exited` clears the entry too.
        let h = harness(vec![Script::answering("never")]);
        let id = "arch_crashing";
        h.manager.with_session_entry(id, |row| {
            row.naming = Some(NamingState {
                fails: MAX_FAILURES,
                in_flight: true,
            });
        });

        h.manager.handle_crash(id, Some(1), None);

        assert!(!h.has_naming_entry(id));
    }

    #[test]
    fn a_late_failure_never_resurrects_a_torn_down_entry() {
        // The teardown clears the entry while a title request is IN FLIGHT;
        // that request then fails. The bookkeeping must not re-create the
        // entry (the same rule the `InFlightClaim` follows), or "a closed
        // session leaves no naming entry" would hold only until the next
        // stderr log line.
        let h = harness(vec![Script::answering("never")]);
        let id = "arch_torn_down_mid_flight";
        h.manager.with_session_entry(id, |row| {
            row.naming = Some(NamingState {
                fails: 1,
                in_flight: true,
            });
        });
        h.manager.handle_crash(id, Some(1), None);
        assert!(!h.has_naming_entry(id), "the crash cleared it");

        // The merged map (the naming bookkeeping is the row's `naming` slice —
        // the crash cleared the slice, so the late failure finds no entry to
        // count, whether or not the row itself survived holding `stalled`).
        let state = h.manager.sessions.clone();
        note_failure(&state, id);

        assert!(
            !h.has_naming_entry(id),
            "a failure after the teardown counts nothing and leaves nothing"
        );
    }

    /// #96 task 04: `harness_with_sink`'s dir must be OWNED. Nothing in this
    /// module removed it before (zero `remove_dir_all` in `naming.rs`), so this
    /// is a real green-path win — unlike `store.rs` in task 03, whose dirs were
    /// already removed on the happy path. 20 harness dirs leaked per green run.
    #[test]
    fn the_harness_removes_its_dir_when_it_is_dropped() {
        let h = harness(vec![Script::answering("never")]);
        let captured = h.dir.to_path_buf();
        assert!(captured.is_dir(), "the harness created its dir");
        drop(h);
        assert!(
            !captured.exists(),
            "the dir goes with its owner — {captured:?} is gone"
        );
    }

    /// The panic path: an assertion that FAILS while a harness owns its dir must
    /// not leave the dir behind. The harness is moved INTO the panicking scope —
    /// that is the value the unwind drops (the `test_support` / `mcp/oauth.rs`
    /// precedent; `catch_unwind` does not drop values that OUTLIVED the caught
    /// panic). What this does NOT pin is #96's headline case — a test that fails
    /// with its guard as a plain local, so the HARNESS's own unwind would have to
    /// remove the dir. Rust makes no portable guarantee there (during an unwind
    /// dropping is fallible; a double panic aborts), so D10 assigns that case to
    /// task 09's census, not to a test.
    #[test]
    fn a_panicking_assertion_still_removes_the_harness_dir() {
        let captured = {
            let h = harness(vec![Script::answering("never")]);
            let path = h.dir.to_path_buf();
            assert!(path.is_dir(), "the harness created its dir");
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                let _h = h;
                assert_eq!(1, 2, "an assertion fails while the harness owns its dir");
            }));
            assert!(r.is_err(), "the assertion failed as arranged");
            path
        };
        assert!(
            !captured.exists(),
            "the unwind ran the removal — {captured:?} is gone"
        );
    }

    #[test]
    fn count_user_interactions_counts_prompts_and_answered_asks_blocks() {
        let messages = vec![
            ChatMessage {
                role: ChatRole::User,
                content: MessageContent::Blocks(vec![ContentBlock::Text {
                    text: "Prompt 1".into(),
                }]),
                tool_call_id: None,
                tool_calls: None,
            },
            ChatMessage {
                role: ChatRole::Assistant,
                content: MessageContent::Text("Asking a question".into()),
                tool_call_id: None,
                tool_calls: Some(vec![ToolCall {
                    id: "ask_call_1".into(),
                    name: "ask".into(),
                    arguments: json!({}),
                    defect: None,
                }]),
            },
            ChatMessage {
                role: ChatRole::Tool,
                content: MessageContent::Blocks(vec![ContentBlock::Text {
                    text: "User answers:\nchoice: Option A\n\nAnswer context:\nChoice details"
                        .into(),
                }]),
                tool_call_id: Some("ask_call_1".into()),
                tool_calls: None,
            },
            ChatMessage {
                role: ChatRole::Assistant,
                content: MessageContent::Text("Done with turn 1".into()),
                tool_call_id: None,
                tool_calls: None,
            },
            ChatMessage {
                role: ChatRole::User,
                content: MessageContent::Text("Prompt 2".into()),
                tool_call_id: None,
                tool_calls: None,
            },
        ];
        // 2 user prompts + 1 answered ask = 3 interactions
        assert_eq!(count_user_interactions(&messages), 3);
    }

    #[test]
    fn count_user_interactions_ignores_cancelled_asks_and_tool_outputs() {
        let messages = vec![
            ChatMessage {
                role: ChatRole::System,
                content: MessageContent::Text("System prompt".into()),
                tool_call_id: None,
                tool_calls: None,
            },
            ChatMessage {
                role: ChatRole::User,
                content: MessageContent::Text("   \n\t ".into()), // empty whitespace
                tool_call_id: None,
                tool_calls: None,
            },
            ChatMessage {
                role: ChatRole::Assistant,
                content: MessageContent::Text("Calling tools".into()),
                tool_call_id: None,
                tool_calls: Some(vec![
                    ToolCall {
                        id: "bash_1".into(),
                        name: "bash".into(),
                        arguments: json!({ "command": "ls" }),
                        defect: None,
                    },
                    ToolCall {
                        id: "ask_cancel".into(),
                        name: "ask".into(),
                        arguments: json!({}),
                        defect: None,
                    },
                ]),
            },
            ChatMessage {
                role: ChatRole::Tool,
                content: MessageContent::Text("User answers: in non-ask tool".into()),
                tool_call_id: Some("bash_1".into()), // bash tool, not ask!
                tool_calls: None,
            },
            ChatMessage {
                role: ChatRole::Tool,
                content: MessageContent::Text("User cancelled the question.".into()),
                tool_call_id: Some("ask_cancel".into()), // cancelled ask!
                tool_calls: None,
            },
        ];
        assert_eq!(count_user_interactions(&messages), 0);
    }

    #[test]
    fn multi_turn_exchange_text_formats_up_to_5_interactions_with_caps() {
        let long_user = "u".repeat(500);
        let long_asst = "a".repeat(500);
        let long_ask = "k".repeat(300);

        let messages = vec![
            // Preamble assistant before user — should be ignored
            assistant("Preamble"),
            // Turn 1: User prompt
            user(&long_user),
            assistant(&long_asst),
            // Turn 2: User prompt 2
            user("User 2"),
            // Turn 3: Ask selection
            ChatMessage {
                role: ChatRole::Assistant,
                content: MessageContent::Text("".into()),
                tool_call_id: None,
                tool_calls: Some(vec![ToolCall {
                    id: "ask_1".into(),
                    name: "ask".into(),
                    arguments: json!({}),
                    defect: None,
                }]),
            },
            ChatMessage {
                role: ChatRole::Tool,
                content: MessageContent::Text(format!(
                    "User answers:\n{long_ask}\n\nAnswer context:\nContext"
                )),
                tool_call_id: Some("ask_1".into()),
                tool_calls: None,
            },
            assistant("Turn 3 asst response"),
            // Turn 4
            user("User 4"),
            assistant("Asst 4"),
            // Turn 5
            user("User 5"),
            assistant("Asst 5"),
            // Turn 6 (beyond 5 interactions)
            user("User 6 should not be included"),
            assistant("Asst 6"),
        ];

        let exchange =
            multi_turn_exchange_text(&messages, 5).expect("should produce multi-turn excerpt");
        let lines: Vec<&str> = exchange.lines().collect();

        assert_eq!(lines[0], format!("User: {}", "u".repeat(400)));
        assert_eq!(lines[1], format!("Assistant: {}", "a".repeat(400)));
        assert_eq!(lines[2], "User: User 2");
        assert_eq!(lines[3], format!("User (selection): {}", "k".repeat(200)));
        assert_eq!(lines[4], "Assistant: Turn 3 asst response");
        assert_eq!(lines[5], "User: User 4");
        assert_eq!(lines[6], "Assistant: Asst 4");
        assert_eq!(lines[7], "User: User 5");
        assert_eq!(lines[8], "Assistant: Asst 5");
        assert_eq!(lines.len(), 9);
        assert!(!exchange.contains("User 6"));

        // Verify total cap check
        assert!(exchange.chars().count() <= 2500);
    }

    #[test]
    fn multi_turn_exchange_text_returns_none_when_empty() {
        assert_eq!(multi_turn_exchange_text(&[], 5), None);
        assert_eq!(
            multi_turn_exchange_text(&[assistant("Only assistant")], 5),
            None
        );
        assert_eq!(multi_turn_exchange_text(&[user("   \n ")], 5), None);
        assert_eq!(multi_turn_exchange_text(&[user("Valid prompt")], 0), None);
    }

    #[test]
    fn compaction_summaries_are_ignored_by_interaction_counting_and_excerpts() {
        let summary_user = ChatMessage {
            role: ChatRole::User,
            content: MessageContent::Text(
                "Summary of previous conversation:\nPrevious work was done.".into(),
            ),
            tool_call_id: None,
            tool_calls: None,
        };
        let summary_system = ChatMessage {
            role: ChatRole::System,
            content: MessageContent::Text(
                "Summary of previous conversation:\nSystem compaction summary.".into(),
            ),
            tool_call_id: None,
            tool_calls: None,
        };
        let summary_asst = ChatMessage {
            role: ChatRole::Assistant,
            content: MessageContent::Text(
                "Summary of previous conversation:\nAsst summary.".into(),
            ),
            tool_call_id: None,
            tool_calls: None,
        };
        let real_user = user("Real user prompt");
        let real_asst = assistant("Real assistant answer");

        let messages = vec![
            summary_system.clone(),
            summary_user.clone(),
            summary_asst.clone(),
            real_user.clone(),
            real_asst.clone(),
        ];

        // Only 1 real user prompt, compaction summaries ignored
        assert_eq!(count_user_interactions(&messages), 1);

        // Excerpt should only contain the real interaction
        let excerpt = multi_turn_exchange_text(&messages, 5).expect("should produce excerpt");
        assert_eq!(
            excerpt,
            "User: Real user prompt\nAssistant: Real assistant answer"
        );

        // first_exchange_text should skip compaction summary even if marked User
        let first = first_exchange_text(&messages).expect("should produce first exchange");
        assert_eq!(
            first,
            "User: Real user prompt\nAssistant: Real assistant answer"
        );
    }

    #[test]
    fn clean_ask_selection_extracts_answers_and_strips_context() {
        let raw =
            "User answers:\nchoice: Option A\nother: Option B\n\nAnswer context:\nDetails here";
        assert_eq!(
            clean_ask_selection(raw),
            "choice: Option A\nother: Option B"
        );

        let without_context = "User answers:\nsingle choice";
        assert_eq!(clean_ask_selection(without_context), "single choice");
    }

    // ── Two-stage session titling integration tests ────────────────────────

    #[tokio::test]
    async fn stage_1_titles_on_first_turn_and_sets_stage_1() {
        let mut h = harness(vec![Script::answering("First stage title")]);
        let id = "s_stage1";
        h.seed_session(id);

        h.agent_end(id, false);
        h.await_request().await;

        let req = h.one_request().await;
        assert_eq!(
            req.session_id.as_deref(),
            Some(format!("{id}-title").as_str())
        );
        assert_eq!(req.options.max_tokens, None);
        assert_eq!(h.stored_title(id).as_deref(), Some("First stage title"));
        assert_eq!(h.stored_stage(id), 1);
        assert_eq!(
            h.titled(),
            vec![json!({ "sessionId": id, "title": "First stage title" })]
        );
    }

    #[tokio::test]
    async fn stage_2_retitles_when_interactions_reach_5() {
        let h = harness(vec![
            Script::answering("Initial Stage 1 Title"),
            Script::answering("Settled Stage 2 Title"),
        ]);
        let id = "s_stage2";
        h.seed_session(id);

        // Turn 1 -> Stage 1
        h.agent_end(id, false);
        h.await_request().await;
        assert_eq!(h.stored_stage(id), 1);
        assert_eq!(h.stored_title(id).as_deref(), Some("Initial Stage 1 Title"));

        // Turns 2, 3, 4 (interactions 2, 3, 4) -> No request
        h.seed_multi_interaction_transcript(id, 3);
        h.agent_end(id, false);
        drain_tasks().await;
        assert_eq!(h.request_count().await, 1);
        assert_eq!(h.stored_stage(id), 1);

        // Interaction 5 reached
        h.seed_multi_interaction_transcript(id, 1);
        h.agent_end(id, false);
        h.await_request().await;
        assert_eq!(h.request_count().await, 2);

        let requests = h.provider.requests.lock().await;
        let req2 = &requests[1];
        assert_eq!(
            req2.session_id.as_deref(),
            Some(format!("{id}-title").as_str())
        );
        assert_eq!(req2.options.max_tokens, None);
        let prompt_text = match &req2.messages[0].content {
            MessageContent::Text(t) => t,
            _ => panic!("expected text prompt"),
        };
        assert!(prompt_text.contains("User: Port the session namer"));
        assert!(prompt_text.contains("User: User message 1"));
        drop(requests);

        assert_eq!(h.stored_stage(id), 2);
        assert_eq!(h.stored_title(id).as_deref(), Some("Settled Stage 2 Title"));
    }

    #[tokio::test]
    async fn subsequent_agent_end_after_stage_2_is_noop() {
        let h = harness(vec![Script::answering("never")]);
        let id = "s_after_stage2";
        h.seed_session(id);
        h.set_stage(id, 2);
        h.seed_multi_interaction_transcript(id, 6);

        h.agent_end(id, false);
        drain_tasks().await;

        assert_eq!(h.request_count().await, 0);
        assert_eq!(h.stored_stage(id), 2);
    }

    #[tokio::test]
    async fn stage_race_where_stage_changed_mid_flight_drops_write_silently() {
        let mut h = harness(vec![Script::answering("Raced Title")]);
        let id = "s_race";
        h.seed_session(id);

        let db = h.db.clone();
        let session_id_owned = id.to_string();
        h.set_on_call(move || {
            // Stage changes from 0 to 2 mid-flight
            let _ = db.set_session_title_stage(&session_id_owned, "Concurrent Title", 0, 2);
        });

        h.agent_end(id, false);
        h.await_request().await;

        let state = h.state_of(id).expect("the pass ran");
        assert_eq!(state.fails, 0, "raced write drop is NOT a failure");
        assert!(!state.in_flight);
        assert_eq!(h.stored_stage(id), 2);
        assert_eq!(h.stored_title(id).as_deref(), Some("Concurrent Title"));
        assert!(h.emitted().is_empty(), "dropped write emits nothing");
    }

    #[tokio::test]
    async fn resumed_session_at_stage_1_triggers_stage_2_at_turn_5() {
        let h = harness(vec![Script::answering("Stage 2 Resumed Title")]);
        let id = "s_resumed";
        h.record_row(id, Some("Old Stage 1 Title"), false);
        h.seed_config(id, &h.model());
        // Currently at stage 1
        assert_eq!(h.stored_stage(id), 1);

        // Seed 4 user interactions
        h.seed_multi_interaction_transcript(id, 4);

        // Interaction 4 -> no request
        h.agent_end(id, false);
        drain_tasks().await;
        assert_eq!(h.request_count().await, 0);
        assert_eq!(h.stored_stage(id), 1);
        assert_eq!(h.stored_title(id).as_deref(), Some("Old Stage 1 Title"));

        // Interaction 5 -> triggers Stage 2 naming
        h.seed_multi_interaction_transcript(id, 1);
        h.agent_end(id, false);
        h.await_request().await;

        assert_eq!(h.request_count().await, 1);
        assert_eq!(h.stored_stage(id), 2);
        assert_eq!(h.stored_title(id).as_deref(), Some("Stage 2 Resumed Title"));
    }
}
