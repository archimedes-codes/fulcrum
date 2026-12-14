//! Regression tests for issue #120: provider rebuild when the model's
//! composed key changes in `AgentLoop::set_model`.

use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::support::{build_loop_with_db, build_loop_with_headers_and_db, fake_model, text_prompt};
use crate::harness::provider::build_provider;
use crate::harness::retry::RetryPolicy;

const OK_SSE: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\n\
     data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
     data: [DONE]\n\n";

async fn mount_chat_completions(server: &MockServer) {
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(OK_SSE.to_string(), "text/event-stream"),
        )
        .mount(server)
        .await;
}

#[tokio::test]
async fn set_model_rebuilds_provider_when_composed_key_changes() {
    let server_a = MockServer::start().await;
    let server_b = MockServer::start().await;
    mount_chat_completions(&server_a).await;
    mount_chat_completions(&server_b).await;

    let mut model_a = fake_model("m-a");
    model_a.provider = "prov-a".to_string();
    model_a.base_url = server_a.uri();
    model_a.api = Some("litellm".to_string());

    let mut model_b = fake_model("m-b");
    model_b.provider = "prov-b".to_string();
    model_b.base_url = server_b.uri();
    model_b.api = Some("litellm".to_string());

    let models = vec![model_a.clone(), model_b.clone()];
    let provider = build_provider(&model_a);

    let (events_tx, _events_rx) = mpsc::unbounded_channel();
    let turn_cancel = Arc::new(StdMutex::new(CancellationToken::new()));
    let (settle_tx, _settle_rx) = watch::channel(0u64);
    let retry = RetryPolicy::new_with(0, Duration::from_millis(1));

    let (_space, mut loop_, _db) = build_loop_with_db(
        provider,
        events_tx,
        turn_cancel,
        settle_tx,
        retry,
        models,
        None,
    );

    // Switch model to model B whose composed key differs.
    loop_.set_model(model_b);

    // Drive one turn.
    loop_.handle_prompt(&text_prompt("hello")).await;

    // Server B should receive exactly one request containing model B id.
    let b_requests = server_b.received_requests().await.expect("b requests");
    assert_eq!(
        b_requests.len(),
        1,
        "server B should receive exactly one request"
    );
    let b_body = String::from_utf8_lossy(&b_requests[0].body);
    assert!(
        b_body.contains("m-b"),
        "server B request body should contain model B id, got: {b_body}"
    );

    // Server A should receive zero requests.
    let a_requests = server_a.received_requests().await.expect("a requests");
    assert_eq!(a_requests.len(), 0, "server A should receive zero requests");
}

/// Preserves the existing provider when the model's composed key does not change.
///
/// References ADR 0024's amendment and accepted consequence #4 in
/// `docs/features/model-selection.md` (a same-key baseUrl edit preserves the
/// existing provider without rebuilding).
#[tokio::test]
async fn set_model_preserves_provider_when_composed_key_is_identical() {
    let server_a = MockServer::start().await;
    let server_b = MockServer::start().await;
    mount_chat_completions(&server_a).await;
    mount_chat_completions(&server_b).await;

    let mut model_a = fake_model("m-a");
    model_a.provider = "prov-a".to_string();
    model_a.base_url = server_a.uri();
    model_a.api = Some("litellm".to_string());

    let models = vec![model_a.clone()];
    let provider = build_provider(&model_a);

    let (events_tx, _events_rx) = mpsc::unbounded_channel();
    let turn_cancel = Arc::new(StdMutex::new(CancellationToken::new()));
    let (settle_tx, _settle_rx) = watch::channel(0u64);
    let retry = RetryPolicy::new_with(0, Duration::from_millis(1));

    let (_space, mut loop_, _db) = build_loop_with_db(
        provider,
        events_tx,
        turn_cancel,
        settle_tx,
        retry,
        models,
        None,
    );

    // Build model A' as a clone with the same provider and id, but with base_url pointing at server B.
    let mut model_a_prime = model_a.clone();
    model_a_prime.base_url = server_b.uri();

    // Switch model with identical composed key.
    loop_.set_model(model_a_prime);

    // Drive one turn.
    loop_.handle_prompt(&text_prompt("hello")).await;

    // Server A should receive the request because the provider was not rebuilt.
    let a_requests = server_a.received_requests().await.expect("a requests");
    assert_eq!(
        a_requests.len(),
        1,
        "server A should receive the request because provider was retained"
    );

    // Server B should receive zero requests.
    let b_requests = server_b.received_requests().await.expect("b requests");
    assert_eq!(b_requests.len(), 0, "server B should receive zero requests");
}

