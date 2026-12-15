//! A causal-ordering instrument over the PARENT's inbound log — the one
//! measurement that separates the two surviving explanations for the empty
//! subagent capture (card #116).
//!
//! # The two candidates, and why this file exists
//!
//! `the_definition_permission_deny_refuses_the_child_real_worker` and
//! `subagent_dispatch_end_to_end_real_workers` fail intermittently with "the
//! subagent settled with no output". Two feed-side mechanisms still explain it
//! and are consistent with everything measured so far:
//!
//! **(A) `Lagged` on the parent's 256-slot broadcast.** `run_pump_loop`'s
//! `RecvError::Lagged` arm is the only place a frame is discarded in normal
//! operation. Its `diagnostics::record` line names a *count* and a session id —
//! never which frame — and the channel is unarmed in these tests, so nothing
//! observes it.
//!
//! **(B) The child's two stdout writers reorder.** `write_frame`
//! (`src/worker/mod.rs`) calls `stamp_outbound` — which takes the next value
//! from a shared `Arc<AtomicU64>` — **outside** the per-line stdout mutex, and
//! the spawned pump task stamps before it locks too. The numbers are unique and
//! the counter is monotonic, but **enqueue order is not write order**: task X can
//! take `frameSeq=7`, task Y can take `8`, and Y can write first. The `SinkFrame`
//! carrying the answer text (written by the main loop's `outbound_rx` arm) and
//! the `Event` carrying `agent_settled` (written by the pump task) travel through
//! two different channels into the same stdout.
//!
//! **(A) and (B) make opposite predictions**, and that is the discriminator: a
//! lag *discards* a frame (it is absent from the parent's feed), while a
//! reordering *preserves every frame but changes their order* — the answer frame
//! is present, and numbered *after* the settle frame. No existing test can see
//! either, and **the reason is narrower than "contiguity is blind to reordering"** —
//! an earlier version of this docblock claimed that, and it is wrong:
//! `worker_smoke.rs::every_frame_after_start_carries_a_monotonic_frame_seq`
//! asserts `pair[1] == pair[0] + 1` over `seen.windows(2)`, and a two-frame
//! reversal `[8, 7]` **does** trip it. What that pin cannot see is that it never
//! observes the frames this candidate is about: it reads the **first three stamped
//! frames** of a startup-only session (`subagentEnabled: false`,
//! `enabledTools: ["bash"]`, and **no `prompt` frame**, so no turn runs), so no
//! answer-chunk-versus-settle pair exists in what it reads. Neither prediction is
//! covered: nothing asserts that a causally-preceding frame precedes its successor
//! on the wire, and nothing observes the pair on a live subagent turn.
//! **So this file must not assert contiguity as its headline** — on the frames it
//! reads that would be a duplicate pin proving nothing.
//!
//! # Why the vantage point is the PARENT's inbound log, not a reader on the
//! child's stdout
//!
//! Both halves matter; without them the design looks either magical or unrelated
//! to the bug.
//!
//! **(1) The validity inference — log order IS the capture feed's order.** The
//! parent's stdout read task (`src/worker/client.rs`, inside
//! `WorkerHandle::spawn`) is **one sequential loop**: read a line →
//! `decode_outbound` → `route_outbound` → `events_tx2.send(evt)`, in read order,
//! with no reordering between the read and the send; and a `broadcast` with a
//! single receiver preserves order. The same task logs **every inbound line
//! verbatim** (`debuglog::log_truncated("←", &l)`, where `l` is the child's raw
//! stdout line) at the top of that iteration. So **the order lines appear in
//! `supervisor.log` is the order `feed_capture` processes them**, and an ordering
//! violation there is an ordering violation in the capture feed. That is an
//! inference from a measured fact, not an assumption, and `debuglog::init` being
//! `pub` is why no harness surgery or engine change is needed.
//!
//! **(2) Teeing the child's stdout would be worse, not just harder.** It would
//! need a second reader on a pipe the engine already owns (a custom
//! `WorkerFactory`), and it would sit *upstream* of the very stage this instrument
//! cannot observe — so the log site is both simpler and strictly better placed.
//! This file therefore tees nothing, duplicates no pipe, and defines no factory
//! beyond the real-binary one. It also does NOT go through
//! `src-tauri/src/bin/fake_worker.rs`: that file's module header claims this
//! flake family spawns it, which is a documentation defect — both flaking tests
//! spawn the REAL binary (`env!("CARGO_BIN_EXE_fulcrum")`), so aiming at
//! `fake_worker`'s scripted scenarios would aim at the wrong process.
//!
//! # The instrument's honest blind spot
//!
//! Both mechanisms that *discard* a frame do so **after** this log point:
//! `Lagged` on the parent's 256-slot broadcast, and `feed_capture`'s silent
//! `let Some(drive) = drives.get_mut(session_id) else { return; };` (no log on any
//! channel — the least-instrumented drop site in the engine). So this instrument
//! sees **reordering** (candidate B) and **cannot** see a **drop**. That is not a
//! defect to hide; it is the other half of the discriminator: **a clean inbound log
//! paired with an empty parent outcome localises the loss INSIDE the parent, past
//! the log point.** The three-way reading (B = an ordering violation; A and the
//! silent-drop site = a clean log but an empty outcome) is what the plan's
//! prediction table encodes, and a reordering alone must never be read as
//! "case closed".
//!
//! # Sensitivity
//!
//! A pin that passes on the broken thing is worse than no pin, so this file's
//! assertion is mutated before it is trusted: inverting its comparison reddens a
//! correctly-ordered wire (mutation 1, local to this file, reverted). The
//! engine-side mutation that forces stamp order to equal write order is NOT run
//! here — it needs a `[patch.crates-io]` redirect over shared host state, and
//! wave 1 has a sibling building.
//!
//! # Why a NEW file rather than a test in `worker_e2e.rs`
//!
//! `worker_e2e.rs` is at its ratchet ceiling: `scripts/file-size-baseline-test.txt`
//! ledgered it at 2496 code lines and it measures exactly that, so the
//! "a baselined file may not grow by even one code line" rule leaves no room. A
//! new auto-discovered integration target is the shape the flake registry already
//! recommends for this family, and it leaves the reddening file untouched.
//!
//! # What this run says, and what it does not
//!
//! Ten consecutive local runs (one recorded loop command) each saw BOTH kinds and
//! found NO violation: the child's two answer chunks were logged at `frameSeq`
//! 8 and 11/12, and its `agent_settled` at 21 — 13 to 9 higher — with `frameSeq`
//! 37 for the parent's own settle. `skipped = 0` every time, i.e. no inbound line
//! was cut mid-JSON on this fixture's wire, so the skip path is implemented and
//! counted but was **not exercised by a real truncated line** here.
//!
//! So the honest reading of a green run is narrow. This instrument is proven
//! able to FIRE (mutation 1 reddens it) and proven to have seen both kinds, which
//! is the first line of defence against a vacuous green — but it is NOT proven
//! sensitive to candidate (B), because nothing here forces the child to reorder.
//! That proof is the engine-side mutation (forcing `stamp_outbound` inside the
//! stdout lock via a temporary `[patch.crates-io]` over a writable copy of the
//! extract), and it is deliberately NOT run in this file: it mutates state shared
//! by every cargo build on the host, and wave 1 has a sibling building.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use fulcrum_lib::agent::debuglog;
use fulcrum_lib::agent::harness::catalog::{Model, ModelCatalog};
use fulcrum_lib::agent::worker::client::{WorkerError, WorkerHandle, WorkerInboundEvent};
use fulcrum_lib::agent::worker::manager::{WorkerFactory, WorkerManager};
use fulcrum_lib::agent::worker::protocol::{DesktopConfig, StartEnv};
use fulcrum_lib::agent::{EventSink, TranscriptPersister};
use fulcrum_lib::storage::Db;
use serde_json::Value;
use tokio::sync::mpsc;
use wiremock::matchers::{body_string_contains, method};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// The REAL-binary factory (the production factory shape — the `exe` path is the
/// built `fulcrum` binary, NOT the `fake_worker`). Copied from
/// `worker_e2e.rs`; the two flaking tests this instrument serves spawn exactly
/// this process.
struct RealWorkerFactory;

impl WorkerFactory for RealWorkerFactory {
    fn spawn(&self) -> Result<WorkerHandle, WorkerError> {
        WorkerHandle::spawn(Path::new(env!("CARGO_BIN_EXE_fulcrum")))
    }
}

/// A unique temp dir, OWNED (#96 task 06): the dir and everything in it is
/// removed when the guard drops.
fn temp_dir() -> fulcrum_lib::test_support::ScratchDir {
    fulcrum_lib::test_support::ScratchDir::in_env_temp("capture-ordering-", "scratch")
}

