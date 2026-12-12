//! The regression pin for the Greptile finding "Settings miss the next turn"
//! (PR #56, `loop.rs` ~1547): `WorkerCore` feeds the loop through TWO queues —
//! `prompt_tx`/`prompt_rx` and `control_tx`/`control_queue` — and a `config-
//! update` that ARRIVED BEFORE a queued prompt used to lose the race when
//! `run()`'s plain `select!` polled the prompt arm first, so the whole turn
//! could run on the stale `enabled_tools`/system prompt (a just-disabled tool
//! could still run for one turn).
//!
//! The fix (`run()` drains the control queue before dequeuing a prompt) makes
//! the bound deterministic: a push whose send completed before the prompt's
//! send is IN FORCE for that prompt's turn. These tests pin exactly that
//! bound — not a stronger one. A push that races the prompt (no arrival order
//! defined — the two sends can come from different tasks) keeps the documented
//! ADR 0030 Deviation 4 bound (applies from the NEXT prompt) and is
//! deliberately NOT asserted here.

use futures_util::stream::StreamExt;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::super::*;
use super::support::*;
use crate::harness::provider::{FinishReason, ModelRequest, ProviderError, ProviderEvent};
use crate::harness::retry::RetryPolicy;

/// A provider that records the tool specs of EVERY request it served — the
/// observable that decides whether a turn ran with the stale or the updated
/// allowlist.
struct SpecsRecordingProvider {
    calls: Arc<AtomicU32>,
    recorded: Arc<StdMutex<Vec<Vec<String>>>>,
}

impl SpecsRecordingProvider {
    fn recorded(&self) -> Vec<Vec<String>> {
        self.recorded
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }
}

#[async_trait::async_trait]
impl Provider for SpecsRecordingProvider {
    async fn complete(
        &self,
        req: &ModelRequest,
    ) -> Result<futures_util::stream::BoxStream<'static, ProviderEvent>, ProviderError> {
        let names: Vec<String> = req.tools.iter().map(|s| s.name.clone()).collect();
        self.recorded
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(names);
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(futures_util::stream::iter(vec![
            ProviderEvent::TextDelta("ok".to_string()),
            ProviderEvent::Done(FinishReason::Stop),
        ])
        .boxed())
    }
}

/// (The Greptile finding's regression pin.) A `config-update` carrying
/// `enabled_tools` whose send COMPLETED BEFORE a prompt's send must be in
/// force for THAT prompt's turn: the model call carries the updated
/// advertised set — the just-disabled tool is no longer offered, and a
/// dispatch of it could not have been advertised.
///
/// Both sends complete (the queues are bounded and unsaturated, so
/// `send().await` only enqueues) BEFORE the loop task is spawned, mirroring
/// `WorkerCore::handle`'s two sends. With both queues non-empty at the first
/// `select!` poll, the prompt arm used to win the coin toss and the turn ran
/// on the stale list; the drain-before-prompt fix makes the outcome
/// deterministic.
#[tokio::test]
async fn a_config_update_queued_before_a_prompt_is_in_force_for_that_turn() {
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let provider = Arc::new(SpecsRecordingProvider {
        calls: Arc::new(AtomicU32::new(0)),
        recorded: Arc::new(StdMutex::new(Vec::new())),
    });
    let (_space, mut loop_) = build_loop(
        Box::new(ArcCloneProvider(provider.clone())),
        events_tx,
        Arc::new(StdMutex::new(CancellationToken::new())),
        watch::channel(0u64).0,
        RetryPolicy::new_with(5, Duration::from_millis(1)),
    );
    // The start state: ONLY `read` is enabled.
    loop_.set_enabled_tools(Some(vec!["read".to_string()]));
    assert_eq!(
        loop_.advertised_specs().len(),
        1,
        "the fixture starts narrowed to one tool"
    );

    // The Supervisor saves Settings (`read` + `write`), then the user sends a
    // prompt — the update's send COMPLETES first. Both items sit in their
    // queues before `run()` is spawned.
    loop_
        .control_tx
        .send(ControlCmd::ConfigUpdate {
            file_policy: None,
            web: None,
            agent_overrides: None,
            enabled_tools: Some(vec!["read".to_string(), "write".to_string()]),
            system_prompt: None,
        })
        .await
        .expect("the loop's control queue is open");
    loop_
        .prompt_tx
        .send(text_prompt("go"))
        .await
        .expect("the loop's prompt queue is open");

    let session_cancel = loop_.cancel.clone();
    let join = tokio::spawn(loop_.run());

    wait_for_event(&mut events_rx, SETTLE_MS, |e| {
        matches!(e, RpcEvent::agent_settled)
    })
    .await
    .expect("the queued turn settled");
    session_cancel.cancel();
    let _ = tokio::time::timeout(Duration::from_secs(5), join).await;

    let requests = provider.recorded();
    assert_eq!(requests.len(), 1, "exactly one model call — one prompt");
    let names: Vec<&str> = requests[0].iter().map(|s| s.as_str()).collect();
    assert!(
        names.contains(&"write"),
        "the turn's model call carried the UPDATED advertised set (pre-fix the \
         prompt arm could win the `select!` and the call listed only `read`): \
         {names:?}"
    );
    assert!(
        names.contains(&"read"),
        "the updated set is a WIDENING here, not a replacement: {names:?}"
    );
    let _ = drain_events(&mut events_rx);
}

