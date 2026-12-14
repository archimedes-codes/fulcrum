use std::collections::HashMap;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use serde_json::Value;
use tokio::sync::watch;

use crate::harness::catalog::{Model, ModelCatalog};
use crate::subagent::{AgentNameResolution, LaunchConfig, SubagentFailureReason, SubagentOutcome};
use crate::worker::client::{WorkerError, WorkerHandle, WorkerInboundEvent};
use crate::worker::manager::{
    feed_capture, finish_subagent, note_liveness_event, note_liveness_frame, note_liveness_gate,
    SubagentCapture, SubagentDrive, SubagentLiveness, SubagentOutcomeSink, WorkerFactory,
    WorkerManager,
};
use crate::worker::protocol::{StartEnv, StartMode, SubagentDispatchWire};
use fulcrum_harness_core::events::{EventSink, RpcEvent};

/// The test logging type aliases (the `clippy::type_complexity`
/// bound — the `Arc<StdMutex<...>>` shapes are repeated across
/// the test helpers).
type CrashLog = Arc<StdMutex<Vec<(String, Option<i32>, Option<u32>)>>>;
type EventLog = Arc<StdMutex<Vec<(String, bool, WorkerInboundEvent)>>>;
type SinkMap = Arc<StdMutex<HashMap<String, Arc<CollectorSink>>>>;
type SinkEvents = Arc<StdMutex<Vec<(String, Value)>>>;

/// The crate's OWN `fake_worker_core` fixture (S8b.1 — the body lives in
/// `crate::fixtures::worker`, the bin in `src/bin/`) — resolved through the
/// crate's ONE `target/debug` resolver (S8.3, the same re-point
/// `worker/client.rs::fixture_path` carries).
///
/// The old body derived the root from `env!("CARGO_MANIFEST_DIR").parent()`,
/// which was right in `src-tauri/` (one level under the root) and is WRONG here:
/// this crate is TWO levels down, so that expression names
/// `<root>/crates/target/debug/fake_worker`, which no build writes to. All 30
/// tests in this module spawn the fixture, so every one of them would fail with
/// `SpawnFailed(Io(ENOENT))`. `test_support::target_debug_dir()` walks up TWO
/// levels and is pinned against `current_exe()` by
/// `childproc::target_debug_dir_is_where_cargo_actually_builds`; the equality +
/// `current_exe()` asserts in `fixture_root_is_where_cargo_actually_builds` pin
/// THIS helper to it, so a wrong level count fails loudly rather than silently
/// green.
fn fixture_path() -> std::path::PathBuf {
    fulcrum_harness_core::test_support::fixture_bin("fake_worker_core")
}

/// The vacuity guard this module did not have (the lesson `childproc.rs`
/// teaches: a fixture spawner with no guard is a spawner that fails quietly).
///
/// Three halves, because a single `starts_with(<some root>)` is satisfied by the
/// broken path too — `client.rs`'s original pin proved that by passing on
/// `<root>/crates/target/debug/fake_worker`:
///   1. EQUALITY against the crate's one resolver (not a prefix);
///   2. the directory `current_exe()` proves cargo actually built into, so the
///      claim is measured against reality and not against another guess;
///   3. `is_file()`, the existence witness.
#[test]
fn fixture_root_is_where_cargo_actually_builds() {
    let p = fixture_path();
    // The name cargo builds on THIS platform — see the same note in
    // `worker/client.rs::fixture_path_resolves_to_the_workspace_root_target`.
    // `is_file()` below does not append an exe suffix the way `CreateProcess`
    // does, which is what reddened this witness on `windows-latest`.
    let want_name = format!("fake_worker_core{}", std::env::consts::EXE_SUFFIX);
    assert_eq!(
        p,
        fulcrum_harness_core::test_support::target_debug_dir().join(&want_name),
        "the fixture must resolve through the crate's ONE resolver"
    );
    let exe = std::env::current_exe().expect("a test binary has a path");
    let built_into = exe
        .parent()
        .and_then(|deps| deps.parent())
        .expect("the test binary sits under target/debug/deps");
    assert_eq!(
        p.parent(),
        Some(built_into),
        "the fixture resolves to {p:?}, but cargo built THIS test binary into \
         {built_into:?} — a fixture path that is not a sibling of the built \
         binaries spawns ENOENT (`crates/target/…` is exactly that)"
    );
    assert!(p.is_file(), "the fixture must exist: {p:?}");
}

/// The test factory (the `WorkerFactory` seam — the `fake_worker`
/// binary; production is `WorkerHandle::spawn(std::env::
/// current_exe().as_path())`).
struct FakeWorkerFactory;

impl WorkerFactory for FakeWorkerFactory {
    fn spawn(&self) -> Result<WorkerHandle, WorkerError> {
        WorkerHandle::spawn(&fixture_path())
    }
}

/// A UI sink collector (the parent-scope `TauriSink` test double).
#[derive(Clone)]
struct CollectorSink {
    events: Arc<StdMutex<Vec<(String, Value)>>>,
}

impl CollectorSink {
    fn new() -> (Self, SinkEvents) {
        let events = Arc::new(StdMutex::new(Vec::new()));
        (
            Self {
                events: events.clone(),
            },
            events,
        )
    }
}

impl EventSink for CollectorSink {
    fn emit(&self, event: &str, payload: Value) {
        self.events
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push((event.to_string(), payload));
    }
}

/// A test `StartEnv` (a fake model the fixture's `SubagentDispatch`
/// `model_key` — `fake/m1` — resolves against).
fn test_env(session_id: &str, enabled_tools: Option<Vec<String>>) -> StartEnv {
    fn model(id: &str) -> Model {
        Model {
            id: id.to_string(),
            provider: "fake".to_string(),
            base_url: "http://fake/v1".to_string(),
            api_key: "k".to_string(),
            context_window: 100_000,
            cost_per_mtok_in: 0.0,
            cost_per_mtok_out: 0.0,
            supports_tools: true,
            supports_thinking: false,
            thinking_levels: Vec::new(),
            api: Some("openai-completions".to_string()),
        }
    }
    StartEnv::from_parts(
        session_id.to_string(),
        "/tmp/space".to_string(),
        StartMode::Fresh,
        None,
        model("m1"),
        ModelCatalog {
            models: vec![model("m1")],
            ..Default::default()
        },
        None,
        true,
        enabled_tools,
        "/tmp/config".to_string(),
        true,
        None,
        // (issue #101) `from_parts`' new trailing arg (test fixture: no block).
        None,
    )
}

/// A `WorkerManager` on the `fake_worker` factory + the collectors
/// (`on_crash` / `on_event` / the parent-scope sink lookup).
fn make_manager(dead_bound: Option<Duration>) -> (WorkerManager, CrashLog, EventLog, SinkMap) {
    let crashes = Arc::new(StdMutex::new(Vec::new()));
    let events = Arc::new(StdMutex::new(Vec::new()));
    let sinks: SinkMap = Arc::new(StdMutex::new(HashMap::new()));
    let factory: Arc<dyn WorkerFactory> = Arc::new(FakeWorkerFactory);
    let crashes_c = crashes.clone();
    let events_c = events.clone();
    let sinks_c = sinks.clone();
    let manager = WorkerManager::new(
        factory,
        Arc::new(move |id: String, code: Option<i32>, pid: Option<u32>| {
            crashes_c
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push((id, code, pid));
        }),
        Arc::new(
            move |id: String, is_subagent: bool, evt: WorkerInboundEvent| {
                events_c
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .push((id, is_subagent, evt));
            },
        ),
        Arc::new(move |id: &str| {
            sinks_c
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get(id)
                .cloned()
                .map(|s| s as Arc<dyn EventSink>)
        }),
    );
    let manager = match dead_bound {
        Some(t) => manager.with_dead_bound(t),
        None => manager,
    };
    (manager, crashes, events, sinks)
}

/// The self-releasing PUMP STALL (`make_stalling_manager`): the park length
/// (long enough that the child writes the rest of its burst, its process
/// dies and the `exited` WATCH fires WHILE the pump is parked, short enough
/// that a wrong fix fails an assertion instead of hanging the suite) and the
/// deadline past which the gate stops parking (so a scenario whose stall was
/// never reached cannot stall twice, and cannot park forever).
///
/// `PUMP_STALL` MUST stay SHORTER than the drive's `PUMP_EXIT_GRACE`: the test
/// exists to force the pump's own exit arm, and a stall longer than the grace
/// would drive the wedged-pump FALLBACK instead — which deliberately salvages
/// the capture as-is.
const PUMP_STALL: Duration = Duration::from_millis(250);
const PUMP_STALL_DEADLINE: Duration = Duration::from_secs(10);

/// The **Dead bound** both ADR 0055 liveness tests inject (`#34`).
///
/// The arithmetic, because it is the whole point of the number:
/// - **15×** the fixture's 100 ms `LONG_STREAM_GAP`, so the drive may lose
///   fifteen consecutive frames — or the parent's read → decode → broadcast →
///   pump chain may stall fifteen frames deep — before a streaming child is
///   reaped. It used to be 300 ms, i.e. 3×, and ONE >300 ms observation gap on a
///   loaded `macos-latest` runner reddened CI with 8 of 15 frames observed.
/// - ~2× the observation lag the one recorded CI failure implies (~700 ms — seven
///   100 ms frames the parent had not seen at 1.9 s), which is the quantity that
///   actually breaks these tests: a bound sized against the CADENCE alone is
///   answering the wrong question.
/// - **HALF** the fixture's legitimate turn (30 chunks × 100 ms, and a 3.0 s
///   `IN_TOOL_HOLD`). This is what keeps both tests RED against the pre-ADR 0055
///   drive — the reaping still lands inside the child's production (streaming) or
///   inside its silent tool hold (in-tool). Raise the bound without raising the
///   fixture and the regression stops being caught — that trade is the reason both
///   moved.
const LIVENESS_DEAD_BOUND: Duration = Duration::from_millis(1500);

/// The one-shot pump-stall gate (the state `make_stalling_manager` closes
/// over): `armed` is flipped to `false` by the ONE frame it holds, and
/// `fired` records that the stall really happened — a test asserts it,
/// because a stall that never engaged forced no ordering at all.
struct StallGate {
    armed: StdMutex<bool>,
    fired: StdMutex<bool>,
    started: StdMutex<Option<std::time::Instant>>,
}

impl StallGate {
    fn new() -> Self {
        Self {
            armed: StdMutex::new(true),
            fired: StdMutex::new(false),
            started: StdMutex::new(None),
        }
    }

    /// Park THIS pump frame: one shot, then disarm; a bounded park, and no
    /// park at all once the deadline has passed. Returns `true` when this is
    /// the frame the gate was armed for.
    fn fire_once(&self) -> bool {
        if !*self.armed.lock().unwrap_or_else(|p| p.into_inner()) {
            return false;
        }
        let started = *self.started.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(t) = started {
            if t.elapsed() > PUMP_STALL_DEADLINE {
                return false;
            }
        } else {
            *self.started.lock().unwrap_or_else(|p| p.into_inner()) =
                Some(std::time::Instant::now());
        }
        *self.armed.lock().unwrap_or_else(|p| p.into_inner()) = false;
        *self.fired.lock().unwrap_or_else(|p| p.into_inner()) = true;
        // The park is BLOCKING inside the synchronous `on_event` callback —
        // the pump's own loop cannot advance while it sits here, which is
        // exactly the point: the child's queued frames stay UNCONSUMED while
        // the drive races.
        std::thread::sleep(PUMP_STALL);
        true
    }