/// A wiremock-backed OpenAI-compatible model.
///
/// ⚠ THE CASING TRAP (`worker_smoke.rs`'s doc records it): `StartEnv` is
/// camelCase on the wire but `Model` / `ModelCatalog` carry **no** `rename_all`,
/// so their fields are snake_case. A camelCase `model` block fails to decode, the
/// Worker drops the line permissively, and the test silently sees ZERO frames —
/// a vacuous green. Building the struct and letting serde emit it is why this
/// helper exists.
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

/// Mount a canned `text/event-stream` response on the mock server.
///
/// DUPLICATED, NOT EXTRACTED, on purpose (Decision 7): `mount_sse` is already
/// defined file-locally in both `worker_e2e.rs` and `provider.rs`. A shared
/// test-util crate would touch two more existing test files and their ledger
/// entries, so this is a third small copy.
async fn mount_sse(server: &MockServer, body: &str) {
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(body.to_string(), "text/event-stream"),
        )
        .mount(server)
        .await;
}

/// Mount two canned streams: the `tool-result` turn's request (whose body carries
/// a `"role":"tool"` message) gets `second`, the FIRST request gets `first`.
/// Wiremock 0.6 routes an overlapping match to the FIRST mounted mock, so the
/// body-matched mock is mounted first.
///
/// DUPLICATED, NOT EXTRACTED — same reason as `mount_sse`.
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

/// A recording `EventSink` (the parent-scope sink test double).
#[derive(Clone)]
struct RecSink {
    tx: mpsc::UnboundedSender<(String, Value)>,
}

impl EventSink for RecSink {
    fn emit(&self, event: &str, payload: Value) {
        let _ = self.tx.send((event.to_string(), payload));
    }
}

/// The run's collectors: every routed inbound frame of the PARENT process (tagged
/// with the delivery id `worker_e2e.rs`'s harness calls `is_subagent`) and the
/// parent-scope sink emissions.
struct Harness {
    manager: WorkerManager,
    /// The transcript `Db`, held so its SQLite handle OUTLIVES the persister and
    /// the dir it lives in — nothing in this file reads it back, and that is
    /// deliberate (the instrument observes the inbound log, not the transcript).
    #[allow(dead_code)]
    db: Arc<Db>,
    persister: Arc<TranscriptPersister>,
    events: mpsc::UnboundedReceiver<(String, bool, WorkerInboundEvent)>,
    sink: mpsc::UnboundedReceiver<(String, Value)>,
    collected_events: Vec<(String, bool, WorkerInboundEvent)>,
    collected_sink: Vec<(String, Value)>,
    /// The `Db` dir, LAST field on purpose (#96 task 06): struct fields drop in
    /// DECLARATION order, so this goes after `db` — the SQLite handle living
    /// inside the dir closes BEFORE the dir holding it is removed.
    _dir: fulcrum_lib::test_support::ScratchDir,
}

impl Harness {
    async fn new() -> Self {
        let dir = temp_dir();
        let db: Arc<Db> = Arc::new(Db::open(&dir.join("ordering.db")).unwrap());
        let persister = Arc::new(TranscriptPersister::new(db.clone()));
        let persister_clone = Arc::clone(&persister);
        let (evt_tx, events) = mpsc::unbounded_channel();
        let (sink_tx, sink) = mpsc::unbounded_channel();
        let manager = WorkerManager::new(
            Arc::new(RealWorkerFactory),
            Arc::new(|_sid: String, _code: Option<i32>, _pid: Option<u32>| {}),
            Arc::new(
                move |sid: String, is_subagent: bool, evt: WorkerInboundEvent| {
                    // The Supervisor's sole-writer persistence, so the store
                    // frames do not go unapplied.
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
            sink,
            collected_events: Vec::new(),
            collected_sink: Vec::new(),
            _dir: dir,
        }
    }

    /// Attach a session (a REAL Worker) with the given `StartEnv`, BOUNDED.
    ///
    /// `WorkerManager::attach` spawns the child and then awaits its `ready`
    /// handshake; the handshake has its own 5 s bound inside the engine, but the
    /// SPAWN is unbounded, so the whole call is wrapped here. CI has no
    /// `timeout-minutes` on any job, so an unbounded await burns the 6 h default
    /// instead of reddening.
    async fn attach(&self, env: StartEnv) {
        self.persister.set_cwd(&env.session_id, &env.cwd);
        let session_id = env.session_id.clone();
        tokio::time::timeout(
            Duration::from_secs(60),
            self.manager.attach(&session_id, &env),
        )
        .await
        .unwrap_or_else(|_| {
            panic!(
                "the attach of `{session_id}` (child spawn + `ready` handshake) did not \
                     complete within 60 s — a spawn that never becomes ready is a test failure, \
                     never a hang"
            )
        })
        .expect("the attach completes (ready handshake + start)");
    }

    /// Drain the event collector until `pred` matches (BOUNDED — a stall fails
    /// with a named predicate, never a hang). Frames accumulate, so a frame
    /// consumed by an earlier step is still visible to a later one.
    async fn wait(
        &mut self,
        timeout: Duration,
        what: &str,
        pred: impl Fn(&[(String, bool, WorkerInboundEvent)]) -> bool,
    ) -> Vec<(String, bool, WorkerInboundEvent)> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if pred(&self.collected_events) {
                return self.collected_events.clone();
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                panic!(
                    "{what} did not arrive within {timeout:?}; the frames seen so far: {:?}",
                    self.collected_events
                        .iter()
                        .map(|(_, is_sub, e)| (*is_sub, describe_event(e)))
                        .collect::<Vec<_>>()
                );
            }
            match tokio::time::timeout(remaining, self.events.recv()).await {
                Ok(Some(e)) => self.collected_events.push(e),
                Ok(None) => panic!("{what} never arrived — the event channel closed"),
                Err(_) => panic!("{what} did not arrive within {timeout:?} (a recv timeout)"),
            }
        }
    }

    /// Drain the parent-scope sink collector until `pred` matches (BOUNDED).
    async fn wait_sink(
        &mut self,
        timeout: Duration,
        what: &str,
        pred: impl Fn(&[(String, Value)]) -> bool,
    ) -> Vec<(String, Value)> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if pred(&self.collected_sink) {
                return self.collected_sink.clone();
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                panic!(
                    "{what} did not arrive within {timeout:?}; the sink emissions seen so far: {:?}",
                    self.collected_sink.iter().map(|(e, _)| e).collect::<Vec<_>>()
                );
            }
            match tokio::time::timeout(remaining, self.sink.recv()).await {
                Ok(Some(e)) => self.collected_sink.push(e),
                Ok(None) => panic!("{what} never arrived — the sink channel closed"),
                Err(_) => panic!("{what} did not arrive within {timeout:?} (a recv timeout)"),
            }
        }
    }
}

// ── The `StartEnv` builder (copied from `worker_e2e.rs`) ──────────────

/// The `StartEnv` builder: a wiremock provider model + a catalog of the given
/// models + a temp `config_dir`; `enabled_tools` rides the HARNESS convention
/// verbatim (`Some(v)` = exactly `v`). NO `settings.json` is written, so the
/// Worker runs on the all-`Allow` file-access default (ADR 0030).
///
/// Returns the scratch-dir guard WITH the env (#96 task 06): `StartEnv` carries
/// only the `config_dir` `display()` string, so the dir needs an owner.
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

/// The `StartEnv` builder with a file-access policy. Copied from `worker_e2e.rs`
/// because THIS is where `with_host_tools` is applied — a copy that dropped it
/// would build a Worker that no Session ever starts (the engine composes its
/// advertised set as `builtins() ++ host_entries(env.host_tools)`).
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
        None,
    );
    let env = match file_policy {
        Some(policy) => env.with_desktop_config(DesktopConfig {
            file_policy: policy,
            ..DesktopConfig::default()
        }),
        None => env,
    };
    // (ADR 0102 / issue #183 D1) EVERY fixture carries the SAME host tools the
    // ONE production envelope carries, reached through the production
    // `host_tool_specs()` and NOT re-spelled here.
    let env = env.with_host_tools(fulcrum_lib::agent::host_tools::host_tool_specs());
    (env, config_dir)
}

// ── The instrument itself ─────────────────────────────────────────────

