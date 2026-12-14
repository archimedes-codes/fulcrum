//! The `fake_worker` test fixture (ADR 0025 Task 3 — the
//! `fake_mcp_stdio` pattern): a tiny binary that speaks the Worker
//! protocol via the shared `protocol` types — `ready` on start, a
//! canned event + store-frame + `SinkFrame` stream on `start` +
//! `prompt`, a permission round-trip, `close` → exit 0, and a
//! `__crash__` prompt → exit 137.
//!
//! Wire behavior (one JSONL line per frame — the `protocol` types):
//! - startup: a `ready` line (the fixture version — BEFORE `start`).
//! - `start`: stores the `session_id` + `enabled_tools` (the advertised
//!   tool set rides a `session-update` `SinkFrame` — the
//!   `SubagentCapture` / wire-convention test input).
//! - `prompt`: a canned `RpcEvent` stream (`turn_start` →
//!   `message_start` / `message_end` with a canned assistant `Value` →
//!   `turn_end` → `agent_settled`) PLUS canned store frames
//!   (`TranscriptInsert` for a canned user + assistant `ChatMessage`,
//!   `DisplayUpsert` for a canned `agent-text` row) PLUS a canned
//!   `SinkFrame` `session-update` with an `agent_message_chunk` (the
//!   `SubagentCapture` test input — the enveloped shape).
//! - a `prompt` whose text is `"__crash__"`: exits 137 immediately
//!   (NO `agent_settled` — the crash-detection test).
//! - a `prompt` whose text is `"__permission__"`: a
//!   `PermissionRequest` (id `"p1"`, the FULL canned gate payload —
//!   `requestId` + `request: { toolCall: { title }, options }` —
//!   mirroring `permission.rs:135-158`); on a `PermissionResponse`
//!   (ANY `outcome`) → the tool-execution events + `agent_settled`
//!   (the round-trip test).
//! - a `prompt` whose text is `"__sudo__"`: the TWO sudo sub-prompt
//!   `InteractiveRequest` frames with the DERIVED ids (`t2:confirm` /
//!   `t2:password` — the exact `requestId`s `sudo_run_flow` emits), then parks
//!   forever with NO settle and NO answer (the ADR 0055 review's RAW-id input:
//!   a torn-down child must close BOTH cards by those raw ids).
//! - a `prompt` whose text is `"__slow__"`: sleeps 10 s before
//!   settling (the **Dead bound** tests).
//! - a `prompt` whose text is `"__subagent__"` /
//!   `"__slow_subagent__"` / `"__subagent_tools__"`: a canned
//!   `SubagentDispatch` frame (the Supervisor-side dispatch-flow test
//!   input — the `model_key` — `fake/m1` — resolves against the
//!   parent's `StartEnv` catalog; `__slow_subagent__` is the same
//!   frame with the SLOW child task; `__subagent_tools__` is the
//!   frame with `launch.tools: Some(["subagent"])` — the
//!   empties-out-after-the-guard-minus case).
//! - a `prompt` whose text is `"__subagent_cost_0__"`: the CHILD-side
//!   real-zero money turn (issue #107) — ONE `interactive-event`
//!   `cost_update` `SinkFrame` carrying `costUsd: 0.0` (the shape
//!   `emit_cost_update` writes, keyed to the CHILD's own session id),
//!   then `agent_settled`. The e2e reads it as a child's task: the
//!   Supervisor's `SubagentCapture` sums the frame to `Some(0.0)` — a
//!   REAL zero, the other spelling of the `Option` hand-off — and the
//!   test observes both the `subagent-closed` figure and the parent-keyed
//!   roll-up frame.
//! - a `prompt` whose text is `"__long_stream__"`: a LONG `SinkFrame`
//!   `session-update` `agent_message_chunk` stream (the chunks land ~100 ms
//!   apart for ~3.0 s of CONTINUOUS production) and ONLY then the canned
//!   turn + `agent_settled` (the ADR 0055 regression input — a child that
//!   keeps PRODUCING far past a SHORT injected bound must COMPLETE, not be
//!   reaped mid-answer).
//! - a `prompt` whose text is `"__in_tool__"`: a `tool_execution_start`
//!   held OPEN for ~3.0 s before its `tool_execution_end` +
//!   `agent_settled` (the "child inside a tool call, producing NOTHING"
//!   state — legitimately silent, so a duration bound must never cut it).
//! - a `prompt` whose text is `"__tool_then_silence__"`: a CLOSED tool call
//!   (`tool_execution_start` + its `tool_execution_end`, back-to-back — no hold)
//!   and then `agent_settled`, with NO `agent_message_chunk` at all (issues
//!   #122 / #148: the tool boundary sets `SubagentCapture::saw_tool_activity`
//!   while `captured_text()` stays `""`, the shape the empty-output guard
//!   EXEMPTS — so the child's parent gets `Completed { output: "" }`).
//! - a `prompt` whose text is `"__truncated__"` / `"__truncated_partial__"`:
//!   the real `Length` route (issue #190) as a CHILD's turn — the announce,
//!   the child's real usage + cost, `turn_truncated`, the abandoned close,
//!   `turn_end`, `agent_settled` — with NO streamed text (`__truncated__`, the
//!   exact bug route: an empty capture whose announce exempts it from the #122
//!   reclassification) or WITH a half-sentence (`__truncated_partial__`, the
//!   salvage the parent must still receive).
//! - a `prompt` whose text is `"__stream_then_silence__"`: a SHORT
//!   `agent_message_chunk` stream + a `message_update` `usage` frame (real
//!   capture text AND real tokens), then ~10 s of SILENCE and NO
//!   `agent_settled` — a **Dead Subagent** (the **Dead bound** reaps it, and
//!   a cancel reaches it mid-silence). The salvage input: the drive must
//!   carry the partial text + the real usage instead of discarding them.
//! - a `prompt` whose text is `"__stream_then_crash__"`: the same partial
//!   production, then exit 137 (a **Dead Subagent** by process death — the
//!   crash path's salvage input).
//! - a `prompt` whose text is `"__crash_burst__"`: a BURST of `agent_message_chunk`
//!   `SinkFrame`s + a `message_update` `usage` frame flushed back-to-back, then
//!   exit 137 with NO pause and NO `agent_settled` — the child dies while its
//!   LAST frames are still queued in the pump. The salvage-ordering input (ADR
//!   0055 review, thread 3): the drive must read the `SubagentCapture` only
//!   AFTER the pump consumed every frame the child managed to write.
//! - a `prompt` whose text is `"__cancel__"`: a `SubagentCancel` frame
//!   (the `SubagentCancel` routing test).
//! - a `prompt` whose text is `"__stderr__"`: a line on STDERR and NO
//!   stdout frame (the stderr-drain test — the Supervisor must forward it
//!   to the debug log, then the turn settles).
//! - a `prompt` whose text is `"__stderr_badbytes__"`: RAW BYTES on STDERR —
//!   a good line, a line holding `\xff\xfe` (not valid UTF-8), and a second
//!   good line — and NO stdout frame (the non-UTF-8 stderr-drain test: the
//!   Supervisor's drain must drop the undecodable line and STILL forward the
//!   one after it, then the turn settles). `eprintln!` cannot express an
//!   invalid byte, hence the raw `write_all`.
//! - a `subagent-result` line: a `subagent-result-ack` `SinkFrame`
//!   (the `SubagentResult` round-trip observation point — the
//!   `outcome` rides verbatim).
//! - `close`: exit 0 (the Worker self-exits — the Supervisor does NOT
//!   close the stdin pipe).
//!
//! Separately from the prompt scenarios, `FULCRUM_FIXTURE_READY_GATE` (an env var
//! naming a marker file) holds the `ready` frame between `hello` and `ready` for
//! as long as that file exists — the daemon test's lever for parking a `start`
//! inside `WorkerManager::attach`. See `hold_ready_until_released`.