/// (issue #129, R1) The MID-SESSION SWITCH regression: a provider that carries
/// its custom headers at session start must STILL carry them after
/// `set_model` rebuilds it. The silent regression this closes is a switch that
/// re-builds the provider through the header-less `build_provider` — the first
/// prompt passes a gated gateway and the second 401s.
///
/// The switch keeps the SAME provider id (so the PACKAGED row the
/// re-lookup finds is the same row) but a DIFFERENT model `id` — the composed
/// `ModelKey` is `(provider, id)` only, so the key changes and the rebuild
/// fires. Both wires are asserted: the FIRST turn proves the initial provider
/// was built with headers (the header-less `build_loop_with_db` shape could
/// never show this), the SECOND proves `set_model` re-resolved them rather
/// than dropping them.
/// `#[allow(clippy::await_holding_lock)]` is INTENTIONAL: the header value is
/// read from the process environment by `set_model`'s RE-LOOKUP — i.e. DURING
/// the driven turns, not only at setup — so the `env_lock` + the restore guard
/// must stay held across the `.await`s to serialize against a sibling test that
/// could flip the same variable mid-expansion (the `commands/settings.rs` /
/// `tools_enabled.rs` precedent).
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn set_model_reapplies_custom_headers_after_a_switch() {
    let server_a = MockServer::start().await;
    let server_b = MockServer::start().await;
    mount_chat_completions(&server_a).await;
    mount_chat_completions(&server_b).await;

    // The header value the settings row's `$`-template expands to. The
    // env-mutating rule: hold the `env_lock` for the whole set→read→restore
    // span — the expansion happens inside `set_model`'s re-lookup, i.e.
    // DURING the test body, not only at setup.
    let _lock = fulcrum_harness_core::test_support::env_lock();
    let original = std::env::var_os("T2B_SWITCH_HEADER");
    struct Restore(Option<std::ffi::OsString>);
    impl Drop for Restore {
        fn drop(&mut self) {
            match self.0.take() {
                // SAFETY: the `ENV_LOCK` is still held (the guard declared
                // above outlives this one in reverse declaration order).
                Some(v) => unsafe { std::env::set_var("T2B_SWITCH_HEADER", v) },
                None => unsafe { std::env::remove_var("T2B_SWITCH_HEADER") },
            }
        }
    }
    // SAFETY: the `ENV_LOCK` is held for the whole span.
    unsafe { std::env::set_var("T2B_SWITCH_HEADER", "switched") };
    let _restore = Restore(original);

    // The SAME provider id on both models (the row the re-lookup finds); the
    // model `id` differs, which is what changes the composed key.
    let mut model_a = fake_model("m-a");
    model_a.provider = "prov-headers".to_string();
    model_a.base_url = server_a.uri();
    model_a.api = Some("litellm".to_string());

    let mut model_b = fake_model("m-b");
    model_b.provider = "prov-headers".to_string();
    model_b.base_url = server_b.uri();
    model_b.api = Some("litellm".to_string());

    let models = vec![model_a.clone(), model_b.clone()];

    // The settings row carries the RAW template; the production expansion
    // (`headers_for_providers` → `expand_map`) turns it into the wire value —
    // so the asserted value is the EXPANDED one, computed by the same engine.
    let mut raw_headers = std::collections::HashMap::new();
    raw_headers.insert("x-env-test".to_string(), "$T2B_SWITCH_HEADER".to_string());
    let expanded = fulcrum_harness_core::provider_headers::expand_map(&raw_headers);
    assert_eq!(
        expanded.get("x-env-test").map(String::as_str),
        Some("switched"),
        "the fixture's template expands against the process env"
    );

    // The INITIAL provider is built the production way — through the header-
    // carrying construction entry.
    let provider = crate::harness::provider::build_provider_with_headers(&model_a, Some(&expanded));

    let (events_tx, _events_rx) = mpsc::unbounded_channel();
    let turn_cancel = Arc::new(StdMutex::new(CancellationToken::new()));
    let (settle_tx, _settle_rx) = watch::channel(0u64);
    let retry = RetryPolicy::new_with(0, Duration::from_millis(1));
    let sink = Arc::new(super::support::TestSink {
        updates: Arc::new(StdMutex::new(Vec::new())),
    });

    let (_space, mut loop_, _db) = build_loop_with_headers_and_db(
        provider,
        events_tx,
        turn_cancel,
        settle_tx,
        retry,
        models,
        "prov-headers",
        raw_headers,
        sink,
    );

    // (1) The FIRST wire (the initial provider, built WITH headers).
    loop_.handle_prompt(&text_prompt("hello")).await;
    let a_requests = server_a.received_requests().await.expect("a requests");
    assert_eq!(a_requests.len(), 1, "server A receives the first turn");
    assert_eq!(
        a_requests[0]
            .headers
            .get("x-env-test")
            .and_then(|v| v.to_str().ok()),
        Some("switched"),
        "the FIRST turn carries the expanded custom header — the initial \
         provider was built through `build_provider_with_headers`"
    );

    // (2) The switch: same provider id, different model id → the composed key
    // changes → the provider is REBUILT.
    loop_.set_model(model_b);
    loop_.handle_prompt(&text_prompt("hello again")).await;

    let b_requests = server_b.received_requests().await.expect("b requests");
    assert_eq!(
        b_requests.len(),
        1,
        "server B receives the post-switch turn"
    );
    assert_eq!(
        b_requests[0]
            .headers
            .get("x-env-test")
            .and_then(|v| v.to_str().ok()),
        Some("switched"),
        "the SECOND turn STILL carries the custom header — `set_model` \
         re-resolved it from the PACKAGED provider rows instead of dropping it (R1)"
    );

    // Server A saw only the pre-switch turn (the switch really rebuilt).
    let a_requests = server_a.received_requests().await.expect("a requests");
    assert_eq!(
        a_requests.len(),
        1,
        "the post-switch turn went to server B, not the retained provider"
    );
}