/// The bound from the OTHER side: the SAME ordering with a NARROWING push.
/// The prompt's turn must NOT see the just-disabled tool — the finding's
/// literal scenario ("a just-disabled tool can still run for one turn").
#[tokio::test]
async fn a_narrowing_update_queued_before_a_prompt_hides_the_disabled_tool_from_that_turn() {
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let provider = Arc::new(SpecsRecordingProvider {
        calls: Arc::new(AtomicU32::new(0)),
        recorded: Arc::new(StdMutex::new(Vec::new())),
    });
    let (_space, mut loop_) = build_loop(
        Box::new(ArcCloneProvider(provider.clone())),
        events_tx,
        Arc::new(StdMutex::new(CancellationToken::new())),
        watch::channel(0u64).0,
        RetryPolicy::new_with(5, Duration::from_millis(1)),
    );
    loop_.set_enabled_tools(Some(vec!["read".to_string(), "write".to_string()]));
    assert_eq!(loop_.advertised_specs().len(), 2);

    // Settings un-ticks `write`; the prompt's send completes after.
    loop_
        .control_tx
        .send(ControlCmd::ConfigUpdate {
            file_policy: None,
            web: None,
            agent_overrides: None,
            enabled_tools: Some(vec!["read".to_string()]),
            system_prompt: None,
        })
        .await
        .expect("the loop's control queue is open");
    loop_
        .prompt_tx
        .send(text_prompt("go"))
        .await
        .expect("the loop's prompt queue is open");

    let session_cancel = loop_.cancel.clone();
    let join = tokio::spawn(loop_.run());

    wait_for_event(&mut events_rx, SETTLE_MS, |e| {
        matches!(e, RpcEvent::agent_settled)
    })
    .await
    .expect("the queued turn settled");
    session_cancel.cancel();
    let _ = tokio::time::timeout(Duration::from_secs(5), join).await;

    let requests = provider.recorded();
    assert_eq!(requests.len(), 1, "exactly one model call — one prompt");
    let names: Vec<&str> = requests[0].iter().map(|s| s.as_str()).collect();
    assert!(
        !names.contains(&"write"),
        "the just-disabled tool was hidden from the turn whose prompt was \
         queued AFTER the disabling push — the finding's exact scenario: {names:?}"
    );
    assert!(
        names.contains(&"read"),
        "the surviving tool is still offered: {names:?}"
    );
    let _ = drain_events(&mut events_rx);
}
/// A thin `Provider` wrapper so the fixture takes a `Box` while the test
/// keeps the recording handle.
struct ArcCloneProvider(Arc<SpecsRecordingProvider>);

#[async_trait::async_trait]
impl Provider for ArcCloneProvider {
    async fn complete(
        &self,
        req: &ModelRequest,
    ) -> Result<futures_util::stream::BoxStream<'static, ProviderEvent>, ProviderError> {
        self.0.complete(req).await
    }
}