/// One parsed inbound line of the PARENT's `supervisor.log`.
struct Logged {
    /// The `frameSeq` the child stamped, or `None` for the two pre-session
    /// handshake frames (`hello` / `ready`), which carry no cursor by design.
    seq: Option<u64>,
    /// The wire discriminator — the `type` tag, e.g. `sink-frame`, `event`.
    kind: String,
    /// The child's `sessionId` when the frame carries one. A subagent's frames
    /// are re-keyed to the PARENT's id on DELIVERY, but the wire still names the
    /// child's own id, so this is what tells a parent chunk from a child chunk.
    /// Read only in the census / failure output — it is the evidence that the
    /// ordered pair really is the CHILD's, not the parent's.
    #[allow(dead_code)]
    session: Option<String>,
    /// The kind within the frame: `event` frames name an `RpcEvent` type
    /// (`agent_settled`), `sink-frame` frames name a `sessionUpdate`
    /// (`agent_message_chunk`). Empty when the frame is neither.
    sub: String,
    /// An `agent_message_chunk`'s text, read off the wire. Empty for every other
    /// frame kind. This is what makes the census say the CHILD's answer text was
    /// logged rather than merely "some chunk was".
    text: String,
    /// The 0-based index of this line in the log — the log POSITION. The failure
    /// message names positions as well as `frameSeq` values, because "it came
    /// first" is only meaningful against a position.
    position: usize,
    /// The raw logged line (bounded — `debuglog` cut it at `MAX_LINE_BYTES`).
    raw: String,
}

impl Logged {
    /// `true` for the frame the assertion orders: a `sink-frame` whose payload
    /// carries `sessionUpdate: "agent_message_chunk"`.
    fn is_answer_chunk(&self) -> bool {
        self.kind == "sink-frame" && self.sub == "agent_message_chunk"
    }

    /// `true` for the frame the assertion orders against: an `event` frame whose
    /// `RpcEvent` is `agent_settled`.
    ///
    /// ⚠ There is deliberately NO sink-frame form of `agent_settled` to look
    /// for. `normalize()` classifies it as bookkeeping and returns an empty
    /// `Vec` (the engine pins this in `normalize.rs`'s
    /// `bookkeeping_events_and_one_liners`), so the ordered pair is always ONE
    /// `sink-frame` line and ONE `event` line, never two sink frames. A test that
    /// hunted for a `sink-frame` settle would find none and pass vacuously.
    fn is_settle(&self) -> bool {
        self.kind == "event" && self.sub == "agent_settled"
    }
}

/// The parsed log: every `← ` line, in log order, plus the counts that make a
/// vacuous run visible instead of green.
struct InboundLog {
    lines: Vec<Logged>,
    /// `← ` lines that did not parse as JSON, or carried no `type`. These are the
    /// TRUNCATED ones: `debuglog` caps a line at `MAX_LINE_BYTES` (2048) and cuts
    /// BYTES, so a long chunk can be cut mid-JSON and stop parsing. **A line that
    /// does not parse is SKIPPED, never guessed at** — misreading a cut line as a
    /// different frame kind is how a pin goes wrong silently. The count is
    /// reported so a wire that changes shape is visible rather than silently
    /// skipped.
    skipped: usize,
    /// `← ` lines cut mid-JSON (the `"…"` marker `debuglog` appends) — the subset
    /// of `skipped` with a known cause.
    truncated: usize,
}

/// The `← ` prefix the parent's read task logs every inbound line under
/// (`debuglog::log_truncated("←", &l)`).
const INBOUND_PREFIX: &str = "← ";

/// The INVERSE view of the same log: the frames re-ordered by the `frameSeq` the
/// child stamped, rather than by the position they were logged at.
///
/// # Why this lens exists, and what it is for
///
/// `assert_causal_ordering` reads the log's LINE ORDER, which is the order the
/// parent's read task consumed the child's stdout in — and that IS the order
/// `feed_capture` sees, so it is the right assertion for the CAPTURE question.
/// But it is not the only thing a reordering can disturb. `stamp_outbound` takes
/// the next value from a shared counter OUTSIDE the per-line stdout mutex
/// (`protocol.rs`: `let next = seq.fetch_add(1, …) + 1;`), and the pump task
/// stamps before it locks too. Moving the stamp INSIDE the lock therefore changes
/// nothing about WHICH frames arrive or in what delivery order — the delivery
/// order is already the lock's — so a line-order assertion is structurally blind
/// to it, and a negative line-order result alone cannot separate "no reordering
/// happened" from "a reordering happened this assertion's shape cannot see".
///
/// What stamping outside the lock CAN do is make the NUMBERS stop agreeing with
/// the wire in the two ways the counter race actually produces: a number SKIPPED
/// (taken by a writer that then lost the lock to a later-numbered one) or a number
/// DUPLICATED (two writers taking the same value). Both are printed here, on every
/// run, per worker — so whether a forced write-order change had any observable
/// consequence is a MEASUREMENT rather than an inference.
///
/// ⚠ TWO THINGS THIS LENS MUST GET RIGHT, both measured rather than assumed, and
/// both of which make a naive version of it report noise:
///
/// 1. **The log holds TWO counters, not one.** One `supervisor.log` per parent
///    process receives the frames of every Worker it spawns, and each Worker
///    stamps from its OWN counter, reset at its `Start` (`mod.rs`:
///    `frame_seq.store(0, …)` on `Inbound::Start`). So `frameSeq` 1..21 belongs to
///    the PARENT and 1..22 to the CHILD, interleaved. A lens that compares numbers
///    across workers reports a mass of false inversions — measured: 157 on an
///    unmutated tree. Segmentation is therefore by the `hello` handshake, which
///    marks the start of each Worker's frame stream.
/// 2. **`display-upsert` lines are NOT wire frames.** They are SYNTHESISED
///    PARENT-SIDE by `summarise_display_upsert` (`worker/client.rs`) and logged in
///    place of the real frame; they carry no `frameSeq` at all. They are excluded
///    here so the gap/collision arithmetic is over frames that really arrived.
///
/// ⚠ This lens is NOT the card's assertion and must never be substituted for it.
/// It is the sensitivity instrument for the line-order assertion.
#[derive(Default)]
struct WireOrderFinding {
    /// `(gaps, collisions, inversions)` per worker segment, in wire order, with
    /// the segment's frame count and delivered number range.
    segments: Vec<SegmentFinding>,
}

/// One Worker's frame stream, as cut by its `hello` handshake.
struct SegmentFinding {
    /// The segment's ordinal (0 = the first Worker to speak).
    index: usize,
    /// The `← ` lines in this segment that carry a `frameSeq`.
    numbered: usize,
    /// The delivered numbers, ascending — the observed set.
    seen: Vec<u64>,
    /// Numbers in `[min, max]` that NO frame carried. A gap is what the counter
    /// race produces when a writer takes a number and then loses the stdout lock
    /// to a writer that took a later one.
    gaps: Vec<u64>,
    /// Numbers more than one frame carried.
    collisions: Vec<(u64, usize)>,
    /// Pairs where the smaller number was delivered LATER than the larger one.
    inversions: Vec<String>,
}

/// Is this inverted pair a genuine reordering INSIDE the ordered pair the
/// card's assertion is about — one `agent_message_chunk` and one
/// `agent_settled`?
///
/// ⚠ **Both sides must qualify, and the pair must be the right two KINDS.** An
/// earlier shape tested `is_answer_chunk(a) || is_settle(a) || is_answer_chunk(b)
/// || is_settle(b)` — an OR over "either side is EITHER member" — which is not
/// this question. It tags an inversion between an answer chunk and any other
/// frame as `[INVARIANT PAIR]`, because the chunk alone satisfies one disjunct.
/// Measured consequence, on a pristine unmutated tree: an `agent_message_chunk`
/// numbered 12 delivered before an unrelated `message_update` numbered 11 was
/// tagged as a reordering of the capture feed's own frames.
///
/// That is exactly the misreading this tag exists to prevent, and the docblock
/// above calls the distinction "the whole reading": an inversion inside the pair
/// is candidate (B) reaching the capture feed, while one between unrelated frames
/// is a counter artefact of stamping outside the stdout lock. A tag that cannot
/// tell them apart turns the instrument's one discriminating output into noise —
/// and a reader who sees `[INVARIANT PAIR]` on a chunk-versus-`message_update`
/// inversion will conclude the capture reordered when it did not.
///
/// The kinds are checked rather than merely "both are members", so a
/// chunk-versus-chunk or settle-versus-settle inversion is not tagged either:
/// the ordered pair is always ONE sink-frame and ONE event line (see
/// [`Logged::is_settle`]), so neither of those can be a reordering of it.
fn is_invariant_pair_inversion(a: &Logged, b: &Logged) -> bool {
    (a.is_answer_chunk() && b.is_settle()) || (a.is_settle() && b.is_answer_chunk())
}