use std::io::{BufRead, Write};

use crate::events::RpcEvent;
use crate::harness::store::DisplayRow;
use crate::harness::ModelKey;
use crate::subagent::{AgentNameResolution, LaunchConfig};
use crate::worker::protocol::{
    decode_inbound, encode_outbound, stamp_outbound, Inbound, Outbound, PROTOCOL_VERSION,
};

/// The fixture version (the `ready` frame's `version` field, and the
/// `hello` frame's `clientVersion` — the binary-version analogue).
const VERSION: &str = "fake-worker-0.0.0";

/// The per-session frame cursor (Fulcrum T1) — the fixture must speak the
/// IDENTICAL wire to the real Worker, so it stamps the same flat sibling
/// `frameSeq` the real writers stamp, from the same 1-based count, reset on
/// each `start`. A process `static` (not a local) because `emit` is a free
/// function threaded through a dozen `emit_*` helpers; the fixture is
/// single-threaded, so the counter has no competitor.
static FRAME_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The `__long_stream__` chunk count (ADR 0055) — `LONG_STREAM_CHUNKS` ×
/// `LONG_STREAM_GAP` = 3.0 s of CONTINUOUS production: TWICE the liveness tests'
/// injected 1500 ms bound, so a drive that bounds the delegation's DURATION
/// instead of its OBSERVED silence is still caught mid-stream (issue #34 widened
/// the bound 300 → 1500 ms to buy 15× margin against the cadence below, and the
/// stream had to grow with it or the regression would have stopped being RED).
/// Real sleeps, so this is a floor: `std::thread::sleep` never returns early.
const LONG_STREAM_CHUNKS: u32 = 30;

/// The gap between two `__long_stream__` chunks (~100 ms — a chunk arrives 15×
/// INSIDE the tests' 1500 ms bound, so a self-rearming silence clock cannot
/// expire while the child is talking unless the PARENT stopped observing for
/// longer than the bound (issue #34: that is exactly what a loaded macOS runner
/// does, and it is an observation-stall failure, not a cadence one).
const LONG_STREAM_GAP: std::time::Duration = std::time::Duration::from_millis(100);

/// How long the `__in_tool__` scenario holds its `tool_execution_start`
/// open (3.0 s — TWICE the liveness tests' injected 1500 ms bound, so the
/// pre-ADR 0055 drive this scenario is RED against — whose sleep arm ran even
/// with a `tool_call_id` outstanding — still expires inside the silent window.
/// The bound being LONGER than the old 300 ms is only about the COLD
/// START: once the announce is observed the bound is not armed at all, so the
/// hold itself needs no margin against runner load).
const IN_TOOL_HOLD: std::time::Duration = std::time::Duration::from_millis(3000);

/// How long the `__stream_then_silence__` scenario stays SILENT after its
/// partial production (~10 s — LONGER than any bound the tests inject, so
/// the **Dead bound** is the only thing that can end the dispatch, and a
/// cancel mid-silence is unambiguously the cancel arm).
const SILENCE_AFTER_STREAM: std::time::Duration = std::time::Duration::from_secs(10);

/// The `__crash_burst__` chunk count (ADR 0055 review, thread 3). Enough frames
/// that a salvage read while the pump is still draining the queue is GLARINGLY
/// truncated — every chunk is a distinct word, so a lost tail shows up in the
/// text — while staying far inside the client's 256-frame `broadcast` ring (a
/// `Lagged` pump would be a DIFFERENT defect than the one under test).
const CRASH_BURST_CHUNKS: u32 = 40;

/// The `__crash_burst__` `usage` frame's tokens — deliberately NOT
/// `emit_partial_progress`'s numbers, and deliberately the LAST frame before the
/// exit: a salvage that reads the capture too early reports `0` output tokens
/// for work that really cost money, the understatement the review named.
const CRASH_BURST_USAGE: (u64, u64) = (777, 909);

/// Emit one outbound frame (one JSONL line — the `protocol` encode)
/// STAMPED with the next `frameSeq` (the same helper the real Worker's
/// writers call — the fixture speaks the identical wire).
fn emit<W: Write>(stdout: &mut W, frame: &Outbound) {
    let line = stamp_outbound(&FRAME_SEQ, frame);
    let _ = stdout.write_all(line.as_bytes());
    let _ = stdout.flush();
}

/// Emit one UNSTAMPED outbound frame — the two pre-session handshake
/// frames (`hello`, `ready`), which precede any `start` and therefore
/// carry no `frameSeq` (mirrors the real Worker's `write_frame_unstamped`).
fn emit_unstamped<W: Write>(stdout: &mut W, frame: &Outbound) {
    let line = encode_outbound(frame);
    let _ = stdout.write_all(line.as_bytes());
    let _ = stdout.flush();
}

/// The long `agent_message_chunk` stream (ADR 0055 — the `__long_stream__`
/// scenario's body): `LONG_STREAM_CHUNKS` `SinkFrame` `session-update`
/// frames ~100 ms apart (~3.0 s of CONTINUOUS production). They ride
/// `messageId: "m2"` — a DIFFERENT id from `emit_canned_turn`'s canned `m1` —
/// so the stream is an INTERMEDIATE message in the capture's
/// last-`messageId`-with-non-empty-text rule and never concatenates into the
/// child's final answer (exactly the shape a real tool-using turn has); the
/// `messageId` values are literal because the `SubagentCapture` keys on the
/// frame's id, not on the stamped display row's.
///
/// Ordering invariant (the same one `emit_canned_turn` documents): this is
/// only the child's PRODUCTION phase — `agent_settled` is emitted by
/// `emit_canned_turn`, LAST, after the whole stream, so the `SubagentCapture`
/// is fully fed before the settle signal (no drive-teardown race).
fn emit_long_chunk_stream<W: Write>(stdout: &mut W, session_id: &str) {
    for i in 0..LONG_STREAM_CHUNKS {
        emit(
            stdout,
            &Outbound::SinkFrame {
                event: "session-update".to_string(),
                payload: serde_json::json!({
                    "sessionId": session_id,
                    "update": {
                        "sessionUpdate": "agent_message_chunk",
                        "messageId": "m2",
                        "content": { "type": "text", "text": if i == 0 { "streamed" } else { "…" } }
                    }
                }),
            },
        );
        std::thread::sleep(LONG_STREAM_GAP);
    }
}

/// The PARTIAL production both salvage scenarios emit before they die: a
/// `message_update` `usage` frame (so `SubagentCapture::usage()` reports REAL
/// tokens — the failed path used to report 0 for work that really cost money)
/// followed by three `agent_message_chunk` `SinkFrame`s on one `messageId`
/// (so `SubagentCapture::captured_text()` is non-empty — the salvage the
/// parent must receive).
///
/// The `messageId` is `m9` — neither `emit_canned_turn`'s `m1` nor
/// `emit_long_chunk_stream`'s `m2` — and it is NOT a bookkeeping id, so the
/// capture's last-`messageId`-with-non-empty-text rule picks it up. Neither
/// scenario emits `agent_settled`: a **Dead Subagent** never decided it was
/// finished, and a settle frame here would erase the very failure being tested.
fn emit_partial_progress<W: Write>(stdout: &mut W, session_id: &str) {
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::message_update {
                usage: serde_json::json!({ "inputTokens": 120, "outputTokens": 34 }),
                assistant_message_event: serde_json::json!({
                    "type": "text_delta",
                    "contentIndex": 0,
                    "delta": "partial "
                }),
            },
        },
    );
    for text in ["Finding one. ", "Finding two. ", "Finding three."] {
        emit(
            stdout,
            &Outbound::SinkFrame {
                event: "session-update".to_string(),
                payload: serde_json::json!({
                    "sessionId": session_id,
                    "update": {
                        "sessionUpdate": "agent_message_chunk",
                        "messageId": "m9",
                        "content": { "type": "text", "text": text }
                    }
                }),
            },
        );
    }
}