    fn fired(&self) -> bool {
        *self.fired.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// `make_manager`'s shape + a ONE-SHOT pump stall: the first child frame
/// matching `stall_on` parks the pump inside the router (`on_event` runs
/// BEFORE the pump's own `match`, so parking it leaves the child's remaining
/// frames unconsumed in the client's `broadcast` ring).
///
/// This is how a test FORCES the ordering race ADR 0055 review thread 3
/// names — the client publishes the process exit through the `exited` WATCH,
/// a DIFFERENT channel from the frame `broadcast` — instead of merely
/// observing a favourable interleaving and hoping it recurs.
fn make_stalling_manager(
    dead_bound: Duration,
    stall_on: impl (Fn(&WorkerInboundEvent) -> bool) + Send + Sync + 'static,
    gate: Arc<StallGate>,
) -> (WorkerManager, EventLog, SinkMap) {
    let events = Arc::new(StdMutex::new(Vec::new()));
    let sinks: SinkMap = Arc::new(StdMutex::new(HashMap::new()));
    let factory: Arc<dyn WorkerFactory> = Arc::new(FakeWorkerFactory);
    let events_c = events.clone();
    let sinks_c = sinks.clone();
    let manager = WorkerManager::new(
        factory,
        Arc::new(|_id: String, _code: Option<i32>, _pid: Option<u32>| {}),
        Arc::new(
            move |id: String, is_subagent: bool, evt: WorkerInboundEvent| {
                // ONLY a child frame parks the pump, so the parent's own
                // stream — the `subagent-result-ack` included — keeps flowing
                // while the child's is stuck, and the test can still observe
                // the outcome the drive delivered.
                if is_subagent && stall_on(&evt) {
                    gate.fire_once();
                }
                events_c
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .push((id, is_subagent, evt));
            },
        ),
        Arc::new(move |id: &str| {
            sinks_c
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get(id)
                .cloned()
                .map(|s| s as Arc<dyn EventSink>)
        }),
    );
    (manager.with_dead_bound(dead_bound), events, sinks)
}

/// A parent-scope sink (registered under `session_id`).
fn register_sink(sinks: &SinkMap, session_id: &str) -> SinkEvents {
    let (sink, events) = CollectorSink::new();
    sinks
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(session_id.to_string(), Arc::new(sink));
    events
}

/// Collect the `on_event` deliveries for `session_id` (no waiting —
/// the callers bounded-wait first).
fn collect_now(events: &EventLog, session_id: &str) -> Vec<(bool, WorkerInboundEvent)> {
    events
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .filter(|(id, _, _)| id == session_id)
        .map(|(_, is_sub, evt)| (*is_sub, evt.clone()))
        .collect()
}

/// Bounded-wait until the `on_event` deliveries for `session_id`
/// contain a frame matching `pred` (a deadline, so a missing frame
/// is a test failure, not a hang).
async fn wait_for_event(
    events: &EventLog,
    session_id: &str,
    pred: impl Fn(&WorkerInboundEvent) -> bool,
) -> Vec<(bool, WorkerInboundEvent)> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let got = collect_now(events, session_id);
        if got.iter().any(|(_, e)| pred(e)) || tokio::time::Instant::now() >= deadline {
            return got;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The `SubagentResult` the supervisor sent to the requester (the
/// fixture's `subagent-result` INBOUND frame → the fixture's
/// `subagent-result-ack` `SinkFrame` — the round-trip observation
/// point; the `outcome` rides verbatim).
fn subagent_result_outcome(events: &EventLog, session_id: &str) -> Option<SubagentOutcome> {
    events
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .filter(|(id, _, _)| id == session_id)
        .find_map(|(_, _, e)| match e {
            WorkerInboundEvent::SinkFrame { event, payload } if event == "subagent-result-ack" => {
                serde_json::from_value::<SubagentOutcome>(payload["outcome"].clone()).ok()
            }
            _ => None,
        })
}

/// Dispatch a child directly with `task` (the ADR 0055 regression
/// harness — the same `dispatch_subagent` entry point the parent's
/// `SubagentDispatch` frame reaches through the pump, so the ONLY thing
/// a test supplies is the child's task; the wire shape mirrors
/// `subagent.rs`'s). The outcome reaches the parent Worker exactly as in
/// the frame-driven tests, so `subagent_result_outcome` stays the
/// observation point.
fn dispatch_child_task(manager: &WorkerManager, parent_session_id: &str, task: &str) {
    dispatch_child_task_with_id(manager, parent_session_id, task, "live-stream");
}

/// The same, with an explicit DISPATCH id. The `__cancel__` fixture emits
/// `SubagentCancel { id: "sub1" }`, so a cancel-driven test must dispatch
/// under `sub1` for that frame to name its drive (the cancel is routed by
/// DISPATCH id, not by child session id — `dispatch_child_task`'s
/// generated ids are unroutable from the fixture).
fn dispatch_child_task_with_id(
    manager: &WorkerManager,
    parent_session_id: &str,
    task: &str,
    dispatch_id: &str,
) {
    manager.dispatch_subagent(
        parent_session_id,
        SubagentDispatchWire {
            id: dispatch_id.to_string(),
            parent_session_id: parent_session_id.to_string(),
            parent_cwd: "/tmp/space".to_string(),
            parent_enabled_tools: vec!["bash".to_string(), "read".to_string()],
            agent_name: "tester".to_string(),
            name_resolution: AgentNameResolution::Matched,
            launch: LaunchConfig::default(),
            task: task.to_string(),
            // The RESOLVED `provider/id` key (what `subagent.rs` composes —
            // it resolves against `test_env`'s `fake/m1` catalog entry).
            model_key: "fake/m1".to_string(),
        },
    );
}

/// Bounded-wait for the child's `subagent-result-ack`, then read the
/// `SubagentOutcome` that rode it (the ack-first order is what lets a
/// caller cancel BEFORE the outcome exists).
async fn subagent_result_outcome_after_ack(events: &EventLog, session_id: &str) -> SubagentOutcome {
    let got = wait_for_event(events, session_id, |e| {
            matches!(e, WorkerInboundEvent::SinkFrame { event, .. } if event == "subagent-result-ack")
        })
        .await;
    subagent_result_outcome(events, session_id)
        .unwrap_or_else(|| panic!("the outcome rides the ack verbatim: {got:?}"))
}

/// Bounded-wait for the `subagent-closed` payload on the parent's sink
/// (`finish_subagent` emits it on EVERY exit path; the `SinkEvents`
/// collector is already registered per parent session).
async fn wait_for_closed(sink_events: &SinkEvents) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let got: Vec<(String, Value)> = sink_events
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if let Some((_, payload)) = got.iter().find(|(e, _)| e == "subagent-closed") {
            return payload.clone();
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("the `subagent-closed` event never fired");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Every payload the parent's sink received under `name`, in emission
/// order (the observation point for the frames `finish_subagent` emits
/// BESIDES `subagent-closed` — the ADR 0055 `interactive-request-close`).
fn emitted(sink_events: &SinkEvents, name: &str) -> Vec<Value> {
    sink_events
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .filter(|(e, _)| e == name)
        .map(|(_, p)| p.clone())
        .collect()
}

/// The CHILD session id (the `subagent-session-started` payload — the
/// only frame that names the child before the teardown; a dispatch whose
/// child id the test cannot guess still gets an exact assertion).
async fn wait_for_child_id(sink_events: &SinkEvents) -> String {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(p) = emitted(sink_events, "subagent-session-started").first() {
            return p["sessionId"]
                .as_str()
                .expect("the started payload carries the child sessionId")
                .to_string();
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("the `subagent-session-started` event never fired");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The drive's CURRENT unanswered-gate set (sorted) — the same value
/// `finish_subagent` drains at teardown, read through the pump's `watch`.
fn open_gates_view(manager: &WorkerManager, child_id: &str) -> Vec<String> {
    let drives = manager
        .state
        .drives
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let mut ids: Vec<String> = drives
        .get(child_id)
        .expect("the drive is in flight")
        .liveness_tx
        .borrow()
        .open_gates
        .iter()
        .cloned()
        .collect();
    ids.sort();
    ids
}

/// Bounded-wait until the drive has RECORDED `id` as an unanswered gate
/// (the pump records the frame in its own `match`, which runs AFTER the
/// router delivery a test would otherwise wait on — without this the
/// cancel could win the race against the recording and the test would be
/// flaky rather than false).
async fn wait_for_open_gate(manager: &WorkerManager, child_id: &str, id: &str) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        if open_gates_view(manager, child_id).iter().any(|g| g == id) {
            return;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("the pump never recorded `{id}` as an open gate");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// `attach` + `detach` bookkeeping (the `workers` map — the
/// `test_support`-exposed registry view): `attach` inserts the
/// session (the `ready` handshake + the `start` envelope); `detach`
/// removes it + the process exits (a `close` → exit 0 — the
/// EXPECTED exit fires NO `on_crash`).
#[tokio::test]
async fn attach_and_detach_bookkeeping() {
    let (manager, crashes, _events, _sinks) = make_manager(None);
    manager
        .attach("s1", &test_env("s1", Some(vec!["bash".to_string()])))
        .await
        .expect("the attach completes (the ready handshake)");
    assert!(
        manager.test_is_attached("s1"),
        "the attach inserted the session"
    );
    assert_eq!(manager.test_session_count(), 1);
    let handle = manager.detach("s1").expect("the detach returns the handle");
    assert!(
        !manager.test_is_attached("s1"),
        "the detach removed the session"
    );
    // The `close` → the Worker self-exits 0 (the EXPECTED exit —
    // NO `on_crash`).
    let code = handle.exited().await;
    assert_eq!(code, Some(0), "the detached worker exited 0");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        crashes.lock().unwrap_or_else(|p| p.into_inner()).is_empty(),
        "an expected detach-then-exit fires NO `on_crash`"
    );
}

/// `reap_all` kills all attached Workers (the `close` + grace +
/// `kill` — the app-exit path; the processes exited, the registry
/// is marked reaping, NO `on_crash`).
#[tokio::test]
async fn reap_all_kills_all_attached_workers() {
    let (manager, crashes, _events, _sinks) = make_manager(None);
    let _ = manager.attach("b1", &test_env("b1", None)).await;
    let _ = manager.attach("b2", &test_env("b2", None)).await;
    assert_eq!(manager.test_session_count(), 2);
    manager.reap_all().await;
    // The processes exited (the `close` → the fixture self-exits
    // 0; the `kill` is the belt-and-braces).
    assert!(
        manager.test_all_reaping(),
        "the reap marked every session reaping"
    );
    assert!(
        crashes.lock().unwrap_or_else(|p| p.into_inner()).is_empty(),
        "a `reap_all` is an EXPECTED exit — NO `on_crash`"
    );
}

/// The crash's PID reaches the Supervisor (the router's attribution
/// source): `on_crash` carries the pid of the child that just died —
/// captured off the handle BEFORE the pump's future is spawned,
/// because `Child::id()` is already `None` once the child is reaped.
/// Without it the router can only guess which of N crashed Workers the
/// banner should name.
#[tokio::test]
async fn the_crash_callback_carries_the_spawned_handles_pid() {
    let (manager, crashes, _events, _sinks) = make_manager(None);
    manager
        .attach("c1", &test_env("c1", None))
        .await
        .expect("the attach completes");
    let spawned = manager
        .handle_for("c1")
        .expect("the handle is reachable")
        .pid()
        .expect("a live child reports its spawn-time pid");
    manager
        .handle_for("c1")
        .expect("the handle is reachable")
        .send_prompt("__crash__", &[])
        .expect("the prompt encodes");

    // The `on_crash` fires with the SAME pid the handle carries (the
    // child exits 137 — `fake_worker`'s `__crash__`).
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    let fired = loop {
        let c = crashes.lock().unwrap_or_else(|p| p.into_inner()).clone();
        if let Some(hit) = c.iter().find(|(id, _, _)| id == "c1") {
            break Some(hit.clone());
        }
        if tokio::time::Instant::now() >= deadline {
            break None;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    .expect("`on_crash` fires for the crashed Worker");
    assert_eq!(
        fired.2,
        Some(spawned),
        "the `on_crash` pid is the pid of the Worker that died (the handle's was {spawned})"
    );
}

/// A crashed Worker fires `on_crash` exactly ONCE with the right
/// code (an unexpected `Exited` — no `detach` was called; the
/// `Exited` frame is terminal, so the pump fires it exactly once).
#[tokio::test]
async fn a_crashed_worker_fires_on_crash_exactly_once() {
    let (manager, crashes, events, _sinks) = make_manager(None);
    manager
        .attach("c1", &test_env("c1", None))
        .await
        .expect("the attach completes");
    manager
        .handle_for("c1")
        .expect("the handle is reachable")
        .send_prompt("__crash__", &[])
        .expect("the prompt encodes");
    // The `Exited` frame reaches the router (the `on_event` — the
    // Task-4 router's `session-closed` handling).
    let got = wait_for_event(&events, "c1", |e| {
        matches!(e, WorkerInboundEvent::Exited(_))
    })
    .await;
    assert!(
        got.iter()
            .any(|(_, e)| { matches!(e, WorkerInboundEvent::Exited(Some(137))) }),
        "the `Exited` frame reached the router: {got:?}"
    );
    // The `on_crash` fires (the crash detection — the process exit
    // 137).
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let c = crashes.lock().unwrap_or_else(|p| p.into_inner()).clone();
        if c.iter()
            .any(|(id, code, _)| id == "c1" && *code == Some(137))
            || tokio::time::Instant::now() >= deadline
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // A settle (the `on_crash` is fired exactly ONCE — the
    // `Exited` frame is terminal, the pump loop ends).
    tokio::time::sleep(Duration::from_millis(500)).await;
    let c = crashes.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let hits: Vec<_> = c
        .iter()
        .filter(|(id, code, _)| id == "c1" && *code == Some(137))
        .collect();
    assert_eq!(
        hits.len(),
        1,
        "the crash fired `on_crash` exactly once: {c:?}"
    );
    // A LATER `detach` (the cleanup) is an expected exit — no
    // second `on_crash`.
    manager.detach("c1");
    tokio::time::sleep(Duration::from_millis(500)).await;
    let c = crashes.lock().unwrap_or_else(|p| p.into_inner()).clone();
    assert_eq!(
        c.iter().filter(|(id, _, _)| id == "c1").count(),
        1,
        "the `on_crash` is not re-fired by the cleanup detach: {c:?}"
    );
}

/// (issue #122) A child that SETTLED with NO text at all must NOT deliver
/// `Completed { output: "" }` to the parent. An empty `Completed` becomes a
/// `tool` message with `Text("")` in the parent's transcript (dispatch.rs's
/// `Completed` arm builds `ToolResult { content: [Text { text: output }] }`, and
/// unlike the `Failed` arm it has no `salvage_text` shield), and that row is
/// what puts `"content": ""` on the parent's NEXT OpenAI request — the exact wire
/// LiteLLM's `_sanitize_empty_text_content` rewrites into the
/// `[System: Empty message content sanitised to satisfy protocol]` banner this
/// issue is about. It arrives as the honest `Failed` instead.
///
/// The fixture path is the REAL settle, not a stub: `dispatch_child_task` sends
/// `__subagent__` as the CHILD's initial prompt, and that fixture arm emits a
/// `SubagentDispatch` + `agent_settled` with NO `agent_message_chunk` — so the
/// `SubagentCapture` yields `captured_text() == ""` and the `Race::Settled` arm
/// is the thing under test. The observation point is the requester's
/// `subagent-result-ack` (the outcome rides it verbatim).
#[tokio::test]
async fn a_silent_child_that_settled_is_not_completed_empty() {
    let (manager, _crashes, events, _sinks) = make_manager(Some(Duration::from_secs(30)));
    manager
        .attach("p1", &test_env("p1", Some(vec!["bash".to_string()])))
        .await
        .expect("the parent attach completes");
    dispatch_child_task(&manager, "p1", "__subagent__");
    let outcome = subagent_result_outcome_after_ack(&events, "p1").await;
    match outcome {
        SubagentOutcome::Completed { output, .. } => panic!(
            "an empty-result child is never `Completed` (an empty `Completed` \
             becomes a parent `tool` row with empty text and a `content: \"\"` \
             on the parent's next request), got output {output:?}"
        ),
        SubagentOutcome::Failed {
            reason,
            error,
            output,
            ..
        } => {
            assert_eq!(
                reason,
                SubagentFailureReason::Other,
                "`Other`, NOT `Cancelled` — the child was not stopped, it settled \
                 (`Cancelled` is reserved for a parent/user Stop)"
            );
            assert_eq!(
                error, "the subagent settled with no output",
                "the marker text names the condition honestly"
            );
            assert!(
                output.is_empty(),
                "no partial to salvage — the child produced nothing, got {output:?}"
            );
        }
    }
}

/// (issue #190 follow-up, F1) A child whose turn was CUT OFF by the output cap
/// is a FAILURE to its parent even though it ANNOUNCED a tool call.
///
/// This is a NEW route into the #122 shape, created by this branch: Decision 2
/// means a `Length` turn's announced call is closed and NEVER dispatched, while
/// `consume_stream` still emits `tool_execution_start` when the model finishes
/// NAMING it — and `SubagentCapture::observe_event` sets `saw_tool_activity` on
/// that frame. So the flag no longer implies real work happened, and the
/// `!capture.saw_tool_activity()` half of the #122 guard exempted a truncated
/// child with no text: the parent received `Completed { output: "" }`, which is
/// precisely the empty-`Completed` that puts `"content": ""` on the parent's next
/// request (dispatch.rs's `Completed` arm has no `salvage_text` shield).
///
/// The route is reachable: `pump.rs:119` feeds EVERY child `RpcEvent` through
/// `observe_event`, so `turn_truncated` is visible to the capture — which is why
/// the fix is a flag on the capture rather than anything inferred from captured
/// text (the `truncate` notice is deliberately NOT captured: `is_bookkeeping_message_id`
/// answers true for `{stamp}:truncate:N`, and a parent must not read the notice
/// as its child's answer).
///
/// The fixture path is the REAL settle (`__truncated__` emits the real route's
/// frame order), and the observation point is the requester's
/// `subagent-result-ack`, so the assertion runs on the outcome the parent actually gets.
#[tokio::test]
async fn a_truncated_child_that_streamed_nothing_is_not_completed_empty() {
    let (manager, _crashes, events, _sinks) = make_manager(Some(Duration::from_secs(30)));
    manager
        .attach("p1", &test_env("p1", Some(vec!["bash".to_string()])))
        .await
        .expect("the parent attach completes");
    dispatch_child_task(&manager, "p1", "__truncated__");
    let outcome = subagent_result_outcome_after_ack(&events, "p1").await;
    match outcome {
        SubagentOutcome::Completed { output, metrics } => panic!(
            "a truncated child is never `Completed` — its announced call was \
             closed WITHOUT being dispatched (Decision 2), so `saw_tool_activity` \
             does not mean work happened, and an empty `Completed` puts \
             `\"content\": \"\"` on the parent's next request. Got output \
             {output:?} with metrics {metrics:?}",
        ),
        SubagentOutcome::Failed {
            reason,
            error,
            output,
            metrics,
        } => {
            assert_ne!(
                reason,
                SubagentFailureReason::Cancelled,
                "`Cancelled` is the parent/user-Stop meaning (ADR 0055) — this \
                 child was stopped by the PROVIDER's output cap, not by a Stop"
            );
            assert_eq!(
                reason,
                SubagentFailureReason::Other,
                "the machine-readable why is `Other` (settled, not reaped, not \
                 crashed, not cancelled) — the same spelling the #122 guard uses, \
                 got {reason:?}"
            );
            assert!(
                error.contains("truncat"),
                "the error names the truncation so the parent knows what happened, \
                 got {error:?}"
            );
            assert!(
                output.is_empty(),
                "nothing streamed, so there is nothing to salvage, got {output:?}"
            );
            // The child's REAL tokens and money ride the `Failed` path — the
            // same non-forfeiture the #122 guard already guarantees, and the
            // reason the guard copies `metrics` instead of building a default.
            assert_eq!(
                (metrics.input_tokens, metrics.output_tokens),
                (77, 21),
                "the child's real usage is NOT forfeited by its truncation \
                 (a dead child's tokens used to be reported as 0 for work that \
                 really cost money)"
            );
            assert_eq!(
                metrics.cost,
                Some(0.0042),
                "the child's real cost rides the `Failed` path unchanged"
            );
        }
    }
}

/// The same truncated child WITH a partial answer: the fix reclassifies the
/// DISPOSITION, not the salvage. `failed_with_salvage` already carries the
/// captured text on every other failure path, and the parent's `salvage_text`
/// renders it under an honest "its partial output follows" banner — so the
/// half-sentence the cap cut off must still reach the parent, and the child's
/// money must still ride.
#[tokio::test]
async fn a_truncated_child_keeps_its_partial_text_on_the_failed_path() {
    let (manager, _crashes, events, _sinks) = make_manager(Some(Duration::from_secs(30)));
    manager
        .attach("p2", &test_env("p2", Some(vec!["bash".to_string()])))
        .await
        .expect("the parent attach completes");
    dispatch_child_task(&manager, "p2", "__truncated_partial__");
    let outcome = subagent_result_outcome_after_ack(&events, "p2").await;
    match outcome {
        SubagentOutcome::Completed { output, .. } => panic!(
            "a truncated turn is NOT a success, with text or without — the \
             provider said `length`, and Decision 1 makes that terminal. Got \
             {output:?}",
        ),
        SubagentOutcome::Failed {
            reason,
            error,
            output,
            metrics,
        } => {
            assert_ne!(
                reason,
                SubagentFailureReason::Cancelled,
                "the cap stopped this child, not a Stop"
            );
            assert_eq!(
                output, "Half a sentence, then the cap.",
                "the text the child DID stream is salvaged onto the `Failed` \
                 path (the discard notice on `{{stamp}}:truncate:N` is excluded \
                 from `captured_text()` by `is_bookkeeping_message_id`, so what \
                 arrives here is ONLY the child's own words), got {output:?}"
            );
            assert!(
                !output.contains("truncated before completion"),
                "the harness's own notice must never be quoted back as the \
                 child's answer, got {output:?}"
            );
            assert!(
                error.contains("truncat"),
                "the error names the truncation, got {error:?}"
            );
            assert_eq!(
                (metrics.input_tokens, metrics.output_tokens),
                (77, 21),
                "real tokens on the `Failed` path"
            );
            assert_eq!(
                metrics.cost,
                Some(0.0042),
                "real money on the `Failed` path"
            );
        }
    }
}

/// (issues #122 / #148) The POSITIVE leg of the tool-activity exemption,
/// end-to-end: a child that RAN a tool and settled with NOTHING to say arrives
/// at its parent as `Completed { output: "" }`, and `subagent-closed` says
/// `status: "completed"` for the SAME child.
///
/// This is the user-visible half of the two-guards fix, and the two
/// assertions are one claim: `settled_outcome` (guard A) is now the SINGLE
/// disposition rule, so the outcome riding `subagent-result-ack` and the
/// `status` on the parent's sink are READ FROM THE SAME `SubagentOutcome` —
/// their consistency is what the deleted inbound guard (guard B, in
/// `worker/core.rs`'s `Inbound::SubagentResult` arm) destroyed. B reclassified
/// an empty `Completed` into `Failed` with no tool-activity exemption (it
/// cannot even see one: `SubagentOutcome::Completed` carries no such field), so
/// a child that announced `tool_execution_start` and settled empty was reported
/// FAILED to the parent while its own empty answer was the honest result. The
/// two channels must agree, and this pin fails if either leg drifts. That
/// agreement is true by construction at the second leg, not by anything the
/// second leg re-checks: `finish_subagent` maps the outcome to `status` with a
/// plain `match` and no reclassification of its own, so it cannot disagree with
/// the ack on its own. The split guard B produced lived further downstream, in
/// the requester's `Inbound::SubagentResult` arm, which this test never
/// executes — `core::tests::an_empty_completed_reaches_the_waiter_unreclassified`
/// pins that arm at its own grain.
///
/// Where the grain is right: the unit-level leg lives in
/// `settled_outcome_tests::the_cap_arm_leaves_the_other_two_dispositions_alone`,
/// but that test's stated job is the rails the CAP arm must not widen, so it
/// would report a moved `!capture.saw_tool_activity()` condition as a cap-arm
/// regression under a name that says nothing about this disposition. The
/// fixture (`__tool_then_silence__`) is `__in_tool__`'s frames minus the hold —
/// announce + close + `agent_settled`, NO `agent_message_chunk` — so the
/// exemption and not a liveness hold is what decides the outcome, and the
/// silent child on the other side of the same condition is pinned by
/// `a_silent_child_that_settled_is_not_completed_empty` above.
#[tokio::test]
async fn a_child_that_ran_a_tool_and_settled_empty_is_completed() {
    let (manager, _crashes, events, sinks) = make_manager(Some(Duration::from_secs(30)));
    let sink_events = register_sink(&sinks, "t1");
    manager
        .attach("t1", &test_env("t1", Some(vec!["bash".to_string()])))
        .await
        .expect("the parent attach completes");
    dispatch_child_task(&manager, "t1", "__tool_then_silence__");
    let outcome = subagent_result_outcome_after_ack(&events, "t1").await;
    match outcome {
        SubagentOutcome::Completed { output, .. } => {
            assert_eq!(
                output, "",
                "the child ran a tool and had NOTHING to say: an empty `Completed` \
                 is the honest disposition here (the tool-output shields keep the \
                 empty `ToolResult` off the parent's next request as `\"\"`), got \
                 {output:?}"
            );
        }
        SubagentOutcome::Failed { reason, error, .. } => panic!(
            "a child that announced `tool_execution_start` is EXEMPT from the \
             empty-output guard — `settled_outcome`'s \
             `!capture.saw_tool_activity()` condition is what makes an empty \
             answer from a tool-running child a success, got {reason:?} / \
             {error:?}",
        ),
    }
    // The SECOND CHANNEL, the point of the pair. `finish_subagent` maps the
    // outcome to `status` with a plain `match` and no reclassification of its
    // own, so the `completed` asserted below is guard A's disposition
    // surfacing on the second channel — not a second check that guard B's
    // split has stayed fixed. Guard B's split lived downstream, in the
    // requester's `Inbound::SubagentResult` arm, which this test never
    // executes; it is pinned at that grain by
    // `core::tests::an_empty_completed_reaches_the_waiter_unreclassified`.
    // The assertion stays for what it DOES pin: the parent's sink reports
    // `completed` for an empty `Completed`, a leg with no other coverage.
    let closed = wait_for_closed(&sink_events).await;
    assert_eq!(
        closed["status"], "completed",
        "the lifecycle event must report the SAME disposition as the ack — a \
         `\"failed\"` here is guard B's reclassification arriving through the \
         second channel, got {:?}",
        closed
    );
}

/// The `dispatch_subagent` flow: a `SubagentDispatch` from a
/// main-session `fake_worker` (the `__subagent__` prompt) spawns a
/// subagent `fake_worker` (a fresh ephemeral session — the canned
/// settle) and delivers `SubagentResult` to the REQUESTING Worker
/// (two `fake_worker`s — the outcome rides the wire back; the
/// fixture's `subagent-result-ack` is the round-trip observation
/// point).
#[tokio::test]
async fn dispatch_subagent_spawns_a_subagent_and_delivers_the_result() {
    let (manager, _crashes, events, _sinks) = make_manager(Some(Duration::from_secs(30)));
    manager
        .attach("p1", &test_env("p1", Some(vec!["bash".to_string()])))
        .await
        .expect("the parent attach completes");
    manager
        .handle_for("p1")
        .expect("the parent handle is reachable")
        .send_prompt("__subagent__", &[])
        .expect("the prompt encodes");
    // The `SubagentResult` frame arrives at the REQUESTING Worker
    // (the supervisor sent `Inbound::SubagentResult` to it — the
    // fixture's `subagent-result-ack` is the round-trip
    // observation point).
    let got = wait_for_event(&events, "p1", |e| {
            matches!(e, WorkerInboundEvent::SinkFrame { event, .. } if event == "subagent-result-ack")
        })
        .await;
    assert!(
            got.iter().any(|(_, e)| {
                matches!(e, WorkerInboundEvent::SinkFrame { event, .. } if event == "subagent-result-ack")
            }),
            "the `SubagentResult` frame reached the requester: {got:?}"
        );
    // The outcome is `Completed` (the `SubagentCapture`'s final
    // text — the fixture's canned `agent_message_chunk` stream).
    let outcome =
        subagent_result_outcome(&events, "p1").expect("the outcome rides the ack verbatim");
    match outcome {
        SubagentOutcome::Completed { output, metrics } => {
            assert_eq!(
                output, "canned answer",
                "the `SubagentCapture`'s final text"
            );
            assert!(metrics.duration_ms >= 1, "the wall clock (ms)");
        }
        other => panic!("expected `Completed`, got {other:?}"),
    }
    // The subagent Worker ran (a fresh ephemeral session — its
    // `agent_settled` reached the router with `is_subagent: true`).
    // The `cloned` (OWNED) — the `Vec` must not borrow the guard
    // (the guard is dropped at the block's end).
    let sub_events: Vec<(String, bool, WorkerInboundEvent)> = {
        let guard = events.lock().unwrap_or_else(|p| p.into_inner());
        guard
            .iter()
            .filter(|(_, is_sub, _)| *is_sub)
            .cloned()
            .collect()
    };
    assert!(
        !sub_events.is_empty(),
        "a subagent Worker's events reached the router with the flag"
    );
    assert!(
        sub_events
            .iter()
            .any(|(_, is_sub, e)| { *is_sub && e.is_agent_settled() }),
        "the subagent settled (the canned settle): {sub_events:?}"
    );
    // The subagent session is gone (the drive task's UNCONDITIONAL
    // teardown — the `drives` entry is removed).
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        manager.test_session_count(),
        1,
        "only the parent remains (the subagent was reaped)"
    );
}

/// The `SubagentCapture`: capture from the subagent's `SinkFrame`
/// `session-update` stream — the enveloped `agent_message_chunk`
/// frames — the last-`messageId`-with-non-empty-text rule (a tool-using
/// turn does NOT concatenate every intermediate message; the
/// `messageId: "system"` bookkeeping chunks are NEVER captured). NOTE the
/// id shape: the bare `"system"` below is FIXTURE INPUT — a frame written
/// by hand into `observe_sink_frame`. What production puts on the wire is
/// the stamped `{stamp}:system` (ADR 0049); the predicate accepts both.
#[test]
fn the_subagent_capture_captures_the_final_text_from_the_sink_frames() {
    let capture = SubagentCapture::new();
    // A first message (a tool-using turn — an intermediate
    // message).
    capture.observe_sink_frame(
        "session-update",
        &serde_json::json!({
            "sessionId": "s1",
            "update": {
                "sessionUpdate": "agent_message_chunk",
                "messageId": "m1",
                "content": { "type": "text", "text": "intermediate " }
            }
        }),
    );
    capture.observe_sink_frame(
        "session-update",
        &serde_json::json!({
            "sessionId": "s1",
            "update": {
                "sessionUpdate": "agent_message_chunk",
                "messageId": "m1",
                "content": { "type": "text", "text": "text" }
            }
        }),
    );
    // The `system` bookkeeping chunk (NEVER captured — a failed
    // child turn must not settle with a one-liner as its output).
    capture.observe_sink_frame(
        "session-update",
        &serde_json::json!({
            "sessionId": "s1",
            "update": {
                "sessionUpdate": "agent_message_chunk",
                "messageId": "system",
                "content": { "type": "text", "text": "Retry failed" }
            }
        }),
    );
    // The LAST message (the final output — a tool-using turn does
    // NOT concatenate every intermediate message).
    capture.observe_sink_frame(
        "session-update",
        &serde_json::json!({
            "sessionId": "s1",
            "update": {
                "sessionUpdate": "agent_message_chunk",
                "messageId": "m2",
                "content": { "type": "text", "text": "final " }
            }
        }),
    );
    capture.observe_sink_frame(
        "session-update",
        &serde_json::json!({
            "sessionId": "s1",
            "update": {
                "sessionUpdate": "agent_message_chunk",
                "messageId": "m2",
                "content": { "type": "text", "text": "answer" }
            }
        }),
    );
    assert_eq!(
        capture.captured_text(),
        "final answer",
        "the last-`messageId`-with-non-empty-text rule"
    );
    // The usage accumulation (the `message_update` `usage` field —
    // the metrics' token fields).
    capture.observe_event(&fulcrum_harness_core::events::RpcEvent::message_update {
        usage: serde_json::json!({ "inputTokens": 10, "outputTokens": 5 }),
        assistant_message_event: serde_json::json!({}),
    });
    assert_eq!(capture.input_tokens(), 10);
    assert_eq!(capture.output_tokens(), 5);
}

/// (ADR 0048) The capture is what the PARENT reads. A child that retried
/// must hand back the retry's text alone, never `part` + `done`.
#[test]
fn a_retraction_clears_the_captured_child_text() {
    let capture = SubagentCapture::new();
    let chunk = |id: &str, t: &str| {
        serde_json::json!({ "sessionId": "s", "update": {
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": t }, "messageId": id } })
    };
    capture.observe_sink_frame("session-update", &chunk("m1", "part"));
    capture.observe_sink_frame(
        "session-update",
        &serde_json::json!({ "sessionId": "s", "update": {
                "sessionUpdate": "message_retracted", "messageId": "m1" } }),
    );
    capture.observe_sink_frame("session-update", &chunk("m1", "done"));
    assert_eq!(capture.captured_text(), "done");
}

/// The discard line is harness bookkeeping, not the child's output (ADR 0048
/// gives it a unique id precisely so it can be told apart).
#[test]
fn a_discard_line_is_not_captured_as_child_output() {
    let capture = SubagentCapture::new();
    capture.observe_sink_frame(
        "session-update",
        &serde_json::json!({ "sessionId": "s", "update": {
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": "Discarded an incomplete reply" },
                "messageId": "retract:1" } }),
    );
    assert_eq!(capture.captured_text(), "");
}

/// (issue #190, the one-liner weld) THE pin that the bookkeeping word set must
/// carry `notice`.
///
/// The retry / extension-error one-liners moved off the shared `{stamp}:system`
/// key onto `{stamp}:notice:N`, because two lines on one id weld into one bubble
/// in the desktop reducer. That move is invisible to
/// `the_subagent_capture_captures_the_final_text_from_the_sink_frames`, which
/// hand-writes `"messageId": "system"` — so if `is_bookkeeping_message_id` is
/// not extended with the `notice` word, that test stays GREEN while production
/// breaks: `SubagentCapture::observe_sink_frame` skips a delta AND refuses to set
/// `last_message_id` only for a bookkeeping id, so an unrecognised `notice` id is
/// both ACCUMULATED and made `last_message_id` — and `captured_text()` returns
/// the text of `last_message_id`. The PARENT would then read the child harness's
/// own `"Retrying (attempt 2/5…)"` banner as the child's ANSWER, i.e. as this
/// tool's result. Feeding the STAMPED family (what production mints, ADR 0049)
/// rather than the bare `"system"` fixture is the whole point of this test.
#[test]
fn a_notice_line_is_not_captured_as_child_output() {
    let capture = SubagentCapture::new();
    capture.observe_sink_frame(
        "session-update",
        &serde_json::json!({ "sessionId": "s", "update": {
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": "Retrying (attempt 2/5…)" },
                "messageId": "aaaaaa:notice:0" } }),
    );
    assert_eq!(
        capture.captured_text(),
        "",
        "the child's captured text must not be the harness's own retry banner — \
         this text becomes the PARENT's tool result"
    );

    // And the banner must not become `last_message_id` either: a banner that
    // arrives BEFORE the real answer would still be welded onto it by the
    // same-id append rule if the capture accumulated it.
    let ordered = SubagentCapture::new();
    ordered.observe_sink_frame(
        "session-update",
        &serde_json::json!({ "sessionId": "s", "update": {
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": "The real answer." },
                "messageId": "aaaaaa:m1" } }),
    );
    ordered.observe_sink_frame(
        "session-update",
        &serde_json::json!({ "sessionId": "s", "update": {
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": "Retrying (attempt 2/5…)" },
                "messageId": "aaaaaa:notice:0" } }),
    );
    assert_eq!(
        ordered.captured_text(),
        "The real answer.",
        "a notice that trails the model's text leaves the capture at the model's \
         text — the banner is neither appended nor made `last_message_id`"
    );
}

// ── The `SubagentLiveness` signal (ADR 0055) ──────────────────────

/// Seed a real `SubagentDrive` in the real `drives` map under
/// `child_id` (the map the pump feeds through `feed_capture` — the
/// SAME entry production inserts in `dispatch_subagent`; the
/// `handle` is `None` because these tests never talk to a Worker
/// process, they hand the pump's feed the frames).
///
/// INERT ON THE TEARDOWN PATHS, and that is worth stating because callers
/// pass a DIFFERENT parent id to `finish_subagent`: `finish_subagent`
/// resolves the sink and the outcome delivery from its OWN
/// `parent_session_id` PARAMETER, so this field never decides where a
/// teardown close lands. It is NOT globally dead — the pump's
/// `delivery_id` lookup reads it, and
/// `lagged_frames_log_continue_and_preserve_partial_salvage` depends on
/// exactly that — so the mismatch with the teardown's argument is inert,
/// not a second source of truth. Left as a constant rather than a
/// parameter because the tests that DO exercise the teardown's parent
/// routing pass their own parent to `finish_subagent` anyway, and the
/// ones that exercise the pump want THIS id.
fn seed_drive(manager: &WorkerManager, child_id: &str) {
    manager
        .state
        .drives
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(
            child_id.to_string(),
            SubagentDrive {
                parent_session_id: "live-parent".to_string(),
                dispatch_id: "live-dispatch".to_string(),
                settle_tx: watch::channel(false).0,
                cancel_tx: watch::channel(false).0,
                exit_tx: watch::channel(None).0,
                liveness_tx: watch::channel(SubagentLiveness {
                    seq: 0,
                    in_flight: Default::default(),
                    open_gates: Default::default(),
                })
                .0,
                capture: Arc::new(SubagentCapture::new()),
                handle: None,
                reaping: false,
            },
        );
}

/// The drive's CURRENT liveness signal read through the pump's own
/// `watch` — the observation point is the SAME value the drive task's
/// receiver reads (Task 2's silence bound), NOT a copy the test
/// mutated. `(seq, the sorted in-flight ids)`.
fn liveness_view(manager: &WorkerManager, child_id: &str) -> (u64, Vec<String>) {
    let drives = manager
        .state
        .drives
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let drive = drives.get(child_id).expect("the drive is seeded");
    let liveness = drive.liveness_tx.borrow();
    let mut ids: Vec<String> = liveness.in_flight.keys().cloned().collect();
    ids.sort();
    (liveness.seq, ids)
}

/// A canned `tool_execution_start` (the ANNOUNCE frame the pump sees while
/// the Provider still streams the `toolCall`).
fn tool_start(tool_call_id: &str) -> fulcrum_harness_core::events::RpcEvent {
    fulcrum_harness_core::events::RpcEvent::tool_execution_start {
        tool_call_id: tool_call_id.to_string(),
        tool_name: "bash".to_string(),
        args: serde_json::json!({ "command": "ls" }),
    }
}

/// A canned `tool_execution_end` (the close of one announced call).
fn tool_end(tool_call_id: &str) -> fulcrum_harness_core::events::RpcEvent {
    fulcrum_harness_core::events::RpcEvent::tool_execution_end {
        tool_call_id: tool_call_id.to_string(),
        tool_name: "bash".to_string(),
        result: serde_json::json!({ "content": [], "isError": false }),
        is_error: false,
    }
}

/// (ADR 0055 — configuration) The **Dead bound** production seam:
/// `with_dead_bound_secs` (applied at the ONE `lib.rs` construction site,
/// reading `settings.json`'s `subagentDeadBoundSecs`) sets the same bound
/// the test seam `with_dead_bound` sets — the seconds are converted
/// once, at the boundary, and nowhere else.
#[test]
fn the_dead_bound_secs_seam_sets_the_bound() {
    let (defaulted, _c, _e, _s) = make_manager(None);
    assert_eq!(
        defaulted.dead_bound,
        super::DEFAULT_SUBAGENT_DEAD_BOUND,
        "`new` alone keeps the built-in default"
    );
    let (configured, _c, _e, _s) = make_manager(None);
    let configured = configured.with_dead_bound_secs(45);
    assert_eq!(
        configured.dead_bound,
        Duration::from_secs(45),
        "the setting's SECONDS become the bound verbatim"
    );
}

/// (ADR 0055) The liveness set is "ANNOUNCED and not yet closed": a
/// `tool_execution_start` puts the `tool_call_id` in and the matching
/// `tool_execution_end` takes it out — so an ADR 0055 silence bound can
/// tell a legitimately-silent **Active Subagent** (inside a tool, parked on
/// a **gate**, or awaiting a nested **Subagent session**) from a **Dead
/// Subagent**. The second half is the set-vs-counter guard: ADR 0048 has
/// the cancel / turn-abandoned paths close calls that were announced but
/// never dispatched, so an `end` with NO `start` is a LEGAL frame — on a
/// FRESH drive it must leave the set EMPTY and still count as a frame
/// (`seq` advances). A counter would go negative here and un-block a child
/// that is still working; a set's removal is idempotent.
#[test]
fn the_liveness_set_tracks_announced_and_closed_tool_calls() {
    let (manager, _crashes, _events, _sinks) = make_manager(None);
    seed_drive(&manager, "live1");

    // The announce (the pump's `Event` arm: the boundary bookkeeping runs
    // BEFORE the capture feed).
    let start = tool_start("t1");
    feed_capture(&manager.state, "live1", |capture, liveness| {
        note_liveness_event(liveness, &start);
        capture.observe_event(&start);
        false
    });
    assert_eq!(
        liveness_view(&manager, "live1"),
        (1, vec!["t1".to_string()]),
        "an ANNOUNCED tool call is outstanding"
    );

    // The close.
    let end = tool_end("t1");
    feed_capture(&manager.state, "live1", |capture, liveness| {
        note_liveness_event(liveness, &end);
        capture.observe_event(&end);
        false
    });
    assert_eq!(
        liveness_view(&manager, "live1"),
        (2, Vec::new()),
        "the matching `tool_execution_end` closes it"
    );

    // A DRIVING turn emits plenty of frames that are neither boundary —
    // they advance the liveness clock and leave the set alone.
    let turn = fulcrum_harness_core::events::RpcEvent::turn_start;
    feed_capture(&manager.state, "live1", |capture, liveness| {
        note_liveness_event(liveness, &turn);
        capture.observe_event(&turn);
        false
    });
    assert_eq!(
        liveness_view(&manager, "live1"),
        (3, Vec::new()),
        "a non-boundary event bumps `seq` and leaves the set alone"
    );

    // A FRESH drive + a lone `tool_execution_end` (ADR 0048: the cancel /
    // turn-abandoned paths close calls that were only ever announced — no
    // `start` ever arrived for `ghost`).
    seed_drive(&manager, "live2");
    let ghost = tool_end("ghost");
    feed_capture(&manager.state, "live2", |capture, liveness| {
        note_liveness_event(liveness, &ghost);
        capture.observe_event(&ghost);
        false
    });
    assert_eq!(
        liveness_view(&manager, "live2"),
        (1, Vec::new()),
        "an `end` without a `start` leaves the set EMPTY (no panic, no \
             underflow) and still counts as a frame"
    );
}

/// (ADR 0055 — a torn-down child closes its own cards) The pump records an
/// unanswered **gate** VERBATIM, and ONLY the answer clears it.
///
/// Two contracts the ADR 0055 review pinned, both about ids the Client can
/// actually match:
/// - `open_gates` holds the `requestId` exactly as the frame carried it,
///   because `finish_subagent` emits it verbatim as a close `requestId` and
///   `removeRequest` / `removePrompt` filter by an EXACT match. The sudo
///   sub-prompts are filed under the DERIVED `"{tool_call_id}:confirm"` /
///   `":password"` ids, so those two cards are TWO records — stripping made
///   both closes unmatchable and the dialogs survived a reap forever.
/// - A `tool_execution_end` is a TOOL close, not an answer: a cancelled gate
///   closes its tool call through the loop's fabricated "permission denied"
///   result while the card stays on screen, so the removal the old code did
///   here turned the leak into a race. `note_gate_answered` is the one
///   clearing point.
#[test]
fn an_unanswered_gate_is_recorded_verbatim_and_only_the_answer_clears_it() {
    let (manager, _crashes, _events, _sinks) = make_manager(None);
    seed_drive(&manager, "gate1");

    // The gate frame (the pump's own `PermissionRequest` /
    // `InteractiveRequest` arms — NOT an `RpcEvent`, so NOT
    // `note_liveness_event`).
    feed_capture(&manager.state, "gate1", |_capture, liveness| {
        note_liveness_gate(liveness, "tc1");
        false
    });
    assert_eq!(
        open_gates_view(&manager, "gate1"),
        vec!["tc1".to_string()],
        "an unanswered gate is outstanding"
    );

    // The tool call closes WITHOUT the user ever answering (the cancel path:
    // the gate resolves `Cancelled` and the loop fabricates the result). The
    // card is still on screen → the record SURVIVES, so teardown closes it.
    let end = tool_end("tc1");
    feed_capture(&manager.state, "gate1", |capture, liveness| {
        note_liveness_event(liveness, &end);
        capture.observe_event(&end);
        false
    });
    assert_eq!(
        open_gates_view(&manager, "gate1"),
        vec!["tc1".to_string()],
        "a tool close is NOT an answer — the unanswered gate stays \
             outstanding so its card gets closed at teardown"
    );
    assert!(
        liveness_view(&manager, "gate1").1.is_empty(),
        "`in_flight` still tracks the TOOL boundary (the silence clock stays \
             disarmed by a fabricated close): {:?}",
        liveness_view(&manager, "gate1")
    );

    // The answer is what clears it.
    manager.note_gate_answered("gate1", "tc1");
    assert_eq!(
        open_gates_view(&manager, "gate1"),
        Vec::<String>::new(),
        "the relayed answer retires the record (teardown must not retract a \
             card the user already answered)"
    );

    // A sudo sub-prompt records the RAW derived id — one record per CARD,
    // not per tool, because the Client filed two cards under two ids.
    feed_capture(&manager.state, "gate1", |_capture, liveness| {
        note_liveness_gate(liveness, "tc2:confirm");
        note_liveness_gate(liveness, "tc2:password");
        false
    });
    assert_eq!(
        open_gates_view(&manager, "gate1"),
        vec!["tc2:confirm".to_string(), "tc2:password".to_string()],
        "the gate ids are recorded EXACTLY as they arrived — `finish_subagent` \
             emits them verbatim as close `requestId`s and the Client's \
             `removeRequest` / `removePrompt` match on an EXACT id, so a stripped \
             id would close nothing"
    );
}

/// (ADR 0055) EVERY frame the pump sees bumps `seq` — including a
/// `SinkFrame`, which is NOT an `RpcEvent`: the child's text stream rides
/// the `session-update` `agent_message_chunk` `SinkFrame`s, so a child that
/// ONLY streams tokens must still register as live or the silence bound of
/// ADR 0055 would reap it mid-answer.
#[test]
fn every_frame_bumps_the_liveness_seq() {
    let (manager, _crashes, _events, _sinks) = make_manager(None);
    seed_drive(&manager, "stream1");
    let chunk = |text: &str| {
        serde_json::json!({ "sessionId": "stream1", "update": {
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": text },
                "messageId": "m1" } })
    };
    // The pump's `SinkFrame` arm (a `SinkFrame` bumps the liveness clock
    // AND still feeds the capture).
    feed_capture(&manager.state, "stream1", |capture, liveness| {
        note_liveness_frame(liveness);
        capture.observe_sink_frame("session-update", &chunk("a"));
        false
    });
    assert_eq!(
        liveness_view(&manager, "stream1").0,
        1,
        "a `SinkFrame` (NOT an `RpcEvent`) counts as liveness"
    );
    feed_capture(&manager.state, "stream1", |capture, liveness| {
        note_liveness_frame(liveness);
        capture.observe_sink_frame("session-update", &chunk("b"));
        false
    });
    assert_eq!(
        liveness_view(&manager, "stream1").0,
        2,
        "every frame bumps `seq` again"
    );
    assert_eq!(
        manager
            .state
            .drives
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get("stream1")
            .expect("the drive is seeded")
            .capture
            .captured_text(),
        "ab",
        "the SAME call still feeds the capture (the pump's existing \
             contract is untouched)"
    );
}

/// A `"__slow__"` subagent (a 10 s settle) is SILENT with NOTHING in
/// flight, so the **Dead bound** reaps it (the surviving safety net —
/// ADR 0055 pins the *predicate*, not the duration: an unexplained run
/// of silence still ends the dispatch `Failed { reason: Unresponsive,
/// error: "unresponsive" }`, and the subagent is torn down
/// unconditionally).
#[tokio::test]
async fn a_silent_child_with_nothing_in_flight_hits_the_dead_bound() {
    // The **Dead bound** is SHORTER than the fixture's 10 s sleep.
    let (manager, _crashes, events, _sinks) = make_manager(Some(Duration::from_secs(1)));
    manager
        .attach("t1", &test_env("t1", None))
        .await
        .expect("the parent attach completes");
    manager
        .handle_for("t1")
        .expect("the parent handle is reachable")
        .send_prompt("__slow_subagent__", &[])
        .expect("the prompt encodes");
    // The `SubagentResult` frame (the **Dead bound** won — the
    // fixture's 10 s settle never arrives in time; the
    // `subagent-result-ack` is the round-trip observation point).
    let got = wait_for_event(&events, "t1", |e| {
            matches!(e, WorkerInboundEvent::SinkFrame { event, .. } if event == "subagent-result-ack")
        })
        .await;
    assert!(
            got.iter().any(|(_, e)| {
                matches!(e, WorkerInboundEvent::SinkFrame { event, .. } if event == "subagent-result-ack")
            }),
            "the `SubagentResult` frame reached the requester: {got:?}"
        );
    let outcome =
        subagent_result_outcome(&events, "t1").expect("the outcome rides the ack verbatim");
    match outcome {
        SubagentOutcome::Failed { reason, error, .. } => {
            assert_eq!(error, "unresponsive", "the **Dead bound** outcome");
            assert_eq!(
                reason,
                SubagentFailureReason::Unresponsive,
                "the reason is DATA — set from `Race::Dead`, never inferred"
            );
        }
        other => panic!("expected `Failed {{ unresponsive }}`, got {other:?}"),
    }
    // The subagent is torn down (the UNCONDITIONAL teardown — the
    // `drives` entry is removed; the parent's Worker is untouched).
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        manager.test_drive_count(),
        0,
        "the Dead subagent is torn down"
    );
    assert_eq!(manager.test_session_count(), 1, "the parent survives");
}

/// (ADR 0055 — the reported bug) A child that keeps PRODUCING outlives
/// the bound. The fixture streams 30 `agent_message_chunk` `SinkFrame`s
/// ~100 ms apart (~3.0 s of continuous production — 2× the bound injected
/// here) and only then settles, so a drive that bounds the child's
/// DELEGATION DURATION cuts it off mid-answer. The bound must be a SILENCE
/// bound: every frame rearms it, so a streaming child is an Active
/// Subagent and completes normally.
///
/// RED against the single never-rearmed `sleep(dead_bound)`: the sleep
/// fires at 1500 ms while the child is still streaming, with ~15 of the 30
/// chunks still to come → `Failed { error: "unresponsive" }` and a
/// visibly TRUNCATED `output` (the reaping IS the bug). This scenario has
/// no `tool_call_id` outstanding, so — unlike the in-tool test below — its
/// teeth come from the clock alone, not from the `in_flight` guard.
///
/// What the bound actually measures: the longest run of UNEXPLAINED SILENCE
/// this drive OBSERVES — the inter-frame gap on `liveness_rx`, not the
/// child's own cadence. The test's residual exposure is therefore a
/// >`LIVENESS_DEAD_BOUND` OBSERVATION stall in the parent's read → decode →
/// broadcast → pump chain, NOT the child's speed; 1500 ms is 15× the
/// fixture's cadence and ~2× the observation lag the one recorded CI
/// failure implies.
#[tokio::test]
async fn a_streaming_subagent_outlives_the_dead_bound() {
    // The bound is 1500 ms — 15× the fixture's cadence, half its ~3.0 s stream.
    let (manager, _crashes, events, _sinks) = make_manager(Some(LIVENESS_DEAD_BOUND));
    manager
        .attach("l1", &test_env("l1", None))
        .await
        .expect("the parent attach completes");
    dispatch_child_task(&manager, "l1", "__long_stream__");
    // The `SubagentResult` frame (the round-trip observation point — the
    // fixture's `subagent-result-ack` echoes the outcome verbatim).
    let got = wait_for_event(&events, "l1", |e| {
            matches!(e, WorkerInboundEvent::SinkFrame { event, .. } if event == "subagent-result-ack")
        })
        .await;
    let outcome = subagent_result_outcome(&events, "l1")
        .unwrap_or_else(|| panic!("the streaming child must resolve the dispatch: {got:?}"));
    match outcome {
        SubagentOutcome::Completed { output, metrics } => {
            assert_eq!(output, "canned answer", "the captured child text");
            // The child genuinely ran PAST the bound — the proof that
            // this is the liveness case, not a race the fixture won.
            assert!(
                metrics.duration_ms >= 2000,
                "the child must have run well past the 1500 ms bound \
                     (its own sleeps are 30 × 100 ms = 3.0 s), got {metrics:?}"
            );
        }
        other => panic!(
            "a streaming child is an Active Subagent and must COMPLETE, got {other:?} \
             (FIRST suspect for a `Failed {{ unresponsive }}` here is OBSERVATION \
             latency, NOT the ADR 0055 fix: the silence clock bounds the inter-frame \
             gap the SUPERVISOR OBSERVES on `liveness_rx` (`subagent_flow.rs`), so a \
             stall longer than this test's {bound} ms bound in the parent's \
             read → decode → broadcast → pump chain reads as child silence while the \
             child keeps producing. Compare the frame count in `output` against the \
             fixture's 30 chunks: a TRUNCATED `output` (the CI failure showed 8 of 15 \
             at 1.9 s) means the child was alive and the parent was starved. The \
             DURATION-instead-of-SILENCE bug this test was written for is only the \
             answer if every frame was observed and the drive still reaped.)",
            bound = LIVENESS_DEAD_BOUND.as_millis(),
        ),
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        manager.test_drive_count(),
        0,
        "the settled subagent is torn down"
    );
    assert_eq!(manager.test_session_count(), 1, "the parent survives");
}

/// (ADR 0055) A child INSIDE a tool call is never reaped. The fixture
/// announces a `tool_execution_start`, produces NOTHING for ~3.0 s (the
/// tool is running — the child is silent BY CONSTRUCTION and legitimately
/// blocked), then closes the call and settles. An outstanding
/// `tool_call_id` is precisely the state in which silence means NOTHING,
/// so the bound must not run at all here — not "be longer".
///
/// RED against the pre-ADR 0055 drive, whose SLEEP ARM RAN EVEN WITH a
/// `tool_call_id` outstanding (it had no `in_flight` concept at all): the
/// 1500 ms sleep expires inside the 3.0 s silent tool window →
/// `Failed { error: "unresponsive" }` while `in_flight` holds `t1`, and it
/// does so UNCONDITIONALLY (measured: dropping only the `if !in_flight` guard
/// reddens this test every run). A never-rearmed clock ALONE also reddens it
/// most runs — the guard only DELAYS the reaping, because the frozen deadline
/// has already expired by the time the `tool_execution_end` lifts the guard, so
/// the expired sleep then races the settle arm and usually wins — but the
/// GUARD is this test's own guarantee, so the guard is what the mutation probe
/// removes here. The streaming test is the one whose teeth are the REARM alone.
///
/// The test's load exposure is the COLD START, not the hold: the bound stops
/// being armed only once the pump has OBSERVED the `tool_execution_start`
/// announce, so the one window a stalled parent can lose here is the drive's
/// first deadline vs that single frame.
#[tokio::test]
async fn a_child_inside_a_tool_call_is_never_reaped() {
    // The bound is 1500 ms; the tool call stays open for ~3.0 s.
    let (manager, _crashes, events, _sinks) = make_manager(Some(LIVENESS_DEAD_BOUND));
    manager
        .attach("i1", &test_env("i1", None))
        .await
        .expect("the parent attach completes");
    dispatch_child_task(&manager, "i1", "__in_tool__");
    let got = wait_for_event(&events, "i1", |e| {
            matches!(e, WorkerInboundEvent::SinkFrame { event, .. } if event == "subagent-result-ack")
        })
        .await;
    let outcome = subagent_result_outcome(&events, "i1")
        .unwrap_or_else(|| panic!("the in-tool child must resolve the dispatch: {got:?}"));
    match outcome {
        SubagentOutcome::Completed { metrics, .. } => {
            assert!(
                metrics.duration_ms >= 2000,
                "the child must have been held by the OPEN tool call well past \
                     the 1500 ms bound, got {metrics:?}"
            );
        }
        other => panic!(
            "a child with an outstanding `tool_call_id` must NEVER be reaped, got \
                 {other:?} (a `Failed {{ unresponsive }}` here is the bug: the bound ran \
                 while the child was blocked inside its tool — first suspect: the \
                 announce frame was not OBSERVED within the bound, see the note on \
                 OBSERVATION latency in a_streaming_subagent_outlives_the_dead_bound)",
        ),
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        manager.test_drive_count(),
        0,
        "the settled subagent is torn down"
    );
    assert_eq!(manager.test_session_count(), 1, "the parent survives");
}

/// (ADR 0055 — the salvage) EVERY non-`Settled` drive path carries what
/// the child ACTUALLY produced: the `SubagentCapture`'s partial text, the
/// REAL accumulated usage, and a machine-readable `reason`. Before this,
/// `Failed { error }` held ONLY a string — 29 minutes of findings were
/// thrown away and `finish_subagent` reported `SubagentMetrics::default()`
/// (0 tokens for work that really cost money) on the one channel by which
/// a child's usage reaches the Client.
///
/// Three paths, all at the DRIVE layer (never via `SubagentWait`):
/// - **dead** (`__stream_then_silence__` + a short bound) → `Unresponsive`
/// - **crash** (`__stream_then_crash__`) → `Crashed`
/// - **cancel** (`__stream_then_silence__` + a cancel mid-silence) → `Cancelled`
#[tokio::test]
async fn every_failure_path_carries_the_partial_output_and_real_usage() {
    // ── 1. The Dead bound wins (`Unresponsive`) ────────────────────
    // The bound is well inside the fixture's 10 s silence, and the
    // chunks are NOT inside a tool call, so the silence clock runs.
    let (manager, _crashes, events, sinks) = make_manager(Some(Duration::from_millis(400)));
    let sink_events = register_sink(&sinks, "d1");
    manager
        .attach("d1", &test_env("d1", None))
        .await
        .expect("the parent attach completes");
    dispatch_child_task(&manager, "d1", "__stream_then_silence__");
    let outcome = subagent_result_outcome_after_ack(&events, "d1").await;
    match outcome {
        SubagentOutcome::Failed {
            reason,
            error,
            output,
            metrics,
        } => {
            assert_eq!(
                error, "unresponsive",
                "the **Dead bound**'s outcome text (ADR 0055 — the old \
                     timeout wording told the parent nothing about WHICH \
                     predicate fired)"
            );
            assert_eq!(
                reason,
                SubagentFailureReason::Unresponsive,
                "the **Dead bound** firing is DATA, not something to \
                     string-match out of `error`"
            );
            assert_eq!(
                output, "Finding one. Finding two. Finding three.",
                "the **Dead Subagent**'s partial work reaches the parent"
            );
            assert_eq!(
                (metrics.input_tokens, metrics.output_tokens),
                (120, 34),
                "REAL usage — the fixture's `message_update` `usage` frame \
                     (the bug reported 0/0 for work that cost money)"
            );
            assert!(
                metrics.duration_ms >= 1,
                "the wall clock to the failure, got {metrics:?}"
            );
        }
        other => panic!("expected a salvaged `Failed`, got {other:?}"),
    }
    // The `subagent-closed` payload carries the REAL metrics + the
    // `reason` (the sole channel by which a child's usage reaches the
    // Client), but NOT the `output` (the transcript is already persisted).
    let closed = wait_for_closed(&sink_events).await;
    assert_eq!(closed["status"], "failed");
    assert_eq!(closed["reason"], "unresponsive");
    assert_eq!(closed["metrics"]["inputTokens"], 120);
    assert_eq!(closed["metrics"]["outputTokens"], 34);
    assert!(
        closed.get("output").is_none(),
        "the child's transcript does NOT ride a lifecycle event: {closed}"
    );
    assert_eq!(manager.test_drive_count(), 0, "the dead child is torn down");
    drop(sink_events);
    manager.detach("d1");

    // ── 2. The process crashed (`Crashed`) ─────────────────────────
    let (manager, _crashes, events, _sinks) = make_manager(Some(Duration::from_secs(30)));
    manager
        .attach("s1", &test_env("s1", None))
        .await
        .expect("the parent attach completes");
    dispatch_child_task(&manager, "s1", "__stream_then_crash__");
    let outcome = subagent_result_outcome_after_ack(&events, "s1").await;
    match outcome {
        SubagentOutcome::Failed {
            reason,
            error,
            output,
            metrics,
        } => {
            assert_eq!(
                error, "subagent worker exited unexpectedly (code 137)",
                "the crash still carries the exit code"
            );
            assert_eq!(reason, SubagentFailureReason::Crashed);
            assert_eq!(
                output, "Finding one. Finding two. Finding three.",
                "a crashed child's partial work is not thrown away"
            );
            assert_eq!((metrics.input_tokens, metrics.output_tokens), (120, 34));
        }
        other => panic!("expected a salvaged `Failed` (crash), got {other:?}"),
    }
    assert_eq!(
        manager.test_drive_count(),
        0,
        "the crashed child is torn down"
    );
    manager.detach("s1");

    // ── 3. A cancel mid-silence (`Cancelled`) ──────────────────────
    // A bound far longer than the test: ONLY the cancel may end this one.
    let (manager, _crashes, events, _sinks) = make_manager(Some(Duration::from_secs(30)));
    manager
        .attach("k1", &test_env("k1", None))
        .await
        .expect("the parent attach completes");
    // The `sub1` DISPATCH id — the `__cancel__` frame names that id.
    dispatch_child_task_with_id(&manager, "k1", "__stream_then_silence__", "sub1");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while manager.test_drive_count() < 1 && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(manager.test_drive_count(), 1, "the child is in flight");
    // Let the partial chunks land in the capture, then cancel (the
    // fixture's `SubagentCancel { id: "sub1" }` frame).
    tokio::time::sleep(Duration::from_millis(300)).await;
    manager
        .handle_for("k1")
        .expect("the parent handle is reachable")
        .send_prompt("__cancel__", &[])
        .expect("the cancel prompt encodes");
    let outcome = subagent_result_outcome_after_ack(&events, "k1").await;
    match outcome {
        SubagentOutcome::Failed {
            reason,
            error,
            output,
            metrics,
        } => {
            assert_eq!(error, "cancelled", "the cancel text is unchanged");
            assert_eq!(reason, SubagentFailureReason::Cancelled);
            assert_eq!(
                output, "Finding one. Finding two. Finding three.",
                "a cancelled child's partial work is not thrown away"
            );
            assert_eq!((metrics.input_tokens, metrics.output_tokens), (120, 34));
        }
        other => panic!("expected a salvaged `Failed` (cancel), got {other:?}"),
    }
    assert_eq!(
        manager.test_drive_count(),
        0,
        "the cancelled child is torn down"
    );
    manager.detach("k1");
}

/// (ADR 0055 review, thread 3 — the crash salvage races the pump) A child
/// that writes a BURST of frames and then dies immediately must still arrive
/// at the parent with EVERY chunk and the REAL usage, because the pump
/// delivers `Exited` through the frame `broadcast` — strictly AFTER every
/// frame that preceded it — while `handle.exited()` is a SEPARATE `watch`
/// that the read task publishes as soon as `child.wait()` returns. Watching
/// the watch is what truncated the salvage: the drive reached
/// `failed_with_salvage` while the pump was still mid-queue, and the `Failed`
/// outcome is FROZEN, so the missing findings could never be repaired.
///
/// The stall makes the race DETERMINISTIC rather than merely likely: the pump
/// parks on the child's FIRST frame, the child finishes writing its burst and
/// exits 137 during the park, so the `exited` watch is already set with the
/// whole burst still queued. Only the pump's own exit signal may end the drive
/// here — the bounded `handle.exited()` fallback is the SECOND arm, and if it
/// won (the pre-fix behaviour) the salvage would be truncated.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_crashed_childs_salvage_waits_for_the_pump_to_consume_every_frame() {
    // A bound far longer than the test — only the exit may end this dispatch.
    let gate = Arc::new(StallGate::new());
    let (manager, events, sinks) = make_stalling_manager(
        Duration::from_secs(30),
        // The burst's FIRST frame (the child's first `SinkFrame`) is the
        // parked one — everything after it stays in the ring.
        |evt| matches!(evt, WorkerInboundEvent::SinkFrame { .. }),
        gate.clone(),
    );
    let sink_events = register_sink(&sinks, "b1");
    manager
        .attach("b1", &test_env("b1", None))
        .await
        .expect("the parent attach completes");
    dispatch_child_task(&manager, "b1", "__crash_burst__");
    let outcome = subagent_result_outcome_after_ack(&events, "b1").await;
    match outcome {
        SubagentOutcome::Failed {
            reason,
            error,
            output,
            metrics,
        } => {
            assert_eq!(reason, SubagentFailureReason::Crashed);
            assert_eq!(error, "subagent worker exited unexpectedly (code 137)");
            // EVERY chunk, in order — the truncation this fix removes loses
            // the tail, and the assertion names how much.
            let mut expected = String::new();
            for i in 0..40 {
                expected.push_str(&format!("chunk{i} "));
            }
            assert_eq!(
                output.trim(),
                expected.trim(),
                "the crashed child's COMPLETE output ({} chars salvaged of {} \
                     expected — a shortfall means the drive read the capture \
                     before the pump had consumed the queued frames)",
                output.trim().chars().count(),
                expected.trim().chars().count()
            );
            assert_eq!(
                (metrics.input_tokens, metrics.output_tokens),
                (777, 909),
                "the usage frame the child wrote LAST is in the salvage (a \
                     too-early read reports 0 for work that really cost tokens)"
            );
        }
        other => panic!("expected a salvaged `Failed` (crash), got {other:?}"),
    }
    assert!(
        gate.fired(),
        "the stall engaged — without it this test forced no ordering at all"
    );
    let closed = wait_for_closed(&sink_events).await;
    assert_eq!(closed["reason"], "crashed");
    assert_eq!(closed["metrics"]["outputTokens"], 909);
    assert_eq!(
        manager.test_drive_count(),
        0,
        "the crashed child is torn down"
    );
    manager.detach("b1");
}

/// A parent's `SubagentCancel` frame (the `IpcDispatcher`'s
/// cancel watcher — a parent turn abort) reaches the DRIVE it names:
/// the child is `send_abort`ed, the outcome is the `Cancelled` one,
/// and the child Worker is REAPED. Pre-fix the pump's `match` had no
/// arm for the frame at all — it was dropped — so the drive raced on
/// to the `dead_bound`: a Stop did not stop the subagent (it kept
/// working after the user asked it to), and its Worker process
/// lingered until the 30-minute bound.
#[tokio::test]
async fn a_parent_subagent_cancel_frame_cancels_and_reaps_the_child() {
    // A bound far longer than the test: ONLY the cancel may end this
    // dispatch (a `Race::Dead` outcome is the bug's signature).
    let (manager, _crashes, events, _sinks) = make_manager(Some(Duration::from_secs(30)));
    manager
        .attach("c1", &test_env("c1", None))
        .await
        .expect("the parent attach completes");
    let handle = manager
        .handle_for("c1")
        .expect("the parent handle is reachable");
    // The parent dispatches a SLOW subagent (the fixture's `sub1`
    // dispatch id — the `__cancel__` frame names the same id).
    handle
        .send_prompt("__slow_subagent__", &[])
        .expect("the dispatch prompt encodes");
    // The child is in flight (its `drives` entry has arrived).
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while manager.test_drive_count() < 1 && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        manager.test_drive_count(),
        1,
        "the subagent dispatch is in flight"
    );
    // The parent aborts the turn (the fixture's `__cancel__` emits the
    // `SubagentCancel { id: "sub1" }` frame).
    handle
        .send_prompt("__cancel__", &[])
        .expect("the cancel prompt encodes");

    let got = wait_for_event(&events, "c1", |e| {
            matches!(e, WorkerInboundEvent::SinkFrame { event, .. } if event == "subagent-result-ack")
        })
        .await;
    let outcome = subagent_result_outcome(&events, "c1")
        .unwrap_or_else(|| panic!("the cancel must resolve the dispatch: {got:?}"));
    match outcome {
        SubagentOutcome::Failed { error, reason, .. } => {
            assert_eq!(
                error, "cancelled",
                "the cancel outcome — `unresponsive` here means the frame was dropped"
            );
            assert_eq!(
                reason,
                SubagentFailureReason::Cancelled,
                "the cancel is DATA — a `Unresponsive` here means the \
                     `SubagentCancel` frame was dropped"
            );
        }
        other => panic!("expected `Failed {{ cancelled }}`, got {other:?}"),
    }
    // The UNCONDITIONAL teardown reaps the child (the `drives` entry
    // is gone — no Worker left behind).
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        manager.test_drive_count(),
        0,
        "the cancelled subagent is torn down (no Worker left behind)"
    );
    assert_eq!(manager.test_session_count(), 1, "the parent survives");
}

/// (ADR 0055 — the hole ADR 0040 recorded) A child torn down with an
/// ANSWERED gate leaves a card on screen forever: the child Worker emits NO
/// close frame for a gate it is merely parked on, `router.rs`'s
/// pending-modal cleanup never runs for a child (its `Exited` arm is gated
/// `!is_subagent`, and `cleanup_pending_modals` returns without a `live`
/// entry), and the gate was tracked under the PARENT's delivery id anyway.
/// So `finish_subagent` is the emitter, and the close MUST be keyed to the
/// CHILD id — the Client stored the gate under `payload.sessionId`, which is
/// the child's, so a parent-keyed close is a no-op on the child's slice.
///
/// The teardown here is the CANCEL (a short bound cannot fire: the gate's
/// tool call is outstanding, so the ADR 0055 silence clock is DISARMED).
#[tokio::test]
async fn a_torn_down_child_closes_its_own_outstanding_gates() {
    // A bound far longer than the test — only the cancel may end this.
    let (manager, _crashes, events, sinks) = make_manager(Some(Duration::from_secs(30)));
    let sink_events = register_sink(&sinks, "g1");
    manager
        .attach("g1", &test_env("g1", None))
        .await
        .expect("the parent attach completes");
    // The `sub1` DISPATCH id — the `__cancel__` frame names that id (the
    // cancel is routed by DISPATCH id, so a generated one is unroutable).
    dispatch_child_task_with_id(&manager, "g1", "__permission__", "sub1");
    let child_id = wait_for_child_id(&sink_events).await;

    // The gate is parked (the fixture blocks until it is answered) and the
    // pump has RECORDED it — the router also still sees the frame VERBATIM
    // under the parent's delivery id (the recording is alongside, never
    // instead).
    wait_for_open_gate(&manager, &child_id, "p1").await;
    let delivered = collect_now(&events, "g1");
    let frame = delivered
        .iter()
        .find_map(|(is_sub, e)| match e {
            WorkerInboundEvent::PermissionRequest { id, payload } if *is_sub => {
                Some((id.clone(), payload.clone()))
            }
            _ => None,
        })
        .expect("the router still receives the child's `PermissionRequest`");
    assert_eq!(frame.0, "p1");
    assert_eq!(
        frame.1["sessionId"], child_id,
        "the payload carries the CHILD sessionId (that is the key the \
             Client stored the gate under)"
    );

    // The parent aborts the turn → the child is cancelled and torn down.
    manager
        .handle_for("g1")
        .expect("the parent handle is reachable")
        .send_prompt("__cancel__", &[])
        .expect("the cancel prompt encodes");
    let closed = wait_for_closed(&sink_events).await;
    assert_eq!(closed["status"], "failed");
    assert_eq!(
        closed["reason"], "cancelled",
        "the machine-readable why rides the close payload (the card's \
             short line reads it, never `error`): {closed}"
    );

    let all = sink_events
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    let gates: Vec<Value> = emitted(&sink_events, "interactive-request-close");
    assert_eq!(
        gates.len(),
        1,
        "the child's one unanswered gate is closed exactly once: {all:?}"
    );
    assert_eq!(
        gates[0]["sessionId"], child_id,
        "keyed to the CHILD id — a parent-keyed close is a no-op on the \
             child's slice and the card lives forever"
    );
    assert_eq!(gates[0]["requestId"], "p1");
    // The gate closes precede `subagent-closed` (the teardown drains the
    // gates FIRST). Both are read from one snapshot of the collector.
    let idx = |name: &str| {
        all.iter()
            .position(|(e, _)| e == name)
            .unwrap_or_else(|| panic!("no `{name}` event: {all:?}"))
    };
    assert!(
        idx("interactive-request-close") < idx("subagent-closed"),
        "the gate closes precede the close frame: {all:?}"
    );
    // The `drives` removal runs AFTER the emissions in `finish_subagent`.
    // Poll (rather than sleep a fixed 500 ms like the cancel test above):
    // a child parked on a GATE swallows the reap's `Close` frame in its
    // gate-response read loop, so its reap needs the full 2 s grace +
    // `kill` — a child that is merely slow exits on the first frame.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while manager.test_drive_count() > 0 && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        manager.test_drive_count(),
        0,
        "the cancelled child is torn down"
    );
    manager.detach("g1");
}

/// (ADR 0055 review, thread a — the RAW id contract, end to end) A child
/// torn down while parked on the sudo sub-prompts closes BOTH cards by their
/// RAW `requestId`s (`"{tool_call_id}:confirm"` / `":password"`), keyed to the
/// CHILD session. The Client stored each card under exactly that derived id
/// (`sudo_run_flow` emits `requestId: "{tc}:confirm"` / `":password"`;
/// `removeRequest` / `removePrompt` in `src/store/interactive.ts` filter on an
/// EXACT `requestId`), so the pre-fix stripping recorded `t2` — a close that
/// matched NOTHING, leaving both sudo dialogs on screen forever after a reap.
#[tokio::test]
async fn a_torn_down_child_closes_the_raw_sudo_card_ids() {
    let (manager, _crashes, _events, sinks) = make_manager(Some(Duration::from_secs(30)));
    let sink_events = register_sink(&sinks, "s1");
    manager
        .attach("s1", &test_env("s1", None))
        .await
        .expect("the parent attach completes");
    dispatch_child_task_with_id(&manager, "s1", "__sudo__", "sub1");
    let child_id = wait_for_child_id(&sink_events).await;
    // BOTH raw ids recorded (the pump records the frame `id` verbatim).
    wait_for_open_gate(&manager, &child_id, "t2:confirm").await;
    wait_for_open_gate(&manager, &child_id, "t2:password").await;

    // Teardown: the parent aborts the turn → the child is cancelled.
    manager
        .handle_for("s1")
        .expect("the parent handle is reachable")
        .send_prompt("__cancel__", &[])
        .expect("the cancel prompt encodes");
    let closed = wait_for_closed(&sink_events).await;
    assert_eq!(closed["status"], "failed");

    let gates = emitted(&sink_events, "interactive-request-close");
    let mut ids: Vec<String> = gates
        .iter()
        .map(|p| p["requestId"].as_str().unwrap_or_default().to_string())
        .collect();
    ids.sort();
    assert_eq!(
        ids,
        vec!["t2:confirm".to_string(), "t2:password".to_string()],
        "BOTH sudo cards are closed by their RAW derived ids — one record per \
             card, since the Client filed two cards under two ids: {gates:?}"
    );
    for payload in &gates {
        assert_eq!(
            payload["sessionId"], child_id,
            "keyed to the CHILD id (where the Client stored the card): {payload}"
        );
    }
    manager.detach("s1");
}

/// (ADR 0055 review, thread b — the ordering hole) A gate whose TOOL closed
/// without an answer is STILL closed at teardown. This test FAILS on the old
/// code, which removed `open_gates` entries on `tool_execution_end`: on Stop
/// the child's permission gate resolves `Cancelled`, the loop FABRICATES a
/// "permission denied" tool result, and that `tool_execution_end` erased the
/// record — so whether the user's dialog leaked was decided by a race between
/// the pump arm and `finish_subagent`'s snapshot. "Tool closed" ≠ "answered".
///
/// The order is FORCED through the pump's own feed (the same
/// `note_liveness_event` the pump runs), and the teardown is driven directly,
/// so no scheduler interleaving can hide the regression.
#[tokio::test]
async fn a_gate_whose_tool_closed_without_an_answer_is_still_closed() {
    let (manager, _crashes, _events, sinks) = make_manager(Some(Duration::from_secs(30)));
    let sink_events = register_sink(&sinks, "cancel-parent");
    seed_drive(&manager, "cancel-child");
    // Record the gate, then let the pump see the FABRICATED tool close for
    // the same id (the cancel path's "permission denied" result).
    feed_capture(&manager.state, "cancel-child", |_c, liveness| {
        note_liveness_gate(liveness, "p9");
        false
    });
    let end = tool_end("p9");
    feed_capture(&manager.state, "cancel-child", |capture, liveness| {
        note_liveness_event(liveness, &end);
        capture.observe_event(&end);
        false
    });

    // Teardown runs THROUGH the real emitter, with the drive still in place.
    let wire = SubagentDispatchWire {
        id: "live-dispatch".to_string(),
        parent_session_id: "cancel-parent".to_string(),
        parent_cwd: "/tmp/space".to_string(),
        parent_enabled_tools: vec!["bash".to_string()],
        agent_name: "tester".to_string(),
        name_resolution: AgentNameResolution::Matched,
        launch: crate::subagent::LaunchConfig::default(),
        task: "the parked task".to_string(),
        model_key: "fake/m1".to_string(),
    };
    finish_subagent(
        &manager.state,
        "cancel-child",
        "cancel-parent",
        &wire,
        SubagentOutcome::Failed {
            reason: SubagentFailureReason::Cancelled,
            error: "cancelled".to_string(),
            output: String::new(),
            metrics: Default::default(),
        },
        &SubagentOutcomeSink::Requester,
    )
    .await;

    let gates = emitted(&sink_events, "interactive-request-close");
    assert_eq!(
        gates.len(),
        1,
        "the unanswered gate survives its own tool close and is closed: {gates:?}"
    );
    assert_eq!(gates[0]["requestId"], "p9");
    assert_eq!(gates[0]["sessionId"], "cancel-child");
}

/// (ADR 0055 review) The ANSWERED half: an answer relayed through the
/// Supervisor retires the record (`note_gate_answered`), so teardown emits NO
/// close for a card the user already answered. The pre-fix contract — "no
/// close because the tool close cleared it" — was UNSOUND: it inferred the
/// user's answer from a tool boundary that a CANCELLED gate also produces, so
/// the same logic silently un-closed unanswered cards. Clearing now happens at
/// the true answer moment; and a duplicate close would in any case be a
/// proven no-op (the Client's listener calls both stores' exact-id `remove`
/// fns, which filter — removing an absent id changes nothing).
#[tokio::test]
async fn an_answered_gates_card_is_not_closed_again_at_teardown() {
    let (manager, _crashes, _events, sinks) = make_manager(Some(Duration::from_secs(30)));
    let sink_events = register_sink(&sinks, "g2");
    manager
        .attach("g2", &test_env("g2", None))
        .await
        .expect("the parent attach completes");
    dispatch_child_task_with_id(&manager, "g2", "__permission__", "sub1");
    let child_id = wait_for_child_id(&sink_events).await;
    wait_for_open_gate(&manager, &child_id, "p1").await;

    // The user ANSWERS (the response routes to the CHILD's handle —
    // `handle_for` resolves the `drives` map's entry).
    manager
        .handle_for(&child_id)
        .expect("the child handle is reachable")
        .send_permission_response(
            "p1",
            &fulcrum_harness_coding::permission::PermissionOutcome::Selected {
                option_id: "allow".to_string(),
                value: None,
            },
        )
        .expect("the permission response encodes");
    // The CHILD-side half of the answer relay — what
    // `SessionManager::respond_permission` does next to the relay above.
    manager.note_gate_answered(&child_id, "p1");

    // The child then closes the tool call and settles → `Completed`.
    let closed = wait_for_closed(&sink_events).await;
    assert_eq!(
        closed["status"], "completed",
        "the answered child settles: {closed}"
    );
    assert!(
        closed.get("reason").is_none(),
        "a `Completed` payload carries NO failure reason: {closed}"
    );
    assert_eq!(
        emitted(&sink_events, "interactive-request-close"),
        Vec::<Value>::new(),
        "the ANSWERED gate is absent at teardown — nothing may retract a \
             card the user already answered"
    );
    manager.detach("g2");
}

// ── issue #12: teardown closes the child's OPEN tool rows ────────────────────

/// The `session-update` frames the PARENT's sink received (the live half of a
/// teardown close — the same channel the Worker's own `EmitPipeline::run`
/// emits on, and the only one the Client's `session-update` listener reads).
fn session_updates(sink_events: &SinkEvents) -> Vec<Value> {
    emitted(sink_events, "session-update")
        .into_iter()
        .map(|payload| payload["update"].clone())
        .collect()
}

/// The tool-call closes among them, keyed by `toolCallId` (one entry per
/// emitted close, so a duplicate shows up as a second element).
fn closed_tool_rows(sink_events: &SinkEvents) -> Vec<Value> {
    session_updates(sink_events)
        .into_iter()
        .filter(|u| u["sessionUpdate"] == "tool_call_update")
        .collect()
}

/// The CHILD-keyed display rows the teardown handed the persister through
/// `hooks.on_event` — the DURABLE half (the live `session-update` above dies
/// with the socket). `(the on_event envelope's id, is_subagent, the frame's
/// own session_id, the rows)`.
fn persisted_display_frames(events: &EventLog) -> Vec<(String, bool, String, Vec<Value>)> {
    let mut out = Vec::new();
    for (id, is_sub, evt) in events
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .cloned()
        .collect::<Vec<_>>()
    {
        if let WorkerInboundEvent::Store(crate::worker_types::StoreFrame::Display {
            session_id,
            rows,
        }) = evt
        {
            out.push((
                id,
                is_sub,
                session_id,
                rows.iter()
                    .map(|r| {
                        serde_json::json!({
                            "kind": r.kind,
                            "messageKey": r.message_key,
                            "payload": r.payload_json,
                        })
                    })
                    .collect(),
            ));
        }
    }
    out
}

/// The drive's CURRENT in-flight tool-call ids (sorted) — the set
/// `finish_subagent` drains at teardown, read through the pump's own `watch`.
fn in_flight_view(manager: &WorkerManager, child_id: &str) -> Vec<String> {
    let drives = manager
        .state
        .drives
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let mut ids: Vec<String> = drives
        .get(child_id)
        .expect("the drive is in flight")
        .liveness_tx
        .borrow()
        .in_flight
        .keys()
        .cloned()
        .collect();
    ids.sort();
    ids
}

/// The retained VALUE beside one in-flight id (`(tool_name, args)`) — what the
/// announce carried and what the teardown close re-emits. `None` when the id is
/// not open. The read the id-only view cannot make, and the only way to see
/// whether a re-announce replaced the pair or left the first one in place.
fn open_tool_call_view(
    manager: &WorkerManager,
    child_id: &str,
    tool_call_id: &str,
) -> Option<(String, Value)> {
    let drives = manager
        .state
        .drives
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    // The `watch::Ref` temporary must NOT outlive the `drives` guard (E0597) —
    // bind the projection so the borrow dies inside the statement.
    let view = drives
        .get(child_id)
        .expect("the drive is in flight")
        .liveness_tx
        .borrow()
        .in_flight
        .get(tool_call_id)
        .map(|open| (open.tool_name.clone(), open.args.clone()));
    view
}

/// A canned `tool_execution_start` carrying an EXPLICIT name + args (the
/// `tool_start` helper hardcodes both, which is right for the boundary tests
/// and wrong for the ones that must tell two announces apart).
fn tool_start_with(
    tool_call_id: &str,
    tool_name: &str,
    args: Value,
) -> fulcrum_harness_core::events::RpcEvent {
    fulcrum_harness_core::events::RpcEvent::tool_execution_start {
        tool_call_id: tool_call_id.to_string(),
        tool_name: tool_name.to_string(),
        args,
    }
}

/// Bounded-wait until the pump has RECORDED `tool_call_id` as an outstanding
/// tool call (the same race `wait_for_open_gate` closes for a gate: without
/// this, the teardown can win the race against the recording and the test
/// becomes flaky rather than false).
async fn wait_for_in_flight(manager: &WorkerManager, child_id: &str, tool_call_id: &str) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        if in_flight_view(manager, child_id)
            .iter()
            .any(|id| id == tool_call_id)
        {
            return;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("the pump never recorded `{tool_call_id}` as an open tool call");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The teardown of a drive seeded directly (no Worker process — `handle` is
/// `None`, so `finish_subagent` skips the reap and there is nothing to leak).
async fn tear_down_seeded_drive(manager: &WorkerManager, child_id: &str, parent_id: &str) {
    finish_subagent(
        &manager.state,
        child_id,
        parent_id,
        &SubagentDispatchWire {
            id: "live-dispatch".to_string(),
            parent_session_id: parent_id.to_string(),
            parent_cwd: "/tmp/space".to_string(),
            parent_enabled_tools: vec!["bash".to_string()],
            agent_name: "tester".to_string(),
            name_resolution: AgentNameResolution::Matched,
            launch: crate::subagent::LaunchConfig::default(),
            task: "the wedged task".to_string(),
            model_key: "fake/m1".to_string(),
        },
        SubagentOutcome::Failed {
            reason: SubagentFailureReason::Cancelled,
            error: "cancelled".to_string(),
            output: String::new(),
            metrics: Default::default(),
        },
        &SubagentOutcomeSink::Requester,
    )
    .await;
}

/// (issue #12) A child torn down with an OPEN tool row gets that row closed,
/// keyed to the CHILD, with a payload that still carries the tool NAME and
/// ARGS.
///
/// The mirror of `a_torn_down_child_closes_its_own_outstanding_gates`, for the
/// set that file never read: `finish_subagent` drained `open_gates` and
/// ignored `in_flight`, so a row the child never closed — a Worker that died
/// mid-tool, a `Lagged` drop of the `tool_execution_end` off the 256-slot
/// broadcast, a child the reaper caught inside a tool — stayed
/// `in_progress` forever, in the live UI and in the persisted display table.
///
/// The anti-erase assertion is the point of this test, not an incidental one:
/// `Store::persist_display` is a WHOLESALE overwrite
/// (`ON CONFLICT … DO UPDATE SET payload_json = excluded.payload_json`), so a
/// close carrying only `{toolCallId, status}` does not leave the row spinning,
/// it REPLACES the row and deletes its `title` and `rawInput` — the card would
/// render as an id with no name and no arguments. That is why `in_flight`
/// retains the `tool_name` / `args` the announce carried rather than just the
/// id, and why the row is built through `compute_display_rows`.
///
/// The teardown here is the CANCEL of a child parked inside a tool (the
/// `__in_tool__` fixture holds its announce open for 3 s, so the ADR 0055
/// silence clock is DISARMED and only the cancel can end the drive) — the
/// frames arrive over the REAL IPC wire, so the retained name + args are the
/// ones the child actually sent.
#[tokio::test]
async fn a_torn_down_child_closes_its_own_open_tool_rows() {
    let (manager, _crashes, events, sinks) = make_manager(Some(Duration::from_secs(30)));
    let sink_events = register_sink(&sinks, "t1-parent");
    manager
        .attach("t1-parent", &test_env("t1-parent", None))
        .await
        .expect("the parent attach completes");
    dispatch_child_task_with_id(&manager, "t1-parent", "__in_tool__", "sub1");
    let child_id = wait_for_child_id(&sink_events).await;
    // The announce reached the pump and the id is OUTSTANDING (the vacuity
    // witness: without it this test would assert on a child that never opened
    // a row and prove nothing).
    wait_for_in_flight(&manager, &child_id, "t1").await;
    assert_eq!(
        in_flight_view(&manager, &child_id),
        vec!["t1".to_string()],
        "the child is inside an UNCLOSED tool call at teardown time"
    );

    // The parent aborts the turn → the child is cancelled and torn down.
    manager
        .handle_for("t1-parent")
        .expect("the parent handle is reachable")
        .send_prompt("__cancel__", &[])
        .expect("the cancel prompt encodes");
    let closed = wait_for_closed(&sink_events).await;
    assert_eq!(closed["status"], "failed");
    assert_eq!(
        closed["reason"], "cancelled",
        "the machine-readable why rides the close payload (the card's \
             short line reads it, never `error`) — the same assertion the gate \
             precedent `a_torn_down_child_closes_its_own_outstanding_gates` \
             makes: {closed}"
    );

    // (1) The LIVE close — an open card must stop spinning without a reload.
    let rows = closed_tool_rows(&sink_events);
    assert_eq!(
        rows.len(),
        1,
        "the child's one open tool row is closed exactly once: {:?}",
        session_updates(&sink_events)
    );
    assert_eq!(rows[0]["toolCallId"], "t1");
    assert_eq!(
        rows[0]["status"], "failed",
        "a row that never completed settles FAILED — `mapStatus` in \
             `lib/transcript/reducer.ts` has exactly one terminal non-success \
             spelling, and `finalizeSessionMessages` uses it for the same case"
    );
    // THE ANTI-ERASE ASSERTION: the title and the args SURVIVE the close.
    assert_eq!(
        rows[0]["title"], "bash",
        "the close carries the tool NAME the announce carried (the store \
             overwrites the whole payload, so a close without a title erases it)"
    );
    assert_eq!(
        rows[0]["rawInput"],
        serde_json::json!({ "command": "sleep 3" }),
        "and the ARGS the announce carried, for the same reason: {rows:?}"
    );
    // The honest terminal output: the tool did not fail, the child was torn
    // down, and the row says so where the failure tooltip reads.
    assert_eq!(
        rows[0]["rawOutput"]["isError"], true,
        "a row closed by teardown is an error row, not a success: {rows:?}"
    );
    let output_text = rows[0]["rawOutput"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default();
    assert!(
        output_text.contains("torn down"),
        "the row says what actually happened (the child was torn down), not \
             that the tool failed: {output_text:?}"
    );

    // (2) The DURABLE close — the live frame dies with the socket; the row
    // only survives a reload if it reaches the display table.
    let persisted = persisted_display_frames(&events);
    assert_eq!(
        persisted.len(),
        1,
        "the close is routed to the persister exactly once: {persisted:?}"
    );
    let (envelope_id, is_sub, frame_sid, frame_rows) = &persisted[0];
    assert_eq!(
        frame_sid, &child_id,
        "the `StoreFrame::Display` carries the CHILD's own id — that is the id \
             `TranscriptPersister::apply` re-derives from INSIDE the frame and \
             therefore the id the display row is written under"
    );
    assert_eq!(
        envelope_id, &child_id,
        "and it is delivered under the CHILD id too — which decides only which \
             sockets see it (the relay filter reads the envelope), not where the \
             row lands; see `finish_subagent`'s durable-half comment"
    );
    assert!(
        *is_sub,
        "with the subagent flag, so the persister ensures the CHILD's ephemeral row"
    );
    assert_eq!(
        frame_rows[0]["kind"], "tool-call",
        "the row is the tool-call kind the row already had (a different kind \
             is a DIFFERENT upsert key and would leave the spinning row in place)"
    );
    assert_eq!(frame_rows[0]["messageKey"], "t1");
    let payload = &frame_rows[0]["payload"];
    assert_eq!(
        payload["title"], "bash",
        "the PERSISTED payload carries the title — this is the payload the \
             wholesale overwrite writes, so this is where erasure happens or \
             does not happen: {payload}"
    );
    assert_eq!(
        payload["rawInput"],
        serde_json::json!({ "command": "sleep 3" }),
        "and the args: {payload}"
    );
    assert_eq!(payload["status"], "failed");

    // The closes precede `subagent-closed` (the teardown drains BEFORE the
    // lifecycle frame, exactly as the gate path does).
    let all = sink_events
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    let idx = |name: &str| {
        all.iter()
            .position(|(e, _)| e == name)
            .unwrap_or_else(|| panic!("no `{name}` event: {all:?}"))
    };
    assert!(
        idx("session-update") < idx("subagent-closed"),
        "the row closes precede the close frame: {all:?}"
    );

    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while manager.test_drive_count() > 0 && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(manager.test_drive_count(), 0, "torn down");
    manager.detach("t1-parent");
}

/// (issue #12 — the idempotency half) A row the child closed itself is NOT
/// closed again at teardown. The pump removes the id on `tool_execution_end`,
/// so teardown drains only what is STILL open; a teardown that closed every id
/// it had ever seen would rewrite completed rows with a "torn down" output and
/// destroy the tool's real result (the same wholesale overwrite, now eating
/// successes).
#[tokio::test]
async fn a_tool_row_the_child_closed_itself_is_not_closed_again_at_teardown() {
    let (manager, _crashes, events, sinks) = make_manager(Some(Duration::from_secs(30)));
    let sink_events = register_sink(&sinks, "row-parent");
    seed_drive(&manager, "row-child");
    // The teardown removes the `drives` entry, so a post-teardown read of the
    // liveness value needs its OWN handle on the channel — the same
    // `SubagentLiveness` the drive's dead-bound guard reads, not a copy.
    let liveness_tx = {
        let drives = manager
            .state
            .drives
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        drives
            .get("row-child")
            .expect("the drive is seeded")
            .liveness_tx
            .clone()
    };

    // TWO announces (the batch announces every call before running any).
    for id in ["t-open", "t-closed"] {
        let start = tool_start(id);
        feed_capture(&manager.state, "row-child", |capture, liveness| {
            note_liveness_event(liveness, &start);
            capture.observe_event(&start);
            false
        });
    }
    // The vacuity witness: BOTH ids really are outstanding.
    assert_eq!(
        in_flight_view(&manager, "row-child"),
        vec!["t-closed".to_string(), "t-open".to_string()],
        "the setup put BOTH rows in `in_flight` — without this the absence \
             below would prove nothing"
    );

    // The child closes ONE of its rows properly (its real result arrives).
    let end = tool_end("t-closed");
    feed_capture(&manager.state, "row-child", |capture, liveness| {
        note_liveness_event(liveness, &end);
        capture.observe_event(&end);
        false
    });
    assert_eq!(
        in_flight_view(&manager, "row-child"),
        vec!["t-open".to_string()],
        "a `tool_execution_end` retires its own row (the removal is \
             idempotent by design, ADR 0048)"
    );

    tear_down_seeded_drive(&manager, "row-child", "row-parent").await;

    let rows = closed_tool_rows(&sink_events);
    assert_eq!(
        rows.len(),
        1,
        "ONLY the still-open row is closed — the one the child closed itself \
             already carries its real `rawOutput` and must not be overwritten: {rows:?}"
    );
    assert_eq!(rows[0]["toolCallId"], "t-open");

    // THE DURABLE HALF (the brief's Finding 7): the live half above proves the
    // card stops spinning; this proves the PERSISTED row of the child-closed
    // call is not rewritten. One frame, and it carries ONLY the still-open row
    // — a second row here would be a wholesale overwrite eating the real
    // `rawOutput` the child already wrote.
    let persisted = persisted_display_frames(&events);
    assert_eq!(
        persisted.len(),
        1,
        "the close is handed to the persister exactly once: {persisted:?}"
    );
    let (envelope_id, is_sub, frame_sid, frame_rows) = &persisted[0];
    assert_eq!(
        (envelope_id.as_str(), frame_sid.as_str(), *is_sub),
        ("row-child", "row-child", true),
        "child-keyed, with the subagent flag: {persisted:?}"
    );
    let keys: Vec<&str> = frame_rows
        .iter()
        .map(|r| r["messageKey"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        keys,
        vec!["t-open"],
        "the DURABLE frame carries ONLY the still-open row — `t-closed` already \
             owns a real result and the upsert overwrites whole payloads, so a \
             second row here would destroy it: {frame_rows:?}"
    );
    assert_eq!(
        frame_rows[0]["payload"]["toolCallId"], "t-open",
        "and it is the right row: {frame_rows:?}"
    );

    assert!(
        liveness_tx.borrow().in_flight.is_empty(),
        "`finish_subagent` DRAINS `in_flight`, it does not merely read it. \
             Nothing in THIS build reads the value after this point — the only \
             reader it has ever had is this drive's own dead-bound guard \
             (`if !in_flight`), and that race loop has already broken before the \
             teardown runs — so the clear is for SELF-CONSISTENCY (a set whose \
             contents claim work is outstanding when none is), not because a \
             guard depends on it: {:?}",
        liveness_tx.borrow().in_flight.keys().collect::<Vec<_>>()
    );
}

/// (issue #12 — the keying half) Every frame a teardown close emits names the
/// CHILD, never the parent. Which id matters differs per half, and the two are
/// not the same claim: for the LIVE frame it is the PAYLOAD's `sessionId` the
/// Client dispatches on, so a parent-keyed payload edits nothing on the child's
/// slice and the card spins forever; for the DURABLE frame it is the frame's
/// OWN internal `session_id`, which is what the persister writes the row under.
/// The envelope id of the durable frame is a third thing again (it decides only
/// which sockets see it) and is asserted child-keyed here as well.
#[tokio::test]
async fn an_open_tool_row_close_is_keyed_to_the_child_and_never_the_parent() {
    let parent = "key-parent";
    let child = "key-child";
    let (manager, _crashes, events, sinks) = make_manager(Some(Duration::from_secs(30)));
    let sink_events = register_sink(&sinks, parent);
    seed_drive(&manager, child);
    let start = tool_start("t9");
    feed_capture(&manager.state, child, |capture, liveness| {
        note_liveness_event(liveness, &start);
        capture.observe_event(&start);
        false
    });
    // The vacuity witness.
    assert_eq!(
        in_flight_view(&manager, child),
        vec!["t9".to_string()],
        "the child has an open row before the teardown"
    );

    tear_down_seeded_drive(&manager, child, parent).await;

    // The live frame: emitted on the PARENT's sink (that is the sink a client
    // is watching) but carrying the CHILD's `sessionId` in its payload — which
    // is the field the Client's `session-update` listener dispatches on.
    let live = closed_tool_rows(&sink_events);
    assert_eq!(live.len(), 1, "the open row is closed: {live:?}");
    let live_payloads = emitted(&sink_events, "session-update");
    assert_eq!(
        live_payloads[0]["sessionId"], child,
        "the LIVE frame names the child (the Client keys the card list by the \
             payload's `sessionId`, so a parent-keyed update edits nothing): {live_payloads:?}"
    );

    // The durable frame: the child's id in BOTH places a consumer can read.
    let persisted = persisted_display_frames(&events);
    assert_eq!(persisted.len(), 1, "one display frame: {persisted:?}");
    for (envelope_id, _, frame_sid, _) in &persisted {
        assert_eq!(
            (envelope_id.as_str(), frame_sid.as_str()),
            (child, child),
            "the frame's OWN session id is what `TranscriptPersister::apply` \
             writes, so it must be the child's (the envelope id only decides \
             which sockets see the frame — see `finish_subagent`'s durable-half \
             comment for the split)"
        );
        assert_ne!(frame_sid, parent, "and specifically not the parent's id");
    }
}

/// (issue #12 — the MULTI-ROW half, Finding 3) Three behaviours of the teardown
/// close are invisible to every other test here, because each of them has at
/// most ONE open row at teardown (`a_tool_row_the_child_closed_itself_…` seeds
/// two ids but CLOSES one itself, so the close it observes is a one-row close):
///
/// * the `sort_by` on the snapshot, which is what makes the emission order
///   deterministic — a `HashMap` iterates in unstable order, and the wire order
///   is observable (this is the same reason the gate path sorts);
/// * the live-emission loop firing ONCE PER open row rather than once in total;
/// * ONE `StoreFrame::Display` carrying N rows, built by running EACH update
///   through `compute_display_rows` against the SAME `tool_call_state`
///   accumulator.
///
/// What the per-row title/args assertion DOES catch, measured: an id paired with
/// the WRONG retained pair (rotate `open_rows` so each id takes its neighbour's
/// name + args — the real cross-talk shape, and it reddens here). What it does
/// NOT catch, and the review brief expected it to: giving each update its OWN
/// fresh `tool_call_state` instead of one shared map. That mutation is
/// BEHAVIOURALLY INERT for distinct ids and this test passes over it, because
/// every id is new to the map either way, so `is_new` is `true` and the entry
/// merged into is EMPTY — exactly the fresh-state consequence
/// `torn_down_tool_rows`'s own doc names. The sharing only matters if two
/// updates ever share an id, which this batch never produces.
///
/// FIVE ids, inserted in REVERSE sorted order, not two. The review brief asked
/// for two, and two cannot do the job the brief asks of it: with two keys, a
/// `HashMap`'s random per-process hasher lands on sorted order about HALF the
/// time (measured on this branch — dropping the `sort_by` reddened this test in
/// 3 of 6 runs), so an unsorted implementation would pass the test as often as
/// it failed it. Five keys put the accidental-pass rate at 1/5! ≈ 0.8%, and
/// reverse insertion order still makes an insertion-ordered implementation fail
/// EVERY time (sorted order is then the exact reverse of what it emits).
#[tokio::test]
async fn several_open_rows_at_teardown_close_in_sorted_order_with_their_own_payloads() {
    let parent = "many-parent";
    let child = "many-child";
    let (manager, _crashes, events, sinks) = make_manager(Some(Duration::from_secs(30)));
    let sink_events = register_sink(&sinks, parent);
    seed_drive(&manager, child);

    // FIVE announces, INSERTED in reverse sorted order, each with a DISTINCT
    // name and DISTINCT args — so a payload that migrates between rows is
    // visible rather than merely possible.
    let batch: [(&str, &str, Value); 5] = [
        (
            "echo-call",
            "grep",
            serde_json::json!({ "pattern": "five", "path": "/tmp/e" }),
        ),
        (
            "delta-call",
            "edit",
            serde_json::json!({ "path": "/tmp/d", "old_text": "x" }),
        ),
        (
            "charlie-call",
            "ls",
            serde_json::json!({ "path": "/tmp/c" }),
        ),
        (
            "bravo-call",
            "read",
            serde_json::json!({ "path": "/tmp/b", "limit": 7 }),
        ),
        (
            "alpha-call",
            "write",
            serde_json::json!({ "path": "/tmp/a", "content": "z" }),
        ),
    ];
    let sorted: Vec<&str> = {
        let mut v: Vec<&str> = batch.iter().map(|(id, _, _)| *id).collect();
        v.sort();
        v
    };
    for (id, name, args) in batch {
        let start = tool_start_with(id, name, args);
        feed_capture(&manager.state, child, |capture, liveness| {
            note_liveness_event(liveness, &start);
            capture.observe_event(&start);
            false
        });
    }
    // The vacuity witness (the house pattern): ALL FIVE ids really are open
    // before the teardown, so the counts asserted below cannot come from a
    // setup that never opened them.
    assert_eq!(
        in_flight_view(&manager, child),
        sorted
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<String>>(),
        "the setup left ALL FIVE rows open at teardown time — without this the \
             counts below prove nothing"
    );
    // The insertion order really is the reverse of the sorted order (the
    // witness that makes the order assertion below non-vacuous).
    assert_eq!(
        sorted.first().copied().unwrap_or_default(),
        "alpha-call",
        "the setup's LAST announce sorts FIRST — if this ever stops being true \
             the order assertion below proves nothing: {sorted:?}"
    );

    tear_down_seeded_drive(&manager, child, parent).await;

    // (1) The LIVE half: FIVE frames, one per open row, IN SORTED ID ORDER.
    let rows = closed_tool_rows(&sink_events);
    assert_eq!(
        rows.len(),
        5,
        "the live loop fires ONCE PER open row (fewer frames here means the \
             loop emits once and four cards spin forever): {rows:?}"
    );
    let live_ids: Vec<&str> = rows
        .iter()
        .map(|r| r["toolCallId"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        live_ids, sorted,
        "emission order is SORTED, not insertion order (`echo-call` was \
             announced FIRST and sorts LAST) and not `HashMap` order — without \
             the `sort_by` on the snapshot this is whatever the per-process \
             hasher decided: {live_ids:?}"
    );

    // (2) Each row keeps ITS OWN title and args, checked for EVERY row rather
    //     than by sampling. This is the accumulator-cross-talk witness: the
    //     durable rows are built by feeding all five updates through
    //     `compute_display_rows` with ONE shared `tool_call_state`, so a merge
    //     keyed on the wrong id lands here as one row wearing another's title.
    let want_title = |id: &str| -> &'static str {
        match id {
            "echo-call" => "grep",
            "delta-call" => "edit",
            "charlie-call" => "ls",
            "bravo-call" => "read",
            _ => "write",
        }
    };
    let want_args = |id: &str| -> Value {
        match id {
            "echo-call" => serde_json::json!({ "pattern": "five", "path": "/tmp/e" }),
            "delta-call" => serde_json::json!({ "path": "/tmp/d", "old_text": "x" }),
            "charlie-call" => serde_json::json!({ "path": "/tmp/c" }),
            "bravo-call" => serde_json::json!({ "path": "/tmp/b", "limit": 7 }),
            _ => serde_json::json!({ "path": "/tmp/a", "content": "z" }),
        }
    };
    for row in &rows {
        let id = row["toolCallId"].as_str().unwrap_or_default();
        assert_eq!(
            row["title"],
            want_title(id),
            "`{id}` carries the NAME its own announce carried, not a sibling's \
             (shared-accumulator cross-talk): {row}"
        );
        assert_eq!(
            row["rawInput"],
            want_args(id),
            "`{id}` carries ITS OWN args: {row}"
        );
        assert_eq!(row["status"], "failed", "`{id}` settles terminal: {row}");
    }

    // (3) The DURABLE half: ONE frame, FIVE rows, five distinct keys,
    //     child-keyed.
    let persisted = persisted_display_frames(&events);
    assert_eq!(
        persisted.len(),
        1,
        "ALL FIVE rows ride a SINGLE `StoreFrame::Display` (N frames would mean \
             the batch is emitted per row, which the pump's own upsert shape \
             does not do): {persisted:?}"
    );
    let (envelope_id, is_sub, frame_sid, frame_rows) = &persisted[0];
    assert_eq!(
        (envelope_id.as_str(), frame_sid.as_str(), *is_sub),
        (child, child, true),
        "child-keyed on both ids and carrying the subagent flag: {persisted:?}"
    );
    assert_eq!(
        frame_rows.len(),
        5,
        "the single frame carries ALL FIVE rows: {frame_rows:?}"
    );
    let keys: Vec<&str> = frame_rows
        .iter()
        .map(|r| r["messageKey"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        keys, sorted,
        "five DISTINCT `message_key`s in the same sorted order (a repeated key \
             would collapse two rows into one on the upsert and leave a card \
             spinning): {frame_rows:?}"
    );
    for row in frame_rows {
        let id = row["messageKey"].as_str().unwrap_or_default();
        assert_eq!(
            row["kind"], "tool-call",
            "the kind the row already had — a different kind is a different \
                 upsert key: {row}"
        );
        assert_eq!(
            row["payload"]["toolCallId"], id,
            "the PERSISTED payload names the row it is keyed under (a payload \
                 that migrated between rows fails here): {row}"
        );
        assert_eq!(
            row["payload"]["title"],
            want_title(id),
            "and the PERSISTED payload carries the right title: {row}"
        );
        assert_eq!(
            row["payload"]["rawInput"],
            want_args(id),
            "and the right args: {row}"
        );
        assert_eq!(row["payload"]["status"], "failed", "{row}");
    }
}

/// (issue #12 — the retained-value half, Finding 7) `note_liveness_event`
/// documents that on a RE-ANNOUNCE of an id already open the LATEST name+args
/// pair wins (`normalize` treats a `tool_execution_start` for an announced id as
/// an UPDATE, and `merge_json` applies the same rule to the row). Until now
/// nothing pinned it, and the claim is load-bearing for the teardown close: the
/// row it writes re-emits the RETAINED pair, so a first-one-wins `entry` API
/// here would silently persist the STALE name and args.
#[test]
fn a_re_announced_tool_call_keeps_the_latest_name_and_args() {
    let (manager, _crashes, _events, _sinks) = make_manager(Some(Duration::from_secs(30)));
    seed_drive(&manager, "re-child");

    let first = tool_start_with("t-re", "bash", serde_json::json!({ "command": "ls" }));
    feed_capture(&manager.state, "re-child", |capture, liveness| {
        note_liveness_event(liveness, &first);
        capture.observe_event(&first);
        false
    });
    assert_eq!(
        open_tool_call_view(&manager, "re-child", "t-re"),
        Some(("bash".to_string(), serde_json::json!({ "command": "ls" }))),
        "the first announce's pair is retained"
    );

    // The re-announce: a DIFFERENT name AND different args for the SAME id.
    let second = tool_start_with(
        "t-re",
        "write",
        serde_json::json!({ "path": "/tmp/second" }),
    );
    feed_capture(&manager.state, "re-child", |capture, liveness| {
        note_liveness_event(liveness, &second);
        capture.observe_event(&second);
        false
    });
    assert_eq!(
        open_tool_call_view(&manager, "re-child", "t-re"),
        Some((
            "write".to_string(),
            serde_json::json!({ "path": "/tmp/second" })
        )),
        "the LATEST pair wins on a re-announce (a first-one-wins insert would \
             leave `bash` here, and the teardown would then persist a row whose \
             title and input describe a call that no longer exists)"
    );
    // Still ONE open row — the re-announce updates, it does not double-count.
    assert_eq!(
        in_flight_view(&manager, "re-child"),
        vec!["t-re".to_string()],
        "one id, one entry (the set stays keyed, so a re-announce cannot \
             inflate what the dead-bound guard reads)"
    );
}

/// The `subagent-session-started` + `subagent-closed` UI lifecycle
/// events fire on the PARENT session's sink (the `subagent.rs:635`
/// / `721/743` payload shapes — the `metrics` populated from the
/// subagent's event stream + the wall clock; `subagent-closed` on
/// EVERY exit path).
#[tokio::test]
async fn the_subagent_ui_lifecycle_events_fire_on_the_parent_sink() {
    let (manager, _crashes, _events, sinks) = make_manager(Some(Duration::from_secs(30)));
    let sink_events = register_sink(&sinks, "u1");
    manager
        .attach("u1", &test_env("u1", Some(vec!["bash".to_string()])))
        .await
        .expect("the parent attach completes");
    manager
        .handle_for("u1")
        .expect("the parent handle is reachable")
        .send_prompt("__subagent__", &[])
        .expect("the prompt encodes");
    // Wait for the `subagent-closed` (every exit path emits it).
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let got: Vec<(String, Value)> = sink_events
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if got.iter().any(|(e, _)| e == "subagent-closed")
            || tokio::time::Instant::now() >= deadline
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let got: Vec<(String, Value)> = sink_events
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    let started = got
        .iter()
        .find(|(e, _)| e == "subagent-session-started")
        .map(|(_, p)| p.clone())
        .expect("the `subagent-session-started` fired on the parent's sink");
    // The `subagent.rs:635` payload shape (`model` / `thinkingLevel`
    // / `enabledTools` / `agentName` / `task` + the session ids).
    assert_eq!(started["parentSessionId"], "u1");
    assert!(started["sessionId"].is_string(), "the child session id");
    assert_eq!(started["agentName"], "tester");
    assert_eq!(
        started["nameResolution"], "matched",
        "the tri-state rides the payload"
    );
    assert_eq!(started["task"], "the task");
    assert_eq!(
        started["model"], "fake/m1",
        "the COMPOSED `provider/id` form"
    );
    assert!(
        started["enabledTools"].is_array(),
        "the child's resolved `enabledTools`"
    );
    let closed = got
        .iter()
        .find(|(e, _)| e == "subagent-closed")
        .map(|(_, p)| p.clone())
        .expect("the `subagent-closed` fired on the parent's sink");
    // The `subagent.rs:721/743` payload shape (`status` / `error`?
    // / `metrics`).
    assert_eq!(closed["status"], "completed");
    assert_eq!(closed["sessionId"], started["sessionId"], "the same child");
    let metrics = &closed["metrics"];
    assert!(metrics["durationMs"].is_u64(), "the wall clock (ms)");
    assert!(
        metrics["durationMs"].as_u64() >= Some(1),
        "the duration is a real elapsed time: {metrics:?}"
    );
    assert!(metrics["output"].is_string(), "the captured final text");
    assert!(metrics["inputTokens"].is_u64());
    assert!(metrics["outputTokens"].is_u64());
    // (issue #107) This pin used to be `metrics["cost"].is_number()`, which
    // pinned the COLLAPSE: a `f64` hand-off could only ever say `0.0`, so
    // "number" was guaranteed. The contract is REPLACED — `null` is now legal
    // and is the ONLY legal spelling of ABSENT. This child
    // (`__subagent__` → `emit_canned_turn`) emits NO `cost_update` frame, so it
    // is the NEVER-PRICED case and arrives as `"cost": null`. `null` is legal
    // and is the ONLY legal spelling of ABSENT — it is NOT the collapse, because
    // a real zero still arrives as the number `0.0` (pinned by
    // `a_real_zero_child_emits_null_metrics_and_a_parent_costs_zero`). What this
    // pin holds is that the key is PRESENT: the wire never omits it
    // (present-and-null, the `SessionInfo.costUsd` spelling).
    assert!(
        metrics.get("cost").is_some(),
        "`cost` is PRESENT on the hand-off — absence is spelled `null`, never a \
         missing key: {metrics:?}"
    );
    assert!(
        metrics["cost"].is_null(),
        "a child whose frames carried NO figure hand-offs `\"cost\": null`, not \
         the collapsed `0.0`: {metrics:?}"
    );
}

/// (issue #107 → Fulcrum T2's follow-up) A REAL-ZERO child, end to end on real
/// processes: the `__subagent_cost_0__` fixture emits ONE child-keyed
/// `cost_update` frame carrying `costUsd: 0.0`, so the Supervisor's
/// `SubagentCapture` holds `Some(0.0)` — the spelling that is a FIGURE — and the
/// two consequences observable from the Supervisor are:
///
/// 1. the `subagent-closed` hand-off carries the NUMBER `0.0`, not `null` (the
///    never-priced child of the test above proves the other half — the two are
///    NOT interchangeable);
/// 2. the Supervisor contributes **NO parent-keyed `cost_update` frame** — the
///    roll-up is deleted, because a second writer on the parent's store key
///    loses the child's money to the parent's next frame. The parent's total is
///    built by the parent's own loop (`AgentLoop::fold_child_cost`), pinned
///    loop-side in `harness/loop/tests/cost.rs`.
///
/// Point 2 is the half that CHANGED. What did NOT change is the child's own
/// frame: it still rides the CHILD's stream, still CHILD-keyed, still
/// `is_subagent: true`, and it still lands on the child's own row and its own
/// card — asserted below, because "no roll-up" must not quietly become "the
/// child's money vanished".
///
/// Both frame counts are asserted on the `on_event` observation point (this
/// harness's `on_event` collector — production's `on_event` is `SessionManager::
/// route_event`, which persists and re-emits; the harness has no router, so the
/// sink leg is production-only and the `route_event` write is pinned in
/// `router.rs`).
///
/// (On the name: the plan's title for this test, kept verbatim. The "null
/// metrics" half is NOT what it asserts — this child's hand-off is the NUMBER
/// `0.0`; the `null` spelling belongs to the never-priced test above. Read the
/// two together: the pair is what proves the two states are not interchangeable.)
#[tokio::test]
async fn a_real_zero_child_emits_null_metrics_and_a_parent_costs_zero() {
    let (manager, _crashes, events, sinks) = make_manager(Some(Duration::from_secs(30)));
    let sink_events = register_sink(&sinks, "u2");
    manager
        .attach("u2", &test_env("u2", Some(vec!["bash".to_string()])))
        .await
        .expect("the parent attach completes");
    // The CHILD's task is its initial prompt (`subagent_flow.rs`'s
    // `send_prompt(&wire.task, &[])`), so this reaches the fixture's
    // `__subagent_cost_0__` arm and the frame rides the CHILD's stream — the
    // only stream `SubagentCapture` reads.
    dispatch_child_task(&manager, "u2", "__subagent_cost_0__");

    let child_id = wait_for_child_id(&sink_events).await;
    let closed = wait_for_closed(&sink_events).await;

    // 1. The hand-off: a REAL zero, as a JSON NUMBER (never `null`).
    assert_eq!(
        closed["metrics"]["cost"].as_f64(),
        Some(0.0),
        "the child's real `Some(0.0)` reached the capture sum and the wire: {:?}",
        closed["metrics"]
    );
    assert!(
        closed["metrics"]["cost"].is_number(),
        "a real zero is a FIGURE and is never spelled `null`: {:?}",
        closed["metrics"]
    );
    // CHILD-keyed, as every `subagent-closed` is.
    assert_eq!(
        closed["sessionId"], child_id,
        "the hand-off stays keyed to the CHILD"
    );

    // 2. THE ONE-WRITER RULE, end to end: ZERO parent-keyed frames, ONE
    // child-keyed frame. The child's OWN frame rides the same channel (the pump
    // delivers a child's frames to the PARENT's id, flagged `is_subagent: true`,
    // and keyed to the CHILD) — that frame is the child's money on the child's
    // key and it SURVIVES this change untouched. What is gone is the second,
    // `is_subagent: false`, PARENT-keyed roll-up the Supervisor used to add:
    // two writers on the parent's key is the money-loss defect.
    // THE barrier: read the log AFTER the `subagent-result-ack`, which the
    // fixture emits when the `SubagentResult` frame arrives — and that frame is
    // the LAST thing `finish_subagent` sends. So by the time the ack is visible,
    // every emission that function makes (including the deleted roll-up, should
    // it ever come back) is already in the log: the zero-count assertion below
    // cannot pass by having looked too early. The child's own frame arrives
    // during the stream, strictly before it, so one barrier covers both counts.
    wait_for_event(&events, "u2", |e| {
        matches!(e, WorkerInboundEvent::SinkFrame { event, .. } if event == "subagent-result-ack")
    })
    .await;
    let got = collect_now(&events, "u2");
    let rollups: Vec<&WorkerInboundEvent> = got
        .iter()
        .filter(|(is_sub, e)| {
            !is_sub
                && matches!(e, WorkerInboundEvent::SinkFrame { event, payload }
                    if event == "interactive-event"
                        && payload["event"] == "cost_update"
                        && payload["sessionId"] == "u2")
        })
        .map(|(_, e)| e)
        .collect();
    let child_frames = got
        .iter()
        .filter(|(is_sub, e)| {
            *is_sub
                && matches!(e, WorkerInboundEvent::SinkFrame { event, payload }
                    if event == "interactive-event" && payload["event"] == "cost_update")
        })
        .count();
    assert!(
        rollups.is_empty(),
        "a real-zero child contributes NO PARENT-keyed `cost_update` frame — \
         the Supervisor is not a writer of the parent's money key (its roll-up \
         was a second writer, and a snapshot frame from it was erased by the \
         parent's next frame): {got:?}"
    );
    assert_eq!(
        child_frames, 1,
        "the child's OWN frame is still there (CHILD-keyed, `is_subagent: \
         true`) — deleting the roll-up must not delete the child's own money: \
         {got:?}"
    );

    drop(sink_events);
    manager.detach("u2");
}

/// (issue #47) The `subagent-session-started` payload names a resolve MISS, and
/// its key set is pinned EXACTLY.
///
/// Three things this pins in one place, none of which a frontend test can see:
///
/// 1. the `nameResolution` key carries the WIRE spelling (`unmatched` /
///    `no_name`) taken verbatim off the wire — from the REAL emit, not from a
///    serde unit test;
/// 2. the payload's key set is EXACTLY the eight keys — the byte-for-byte
///    payload pin. It lives HERE (at the emitter) rather than in
///    `src/lib/ipc/events.test.ts`, which pins event NAMES and nothing else;
/// 3. the miss is NON-BLOCKING: the drive still reaches `subagent-closed` with
///    `status: "completed"`, which is the acceptance criterion and the only way
///    to prove it without a model.
///
/// Each case runs on its OWN parent session (its own `register_sink` +
/// `attach`) so the two drives' events cannot be confused, and with a DISTINCT
/// DISPATCH id (`subagent-result` / `subagent-cancel` route by DISPATCH id, so
/// a shared id would attribute one drive's outcome to the other). The wire is
/// built inline — a copy of `dispatch_child_task_with_id`'s nine field
/// assignments with `name_resolution` differing per case — because that
/// helper's signature is shared by ten call sites and stays untouched.
#[tokio::test]
async fn the_started_payload_names_a_resolve_miss_and_pins_its_full_key_set() {
    for (parent, dispatch_id, resolution, want) in [
        ("n1", "miss-1", AgentNameResolution::Unmatched, "unmatched"),
        ("n2", "miss-2", AgentNameResolution::NoName, "no_name"),
    ] {
        let (manager, _crashes, _events, sinks) = make_manager(Some(Duration::from_secs(30)));
        let sink_events = register_sink(&sinks, parent);
        manager
            .attach(parent, &test_env(parent, Some(vec!["bash".to_string()])))
            .await
            .expect("the parent attach completes");
        manager.dispatch_subagent(
            parent,
            SubagentDispatchWire {
                id: dispatch_id.to_string(),
                parent_session_id: parent.to_string(),
                parent_cwd: "/tmp/space".to_string(),
                parent_enabled_tools: vec!["bash".to_string(), "read".to_string()],
                agent_name: "tester".to_string(),
                name_resolution: resolution,
                launch: LaunchConfig::default(),
                task: "the task".to_string(),
                model_key: "fake/m1".to_string(),
            },
        );

        // Bounded poll for `subagent-closed` (every exit path emits it) — the
        // same shape as the neighbouring lifecycle test, so a missing frame is
        // a failure and not a hang.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        loop {
            let got: Vec<(String, Value)> = sink_events
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone();
            if got.iter().any(|(e, _)| e == "subagent-closed")
                || tokio::time::Instant::now() >= deadline
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let got: Vec<(String, Value)> = sink_events
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let started = got
            .iter()
            .find(|(e, _)| e == "subagent-session-started")
            .map(|(_, p)| p.clone())
            .expect("the `subagent-session-started` fired on the parent's sink");

        assert_eq!(
            started["nameResolution"], want,
            "the wire spelling rides the payload ({resolution:?})"
        );
        assert_eq!(
            started["agentName"], "tester",
            "the marker is ADDITIVE — the label never disappears"
        );

        // The byte-for-byte payload pin: EXACTLY these eight keys.
        let keys: std::collections::BTreeSet<String> = started
            .as_object()
            .expect("the payload is an object")
            .keys()
            .cloned()
            .collect();
        assert_eq!(
            keys,
            [
                "sessionId",
                "parentSessionId",
                "agentName",
                "nameResolution",
                "task",
                "model",
                "thinkingLevel",
                "enabledTools",
            ]
            .iter()
            .map(|k| (*k).to_string())
            .collect::<std::collections::BTreeSet<String>>(),
            "the `subagent-session-started` key set is exactly eight keys ({want})"
        );

        // NON-BLOCKING: the miss never stops the child.
        let closed = got
            .iter()
            .find(|(e, _)| e == "subagent-closed")
            .map(|(_, p)| p.clone())
            .expect("the `subagent-closed` fired on the parent's sink");
        assert_eq!(
            closed["status"], "completed",
            "a resolve miss never fails the dispatch ({want})"
        );
        assert_eq!(closed["sessionId"], started["sessionId"], "the same child");
        manager.detach(parent);
    }
}

/// The child `StartEnv` INHERITS the parent's diagnostics directory — the hop at
/// `subagent_flow`'s child-envelope construction, pinned end to end rather than by
/// reading the source.
///
/// Why this needs a test of its own and cannot ride the field's wire pins: a child
/// Worker is never registered in `state.workers` (only `attach` registers, and a
/// dispatch spawns through the drive task), so not even the test-only
/// `WorkerManager::test_env_for` can read the child's envelope back. The ONLY
/// observable is the fixture's `session_info` Start echo, which is exactly how the
/// `incarnation` stamp's inheritance is pinned two tests up.
///
/// What a missing hop looks like from here: the child's `diagnosticsDir` is
/// `null`, i.e. the child Worker is UNARMED — and the card's symptom (a tool call
/// dropped, or a turn that settled without an answer) happens in CHILD Workers as
/// much as in a main session's, so an unarmed child is the bug this test exists to
/// keep from coming back. The parent's value is read off the parent's LIVE registry
/// copy, so the assertion also covers the "a `config-update`-style refresh reaches
/// the next child" posture the five packaged fields rely on.
#[tokio::test]
async fn a_child_worker_inherits_the_parents_diagnostics_dir() {
    let (manager, _crashes, events, _sinks) = make_manager(Some(Duration::from_secs(30)));
    let parent_dir = std::path::PathBuf::from("/home/u/.local/share/archimedes");
    let env = test_env("d1", Some(vec!["bash".to_string()]))
        .with_diagnostics_dir(Some(parent_dir.clone()));
    manager
        .attach("d1", &env)
        .await
        .expect("the parent attach completes");
    manager
        .handle_for("d1")
        .expect("the parent handle is reachable")
        .send_prompt("__subagent__", &[])
        .expect("the prompt encodes");

    // The CHILD's `session_info` Start echo (the `is_subagent` frame the drive's
    // pump re-emits on the parent's scope) — the same read shape
    // `the_enabled_tools_wire_convention_is_applied_verbatim` uses.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let mut child_dir: Option<Value>;
    loop {
        let got: Vec<(String, bool, WorkerInboundEvent)> =
            events.lock().unwrap_or_else(|p| p.into_inner()).clone();
        child_dir = got
            .iter()
            .filter(|(_, is_sub, _)| *is_sub)
            .find_map(|(_, _, e)| match e {
                WorkerInboundEvent::SinkFrame { event, payload } if event == "session-update" => {
                    payload
                        .get("update")
                        .and_then(|u| u.get("diagnosticsDir"))
                        .cloned()
                }
                _ => None,
            });
        if child_dir.is_some() || tokio::time::Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let child_dir = child_dir.expect("the child's Start echo carries the echoed field");
    assert_eq!(
        child_dir,
        Value::String(parent_dir.display().to_string()),
        "the child Worker arms with the PARENT's directory — a `null` here means \
         the child is unarmed and its tool-call drops are invisible again"
    );
    // Detached for symmetry with the `d2` half below (and because the `manager`
    // binding is shadowed by the second fixture immediately after, which drops the
    // first). The fixture reaps its children on stdin-EOF at drop, so this is
    // tidiness and not correctness — most attach-using tests in this module skip
    // it; a test that detaches in one half detaches in both.
    manager.detach("d1");

    // And the NEGATIVE half, in the same shape: a parent built by `from_parts`
    // (no setter — every fixture, every old Supervisor) hands the child `null`,
    // so the unarmed default propagates rather than a self-resolved directory.
    let (manager, _crashes, events, _sinks) = make_manager(Some(Duration::from_secs(30)));
    manager
        .attach("d2", &test_env("d2", Some(vec!["bash".to_string()])))
        .await
        .expect("the unarmed parent attach completes");
    manager
        .handle_for("d2")
        .expect("the parent handle is reachable")
        .send_prompt("__subagent__", &[])
        .expect("the prompt encodes");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let mut child_dir: Option<Value>;
    loop {
        let got: Vec<(String, bool, WorkerInboundEvent)> =
            events.lock().unwrap_or_else(|p| p.into_inner()).clone();
        child_dir = got
            .iter()
            .filter(|(_, is_sub, _)| *is_sub)
            .find_map(|(_, _, e)| match e {
                WorkerInboundEvent::SinkFrame { event, payload } if event == "session-update" => {
                    payload
                        .get("update")
                        .and_then(|u| u.get("diagnosticsDir"))
                        .cloned()
                }
                _ => None,
            });
        if child_dir.is_some() || tokio::time::Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        child_dir.expect("the unarmed child's Start echo carries the echoed field"),
        Value::Null,
        "an unarmed parent leaves the child UNARMED — inheritance, never a fallback \
         to a directory the Worker resolved for itself"
    );
    manager.detach("d2");
}

/// The `enabled_tools` wire convention (reviewer-corrected — the
/// round-3 fix): a `StartEnv` with `enabled_tools:
/// Some(vec!["subagent"])` (a `launch.tools` that empties out after
/// the guard minus) → the child Worker's advertised tool set is
/// EMPTY (the `Some(vec![])` = NO tools semantics preserved — NOT
/// re-expanded to all); `enabled_tools: None` → all tools (the
/// settings convention mapped at construction — the `[]` (empty
/// parent list) case expands to ALL tools minus the guard).
#[tokio::test]
async fn the_enabled_tools_wire_convention_is_applied_verbatim() {
    // Case 1: `Some(vec!["subagent"])` — a `launch.tools` that
    // empties out after the guard minus → the child advertises NO
    // tools (NOT re-expanded). The fixture's `__subagent_tools__`
    // prompt emits a `SubagentDispatch` with `launch.tools:
    // Some(["subagent"])` (the `Some`-case trigger).
    let (manager, _crashes, events, _sinks) = make_manager(Some(Duration::from_secs(30)));
    manager
        .attach("w1", &test_env("w1", Some(vec!["subagent".to_string()])))
        .await
        .expect("the parent attach completes");
    manager
        .handle_for("w1")
        .expect("the parent handle is reachable")
        .send_prompt("__subagent_tools__", &[])
        .expect("the prompt encodes");
    // The child's advertised tool set (the `Start` → the fixture's
    // `session-update` `enabledTools` frame — the `is_subagent`
    // events).
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let mut child_enabled: Option<Value>;
    loop {
        let got: Vec<(String, bool, WorkerInboundEvent)> =
            events.lock().unwrap_or_else(|p| p.into_inner()).clone();
        child_enabled = got
            .iter()
            .filter(|(id, _, _)| id == "w1")
            .find_map(|(_, is_sub, e)| {
                if !is_sub {
                    return None;
                }
                match e {
                    WorkerInboundEvent::SinkFrame { event, payload }
                        if event == "session-update" =>
                    {
                        payload
                            .get("update")
                            .and_then(|u| u.get("enabledTools"))
                            .cloned()
                    }
                    _ => None,
                }
            });
        if child_enabled.is_some() || tokio::time::Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let child_enabled = child_enabled.expect("the child advertised its tool set");
    assert_eq!(
        child_enabled,
        Value::Array(Vec::new()),
        "a `launch.tools` that empties out yields NO tools — NOT re-expanded: {child_enabled:?}"
    );
    // Case 2: `launch.tools: None` (the `__subagent__` trigger —
    // the inherited-parent branch) → the child advertises the
    // parent's list minus the guard (`subagent` / `list_agents`
    // excluded; the fixture's `parent_enabled_tools` is
    // `["bash", "read"]` — no guard names, so VERBATIM).
    let (manager, _crashes, events, _sinks) = make_manager(Some(Duration::from_secs(30)));
    manager
        .attach("w2", &test_env("w2", None))
        .await
        .expect("the parent attach completes");
    manager
        .handle_for("w2")
        .expect("the parent handle is reachable")
        .send_prompt("__subagent__", &[])
        .expect("the prompt encodes");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let mut child_enabled: Option<Value>;
    loop {
        let got: Vec<(String, bool, WorkerInboundEvent)> =
            events.lock().unwrap_or_else(|p| p.into_inner()).clone();
        child_enabled = got
            .iter()
            .filter(|(id, _, _)| id == "w2")
            .find_map(|(_, is_sub, e)| {
                if !is_sub {
                    return None;
                }
                match e {
                    WorkerInboundEvent::SinkFrame { event, payload }
                        if event == "session-update" =>
                    {
                        payload
                            .get("update")
                            .and_then(|u| u.get("enabledTools"))
                            .cloned()
                    }
                    _ => None,
                }
            });
        if child_enabled.is_some() || tokio::time::Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let child_enabled = child_enabled.expect("the child advertised its tool set");
    let tools = child_enabled
        .as_array()
        .expect("the advertised tool set is an array");
    assert!(
        !tools.is_empty(),
        "the inherited parent list is advertised (minus the guard): {child_enabled:?}"
    );
    assert!(
        !tools.iter().any(|t| t == "subagent"),
        "the guard excludes `subagent`: {child_enabled:?}"
    );
    assert!(
        !tools.iter().any(|t| t == "list_agents"),
        "the guard excludes `list_agents`: {child_enabled:?}"
    );
}

#[tokio::test]
async fn worker_manager_with_hooks_invokes_custom_hooks() {
    use super::WorkerHooks;

    struct CustomHooks {
        events: Arc<StdMutex<Vec<(String, bool, WorkerInboundEvent)>>>,
        crashes: CrashLog,
        registered_cwds: Arc<StdMutex<Vec<(String, String)>>>,
    }
    impl WorkerHooks for CustomHooks {
        fn on_event(&self, session_id: &str, is_subagent: bool, evt: WorkerInboundEvent) {
            self.events.lock().unwrap_or_else(|p| p.into_inner()).push((
                session_id.to_string(),
                is_subagent,
                evt,
            ));
        }
        fn on_crash(&self, session_id: &str, code: Option<i32>, pid: Option<u32>) {
            self.crashes
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push((session_id.to_string(), code, pid));
        }
        fn sink_for(&self, _parent_session_id: &str) -> Option<Arc<dyn EventSink>> {
            None
        }
        fn register_child_cwd(&self, session_id: &str, cwd: &str) {
            self.registered_cwds
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push((session_id.to_string(), cwd.to_string()));
        }
    }

    let hooks = Arc::new(CustomHooks {
        events: Arc::new(StdMutex::new(Vec::new())),
        crashes: Arc::new(StdMutex::new(Vec::new())),
        registered_cwds: Arc::new(StdMutex::new(Vec::new())),
    });
    let factory: Arc<dyn WorkerFactory> = Arc::new(FakeWorkerFactory);
    let manager = WorkerManager::with_hooks(factory, hooks.clone());

    manager.hooks().register_child_cwd("s1", "/tmp/cwd");
    assert_eq!(hooks.registered_cwds.lock().unwrap().len(), 1);
    assert_eq!(
        hooks.registered_cwds.lock().unwrap()[0],
        ("s1".to_string(), "/tmp/cwd".to_string())
    );

    // Spawn a worker that emits events and crashes
    manager
        .attach("s1", &test_env("s1", None))
        .await
        .expect("attach completes");

    manager
        .handle_for("s1")
        .expect("handle is reachable")
        .send_prompt("__crash__", &[])
        .expect("prompt encodes");

    // Bounded-wait until on_crash is called
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let c = hooks
            .crashes
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if c.iter()
            .any(|(id, code, _)| id == "s1" && *code == Some(137))
            || tokio::time::Instant::now() >= deadline
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let crashes = hooks
        .crashes
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    assert_eq!(crashes.len(), 1, "on_crash should be called exactly once");
    assert_eq!(crashes[0].0, "s1");
    assert_eq!(crashes[0].1, Some(137));
    assert!(crashes[0].2.is_some(), "crashed pid should be recorded");

    let events = hooks
        .events
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    assert!(
        events.iter().any(|(id, is_sub, evt)| {
            id == "s1" && !is_sub && matches!(evt, WorkerInboundEvent::SinkFrame { .. })
        }),
        "custom hook on_event must receive worker SinkFrame"
    );
    assert!(
        events.iter().any(|(id, is_sub, evt)| {
            id == "s1" && !is_sub && matches!(evt, WorkerInboundEvent::Exited(Some(137)))
        }),
        "custom hook on_event must receive worker Exited event"
    );
}

// ── The pump's `Lagged(n)` arm (Finding 7 / F7a) ──────────────────

/// A `session-update` `agent_message_chunk` `SinkFrame` (the pump's
/// `SinkFrame` arm is the ONLY thing that feeds a drive, so the frame
/// shape is the one `the_subagent_capture_captures_the_final_text_from_the_sink_frames`
/// pins — the `sessionId` is the drive's own child id).
fn worker_sink_frame(message_id: &str, text: &str) -> WorkerInboundEvent {
    WorkerInboundEvent::SinkFrame {
        event: "session-update".to_string(),
        payload: serde_json::json!({
            "sessionId": "child-1",
            "update": {
                "sessionUpdate": "agent_message_chunk",
                "messageId": message_id,
                "content": { "type": "text", "text": text }
            }
        }),
    }
}

/// The text one `SinkFrame` carries (`None` for any other frame, or for a
/// frame with no text) — the predicate behind the delivered / skipped
/// frame assertions (it reads the frame VERBATIM out of the `EventLog`, so
/// it cannot be satisfied by anything but the frame itself).
fn frame_text(evt: &WorkerInboundEvent) -> Option<&str> {
    match evt {
        WorkerInboundEvent::SinkFrame { payload, .. } => {
            payload.get("update")?.get("content")?.get("text")?.as_str()
        }
        _ => None,
    }
}

/// Does this frame carry exactly `text`?
fn text_is(evt: &WorkerInboundEvent, text: &str) -> bool {
    frame_text(evt) == Some(text)
}

/// The drive's CURRENT captured text — the SAME `SubagentCapture`
/// `failed_with_salvage` hands the parent as the child's salvage, read
/// through the real `drives` entry (`seed_drive`'s).
fn captured_text(manager: &WorkerManager, child_id: &str) -> String {
    let capture = manager
        .state
        .drives
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(child_id)
        .expect("the drive is seeded")
        .capture
        .clone();
    capture.captured_text()
}

/// (F7a — Finding 7's pump clause; a **coverage/regression PIN, NOT a
/// red**: the `Lagged` arm at HEAD already log-and-`continue`s, so every
/// assertion below describes behavior that is ALREADY correct and the test
/// is green from the moment it lands. The plan's §2 evidence is that no
/// honest red exists here — the finding's complaint is ZERO coverage, and
/// this test replaces "exercised zero times" with "exercised, green".)
///
/// The pump's `Lagged(n)` arm, exercised DIRECTLY: `run_pump_loop` is
/// invoked with a hand-built `broadcast::channel(64)` (the test-sized copy
/// of production's `channel(256)`) whose ONLY receiver the pump owns, over
/// a `seed_drive`'d drive, so the `SinkFrame` feed path (`feed_capture` /
/// `note_liveness_frame`) is the production one.
///
/// The arithmetic that makes the arm genuinely enter (deterministic, not a
/// favourable interleaving — the default `#[tokio::test]` runtime is
/// CURRENT-THREAD, so the pump advances ONLY at this test's `.await`s, and
/// the burst loop below contains NO `.await`):
/// - 2 salvage frames are sent and CONSUMED (the bounded wait proves the
///   pump's cursor is at position 2);
/// - 65 burst frames are then sent into the capacity-64 ring: positions
///   2..=66, so the ring ends up holding the LAST 64 — positions 3..=66 —
///   and position 2 (`burst-2`) is the ONE overwritten frame;
/// - tokio's `recv_ref` then computes `next = tail.pos - len = 67 - 64 = 3`
///   and `missed = 3 - 2 = 1` ⇒ exactly ONE `Err(Lagged(1))`, once.
///
/// What that pins, in the finding's own words: the dropped frame never
/// re-armed the liveness clock (the count is 66, not 67), the salvage the
/// pump had ALREADY fed survives the storm ("no worse than a partial
/// salvage"), the ring tail after the gap IS delivered (the loop continued
/// past the `Lagged`), and exactly one frame — the overwritten one — was
/// skipped.
#[tokio::test]
async fn lagged_frames_log_continue_and_preserve_partial_salvage() {
    let (manager, _crashes, events, _sinks) = make_manager(None);
    // The `SinkFrame` feed target (a real `SubagentDrive`; its
    // `parent_session_id` is where the pump delivers the frames).
    seed_drive(&manager, "child-1");
    let state = manager.state.clone();

    let (tx, rx) = tokio::sync::broadcast::channel::<WorkerInboundEvent>(64);
    // The pump owns the ONLY receiver — with a second subscriber the ring
    // arithmetic (and therefore the lag) would be a different test.
    assert_eq!(
        tx.receiver_count(),
        1,
        "the pump holds the channel's only receiver (no second subscriber to contaminate the ring)"
    );
    let j = tokio::spawn(super::pump::run_pump_loop(
        state,
        Duration::from_secs(60),
        "child-1".to_string(),
        /* is_subagent = */ true,
        rx,
        Some(11),
    ));

    // (1) The salvage phase — 2 frames under a REAL message id, and the
    //     bounded wait that pins the pump's cursor at position 2.
    for text in ["salvage-", "tail"] {
        tx.send(worker_sink_frame("m1", text))
            .expect("the pump receiver is alive");
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while liveness_view(&manager, "child-1").0 < 2 && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        liveness_view(&manager, "child-1").0,
        2,
        "the salvage frames were FED (the pump consumed exactly 2 — its cursor is at position 2)"
    );
    assert_eq!(
        captured_text(&manager, "child-1"),
        "salvage-tail",
        "the salvage composed from the two chunks before the storm"
    );

    // (2) The LAGGED burst — 65 sends with NO await between them, so the
    //     current-thread pump cannot consume a single one mid-burst: the
    //     cursor STAYS at 2 and the ring wraps past it exactly once.
    let mut total_ok = 0u32;
    for i in 2..67u32 {
        if let Ok(rem) = tx.send(worker_sink_frame("system", &format!("burst-{i}"))) {
            assert!(
                rem >= 1,
                "frame {i}: the pump receiver is still subscribed (a dropped receiver would make `send` \
                 return `Err` and the ring would never wrap — the lag would be fabricated)"
            );
            total_ok += 1;
        }
    }
    assert_eq!(
        total_ok, 65,
        "ALL 65 burst frames were accepted into the ring (only the pump's cursor lags behind them)"
    );

    // (3) The pump CONTINUED past the gap: the LAST retained frame is
    //     delivered AND fed (a bounded wait — a frame that never arrives is
    //     a test failure, not a hang). The wait is on the FEED rather than
    //     on the `on_event` log alone because the pump delivers a frame to
    //     the hooks BEFORE it feeds its own drive, so the log entry for
    //     `burst-66` exists a moment before its liveness bump does.
    let settle = tokio::time::Instant::now() + Duration::from_secs(20);
    while (liveness_view(&manager, "child-1").0 < 66
        || !collect_now(&events, "live-parent")
            .iter()
            .any(|(_, e)| text_is(e, "burst-66")))
        && tokio::time::Instant::now() < settle
    {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        !j.is_finished(),
        "the `Lagged` arm must `continue`, not `break` — the loop is still running after the gap"
    );

    // (4) The pinned observables.
    assert_eq!(
        captured_text(&manager, "child-1"),
        "salvage-tail",
        "the salvage already fed is INTACT — the burst's `system` bookkeeping frames never enter the capture"
    );
    assert_eq!(
        liveness_view(&manager, "child-1"),
        (66, Vec::new()),
        "exactly 2 + 64 delivered `SinkFrame`s fed the liveness clock: the ONE lagged frame never \
         re-armed it (a re-fed lag reads 67, a stopped loop fewer than 66)"
    );
    // The subagent's frames are delivered under the DRIVE's parent id.
    let got = collect_now(&events, "live-parent");
    assert!(
        got.iter().any(|(_, e)| text_is(e, "burst-3")),
        "the OLDEST RETAINED frame after the gap (`burst-3`) was delivered — the arm did not stop the loop"
    );
    assert!(
        got.iter().any(|(_, e)| text_is(e, "burst-66")),
        "the LAST retained frame was delivered (the salvage is no worse than a partial salvage)"
    );
    assert!(
        !got.iter().any(|(_, e)| text_is(e, "burst-2")),
        "`burst-2` (the ONE frame the ring overwrote) was SKIPPED, not delivered — the sharpest proof \
         that the lag really happened and that exactly one frame was lost"
    );
    assert_eq!(
        got.iter().filter(|(_, e)| frame_text(e).is_some()).count(),
        66,
        "2 salvage + 64 delivered burst frames reached `on_event` — the pump skipped the lagged frame \
         and NOTHING else"
    );

    // (5) Teardown — `Closed` is the `Lagged` arm's COMPLEMENT (it ends the
    //     loop where `Lagged` continues).
    drop(tx);
    j.await
        .expect("dropping the last sender closes the channel and the pump loop breaks");
}

/// (F7a — Finding 7's "`Exited` arriving between `detach` and the registry
/// write"; a **coverage/regression PIN, NOT a red**: both arms describe
/// behavior `unexpected_exit` already produces at HEAD, so the test is
/// green from the moment it lands — see the plan's §2 evidence. Its value
/// is that the window's two failure modes (`on_crash` firing TWICE, or
/// zero times) become loud, named failures.)
///
/// The two arms drive the SAME pump (`run_pump_loop`, invoked directly on a
/// fresh channel) with the SAME frame, and differ ONLY in the registry
/// state the `Exited` lands in:
///
/// - **detached** — a REAL `fake_worker` handle is seeded into `workers`
///   (`reaping: false`) and the REAL `manager.detach` runs: `detach_worker`
///   REMOVES the `workers` entry FIRST and only then spawns the background
///   reap (close + 2 s grace + `kill`), so "the `Exited` lands AFTER the
///   removal" holds structurally rather than by luck. Absent from `workers`
///   AND `drives` ⇒ `unexpected_exit` is `false` ⇒ EXPECTED ⇒ NO `on_crash`.
/// - **registered** — the control that makes the null expectation above
///   believable: the identical pump + frame with the entry still present and
///   not reaping ⇒ UNEXPECTED ⇒ `on_crash` fires EXACTLY ONCE with the
///   frame's code and the pump's captured pid.
///
/// What is deliberately NOT asserted: the router's
/// `on_session_exited_expected` / `session-closed` effect. A directly
/// invoked `run_pump_loop` cannot reach it (the `workers` entry is gone
/// before `reap_worker` runs and the router is not in the loop), so claiming
/// it here would be a vacuous pass. The router's expected-exit side stays
/// covered by its own unit tests in `session/router.rs`.
#[tokio::test]
async fn an_exited_after_detach_is_handled_as_expected_and_a_registered_one_fires_on_crash_once() {
    // ── The negative arm: the DETACHED window ──────────────────────
    let (manager, crashes, events, _sinks) = make_manager(None);
    // A REAL handle (`WorkerHandle` has no public constructor, so the real
    // spawn is the honest way to build the entry — the fixture binary is
    // built by `cargo build --all-targets`, which the gate runs first).
    let handle = FakeWorkerFactory
        .spawn()
        .expect("the `fake_worker` fixture spawns (build --all-targets first)");
    manager
        .state
        .workers
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(
            "c1".to_string(),
            super::WorkerEntry {
                handle: handle.clone(),
                env: test_env("c1", None),
                reaping: false,
            },
        );
    assert!(
        manager.test_is_attached("c1"),
        "the seeded entry is registered (the state a live session's pump sees)"
    );

    // The REAL detach: the `workers` entry is removed FIRST, the reap runs
    // in the background.
    let detached = manager.detach("c1").expect("the detach returns the handle");
    assert!(
        !manager.test_is_attached("c1"),
        "`detach_worker` removed the entry BEFORE the reap — the window the finding names"
    );
    assert_eq!(
        manager.test_drive_count(),
        0,
        "the session is absent from `drives` too (the other half of `unexpected_exit`'s lookup)"
    );

    // The `Exited` now lands IN THE WINDOW (after the removal).
    let (tx, rx) = tokio::sync::broadcast::channel::<WorkerInboundEvent>(8);
    let j = tokio::spawn(super::pump::run_pump_loop(
        manager.state.clone(),
        Duration::from_secs(60),
        "c1".to_string(),
        /* is_subagent = */ false,
        rx,
        Some(4242),
    ));
    tx.send(WorkerInboundEvent::Exited(Some(0)))
        .expect("the pump receiver is alive");
    drop(tx);
    j.await
        .expect("the `Exited` is terminal — the pump loop ended on it");

    // The frame still reached the router's input (a detached session's exit
    // is not a dropped frame).
    let got = collect_now(&events, "c1");
    assert!(
        got.iter()
            .any(|(_, e)| { matches!(e, WorkerInboundEvent::Exited(Some(0))) }),
        "the `Exited` frame reached `on_event` under `c1` — a frame dropped on the detached path \
         would leave the router blind to the exit: {got:?}"
    );
    // …and it is an EXPECTED exit: NO `on_crash`.
    let c = crashes.lock().unwrap_or_else(|p| p.into_inner()).clone();
    assert!(
        c.iter().all(|(id, _, _)| id != "c1"),
        "detached ⇒ `unexpected_exit()` is `false` ⇒ NO `on_crash` — a double-fire or a \
         crash-misroute in the window fails here: {c:?}"
    );

    // Bounded settle: let the background reap close + kill the fixture so no
    // orphan process survives the test. Its own `Exited` publishes on the
    // SPAWNED handle's broadcast, where no production pump is subscribed —
    // so it cannot reach the collectors, and the crash log must stay clean.
    let reaped = tokio::time::timeout(Duration::from_secs(10), detached.exited()).await;
    assert_eq!(
        reaped.ok().flatten(),
        Some(0),
        "the detached Worker self-exits 0 on the reap's `close`"
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    let c = crashes.lock().unwrap_or_else(|p| p.into_inner()).clone();
    assert!(
        c.iter().all(|(id, _, _)| id != "c1"),
        "the background reap does not turn the window into a crash either: {c:?}"
    );

    // ── The positive arm: the control (registered, not reaping) ────
    let (manager2, crashes2, _events2, _sinks2) = make_manager(None);
    let handle2 = FakeWorkerFactory
        .spawn()
        .expect("the `fake_worker` fixture spawns (build --all-targets first)");
    manager2
        .state
        .workers
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(
            "c2".to_string(),
            super::WorkerEntry {
                handle: handle2,
                env: test_env("c2", None),
                reaping: false,
            },
        );
    let (tx2, rx2) = tokio::sync::broadcast::channel::<WorkerInboundEvent>(8);
    let j2 = tokio::spawn(super::pump::run_pump_loop(
        manager2.state.clone(),
        Duration::from_secs(60),
        "c2".to_string(),
        /* is_subagent = */ false,
        rx2,
        Some(7777),
    ));
    tx2.send(WorkerInboundEvent::Exited(Some(137)))
        .expect("the pump receiver is alive");
    drop(tx2);
    j2.await
        .expect("the `Exited` is terminal — the pump loop ended on it");

    let c2 = crashes2.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let hits: Vec<_> = c2.iter().filter(|(id, _, _)| id == "c2").collect();
    assert_eq!(
        hits.len(),
        1,
        "present-and-NOT-reaping is UNEXPECTED ⇒ `on_crash` EXACTLY once (the mirror of the \
         detached arm — a fix that suppresses crashes in this window fails here): {c2:?}"
    );
    assert_eq!(
        hits[0],
        &("c2".to_string(), Some(137), Some(7777)),
        "the frame's exit code and the pid the pump was handed at spawn are the attribution payload \
         the router needs to name the right Worker log (7777 is the value THIS test passed to \
         `run_pump_loop` — the pump reads it off its own argument, exactly as `start_pump` reads it \
         off the handle before spawning the loop)"
    );

    // Cleanup: the `detach` reaps the live spawn, and it must NOT re-fire
    // `on_crash` (the entry is removed, so the reap's exit is EXPECTED).
    manager2.detach("c2");
    tokio::time::sleep(Duration::from_millis(500)).await;
    let c2 = crashes2.lock().unwrap_or_else(|p| p.into_inner()).clone();
    assert_eq!(
        c2.iter().filter(|(id, _, _)| id == "c2").count(),
        1,
        "the cleanup detach does not re-fire `on_crash`: {c2:?}"
    );
}
/// The capture half of the same fix (the input-level pin, beside
/// `a_settled_placeholder_only_capture_is_captured_text_placeholder`): the
/// disposition must be carried as a FLAG on the capture, because the text it
/// would otherwise be inferred from is deliberately invisible there.
#[test]
fn observe_event_records_a_truncation_and_defeats_the_tool_activity_exemption() {
    let capture = SubagentCapture::new();
    // The real route's frame order: the announce (which sets the #122
    // exemption), then the truncation notice.
    capture.observe_event(&RpcEvent::tool_execution_start {
        tool_call_id: "t1".to_string(),
        tool_name: "bash".to_string(),
        args: serde_json::json!({ "command": "cargo test" }),
    });
    assert!(
        capture.saw_tool_activity(),
        "the announce still sets the #122 marker (that behaviour is pinned by \
         `a_child_inside_a_tool_call_is_never_reaped` and stays)"
    );
    assert!(
        !capture.saw_truncation(),
        "precondition: nothing has truncated yet"
    );
    capture.observe_event(&RpcEvent::turn_truncated);
    assert!(
        capture.saw_truncation(),
        "`turn_truncated` is recorded on the capture — the ONLY place the \
         disposition can live, because the notice frame's `{{stamp}}:truncate:N` \
         id is bookkeeping and its text is never captured"
    );
    assert!(
        capture.captured_text().is_empty(),
        "and the notice is STILL not captured as the child's answer (Decision 5 \
         / `is_bookkeeping_message_id`)"
    );
}

/// THE child `StartEnv` INHERITS the parent's HOST TOOLS — the hop at
/// `subagent_flow.rs`'s child-envelope construction (`with_host_tools(parent_env
/// .host_tools.clone())`), pinned end to end rather than by reading the source.
///
/// # Why this test exists
///
/// A reviewer claimed "subagent children lose host tools". The inheritance line has
/// no conditional between it and the enclosing function's early returns, so it
/// LOOKED unconditional — but "looks unconditional" is not a proof, and the reason
/// the claim was arguable at all is that NO test could see a child's `host_tools`.
/// A child Worker is never registered in `state.workers` (only `attach` registers),
/// so not even the test-only `WorkerManager::test_env_for` can read the envelope
/// back. The fixture's `session_info` Start echo is the only observable — the same
/// reason `incarnation` and `diagnosticsDir` are echoed.
///
/// # What a missing hop looks like from here
///
/// The child's `hostTools` is `[]` while the parent's names a verb: the child then
/// answers `unknown tool` for a name its own advertised set was built from, and a
/// child dispatched to do board work (the motivating `roadmap` case — turn an
/// approved backlog into N Tasks) cannot touch the board. That is the regression
/// this keeps from coming back.
///
/// # What this does NOT assert
///
/// That the child may USE the verb. `enabled_tools` is the narrowing and the wire
/// fixture sends the parent `["bash", "read"]`, so the inherited spec is not in the
/// child's advertised set here — which is the documented design ("the gate is the
/// narrowing; the envelope just makes the name POSSIBLE", `subagent_flow.rs`). The
/// assertion is about the ENVELOPE, which is the thing the claim was about.
#[tokio::test]
async fn a_child_worker_inherits_the_parents_host_tools() {
    let (manager, _crashes, events, _sinks) = make_manager(Some(Duration::from_secs(30)));
    let host = vec![fulcrum_harness_core::provider_types::ToolSpec {
        name: "mark_ready".to_string(),
        description: "HOST-TOOLS-INHERITANCE-MARKER".to_string(),
        parameters: serde_json::json!({"type": "object", "properties": {}}),
    }];
    let env = test_env("h1", Some(vec!["bash".to_string()])).with_host_tools(host.clone());
    // The fixture's premise: `from_parts` leaves the field EMPTY, so a child that
    // shows `[]` here got nothing, rather than inheriting an already-empty parent.
    assert_eq!(
        env.host_tools.len(),
        1,
        "the parent envelope carries the host spec — the setter is the Supervisor's \
         only writer of this field"
    );
    manager
        .attach("h1", &env)
        .await
        .expect("the parent attach completes");
    manager
        .handle_for("h1")
        .expect("the parent handle is reachable")
        .send_prompt("__subagent__", &[])
        .expect("the prompt encodes");

    // The CHILD's `session_info` Start echo (the `is_subagent` frame the drive's
    // pump re-emits on the parent's scope) — the same read shape
    // `a_child_worker_inherits_the_parents_diagnostics_dir` uses.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let mut child_host_tools: Option<Value>;
    loop {
        let got: Vec<(String, bool, WorkerInboundEvent)> =
            events.lock().unwrap_or_else(|p| p.into_inner()).clone();
        child_host_tools =
            got.iter()
                .filter(|(_, is_sub, _)| *is_sub)
                .find_map(|(_, _, e)| match e {
                    WorkerInboundEvent::SinkFrame { event, payload }
                        if event == "session-update" =>
                    {
                        payload
                            .get("update")
                            .and_then(|u| u.get("hostTools"))
                            .cloned()
                    }
                    _ => None,
                });
        if child_host_tools.is_some() || tokio::time::Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let echoed = child_host_tools.expect("the child's Start echo carries the echoed field");
    let expected = serde_json::to_value(&host).expect("a `ToolSpec` vec is serialisable");
    assert_eq!(
        echoed, expected,
        "the child's `hostTools` is NOT the parent's — the claim under test. The \
         child would answer `unknown tool` for a verb its parent could reach, and a \
         board-shaped dispatch (`roadmap`: an approved backlog into N Tasks) is \
         exactly such a child."
    );
    // The description too, verbatim: the spec travels as DATA, so an inheritance
    // that rebuilt the spec from the name would pass a name-only assertion.
    assert_eq!(
        echoed[0]["description"],
        serde_json::json!("HOST-TOOLS-INHERITANCE-MARKER"),
        "the inherited spec is the parent's spec and not a re-invention: {echoed}"
    );
    manager.detach("h1");
}

/// The NEGATIVE half of the inheritance pin: a parent with NO host tools hands the
/// child `[]`, not a fallback and not a stale surface.
///
/// Paired with the positive half for the same reason `diagnosticsDir`'s test carries
/// both: inheritance is the property, and a `host_tools` that came from anywhere
/// other than the parent's live registry copy is a bug in the other direction.
#[tokio::test]
async fn a_parent_with_no_host_tools_leaves_the_child_with_none() {
    let (manager, _crashes, events, _sinks) = make_manager(Some(Duration::from_secs(30)));
    manager
        .attach("h2", &test_env("h2", Some(vec!["bash".to_string()])))
        .await
        .expect("the parent attach completes");
    manager
        .handle_for("h2")
        .expect("the parent handle is reachable")
        .send_prompt("__subagent__", &[])
        .expect("the prompt encodes");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let mut child_host_tools: Option<Value>;
    loop {
        let got: Vec<(String, bool, WorkerInboundEvent)> =
            events.lock().unwrap_or_else(|p| p.into_inner()).clone();
        child_host_tools =
            got.iter()
                .filter(|(_, is_sub, _)| *is_sub)
                .find_map(|(_, _, e)| match e {
                    WorkerInboundEvent::SinkFrame { event, payload }
                        if event == "session-update" =>
                    {
                        payload
                            .get("update")
                            .and_then(|u| u.get("hostTools"))
                            .cloned()
                    }
                    _ => None,
                });
        if child_host_tools.is_some() || tokio::time::Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        child_host_tools.expect("the child's Start echo carries the echoed field"),
        serde_json::json!([]),
        "an empty parent must hand the child an EMPTY surface — a child that grew a \
         host verb its parent never had is a second owner of the tool surface"
    );
    manager.detach("h2");
}

/// Dispatch a child on a PARENT-SIDE wire built INLINE (no fixture prompt) and
/// return the `subagent-session-started` payload — the only observable of the
/// child's resolved `enabledTools` (`subagent_flow.rs` writes `child_tools` there
/// verbatim).
///
/// The inline wire is load-bearing, not convenience: `src/fixtures/worker.rs`
/// hardcodes `parent_enabled_tools` (`if tools.is_some() { ["subagent"] } else
/// { ["bash", "read"] }`), so NO fixture arm can produce `launch.tools: None`
/// TOGETHER with an EMPTY `parent_enabled_tools` — the exact input the `[]`
/// expansion branch reads. A test driven through the `__subagent__` fixture prompt
/// lands in the `else` branch and proves nothing about this one.
async fn started_payload_for_empty_parent_wire(
    parent: &str,
    dispatch_id: &str,
    env: StartEnv,
) -> Value {
    let (manager, _crashes, _events, sinks) = make_manager(Some(Duration::from_secs(30)));
    let sink_events = register_sink(&sinks, parent);
    manager
        .attach(parent, &env)
        .await
        .expect("the parent attach completes");
    manager.dispatch_subagent(
        parent,
        SubagentDispatchWire {
            id: dispatch_id.to_string(),
            parent_session_id: parent.to_string(),
            parent_cwd: "/tmp/space".to_string(),
            // THE input under test: the documented harness convention — an EMPTY
            // parent list — paired with `launch.tools: None` below.
            parent_enabled_tools: Vec::new(),
            agent_name: "tester".to_string(),
            name_resolution: AgentNameResolution::Matched,
            // `tools: None` → the INHERITING arm (the `Some` arm is verbatim).
            launch: LaunchConfig::default(),
            task: "the task".to_string(),
            model_key: "fake/m1".to_string(),
        },
    );

    // Bounded poll for the started event (a missing frame is a failure, not a hang).
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let got: Vec<(String, Value)> = sink_events
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if got.iter().any(|(e, _)| e == "subagent-session-started")
            || tokio::time::Instant::now() >= deadline
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let got: Vec<(String, Value)> = sink_events
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    let started = got
        .iter()
        .find(|(e, _)| e == "subagent-session-started")
        .map(|(_, p)| p.clone())
        .expect("the `subagent-session-started` fired on the parent's sink");
    manager.detach(parent);
    started
}

/// THE `[]`-expansion composes the parent's HOST verbs.
///
/// # Why this test exists
///
/// When a definition says nothing about `tools:` and the parent's
/// `enabled_tools` is empty — **the default configuration** — the child's tool
/// set is built from `tool_specs()` alone. Since F3 (`ca458e0`) that table is the
/// engine's 19 names and no longer carries the board/artifact verbs, so the child
/// was advertised 17 names and ZERO Host verbs: a subagent could not reach the
/// board at all unless the user hand-ticked tools in Settings. The sharpest
/// framing of the bug: a parent with an explicitly restrictive list that NAMES a
/// host verb DOES pass it down, so the less restrictive setting produced the
/// narrower child.
///
/// # Why the assertions are the FULL length and not containment
///
/// `enabled` is a `Vec<String>`, and the length is the discriminator that
/// separates "I drove the wrong branch" from "the fix is missing": 2 means the
/// fixture's `__subagent__` arm (`parent_enabled_tools` = `[bash, read]`), 0 means
/// the list sent was NON-empty and all-guard-names, 17 means this branch ran
/// before the fix.
#[tokio::test]
async fn an_empty_parent_list_expands_to_the_engine_names_plus_the_parents_host_tools() {
    let host = vec![fulcrum_harness_core::provider_types::ToolSpec {
        name: "board_probe".to_string(),
        description: "EMPTY-PARENT-EXPANSION-MARKER".to_string(),
        parameters: serde_json::json!({"type": "object", "properties": {}}),
    }];
    let started = started_payload_for_empty_parent_wire("hp1", "empty-parent-1", {
        let env = test_env("hp1", None).with_host_tools(host);
        assert_eq!(
            env.host_tools.len(),
            1,
            "the parent envelope carries the host spec — the setter is the \
                 Supervisor's only writer of this field"
        );
        env
    })
    .await;

    let enabled: Vec<String> = started["enabledTools"]
        .as_array()
        .expect("`enabledTools` is an array")
        .iter()
        .map(|t| {
            t.as_str()
                .expect("every entry is a name string")
                .to_string()
        })
        .collect();

    assert_eq!(enabled.len(), 18,
        "the 17 engine names + board_probe. 2 means you drove the fixture's `__subagent__` arm \
         (parent_enabled_tools = [bash, read]) and never touched this branch; \
         0 means the list you sent was NON-empty and all-guard-names (the `tools: Some` arm's [subagent]); \
         17 means this branch ran WITHOUT the host half: {enabled:?}");
    assert!(
        enabled.iter().any(|t| t == "board_probe"),
        "the host verb is advertised to the child: {enabled:?}"
    );
    assert!(
        enabled.iter().any(|t| t == "bash"),
        "the engine half is still there: {enabled:?}"
    );
    assert!(
        !enabled.iter().any(|t| t == "subagent"),
        "the guard still applies: {enabled:?}"
    );
    assert!(
        !enabled.iter().any(|t| t == "list_agents"),
        "the guard still applies: {enabled:?}"
    );
}

/// The NEGATIVE half of the `[]`-expansion: a parent with NO host tools hands the
/// child the SAME 17 engine names — the composed set grows only by what the parent
/// actually carries, so the fix invents no surface.
///
/// Paired with the positive half the way `a_parent_with_no_host_tools_leaves_the_child_with_none`
/// pairs with its positive: composition is the property, and a child that grew a
/// verb its parent never had is a second owner of the tool surface.
#[tokio::test]
async fn an_empty_parent_list_with_no_host_tools_expands_to_the_engine_names_alone() {
    let started =
        started_payload_for_empty_parent_wire("hp2", "empty-parent-2", test_env("hp2", None)).await;

    let enabled: Vec<String> = started["enabledTools"]
        .as_array()
        .expect("`enabledTools` is an array")
        .iter()
        .map(|t| {
            t.as_str()
                .expect("every entry is a name string")
                .to_string()
        })
        .collect();
    let mut sorted = enabled.clone();
    sorted.sort();
    sorted.dedup();

    assert_eq!(
        sorted.len(),
        17,
        "the engine's 19 names minus the `subagent`/`list_agents` guard — the set a \
         host-less parent handed its child BEFORE this fix, unchanged: {enabled:?}"
    );
    assert_eq!(
        sorted.len(),
        enabled.len(),
        "the composed set carries no duplicate name: {enabled:?}"
    );
    assert!(
        !enabled
            .iter()
            .any(|t| t == "subagent" || t == "list_agents"),
        "the guard still applies: {enabled:?}"
    );
}

/// THE TWO HOPS COMPOSED: the resolver's whole-tool `deny` drop, and the CHILD's
/// actual `enabledTools`.
///
/// # Why this test exists
///
/// Nothing in the crate joined these two hops. The resolver-side tests assert
/// `resolve_agent_launch`'s returned `launch.tools`; the `session-update` tests
/// assert a child's advertised set for a wire whose `launch` came from a FIXTURE
/// prompt. The four recognised keys with an advertised `tool_specs()` twin and
/// no `POLICIED_TOOLS` entry (`ask`, `read_skill`, `web_search`,
/// `fetch_content`) live entirely on this route — their whole-tool `deny` has NO
/// gate verdict (`policed_direction` does not name them), so the drop out of the
/// resolver IS their enforcement. A drop that never reached a real child's
/// `enabled_tools` would be a deny that enforces nothing at all, and no existing
/// test would notice.
///
/// # What it does NOT assert
///
/// It asserts the child's `enabledTools` only — NOT the `tool not enabled: <name>`
/// refusal. That wording is pinned by `harness::loop::tests::tools_enabled` for
/// the names that DO have `enabled_tools` cases there (`bash` / `ls` /
/// `mark_ready`, plus the `dispatch_subagent` alias for `subagent`; `read`
/// appears there as the enabled-side contrast), and the predicate behind it is
/// name-generic (`is_tool_enabled`), so it holds for these four by construction
/// rather than by a per-name pin. This test therefore deliberately stops at the
/// child's `enabled_tools` rather than restating a refusal for `ask` /
/// `read_skill` / `web_search` / `fetch_content`. A name absent from
/// `enabled_tools` is the
/// observable this route produces; the refusal's wording belongs to the
/// executor's test file, and repeating it here would name this test for an
/// assertion its body does not make.
///
/// # Why the wire is built INLINE (the fixture trap)
///
/// `started_payload_for_empty_parent_wire`'s docblock names it: `src/fixtures/worker.rs`
/// hardcodes `parent_enabled_tools`, so no fixture arm can carry the input a
/// given branch reads. Same trap one field over: that helper also hardcodes
/// `launch: LaunchConfig::default()`, so NO existing fixture arm can carry a
/// `launch.tools` NARROWED BY THE DENY. The wire is therefore composed here —
/// `resolve_agent_launch`'s real output, handed to `dispatch_subagent` the way
/// the helper hands in its own — and the observable is the
/// `subagent-session-started` payload's `enabledTools`, which `subagent_flow.rs`
/// writes as the child's resolved set (`child_tools`) verbatim.
#[tokio::test]
async fn a_dropped_advertised_twin_is_absent_from_the_child_s_enabled_tools() {
    use crate::harness::launch::{resolve_agent_launch, OverrideLayer};
    use fulcrum_harness_coding::agents::{AgentDefinition, AgentScope};
    use fulcrum_harness_coding::definition_permission::{Action, PermissionBlock, Rules, ToolKey};

    // The `Model` literal follows `test_env`'s nested `model` (the helpers
    // `def_with` / `fake_model` live in the PRIVATE `harness::launch::tests`
    // module and are not reachable from here — naming either from this module
    // does not resolve).
    fn model(id: &str) -> Model {
        Model {
            id: id.to_string(),
            provider: "fake".to_string(),
            base_url: "http://fake/v1".to_string(),
            api_key: "k".to_string(),
            context_window: 100_000,
            cost_per_mtok_in: 0.0,
            cost_per_mtok_out: 0.0,
            supports_tools: true,
            supports_thinking: false,
            thinking_levels: Vec::new(),
            api: Some("openai-completions".to_string()),
        }
    }

    let denied = ["ask", "read_skill", "web_search", "fetch_content"];

    // The definition: a `tools:` list naming the survivor PLUS all four twins,
    // and a `permission:` block denying all four whole-tool.
    let def = AgentDefinition {
        name: "scout".to_string(),
        description: "Fast recon.".to_string(),
        model: None,
        thinking: None,
        tools: Some(
            std::iter::once("bash")
                .chain(denied.iter().copied())
                .map(str::to_string)
                .collect(),
        ),
        permission: Some(PermissionBlock {
            tools: vec![
                (ToolKey::Ask, Rules::whole_tool(Action::Deny)),
                (ToolKey::ReadSkill, Rules::whole_tool(Action::Deny)),
                (ToolKey::WebSearch, Rules::whole_tool(Action::Deny)),
                (ToolKey::FetchContent, Rules::whole_tool(Action::Deny)),
            ],
        }),
        frontmatter_notes: Vec::new(),
        system_prompt: "You are a scout.".to_string(),
        scope: AgentScope::Space,
        path: "/tmp/scout.md".to_string(),
        shadowed: Vec::new(),
    };
    // The hop the fixture cannot express: the resolver's OWN output.
    let catalog = ModelCatalog {
        models: vec![model("m1")],
        ..Default::default()
    };
    let resolved = resolve_agent_launch(
        &LaunchConfig::default(),
        &def,
        &OverrideLayer { global: None },
        &catalog,
        &[],
        None,
    );
    // The seam is real: the resolver DID drop all four and keep `bash`.
    assert_eq!(
        resolved.launch.tools,
        Some(vec!["bash".to_string()]),
        "precondition — the resolver dropped all four denied twins: {:?}",
        resolved.launch.tools
    );

    let parent = "twin-parent";
    let (manager, _crashes, _events, sinks) = make_manager(Some(Duration::from_secs(30)));
    let sink_events = register_sink(&sinks, parent);
    manager
        .attach(parent, &test_env(parent, None))
        .await
        .expect("the parent attach completes");
    manager.dispatch_subagent(
        parent,
        SubagentDispatchWire {
            id: "twin-drop-1".to_string(),
            parent_session_id: parent.to_string(),
            parent_cwd: "/tmp/space".to_string(),
            // Irrelevant to the arm this exercises (`launch.tools` is `Some`, so
            // the VERBATIM arm runs), but the documented harness convention.
            parent_enabled_tools: Vec::new(),
            agent_name: "scout".to_string(),
            name_resolution: AgentNameResolution::Matched,
            // HOP 1 → HOP 2: the resolver's narrowed launch, verbatim.
            launch: resolved.launch,
            task: "the task".to_string(),
            model_key: "fake/m1".to_string(),
        },
    );

    // Bounded poll (a missing frame is a failure, not a hang).
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let got: Vec<(String, Value)> = sink_events
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if got.iter().any(|(e, _)| e == "subagent-session-started")
            || tokio::time::Instant::now() >= deadline
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let got: Vec<(String, Value)> = sink_events
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    let started = got
        .iter()
        .find(|(e, _)| e == "subagent-session-started")
        .map(|(_, p)| p.clone())
        .expect("the `subagent-session-started` fired on the parent's sink");
    manager.detach(parent);

    let enabled: Vec<String> = started["enabledTools"]
        .as_array()
        .expect("`enabledTools` is an array")
        .iter()
        .map(|t| {
            t.as_str()
                .expect("every entry is a name string")
                .to_string()
        })
        .collect();

    assert!(
        enabled.iter().any(|t| t == "bash"),
        "the name the deny did NOT touch is on the child: {enabled:?}"
    );
    for name in denied {
        assert!(
            !enabled.iter().any(|t| t == name),
            "`{name}` is absent from the child's `enabledTools` — the whole-tool \
             deny on an unpoliced key is enforced ONLY by this drop, so a name \
             that survives here means the deny enforces nothing: {enabled:?}"
        );
    }
}