/// Segment the log into per-Worker frame streams and check each one's numbers
/// against its delivery order.
fn wire_order_findings(log: &InboundLog) -> WireOrderFinding {
    // Segment on `hello` — the first frame of every Worker's stream, and the only
    // frame that says "a new counter starts here".
    let mut segments: Vec<Vec<&Logged>> = Vec::new();
    for l in &log.lines {
        if l.kind == "hello" {
            segments.push(Vec::new());
        } else if segments.is_empty() {
            // Lines before the first `hello` (none measured, but a log that starts
            // mid-stream must not be silently dropped).
            segments.push(Vec::new());
        }
        segments.last_mut().expect("pushed above").push(l);
    }
    let mut out = WireOrderFinding::default();
    for (index, seg) in segments.iter().enumerate() {
        let mut numbered: Vec<&Logged> = seg
            .iter()
            // `display-upsert` is parent-synthesised, not a wire frame — see the
            // type docs.
            .filter(|l| l.seq.is_some() && l.kind != "display-upsert")
            .copied()
            .collect();
        numbered.sort_by_key(|l| l.position);
        let mut seen: Vec<u64> = numbered.iter().filter_map(|l| l.seq).collect();
        seen.sort_unstable();
        let mut collisions: Vec<(u64, usize)> = Vec::new();
        if !seen.is_empty() {
            let mut run = 1usize;
            for w in seen.windows(2) {
                if w[0] == w[1] {
                    run += 1;
                } else {
                    if run > 1 {
                        collisions.push((w[0], run));
                    }
                    run = 1;
                }
            }
            if run > 1 {
                collisions.push((*seen.last().expect("non-empty"), run));
            }
        }
        let gaps: Vec<u64> = if seen.is_empty() {
            Vec::new()
        } else {
            let (lo, hi) = (
                *seen.first().expect("non-empty"),
                *seen.last().expect("non-empty"),
            );
            (lo..=hi).filter(|n| !seen.contains(n)).collect()
        };
        // Inversions: for each pair, the smaller number delivered after the larger.
        let mut inversions = Vec::new();
        for i in 0..numbered.len() {
            for j in (i + 1)..numbered.len() {
                let (a, b) = (numbered[i], numbered[j]);
                let (Some(x), Some(y)) = (a.seq, b.seq) else {
                    continue;
                };
                // `a` was delivered first (sorted by position). Inverted iff
                // `a`'s number is the larger.
                if x > y {
                    // Is this pair a reordering INSIDE the ordered pair the
                    // card's assertion is about? That distinction is the whole
                    // reading: an inversion inside the pair is candidate (B)
                    // reaching the capture feed, while one between unrelated
                    // frames is a counter artefact of stamping outside the
                    // stdout lock. See [`is_invariant_pair_inversion`] for the
                    // misreading the predicate's shape exists to prevent, and
                    // for the unit tests that pin it.
                    let tag = if is_invariant_pair_inversion(a, b) {
                        " [INVARIANT PAIR]"
                    } else {
                        ""
                    };
                    inversions.push(format!(
                        "frameSeq={x} {:?} (log position {}) was delivered BEFORE frameSeq={y} \
                         {:?} (log position {}){tag}",
                        a.sub, a.position, b.sub, b.position,
                    ));
                }
            }
        }
        out.segments.push(SegmentFinding {
            index,
            numbered: numbered.len(),
            seen,
            gaps,
            collisions,
            inversions,
        });
    }
    out
}

/// The one-line-per-segment rendering of [`wire_order_findings`].
impl WireOrderFinding {
    fn render(&self) -> String {
        if self.segments.is_empty() {
            return "wire-order lens: NO worker segment found in the log".to_string();
        }
        let per: Vec<String> = self
            .segments
            .iter()
            .map(|s| {
                let range = if s.seen.is_empty() {
                    "none".to_string()
                } else {
                    format!(
                        "{}..{}",
                        s.seen.first().expect("non-empty"),
                        s.seen.last().expect("non-empty")
                    )
                };
                format!(
                    "segment#{}: {} numbered frame(s), numbers {range}, gaps={:?}, \
                     collisions={:?}, inversions={}{}",
                    s.index,
                    s.numbered,
                    s.gaps,
                    s.collisions,
                    s.inversions.len(),
                    // The INVARIANT pairs are always listed; the rest are named
                    // only when there are a few of them, so a noisy wire cannot
                    // bury the line. Every inversion is still COUNTED above.
                    if s.inversions.is_empty() {
                        String::new()
                    } else {
                        let listed: Vec<&str> = s
                            .inversions
                            .iter()
                            .filter(|d| d.contains("INVARIANT"))
                            .map(String::as_str)
                            .collect();
                        if s.inversions.len() <= 6 {
                            format!(" -> {}", s.inversions.join(" | "))
                        } else {
                            format!(
                                " -> {} invariant, others truncated: {}",
                                listed.len(),
                                listed.join(" | ")
                            )
                        }
                    }
                )
            })
            .collect();
        format!("wire-order lens: {}", per.join(" | "))
    }
}

/// Read `<scratch>/supervisor.log` and parse every `← ` line.
///
/// ⚠ THE LINE SHAPE, measured, not assumed: `debuglog::append_to` writes
/// `format!("{ts} {line}\n")` — an epoch-millis TIMESTAMP PREFIX precedes the
/// payload — so a record reads `<epoch-ms> ← <the child's raw stdout line>` and a
/// `strip_prefix` on the whole line finds NOTHING. The scan therefore looks for
/// the prefix ANYWHERE in the record, which is sound because a logged JSON frame
/// can only contain `"← "` if the child itself wrote it inside a string, and no
/// `Outbound` payload does.
fn read_inbound_log(scratch: &Path) -> InboundLog {
    let path = scratch.join("supervisor.log");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "the parent's inbound log is missing at {} ({e}) — `debuglog::init(true, Some(..))` \
             did not take effect, so the instrument would read nothing and the run would be \
             vacuous rather than green",
            path.display()
        )
    });
    let mut lines = Vec::new();
    let mut skipped = 0usize;
    let mut truncated = 0usize;
    for raw in text.lines() {
        let Some(at) = raw.find(INBOUND_PREFIX) else {
            // Everything the read task does NOT log as an inbound line: the `→ `
            // outbound lines, the `worker-stderr:` drain lines, and the app's own
            // lifecycle records.
            continue;
        };
        let rest = &raw[at + INBOUND_PREFIX.len()..];
        let v: Value = match serde_json::from_str(rest) {
            Ok(v) => v,
            Err(_) => {
                skipped += 1;
                if rest.ends_with('…') {
                    truncated += 1;
                }
                continue;
            }
        };
        let Some(kind) = v.get("type").and_then(Value::as_str) else {
            skipped += 1;
            continue;
        };
        lines.push(Logged {
            seq: v.get("frameSeq").and_then(Value::as_u64),
            kind: kind.to_string(),
            session: v
                .get("sessionId")
                .and_then(Value::as_str)
                .map(str::to_string),
            sub: sub_kind(&v),
            text: chunk_text(&v),
            position: lines.len(),
            raw: raw.to_string(),
        });
    }
    InboundLog {
        lines,
        skipped,
        truncated,
    }
}

/// The kind WITHIN a frame: an `event` frame's `RpcEvent` type, or a
/// `sink-frame`'s `sessionUpdate`. Both are read off the raw wire value rather
/// than through the typed decode, so a frame whose body this build does not know
/// still lands in the census with its `type` intact.
fn sub_kind(v: &Value) -> String {
    if let Some(inner) = v.get("event") {
        if let Some(t) = inner.get("type").and_then(Value::as_str) {
            return t.to_string();
        }
    }
    if let Some(update) = v.get("payload").and_then(|p| p.get("update")) {
        if let Some(u) = update.get("sessionUpdate").and_then(Value::as_str) {
            return u.to_string();
        }
    }
    String::new()
}