/// The `__crash_burst__` body (ADR 0055 review, thread 3): `CRASH_BURST_CHUNKS`
/// `agent_message_chunk` `SinkFrame`s on ONE `messageId` plus the closing
/// `message_update` `usage` frame, written back-to-back with NO pauses, then the
/// process exits 137 immediately.
///
/// The shape is deliberate: a child whose Provider is streaming fast does exactly
/// this — many frames land in the client's `broadcast` ring in one go — and the
/// exit is then published by the read task through the SEPARATE `exited` watch
/// while those frames are still queued. The caller exits with NO pause and NO
/// `agent_settled`, so the drive must not be able to reach the capture before the
/// pump has drained everything the child wrote. Every chunk carries a distinct
/// word so a truncated salvage names the lost tail in the assertion.
fn emit_crash_burst<W: Write>(stdout: &mut W, session_id: &str) {
    for i in 0..CRASH_BURST_CHUNKS {
        emit(
            stdout,
            &Outbound::SinkFrame {
                event: "session-update".to_string(),
                payload: serde_json::json!({
                    "sessionId": session_id,
                    "update": {
                        "sessionUpdate": "agent_message_chunk",
                        "messageId": "m7",
                        "content": { "type": "text", "text": format!("chunk{i} ") }
                    }
                }),
            },
        );
    }
    // The `usage` frame LAST: it is the token count a too-early salvage loses.
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::message_update {
                usage: serde_json::json!({
                    "inputTokens": CRASH_BURST_USAGE.0,
                    "outputTokens": CRASH_BURST_USAGE.1
                }),
                assistant_message_event: serde_json::json!({
                    "type": "text_delta",
                    "contentIndex": 0,
                    "delta": "burst"
                }),
            },
        },
    );
}

/// The TRUNCATED child both `__truncated*__` scenarios emit (issue #190's
/// follow-up): the real `Length` route's frame order, frame for frame, as
/// `handle_truncated_turn` + `settle_truncated` write it —
/// `tool_execution_start` (the ANNOUNCE, which is what sets
/// `SubagentCapture::saw_tool_activity`), the `message_update` usage and the
/// child's own `cost_update` (the money the parent must not forfeit), then
/// `turn_truncated`, then the abandoned close, `turn_end`, `agent_settled`.
///
/// The `tool_execution_end` is the `abandoned_tool_result()` shape with
/// `is_error: true` — Decision 2 never dispatches the announced call, so the
/// close is the only thing that can end that row. The `agent_settled` stays
/// LAST (the invariant: nothing the `SubagentCapture` reads arrives after it).
///
/// `partial` is the text the child streamed before the cap: `None` is the
/// exact bug route (an ANNOUNCED call, NO text — the capture hands `""` to the
/// settle), `Some` carries the salvage the parent must still receive. A real
/// `messageId` (`m11`, no bookkeeping word) so `captured_text()` reads it.
fn emit_truncated_turn<W: Write>(stdout: &mut W, session_id: &str, partial: Option<&[&str]>) {
    // The ANNOUNCE (during the stream, exactly where `consume_stream`'s
    // `ProviderEvent::ToolCall` arm emits it — BEFORE the cap ends the turn).
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::tool_execution_start {
                tool_call_id: "t1".to_string(),
                tool_name: "bash".to_string(),
                args: serde_json::json!({ "command": "cargo test" }),
            },
        },
    );
    // The child's real tokens and money (the `Failed` path must carry them).
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::message_update {
                usage: serde_json::json!({ "inputTokens": 77, "outputTokens": 21 }),
                assistant_message_event: serde_json::json!({
                    "type": "text_delta",
                    "contentIndex": 0,
                    "delta": ""
                }),
            },
        },
    );
    emit(
        stdout,
        &Outbound::SinkFrame {
            event: "interactive-event".to_string(),
            payload: serde_json::json!({
                "sessionId": session_id,
                "seq": 0,
                "event": "cost_update",
                "payload": { "costUsd": 0.0042, "source": "main" },
            }),
        },
    );
    // The half-sentence the cap cut off (BEFORE the notice — the notice is a
    // bookkeeping line on `{stamp}:truncate:N`, which `is_bookkeeping_message_id`
    // answers true for, so the capture never reads it as the child's answer).
    for text in partial.unwrap_or_default() {
        emit(
            stdout,
            &Outbound::SinkFrame {
                event: "session-update".to_string(),
                payload: serde_json::json!({
                    "sessionId": session_id,
                    "update": {
                        "sessionUpdate": "agent_message_chunk",
                        "messageId": "m11",
                        "content": { "type": "text", "text": text }
                    }
                }),
            },
        );
    }
    // The disposition — BEFORE the settle, per `RpcEvent::turn_truncated`'s contract.
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::turn_truncated,
        },
    );
    // The abandoned close (`settle_truncated` closes what was announced and
    // will never dispatch), then the settle.
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::tool_execution_end {
                tool_call_id: "t1".to_string(),
                tool_name: "bash".to_string(),
                result: serde_json::json!({
                    "content": [{ "type": "text", "text": "discarded — the model call that asked for this tool was abandoned" }],
                    "details": null,
                    "isError": true
                }),
                is_error: true,
            },
        },
    );
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::turn_end {
                message: serde_json::Value::Null,
                tool_results: Vec::new(),
            },
        },
    );
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::agent_settled,
        },
    );
}