/// Issue #146: the level a reasoning model was given must not reach a
/// no-levels model's request. Drives the REAL request path (wiremock) and
/// asserts on the wire body, because the bug is what is sent, not what the
/// session mirror says.
#[tokio::test]
async fn a_loop_switched_to_a_model_without_levels_sends_no_reasoning_effort() {
    let server = MockServer::start().await;
    mount_chat_completions(&server).await;

    let mut reasoning = fake_model("m-reason");
    reasoning.provider = "prov".to_string();
    reasoning.base_url = server.uri();
    reasoning.api = Some("litellm".to_string());
    reasoning.supports_thinking = true;
    reasoning.thinking_levels = vec!["high".to_string()];

    let mut plain = fake_model("m-plain");
    plain.provider = "prov".to_string();
    plain.base_url = server.uri();
    plain.api = Some("litellm".to_string());

    let models = vec![reasoning.clone(), plain.clone()];
    let provider = build_provider(&reasoning);

    let (events_tx, _events_rx) = mpsc::unbounded_channel();
    let turn_cancel = Arc::new(StdMutex::new(CancellationToken::new()));
    let (settle_tx, _settle_rx) = watch::channel(0u64);
    let retry = RetryPolicy::new_with(0, Duration::from_millis(1));

    let (_space, mut loop_, _db) = build_loop_with_db(
        provider,
        events_tx,
        turn_cancel,
        settle_tx,
        retry,
        models,
        None,
    );

    // A level is set on the reasoning model, then the loop switches to the
    // no-levels model with the level CLEARED (what the session's switch arm
    // now sends on that path).
    loop_.set_thinking_level(Some("high".to_string()));
    loop_.set_model(plain.clone());
    loop_.set_thinking_level(None);

    loop_.handle_prompt(&text_prompt("hello")).await;

    let requests = server.received_requests().await.expect("requests");
    assert_eq!(requests.len(), 1, "one model request was sent");
    let body: serde_json::Value =
        serde_json::from_slice(&requests[0].body).expect("a JSON request body");
    assert!(
        body.get("reasoning_effort").is_none(),
        "a no-levels model must not receive a stale reasoning_effort, got {body}"
    );
}

/// Anthropic's own SSE happy path (`event:`-tagged, unlike the OpenAI wires —
/// the shape [`AnthropicStream`] parses). Carries a `text_delta` so the
/// stream reaches completion instead of stalling the turn.
const ANTHROPIC_SSE: &str = "event: message_start\n\
     data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":1}}}\n\n\
     event: content_block_delta\n\
     data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"ok\"}}\n\n\
     event: message_stop\n\
     data: {\"type\":\"message_stop\"}\n\n";