/// The text of an `agent_message_chunk` frame's `session-update` payload, or an
/// empty string. Read off the raw wire value so a chunk is identifiable by its
/// CONTENT on the wire — which is what lets the census say "the CHILD's answer
/// text was logged", not merely "some chunk was".
fn chunk_text(v: &Value) -> String {
    v.get("payload")
        .and_then(|p| p.get("update"))
        .and_then(|u| u.get("content"))
        .and_then(|c| c.get("text"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// A one-line census of what the instrument actually saw — the "did it see both
/// kinds?" evidence, printed on EVERY run so a zero-of-either run is visibly
/// vacuous rather than silently green.
fn census(log: &InboundLog) -> String {
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    // The per-kind split by SESSION, so a chunk that belongs to the PARENT is not
    // silently counted as if it were the child's. Frames with no `sessionId`
    // (`hello` / `ready`) land under `pre-session`.
    let mut by_session: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for l in &log.lines {
        let key = if l.sub.is_empty() {
            l.kind.clone()
        } else {
            format!("{}:{}", l.kind, l.sub)
        };
        *kinds.entry(key.clone()).or_default() += 1;
        let session = l
            .session
            .clone()
            .unwrap_or_else(|| "pre-session".to_string());
        *by_session
            .entry(session)
            .or_default()
            .entry(key)
            .or_default() += 1;
    }
    let chunk_count = log.lines.iter().filter(|l| l.is_answer_chunk()).count();
    let settle_count = log.lines.iter().filter(|l| l.is_settle()).count();
    // HOW MUCH the ordering assertion actually compared, printed on EVERY run and
    // not only inside a failure. `comparisons = 0` is a vacuous run wearing green
    // clothing; the two `unordered` counts say whether it went quiet because every
    // line lost its `frameSeq` or because no settle follows any chunk.
    let scan = scan_causal_ordering(log);
    // The ordered pairs themselves — `frameSeq` + log position + session for
    // every chunk and every settle. This is the evidence that the instrument saw
    // the CHILD's pair and not the parent's, and it is what makes a failure
    // readable without a re-run.
    let detail = |pick: fn(&Logged) -> bool| -> String {
        log.lines
            .iter()
            .filter(|l| pick(l))
            .map(|l| {
                format!(
                    "frameSeq={} @{} session={} text={:?}",
                    l.seq.map_or_else(|| "-".to_string(), |s| s.to_string()),
                    l.position,
                    l.session.clone().unwrap_or_else(|| "pre-session".into()),
                    l.text
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "inbound census: {parsed} parsed `← ` line(s); skipped {skipped} unparseable \
         ({truncated} cut mid-JSON at MAX_LINE_BYTES=2048); answer chunks \
         (sink-frame/agent_message_chunk) = {chunks}; settles (event/agent_settled) = \
         {settles}; ordered pairs COMPARED = {cmp} (unordered: {unordered_chunks} chunk(s), \
         {unordered_settles} settle(s) with no `frameSeq`); kinds = {kinds:?}; by session = \
         {by_session:?}; chunks [{chunks_list}]; settles [{settles_list}]",
        parsed = log.lines.len(),
        skipped = log.skipped,
        truncated = log.truncated,
        chunks = chunk_count,
        settles = settle_count,
        cmp = scan.comparisons,
        unordered_chunks = scan.unordered_chunks,
        unordered_settles = scan.unordered_settles,
        chunks_list = detail(Logged::is_answer_chunk),
        settles_list = detail(Logged::is_settle),
    )
}

/// The result of [`scan_causal_ordering`]: the violations it found PLUS the three
/// counts that decide whether the scan SPEAKED AT ALL.
///
/// A zero here is not a clean run, it is a SILENT one, and every count exists to
/// make that visible. `assert_causal_ordering` turns each zero into a named
/// vacuity failure, and [`census`] prints all three on every run.
struct OrderScan {
    /// Ordered pairs whose `frameSeq` comparison actually ran — the headline
    /// count. ZERO means the assertion compared nothing and is therefore vacuous,
    /// no matter how many chunks and settles were present.
    comparisons: usize,
    /// Answer-chunk lines carrying no `frameSeq`, so the scan `continue`d past
    /// them without counting a comparison. A chunk with no cursor cannot be
    /// ordered — it is not evidence — but a NON-ZERO count means the run's
    /// evidence base is thinner than its chunk count claims.
    unordered_chunks: usize,
    /// Settles sitting after at least one chunk that carry no `frameSeq`, so the
    /// scan `continue`d past them too. Same reading as [`Self::unordered_chunks`].
    unordered_settles: usize,
    violations: Vec<String>,
}

/// Scan the log for the causal-ordering invariant and REPORT WHAT IT COULD
/// ORDER.
///
/// Separated from [`assert_causal_ordering`] so the census can print the counts
/// on a GREEN run too, not only inside a failure message — a vacuity guard that
/// only ever speaks on failure leaves a passing run looking identical to a
/// run that compared nothing.
///
/// The predicate's comparison logic is unchanged: for every answer chunk, every
/// settle LATER IN THE LOG whose `frameSeq` is comparable must not be numbered
/// BELOW the chunk's.
fn scan_causal_ordering(log: &InboundLog) -> OrderScan {
    let chunks: Vec<&Logged> = log.lines.iter().filter(|l| l.is_answer_chunk()).collect();
    let settles: Vec<&Logged> = log.lines.iter().filter(|l| l.is_settle()).collect();
    let mut violations: Vec<String> = Vec::new();
    let mut comparisons = 0usize;
    let mut unordered_chunks = 0usize;
    let mut unordered_settles = 0usize;
    for chunk in &chunks {
        let Some(cseq) = chunk.seq else {
            // A chunk with no cursor cannot be ordered — it is not evidence —
            // but it IS counted, so a run that ordered nothing says why.
            unordered_chunks += 1;
            continue;
        };
        for settle in settles.iter().filter(|s| s.position > chunk.position) {
            let Some(sseq) = settle.seq else {
                unordered_settles += 1;
                continue;
            };
            comparisons += 1;
            if sseq < cseq {
                violations.push(format!(
                    "answer chunk frameSeq={cseq} at log position {} ({}) was logged BEFORE \
                     agent_settled frameSeq={sseq} at log position {} ({}), so the settle was \
                     NUMBERED AFTER the chunk but WRITTEN BEFORE it — the child's two stdout \
                     writers reordered (candidate B)",
                    chunk.position, chunk.raw, settle.position, settle.raw
                ));
            }
        }
    }
    OrderScan {
        comparisons,
        unordered_chunks,
        unordered_settles,
        violations,
    }
}

/// A readable one-line description of a routed frame, for a failure message that
/// must not send the next reader back to square one.
fn describe_event(e: &WorkerInboundEvent) -> String {
    match e {
        WorkerInboundEvent::Ready { version } => format!("ready({version})"),
        WorkerInboundEvent::Event(ev) => format!("event({})", ev.kind()),
        WorkerInboundEvent::Store(f) => match f {
            fulcrum_lib::agent::worker::protocol::StoreFrame::Insert { seq, role, .. } => {
                format!("store-insert(seq={seq}, role={role})")
            }
            other => format!("store({other:?})"),
        },
        WorkerInboundEvent::PermissionRequest { id, .. } => format!("permission-request({id})"),
        WorkerInboundEvent::InteractiveRequest { id, .. } => format!("interactive-request({id})"),
        WorkerInboundEvent::SubagentDispatch(w) => {
            format!("subagent-dispatch(agent={})", w.agent_name)
        }
        WorkerInboundEvent::SubagentCancel { id } => format!("subagent-cancel({id})"),
        WorkerInboundEvent::SinkFrame { event, payload } => format!(
            "sink-frame({event}, {})",
            payload
                .get("update")
                .and_then(|u| u.get("sessionUpdate"))
                .and_then(Value::as_str)
                .unwrap_or("?")
        ),
        WorkerInboundEvent::FetchRenderRequest { id, .. } => format!("fetch-render-request({id})"),
        WorkerInboundEvent::WorkerError { code, message } => {
            format!("worker-error({code}: {message})")
        }
        WorkerInboundEvent::HostToolCall { tool, .. } => format!("host-tool-call({tool})"),
        WorkerInboundEvent::Exited(code) => format!("exited({code:?})"),
    }
}

/// The causally-preceding frame the assertion orders. `agent_settled` ENDS a turn,
/// so every answer chunk a worker streamed for that turn was produced BEFORE the
/// settle was emitted — in causality, if not always in write order.
fn is_causally_preceding(e: &WorkerInboundEvent) -> bool {
    matches!(
        e,
        WorkerInboundEvent::SinkFrame { event, payload }
            if event == "session-update"
                && payload.get("update").and_then(|u| u.get("sessionUpdate"))
                    .and_then(Value::as_str)
                    == Some("agent_message_chunk")
    )
}

/// The causal-ordering invariant, over the PARENT's inbound log.
///
/// For every `sink-frame`/`agent_message_chunk` line: if an `event`/`agent_settled`
/// line appears LATER IN THE LOG, that settle's `frameSeq` must be GREATER than
/// the chunk's. A violation means the settle was numbered after the chunk but
/// written before it — candidate (B), named by frame number on the wire.
///
/// ⚠ FOUR guards, not one, and three of them are about VACUITY rather than about
/// the wire. The invariant above can be satisfied by comparing NOTHING: zero
/// chunks, zero settles, and — the one that needs its own guard — zero COMPARISONS
/// (every settle preceding every chunk, or every line carrying no `frameSeq`). The
/// scan counts what it compared ([`scan_causal_ordering`]) and this function turns
/// each zero into a failure that says "report this as vacuous, NOT green". Without
/// the third guard a future engine change moving `frameSeq` off the chunk frame
/// would leave this assertion permanently green while asserting nothing.
fn assert_causal_ordering(log: &InboundLog) {
    let chunks: Vec<&Logged> = log.lines.iter().filter(|l| l.is_answer_chunk()).collect();
    let settles: Vec<&Logged> = log.lines.iter().filter(|l| l.is_settle()).collect();
    assert!(
        !chunks.is_empty(),
        "VACUOUS RUN — the instrument saw ZERO `sink-frame`/`agent_message_chunk` lines, so the \
         ordering assertion had nothing to order. Most likely causes: `subagentEnabled` was not \
         true, no `prompt` frame was sent (without one no turn runs and no frames stream), or a \
         camelCase `model` block failed to decode (the `Model` fields are snake_case — see \
         `wire_model`). Report this as vacuous, NOT green.\n{}",
        census(log)
    );
    assert!(
        !settles.is_empty(),
        "VACUOUS RUN — the instrument saw ZERO `event`/`agent_settled` lines, so there is no \
         settle to order the chunks against. Report this as vacuous, NOT green.\n{}",
        census(log)
    );
    let scan = scan_causal_ordering(log);
    // The THIRD vacuity guard, and the one that survives the other two: the
    // invariant held because nothing was compared. `unordered_chunks` /
    // `unordered_settles` are named because the overwhelmingly likely cause is a
    // `frameSeq` that no longer rides the frames this predicate reads — the file's
    // own named trap — not a wire that happens to be well ordered.
    assert!(
        scan.comparisons > 0,
        "VACUOUS RUN — ZERO ordered pairs were compared ({} chunk(s) and \
         {} settle(s) carried no `frameSeq`, or no settle follows any chunk), so the ordering \
         assertion compared nothing and proves nothing. Report this as vacuous, NOT green.\n{}",
        scan.unordered_chunks,
        scan.unordered_settles,
        census(log)
    );
    assert!(
        scan.violations.is_empty(),
        "the causal-ordering invariant is violated: {} occurrence(s)\n{}\ncensus: {}",
        scan.violations.len(),
        scan.violations.join("\n"),
        census(log)
    );
}

/// The one observation this file makes, end to end: mount two providers, spawn
/// the REAL child with subagents enabled, arm `debuglog` at a scratch dir, run one
/// dispatch to completion, then read the PARENT's inbound log and assert the
/// causal-ordering invariant over it.
///
/// Every await is `tokio::time::timeout`-bounded; a missing frame is a test
/// failure with a named frame, never a hang (CI has no `timeout-minutes` on any
/// job, so a hang burns the 6 h default instead of reddening). No sleep, no
/// barrier, no re-ordering on any production path: this test OBSERVES.
// The `ENV_LOCK` (`std::sync::Mutex`) is held across the test's `await` points
// INTENTIONALLY: `debuglog::init` writes two PROCESS-GLOBAL statics and this test
// also mutates `HOME`, so an unlocked sibling's `init(false, None)` or `HOME` write
// would break this reader. Same shape as `worker_e2e.rs`.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn an_answer_chunk_is_never_logged_after_the_settle_that_follows_it_in_causality() {
    let _lock = fulcrum_lib::test_support::ENV_LOCK
        .lock()
        .unwrap_or_else(|p| p.into_inner());

    // ── Arm `debuglog` — this IS the instrument ──────────────────────────────
    // FIRST, before any await: `debuglog::init` writes two PROCESS-GLOBAL statics
    // and the read task that logs the inbound lines reads them on every line, so
    // an armed-then-disarmed window would drop lines mid-run. The arming and the
    // disable-on-exit therefore both sit inside the `ENV_LOCK` span taken above,
    // and the disable-on-exit guard is declared BEFORE the log dir's guard so it
    // drops AFTER it: a line written while the dir is being removed would be lost.
    struct DisableDebuglogOnExit;
    impl Drop for DisableDebuglogOnExit {
        fn drop(&mut self) {
            debuglog::init(false, None);
        }
    }
    let _disable = DisableDebuglogOnExit;
    // A scratch dir OUTSIDE any data dir: on CI's macOS leg `HOME` **is** the
    // redirect root, so an arming dir under it makes `check-test-data-dir.sh` fail
    // by construction. This dir is under `std::env::temp_dir()` and nothing is
    // armed inside the redirect root. (`supervisor.log` is the file
    // `check-test-data-dir.sh` deliberately does NOT match — it matches
    // `crash-*.log` and `diagnostics.log`, and this test arms `diagnostics.log` in
    // a scratch dir under `std::env::temp_dir()`, outside the redirect root (see
    // below).)
    let logs = temp_dir();
    debuglog::init(true, Some(logs.path().to_path_buf()));

    // ── ARM THE ALWAYS-ON DIAGNOSTICS CHANNEL — so candidate (A) is observable ──
    // `run_pump_loop`'s `RecvError::Lagged` arm calls
    // `diagnostics::record("worker pump lagged {n} frames for session {session_id}")`,
    // which is the ONLY line in the engine that names a dropped frame — and it
    // appends to `<dir>/diagnostics.log` ONLY when a host armed a directory. So
    // an unarmed run cannot witness a lag at all, and its silence would be
    // uninterpretable. Arming is what makes prediction-table rows 3 and 4
    // separable from row 5.
    //
    // ⚠ THE LOCK, and why the spelling below is the reachable one:
    // `fulcrum_lib::test_support::env_lock()` is **NOT** reachable from an
    // integration target at all — it is `#[cfg(test)] pub(crate)`, so it is not
    // even compiled into the rlib. The channel is process-global and
    // LAST-CALL-WINS, so an unlocked sibling's `init(None)` would break this
    // reader; the engine's own `diagnostics` module documents that as a flake
    // class, not a hypothetical. The lock therefore taken at the TOP of this test
    // is the public `fulcrum_lib::test_support::ENV_LOCK`, locked directly the
    // way `worker_e2e.rs` does — and `init` is called INSIDE that span.
    // (`src-tauri/tests/provider_headers.rs` and `provider_gcloud_adc.rs` each
    // define a local `fn env_lock()` for the same reason; the public static is
    // the simpler of the two available shapes.)
    //
    // ⚠ THE DIR, and why it is NOT under `HOME`: on CI's macOS leg `HOME` **is**
    // the redirect root (`ci.yml` sets `HOME: ${{ runner.temp }}/fulcrum-test-data`),
    // so an arming dir under it makes `check-test-data-dir.sh` fail by
    // construction — and that guard's own message names exactly this mistake.
    // `ScratchDir::in_env_temp` lands under `std::env::temp_dir()`, which on this
    // host is `/tmp`: outside `$FULCRUM_TEST_DATA_DIR` and outside `HOME` by
    // construction. And `HOME` is re-pointed at a fresh scratch dir further down
    // anyway, so neither value can be the arming root.
    //
    // ⚠ TEARDOWN ORDER is load-bearing and is the engine's own precedent
    // (`src/harness/loop/tests/settle_diagnostics.rs`: `arm_diagnostics` +
    // `ArmedDiagnostics`): `Drop::drop` clears the GLOBAL FIRST, and the owned
    // dir is removed only after the drop body returns. A tuple or two locals
    // would drop the dir before the global is cleared, and the next `record`
    // anywhere in the process would `create_dir_all` the deleted dir back into
    // existence. The diagnostics guard is declared **AFTER** `_disable` and its
    // `ScratchDir` field **BEFORE** the log dir's, giving drop order:
    // diagnostics-cleared → debuglog-cleared → dirs removed.
    struct ClearDiagnosticsOnExit(
        /// Held ONLY so the dir outlives the global being cleared; the field is
        /// never read — `Drop::drop` clears the global and the field's own drop
        /// removes the dir afterwards.
        #[allow(dead_code)]
        fulcrum_lib::test_support::ScratchDir,
    );
    impl Drop for ClearDiagnosticsOnExit {
        fn drop(&mut self) {
            // Clear the global FIRST; `self.0` removes the dir after this returns.
            archimedes_codes_harness_core::diagnostics::init(None);
        }
    }
    let diag_dir = temp_dir();
    // A CLONE for the `StartEnv` (the guard keeps the original so the dir
    // outlives the child, and `ScratchDir` is not `Clone`, so the path is).
    let diag_arming_dir = diag_dir.path().to_path_buf();
    archimedes_codes_harness_core::diagnostics::init(Some(diag_dir.path().to_path_buf()));
    let _clear_diag = ClearDiagnosticsOnExit(diag_dir);

    // ── The `HOME` isolation (the `test_support` `ENV_LOCK` pattern) ─────────
    // The canned agent definition lives in the fixture root's `~/.pi/agent/agents`
    // (`resolve_launch` reads discovered agent definitions from the `~/.pi/agent` /
    // `~/.agents` roots, and the Worker process inherits the env).
    struct RestoreHome(Option<std::ffi::OsString>);
    impl Drop for RestoreHome {
        fn drop(&mut self) {
            match self.0.take() {
                Some(v) => unsafe { std::env::set_var("HOME", v) },
                None => unsafe { std::env::remove_var("HOME") },
            }
        }
    }
    let _restore = RestoreHome(std::env::var_os("HOME"));
    let home = temp_dir();
    std::fs::create_dir_all(home.join(".pi/agent/agents")).unwrap();
    std::fs::write(
        home.join(".pi/agent/agents/scout.md"),
        "---\nname: scout\nmodel: fake/sub-model\ntools: [bash]\n---\nYou are a scout. Answer concisely.\n",
    )
    .unwrap();
    // SAFETY: the `ENV_LOCK` is held for the whole set→assert→restore span (the
    // `_lock` guard); no other thread mutates HOME concurrently.
    unsafe {
        std::env::set_var("HOME", home.path());
    }

    // ── The run ──────────────────────────────────────────────────────────────
    let mut h = Harness::new().await;
    // The main session's wiremock (request 1: a `subagent` tool call; request 2:
    // the final `stop`).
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
    // The subagent's wiremock — the DISTINCTIVE answer string. It is distinctive
    // so a chunk carrying it can be recognised on the wire by its text alone.
    let sub_server = MockServer::start().await;
    mount_sse(
        &sub_server,
        "data: {\"choices\":[{\"delta\":{\"content\":\"CAPTURE-ORDERING-PROBE-42\"}}]}\n\n\
         data: {\"choices\":[{\"delta\":{\"content\":\" tail\"}}]}\n\n\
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
    // `subagentEnabled: true` + an `enabledTools` list containing `"subagent"` —
    // BOTH required, and both absent from `worker_smoke.rs`'s `start_line()`
    // (which sends `"subagentEnabled": false` and `["bash"]` and no `prompt` at
    // all, so a worker started that way CANNOT dispatch a subagent).
    let (env, _config_dir) = start_env(
        "ordering-parent",
        &cwd,
        main_model.clone(),
        catalog,
        true,
        Some(vec!["bash".to_string(), "subagent".to_string()]),
        true,
    );
    // The CHILD inherits the parent's diagnostics dir, so ONE arming call arms
    // both sides and the `worker pump lagged` line — which the PARENT's pump
    // writes — lands in the same file this test reads. (Engine:
    // `worker/manager/subagent_flow.rs`,
    // `let env = env.with_diagnostics_dir(parent_env.diagnostics_dir.clone());`.)
    let env = env.with_diagnostics_dir(Some(diag_arming_dir.clone()));
    h.attach(env).await;
    // The `ready` handshake is completed by `attach` itself; the prompt frame is
    // what makes a turn run at all.
    h.manager
        .handle_for("ordering-parent")
        .expect("the session is attached")
        .send_prompt("go", &[])
        .expect("the prompt is sent");

    // The dispatch frame (bounded, and NAMED on a stall).
    h.wait(Duration::from_secs(30), "the SubagentDispatch", |evs| {
        evs.iter()
            .any(|(_, _, e)| matches!(e, WorkerInboundEvent::SubagentDispatch(..)))
    })
    .await;
    // The child session id, from the parent-scope lifecycle event.
    let sink_events = h
        .wait_sink(Duration::from_secs(30), "subagent-session-started", |evs| {
            evs.iter().any(|(e, _)| e == "subagent-session-started")
        })
        .await;
    let started = sink_events
        .iter()
        .find_map(|(e, p)| (e == "subagent-session-started").then_some(p.clone()))
        .expect("the subagent-session-started payload");
    let child_id = started["sessionId"]
        .as_str()
        .expect("the child session id")
        .to_string();
    assert_ne!(
        child_id, "ordering-parent",
        "the child has its own session id, so its frames are separable on the wire"
    );

    // The parent's turn settles — the bound after which the run is complete and
    // the log holds every frame the child managed to write. The predicate matches
    // the MAIN's `agent_settled` (`is_subagent: false`): the child's is delivered
    // under the parent's id with `is_subagent: true` and would match a naive
    // predicate early.
    h.wait(
        Duration::from_secs(60),
        "the main turn's agent_settled",
        |evs| {
            evs.iter().any(|(_, is_sub, e)| {
                !is_sub
                    && matches!(e, WorkerInboundEvent::Event(ev) if ev.kind() == "agent_settled")
            })
        },
    )
    .await;

    // ── The instrument's reading ─────────────────────────────────────────────
    let log = read_inbound_log(logs.path());
    let report = census(&log);
    // The evidence on stdout on EVERY run: the acceptance criterion "the run
    // recorded that it saw at least one of each kind, plus the skip count" has to
    // be readable from the run, not reconstructed afterwards.
    println!("{report}");

    // What the child actually delivered — the sanity that the dispatch really
    // ran, and the per-run observation the plan's prediction table reads beside
    // the log. `is_subagent: true` is the delivery tag, NOT the origin.
    let child_chunks: Vec<String> = h
        .collected_events
        .iter()
        .filter(|(_, is_sub, e)| *is_sub && is_causally_preceding(e))
        .filter_map(|(_, _, e)| match e {
            WorkerInboundEvent::SinkFrame { payload, .. } => Some(
                payload
                    .get("update")
                    .and_then(|u| u.get("content"))
                    .and_then(|c| c.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            ),
            _ => None,
        })
        .collect();
    println!("child answer chunks delivered to the parent: {child_chunks:?}");
    assert!(
        child_chunks
            .iter()
            .any(|t| t.contains("CAPTURE-ORDERING-PROBE-42")),
        "the child's DISTINCTIVE answer text reached the parent's feed, got {child_chunks:?} — \
         without it the subagent never answered and the ordering pair was never produced"
    );

    // ── THE PARENT'S OUTCOME, observed on EVERY run ──────────────────────────
    // Rows 1a/1b and rows 3/4 of the prediction table ALL turn on this, and
    // without it the three-way reading collapses into a two-way one and a
    // consequence-free reordering gets misread as "case closed". The cheapest
    // honest form is the dispatch's own `subagent-closed` payload — its `status`
    // and `metrics["output"]` — for the SAME run in which the inbound log was
    // read.
    //
    // ⚠ `metrics["output"]` is the child's CAPTURED text and is the field the
    // empty-capture flake actually empties, so it is read verbatim rather than
    // merely checked for presence. A `Failed` close carries `reason`/`error` and
    // deliberately NO `output` (the engine keeps a 29-minute blob out of a
    // lifecycle event), so both shapes are rendered.
    let closed_events = h
        .wait_sink(Duration::from_secs(30), "subagent-closed", |evs| {
            evs.iter().any(|(e, _)| e == "subagent-closed")
        })
        .await;
    let closed = closed_events
        .iter()
        .find(|(e, _)| e == "subagent-closed")
        .map(|(_, p)| p.clone())
        .expect("the `subagent-closed` fired on the parent's sink");
    let closed_status = closed["status"].as_str().unwrap_or("?").to_string();
    let closed_output = closed["metrics"]["output"]
        .as_str()
        .unwrap_or("<absent>")
        .to_string();
    let closed_reason = closed["reason"].as_str().unwrap_or("<none>").to_string();
    let closed_error = closed["error"].as_str().unwrap_or("<none>").to_string();
    let outcome_empty = closed_output.is_empty() || closed_output == "<absent>";
    println!(
        "PARENT OUTCOME: status={closed_status} metrics[\"output\"]={closed_output:?} \
         (effectively-empty={outcome_empty}) reason={closed_reason} error={closed_error}"
    );

    // ── The armed diagnostics file — read for the lag line ───────────────────
    // `record` creates the file on its first write, so its ABSENCE means nothing
    // was recorded at all; that is a distinct answer from "the file exists and
    // holds no lag line", and the two are reported separately so an unarmed run
    // can never be mistaken for a run that witnessed no lag.
    let diag_path = diag_arming_dir.join(archimedes_codes_harness_core::diagnostics::FILE_NAME);
    let diag_text = std::fs::read_to_string(&diag_path).ok();
    let lag_lines: Vec<String> = match &diag_text {
        Some(t) => t
            .lines()
            .filter(|l| l.contains("worker pump lagged"))
            .map(str::to_string)
            .collect(),
        None => Vec::new(),
    };
    println!(
        "DIAGNOSTICS: file={} written={} total_lines={} `worker pump lagged` lines={}{}",
        diag_path.display(),
        diag_text.is_some(),
        diag_text.as_ref().map_or(0, |t| t.lines().count()),
        lag_lines.len(),
        if lag_lines.is_empty() {
            String::new()
        } else {
            format!(": {}", lag_lines.join(" | "))
        }
    );

    // The instrument's own assertion.
    assert_causal_ordering(&log);

    // THE PARENT'S OUTCOME IS ASSERTED, not merely printed. The instrument's
    // stated value is a CONJUNCTION — a clean inbound log paired with an EMPTY
    // parent outcome localises the loss inside the parent, past the log point
    // (see the file header's "honest blind spot") — and a conjunction living in
    // two `println!`s is enforced by nothing. So the half this file can
    // discriminate is asserted here, against the same run's log reading above.
    //
    // ⚠ Only the CONJUNCTION is the signal: a NON-clean log with an empty outcome
    // is a different answer (an ordering violation reddens `assert_causal_ordering`
    // — which runs earlier in this function, above the outcome reads, so a run that
    // has both faults reports the ordering one), so an empty outcome beside a clean
    // log is what pins the loss downstream of the log. Measured
    // `effectively-empty=false` on all ten recorded runs, so this passes on a correct
    // run — if it reddens, that is a real signal about the fixture (the child captured
    // nothing on this run) and must be reported, not weakened.
    assert!(
        !outcome_empty,
        "the parent's outcome is effectively-empty while the inbound log is clean — this \
         localises the loss inside the parent, past the log point. status={closed_status} \
         reason={closed_reason} error={closed_error}\ncensus: {}",
        census(&log)
    );

    // The SECOND lens, printed on every run: the same causal predicate over the
    // frames sorted by their stamped `frameSeq` instead of by delivery position.
    // Its inversions are the measurement that makes a negative line-order result
    // interpretable (see `WireOrderFinding`) — so it is reported whether or not
    // the assertion above passed, and a NON-EMPTY list is itself a finding.
    let wire = wire_order_findings(&log);
    println!("{}", wire.render());
    // ⚠ The lens is load-bearing for reading a NEGATIVE result above (the card's
    // new-candidate finding came entirely from it), so it must never go silently
    // vacuous — and `collisions` is deliberately NOT asserted: a collision is
    // reported on every run today, which is a routed follow-up on the card, not a
    // defect this instrument exists to fix. Only the STRUCTURAL invariant is
    // asserted: two Worker segments means BOTH workers emitted frames, so the
    // lens compared two real frame streams rather than one, or none.
    assert!(
        wire.segments.len() >= 2,
        "the wire-order lens found {} worker segment(s), so it compared {} stream(s) and cannot \
         be read as evidence about either worker's frame numbering — a segment is cut on each \
         Worker `hello`, so two means both the parent and the child spoke. {}",
        wire.segments.len(),
        wire.segments.len(),
        wire.render()
    );
    // ⚠ A segment count is NOT a frame count, and the guard above cannot see the
    // difference: `wire_order_findings` pushes a segment on EVERY `kind == "hello"`
    // line, so `len() >= 2` is satisfied by a log holding two `hello` lines and no
    // worker frame at all — while the guard's own message would then claim it
    // "compared 2 stream(s)", which it did not. That is the exact failure mode the
    // previous review round's F7 was raised to close: a guard reporting success for
    // a run that produced no evidence. `numbered` is the per-segment frame count the
    // lens already computes, so the second half of the invariant is one line.
    //
    // THE FLOOR IS A CONSERVATIVE 10 AND NOT THE MEASURED COUNTS, on purpose. Measured
    // on the live run: parent 18, child 34 (child `collisions=[(21, 2)]`). An exact
    // census ratchet against `[18, 34]` is REJECTED rather than merely untried: the
    // gaps this lens prints are NOISY run to run on an otherwise identical tree —
    // the child's `gaps` read `[10, 14, 23, 28]`, `[9, 13, 23, 28]` and `[10, 14,
    // 23, 29]` on three consecutive runs — so a ledger of recorded figures would
    // redden on the wire moving, not on the lens going vacuous, which makes it a flake
    // generator. 10 sits 1.8× below the smaller segment's 18, so ordinary drift does
    // not trip it, and it still catches a wire that genuinely thinned out.
    assert!(
        wire.segments.iter().all(|s| s.numbered >= 10),
        "the wire-order lens saw {} worker segment(s) but their numbered-frame counts are {:?} \
         and the floor this guard enforces is 10 numbered frames per segment — CONSERVATIVE, and \
         deliberately NOT a census of the recorded counts (see the comment above): a wire that \
         lost most of a worker's frames must not stay green while every figure the docs record \
         becomes false. Why 2 was too weak is uneven per finding: fewer than 2 numbered frames \
         cannot evidence an inversion or a gap, each of which is a relation between numbers, and a \
         collision needs the same number twice inside the one segment this lens computes \
         collisions over. {}",
        wire.segments.len(),
        wire.segments.iter().map(|s| s.numbered).collect::<Vec<_>>(),
        wire.render()
    );
    // `debuglog` is disabled by `DisableDebuglogOnExit` on scope exit, under the
    // `ENV_LOCK` still held by `_lock`.
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a one-line log entry. `kind` / `sub` are the two discriminators the
    /// predicates read, so the fixture exercises the real classification and not
    /// a stand-in.
    fn line(seq: u64, kind: &str, sub: &str, position: usize) -> Logged {
        Logged {
            seq: Some(seq),
            kind: kind.to_string(),
            session: None,
            sub: sub.to_string(),
            text: String::new(),
            position,
            raw: String::new(),
        }
    }

    /// A genuine candidate-(B) reordering: the chunk and the settle the
    /// assertion orders, with the settle numbered BELOW the chunk.
    #[test]
    fn a_chunk_and_its_settle_numbered_out_of_order_is_a_pair_inversion() {
        let chunk = line(12, "sink-frame", "agent_message_chunk", 34);
        let settle = line(11, "event", "agent_settled", 35);
        assert!(is_invariant_pair_inversion(&chunk, &settle));
        // The ordering is irrelevant: either side may carry the smaller number.
        assert!(is_invariant_pair_inversion(&settle, &chunk));
    }

    /// THE regression this predicate exists for. The earlier OR-over-both-sides
    /// shape tagged this, because the chunk alone satisfies one disjunct — and it
    /// is a counter artefact, not a reordering of the capture feed.
    #[test]
    fn a_chunk_inverted_against_an_unrelated_frame_is_not_a_pair_inversion() {
        let chunk = line(12, "sink-frame", "agent_message_chunk", 34);
        let unrelated = line(11, "event", "message_update", 35);
        assert!(
            !is_invariant_pair_inversion(&chunk, &unrelated),
            "a chunk-versus-message_update inversion is a counter artefact; tagging it \
             [INVARIANT PAIR] is the misreading this predicate forbids"
        );
    }

    /// Neither ordered pair: the pair is always ONE sink-frame and ONE event line,
    /// so a settle-versus-other-event inversion cannot be a reordering of it.
    #[test]
    fn two_settles_numbered_out_of_order_is_not_a_pair_inversion() {
        let a = line(30, "event", "agent_settled", 1);
        let b = line(29, "event", "agent_settled", 2);
        assert!(!is_invariant_pair_inversion(&a, &b));
    }

    /// Same for two chunks — and this is the shape the measured run produced.
    #[test]
    fn two_chunks_numbered_out_of_order_is_not_a_pair_inversion() {
        let a = line(27, "sink-frame", "agent_message_chunk", 1);
        let b = line(26, "sink-frame", "agent_message_chunk", 2);
        assert!(!is_invariant_pair_inversion(&a, &b));
    }

    /// A non-member frame against a member: no side may be the wrong kind.
    #[test]
    fn a_non_member_frame_against_a_settle_is_not_a_pair_inversion() {
        let hello = line(5, "hello", "", 1);
        let settle = line(4, "event", "agent_settled", 2);
        assert!(!is_invariant_pair_inversion(&hello, &settle));
    }

    /// A look-alike `sub` is not a member: the discriminators are exact strings.
    #[test]
    fn a_lookalike_sub_is_not_a_member_of_the_ordered_pair() {
        let chunk = line(12, "sink-frame", "agent_message_chunks", 34);
        let settle = line(11, "event", "agent_settled", 35);
        assert!(!is_invariant_pair_inversion(&chunk, &settle));
    }
}