/// The canned `RpcEvent` stream (the Supervisor's bookkeeping input —
/// `turn_start` → `message_start` / `message_end` with a canned
/// assistant `Value` → `turn_end` → `agent_settled`) PLUS the canned
/// store frames (`TranscriptInsert` for a canned user + assistant
/// `ChatMessage`, `DisplayUpsert` for a canned `agent-text` row) PLUS
/// a canned `SinkFrame` `session-update` with an `agent_message_chunk`
/// (the `SubagentCapture` test input — the enveloped shape).
///
/// The emission order mirrors the REAL harness (ADR 0025): the
/// `SinkFrame` `agent_message_chunk`s stream DURING the message
/// (BEFORE `agent_settled` — the `SubagentCapture` is fully fed
/// before the settle signal), and the store frames (the transcript
/// persistence) land with the message completion — ALSO before
/// `agent_settled`.
///
/// `incarnation` is the stamp this Worker's `StartEnv` carried (ADR 0049). It
/// namespaces the `DisplayUpsert` `message_key`, so two Worker lives for one
/// Session write TWO display rows instead of UPSERTing over one key — the
/// shape the two-incarnation e2e assertion reads.
/// (The `SubagentCapture` fixture is a SEPARATE concern: the `SinkFrame`
/// `messageId`s below stay the literal `m1`, because that capture keys on the
/// frame's id, not on the display row's.)
fn emit_canned_turn<W: Write>(stdout: &mut W, session_id: &str, incarnation: &str) {
    // The `RpcEvent` stream (the Supervisor's INTERNAL bookkeeping —
    // settle detection, the `SubagentCapture`'s usage, the debug
    // log).
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::turn_start,
        },
    );
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::message_start {
                message: serde_json::json!({ "role": "assistant" }),
            },
        },
    );
    // The `message_update` usage (the `SubagentCapture`'s token fields
    // — the metrics' token fields).
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::message_update {
                usage: serde_json::json!({ "inputTokens": 10, "outputTokens": 5 }),
                assistant_message_event: serde_json::json!({
                    "type": "text_delta",
                    "contentIndex": 0,
                    "delta": "canned "
                }),
            },
        },
    );
    // The `SinkFrame` `session-update` with the `agent_message_chunk`
    // stream (the `SubagentCapture` test input — the enveloped
    // `{ sessionId, update }` shape — streamed DURING the message, BEFORE
    // `agent_settled`).
    emit(
        stdout,
        &Outbound::SinkFrame {
            event: "session-update".to_string(),
            payload: serde_json::json!({
                "sessionId": session_id,
                "update": {
                    "sessionUpdate": "agent_message_chunk",
                    "messageId": "m1",
                    "content": { "type": "text", "text": "canned " }
                }
            }),
        },
    );
    emit(
        stdout,
        &Outbound::SinkFrame {
            event: "session-update".to_string(),
            payload: serde_json::json!({
                "sessionId": session_id,
                "update": {
                    "sessionUpdate": "agent_message_chunk",
                    "messageId": "m1",
                    "content": { "type": "text", "text": "answer" }
                }
            }),
        },
    );
    // The `message_end` with a canned assistant `Value` (the
    // `message_end` shape — carries NO text for tool-call messages,
    // so the `SubagentCapture` does NOT read it).
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::message_end {
                message: serde_json::json!({
                    "role": "assistant",
                    "content": [{ "type": "text", "text": "canned answer" }]
                }),
            },
        },
    );
    // The store frames (the Supervisor's persister input — the
    // `IpcStore`'s `TranscriptInsert` / `DisplayUpsert` frames — the
    // transcript rows land with the message completion, BEFORE
    // `agent_settled`).
    emit(
        stdout,
        &Outbound::TranscriptInsert {
            session_id: session_id.to_string(),
            seq: 1,
            role: "user".to_string(),
            content_json: r#"{"role":"user","content":"canned prompt"}"#.to_string(),
        },
    );
    emit(
        stdout,
        &Outbound::TranscriptInsert {
            session_id: session_id.to_string(),
            seq: 2,
            role: "assistant".to_string(),
            content_json: r#"{"role":"assistant","content":"canned answer"}"#.to_string(),
        },
    );
    emit(
        stdout,
        &Outbound::DisplayUpsert {
            session_id: session_id.to_string(),
            rows: vec![DisplayRow {
                kind: "agent-text".to_string(),
                message_key: format!("{incarnation}:m1"),
                payload_json: serde_json::json!({ "text": "canned answer" }),
                created_at: 1,
            }],
        },
    );
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::turn_end {
                message: serde_json::json!({ "role": "assistant" }),
                tool_results: Vec::new(),
            },
        },
    );
    // The settle (LAST — the `SubagentCapture` is fully fed by now:
    // the `agent_message_chunk` stream + the usage are all delivered
    // before this frame, so the drive task's settle→teardown reads a
    // complete capture — no race).
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::agent_settled,
        },
    );
}

/// The tool-execution events + `agent_settled` (the
/// `__permission__` round-trip's post-response stream — the
/// tool-execution events arrive AFTER the `PermissionResponse`).
///
/// The `tool_call_id` is the GATE's `requestId` (`p1`), NOT an independent
/// `t1`: in production `gate_tool` passes `&tc.id` to `native_permission_gate`,
/// so a **gate**'s id and the `tool_call_id` of the tool it is parked inside are
/// the SAME string. The Supervisor's ADR 0055 teardown depends on that one id
/// space — `tool_execution_end` removes the gate from the outstanding-gate set,
/// which is how an ANSWERED gate is absent at teardown — so a fixture that
/// invented a second id would model a Worker that cannot exist.
fn emit_tool_execution_and_settle<W: Write>(stdout: &mut W, session_id: &str) {
    let _ = session_id;
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::tool_execution_start {
                tool_call_id: "p1".to_string(),
                tool_name: "bash".to_string(),
                args: serde_json::json!({ "command": "ls" }),
            },
        },
    );
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::tool_execution_end {
                tool_call_id: "p1".to_string(),
                tool_name: "bash".to_string(),
                result: serde_json::json!({
                    "content": [{ "type": "text", "text": "ok" }],
                    "details": { "exitCode": 0 },
                    "isError": false
                }),
                is_error: false,
            },
        },
    );
    emit(
        stdout,
        &Outbound::Event {
            event: RpcEvent::agent_settled,
        },
    );
}

/// The canned `SubagentDispatch` frame (the Supervisor-side
/// dispatch-flow test input — the `model_key` — `fake/m1` — resolves
/// against the parent's `StartEnv` catalog; the `task` is the
/// subagent's initial prompt — `"__slow__"` for the **Dead bound**
/// tests, `"__subagent_tools__"`'s `launch.tools` is
/// `Some(["subagent"])` — the empties-out-after-the-guard-minus
/// case).
fn emit_subagent_dispatch<W: Write>(
    stdout: &mut W,
    session_id: &str,
    task: &str,
    tools: Option<Vec<String>>,
    model_key: &str,
) {
    let parent_enabled_tools = if tools.is_some() {
        vec!["subagent".to_string()]
    } else {
        vec!["bash".to_string(), "read".to_string()]
    };
    emit(
        stdout,
        &Outbound::SubagentDispatch {
            id: "sub1".to_string(),
            parent_session_id: session_id.to_string(),
            parent_cwd: "/tmp/space".to_string(),
            parent_enabled_tools,
            agent_name: "tester".to_string(),
            // (issue #47) The fixture NAMES an agent, so `Matched` is the
            // truthful canned value; a manager-level test that wants another
            // leg of the tri-state builds its own wire.
            name_resolution: AgentNameResolution::Matched,
            launch: LaunchConfig {
                system_prompt: Some("be brief".to_string()),
                model: None,
                thinking: None,
                frontmatter_thinking: None,
                tools,
                permission: None,
            },
            task: task.to_string(),
            model_key: model_key.to_string(),
        },
    );
}