/// Issue #196, WIRE-LEVEL: the `max_tokens` the loop sends on a live
/// `POST …/messages` is the output CEILING, with the `max` level's thinking
/// budget clamped DOWN beneath it.
///
/// The builder-level shape is Task 1's own unit pin; this is the proof that
/// it survives the trip through the loop. Every other loop test provider
/// takes `_req` (and the one recording provider records only `session_id`),
/// so before this test NOTHING pinned the loop's own `max_tokens` — a sized
/// value would have shipped untested.
///
/// The `max` level is the one worth driving: its table budget (128,000) used
/// to be sent verbatim, which is a 400 from Anthropic, and it is the only
/// level the clamp actually moves. `set_thinking_level` is a plain assignment
/// (the level-membership check lives in the session layer, not the loop), so
/// a `fake_model` with no levels still puts `max` on the wire.
#[tokio::test]
async fn a_loop_turn_on_the_anthropic_wire_sends_the_output_ceiling() {
    let server = MockServer::start().await;
    // The Anthropic Messages path (issue #196's whole point is WHICH wire the
    // bytes land on): `build_provider` hands `AnthropicProvider` the ROOT and
    // the client normalises to `…/v1` before appending `/messages`, so a
    // `server.uri()` base posts to `/v1/messages`.
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(ANTHROPIC_SSE.to_string(), "text/event-stream"),
        )
        .mount(&server)
        .await;

    let mut model = fake_model("claude-fake");
    model.provider = "prov".to_string();
    model.base_url = server.uri();
    // The routing switch: `anthropic-messages` is what sends this model
    // through `AnthropicProvider` — the ONLY place the ceiling exists.
    model.api = Some("anthropic-messages".to_string());

    let models = vec![model.clone()];
    let provider = build_provider(&model);

    let (events_tx, _events_rx) = mpsc::unbounded_channel();
    let turn_cancel = Arc::new(StdMutex::new(CancellationToken::new()));
    let (settle_tx, _settle_rx) = watch::channel(0u64);
    let retry = RetryPolicy::new_with(0, Duration::from_millis(1));

    let (_space, mut loop_, _db) = build_loop_with_db(
        provider,
        events_tx,
        turn_cancel,
        settle_tx,
        retry,
        models,
        None,
    );

    loop_.set_thinking_level(Some("max".to_string()));

    loop_.handle_prompt(&text_prompt("hello")).await;

    let requests = server.received_requests().await.expect("requests");
    assert_eq!(requests.len(), 1, "one model request was sent");
    assert_eq!(
        requests[0].url.path(),
        "/v1/messages",
        "the turn reached the Anthropic Messages wire, not an OpenAI one"
    );
    let body: serde_json::Value =
        serde_json::from_slice(&requests[0].body).expect("a JSON request body");

    // (1) PRESENT before anything else. The silent-omit failure mode of this
    // whole area is that the OpenAI builders drop `max_tokens` entirely when
    // it is `None` — so a test that routed to the wrong provider could pass
    // every value assertion vacuously having tested nothing. This assertion
    // makes that impossible.
    assert!(
        body.get("max_tokens").is_some(),
        "`max_tokens` must be PRESENT on the Anthropic wire (Anthropic \
         requires it) — an absent field means this request did not go through \
         `AnthropicProvider` at all, so the pins below would be vacuous. \
         The loop must route an `anthropic-messages` model there. Body: {body}"
    );

    // (2) The CEILING, with no caller cap in the way — the live shape the
    //     loop produces (`ModelOptions::max_tokens` is `None` from
    //     `AgentLoop::model_request`).
    assert_eq!(
        body["max_tokens"], 64000,
        "the loop sends the output CEILING, never the sum it used to send \
         (129024 was a 400), got {body}"
    );

    // (3) The `max` level's budget is SHRUNK to fit beneath the ceiling, not
    //     sent as the table's 128,000.
    assert_eq!(
        body["thinking"]["budget_tokens"], 47616,
        "the `max` budget (128000) is clamped to ceiling - MIN_ANSWER_TOKENS \
         (64000 - 16384), got {body}"
    );

    // (4) The API's OWN invariant, named on its own so a future change to
    //     either constant reddens something that says why: Anthropic requires
    //     STRICT `max_tokens > budget_tokens`.
    assert!(
        body["max_tokens"].as_u64().unwrap() > body["thinking"]["budget_tokens"].as_u64().unwrap(),
        "Anthropic requires max_tokens > thinking.budget_tokens (an \
         over-budget request is a 400, not a clamp), got {body}"
    );
}
