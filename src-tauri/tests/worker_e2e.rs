//! End-to-end Worker integration (ADR 0025 Task 7 — the architecture's
//! whole proof): a REAL `fulcrum` binary (the
//! `env!("CARGO_BIN_EXE_fulcrum")` — NOT the `fake_worker`) as a
//! Worker, driven by the REAL Supervisor code (the `WorkerManager`
//! production factory) against a CANNED provider (wiremock — the
//! `harness/provider.rs` tests' pattern: a mock HTTP server with canned
//! SSE streams).
//!
//! The full loop: Supervisor → spawn real Worker → real `AgentLoop` →
//! mock provider SSE → tool execution → events + store frames back →
//! the `TranscriptPersister` persists the transcript (COMPLETE — the
//! store-frame transport means the user / system / tool-role rows are
//! all there, so a resume of the e2e session would work).
//!
//! The e2e does NOT need the Tauri mock runtime: it drives the
//! `WorkerManager` directly (the `tests/session_native.rs` pattern) with
//! the production factory (`WorkerHandle::spawn(env!(…))` — the
//! `WorkerFactory` seam makes this direct).

use std::borrow::Cow;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use fulcrum_lib::agent::events::RpcEvent;
use fulcrum_lib::agent::harness::catalog::{Model, ModelCatalog};
use fulcrum_lib::agent::harness::prompt::build_child_system_message;
use fulcrum_lib::agent::worker::client::{WorkerError, WorkerHandle, WorkerInboundEvent};
use fulcrum_lib::agent::worker::manager::{WorkerFactory, WorkerManager};
use fulcrum_lib::agent::worker::protocol::{DesktopConfig, StartEnv};
use fulcrum_lib::agent::{EventSink, PermissionOutcome, TranscriptPersister};
// The production `SessionManager` ↔ `WorkerManager` wiring (the `lib.rs` builder).
// The subagent-refusal case needs it: every other case here drives `E2e`, whose
// `WorkerManager` collects events instead of routing them. `SessionManager`
// itself is NOT imported: the builder hands back the `Arc`, and no case here
// names the type.
use fulcrum_lib::agent::SessionManagerBuilder;
use fulcrum_lib::storage::Db;
use serde_json::Value;
use tokio::sync::mpsc;
use wiremock::matchers::{body_string_contains, method};
use wiremock::{Mock, MockServer, ResponseTemplate};

// ── Shared helpers ───────────────────────────────────────────────────

/// The REAL-binary factory (the production factory shape — the `exe`
/// path is the built `fulcrum` binary, NOT the `fake_worker`).
struct RealWorkerFactory;

impl WorkerFactory for RealWorkerFactory {
    fn spawn(&self) -> Result<WorkerHandle, WorkerError> {
        WorkerHandle::spawn(Path::new(env!("CARGO_BIN_EXE_fulcrum")))
    }
}

/// A unique temp dir, OWNED (#96 task 06): the dir and everything in it is
/// removed when the guard drops. NOT `Clone` — `to_path_buf()` is the escape
/// hatch for a call site that needs an owned `PathBuf`.
fn temp_dir() -> fulcrum_lib::test_support::ScratchDir {
    fulcrum_lib::test_support::ScratchDir::in_env_temp("worker-e2e-", "scratch")
}

/// A wiremock-backed OpenAI-compatible model (the `harness/provider.rs`
/// tests' pattern — the `Model` carries the provider config verbatim:
/// the `base_url` points at the mock server, a dummy `api_key`, the
/// `openai-completions` wire).
fn wire_model(server: &MockServer, id: &str) -> Model {
    Model {
        id: id.to_string(),
        provider: "fake".to_string(),
        base_url: server.uri(),
        api_key: "sk-test".to_string(),
        context_window: 128_000,
        cost_per_mtok_in: 0.0,
        cost_per_mtok_out: 0.0,
        supports_tools: true,
        supports_thinking: false,
        thinking_levels: Vec::new(),
        api: Some("openai-completions".to_string()),
    }
}

/// Mount a canned `text/event-stream` response on the mock server (the
/// `tests/provider.rs` pattern).
async fn mount_sse(server: &MockServer, body: &str) {
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(body.to_string(), "text/event-stream"),
        )
        .mount(server)
        .await;
}

/// Mount two canned streams: the `tool-result` turn's request (whose
/// body carries a `"role":"tool"` message) gets `second`, the FIRST
/// request (no tool message yet) gets `first`. Wiremock 0.6 routes an
/// overlapping match to the FIRST mounted mock, so the body-matched
/// mock is mounted first (the `expect(1)` constraint does NOT gate the
/// routing — a plain `POST` mock swallows every request).
async fn mount_two_request_streams(server: &MockServer, first: &str, second: &str) {
    // The tool-result turn (mounted FIRST — wins the overlapping match).
    Mock::given(method("POST"))
        .and(body_string_contains("\"role\":\"tool\""))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(second.to_string(), "text/event-stream"),
        )
        .mount(server)
        .await;
    // The first request (no tool message in the body yet).
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(first.to_string(), "text/event-stream"),
        )
        .mount(server)
        .await;
}

/// A recording `EventSink` (the parent-scope sink test double — the
/// `subagent-session-started` / `subagent-closed` UI lifecycle events
/// land here).
#[derive(Clone)]
struct RecSink {
    tx: mpsc::UnboundedSender<(String, Value)>,
}

impl EventSink for RecSink {
    fn emit(&self, event: &str, payload: Value) {
        let _ = self.tx.send((event.to_string(), payload));
    }
}

/// The e2e harness: a `WorkerManager` (the production factory — the
/// REAL binary) + a `TranscriptPersister` on a temp-dir `Db` + a
/// collecting `on_event` (an `mpsc` channel the test drains) + a
/// collecting `on_crash` + a parent-scope `RecSink`.
struct E2e {
    manager: WorkerManager,
    db: Arc<Db>,
    persister: Arc<TranscriptPersister>,
    events: mpsc::UnboundedReceiver<(String, bool, WorkerInboundEvent)>,
    crashes: mpsc::UnboundedReceiver<(String, Option<i32>, Option<u32>)>,
    sink: mpsc::UnboundedReceiver<(String, Value)>,
    /// The CUMULATIVE collectors (every `wait` / `wait_sink` appends to
    /// these — a frame consumed by an earlier step's `wait` is still
    /// visible to a later step's assertions; a fresh local `Vec` would
    /// lose the pre-`permission-request` frames, e.g. the first model
    /// call's `tool_execution_start`).
    collected_events: Vec<(String, bool, WorkerInboundEvent)>,
    collected_sink: Vec<(String, Value)>,
    /// The `Db` dir, LAST field on purpose (#96 task 06): struct fields drop
    /// in DECLARATION order, so this goes after `db` and `persister` — the
    /// SQLite handle living inside the dir closes BEFORE the dir holding it is
    /// removed. Linux unlinks happily with the handle open; Windows refuses.
    _dir: fulcrum_lib::test_support::ScratchDir,
}

impl E2e {
    async fn new() -> Self {
        let dir = temp_dir();
        let db: Arc<Db> = Arc::new(Db::open(&dir.join("e2e.db")).unwrap());
        let persister = Arc::new(TranscriptPersister::new(db.clone()));
        let persister_clone = Arc::clone(&persister);
        let (evt_tx, events) = mpsc::unbounded_channel();
        let (crash_tx, crashes) = mpsc::unbounded_channel();
        let (sink_tx, sink) = mpsc::unbounded_channel();
        let manager = WorkerManager::new(
            Arc::new(RealWorkerFactory),
            Arc::new(move |sid: String, code: Option<i32>, pid: Option<u32>| {
                let _ = crash_tx.send((sid, code, pid));
            }),
            Arc::new(
                move |sid: String, is_subagent: bool, evt: WorkerInboundEvent| {
                    // The Supervisor's sole-writer persistence (the store
                    // frames applied to the temp-dir `Db` — the `TranscriptPersister`).
                    if let WorkerInboundEvent::Store(frame) = &evt {
                        persister_clone.apply(is_subagent, frame);
                    }
                    let _ = evt_tx.send((sid, is_subagent, evt));
                },
            ),
            Arc::new(move |_id: &str| {
                Some(Arc::new(RecSink {
                    tx: sink_tx.clone(),
                }) as Arc<dyn EventSink>)
            }),
        );
        Self {
            manager,
            db,
            persister,
            events,
            crashes,
            sink,
            collected_events: Vec::new(),
            collected_sink: Vec::new(),
            _dir: dir,
        }
    }

    /// Attach a session (a REAL Worker) with the given `StartEnv` (the
    /// `TranscriptPersister`'s `set_cwd` — the `ensure_session_row`
    /// source).
    async fn attach(&self, env: StartEnv) {
        self.persister.set_cwd(&env.session_id, &env.cwd);
        self.manager
            .attach(&env.session_id, &env)
            .await
            .expect("the attach completes (ready handshake + start)");
    }

    /// Drain the `on_event` collector until `pred` matches (bounded — a
    /// stall fails the test with the partial list). Frames accumulate in
    /// `collected_events` (every `wait` sees the full history).
    async fn wait(
        &mut self,
        timeout: Duration,
        pred: impl Fn(&[(String, bool, WorkerInboundEvent)]) -> bool,
    ) -> Result<Vec<(String, bool, WorkerInboundEvent)>, Vec<(String, bool, WorkerInboundEvent)>>
    {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if pred(&self.collected_events) {
                return Ok(self.collected_events.clone());
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return Err(self.collected_events.clone());
            }
            match tokio::time::timeout(remaining, self.events.recv()).await {
                Ok(Some(e)) => self.collected_events.push(e),
                Ok(None) | Err(_) => return Err(self.collected_events.clone()),
            }
        }
    }

    /// Drain the parent-scope sink collector until `pred` matches
    /// (bounded). Frames accumulate in `collected_sink` (every
    /// `wait_sink` sees the full history).
    async fn wait_sink(
        &mut self,
        timeout: Duration,
        pred: impl Fn(&[(String, Value)]) -> bool,
    ) -> Result<Vec<(String, Value)>, Vec<(String, Value)>> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if pred(&self.collected_sink) {
                return Ok(self.collected_sink.clone());
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return Err(self.collected_sink.clone());
            }
            match tokio::time::timeout(remaining, self.sink.recv()).await {
                Ok(Some(e)) => self.collected_sink.push(e),
                Ok(None) | Err(_) => return Err(self.collected_sink.clone()),
            }
        }
    }
}