/// The test-gated `ready` (T4, issue #3's proof): hold the `ready` frame until
/// the test releases it.
///
/// # Why this exists at all
///
/// `fulcrum/tests/serve.rs`'s
/// `a_slow_start_does_not_stall_that_clients_own_event_relay`
/// has to prove that a client's own event relay keeps running while a `start` is
/// still in flight. That needs the daemon's reader to be parked inside
/// `WorkerManager::attach` — which awaits `handle.wait_ready(
/// Duration::from_secs(5))` (`src/worker/manager/mod.rs`) — for a span the TEST
/// chooses. A fixed `--slow-ready <ms>` delay cannot deliver that: the daemon's
/// `attach` returns on the timer and the old single-task `serve_client` then
/// drains its buffered frames instantly, so any measurement window placed by a
/// clock guess is one the buggy design can win. Holding `ready` until the test
/// removes a marker makes the park a fact the test opens and closes, and the
/// verdict is taken while the hold still stands — so the buggy design is not
/// racing a window, it simply has no way to write in it.
///
/// # Why an env var naming a marker FILE
///
/// `WorkerHandle::spawn` builds the worker's argv itself (`cmd.arg("--worker")`
/// and nothing else, `src/worker/client.rs`), so an argv flag would mean threading
/// a new flag through the engine's spawn and through the fixture's shim bins —
/// files this task does not own. An environment variable set on the DAEMON's
/// `Command` reaches the worker by plain fork-time inheritance: nothing between
/// `Command::new(daemon)` and the worker spawn calls `env_clear()`
/// (`hostenv::EnvPatch::apply` only rewrites the AppImage paths, and the patch is
/// EMPTY under `cargo test`, see `src/worker/client.rs`'s `build_command_with`).
/// A marker file is then the test's only control surface into a process it cannot
/// hand a fd to, and "present = hold, absent = pass" is re-armable by creating the
/// file again — so a marker a previous run left on disk cannot stall a test that
/// never asked for the gate (it must be REMOVED to re-hold, not created).
///
/// # Why BEFORE `ready` and not on a prompt
///
/// `ready` IS the `attach` gate, and it is emitted before any inbound frame has
/// ever been read — so no prompt-triggered delay can hold it. `hello` stays FIRST:
/// `tests/fixture_bins.rs` pins the `hello`-then-`ready` order, and this only
/// widens the gap between the two, never reorders them. `ready` also carries
/// `session_id: None` (it precedes any `Start`), so the gate is necessarily
/// per-process rather than per-session — which is fine, because `attach` spawns
/// one fixture process per session anyway.
///
/// # Why no deadline in the loop
///
/// The bound lives on the DAEMON side: `wait_ready`'s own 5 s ceiling. The test
/// that arms the gate is responsible for releasing it inside that ceiling
/// (`tests/serve.rs`'s `ATTACH_READY_CEILING` and its compile-time budget-sum
/// assert); a test that hangs instead fails on the daemon's `ready` timeout, which
/// is a red rather than a hang. Unset env var, or a marker that does not exist,
/// means this function does nothing at all — byte-identical behaviour for every
/// existing caller of the fixture.
fn hold_ready_until_released() {
    let Ok(gate) = std::env::var("FULCRUM_FIXTURE_READY_GATE") else {
        return;
    };
    let gate_path = std::path::Path::new(&gate);
    // ABSENT = PASS, and PASS MEANS LEAVE — no stamp, no hold. That is what keeps
    // session A's fixture (started before the test armed the marker) from writing
    // an `.arrived` the test would then read as "B parked": only a fixture that
    // really is holding may stamp, or the stamp stops being evidence.
    //
    // `exists()` and not `is_file()`, so the predicate is exactly the one the
    // releasing test's `remove_file` flips.
    if !gate_path.exists() {
        return;
    }
    // The arrival stamp: written by the FIXTURE, WHILE the hold is engaged, so the
    // test can observe that the park really happened instead of inferring it from
    // having created the marker. Without it, "the daemon is parked" is a guess
    // about process-startup latency; with it, the park is a fact read off the
    // filesystem. `with_extension` replaces the marker's extension, which is why
    // the test names its marker with one (`.hold` → `.arrived`).
    let _ = std::fs::write(gate_path.with_extension("arrived"), b"1");
    // … and NOW the hold the test measures against: PRESENT = HOLD, so removing
    // the marker is the release, and re-creating it re-arms the gate for a fixture
    // that starts afterwards.
    while gate_path.exists() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// The fixture entry point (was this file's `fn main()` — moved VERBATIM from
/// `src-tauri/src/bin/fake_worker.rs` in S8b.1 so ONE body backs both the
/// desktop's `fake_worker` bin and the crate's `fake_worker_core` bin; the two
/// bins are 3-line shims over this function).
pub fn worker_main() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    // The handshake, in order: `hello` (the protocol version) then
    // `ready` (the fixture version) — BOTH unstamped, exactly like the
    // real Worker, so the fixture speaks the identical wire.
    emit_unstamped(
        &mut stdout,
        &Outbound::Hello {
            protocol_version: PROTOCOL_VERSION,
            client_version: VERSION.to_string(),
        },
    );
    // The test-gated `ready` (T4's slow-start proof): hold the `ready` frame
    // until the test releases it, so "the daemon's reader is parked inside
    // `attach`" is a FACT the test controls rather than a duration it guesses.
    // See [`hold_ready_until_released`] for why the gate is an env-named marker
    // FILE, and why it sits HERE — after `hello`, before `ready`.
    hold_ready_until_released();
    emit_unstamped(
        &mut stdout,
        &Outbound::Ready {
            version: VERSION.to_string(),
            session_id: None,
        },
    );

    let mut reader = stdin.lock();
    let mut line = String::new();
    let mut session_id: Option<String> = None;
    // The parent's `model` key (the `Start` env — the `SubagentDispatch`
    // frame's `model_key` — the Supervisor resolves it against the
    // parent's `StartEnv` catalog; the fixture's hardcoded `fake/m1`
    // would be unknown when the parent's model is a different provider
    // (e.g. the `ipc` test's seeded `tama/m1`)).
    let mut model_key: Option<String> = None;
    // The stamp this Worker's `StartEnv` carried (ADR 0049) — the fixture
    // namespaces its canned display key with it, exactly as the real harness
    // namespaces every id it mints.
    let mut incarnation = String::new();

    while let Ok(n) = reader.read_line(&mut line) {
        if n == 0 {
            break; // EOF — the Supervisor is gone.
        }
        let l = line.trim_end_matches(['\n', '\r']).to_string();
        line.clear();
        if l.is_empty() {
            continue;
        }
        let Ok(msg) = decode_inbound(&l) else {
            // Permissive BY DESIGN (the fixture-side twin of production's LOUD
            // decode — `worker/mod.rs` at least `eprintln!`s the bad line), so an
            // unreadable `start` vanishes here and surfaces only as a failed
            // assertion in the test that spawned this Worker (issue #34/T10
            // handoff: recorded, the fixture's behaviour deliberately unchanged).
            continue; // a malformed line — the fixture is permissive.
        };
        let sid = session_id.clone().unwrap_or_default();
        match msg {
            Inbound::Start(env) => {
                // A new session: the cursor restarts, so the first canned
                // frame after `start` is `frameSeq: 1` (the per-session
                // guarantee the real Worker gives).
                FRAME_SEQ.store(0, std::sync::atomic::Ordering::SeqCst);
                session_id = Some(env.session_id.clone());
                model_key = Some(ModelKey::from(&env.model).to_string());
                incarnation = env.incarnation.clone();
                // The advertised tool set (the `SubagentCapture` /
                // wire-convention test input — a `session-update`
                // `SinkFrame` with the `enabledTools` field — the
                // harness convention verbatim: `None` = all,
                // `Some(v)` = exactly `v`, `Some([])` = NO tools).
                // The `systemPrompt` + `trusted` fields ride the envelope
                // (the ADR 0025 Task 5 test input — the subagent's
                // `StartEnv` envelope assertion: the `systemPrompt` is
                // the `build_child_system_message` output, the `trusted`
                // is the parent's trust flag (the inheritance — ADR
                // 0010)). `systemPrompt` is ALWAYS present (a `null`
                // when the env's field is `None` — the absence-of-a-
                // system-message assertion keys on the `null`).
                let update = serde_json::json!({
                    "sessionUpdate": "session_info",
                    "enabledTools": env.enabled_tools,
                    "systemPrompt": serde_json::to_value(&env.system_prompt).unwrap(),
                    "trusted": env.trusted,
                    // The stamp the Worker mints its ids with (ADR 0049) — the
                    // two-incarnation assertion: the e2e resume test reads the
                    // echo to prove two Workers for one Session get
                    // DIFFERENT stamps.
                    "incarnation": env.incarnation,
                    // The diagnostics directory the envelope carried, echoed for
                    // the same reason as `incarnation`: it is a fact about the
                    // CHILD's `StartEnv` that nothing else in the crate exposes
                    // (a child Worker is never registered in `state.workers`, so
                    // even the test-only `test_env_for` cannot read it back), and
                    // whether the parent's value reached the child is the whole
                    // content of the `subagent_flow` inheritance hop.
                    // `null` — the fixture arms nothing, and this is a fixture,
                    // not the real Worker's `diagnostics::init` call.
                    "diagnosticsDir": env.diagnostics_dir,
                    // The HOST-TOOL specs, echoed for the same reason and against
                    // the same objection: `StartEnv::host_tools` is the field
                    // `subagent_flow.rs`'s inheritance line copies off the
                    // parent's live registry copy, and until this key existed NO
                    // test in either repo could see a child's value for it — which
                    // is precisely why "children lose host tools" was arguable at
                    // all rather than settled. `[]` for an envelope that carries
                    // none (the `from_parts` default every fixture sends), so the
                    // NEGATIVE half of the inheritance pin is distinguishable from
                    // a missing key.
                    "hostTools": env.host_tools
                });
                emit(
                    &mut stdout,
                    &Outbound::SinkFrame {
                        event: "session-update".to_string(),
                        payload: serde_json::json!({
                            "sessionId": env.session_id,
                            "update": update
                        }),
                    },
                );
            }
            Inbound::Prompt { text, .. } => match text.as_str() {
                // The crash (NO `agent_settled` — the
                // crash-detection test; the process exits 137 —
                // the SIGKILL convention).
                "__crash__" => std::process::exit(137),
                // The permission round-trip: the `PermissionRequest`
                // (id `"p1"`, the FULL canned gate payload —
                // `requestId` + `request: { toolCall: { title },
                // options }` — mirroring `permission.rs:135-158`);
                // on a `PermissionResponse` (ANY `outcome`) → the
                // tool-execution events + `agent_settled`.
                "__permission__" => {
                    emit(
                        &mut stdout,
                        &Outbound::PermissionRequest {
                            id: "p1".to_string(),
                            payload: serde_json::json!({
                                "sessionId": sid,
                                "requestId": "p1",
                                "request": {
                                    "sessionId": sid,
                                    "toolCall": { "title": "Allow bash?" },
                                    "options": [
                                        { "optionId": "allow", "name": "Allow", "kind": "allow" },
                                        { "optionId": "reject", "name": "Block", "kind": "reject" },
                                        { "optionId": "trust-space", "name": "Don't ask again for this Space", "kind": "allow" }
                                    ]
                                }
                            }),
                        },
                    );
                    // Wait for the `PermissionResponse` (ANY
                    // `outcome` — the fixture is permissive; a
                    // different frame while waiting is ignored).
                    loop {
                        let Ok(n) = reader.read_line(&mut line) else {
                            std::process::exit(1); // the Supervisor is gone.
                        };
                        if n == 0 {
                            std::process::exit(1); // EOF — the Supervisor is gone.
                        }
                        let l2 = line.trim_end_matches(['\n', '\r']).to_string();
                        line.clear();
                        if l2.is_empty() {
                            continue;
                        }
                        let Ok(m2) = decode_inbound(&l2) else {
                            continue;
                        };
                        if matches!(m2, Inbound::PermissionResponse { .. }) {
                            break;
                        }
                    }
                    // The tool-execution events + `agent_settled`
                    // (the round-trip completes — the
                    // `PermissionOutcome` was delivered verbatim).
                    emit_tool_execution_and_settle(&mut stdout, &sid);
                }
                // The SUDO sub-prompt pair (ADR 0055 review — the RAW id
                // contract): TWO `InteractiveRequest` frames carrying the
                // DERIVED `"{tool_call_id}:confirm"` / `":password"`
                // `requestId`s exactly as `sudo_run_flow` emits them, then
                // park forever (NO settle, NO answer). The Supervisor must
                // close BOTH cards by those RAW ids at teardown — the Client
                // filed them under exactly those ids.
                "__sudo__" => {
                    for phase in ["confirm", "password"] {
                        let request_id = format!("t2:{phase}");
                        emit(
                            &mut stdout,
                            &Outbound::InteractiveRequest {
                                id: request_id.clone(),
                                payload: serde_json::json!({
                                    "sessionId": sid,
                                    "requestId": request_id,
                                    "method": phase,
                                    "source": "bash",
                                    "toolCallId": serde_json::Value::Null,
                                    "params": { "command": "apt-get update", "reason": "install" }
                                }),
                            },
                        );
                    }
                    // Park UNANSWERED — the read swallows every frame, the
                    // reap's `Close` included, so the reap needs its full
                    // grace + `kill` (the same shape the `__permission__`
                    // park has, minus the answer).
                    loop {
                        let Ok(n) = reader.read_line(&mut line) else {
                            std::process::exit(1); // the Supervisor is gone.
                        };
                        if n == 0 {
                            std::process::exit(1); // EOF — the Supervisor is gone.
                        }
                        line.clear();
                    }
                }
                // The TRUNCATED child, no text (issue #190 follow-up / the #122
                // guard's new enemy): the real `Length` route with an ANNOUNCED
                // tool call and NO streamed text, then `agent_settled`. The
                // announce sets `saw_tool_activity`, which used to EXEMPT the
                // child from the #122 reclassification — but Decision 2 never
                // dispatches that call, so the child produced NOTHING and the
                // parent must not receive `Completed { output: "" }`.
                "__truncated__" => emit_truncated_turn(&mut stdout, &sid, None),
                // The same truncated child WITH a partial answer: the fix
                // reclassifies the disposition, not the salvage — the parent
                // must still get the text the child streamed, on the `Failed`
                // path's `output`.
                "__truncated_partial__" => emit_truncated_turn(
                    &mut stdout,
                    &sid,
                    Some(&["Half a sentence, then the cap."]),
                ),
                // The slow settle (the **Dead bound** tests — a 10 s
                // sleep before settling; the **Dead bound** is
                // shorter, so the child is reaped as Dead).
                "__slow__" => {
                    std::thread::sleep(std::time::Duration::from_secs(10));
                    emit_canned_turn(&mut stdout, &sid, &incarnation);
                }
                // The LONG stream (ADR 0055 — the
                // `a_streaming_subagent_outlives_the_dead_bound` regression
                // input): ~3.0 s of CONTINUOUS `agent_message_chunk`
                // production — 2× the tests' injected 1500 ms bound, so the
                // arm-once drive is still caught mid-stream (the rearming
                // drive would have to lose fifteen consecutive frames to reap
                // it) — and ONLY THEN the canned turn (whose `agent_settled`
                // stays
                // LAST, after the whole stream, so the `SubagentCapture` is
                // fully fed before the settle). A child that keeps
                // PRODUCING must COMPLETE, not be reaped mid-answer.
                "__long_stream__" => {
                    emit_long_chunk_stream(&mut stdout, &sid);
                    emit_canned_turn(&mut stdout, &sid, &incarnation);
                }
                // A tool call held OPEN (ADR 0055 — the
                // `a_child_inside_a_tool_call_is_never_reaped` regression
                // input): the `tool_execution_start` ANNOUNCE, then
                // NOTHING for ~3.0 s (the tool runs — the child is silent
                // BY CONSTRUCTION and legitimately blocked), then the
                // matching `tool_execution_end` + `agent_settled`. The
                // frames mirror `emit_tool_execution_and_settle`'s shapes
                // (the same `t1` / `bash`), split around the hold.
                "__in_tool__" => {
                    emit(
                        &mut stdout,
                        &Outbound::Event {
                            event: RpcEvent::tool_execution_start {
                                tool_call_id: "t1".to_string(),
                                tool_name: "bash".to_string(),
                                args: serde_json::json!({ "command": "sleep 3" }),
                            },
                        },
                    );
                    std::thread::sleep(IN_TOOL_HOLD);
                    emit(
                        &mut stdout,
                        &Outbound::Event {
                            event: RpcEvent::tool_execution_end {
                                tool_call_id: "t1".to_string(),
                                tool_name: "bash".to_string(),
                                result: serde_json::json!({
                                    "content": [{ "type": "text", "text": "ok" }],
                                    "details": { "exitCode": 0 },
                                    "isError": false
                                }),
                                is_error: false,
                            },
                        },
                    );
                    // The settle (LAST — the invariant: NOTHING the
                    // `SubagentCapture` reads arrives after it).
                    emit(
                        &mut stdout,
                        &Outbound::Event {
                            event: RpcEvent::agent_settled,
                        },
                    );
                }
                // A child that RAN a tool and settled with NOTHING to say
                // (issues #122 / #148 — the
                // `a_child_that_ran_a_tool_and_settled_empty_is_completed`
                // regression input): the ANNOUNCE, the matching CLOSE, then
                // `agent_settled` — and NO `agent_message_chunk` anywhere, so
                // `SubagentCapture::captured_text()` is `""`. This is
                // `__in_tool__` minus the hold and the child's answer: the tool
                // boundary sets `saw_tool_activity` while the capture stays
                // empty, which is exactly the shape `settled_outcome`'s
                // `!capture.saw_tool_activity()` condition exempts from the
                // empty-output guard. No sleep — the frames back-to-back, so the
                // capture has nothing to read before the settle and the
                // exemption, not the hold, decides the disposition.
                "__tool_then_silence__" => {
                    emit(
                        &mut stdout,
                        &Outbound::Event {
                            event: RpcEvent::tool_execution_start {
                                tool_call_id: "t1".to_string(),
                                tool_name: "bash".to_string(),
                                args: serde_json::json!({ "command": "cargo test" }),
                            },
                        },
                    );
                    emit(
                        &mut stdout,
                        &Outbound::Event {
                            event: RpcEvent::tool_execution_end {
                                tool_call_id: "t1".to_string(),
                                tool_name: "bash".to_string(),
                                result: serde_json::json!({
                                    "content": [{ "type": "text", "text": "ok" }],
                                    "details": { "exitCode": 0 },
                                    "isError": false
                                }),
                                is_error: false,
                            },
                        },
                    );
                    // The settle (LAST — the invariant: NOTHING the
                    // `SubagentCapture` reads arrives after it).
                    emit(
                        &mut stdout,
                        &Outbound::Event {
                            event: RpcEvent::agent_settled,
                        },
                    );
                }
                // The salvage input for the **Dead bound** / cancel paths: a
                // little REAL production (capture text + a `usage` frame),
                // then ~10 s of SILENCE and NO `agent_settled`. With a short
                // injected bound the drive arms its silence clock (the chunks
                // are not inside a tool call, so nothing blocks it) and reaps
                // the child — the capture must be non-empty at that moment.
                // The same scenario also serves the CANCEL case (cancel it
                // mid-silence).
                "__stream_then_silence__" => {
                    emit_partial_progress(&mut stdout, &sid);
                    std::thread::sleep(SILENCE_AFTER_STREAM);
                    // Never reached in the tests (the bound / the cancel wins
                    // long before); the settle keeps the fixture well-formed
                    // if the sleep ever does complete.
                    emit(
                        &mut stdout,
                        &Outbound::Event {
                            event: RpcEvent::agent_settled,
                        },
                    );
                }
                // The salvage input for the CRASH path: the same partial
                // production, then exit 137 (NO `agent_settled` — the process
                // death is the failure).
                "__stream_then_crash__" => {
                    emit_partial_progress(&mut stdout, &sid);
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    std::process::exit(137);
                }
                // The salvage-ORDERING input (ADR 0055 review, thread 3): a
                // BURST of frames the child wrote before it died, then exit 137
                // with NO pause (NO `agent_settled`). The child is gone while
                // its last frames are still queued in the pump, so a drive that
                // watches the process exit instead of the pump's `Exited` frame
                // salvages a truncated capture.
                "__crash_burst__" => {
                    emit_crash_burst(&mut stdout, &sid);
                    std::process::exit(137);
                }
                // The `interactive-event` `SinkFrame` (the `todos_update`
                // push — the frontend's `useInteractive.applyTodoUpdate`
                // consumes the payload VERBATIM) + `agent_settled` (the
                // `headless` IPC test's `__interactive__` input — the
                // `SinkFrame` re-emit contract observation point).
                "__interactive__" => {
                    emit(
                        &mut stdout,
                        &Outbound::SinkFrame {
                            event: "interactive-event".to_string(),
                            payload: serde_json::json!({
                                "sessionId": sid,
                                "seq": 0,
                                "event": "todos_update",
                                "payload": {
                                    "source": "main",
                                    "todos": [
                                        { "content": "do the thing", "status": "pending" }
                                    ]
                                }
                            }),
                        },
                    );
                    emit(
                        &mut stdout,
                        &Outbound::Event {
                            event: RpcEvent::agent_settled,
                        },
                    );
                }
                // The Supervisor-side dispatch-flow test input (a
                // canned `SubagentDispatch` frame — the `model_key`
                // — `fake/m1` — resolves against the parent's
                // `StartEnv` catalog).
                "__subagent__" => {
                    emit_subagent_dispatch(
                        &mut stdout,
                        &sid,
                        "the task",
                        None,
                        &model_key.clone().unwrap_or_else(|| "fake/m1".to_string()),
                    );
                    // The parent's turn settles AFTER the dispatch (the
                    // fixture's simplified model — the `send_prompt`
                    // helper waits for the settle; the `SubagentResult`
                    // arrives later and is acked on receipt).
                    emit(
                        &mut stdout,
                        &Outbound::Event {
                            event: RpcEvent::agent_settled,
                        },
                    );
                }
                // (issue #107) The CHILD-side real-zero money turn. The e2e
                // dispatches this as the CHILD's task, so `sid` is the CHILD's
                // session id and the frame rides the child's own stream — the
                // only stream the Supervisor's `SubagentCapture` reads
                // (`pump.rs`'s `SinkFrame`-when-`is_subagent` arm →
                // `observe_sink_frame`). The envelope is `emit_cost_update`'s
                // shape verbatim (`{ sessionId, seq, event: "cost_update",
                // payload: { costUsd, source } }`) and the figure is a REAL
                // zero: the capture's `>= 0.0` filter keeps it, so the hand-off
                // is `Some(0.0)` — the spelling that is a FIGURE, as against the
                // never-priced child's `null`. BEFORE `agent_settled` (the
                // invariant: nothing the capture reads arrives after it).
                "__subagent_cost_0__" => {
                    emit(
                        &mut stdout,
                        &Outbound::SinkFrame {
                            event: "interactive-event".to_string(),
                            payload: serde_json::json!({
                                "sessionId": sid,
                                "seq": 0,
                                "event": "cost_update",
                                "payload": { "costUsd": 0.0, "source": "main" },
                            }),
                        },
                    );
                    emit(
                        &mut stdout,
                        &Outbound::Event {
                            event: RpcEvent::agent_settled,
                        },
                    );
                }
                // The **Dead bound** test input (the same frame with
                // the SLOW child task — the subagent's initial
                // prompt is `"__slow__"` → the 10 s settle).
                "__slow_subagent__" => {
                    emit_subagent_dispatch(
                        &mut stdout,
                        &sid,
                        "__slow__",
                        None,
                        &model_key.clone().unwrap_or_else(|| "fake/m1".to_string()),
                    );
                    emit(
                        &mut stdout,
                        &Outbound::Event {
                            event: RpcEvent::agent_settled,
                        },
                    );
                }
                // The wire-convention test input (the frame with
                // `launch.tools: Some(["subagent"])` — the
                // empties-out-after-the-guard-minus case; the
                // `parent_enabled_tools` is the `Some` case's parent
                // list).
                "__subagent_tools__" => {
                    emit_subagent_dispatch(
                        &mut stdout,
                        &sid,
                        "the task",
                        Some(vec!["subagent".to_string()]),
                        &model_key.clone().unwrap_or_else(|| "fake/m1".to_string()),
                    );
                    emit(
                        &mut stdout,
                        &Outbound::Event {
                            event: RpcEvent::agent_settled,
                        },
                    );
                }
                // The `SubagentCancel` routing test input (the loop's
                // `SubagentCancel` → the `IpcDispatcher`'s
                // `SubagentCancel` frame).
                "__cancel__" => {
                    emit(
                        &mut stdout,
                        &Outbound::SubagentCancel {
                            id: "sub1".to_string(),
                        },
                    );
                }
                // The stderr-drain test input: a diagnostic on STDERR
                // (what a real Worker does for `bad inbound line`), then a
                // quiet settle — the ONLY observation is the log line.
                "__stderr__" => {
                    eprintln!("fake worker: a diagnostic on stderr");
                    emit(
                        &mut stdout,
                        &Outbound::Event {
                            event: RpcEvent::agent_settled,
                        },
                    );
                }
                // The non-UTF-8 stderr-drain test input: RAW BYTES on STDERR
                // — a good line, a line holding an undecodable byte, and a
                // second good line — then a quiet settle.
                //
                // `eprintln!` takes a `&str`, so it CANNOT produce an invalid
                // byte; the only way to get one onto the pipe a real Worker's
                // dump would put one on is to write the bytes. `\xff\xfe` is
                // the shape a raw `&[u8]` dump or a truncated multi-byte char
                // leaves behind, and each of the three lines is
                // `\n`-terminated so the bad one is a COMPLETE line (the case
                // the drain's `InvalidData` arm handles — an unterminated run
                // at EOF is the `Ok(0)` tail arm instead).
                //
                // The flush is not decoration: `Stderr` is line-buffered when
                // it is a TTY and NOT otherwise guaranteed to be flushed
                // before the process' final exit, and `write_all` on it does
                // not flush at all. Without it the whole batch can sit in the
                // Rust-side buffer while the settle frame goes out on stdout,
                // and the drain sees nothing.
                "__stderr_badbytes__" => {
                    let mut stderr = std::io::stderr();
                    // The bytes of `ok\n`, an UNDECODABLE line, then `after\n`
                    // — written as ONE `write_all` so the drain cannot observe
                    // a torn line between the three.
                    let _ = stderr.write_all(b"ok\n\xff\xfe\nafter\n");
                    let _ = stderr.flush();
                    emit(
                        &mut stdout,
                        &Outbound::Event {
                            event: RpcEvent::agent_settled,
                        },
                    );
                }
                // The default prompt (the canned turn — the full
                // event + store-frame + `SinkFrame` stream).
                _ => {
                    emit_canned_turn(&mut stdout, &sid, &incarnation);
                }
            },
            // The `SubagentResult` (the Supervisor's delivery — the
            // `IpcDispatcher` waiter resolves; the fixture's
            // `subagent-result-ack` `SinkFrame` is the round-trip
            // observation point — the `outcome` rides verbatim).
            Inbound::SubagentResult { id, outcome } => {
                emit(
                    &mut stdout,
                    &Outbound::SinkFrame {
                        event: "subagent-result-ack".to_string(),
                        payload: serde_json::json!({
                            "id": id,
                            "outcome": serde_json::to_value(&outcome).unwrap_or_default()
                        }),
                    },
                );
            }
            // The `close` — the Worker self-exits 0 (the Supervisor
            // does NOT close the stdin pipe on `close`).
            Inbound::Close => std::process::exit(0),
            // The `config` — echo the frame (a `config-ack` `SinkFrame`
            // — the `set_space_trusted` mid-session trust-toggle test's
            // delivery observation point: the `trusted` flag rides
            // verbatim; the `model` / `thinking` fields ride when set).
            Inbound::Config {
                model,
                thinking,
                clear_thinking,
                trusted,
            } => {
                let mut payload = serde_json::json!({
                    "sessionId": sid,
                    "trusted": trusted
                });
                if let Some(m) = model {
                    payload["model"] = serde_json::to_value(&m).unwrap_or_default();
                }
                if let Some(t) = thinking {
                    payload["thinking"] = serde_json::Value::String(t);
                }
                if clear_thinking {
                    payload["clearThinking"] = serde_json::Value::Bool(true);
                }
                emit(
                    &mut stdout,
                    &Outbound::SinkFrame {
                        event: "config-ack".to_string(),
                        payload,
                    },
                );
            }
            // The `/compact` command (ADR 0044): WITHOUT this arm the
            // `_ => {}` catch-all swallows it, so the IPC-parity fixture would
            // silently ignore a frame the real Worker forwards to its loop.
            // STDERR is the fixture's observation point for what arrived
            // (stdout is the protocol stream — a non-frame line there would
            // corrupt it; the Supervisor drains stderr to the debug log).
            Inbound::Compact { instructions } => {
                eprintln!("fake worker: compact requested (instructions: {instructions:?})");
            }
            // (Fulcrum T3) The live-reload push. Echoed like the `Config` arm
            // above, because the fixture's job is to prove the frame is
            // ENCODED and DECODED compatibly across the pipe: a Supervisor that
            // sends a `config-update` the fixture cannot decode would silently
            // no-op, and the parity test would pass while the real Worker and
            // the fixture disagreed about the wire.
            Inbound::ConfigUpdate {
                file_policy,
                web,
                agent_overrides,
                enabled_tools,
                system_prompt,
            } => {
                let mut payload = serde_json::json!({ "sessionId": sid });
                if let Some(p) = file_policy {
                    payload["filePolicy"] = serde_json::to_value(&p).unwrap_or_default();
                }
                if let Some(w) = web {
                    payload["web"] = serde_json::to_value(&w).unwrap_or_default();
                }
                if let Some(o) = agent_overrides {
                    payload["agentOverrides"] = serde_json::to_value(&o).unwrap_or_default();
                }
                // (ADR 0140) The two new fields are ECHOED, not just
                // destructured: the fixture's whole job is to prove the frame
                // is encoded and decoded compatibly across a real pipe, and a
                // field it ignores is a field a parity test cannot see.
                if let Some(t) = enabled_tools {
                    payload["enabledTools"] = serde_json::to_value(&t).unwrap_or_default();
                }
                if let Some(sp) = system_prompt {
                    payload["systemPrompt"] = serde_json::to_value(&sp).unwrap_or_default();
                }
                emit(
                    &mut stdout,
                    &Outbound::SinkFrame {
                        event: "config-update-ack".to_string(),
                        payload,
                    },
                );
            }
            // `abort` / a `permission-response` to an unknown id / an
            // `interactive-response` / an unknown `type`: no response
            // (the fixture is permissive).
            _ => {}
        }
    }
    // stdin EOF — the Supervisor is gone (exit 0 — the clean-EOF
    // path).
}