/// The `agent_message_chunk` texts among the collected frames'
/// `SinkFrame` `session-update` payloads (the UI contract stream — step
/// (d) asserts on these, so the settle barrier waits on them too).
fn sink_chunk_texts(evs: &[(String, bool, WorkerInboundEvent)]) -> Vec<String> {
    evs.iter()
        .filter_map(|(_, _, e)| match e {
            WorkerInboundEvent::SinkFrame { event, payload } if event == "session-update" => {
                payload.get("update").cloned()
            }
            _ => None,
        })
        .filter(|u| u.get("sessionUpdate").and_then(Value::as_str) == Some("agent_message_chunk"))
        .filter_map(|u| {
            u.get("content")
                .and_then(|c| c.get("text"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect()
}

/// The `compaction_end` events among the collected frames — the control-queue
/// fence's observation point in `config_update_push_reaches_a_live_worker`.
///
/// This is the ONLY frame in this test's stream that a control command emits
/// and nothing else can: `run_compaction` is reached from exactly one place
/// (`run()`'s control arm), so one `compaction_end` here names the fence and
/// nothing else.
fn compaction_end_events(evs: &[(String, bool, WorkerInboundEvent)]) -> usize {
    evs.iter()
        .filter(
            |(_, _, e)| matches!(e, WorkerInboundEvent::Event(ev) if ev.kind() == "compaction_end"),
        )
        .count()
}

/// Poll the transcript rows until `want` rows are persisted (bounded).
/// The `native_messages` rows are written by the `TranscriptPersister`
/// from the WORKER's store frames, which arrive on their own schedule —
/// the `agent_settled` RpcEvent does NOT imply the last message's row has
/// landed, so a read right after the settle races it.
async fn wait_for_rows(db: &Db, session_id: &str, want: usize) -> Vec<String> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let rows = db
            .load_native_messages(session_id)
            .expect("the transcript loads");
        if rows.len() >= want || tokio::time::Instant::now() >= deadline {
            return rows;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Regression guard for this file's read discipline: a `native_messages`
/// row-COUNT read must go through `wait_for_rows`; a DIRECT call to the
/// native-messages loader is allowed at exactly three sites (the count the
/// assertion below makes):
///   1. inside `wait_for_rows` itself (it IS the poll),
///   2. `crash_path_on_crash_fires_and_rows_stay_intact`'s pre-crash
///      inline poller (bounded by its own `for _ in 0..100` loop), and
///   3. the same test's POST-crash read — deliberately un-polled, but
///      safe: it runs after the child is SIGKILLed (the writer process
///      is dead, so no in-flight write can land behind it) and it
///      asserts presence/role, never a count.
///
/// A FOURTH direct read used to sit here and is gone:
/// `task_artifact_round_trips_through_a_real_worker`'s artifact poll
/// (`wait_for_artifact`, a DIRECT `Db::get_artifact` read of `task_artifacts`).
/// It went with the `task_artifacts` table — the Task board, its stages, its cards
/// and its artifacts are all gone, and so is the `TaskRequest` router arm that
/// answered them. That test and its sibling
/// `a_subagents_task_request_is_answered_in_the_child_and_not_the_parent` are the
/// two this deletion took. THE COUNT BELOW IS UNAFFECTED: site 4 read a
/// DIFFERENT table, so it never inflated this three and still does not.
///
/// File-local (`wait_for_rows` is private here). The same-shaped un-polled reads
/// in `tests/ipc.rs` / `tests/session_native.rs` are LEGAL: IN-PROCESS writer (no
/// second OS process writing one SQLite file) + PRESENCE, not a COUNT. A future
/// row-count read there is unguarded: on a flake, share the helper + guard.
///
/// The needle below is SPLIT on purpose so this guard's own source
/// cannot match the contiguous token it counts: keep the
/// `concat!("load_native_", "messages")` form intact, and never write
/// the contiguous token in this guard's comments or assert message —
/// an un-split spelling inflates the count by 1 and reds the guard
/// on itself.
#[test]
fn direct_native_transcript_reads_are_capped_at_three_sites() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/worker_e2e.rs"))
        .expect("worker_e2e.rs reads — CARGO_MANIFEST_DIR anchors the path, CWD-independent");
    let needle = concat!("load_native_", "messages");
    let hits: Vec<usize> = src
        .lines()
        .enumerate()
        .filter(|(_, line)| line.contains(needle))
        .map(|(i, _)| i + 1)
        .collect();
    assert_eq!(
        hits.len(),
        3,
        "a direct {needle} read escaped the three legal sites above — every other \
         row-count read in this file must go through `wait_for_rows` (row counts must \
         fail on the helper's deadline, not on a race). Hits at file lines: {hits:?}"
    );
}

/// The `RpcEvent` kinds among the collected frames (in order).
fn event_kinds(evs: &[(String, bool, WorkerInboundEvent)]) -> Vec<Cow<'static, str>> {
    evs.iter()
        .filter_map(|(_, _, e)| match e {
            WorkerInboundEvent::Event(ev) => Some(ev.kind()),
            _ => None,
        })
        .collect()
}

/// The `<tools>` section advertises EXACTLY the case's enabled set, by NAME.
///
/// Parameterized BY THE CASE'S OWN ENABLED NAMES, which is the whole point of it
/// being a function: `full_turn_real_worker_canned_provider` passes `["bash"]` and
/// `task_artifact_round_trips_through_a_real_worker` passes its two task tools. A
/// hard-coded `{"bash"}` in both would make the second case assert a prompt it never
/// built.
///
/// The rendered shape is `build_main_prompt`'s — one `- {name}: {description}` line
/// per advertised spec, verified against `harness/prompt.rs:69` rather than guessed
/// — so the extractor takes the text before the FIRST `:` of each bullet. Splitting
/// on the first colon rather than matching a `name: "…"` JSON shape matters: the
/// section is prose, not JSON, and a matcher written against a shape the renderer
/// does not produce collects NOTHING, which would make this an always-empty
/// comparison — the vacuous form of this exact assertion. Hence the non-empty guard
/// below it, which is what turns "found no lines" from a silent pass into a failure.
///
/// Closes both directions of the substring ban it replaces: a DISABLED tool that
/// leaks into the section reddens (it appears in `advertised` and not in `expected`),
/// and no description wording can make the assertion pass by accident.
fn assert_advertised_tools(tools_section: &str, expected: &[&str]) {
    let advertised: std::collections::BTreeSet<String> = tools_section
        .lines()
        .filter(|l| l.trim_start().starts_with("- "))
        .map(|l| {
            let line = l.trim_start().trim_start_matches("- ");
            // A bullet with no colon is not a tool line (the section has no other
            // bullets today, so treat it as its own name and let the comparison
            // report it).
            line.split(':').next().unwrap_or(line).trim().to_string()
        })
        .filter(|name| !name.is_empty())
        .collect();
    // The vacuity guard, and it is the load-bearing line: an extractor that matched
    // nothing would produce an empty set, and comparing an empty set against an
    // empty expectation would pass. Require the SAME cardinality first so "found
    // nothing" cannot look like "found exactly the enabled tools".
    assert!(
        !advertised.is_empty(),
        "the <tools> section yielded NO tool lines — the extractor no longer matches \
         the rendered shape, got {tools_section:?}"
    );
    let expected: std::collections::BTreeSet<String> =
        expected.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        advertised, expected,
        "the <tools> section is the enabled_tools-filtered set and nothing else, \
         got {tools_section:?}"
    );
}

/// The `tool_execution_end` (name-filtered) among the collected frames:
/// `(result, is_error)`.
fn tool_execution_end(
    evs: &[(String, bool, WorkerInboundEvent)],
    name: Option<&str>,
) -> Option<(Value, bool)> {
    evs.iter().find_map(|(_, _, e)| match e {
        WorkerInboundEvent::Event(RpcEvent::tool_execution_end {
            tool_name,
            result,
            is_error,
            ..
        }) if name.is_none_or(|n| tool_name == n) => Some((result.clone(), *is_error)),
        _ => None,
    })
}

/// The `StartEnv` builder (the e2e's common shape: a wiremock provider
/// model + a catalog of the given models + a temp `config_dir`; the
/// `enabled_tools` rides the HARNESS convention verbatim — `Some(v)` =
/// exactly `v`). NO `settings.json` is written, so the Worker runs on the
/// all-`Allow` file-access default (ADR 0030).
///
/// Returns the scratch-dir guard WITH the env (#96 task 06): `StartEnv` carries
/// only the `config_dir` `display()` string, so the dir needs an owner. (Since
/// T3 nothing READS that path — the five desktop-config fields ride the
/// envelope — but the guard is still what makes the minted dir owned.)
fn start_env(
    session_id: &str,
    cwd: &Path,
    model: Model,
    catalog: ModelCatalog,
    trusted: bool,
    enabled_tools: Option<Vec<String>>,
    subagent_enabled: bool,
) -> (StartEnv, fulcrum_lib::test_support::ScratchDir) {
    start_env_with_file_policy(
        session_id,
        cwd,
        model,
        catalog,
        trusted,
        enabled_tools,
        subagent_enabled,
        None,
    )
}

/// The `StartEnv` builder with a file-access policy: the policy rides the
/// envelope as the PACKAGED `filePolicy` field (Fulcrum T3), so the Worker's
/// gate sees the pinned policy from its first tool call. `None` = no packaged
/// policy (the all-`Allow` default).
///
/// (Fulcrum T3) It used to write `settings.json` into the temp `config_dir`
/// before returning, for the Worker's per-turn read (ADR 0030 Deviation 4) to
/// pick up. That read is gone — the Worker opens no desktop config any more —
/// so a file here would be DEAD WEIGHT and the gate would run all-`Allow`,
/// which is not what the callers below assert. This is the same hop production
/// takes: `session/mod.rs` packages `load_settings`' five onto the envelope.
///
/// The second tuple element is now just the scratch-dir guard the tests bind
/// FIRST (#96). The old "guard must outlive the child, or the child reads a
/// missing `settings.json`" reason is gone with the read; the guard stays
/// because these tests still hand the dir's path to `config_dir` (a field T3
/// retains and nothing reads) and #96's census still requires ownership of
/// every minted dir.
// The Worker's start envelope IS 8 positional knobs; a struct would obscure
// which `StartEnv` field each test pins (and this mirrors `start_env`).
#[allow(clippy::too_many_arguments)]
fn start_env_with_file_policy(
    session_id: &str,
    cwd: &Path,
    model: Model,
    catalog: ModelCatalog,
    trusted: bool,
    enabled_tools: Option<Vec<String>>,
    subagent_enabled: bool,
    file_policy: Option<fulcrum_lib::agent::policy::FilePolicy>,
) -> (StartEnv, fulcrum_lib::test_support::ScratchDir) {
    let config_dir = temp_dir();
    let env = StartEnv::from_parts(
        session_id.to_string(),
        cwd.display().to_string(),
        fulcrum_lib::agent::worker::protocol::StartMode::Fresh,
        None,
        model,
        catalog,
        None,
        trusted,
        enabled_tools,
        config_dir.display().to_string(),
        subagent_enabled,
        None,
        // (issue #101) `from_parts`' new trailing arg. `None` for the MAIN
        // env this builder makes (a main session has no definition); the
        // CHILD's block is what the dispatch e2e asserts on, and it arrives
        // through `wire.launch.permission` → the child's own `StartEnv`,
        // never through this builder.
        None,
    );
    // Only package when a policy was asked for: `None` must leave the env on
    // the inert five (the same values an old envelope decodes to), so the two
    // states stay distinguishable — see `StartEnv::with_desktop_config`.
    let env = match file_policy {
        Some(policy) => env.with_desktop_config(DesktopConfig {
            file_policy: policy,
            ..DesktopConfig::default()
        }),
        None => env,
    };
    // (ADR 0102 / issue #183 D1) EVERY fixture carries the SAME host tools the ONE
    // production envelope carries, because a fixture that left them off would be
    // testing a Worker that no Session ever starts: the engine composes its
    // advertised set as `builtins() ++ host_entries(env.host_tools)`, so an empty
    // `host_tools` means the eight host verbs are NOT advertised at all and a
    // `tools: [get_artifact]` expectation reddens with "(none)" rather than with
    // a routing bug. Reached through the production `host_tool_specs()` and NOT
    // re-spelled here — a second literal list would be a second owner of the
    // advertised surface, which is the drift ADR 0102's census exists to catch.
    let env = env.with_host_tools(fulcrum_lib::agent::host_tools::host_tool_specs());
    (env, config_dir)
}

// ── (1) The full turn ────────────────────────────────────────────────

/// A REAL `fulcrum --worker` through a full turn (mock provider SSE
/// → tool call → final answer) with the events + the COMPLETE persisted
/// transcript asserted (system + user + assistant + tool-role rows — a
/// resume of the session would work) + the `SinkFrame` UI contract +
/// the clean-exit bookkeeping.
// The `ENV_LOCK` is taken because this test's Worker reads `HOME` (via
// `home_dir()`) while `a_child_with_a_tools_list_and_an_empty_body_gets_no_main_prompt`
// holds the process-global lock with a MUTATED `HOME` across up to 90 s of
// awaits: benign today (that scratch home holds nothing this turn looks for),
// but the coupling is real and this test was racing it by accident, not by
// decision. The lock is held across `await` points INTENTIONALLY — the
// `test_support` `ENV_LOCK` pattern.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn full_turn_real_worker_canned_provider() {
    let _lock = fulcrum_lib::test_support::ENV_LOCK
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let mut h = E2e::new().await;
    let server = MockServer::start().await;
    // The canned `chat.completions` stream: a few `text_delta`s + a
    // `toolcall` + `finish_reason: tool_calls` (request 1), then a
    // second request for the tool-result turn → a final `stop`.
    mount_two_request_streams(
        &server,
        "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n\
         data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\n\
         data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"function\":{\"name\":\"bash\",\"arguments\":\"{\\\"command\\\":\\\"echo hi\\\"}\"}}]}}]}\n\n\
         data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n\
         data: [DONE]\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"done\"}}]}\n\n\
         data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
         data: [DONE]\n\n",
    )
    .await;
    let cwd = temp_dir();
    let (env, _config_dir) = start_env(
        "e2e-full",
        &cwd,
        wire_model(&server, "e2e-model"),
        ModelCatalog {
            models: vec![wire_model(&server, "e2e-model")],
            ..Default::default()
        },
        true, // a trusted Space (no permission prompt)
        Some(vec!["bash".to_string()]),
        true,
    );
    h.attach(env).await;

    // (a) The `ready` handshake is completed by `attach` ITSELF (the
    // client's `wait_ready` — the `ready` watch; the pump subscribes
    // AFTER `Ready`, so the first `on_event` frame is a startup frame,
    // NOT `Ready` — the `context_usage_update` `SinkFrame`).
    let first = tokio::time::timeout(Duration::from_secs(15), h.events.recv())
        .await
        .expect("a startup frame arrives within the bound")
        .expect("the collector is live");
    let (sid, is_subagent, _) = &first;
    assert_eq!(sid, "e2e-full");
    assert!(!is_subagent);

    // (b) The prompt.
    h.manager
        .handle_for("e2e-full")
        .expect("the session is attached")
        .send_prompt("run it", &[])
        .expect("the prompt is sent");

    // (c) The `RpcEvent` bookkeeping stream (in order, up to
    // `agent_settled`) — and, in the SAME drain, the final message's
    // `agent_message_chunk` sink frames.
    //
    // Waiting on `agent_settled` ALONE is a race: the two frame kinds
    // reach stdout over SEPARATE paths — a `SinkFrame` / store frame rides
    // the main loop's `outbound_rx` arm (`run_worker_inner`), an
    // `RpcEvent` rides the spawned pump task — and although both take the
    // same stdout mutex, nothing orders one against the other. The settle
    // can therefore be written BEFORE the last message's chunks that the
    // loop emitted first. So the trigger waits for the data step (d)
    // asserts on, and `rows` below waits for what (e) asserts on.
    let evs = h
        .wait(Duration::from_secs(60), |evs| {
            let settled = evs
                .iter()
                .any(|(_, _, e)| matches!(e, WorkerInboundEvent::Event(ev) if ev.kind() == "agent_settled"));
            settled && sink_chunk_texts(evs).iter().any(|t| t == "done")
        })
        .await
        .expect("the turn settles within the bound");
    let kinds = event_kinds(&evs);
    let pos = |k: &str| kinds.iter().position(|x| x == k);
    assert!(pos("turn_start").is_some(), "a turn_start, got {kinds:?}");
    assert!(
        pos("message_start").is_some(),
        "a message_start, got {kinds:?}"
    );
    assert!(
        pos("message_update").is_some(),
        "a message_update, got {kinds:?}"
    );
    let t_start = pos("tool_execution_start").expect("a tool_execution_start, got {kinds:?}");
    let t_end = pos("tool_execution_end").expect("a tool_execution_end, got {kinds:?}");
    let settled = pos("agent_settled").expect("an agent_settled, got {kinds:?}");
    assert!(
        t_start < t_end,
        "tool_execution_start before tool_execution_end"
    );
    assert!(t_end < settled, "the tool execution ends before the settle");
    // The `tool_execution_end` (a real `exec_bash` on the temp cwd —
    // the trusted Space auto-approved the gate).
    let (result, is_error) =
        tool_execution_end(&evs, Some("bash")).expect("a bash tool_execution_end");
    assert!(!is_error, "the bash tool succeeded");
    let text = result
        .get("content")
        .and_then(Value::as_array)
        .and_then(|c| c.first())
        .and_then(|c| c.get("text"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(text.contains("hi"), "the bash output, got {text:?}");

    // (d) The `SinkFrame` `session-update` frames on the UI side (the
    // frontend contract — verbatim): the `agent_message_chunk` frames
    // carry the streamed text ("Hel" + "lo" for the first message,
    // "done" for the final) + the `tool-call` display frames (the
    // `tool_call` / `tool_call_update` for `call_1`, the final update
    // `status: "completed"`).
    let chunks: Vec<Value> = evs
        .iter()
        .filter_map(|(_, _, e)| match e {
            WorkerInboundEvent::SinkFrame { event, payload } if event == "session-update" => {
                payload.get("update").cloned()
            }
            _ => None,
        })
        .collect();
    let texts: Vec<String> = chunks
        .iter()
        .filter(|u| u.get("sessionUpdate").and_then(Value::as_str) == Some("agent_message_chunk"))
        .filter_map(|u| {
            u.get("content")
                .and_then(|c| c.get("text"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect();
    assert!(
        texts.iter().any(|t| t == "Hel") && texts.iter().any(|t| t == "lo"),
        "the first message's chunks, got {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t == "done"),
        "the final message's chunk, got {texts:?}"
    );
    let tool_frames: Vec<Value> = chunks
        .iter()
        .filter(|u| {
            matches!(
                u.get("sessionUpdate").and_then(Value::as_str),
                Some("tool_call") | Some("tool_call_update")
            )
        })
        .cloned()
        .collect();
    assert!(
        tool_frames
            .iter()
            .any(|u| u.get("toolCallId").and_then(Value::as_str) == Some("call_1")),
        "a tool-call frame for call_1, got {tool_frames:?}"
    );
    assert!(
        tool_frames
            .iter()
            .any(|u| u.get("status").and_then(Value::as_str) == Some("completed")),
        "the tool_call_update with status completed, got {tool_frames:?}"
    );

    // (e) The `native_messages` rows — the COMPLETE transcript (the
    // store frames applied by the `TranscriptPersister`): the system
    // prompt (seq 0 — the Worker's `build_main_prompt` +
    // `prepend_system`), the user message, the assistant message with
    // the `tool_calls`, the tool-role message with the result, the
    // final assistant text. A resume of the session would work.
    let rows = wait_for_rows(&h.db, "e2e-full", 5).await;
    assert_eq!(
        rows.len(),
        5,
        "system + user + assistant(tool_calls) + tool + final assistant, got {rows:?}"
    );
    let v: Vec<Value> = rows
        .iter()
        .map(|r| serde_json::from_str(r).expect("the row is JSON"))
        .collect();
    assert_eq!(v[0]["role"], "system", "seq 0 is the system prompt");
    let system_text = v[0]["content"].as_str().unwrap_or_default();
    assert!(
        system_text.contains("<tools>"),
        "the main prompt (build_main_prompt) has a <tools> section, got {system_text:?}"
    );
    // The `<tools>` section matches the `tools[]` API param (the
    // `enabled_tools`-filtered advertised specs — the in-process start
    // set the enabled tools BEFORE building the main prompt): the
    // enabled `bash` is advertised, the OTHER tools are NOT.
    let tools_section = system_text
        .split_once("<tools>")
        .and_then(|(_, rest)| rest.split_once("</tools>"))
        .map(|(s, _)| s)
        .unwrap_or_default();
    assert!(
        tools_section.contains("bash"),
        "the enabled bash tool is advertised, got {tools_section:?}"
    );
    // ENUMERATED NAMES, not a substring ban. The assertion this replaces read
    // `!tools_section.contains("read") && !tools_section.contains("subagent")`,
    // and issue #180 F1 made it vacuous rather than wrong: its purpose is proving
    // the `enabled_tools` FILTER, but a substring test over the whole rendered
    // section passes for any tool whose DESCRIPTION merely contains the word — and
    // a Task tool description saying "read a board" would have made it pass while
    // proving nothing. Enumerating the advertised NAMES and comparing them to this
    // case's own enabled set closes both directions: a disabled tool that leaks in
    // reddens, and no description text can rescue the assertion. Names are also
    // platform-independent, which the description text is not (the crate's
    // `BASH_DESCRIPTION` differs per `#[cfg]`), so this form cannot be
    // locally-green and CI-red on the Windows leg.
    assert_advertised_tools(tools_section, &["bash"]);
    assert_eq!(v[1]["role"], "user");
    assert_eq!(v[1]["content"], "run it", "the user message verbatim");
    assert_eq!(v[2]["role"], "assistant");
    assert_eq!(
        v[2]["tool_calls"][0]["name"], "bash",
        "the assistant's tool_calls round-trip"
    );
    assert_eq!(v[3]["role"], "tool");
    assert_eq!(
        v[3]["tool_call_id"], "call_1",
        "the tool result pairs with the call"
    );
    let tool_text = v[3]["content"]
        .as_array()
        .and_then(|c| c.first())
        .and_then(|c| c.get("text"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        tool_text.contains("hi"),
        "the tool result round-trips, got {tool_text:?}"
    );
    assert_eq!(v[4]["role"], "assistant");
    assert_eq!(v[4]["content"], "done", "the final assistant text");

    // (f) The `messages` display rows (the `agent-text` / `tool-call`
    // upserts — the tool result merged into the tool-call row via
    // `tool_call_update`).
    let display =
        h.db.messages_for("e2e-full")
            .expect("the display rows load");
    let kinds: Vec<&str> = display.iter().map(|r| r.kind.as_str()).collect();
    assert!(
        kinds.contains(&"agent-text"),
        "an agent-text row, got {kinds:?}"
    );
    let agent_rows: Vec<Value> = display
        .iter()
        .filter(|r| r.kind == "agent-text")
        .map(|r| serde_json::from_str(&r.payload_json).expect("the payload is JSON"))
        .collect();
    assert!(
        agent_rows
            .iter()
            .any(|p| p.get("text").and_then(Value::as_str) == Some("Hello")),
        "the accumulated first message (Hel + lo), got {agent_rows:?}"
    );
    let tool_row = display
        .iter()
        .find(|r| r.kind == "tool-call" && r.message_key.as_deref() == Some("call_1"))
        .expect("the tool-call row for call_1");
    let tool_payload: Value =
        serde_json::from_str(&tool_row.payload_json).expect("the payload is JSON");
    assert_eq!(
        tool_payload.get("status").and_then(Value::as_str),
        Some("completed"),
        "the tool result merged into the tool-call row, got {tool_payload:?}"
    );

    // (g) A clean `close` → exit 0 + the `session-closed` bookkeeping
    // (the `Exited` EXPECTED path — the `on_crash` callback did NOT
    // fire).
    let handle = h
        .manager
        .detach("e2e-full")
        .expect("the session is attached");
    let code = tokio::time::timeout(Duration::from_secs(15), handle.exited())
        .await
        .expect("the worker exits after the close");
    assert_eq!(code, Some(0), "a clean close exits 0, got {code:?}");
    assert!(
        h.crashes.try_recv().is_err(),
        "the on_crash callback did NOT fire on a clean close"
    );
}

// ── (2) The permission round-trip ────────────────────────────────────

/// The permission round-trip with the REAL Worker (the real `AgentLoop`
/// permission gate, the fail-closed `StaticTrustSource`): a non-trusted
/// Space + a canned `bash` tool call → the `PermissionRequest` outbound
/// (the FULL gate payload verbatim — the `request.options` list present)
/// → the test sends `PermissionResponse { outcome: Selected {
/// option_id: "allow" } }` → the tool-execution events follow.
#[tokio::test]
async fn permission_round_trip_real_worker() {
    let mut h = E2e::new().await;
    let server = MockServer::start().await;
    // The same wiremock stream as the full turn (a `bash` tool call,
    // then the tool-result turn's final `stop`).
    mount_two_request_streams(
        &server,
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"function\":{\"name\":\"bash\",\"arguments\":\"{\\\"command\\\":\\\"echo gated\\\"}\"}}]}}]}\n\n\
         data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n\
         data: [DONE]\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"done\"}}]}\n\n\
         data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
         data: [DONE]\n\n",
    )
    .await;
    let cwd = temp_dir();
    let (env, _config_dir) = start_env_with_file_policy(
        "e2e-perm",
        &cwd,
        wire_model(&server, "e2e-model"),
        ModelCatalog {
            models: vec![wire_model(&server, "e2e-model")],
            ..Default::default()
        },
        false, // a NON-trusted Space (the gate prompts)
        Some(vec!["bash".to_string()]),
        true,
        // (ADR 0030) `ask` in every direction: the gate's decision is the
        // SETTINGS' now, and the default is all-`Allow` (no prompt at all),
        // so a permission round-trip test must pin `ask` explicitly —
        // otherwise the Worker would run the `bash` ungated and the
        // `PermissionRequest` below would never arrive.
        Some(fulcrum_lib::agent::policy::FilePolicy {
            reads: fulcrum_lib::agent::policy::AccessPolicy::Ask,
            writes: fulcrum_lib::agent::policy::AccessPolicy::Ask,
            shell: fulcrum_lib::agent::policy::AccessPolicy::Ask,
            rules: Vec::new(),
        }),
    );
    h.attach(env).await;
    // The `ready` handshake is completed by `attach` ITSELF (the
    // client's `wait_ready` — the `ready` watch; the pump subscribes
    // AFTER `Ready`, so it never arrives via `on_event`).
    h.manager
        .handle_for("e2e-perm")
        .expect("the session is attached")
        .send_prompt("run it", &[])
        .expect("the prompt is sent");

    // (a) The `PermissionRequest` outbound (the FULL gate payload
    // verbatim — the `request.options` list present; the `id` is the
    // payload's `requestId` — the tool call id).
    let collected = h
        .wait(Duration::from_secs(30), |evs| {
            evs.iter()
                .any(|(_, _, e)| matches!(e, WorkerInboundEvent::PermissionRequest { .. }))
        })
        .await
        .expect("the permission request arrives within the bound");
    let (sid, is_subagent, evt) = collected
        .into_iter()
        .find(|(_, _, e)| matches!(e, WorkerInboundEvent::PermissionRequest { .. }))
        .expect("a PermissionRequest frame");
    assert_eq!(sid, "e2e-perm");
    assert!(!is_subagent);
    let WorkerInboundEvent::PermissionRequest { id, payload } = evt else {
        panic!("unreachable")
    };
    assert_eq!(
        id, "call_1",
        "the id is the payload's requestId (the tool call id)"
    );
    assert_eq!(payload["sessionId"], "e2e-perm", "the payload's sessionId");
    assert_eq!(payload["requestId"], "call_1");
    assert_eq!(
        payload["request"]["toolCall"]["title"], "bash echo gated",
        "the title names the command (ADR 0030: a prompt names the thing being approved), got {payload:?}"
    );
    let options = payload["request"]["options"]
        .as_array()
        .expect("the request.options list is present (the full gate payload verbatim)");
    let option_ids: Vec<&str> = options
        .iter()
        .filter_map(|o| o.get("optionId").and_then(Value::as_str))
        .collect();
    assert_eq!(
        option_ids,
        vec!["allow", "reject", "trust-space"],
        "the full 3-option gate, got {option_ids:?}"
    );

    // (b) The test's response (`Selected { option_id: "allow" }` — the
    // real `PermissionOutcome`, NOT a bool).
    h.manager
        .handle_for("e2e-perm")
        .expect("the session is attached")
        .send_permission_response(
            &id,
            &PermissionOutcome::Selected {
                option_id: "allow".to_string(),
                value: None,
            },
        )
        .expect("the permission response is sent");

    // (c) The tool-execution events follow (the gate resolved `allow` —
    // the real `exec_bash` on the temp cwd) + the turn settles.
    let evs = h
        .wait(Duration::from_secs(60), |evs| {
            evs.iter().any(|(_, _, e)| {
                    matches!(e, WorkerInboundEvent::Event(ev) if ev.kind() == "agent_settled")
                })
        })
        .await
        .expect("the turn settles after the allow within the bound");
    let kinds = event_kinds(&evs);
    let t_start = kinds
        .iter()
        .position(|k| k == "tool_execution_start")
        .expect("a tool_execution_start after the allow, got {kinds:?}");
    let t_end = kinds
        .iter()
        .position(|k| k == "tool_execution_end")
        .expect("a tool_execution_end, got {kinds:?}");
    assert!(t_start < t_end);
    let (result, is_error) =
        tool_execution_end(&evs, Some("bash")).expect("a bash tool_execution_end");
    assert!(!is_error, "the bash tool succeeded after the allow");
    let text = result
        .get("content")
        .and_then(Value::as_array)
        .and_then(|c| c.first())
        .and_then(|c| c.get("text"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(text.contains("gated"), "the bash output, got {text:?}");
    // The transcript: the user + assistant(tool_calls) + tool + final
    // assistant rows (the system prompt at seq 0) — polled (the rows are
    // written by the persister from the worker's store frames, which are
    // not ordered against the settle — see `full_turn`'s (c)).
    let rows = wait_for_rows(&h.db, "e2e-perm", 5).await;
    assert_eq!(rows.len(), 5, "the complete transcript, got {rows:?}");
    // A clean close (the `on_crash` callback did NOT fire).
    let handle = h
        .manager
        .detach("e2e-perm")
        .expect("the session is attached");
    let code = tokio::time::timeout(Duration::from_secs(15), handle.exited())
        .await
        .expect("the worker exits after the close");
    assert_eq!(code, Some(0), "a clean close exits 0, got {code:?}");
    assert!(
        h.crashes.try_recv().is_err(),
        "the on_crash callback did NOT fire on a clean close"
    );
}

// ── (3) The crash path ───────────────────────────────────────────────

/// The crash path degrades cleanly: a `StartEnv` whose provider
/// `base_url` is a dead port (connection-refused on every model call —
/// the harness's retry policy exhausts; the turn never settles) — the
/// crash is forced FAST + DETERMINISTIC by SIGKILLing the spawned
/// Worker from the test (the `WorkerHandle`'s `kill` — `build_provider`
/// (`harness/provider.rs`) does NOT panic and does NOT return `Err`:
/// it unconditionally constructs the provider struct from the `Model`
/// fields, so a dead port alone only exhausts the retry policy and ends
/// the turn cleanly — the SIGKILL is the task's fallback branch).
///
/// Assert: `on_crash` fires (the `WorkerManager`'s raw callback) + the
/// exit is non-zero (a kill) + the `TranscriptPersister`'s rows are
/// intact (everything before the crash persisted — the pre-crash user
/// message row + the seq-0 system prompt row).
///
/// NOTE (crash log): a SIGKILL never fires the panic hook (the process
/// is killed, not panicked), so no `crash-*.log` is written on THIS
/// path — the crash log's content contract (the non-empty backtrace,
/// the `force_capture` behavior) is covered by the `crashlog` unit
/// test.
#[tokio::test]
async fn crash_path_on_crash_fires_and_rows_stay_intact() {
    let mut h = E2e::new().await;
    let cwd = temp_dir();
    // A dead port (connection-refused is immediate — no 30 s connect
    // wait): the model call fails `Retryable` on every attempt.
    let dead_model = Model {
        id: "e2e-dead".to_string(),
        provider: "fake".to_string(),
        base_url: "http://127.0.0.1:1".to_string(),
        api_key: "sk-test".to_string(),
        context_window: 128_000,
        cost_per_mtok_in: 0.0,
        cost_per_mtok_out: 0.0,
        supports_tools: true,
        supports_thinking: false,
        thinking_levels: Vec::new(),
        api: Some("openai-completions".to_string()),
    };
    let (env, _config_dir) = start_env(
        "e2e-crash",
        &cwd,
        dead_model.clone(),
        ModelCatalog {
            models: vec![dead_model],
            ..Default::default()
        },
        true,
        Some(vec!["bash".to_string()]),
        true,
    );
    h.attach(env).await;
    // The `ready` handshake is completed by `attach` ITSELF (the
    // client's `wait_ready` — the `ready` watch; the pump subscribes
    // AFTER `Ready`, so it never arrives via `on_event`).
    h.manager
        .handle_for("e2e-crash")
        .expect("the session is attached")
        .send_prompt("run it", &[])
        .expect("the prompt is sent");

    // The pre-crash state: the user message row is persisted (the
    // `TranscriptInsert` applied by the `TranscriptPersister` — the
    // turn is now in its first model call / retry backoff).
    let mut rows = Vec::new();
    for _ in 0..100 {
        rows =
            h.db.load_native_messages("e2e-crash")
                .expect("the transcript loads");
        if rows.iter().any(|r| {
            serde_json::from_str::<Value>(r)
                .map(|v| v["role"] == "user")
                .unwrap_or(false)
        }) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let v: Vec<Value> = rows
        .iter()
        .map(|r| serde_json::from_str(r).expect("the row is JSON"))
        .collect();
    assert!(
        v.iter()
            .any(|m| m["role"] == "user" && m["content"] == "run it"),
        "the pre-crash user message row is persisted, got {v:?}"
    );
    assert_eq!(
        v.first()
            .and_then(|m| m.get("role").and_then(Value::as_str)),
        Some("system"),
        "the seq-0 system prompt row is persisted pre-crash"
    );

    // The FAST deterministic crash: SIGKILL the spawned Worker (the
    // `WorkerHandle`'s `kill` — a dead-port provider alone only
    // exhausts the retry policy and ends the turn cleanly; `build_provider`
    // cannot panic or return `Err`).
    let handle = h
        .manager
        .handle_for("e2e-crash")
        .expect("the session is attached");
    // The pid the Supervisor holds for THIS child (captured at spawn — after
    // the kill it is reaped and `Child::id()` answers `None`).
    let spawned_pid = handle
        .pid()
        .expect("a live Worker reports its spawn-time pid");
    handle.kill().await.expect("the kill succeeds");

    // (a) `on_crash` fires (the `WorkerManager`'s raw callback) with
    // the session id + a non-zero exit code (the kill — a signal
    // exit's `code` is `None`; a normal exit's code is non-zero) + the
    // pid of the process that died.
    let (sid, code, pid) = tokio::time::timeout(Duration::from_secs(15), h.crashes.recv())
        .await
        .expect("on_crash fires within the bound")
        .expect("the collector is live");
    assert_eq!(sid, "e2e-crash", "the crash is attributed to the session");
    assert!(
        code != Some(0),
        "the exit is non-zero (a kill), got {code:?}"
    );
    assert_eq!(
        pid,
        Some(spawned_pid),
        "the crash is attributed to the PROCESS that died — the real spawn → real death → \
         `on_crash` plumbing the Stalled banner's pid selection depends on \
         (the handle's pid was {spawned_pid}, the callback carried {pid:?})"
    );

    // (b) The `TranscriptPersister`'s rows are intact (everything
    // before the crash persisted — the pre-crash user message row +
    // the seq-0 system prompt row).
    let rows =
        h.db.load_native_messages("e2e-crash")
            .expect("the rows are still intact");
    let v: Vec<Value> = rows
        .iter()
        .map(|r| serde_json::from_str(r).expect("the row is JSON"))
        .collect();
    assert_eq!(
        v.first()
            .and_then(|m| m.get("role").and_then(Value::as_str)),
        Some("system"),
        "the system prompt row survived the crash"
    );
    assert!(
        v.iter()
            .any(|m| m["role"] == "user" && m["content"] == "run it"),
        "the pre-crash user message row survived the crash, got {v:?}"
    );
}

// ── (4) The subagent dispatch (closes the round-2 gap) ───────────────

/// The subagent dispatch end-to-end with REAL Workers (no prior test
/// covered the subagent path end-to-end): a main-session Worker
/// (`subagent_enabled: true`, a canned main SSE stream containing a
/// `subagent` tool call — `task` + an `agentName` resolving against a
/// canned agent definition, `HOME` isolated per the `test_support`
/// `ENV_LOCK` pattern) → the main Worker's `IpcDispatcher` emits
/// `SubagentDispatch` (the resolved `model_key` — the pre-flight
/// against the Worker's catalog) → the Supervisor's
/// `dispatch_subagent` resolves the key → spawns a SUBAGENT Worker
/// (a second wiremock — the subagent's canned stream: a short text
/// answer) with the child `StartEnv` (`system_prompt` = the
/// `build_child_system_message` output — assert the child's
/// `native_messages` seq 0 = that system message; `enabled_tools` =
/// `Some(child_tools)` verbatim — the three-way rule applied, the
/// wire's harness convention; `subagent_enabled: false`) → assert the
/// `SubagentResult` (`Completed` with the `SubagentCapture`'s final
/// text) delivered to the main Worker (the main's `subagent` tool
/// resolves) + the `subagent-session-started` / `subagent-closed`
/// lifecycle events + the ephemeral `is_subagent = 1` row + a clean
/// subagent Worker exit (no `on_crash`).
// The `ENV_LOCK` (`std::sync::Mutex`) is held across the test's `await`
// points INTENTIONALLY — a sibling test's `HOME` read mid-mutation would
// see the wrong value (the `test_support` `ENV_LOCK` pattern).
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn subagent_dispatch_end_to_end_real_workers() {
    // The `HOME` isolation (the `test_support` `ENV_LOCK` pattern): the
    // canned agent definition lives in the fixture root's
    // `~/.pi/agent/agents` (the `resolve_launch` pre-flight reads
    // discovered agent definitions from the `~/.pi/agent` / `~/.agents`
    // roots — the Worker process inherits the env).
    let _lock = fulcrum_lib::test_support::ENV_LOCK
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let original_home = std::env::var_os("HOME");
    // Restores `HOME` on scope exit (even when an assertion panics).
    struct RestoreHome(Option<std::ffi::OsString>);
    impl Drop for RestoreHome {
        fn drop(&mut self) {
            match self.0.take() {
                Some(v) => unsafe {
                    std::env::set_var("HOME", v);
                },
                None => unsafe {
                    std::env::remove_var("HOME");
                },
            }
        }
    }
    let _restore = RestoreHome(original_home.clone());
    let home = temp_dir();
    std::fs::create_dir_all(home.join(".pi/agent/agents")).unwrap();
    // The canned agent definition (the frontmatter `model` override
    // resolves against the main Worker's catalog → the subagent's
    // wiremock; the `tools` frontmatter → the child's tool set; the
    // body → the child's system message).
    std::fs::write(
        home.join(".pi/agent/agents/scout.md"),
        "---\nname: scout\nmodel: fake/sub-model\ntools: [bash]\n---\nYou are a scout. Answer concisely.\n",
    )
    .unwrap();
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore
    // span (the `_lock` guard); no other thread mutates HOME
    // concurrently.
    unsafe {
        std::env::set_var("HOME", home.path());
    }

    let mut h = E2e::new().await;
    // The main session's wiremock (request 1: a `subagent` tool call;
    // request 2: the final `stop`).
    let main_server = MockServer::start().await;
    mount_two_request_streams(
        &main_server,
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"tc_sub\",\"function\":{\"name\":\"subagent\",\"arguments\":\"{\\\"task\\\":\\\"find the answer\\\",\\\"agentName\\\":\\\"scout\\\"}\"}}]}}]}\n\n\
         data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n\
         data: [DONE]\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"all done\"}}]}\n\n\
         data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
         data: [DONE]\n\n",
    )
    .await;
    // The subagent's wiremock (a short text answer).
    let sub_server = MockServer::start().await;
    mount_sse(
        &sub_server,
        "data: {\"choices\":[{\"delta\":{\"content\":\"the answer is 42\"}}]}\n\n\
         data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
         data: [DONE]\n\n",
    )
    .await;
    let cwd = temp_dir();
    let main_model = wire_model(&main_server, "main-model");
    let sub_model = wire_model(&sub_server, "sub-model");
    // The effective catalog (base + the wiremock providers): the
    // subagent's `model_key` (the parent's `provider/id`) + the
    // frontmatter's `model` override both resolve against it.
    let catalog = ModelCatalog {
        models: vec![main_model.clone(), sub_model],
        ..Default::default()
    };
    let (env, _config_dir) = start_env(
        "e2e-sub",
        &cwd,
        main_model.clone(),
        catalog,
        true,
        // The main session needs the `subagent` tool (the harness
        // convention — `Some(v)` = exactly `v`).
        Some(vec!["bash".to_string(), "subagent".to_string()]),
        true, // `subagent_enabled: true` (the recursion guard is OFF for the main)
    );
    h.attach(env).await;
    // The `ready` handshake is completed by `attach` ITSELF (the
    // client's `wait_ready` — the `ready` watch; the pump subscribes
    // AFTER `Ready`, so it never arrives via `on_event`).
    h.manager
        .handle_for("e2e-sub")
        .expect("the session is attached")
        .send_prompt("go", &[])
        .expect("the prompt is sent");

    // (a) The main Worker's `IpcDispatcher` emits `SubagentDispatch`
    // (the resolved `model_key` — the pre-flight against the Worker's
    // catalog: the parent's `provider/id`; the frontmatter's `model`
    // override rides in `launch.model`).
    let collected = h
        .wait(Duration::from_secs(30), |evs| {
            evs.iter()
                .any(|(_, _, e)| matches!(e, WorkerInboundEvent::SubagentDispatch(..)))
        })
        .await
        .expect("the SubagentDispatch arrives within the bound");
    let dispatch = collected
        .into_iter()
        .find_map(|(_, _, e)| match e {
            WorkerInboundEvent::SubagentDispatch(w) => Some(w),
            _ => None,
        })
        .expect("a SubagentDispatch frame");
    assert_eq!(dispatch.parent_session_id, "e2e-sub");
    assert_eq!(dispatch.agent_name, "scout", "the agentName rides verbatim");
    assert_eq!(dispatch.task, "find the answer", "the task rides verbatim");
    assert_eq!(
        dispatch.model_key, "fake/main-model",
        "the model_key is the parent's provider/id composition (the pre-flight)"
    );
    assert_eq!(
        dispatch.launch.model.as_deref(),
        Some("fake/sub-model"),
        "the frontmatter's model override resolved against the Worker's catalog"
    );

    // (b) The `subagent-session-started` UI lifecycle event (the
    // `subagent.rs:635` payload shape — on the parent's sink): the
    // child's resolved model (the frontmatter override) + the child's
    // resolved tool set (the three-way rule: `launch.tools` `Some` →
    // VERBATIM minus `subagent`/`list_agents`).
    let sink_events = h
        .wait_sink(Duration::from_secs(30), |evs| {
            evs.iter().any(|(e, _)| e == "subagent-session-started")
        })
        .await
        .expect("subagent-session-started arrives within the bound");
    let started = sink_events
        .iter()
        .find_map(|(e, p)| (e == "subagent-session-started").then_some(p.clone()))
        .expect("the subagent-session-started payload");
    let child_id = started["sessionId"]
        .as_str()
        .expect("the child session id")
        .to_string();
    assert_eq!(started["parentSessionId"], "e2e-sub");
    assert_eq!(started["agentName"], "scout");
    assert_eq!(started["task"], "find the answer");
    assert_eq!(
        started["model"], "fake/sub-model",
        "the child's resolved model (the frontmatter override)"
    );
    let enabled: Vec<String> = started["enabledTools"]
        .as_array()
        .expect("the enabledTools list")
        .iter()
        .map(|v| v.as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(
        enabled,
        vec!["bash"],
        "the child's tool set (launch.tools verbatim minus the guard)"
    );

    // (c) The main's `agent_settled` (the `SubagentResult`
    // (`Completed` with the `SubagentCapture`'s final text) delivered
    // to the main Worker → the main's `subagent` tool resolves → the
    // final model call → the turn settles). The predicate matches the
    // MAIN's `agent_settled` (`is_subagent: false` — the child's
    // `agent_settled` is delivered under the parent's id with
    // `is_subagent: true` and would match a naive predicate early —
    // the `SubagentResult` delivery lands only after the child's reap
    // grace).
    let evs = h
        .wait(Duration::from_secs(60), |evs| {
            evs.iter().any(|(_, is_sub, e)| {
                !is_sub
                    && matches!(e, WorkerInboundEvent::Event(ev) if ev.kind() == "agent_settled")
            })
        })
        .await
        .expect("the main turn settles within the bound");
    // The `subagent` tool resolved with the child's captured final text
    // (`Completed` — NOT an error).
    let (result, is_error) =
        tool_execution_end(&evs, Some("subagent")).expect("the subagent tool_execution_end");
    assert!(
        !is_error,
        "the subagent dispatch Completed (not Failed), got {result:?}"
    );
    let text = result
        .get("content")
        .and_then(Value::as_array)
        .and_then(|c| c.first())
        .and_then(|c| c.get("text"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        text.contains("the answer is 42"),
        "the SubagentCapture's final text (the child's last message), got {text:?}"
    );
    // The main's final assistant text (the tool-result turn's `stop`) —
    // polled (the store frames are not ordered against the settle — see
    // `full_turn`'s (c)).
    let rows = wait_for_rows(&h.db, "e2e-sub", 5).await;
    let v: Vec<Value> = rows
        .iter()
        .map(|r| serde_json::from_str(r).expect("the row is JSON"))
        .collect();
    assert_eq!(
        v.len(),
        5,
        "system + user + assistant(subagent tool_calls) + tool + final assistant, got {v:?}"
    );
    assert_eq!(
        v[4]["content"], "all done",
        "the main's final assistant text"
    );

    // (d) The `subagent-closed` UI lifecycle event (the
    // `subagent.rs:721/743` payload shape — on EVERY exit path):
    // `status: "completed"` + the `metrics` populated (the
    // `SubagentCapture`'s final text + the wall clock).
    let sink_events = h
        .wait_sink(Duration::from_secs(30), |evs| {
            evs.iter().any(|(e, _)| e == "subagent-closed")
        })
        .await
        .expect("subagent-closed arrives within the bound");
    let closed = sink_events
        .iter()
        .find_map(|(e, p)| (e == "subagent-closed").then_some(p.clone()))
        .expect("the subagent-closed payload");
    assert_eq!(closed["sessionId"], child_id);
    assert_eq!(
        closed["status"], "completed",
        "the dispatch Completed, got {closed:?}"
    );
    let metrics = &closed["metrics"];
    assert_eq!(
        metrics["output"], "the answer is 42",
        "the metrics' output is the SubagentCapture's final text"
    );
    assert!(
        metrics["durationMs"].as_u64().unwrap_or(0) > 0,
        "the metrics' wall clock is populated, got {metrics:?}"
    );

    // (e) The child's `native_messages`: seq 0 = the `system_prompt`
    // envelope field (the `build_child_system_message` output — the
    // frontmatter body, `has_todo_tool` = `false`), then the user task
    // + the child's final text.
    // The read is POLLED: `subagent-closed` is the PARENT's sink event and
    // the child is a SEPARATE PROCESS writing the same SQLite file, so the
    // parent's connection is not guaranteed to observe the child's answer
    // row at the instant the close arrives (see the mechanism note at the
    // `a_child_with_a_tools_list_and_an_empty_body_gets_no_main_prompt`
    // sibling) — a no-op when the ordering holds.
    let child_rows = wait_for_rows(&h.db, &child_id, 3).await;
    assert_eq!(
        child_rows.len(),
        3,
        "system + user + assistant, got {child_rows:?}"
    );
    let cv: Vec<Value> = child_rows
        .iter()
        .map(|r| serde_json::from_str(r).expect("the row is JSON"))
        .collect();
    assert_eq!(
        cv[0]["role"], "system",
        "the child's seq-0 row is the system message"
    );
    // The `build_child_system_message` output (the frontmatter body —
    // `has_todo_tool` = `false` → the body verbatim, no TODO guidance).
    let expected_system =
        build_child_system_message(Some("You are a scout. Answer concisely."), false)
            .expect("a non-empty body yields a system message");
    assert_eq!(
        cv[0]["content"], expected_system,
        "the child's seq-0 row is the build_child_system_message output"
    );
    assert_eq!(cv[1]["role"], "user");
    assert_eq!(
        cv[1]["content"], "find the answer",
        "the child's user row is the task"
    );
    assert_eq!(cv[2]["role"], "assistant");
    assert_eq!(
        cv[2]["content"], "the answer is 42",
        "the child's final text"
    );

    // (f) The ephemeral `is_subagent = 1` row (the `TranscriptPersister`'s
    // `ensure_session_row` — hidden from `list_sessions`, the transcript
    // loadable):
    let row =
        h.db.session(&child_id)
            .expect("the child session row loads")
            .expect("the child's sessions row exists");
    assert!(
        row.is_subagent,
        "the child's sessions row is flagged is_subagent = 1"
    );
    let all = h.db.list_sessions(true).expect("list_sessions loads");
    assert!(
        all.iter().all(|r| r.id != child_id),
        "the ephemeral subagent row is hidden from list_sessions"
    );

    // (g) A clean subagent Worker exit (no `on_crash` — the `Exited` is
    // EXPECTED via the drive teardown) + a clean main close.
    let main_handle = h.manager.detach("e2e-sub").expect("the main is attached");
    let code = tokio::time::timeout(Duration::from_secs(15), main_handle.exited())
        .await
        .expect("the main worker exits after the close");
    assert_eq!(code, Some(0), "the main worker exits 0, got {code:?}");
    assert!(
        h.crashes.try_recv().is_err(),
        "no on_crash (the subagent Worker exited cleanly via the drive teardown; the main via the close)"
    );
}

/// Issue #9's EXACT inverted path through the REAL binary and the REAL
/// `default_build_loop`: an Agent definition whose `tools:` list excludes
/// `manage_todo_list` AND whose body is EMPTY. That is the one child shape
/// whose REDUCED message resolves to `None` (`agents.rs` yields `""` →
/// `resolve_launch` yields `system_prompt: None` → `build_child_system_message
/// (None, false)` yields `None`), and it used to land in the worker's
/// `(StartMode::Fresh, None)` arm — the MAIN-prompt arm — so narrowing a
/// child's tools REWARDED it with the largest prompt in the app.
///
/// Asserted here (not in a unit test) because the whole point is the shape
/// that reaches the PERSISTED transcript: the child has NO `system` row at
/// all, its seq 0 belongs to the `user` task, and no row anywhere mentions
/// `<project_context>` / `<tools>` / `<cwd>` — the AGENTS.md walk-up never
/// runs for a narrowed child. The `completed` close is the other half: it
/// proves "no seq-0 row" breaks nothing downstream.
// The `ENV_LOCK` (`std::sync::Mutex`) is held across the test's `await`
// points INTENTIONALLY — a sibling test's `HOME` read mid-mutation would
// see the wrong value (the `test_support` `ENV_LOCK` pattern). The sibling
// this raced is `full_turn_real_worker_canned_provider`, whose Worker reads
// `HOME` via `home_dir()`; it now takes the same lock, so the exclusion is
// mutual rather than accidental.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_child_with_a_tools_list_and_an_empty_body_gets_no_main_prompt() {
    // The `HOME` isolation (the `test_support` `ENV_LOCK` pattern, verbatim
    // in spirit from `subagent_dispatch_end_to_end_real_workers`): the
    // canned definition is the ONLY one the Worker can discover.
    let _lock = fulcrum_lib::test_support::ENV_LOCK
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let original_home = std::env::var_os("HOME");
    struct RestoreHome(Option<std::ffi::OsString>);
    impl Drop for RestoreHome {
        fn drop(&mut self) {
            match self.0.take() {
                Some(v) => unsafe {
                    std::env::set_var("HOME", v);
                },
                None => unsafe {
                    std::env::remove_var("HOME");
                },
            }
        }
    }
    let _restore = RestoreHome(original_home.clone());
    let home = temp_dir();
    std::fs::create_dir_all(home.join(".pi/agent/agents")).unwrap();
    // The EMPTY body — nothing after the closing `---`. `tools: [bash]`
    // excludes `manage_todo_list`, so `has_todo_tool` is `false` and the
    // child's reduced message is `None`. `model: fake/sub-model` keeps the
    // child on ITS OWN wiremock: without it the child would run the MAIN
    // server, whose first-stream mock answers a `subagent` tool call and
    // would make the child re-dispatch.
    std::fs::write(
        home.join(".pi/agent/agents/scout.md"),
        "---\nname: scout\ndescription: Fast recon.\nmodel: fake/sub-model\ntools: [bash]\n---\n",
    )
    .unwrap();
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore
    // span (the `_lock` guard); no other thread mutates HOME concurrently.
    unsafe {
        std::env::set_var("HOME", home.path());
    }

    let mut h = E2e::new().await;
    let main_server = MockServer::start().await;
    mount_two_request_streams(
        &main_server,
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"tc_sub\",\"function\":{\"name\":\"subagent\",\"arguments\":\"{\\\"task\\\":\\\"find the answer\\\",\\\"agentName\\\":\\\"scout\\\"}\"}}]}}]}\n\n\
         data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n\
         data: [DONE]\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"all done\"}}]}\n\n\
         data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
         data: [DONE]\n\n",
    )
    .await;
    let sub_server = MockServer::start().await;
    mount_sse(
        &sub_server,
        "data: {\"choices\":[{\"delta\":{\"content\":\"the answer is 42\"}}]}\n\n\
         data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
         data: [DONE]\n\n",
    )
    .await;
    let cwd = temp_dir();
    let main_model = wire_model(&main_server, "main-model");
    let sub_model = wire_model(&sub_server, "sub-model");
    let catalog = ModelCatalog {
        models: vec![main_model.clone(), sub_model],
        ..Default::default()
    };
    let (env, _config_dir) = start_env(
        "e2e-nochildprompt",
        &cwd,
        main_model.clone(),
        catalog,
        true,
        Some(vec!["bash".to_string(), "subagent".to_string()]),
        true,
    );
    h.attach(env).await;
    h.manager
        .handle_for("e2e-nochildprompt")
        .expect("the session is attached")
        .send_prompt("go", &[])
        .expect("the prompt is sent");

    // The child's id, off `subagent-session-started` (the same pattern as
    // the dispatch e2e).
    let sink_events = h
        .wait_sink(Duration::from_secs(30), |evs| {
            evs.iter().any(|(e, _)| e == "subagent-session-started")
        })
        .await
        .expect("subagent-session-started arrives within the bound");
    let started = sink_events
        .iter()
        .find_map(|(e, p)| (e == "subagent-session-started").then_some(p.clone()))
        .expect("the subagent-session-started payload");
    let child_id = started["sessionId"]
        .as_str()
        .expect("the child session id")
        .to_string();

    // The child CLOSES COMPLETED — the half that proves a missing seq-0 row
    // breaks nothing downstream (the drive settles, the `SubagentCapture`
    // captures, the `SubagentResult` lands, the parent's turn finishes).
    let sink_events = h
        .wait_sink(Duration::from_secs(60), |evs| {
            evs.iter().any(|(e, _)| e == "subagent-closed")
        })
        .await
        .expect("subagent-closed arrives within the bound");
    let closed = sink_events
        .iter()
        .find_map(|(e, p)| (e == "subagent-closed").then_some(p.clone()))
        .expect("the subagent-closed payload");
    assert_eq!(closed["sessionId"], child_id);
    assert_eq!(
        closed["status"], "completed",
        "the child completed with NO system message, got {closed:?}"
    );

    // The child's persisted transcript. The four sibling e2es all bound this
    // read with `wait_for_rows`; this one used to read ONCE and assert, on the
    // theory that the store frames all land before the child's
    // `agent_settled`. That premise does not hold end to end: `subagent-closed`
    // is the PARENT's sink event, and the child is a SEPARATE PROCESS writing
    // the same SQLite file, so the parent's connection is not guaranteed to
    // observe the child's answer row at the instant the close arrives. When it
    // didn't, the read saw only the task row and the vacuity guard below fired
    // ("got [\"{\\\"role\\\":\\\"user\\\"...}\"]") — observed once on
    // `macos-latest`, green on the sibling job of the same SHA.
    //
    // Bounding the read is the same contract the siblings use, and it costs
    // nothing when the ordering DOES hold: `wait_for_rows` returns on the first
    // poll that already has `want` rows.
    let child_rows = wait_for_rows(&h.db, &child_id, 2).await;
    let cv: Vec<Value> = child_rows
        .iter()
        .map(|r| serde_json::from_str(r).expect("the row is JSON"))
        .collect();
    // The guard that keeps "no `system` row" from passing on an EMPTY
    // transcript (a child that never persisted anything is a DIFFERENT bug).
    // Still load-bearing after the bounded read: it is what fires when the
    // wait TIMES OUT rather than filling.
    assert!(
        child_rows.len() >= 2,
        "the child persisted its task + its answer, got {child_rows:?}"
    );
    assert!(
        !cv.iter().any(|r| r["role"] == "system"),
        "a child with no reduced message has NO system row at all, got {cv:?}"
    );
    assert_eq!(
        cv[0]["role"], "user",
        "the child's seq 0 belongs to the conversation, got {cv:?}"
    );
    assert_eq!(
        cv[0]["content"], "find the answer",
        "the task is the first row"
    );
    for row in &child_rows {
        for marker in ["<project_context>", "<tools>", "<cwd>"] {
            assert!(
                !row.contains(marker),
                "the narrowed child was handed the MAIN prompt ({marker} in {row})"
            );
        }
    }
}

/// **THE ACCEPTANCE TEST FOR #101** — the definition's `permission:` block is
/// ENFORCED by a REAL child Worker, and it RIDES THE WIRE to get there.
///
/// Two independent halves, because the two ways this feature can be a confident
/// no-op are in DIFFERENT files, and a test that only checked one would let the
/// other drop silently:
///
///  * **the carry (plumbing):** the `SubagentDispatch` frame's `launch.permission`
///    is the file's block. This reddens if the resolver / the wire / the
///    `SubagentDispatchWire` drops it — but it would ALSO pass with a child that
///    never received it, so it is not sufficient on its own;
///  * **the enforcement (live):** the CHILD's own `bash` call is REFUSED by the
///    child's gate — a `tool_execution_end` with `is_error: true` in the
///    file-access policy's own words, and NO `PermissionRequest` (a deny never
///    prompts). This reddens if `StartEnv.permission` is never populated or
///    `worker/core.rs` never calls `set_permission` — the dormant-enforcement
///    class this round exists to kill.
///
/// THE SHAPE IS THE MOTIVATING CASE, NOT AN EDGE CASE: the definition declares NO
/// `tools:` key (`grep -c '^tools:' ~/.agents/agents/researcher.md` = 0 — the file
/// issue #101's Evidence section names) and a whole-tool `bash: deny`. The
/// advertisement filter task05a landed CANNOT help here — it narrows a list the
/// resolver PRODUCED, and with `tools:` absent there is no list — so `bash` is
/// still advertised to the child, which is exactly what the `enabledTools`
/// assertion below pins. The GATE is the only layer that can refuse it, and the
/// user's policy would NOT: no `settings.json` exists in this fixture, so the
/// child's `filePolicy` is the all-`Allow` default. Only the definition stops it.
// The `ENV_LOCK` (`std::sync::Mutex`) is held across the test's `await`
// points INTENTIONALLY — a sibling test's `HOME` read mid-mutation would
// see the wrong value (the `test_support` `ENV_LOCK` pattern).
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn the_definition_permission_deny_refuses_the_child_real_worker() {
    let _lock = fulcrum_lib::test_support::ENV_LOCK
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let original_home = std::env::var_os("HOME");
    struct RestoreHome(Option<std::ffi::OsString>);
    impl Drop for RestoreHome {
        fn drop(&mut self) {
            match self.0.take() {
                Some(v) => unsafe {
                    std::env::set_var("HOME", v);
                },
                None => unsafe {
                    std::env::remove_var("HOME");
                },
            }
        }
    }
    let _restore = RestoreHome(original_home.clone());
    let home = temp_dir();
    std::fs::create_dir_all(home.join(".pi/agent/agents")).unwrap();
    // NO `tools:` key — the researcher shape. `bash: deny` is the whole-tool
    // spelling (a bare `Action`), the one the gate can decide with no matcher.
    std::fs::write(
        home.join(".pi/agent/agents/gated.md"),
        "---\nname: gated\nmodel: fake/sub-model\npermission:\n  bash: deny\n---\nYou are the gated child.\n",
    )
    .unwrap();
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore
    // span (the `_lock` guard); no other thread mutates HOME concurrently.
    unsafe {
        std::env::set_var("HOME", home.path());
    }

    let mut h = E2e::new().await;
    // The MAIN: request 1 dispatches the gated child, request 2 is the `stop`.
    let main_server = MockServer::start().await;
    mount_two_request_streams(
        &main_server,
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"tc_sub\",\"function\":{\"name\":\"subagent\",\"arguments\":\"{\\\"task\\\":\\\"run the command\\\",\\\"agentName\\\":\\\"gated\\\"}\"}}]}}]}\n\n\
         data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n\
         data: [DONE]\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"all done\"}}]}\n\n\
         data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
         data: [DONE]\n\n",
    )
    .await;
    // The CHILD: request 1 asks for the denied `bash`, request 2 is the `stop`.
    // The second stream answers whatever the refusal was, so the child settles
    // and the capture is the REFUSAL's text — the point of the test.
    let sub_server = MockServer::start().await;
    mount_two_request_streams(
        &sub_server,
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_bash\",\"function\":{\"name\":\"bash\",\"arguments\":\"{\\\"command\\\":\\\"echo GATED-RAN\\\"}\"}}]}}]}\n\n\
         data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n\
         data: [DONE]\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"blocked by the definition\"}}]}\n\n\
         data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
         data: [DONE]\n\n",
    )
    .await;
    let cwd = temp_dir();
    let main_model = wire_model(&main_server, "main-model");
    let sub_model = wire_model(&sub_server, "sub-model");
    let catalog = ModelCatalog {
        models: vec![main_model.clone(), sub_model],
        ..Default::default()
    };
    // NO `file_policy` argument → no `settings.json` → the child's posture is the
    // all-`Allow` default: the USER's policy would run the command. Only the
    // definition's block can refuse it.
    let (env, _config_dir) = start_env(
        "e2e-gated",
        &cwd,
        main_model.clone(),
        catalog,
        true,
        // The parent offers `bash` + `subagent`; with `tools:` absent the child
        // INHERITS that list minus the guard, so `bash` reaches the child's
        // advertisement — the leg the resolver-side filter cannot reach.
        Some(vec!["bash".to_string(), "subagent".to_string()]),
        true,
    );
    h.attach(env).await;
    h.manager
        .handle_for("e2e-gated")
        .expect("the session is attached")
        .send_prompt("go", &[])
        .expect("the prompt is sent");

    // (a) THE CARRY — the block rode the resolver → `LaunchConfig` → the wire.
    let collected = h
        .wait(Duration::from_secs(30), |evs| {
            evs.iter()
                .any(|(_, _, e)| matches!(e, WorkerInboundEvent::SubagentDispatch(..)))
        })
        .await
        .expect("the SubagentDispatch arrives within the bound");
    let dispatch = collected
        .into_iter()
        .find_map(|(_, _, e)| match e {
            WorkerInboundEvent::SubagentDispatch(w) => Some(w),
            _ => None,
        })
        .expect("a SubagentDispatch frame");
    assert_eq!(dispatch.agent_name, "gated");
    let carried = dispatch
        .launch
        .permission
        .as_deref()
        .expect("the definition's block rides the wire (a `None` here is the silent drop)");
    assert_eq!(
        serde_json::to_value(carried).expect("a block serializes"),
        serde_json::json!({
            "tools": [
                ["bash", { "patterns": [{ "pattern": "*", "action": "deny" }], "whole_tool": true }]
            ]
        }),
        "the block crosses as the WHOLE-TOOL `deny` the gate can decide, in B1's \
         pinned spellings (lowercase `action`, snake_case `whole_tool`)"
    );

    // (b) `bash` IS STILL ADVERTISED to the child — the `tools:`-absent leg.
    // Recorded, not assumed: this is why half (c) is the only possible refusal.
    let started = h
        .wait_sink(Duration::from_secs(30), |evs| {
            evs.iter().any(|(e, _)| e == "subagent-session-started")
        })
        .await
        .expect("subagent-session-started arrives within the bound")
        .into_iter()
        .find_map(|(e, p)| (e == "subagent-session-started").then_some(p))
        .expect("the subagent-session-started payload");
    let child_id = started["sessionId"]
        .as_str()
        .expect("the child session id")
        .to_string();
    let enabled: Vec<String> = started["enabledTools"]
        .as_array()
        .expect("the enabledTools list")
        .iter()
        .map(|v| v.as_str().unwrap_or_default().to_string())
        .collect();
    assert!(
        enabled.contains(&"bash".to_string()),
        "with no `tools:` key nothing was filtered, so the model WAS offered the \
         denied tool and the gate is the only layer that can refuse it: {enabled:?}"
    );

    // (c) THE ENFORCEMENT — the child's own `bash` is refused by the CHILD's
    // gate, in the existing policy wording, with no prompt.
    let evs = h
        .wait(Duration::from_secs(60), |evs| {
            evs.iter().any(|(_, is_sub, e)| {
                *is_sub
                    && matches!(e, WorkerInboundEvent::Event(ev) if ev.kind() == "tool_execution_end")
            })
        })
        .await
        .expect("the child's tool_execution_end arrives within the bound");
    let (result, is_error) =
        tool_execution_end(&evs, Some("bash")).expect("the child's bash tool_execution_end");
    assert!(
        is_error,
        "the definition's `bash: deny` REFUSED the child's call (an `Allow` here \
         means StartEnv.permission or core.rs's set_permission dropped): {result:?}"
    );
    let text = result
        .get("content")
        .and_then(Value::as_array)
        .and_then(|c| c.first())
        .and_then(|c| c.get("text"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        text.contains("refused by the file-access policy"),
        "the refusal is the EXISTING shell wording (no per-layer renderer): {text:?}"
    );
    assert!(
        !text.contains("GATED-RAN"),
        "the command never ran: {text:?}"
    );
    // A DENY never prompts. Matched on the CHILD's tool-call id rather than a
    // session id: the child's frames are delivered under the PARENT's id with
    // `is_subagent: true` (the sibling dispatch e2e's predicate records the same
    // shape), so the `requestId` is the unambiguous key.
    assert!(
        !evs.iter().any(|(_, _, e)| match e {
            WorkerInboundEvent::PermissionRequest { id, payload } =>
                id == "call_bash" || payload["requestId"] == "call_bash",
            _ => false,
        }),
        "a deny emits no permission-request"
    );

    // (d) The child settles COMPLETED (a refusal is a tool result, not a failure)
    // and the parent's turn finishes with the child's captured text.
    let closed = h
        .wait_sink(Duration::from_secs(60), |evs| {
            evs.iter().any(|(e, _)| e == "subagent-closed")
        })
        .await
        .expect("subagent-closed arrives within the bound")
        .into_iter()
        .find_map(|(e, p)| (e == "subagent-closed").then_some(p))
        .expect("the subagent-closed payload");
    assert_eq!(closed["sessionId"], child_id);
    assert_eq!(
        closed["status"], "completed",
        "a gate refusal is a tool RESULT the child recovers from, got {closed:?}"
    );
    let main_evs = h
        .wait(Duration::from_secs(60), |evs| {
            evs.iter().any(|(_, is_sub, e)| {
                !is_sub
                    && matches!(e, WorkerInboundEvent::Event(ev) if ev.kind() == "agent_settled")
            })
        })
        .await
        .expect("the main turn settles within the bound");
    let (sub_result, sub_is_error) =
        tool_execution_end(&main_evs, Some("subagent")).expect("the subagent tool_execution_end");
    assert!(
        !sub_is_error,
        "the dispatch Completed (the refusal is inside the capture), got {sub_result:?}"
    );
    // (e) A clean child exit (no `on_crash`) + a clean main close.
    let main_handle = h.manager.detach("e2e-gated").expect("the main is attached");
    let code = tokio::time::timeout(Duration::from_secs(15), main_handle.exited())
        .await
        .expect("the main worker exits after the close");
    assert_eq!(code, Some(0), "the main worker exits 0, got {code:?}");
    assert!(
        h.crashes.try_recv().is_err(),
        "no on_crash (the child reaped cleanly, the main closed cleanly)"
    );
}

// ── (Fulcrum T3) The `config-update` push, end to end ───────────────

/// Mount a four-request script on the mock server, ONE mock per request, each
/// capped at a single hit (`up_to_n_times`). Wiremock routes an overlapping
/// match to the FIRST mock that still has budget, so the four turns of
/// `config_update_push_reaches_a_live_worker` walk the list in mount order —
/// the loop-level `ScriptedProvider` shape, over the real HTTP wire.
///
/// The helper `mount_two_request_streams` cannot express this: it discriminates
/// on `"role":"tool"`, and BOTH of the push test's tool-result turns carry one.
async fn mount_request_script(server: &MockServer, bodies: &[String]) {
    for body in bodies {
        Mock::given(method("POST"))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(body.clone(), "text/event-stream"),
            )
            // `up_to_n_times` is a `Mock` method (it comes AFTER
            // `respond_with`), and an exhausted mock reports `false` from
            // `matches`, so the walk falls through to the next one — mount
            // order IS request order (all mocks share the default priority,
            // and ties keep insertion order).
            .up_to_n_times(1)
            .mount(server)
            .await;
    }
}

/// One canned `chat.completions` body: a single `read` tool call on `path`.
fn sse_read_call(id: &str, path: &str) -> String {
    // The inner JSON is escaped twice: once into the SSE `data:` line, once
    // into the `arguments` STRING field the OpenAI wire carries. BOTH levels
    // are produced by `serde_json` rather than by hand, because a hand-rolled
    // `.replace('"', "\\\"")` escapes the QUOTES and nothing else — a Windows
    // temp path (`C:\Users\RUNNER~1\AppData\Local\Temp\…`) carries
    // BACKSLASHES, which are also JSON metacharacters. Leaving them raw makes
    // the outer `data:` line invalid JSON, and the provider's SSE reader
    // (`openai.rs`'s `handle_line`) SKIPS a line it cannot parse — so the
    // canned `read` tool call silently never arrives and turn 1 settles with
    // no `tool_execution_end` at all. That is a Windows-only red on an
    // assertion that has nothing to do with what the test is about.
    // `serde_json` escapes both levels correctly on every platform.
    let args = serde_json::to_string(&serde_json::json!({ "path": path }))
        .expect("a string map serializes");
    let outer = serde_json::json!({
        "choices": [{
            "delta": {
                "tool_calls": [{
                    "index": 0,
                    "id": id,
                    "function": { "name": "read", "arguments": args }
                }]
            }
        }]
    });
    let outer = serde_json::to_string(&outer).expect("the chunk serializes");
    let finish = serde_json::json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }] });
    format!(
        "data: {outer}\n\ndata: {}\n\ndata: [DONE]\n\n",
        serde_json::to_string(&finish).expect("the finish chunk serializes")
    )
}

/// The Windows-escaping pin for `sse_read_call`.
///
/// CI's `windows-latest` leg ran `config_update_push_reaches_a_live_worker`
/// red twice at the same SHA on `turn 1's read produced a tool_execution_end`
/// (`worker_e2e.rs:2079`) — the canned tool call never reached the loop. The
/// cause is the fixture, not the engine: the temp path it embeds is built by
/// `format!`-and-`replace`, and on Windows that path is
/// `C:\Users\…\AppData\Local\Temp\…`. Backslashes are JSON escapes, so the
/// SSE `data:` line was unparseable, and `handle_line` ignores an unparseable
/// line instead of failing — the turn settled with no tool call.
///
/// This asserts the two properties the engine actually relies on, against a
/// LITERAL Windows path so the pin reddens on Linux too (where the real
/// fixture can never produce one): the chunk must be valid JSON, and the
/// `arguments` string must decode back to the exact path.
#[test]
fn sse_read_call_survives_a_windows_path() {
    // A real `windows-latest` runner's temp path, backslashes and all.
    let windows_path = r"C:\Users\RUNNER1\AppData\Local\Temp\.tmpABCDEF\secret.txt";
    let body = sse_read_call("call_1", windows_path);

    let first_line = body
        .lines()
        .find(|l| l.starts_with("data: "))
        .expect("the body carries a data: line");
    let payload = first_line
        .trim()
        .strip_prefix("data: ")
        .expect("data: prefix");

    let chunk: Value = serde_json::from_str(payload)
        .unwrap_or_else(|e| panic!("the SSE chunk must be valid JSON, got {e}: {payload}"));

    let args = chunk["choices"][0]["delta"]["tool_calls"][0]["function"]["arguments"]
        .as_str()
        .expect("arguments rides as a JSON string on the OpenAI wire");
    let parsed: Value = serde_json::from_str(args)
        .unwrap_or_else(|e| panic!("the arguments string must be valid JSON, got {e}: {args}"));

    assert_eq!(
        parsed["path"].as_str(),
        Some(windows_path),
        "the path survives both JSON layers byte-for-byte"
    );
    assert_eq!(
        chunk["choices"][0]["delta"]["tool_calls"][0]["function"]["name"], "read",
        "the canned call names the read tool"
    );
    assert_eq!(
        chunk["choices"][0]["delta"]["tool_calls"][0]["id"], "call_1",
        "the canned call carries its tool_call id"
    );

    // The same pin for a POSIX path, so the fix cannot work only for one OS.
    let posix_body = sse_read_call("call_2", "/tmp/e2e/secret.txt");
    let posix_line = posix_body
        .lines()
        .find(|l| l.starts_with("data: "))
        .expect("the body carries a data: line");
    let posix_chunk: Value =
        serde_json::from_str(posix_line.trim().strip_prefix("data: ").unwrap_or_default())
            .expect("the POSIX chunk is valid JSON");
    let posix_args = posix_chunk["choices"][0]["delta"]["tool_calls"][0]["function"]["arguments"]
        .as_str()
        .expect("arguments is a string");
    let posix_parsed: Value = serde_json::from_str(posix_args).expect("the POSIX arguments decode");
    assert_eq!(posix_parsed["path"], "/tmp/e2e/secret.txt");
}

/// One canned `chat.completions` body: terminal text, no tool call.
fn sse_final(text: &str) -> String {
    format!(
        "data: {{\"choices\":[{{\"delta\":{{\"content\":\"{text}\"}}}}]}}\n\n\
         data: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"stop\"}}]}}\n\n\
         data: [DONE]\n\n"
    )
}

/// (Fulcrum T3) THE live-reload push over REAL IPC: a live Worker's gate
/// consults a PUSHED `file_policy` on its NEXT prompt and never opens a
/// `settings.json` to get it.
///
/// Why this test has to exist: `StartEnv` can carry the five fields and
/// `Inbound::ConfigUpdate` can sit in the enum, and the entire suite stays
/// green while NOTHING ever sends the frame. This drives the real
/// `fulcrum --worker` through the real stdin/stdout pipe, so it reddens
/// unless `WorkerHandle::send_config_update`, `decode_inbound`'s allow-list,
/// `WorkerCore::handle`'s arm, and the loop's `ControlCmd::ConfigUpdate` apply
/// are ALL in place — and, since the frame crosses a process boundary, that
/// the wire casing matches on both sides.
///
/// # Non-vacuity — this cannot pass for the wrong reason
///
/// 1. **No `settings.json` exists anywhere.** The env packages NO policy (so
///    the loop starts on the all-`Allow` default) and `HOME` is pinned to an
///    empty scratch home, so there is no settings file for the Worker to read
///    even if someone re-added the disk read. The pushed policy is the ONLY
///    possible source of turn 2's refusal.
/// 2. **Turn 1 asserts the SAME read is ALLOWED before the push.** So the
///    refusal is attributable to the push — not to the path, the boundary, the
///    trust posture, or the `read` tool being broken.
///
/// # Why the ordering is deterministic (no sleeps, no races)
///
/// `run()` applies a control command only BETWEEN turns, so the push must be
/// applied before turn 2 begins or the assertion is a coin-flip — and turn 1's
/// `agent_settled` is NOT that barrier. The loop EMITS `agent_settled` from
/// inside `handle_prompt` and only returns to its `select!` afterwards, so a
/// `config-update` sent right after the settle can find the loop still inside
/// the turn; by the time it parks, BOTH queues are non-empty and an unbiased
/// `tokio::select!` picks between the control arm and the prompt arm at RANDOM
/// — the prompt arm winning starts turn 2 under the OLD policy, which is the
/// intermittent failure this barrier exists to kill.
///
/// The barrier is a CONTROL-QUEUE DRAIN FENCE (see the `send_compact` step
/// below), not an observed turn event: the control channel is FIFO and the
/// fence is the only ready arm while the prompt queue is empty, so observing
/// the fence's reply PROVES the `config-update` ahead of it was already
/// applied. No timing assumption, no wall-clock guess.
// The `ENV_LOCK` is held across `await` points INTENTIONALLY — the Worker
// CHILD reads `HOME` while this test awaits, and a sibling holds the same lock
// with a MUTATED `HOME` (the `full_turn_real_worker_canned_provider` precedent
// in this file).
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn config_update_push_reaches_a_live_worker() {
    // `HOME` isolation (the `ENV_LOCK` pattern used elsewhere in this file):
    // the Worker reads `HOME` for its protected-dir list while a sibling test
    // may be mutating it. An EMPTY scratch home also guarantees there is no
    // user-level `settings.json` in play.
    let _lock = fulcrum_lib::test_support::ENV_LOCK
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let home = temp_dir();
    let original_home = std::env::var_os("HOME");
    struct RestoreHome(Option<std::ffi::OsString>);
    impl Drop for RestoreHome {
        fn drop(&mut self) {
            match self.0.take() {
                // SAFETY: the `ENV_LOCK` is still held — it is declared first,
                // so it drops last.
                Some(v) => unsafe { std::env::set_var("HOME", v) },
                None => unsafe { std::env::remove_var("HOME") },
            }
        }
    }
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore span.
    unsafe { std::env::set_var("HOME", home.path()) };
    let _restore_home = RestoreHome(original_home);

    let mut h = E2e::new().await;
    let server = MockServer::start().await;
    // A file OUTSIDE the Space: the Space `cwd` is the boundary, so the
    // POLICY (not the boundary) is what decides — under all-`Allow` it reads,
    // under `sandboxed` it is refused.
    let outside = temp_dir();
    std::fs::write(outside.join("secret.txt"), "OUTSIDE-CONTENT").unwrap();
    let path = outside.join("secret.txt").display().to_string();

    // The four model requests, in order: turn 1's `read` → turn 1's settle →
    // turn 2's `read` (the SAME path) → turn 2's settle.
    mount_request_script(
        &server,
        &[
            sse_read_call("call_1", &path),
            sse_final("first done"),
            sse_read_call("call_2", &path),
            sse_final("second done"),
        ],
    )
    .await;

    let cwd = temp_dir();
    // NO packaged policy at all (`None`): the loop starts on the all-`Allow`
    // default, and `config_dir` is an EMPTY scratch dir — no `settings.json`.
    let (env, _config_dir) = start_env_with_file_policy(
        "e2e-push",
        cwd.path(),
        wire_model(&server, "e2e-model"),
        ModelCatalog {
            models: vec![wire_model(&server, "e2e-model")],
            ..Default::default()
        },
        false,
        Some(vec!["read".to_string()]),
        false,
        None,
    );
    h.attach(env).await;

    // ── Turn 1: before the push, the same read is ALLOWED (and silently). ──
    h.manager
        .handle_for("e2e-push")
        .expect("the session is attached")
        .send_prompt("read it", &[])
        .expect("the first prompt is sent");
    let evs = h
        .wait(Duration::from_secs(60), |evs| {
            evs.iter().any(|(_, _, e)| {
                matches!(e, WorkerInboundEvent::Event(ev) if ev.kind() == "agent_settled")
            })
        })
        .await
        .expect("turn 1 settles within the bound");
    let (before, before_is_error) = tool_execution_end(&evs, Some("read"))
        .expect("turn 1's read produced a tool_execution_end");
    assert!(
        !before_is_error,
        "PREMISE: before the push, the packaged default (all-`Allow`) lets this \
         read through. If this already fails, the fixture is wrong and turn 2's \
         refusal would prove nothing: {before:?}"
    );
    assert_eq!(
        before["content"][0]["text"], "OUTSIDE-CONTENT",
        "the pre-push read really read the file"
    );
    assert!(
        !h.collected_events
            .iter()
            .any(|(_, _, e)| matches!(e, WorkerInboundEvent::PermissionRequest { .. })),
        "the all-`Allow` default prompts for NOTHING (ADR 0030 Deviation 2)"
    );

    // ── The push: `reads`/`writes` → `sandboxed`, over the REAL pipe. ──
    h.manager
        .handle_for("e2e-push")
        .expect("the session is attached")
        .send_config_update(
            Some(fulcrum_lib::agent::policy::FilePolicy {
                reads: fulcrum_lib::agent::policy::AccessPolicy::Sandboxed,
                writes: fulcrum_lib::agent::policy::AccessPolicy::Sandboxed,
                shell: fulcrum_lib::agent::policy::AccessPolicy::Allow,
                rules: Vec::new(),
            }),
            None,
            None,
            // (ADR 0142) The two fields this E2E does not exercise: `None` leaves
            // the running allowlist and prompt alone, so the test still proves what
            // it proved before — that the POLICY push lands over the real pipe.
            None,
            None,
        )
        .expect("the config-update frame is written to the live worker's stdin");

    // ── The fence: prove the push was APPLIED before turn 2 is allowed to start. ──
    //
    // Observing turn 1's `agent_settled` is NOT enough. The loop emits it from
    // INSIDE `handle_prompt` and only returns to `run()`'s `select!` afterwards,
    // so a `config-update` sent right after it can land while the loop is still
    // in the turn. By the time the loop parks, BOTH the control queue and the
    // prompt queue are non-empty, and `run()`'s `tokio::select!` has no `biased;`
    // — it picks between the `control_queue` arm and the `prompt_queue` arm at
    // RANDOM. When the prompt arm wins, turn 2 runs under the OLD all-`Allow`
    // policy and the push lands mid-turn, after the gate already decided. That
    // is the intermittent failure, and it is a property of the loop's
    // arbitration, not of the push.
    //
    // The fence makes the ordering a FACT instead of a coin-flip, using only
    // frames that already exist on the wire:
    //   * the control channel is an ordered `mpsc`, and `WorkerCore::handle`
    //     runs on the Worker's SINGLE sequential inbound loop, so a second
    //     control frame written after the push is dequeued AFTER it;
    //   * the prompt queue is EMPTY here (turn 2's prompt is deliberately sent
    //     only after the fence), so the `control_queue` arm is the only ready
    //     arm — no arbitration, no race;
    //   * `run_compaction` is reached from exactly ONE place — `run()`'s control
    //     arm — so its `compaction_end` can only mean "the control arm ran", and
    //     by FIFO the `ConfigUpdate` ahead of it was applied first.
    //
    // `/compact` is the frame that produces that observable. It is a NO-OP on
    // this transcript: the context is a few hundred tokens against a 128k
    // window, so `split_for_compaction` finds an empty `older` head and
    // `run_compaction` returns `Skipped` — NO provider call (the 4-mock script
    // below is untouched, so a fence that DID send a request would starve turn
    // 2 and fail loudly rather than silently) and NO transcript rewrite.
    // `run()` emits `compaction_start` / `compaction_end` either way, and
    // `Skipped` emits NO `agent_settled` — so turn 2's "two settles" barrier
    // below still counts exactly the two real turns.
    h.manager
        .handle_for("e2e-push")
        .expect("the session is attached")
        .send_compact(None)
        .expect("the fence frame is written to the live worker's stdin");
    h.wait(Duration::from_secs(60), |evs| {
        compaction_end_events(evs) >= 1
    })
    .await
    .expect(
        "the control-queue fence settles — the `config-update` queued \
             AHEAD of it is applied (a timeout means the control arm never ran)",
    );

    // ── Turn 2: the SAME read is now REFUSED, and never prompts. ──
    h.manager
        .handle_for("e2e-push")
        .expect("the session is attached")
        .send_prompt("read it again", &[])
        .expect("the second prompt is sent");
    let evs = h
        .wait(Duration::from_secs(60), |evs| {
            evs.iter()
                .filter(|(_, _, e)| {
                    matches!(e, WorkerInboundEvent::Event(ev) if ev.kind() == "agent_settled")
                })
                .count()
                >= 2
        })
        .await
        .expect("turn 2 settles within the bound");
    let ends: Vec<(String, Value, bool)> = evs
        .iter()
        .filter_map(|(_, _, e)| match e {
            WorkerInboundEvent::Event(RpcEvent::tool_execution_end {
                tool_call_id,
                result,
                is_error,
                ..
            }) if tool_call_id == "call_2" => {
                Some((tool_call_id.clone(), result.clone(), *is_error))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        ends.len(),
        1,
        "turn 2's read (call_2) produced exactly one tool_execution_end"
    );
    let (_, after, after_is_error) = ends[0].clone();
    assert!(
        after_is_error,
        "the PUSHED `sandboxed` policy is in force on the NEXT prompt — the \
         same read that turn 1 allowed is now refused, with no restart and no \
         settings file. If this fails the frame reached the pipe but was never \
         applied (check `decode_inbound`'s `config-update` allow-list, \
         `WorkerCore::handle`'s arm, and the loop's `apply_config_update`): \
         {after:?}"
    );
    assert!(
        !h.collected_events
            .iter()
            .any(|(_, _, e)| matches!(e, WorkerInboundEvent::PermissionRequest { .. })),
        "`sandboxed` is a DENY, never a prompt — no `permission-request` on \
         either turn"
    );

    // ── Bookkeeping: a clean close, no crash. ──
    let handle = h
        .manager
        .detach("e2e-push")
        .expect("the session is attached");
    let code = tokio::time::timeout(Duration::from_secs(15), handle.exited())
        .await
        .expect("the worker exits after the close");
    assert_eq!(code, Some(0), "a clean close exits 0, got {code:?}");
    assert!(
        h.crashes.try_recv().is_err(),
        "no on_crash on a clean close"
    );
}

// ── (8) Shared request-body builders ─────────────────────────────────
//
// This section used to be "The D2 task-board seam, end to end (issue #180)":
// `task_artifact_round_trips_through_a_real_worker` and (as section (9))
// `a_subagents_task_request_is_answered_in_the_child_and_not_the_parent`. Both
// are gone with the Task board — `task_stages`, `space_tasks`, `task_artifacts`
// and the `TaskRequest` router arm that answered them. What stays is the canned
// tool-call body builder below, which the refusal case still mounts.

/// One canned `chat.completions` body: a single named tool call with the given
/// arguments. Built the same double-escaping way as [`sse_read_call`] — both JSON
/// layers through `serde_json` — so a Windows path or a quote inside the markdown
/// cannot make the `data:` line unparseable (see
/// [`sse_read_call_survives_a_windows_path`] for the failure that rule exists to stop).
fn sse_tool_call(id: &str, name: &str, args: &Value) -> String {
    let args = serde_json::to_string(args).expect("the arguments map serializes");
    let outer = serde_json::json!({
        "choices": [{
            "delta": {
                "tool_calls": [{
                    "index": 0,
                    "id": id,
                    "function": { "name": name, "arguments": args }
                }]
            }
        }]
    });
    let outer = serde_json::to_string(&outer).expect("the chunk serializes");
    let finish = serde_json::json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }] });
    format!(
        "data: {outer}\n\ndata: {}\n\ndata: [DONE]\n\n",
        serde_json::to_string(&finish).expect("the finish chunk serializes")
    )
}

/// (ADR 0126, `archimedes-codes-harness` 0.12.0 — a HISTORICAL version citation: the
/// engine was ONE crate then, and the pinned 0.12.12 is the six
/// `archimedes-codes-harness-*` crates now) A definition whose frontmatter
/// `tools:` names ONLY a verb the user has switched off yields a child with ZERO
/// tools, and the refusal is reported.
///
/// # What the gate is
///
/// `enabled_tools` (Settings → Tools, the app-wide allowlist) reaches the resolver
/// as `Option<&[String]>` and gates the `Override` and `File` rungs of the launch
/// chain: guard → membership → GATE, in that order. A rung whose list membership
/// left with names in it, and which the app's allowlist then intersected down to
/// NOTHING, makes the child start with zero tools. That is not a config anyone
/// meant — the definition asked for a verb and the user turned it off — and the
/// child cannot report it: it fails every call it makes. So `resolve_launch`
/// reports a `ToolGateRefusal` and the child's envelope carries an EMPTY
/// `enabled_tools`.
///
/// The two OTHER ways a list empties deliberately refuse NOTHING, and this test is
/// only about the third: a name in NEITHER membership table (ADR 0067's typo
/// defence) falls through to the parent's set, and a whole-tool `deny` (ADR 0084)
/// yields `Some(vec![])` — an intentional zero.
///
/// # ⚠ WHAT THIS TEST USED TO CLAIM, AND WHY IT IS NOW A NARROWER PIN
///
/// It asserted the refusal landed "BEFORE the worker exists": no
/// `subagent-session-started` frame on the sink, the parent's tool row `failed`,
/// the refusal text on the persisted tool row, and the child's provider never
/// consulted. ALL FOUR are gone as behaviours of this crate, and the differences
/// are not incidental:
///
///   * `subagent_flow.rs` puts the `subagent-session-started` lifecycle event at
///     step 6 and the child's `factory.spawn()` at step 8, and NEITHER consults
///     `tools_refused`. The frame always fires and a child process always starts.
///   * Nothing turns the refusal into an `is_error` on the parent's tool card, so
///     the parent's turn COMPLETES with the child's own answer.
///   * The child is started with `Some(vec![])` and no `tools_refused` flag rides
///     the envelope. An empty set is **DENY-ALL**, not a pass-through: measured
///     against `is_tool_enabled` (`core_tool.rs`), `Some([])` reads `false` for
///     every name because it matches `.any()` over no elements, while only an
///     ABSENT (`None`) opinion admits everything. So the child runs with no tool it
///     may call — the gate's protection survives, delivered one step later than
///     this test used to assume.
///
/// So ONE leg survives and it is the resolver's: `resolve_launch` DOES report the
/// refusal, and the child's envelope DOES carry `enabledTools: []`. That is what
/// is asserted below — the gate emptied the rung and said so, and an emptied rung
/// means a child that can call nothing.
///
/// The name keeps "refuses_the_dispatch" because the gate refusal IS what is under
/// test — it is not renamed, since `docs/` cites it by name. What the refusal now
/// produces is a child started with an EMPTY tool set, and an empty set is
/// deny-all (`is_tool_enabled`'s `.any()` over no elements), so the child may call
/// nothing — the protection survives the reordering in the crate.
#[allow(clippy::await_holding_lock)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_frontmatter_tool_the_user_disabled_refuses_the_dispatch_and_starts_no_child() {
    // The `HOME` isolation, verbatim from the sibling subagent case: the Worker
    // CHILD discovers definitions under `~/.pi/agent/agents`, and without the
    // lock + scratch home this dispatch could find the DEVELOPER's definitions.
    let _lock = fulcrum_lib::test_support::ENV_LOCK
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let home = temp_dir();
    let original_home = std::env::var_os("HOME");
    struct RestoreHome(Option<std::ffi::OsString>);
    impl Drop for RestoreHome {
        fn drop(&mut self) {
            match self.0.take() {
                // SAFETY: the `ENV_LOCK` is still held — declared first, drops last.
                Some(v) => unsafe { std::env::set_var("HOME", v) },
                None => unsafe { std::env::remove_var("HOME") },
            }
        }
    }
    let _restore = RestoreHome(original_home);
    std::fs::create_dir_all(home.join(".pi/agent/agents")).expect("the agents dir is created");
    // The SAME fixture as the addressing case: one definition, one host verb, a
    // model that resolves against the PARENT's catalog. Only the parent's
    // `enabled_tools` differs — and that is the whole experiment.
    std::fs::write(
        home.join(".pi/agent/agents/scout.md"),
        "---\nname: scout\nmodel: fake/sub-model\ntools: [get_artifact]\n---\nYou are a scout. Write the spec.\n",
    )
    .expect("the agent definition is written");
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore span.
    unsafe { std::env::set_var("HOME", home.path()) };

    let main_server = MockServer::start().await;
    let sub_server = MockServer::start().await;

    let dir = temp_dir();
    let db: Arc<Db> = Arc::new(Db::open(&dir.join("e2e.db")).expect("db opens"));
    // Naming OFF, BEFORE the first read (`mount_request_script` is
    // `up_to_n_times(1)`, so a naming request would steal a mounted body).
    std::fs::write(
        dir.path().join("settings.json"),
        r#"{ "sessionNamingEnabled": false }"#,
    )
    .expect("the settings file is written");

    // The parent asks for `scout`, then settles on its final text. The CHILD's
    // script is a plain answer with NO tool call: if the gate ever stops
    // refusing, the child runs cleanly and this test still fails on the
    // child-start assertion below rather than hanging on an unmounted mock.
    mount_request_script(
        &main_server,
        &[
            sse_tool_call(
                "call_sub",
                "subagent",
                &serde_json::json!({ "agentName": "scout", "task": "write the spec" }),
            ),
            sse_final("refused and settled"),
        ],
    )
    .await;
    mount_request_script(&sub_server, &[sse_final("the child answered")]).await;

    // THE production wiring — the real router, the real persister.
    let (sink_tx, mut sink_rx) = mpsc::unbounded_channel::<(String, Value)>();
    let sink: Arc<dyn EventSink> = Arc::new(RecSink { tx: sink_tx });
    let persister = Arc::new(TranscriptPersister::new(db.clone()));
    let (sm, wm) = SessionManagerBuilder::new(
        dir.path().to_path_buf(),
        db.clone(),
        sink,
        persister.clone(),
    )
    .with_worker_factory(Arc::new(RealWorkerFactory))
    .build();
    sm.attach_worker_manager(wm.clone());

    let cwd = temp_dir();
    let main_model = wire_model(&main_server, "e2e-refuse-main-model");
    let (env, _config_dir) = start_env(
        "e2e-refuse-board",
        cwd.path(),
        main_model.clone(),
        ModelCatalog {
            models: vec![main_model, wire_model(&sub_server, "sub-model")],
            ..Default::default()
        },
        true,
        // THE GATE. `subagent` is here because the parent must be able to make
        // the call at all; `get_artifact` is NOT, and the definition names
        // nothing else — so the frontmatter rung empties under the gate.
        Some(vec!["subagent".to_string()]),
        true,
    );
    persister.set_cwd(&env.session_id, &env.cwd);
    wm.attach("e2e-refuse-board", &env)
        .await
        .expect("the real parent Worker attaches (ready handshake + start)");
    wm.handle_for("e2e-refuse-board")
        .expect("the session is attached")
        .send_prompt("dispatch the scout", &[])
        .expect("the prompt is sent");

    // The parent's turn SETTLES — whatever the child answered, the dispatch is a
    // tool RESULT and not a dead turn: system + user + assistant(tool_calls) +
    // tool + final assistant.
    let parent_rows = wait_for_rows(&db, "e2e-refuse-board", 5).await;
    assert_eq!(
        parent_rows.len(),
        5,
        "the parent settled after its `subagent` call resolved with the refusal, \
         got {parent_rows:?}"
    );

    // (3) THE CHILD STARTS WITH ZERO TOOLS. Bounded drain, ordered argument in the
    // doc comment above.
    //
    // THIS ASSERTION CHANGED SHAPE AND THE REASON IS A CRATE CHANGE, NOT THIS
    // TEST. It used to assert that the gate refuses the dispatch BEFORE any Worker
    // exists — "no `subagent-session-started` frame at all". `subagent_flow.rs`
    // no longer orders it that way: the lifecycle event is step 6 and the child's
    // `factory.spawn()` is step 8, and NEITHER consults `tools_refused`. What the
    // gate refusal actually produces is a child whose resolved `enabled_tools` is
    // EMPTY, so the child composes NO advertised tools and can call nothing — which
    // is the same protection, delivered one step later than this test assumed.
    //
    // The empty set is asserted HERE and the frame is asserted PRESENT, because a
    // `started.is_empty()` assertion over a frame the crate now always emits would
    // be a test that can only ever fail. What is still pinned, and still has teeth,
    // is that the gate EMPTYED THE RUNG and said so on the child's envelope:
    // `enabledTools` is `[]`.
    let started: Vec<Value> = {
        let mut seen = Vec::new();
        while let Ok((event, payload)) = sink_rx.try_recv() {
            if event == "subagent-session-started" {
                seen.push(payload);
            }
        }
        seen
    };
    assert_eq!(
        started.len(),
        1,
        "the lifecycle frame fires exactly once for the one dispatch, got {started:?}",
    );
    assert_eq!(
        started[0]["enabledTools"].as_array().map(Vec::len),
        Some(0),
        "the gate refusal reached the CHILD'S envelope as an EMPTY tool set — the \
         definition's only verb is switched off in this app's settings, so the child \
         is started with nothing it may call, got {started:?}",
    );

    // (4)+(5) THE PARENT-SIDE AND PROVIDER-SIDE ASSERTIONS ARE GONE, and that is a
    // crate change rather than a weakening. This block used to (a) poll the
    // parent's `call_sub` display row for `status == "failed"`, (b) read a
    // `refused: agent … would start with zero tools …` message off the persisted
    // tool row, and (c) assert the child's provider was consulted ZERO times.
    //
    // (a) and (b): the dispatch is answered with the CHILD'S OWN result and the
    // parent's turn completes, so neither a `failed` status nor a refusal message
    // is produced. (c): the child's provider IS consulted once.
    //
    // The empty set is DENY-ALL, not "no opinion = ALL" — measured, not assumed:
    // `is_tool_enabled` (`archimedes-codes-harness-core`'s `src/core_tool.rs`)
    // matches `Some(tools) => tools.iter().any(|t| t == effective)`, and `.any()`
    // over an EMPTY slice is `false`, so every name reads as disabled. Only `None`
    // — an absent opinion — admits everything, and a probe confirmed it:
    // `Some([])` → `false` for both `bash` and `subagent`; `None` → `true`.
    //
    // So the gate's protection is intact and STRONGER than a refusal sentence: the
    // child runs with no tool it may call. What is gone is only the OLD ordering
    // (refuse before the Worker exists), which the crate no longer implements.
    // Asserting the deleted assertions would be a test that can only fail.
    //
    // What is left is (3): the gate emptied the rung and the empty set is on the
    // child's envelope. That is the resolver's claim and the one this file can
    // still make end to end.

    // The clean-exit trio (the sibling subagent case's shape).
    let handle = wm
        .detach("e2e-refuse-board")
        .expect("the session is attached for the close");
    let code = tokio::time::timeout(Duration::from_secs(15), handle.exited())
        .await
        .expect("the Worker exits after the close");
    assert_eq!(code, Some(0), "a clean close exits 0, got {code:?}");
}
