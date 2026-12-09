//! The event-normalization layer: map the harness's `RpcEvent` stream onto
//! the FROZEN `session-update` JSON the frontend consumes, and compute the
//! display `messages` rows for persistence (ADR 0011 / ADR 0025).
//!
//! Extracted verbatim from `session.rs` (Task 5 of the god-file
//! decomposition) — a TRUE SIBLING of `session/` so the modules that once
//! imported these items from `session` (the harness loop) now import from
//! here instead.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex as StdMutex;

use serde_json::{json, Value};

use crate::events::RpcEvent;
use crate::harness::store::DisplayRow;

/// A cheap, `'static`-safe handle to the native `AgentLoop` task:
/// `prompt_tx` / `control_tx` clone
/// the loop's channels and `cancel` is the loop's cancellation token. The
/// loop's `RpcEvent` `Receiver` is NOT held here (a `tokio` mpsc `Receiver`
/// is not `Clone`) — `drive_native_session` takes it by move (the driver
/// task consumes it to watch `agent_settled`; the loop has ALREADY run the
/// The subagent-close handle: the subagent cancel path (a subagent session
/// passes it to `drive_native_session`; a main session passes `None`).
/// Per-session thinking-persistence state: the accumulated text of the
/// OPEN segment, the segment's message key (or `None` when the last
/// update was not a continuing thought chunk), and the next segment
/// number. `current` is reset when a new segment starts (a closed
/// segment is never re-appended — see the segmentation rule above).
#[derive(Debug, Default)]
pub struct ThoughtState {
    current: String,
    open_key: Option<String>,
    next: u32,
    /// The segment indices each messageId actually used, in order. A message's
    /// thought rows are `{id}#{n}` for these `n` — and they do NOT start at 1
    /// for any message but the first, because `next` counts segments for the
    /// life of the loop. A Retraction erases exactly this list: the display
    /// store UPSERTs and has no DELETE, so erasing a key that never existed
    /// writes a row that can never be removed.
    segments: HashMap<String, Vec<u32>>,
}

/// Per-session turn state for the event normalizer.
///
/// `msg_counter` is the `messageId` source: it starts at 0 and is advanced
/// ONLY when a `message_start` carries an `assistant` message (the wire's
/// `message_start` carries ANY `AgentMessage` — user and tool-result
/// messages included — so a role-blind counter would number the first
/// assistant chunk `m2` and make the `get_messages` replay numbering
/// irreproducible). `current_message_id` is
/// `format!("{incarnation}:m{counter}")` (ADR 0049 — the stamp is what keeps
/// a resumed Worker's counter restart out of its predecessor's rows).
///
/// `toolcall_args` is the accumulating partial-args buffer per tool-call id
/// (the `toolcall_delta` frames are JSON fragments; `toolcall_end` carries
/// the full `arguments` object and the buffer entry is dropped).
///
/// `announced_tool_calls` is the set of ids a `tool_call` (ANNOUNCE) frame
/// has already been emitted for (a `toolcall_start` with a non-empty
/// `toolName`, or the `toolcall_end` / `tool_execution_start` fallbacks).
/// The first frame for an id MUST be a `tool_call` (with a real `title`) —
/// a `tool_call_update` for an id the frontend never saw would create a
/// message with `title = toolCallId` (e.g. `chatcmpl-tool-…`), and a second
/// `tool_call` frame would APPEND a duplicate row.
#[derive(Debug, Default)]
pub struct TurnState {
    pub msg_counter: u64,
    pub current_message_id: Option<String>,
    pub toolcall_args: HashMap<String, String>,
    pub announced_tool_calls: HashSet<String>,
    /// The instant each ANNOUNCED tool call was announced, keyed by `toolCallId`,
    /// in unix milliseconds (`now_ms()` — the same clock every `DisplayRow.created_at`
    /// on this wire uses). Inserted ONLY on the frames that announce a row (the
    /// first frame for an id), so a `tool_call_update` never moves a start.
    ///
    /// WHY THIS MAP EXISTS. The tool call's END is already on disk —
    /// `Db::record_message` stamps its own `now_ms()` per statement and upserts
    /// `created_at`, so a row's column is its last flush. What was destroyed was
    /// the START: nothing on this wire carries a timing field, and `normalize`'s
    /// tool-call arms had no instant to write. This map is the instant. It is
    /// emitted as `tool_started_at` on the announce frame, so it rides the delta
    /// log, the `session-update` frame AND the persisted payload with no struct
    /// change.
    ///
    /// WALL CLOCK, NOT MONOTONIC, on purpose: the consumer subtracts it from
    /// another wall-clock instant arriving over the wire. A monotonic reading
    /// could not be compared to anything on the other side.
    ///
    /// LIFETIME: per-`TurnState`, and a `TurnState` lives for the life of the
    /// `AgentLoop` — so this is per-session and NEVER cleared, exactly like
    /// `announced_tool_calls` above (same order of monotonic growth, no
    /// `remove`/`clear` anywhere in this file). A stale entry is unreachable
    /// rather than wrong: a retried attempt re-announces under a NEW
    /// `toolCallId`, and the abandoned-attempt close closes without re-announcing.
    pub tool_started_at: HashMap<String, i64>,
    /// How many Retractions this turn has announced. The discard line needs a
    /// messageId UNIQUE per discard (ADR 0048) — two lines on the shared
    /// `system` key (today `{stamp}:system`) would weld into one bubble.
    pub retract_seq: u64,
    /// How many truncation notices this session has announced (issue #190).
    /// Same role as `retract_seq`, same reason: the notice needs a messageId
    /// UNIQUE per notice, because two lines on the shared `system` key
    /// (`{stamp}:system`) weld into one bubble — and a truncated turn can
    /// happen more than once in a session that keeps hitting the cap.
    pub truncate_seq: u64,
    /// How many turn-cap notices this session has announced (the turn-loop
    /// bound). Same role as `truncate_seq`, same reason: the notice needs a
    /// messageId UNIQUE per notice, because two lines on the shared `system` key
    /// (`{stamp}:system`) weld into one bubble — and a session that keeps
    /// launching turns that hit the ceiling gets one notice per turn.
    pub cap_seq: u64,
    /// How many harness one-liners this session has written (issue #190).
    /// ONE counter across every one-liner arm — the retry start, BOTH arms of
    /// the retry end, and the extension error — rather than one per arm,
    /// because the pair that must never weld is `Retrying (attempt N/M…)`
    /// followed by `Retry failed`, and those come from two DIFFERENT arms: a
    /// per-arm counter would let them share `:0`. Same role as `truncate_seq`
    /// and `cap_seq`, same reason: the line needs a messageId UNIQUE per line,
    /// because two lines on the shared `system` key (`{stamp}:system`) weld into
    /// one bubble — the desktop reducer appends a same-`messageId`
    /// `agent_message_chunk` with NO separator, so consecutive one-liners read
    /// as a single sentence.
    pub notice_seq: u64,
    /// The card id of the compaction currently in flight, set by
    /// `compaction_start` and taken by `compaction_end` (issue #90: a
    /// compaction renders as a `ToolCallCard`, so the settle must land on the
    /// card the announcement opened — a fresh id per compaction, because a long
    /// session compacts many times and one card per session would merge them).
    pub open_compaction_id: Option<String>,
    /// How many compaction cards this turn has announced (the per-compaction
    /// id counter, same role as `retract_seq`).
    pub compaction_seq: u64,
    /// The stamp for this Worker's life (ADR 0049), prefixed onto every id
    /// this state mints. An EMPTY stamp is a test artifact — production can
    /// only build a `TurnState` through `AgentLoop::new`, which requires one.
    pub incarnation: String,
}

impl TurnState {
    /// A state whose ids are namespaced by `incarnation` (ADR 0049).
    pub fn stamped(incarnation: impl Into<String>) -> Self {
        Self {
            incarnation: incarnation.into(),
            ..Self::default()
        }
    }

    /// Namespace one of this state's ids: `a3f9c1:m1`, `a3f9c1:system`.
    fn id(&self, suffix: &str) -> String {
        format!("{}:{}", self.incarnation, suffix)
    }

    /// Mint the id of the NEXT truncation notice (issue #190): `{stamp}:truncate:N`.
    ///
    /// The mint mirrors the Retraction id (`message_retracted`'s arm) — stamped,
    /// because a Resume restarts these counters and an unstamped `truncate:0`
    /// would land on its predecessor's row (ADR 0049; an EMPTY stamp is a test
    /// artifact, production builds a `TurnState` only through `AgentLoop::new`,
    /// which requires a stamp) — and unique per notice, because two lines on the
    /// shared `system` key weld into one bubble (Decision 4).
    ///
    /// The counter is read BEFORE it advances, so the FIRST notice of a session
    /// is `truncate:0`. (The Retraction mint pre-increments and starts at
    /// `retract:1`; that offset is incidental to it, and the truncation pins
    /// here assert `truncate:0`, so the order here is the one that must hold.)
    pub fn truncate_id(&mut self) -> String {
        let n = self.truncate_seq;
        self.truncate_seq += 1;
        self.id(&format!("truncate:{n}"))
    }

    /// Mint the id of the NEXT turn-cap notice (the turn-loop bound):
    /// `{stamp}:cap:N`.
    ///
    /// Copies [`Self::truncate_id`] exactly — stamped (ADR 0049; an EMPTY stamp
    /// is a test artifact), unique per notice, and the counter is read BEFORE it
    /// advances so the FIRST notice of a session is `cap:0`. That order is the
    /// one that must hold here: the whole-frame pins assert `t:cap:0`, and it is
    /// deliberately NOT `retract`'s pre-increment (which starts at `retract:1`)
    /// — the two mints differ by one and neither is a typo for the other.
    pub fn cap_id(&mut self) -> String {
        let n = self.cap_seq;
        self.cap_seq += 1;
        self.id(&format!("cap:{n}"))
    }

    /// Mint the id of the NEXT harness one-liner: `{stamp}:notice:N`.
    ///
    /// One counter across every `system_chunk` arm (retry start, retry end,
    /// extension error) rather than one per arm, because the pair that must
    /// never weld is `Retrying (attempt N/M…)` followed by `Retry failed` —
    /// a per-arm counter would let those two share an id. Mirrors `truncate_id`
    /// and `cap_id`'s convention: the counter is read BEFORE it advances, so the
    /// first line of a session is `notice:0`. (`message_retracted` pre-increments
    /// and starts at `retract:1`; that offset is incidental to it — this is the
    /// convention the truncation and cap pins assert, so it is the one copied
    /// here.) Stamped, because a Resume restarts these counters and an unstamped
    /// `notice:0` would land on its predecessor's row (ADR 0049).
    ///
    /// `notice` is a LEGAL bookkeeping word — and the predicate's safety rests
    /// on that fact: it carries the non-hex characters `o`, `t` and `n`, so a
    /// six-hex incarnation stamp (`types::mint_incarnation`) can never EQUAL it,
    /// which is what lets `is_bookkeeping_message_id` scan the id's
    /// `:`-separated fields for a WORD instead of decoding a position.
    pub fn notice_id(&mut self) -> String {
        let n = self.notice_seq;
        self.notice_seq += 1;
        self.id(&format!("notice:{n}"))
    }
}

/// The machine-readable disposition the truncation notice frame carries
/// (issue #190, durability follow-up).
///
/// The value is the `gen_ai.response.finish_reasons` (OpenTelemetry GenAI)
/// spelling — `"length"` — NOT a serialization of `provider_types::FinishReason`:
/// that enum is `#[serde(rename_all = "snake_case")]` with 4 variants, so
/// `to_value(FinishReason::ToolCalls)` yields `tool_calls`, not the OTel
/// `tool_call`, and only `Length` exists on this path anyway. Hence a NAMED
/// CONSTANT rather than a call into the enum.
///
/// This frame is emitted ONLY from the `FinishReason::Length` path, so the
/// value is a fact about the emitter, not a lookup. A second emitter (another
/// disposition) must introduce its OWN value rather than reuse this constant.
const TRUNCATION_DISPOSITION: &str = "length";

/// The machine-readable disposition the turn-cap notice frame carries (the
/// turn-loop bound).
///
/// **The vocabulary asymmetry with [`TRUNCATION_DISPOSITION`] is deliberate and
/// must not be "unified".** That constant is a TRANSLATION: the engine's own
/// `FinishReason::Length` becomes the OTel GenAI `gen_ai.response.finish_reasons`
/// spelling `"length"`, because a provider stop reason has a standard name and
/// the client reads that name. This one is NOT a translation — it is
/// **byte-identical to the client's own spelling**, `"max_turn_requests"`,
/// because the client invented the word first (its `StopReason` enum already
/// carries a `MaxTurnRequests` variant) and there is NO OTel counterpart for a
/// guard that lives entirely client-side: no provider ever reports it, so no
/// standard vocabulary has a name for it. Writing `"max_turn_requests"` is
/// therefore the one spelling that needs no mapping table on either side.
///
/// Like `TRUNCATION_DISPOSITION`, this frame is emitted from exactly ONE path
/// (the turn-bound settle), so the value is a fact about the emitter, not a
/// lookup. A second emitter (another bound) must introduce its OWN value rather
/// than reuse this constant.
const TURN_CAPPED_DISPOSITION: &str = "max_turn_requests";

/// A one-line `agent_message_chunk` carrying a UNIQUE messageId — for a line
/// that must survive being adjacent to another line. The shared `system` key
/// (the stamped `{stamp}:system`) APPENDS (that is its point), so a second line
/// on it welds — which is why every harness one-liner now mints its own id
/// through `TurnState::notice_id` instead of using it.
fn unique_system_chunk(message_id: &str, text: impl Into<String>) -> Value {
    let text = text.into();
    json!({
        "sessionUpdate": "agent_message_chunk",
        "content": { "type": "text", "text": text },
        "messageId": message_id,
    })
}

/// Is this messageId a harness bookkeeping line rather than model output?
/// The bookkeeping WORDS are `system` (the shared one-liner key), `retract`
/// (a discard line, ADR 0048), `truncate` (the output-cap notice, issue
/// #190 — Decision 5), `cap` (the turn-loop-bound notice) and `notice` (the
/// harness one-liners — a retry start, a retry end, an extension error — which
/// moved onto their own `{stamp}:notice:N` ids for the SAME issue #190 weld).
/// All five are here for ONE reason, stated once: the Subagent capture hands its
/// text to the PARENT as the tool result, so a line the harness wrote about its
/// own turn would otherwise be quoted back as if the child had said it — and
/// `SubagentCapture::observe_sink_frame` both SKIPS the delta and refuses to set
/// `last_message_id` only for an id this predicate answers `true` for, so a word
/// MISSING here is a banner that lands in the parent's tool result. The
/// predicate matches any of them as a
/// `:`-separated word ANYWHERE in the id — deliberately a word-set, not a
/// position: the id
/// `normalize` mints today is `{stamp}:retract:N` /
/// `{stamp}:truncate:N` / `{stamp}:cap:N` / `{stamp}:notice:N` (ADR 0049), and the BARE shape
/// (`system`, `retract:1`)
/// because that is the id shape WITH NO stamp — the test fixtures that
/// hand-write these ids, and `TurnState::default()`, whose EMPTY stamp mints
/// `:system` / `:retract:1` (a "strip a leading 6-hex field, then match" rule
/// would misclassify those). A stamp is SIX HEX CHARS
/// (`types::mint_incarnation`), and no bookkeeping word is spelled from the hex
/// alphabet (`system` carries `s`/`y`/`t`/`m`; `retract` is seven chars and
/// carries `r`/`t`; `truncate` is eight and carries `r`/`u`/`n`; `cap` is three
/// and carries `p`; `notice` is six long — the same length as a stamp, so it is
/// the word the rule must actually be checked against, and `o`/`t`/`i` are
/// outside the hex alphabet), so a stamp can
/// never EQUAL one. `default` is deliberately NOT here: it is the
/// no-id-open fallback over REAL model text, and the subagent capture must
/// still hand it to the parent. Anything that must capture ONLY what the model
/// said — the subagent capture, whose text becomes the PARENT's tool result —
/// asks this instead of re-deciding the convention.
///
/// `system` STAYS in the set even though no arm writes it any more (the four
/// one-liner arms moved to `notice_id`, and `system_chunk` is deleted): rows
/// older Workers wrote are ON DISK, and a peer on an older crate can still send
/// the key. Dropping the word as dead would start accumulating historical
/// one-liners into a Subagent's parent-facing answer. The word list is also
/// enumerated in the DESKTOP repo's
/// `docs/decisions/0049-…` (Consequences) — that ADR lives in the other crate and
/// is NOT edited from here, so the two lists are kept in step by hand.
pub fn is_bookkeeping_message_id(id: &str) -> bool {
    id.split(':').any(|field| {
        field == "system"
            || field == "retract"
            || field == "truncate"
            || field == "cap"
            || field == "notice"
    })
}

/// The transcript title of a compaction's card (issue #90 item 2). Not a real
/// tool: nothing is dispatched under this name, and it is deliberately NOT in
/// `tool_specs()` — it exists only as a display title, so the model can never
/// call it.
pub(crate) const COMPACTION_TOOL: &str = "compaction";

/// Shallow-merge `patch` into `base`: non-null fields of `patch` win.
fn merge_json(base: &mut Value, patch: &Value) {
    if let (Some(base), Some(patch)) = (base.as_object_mut(), patch.as_object()) {
        for (k, v) in patch {
            if !v.is_null() {
                base.insert(k.clone(), v.clone());
            }
        }
    }
}

/// Map one pi event onto the FROZEN `session-update` JSON the frontend
/// consumes (the ACP-era envelope shapes — `agent_message_chunk` /
/// `agent_thought_chunk` / `tool_call` / `tool_call_update` /
/// `session_info_update` / `config_option_update`). A pure function (no
/// I/O): the driver feeds it the event + the session's `TurnState` and
/// emits / persists the frames it returns. `pub(crate)` so the native
/// `AgentLoop` (Task 6) runs its `RpcEvent`s through the SAME pipeline
/// (the frontend is unchanged — the FROZEN frames are identical).
///
/// No-frame events are bookkeeping (`agent_start` / `agent_end` /
/// `turn_start` / `turn_end` / `queue_update` / `entry_appended` /
/// `bash_execution_update` / `message_end` / `text_end` / `thinking_end` —
/// the delta stream already delivered the content, and the authoritative
/// `message_end` text is NOT re-emitted) or the turn's resolution signal
/// (`agent_settled` — the driver resolves the pending turn, not a frame).
/// `pub`, not `pub(crate)` (T5/S5b, Step A.3 — the same widening S5a applied to
/// `permission::permission_options`): a package boundary erases `pub(crate)`, and
/// the relocated `src-tauri/tests/normalize_display_db.rs` drives the whole
/// `normalize` → `compute_display_rows` → `persist_display` pipeline against a
/// real `Db`. Same for [`compute_display_rows`] and [`ThoughtState`].
pub fn normalize(e: &RpcEvent, st: &mut TurnState) -> Vec<Value> {
    match e {
        // `message_start` carries ANY `AgentMessage` (user / assistant /
        // toolResult): advance the counter ONLY for `assistant` messages
        // (a role-blind counter would number the first assistant chunk
        // `m2` and make the `get_messages` replay numbering irreproducible).
        RpcEvent::message_start { message } => {
            if message.get("role").and_then(Value::as_str) == Some("assistant") {
                st.msg_counter += 1;
                st.current_message_id = Some(st.id(&format!("m{}", st.msg_counter)));
            }
            Vec::new()
        }
        RpcEvent::message_update {
            assistant_message_event: ev,
            ..
        } => {
            // LAZY on purpose (ADR 0049's id stamp makes the fallback a
            // `format!`): this arm runs for EVERY streamed token, and the
            // `default` id is built ONLY when no assistant `message_start` has
            // opened a message yet — hoisting it above the `match` would pay
            // one allocation per token for the id of that one edge case.
            let mid = match st.current_message_id.clone() {
                Some(id) => id,
                None => st.id("default"),
            };
            match ev.get("type").and_then(Value::as_str) {
                Some("text_delta") => vec![json!({
                    "sessionUpdate": "agent_message_chunk",
                    "content": { "type": "text", "text": ev.get("delta") },
                    "messageId": mid,
                })],
                Some("thinking_delta") => vec![json!({
                    "sessionUpdate": "agent_thought_chunk",
                    "content": { "type": "text", "text": ev.get("delta") },
                    "messageId": mid,
                })],
                // The `*_end` / `*_start` frames carry the authoritative
                // (already streamed) content — no frame (re-emitting would
                // double the text).
                Some("text_start")
                | Some("text_end")
                | Some("thinking_start")
                | Some("thinking_end") => Vec::new(),
                // ANNOUNCE only when the name is known (a non-empty
                // `toolName` — the OpenAI-compatible streaming delivers
                // `function.name` in a LATER delta, so `toolcall_start`
                // often carries `""`). An empty / missing name (or an
                // empty `id`) defers the announcement to `toolcall_end`
                // (where the name is known) — announcing now would make
                // the frontend display the `toolCallId` (e.g.
                // `chatcmpl-tool-…`) instead of the tool name.
                Some("toolcall_start") => {
                    let Some(id) = ev
                        .get("id")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                    else {
                        return Vec::new();
                    };
                    let Some(name) = ev
                        .get("toolName")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                    else {
                        return Vec::new();
                    };
                    st.announced_tool_calls.insert(id.to_string());
                    // The ANNOUNCE stamp: the frame's `tool_started_at` and this
                    // map's value are ONE `now_ms()` reading (bound, not written
                    // through `st`), so they cannot drift. An UNCONDITIONAL
                    // `insert`, never `.entry(..).or_insert(..)`: `or_insert` is
                    // the natural idiom here and it is wrong — it would keep the
                    // FIRST attempt's instant for an id an abandoned attempt
                    // already announced, pinning a start from a call that never
                    // ran.
                    let started_at = now_ms();
                    st.tool_started_at.insert(id.to_string(), started_at);
                    vec![json!({
                        "sessionUpdate": "tool_call",
                        "toolCallId": id,
                        "title": name,
                        "status": "in_progress",
                        "rawInput": {},
                        "tool_started_at": started_at,
                    })]
                }
                // Accumulate the partial-args JSON fragments. For an
                // ANNOUNCED id a complete object is sent as `rawInput`; the
                // incomplete-fragment emit was retired (Finding 8) — a
                // fragment that never completes produces no frame; only the
                // completed `rawInput` is emitted. For an UNANNOUNCED id the
                // delta is BUFFER ONLY — no frame:
                // a `tool_call_update` for an id the frontend never saw
                // would create a message with `title = toolCallId` (e.g.
                // `chatcmpl-tool-…`); the announcement comes from
                // `toolcall_end` (or `tool_execution_start`).
                Some("toolcall_delta") => {
                    let Some(id) = ev.get("id").and_then(Value::as_str) else {
                        return Vec::new();
                    };
                    let delta = ev.get("delta").and_then(Value::as_str).unwrap_or_default();
                    st.toolcall_args
                        .entry(id.to_string())
                        .or_default()
                        .push_str(delta);
                    if !st.announced_tool_calls.contains(id) {
                        return Vec::new();
                    }
                    let acc = st.toolcall_args.get(id).unwrap();
                    match serde_json::from_str::<Value>(acc) {
                        Ok(v) => vec![json!({
                            "sessionUpdate": "tool_call_update",
                            "toolCallId": id,
                            "rawInput": v,
                        })],
                        Err(_) => Vec::new(),
                    }
                }
                // The full `arguments` object (the wire `toolCall` field —
                // `{id, name, arguments}`); clear the partial-args buffer.
                // If the id was ALREADY announced (a `toolcall_start` with a
                // name), this is an update. Otherwise (the NATIVE-HARNESS
                // turn — no `toolcall_start` at all — or a
                // `toolcall_start` with an empty name) THIS is the
                // announcement: a `tool_call` frame with the real `title`
                // (NOT a `tool_call_update`, which has no `title`, so the
                // frontend would fall back to displaying the `toolCallId`,
                // e.g. `chatcmpl-tool-…`). A name that never arrived keeps
                // the legacy update (the degenerate case, no worse than
                // before).
                Some("toolcall_end") => {
                    let Some(tc) = ev.get("toolCall") else {
                        return Vec::new();
                    };
                    let Some(id) = tc
                        .get("id")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                    else {
                        return Vec::new();
                    };
                    st.toolcall_args.remove(id);
                    let Some(name) = tc
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                    else {
                        return vec![json!({
                            "sessionUpdate": "tool_call_update",
                            "toolCallId": id,
                            "rawInput": tc.get("arguments"),
                            "status": "in_progress",
                        })];
                    };
                    if st.announced_tool_calls.contains(id) {
                        vec![json!({
                            "sessionUpdate": "tool_call_update",
                            "toolCallId": id,
                            "rawInput": tc.get("arguments"),
                            "status": "in_progress",
                        })]
                    } else {
                        st.announced_tool_calls.insert(id.to_string());
                        // Bound, not written through `st`: `id` is MOVED into
                        // the frame below, so `st` is unreadable after it. An
                        // unconditional `insert` (see site 1 for why
                        // `or_insert` is wrong here).
                        let started_at = now_ms();
                        st.tool_started_at.insert(id.to_string(), started_at);
                        vec![json!({
                            "sessionUpdate": "tool_call",
                            "toolCallId": id,
                            "title": name,
                            "status": "in_progress",
                            "rawInput": tc.get("arguments"),
                            "tool_started_at": started_at,
                        })]
                    }
                }
                _ => Vec::new(),
            }
        }
        // The native `tool_execution_start` CARRIES the tool name + args
        // (the provider already accumulated them). If the id was ALREADY
        // announced (a `toolcall_start` with a name, or `toolcall_end` —
        // the native-harness turn), this is an UPDATE: the frontend applies
        // `title` / `rawInput` / `status` in place (a second `tool_call`
        // frame would APPEND a duplicate row). If it was NOT announced (no
        // `toolcall_*` frames at all — the defensive fallback), THIS is the
        // announcement: a `tool_call` frame with the real `title` (NOT just
        // a `tool_call_update`, which has no `title`, so the frontend would
        // fall back to displaying the `toolCallId`, e.g. `chatcmpl-tool-…`).
        RpcEvent::tool_execution_start {
            tool_call_id,
            tool_name,
            args,
        } => {
            if st.announced_tool_calls.contains(tool_call_id) {
                // A `null` `title` is a no-op for the frontend (`update.title
                // ?? prev.title` keeps the existing title) — never overwrite
                // a good title with an empty one.
                let title = if tool_name.is_empty() {
                    Value::Null
                } else {
                    Value::String(tool_name.clone())
                };
                vec![json!({
                    "sessionUpdate": "tool_call_update",
                    "toolCallId": tool_call_id,
                    "title": title,
                    "rawInput": args,
                    "status": "in_progress",
                })]
            } else {
                st.announced_tool_calls.insert(tool_call_id.clone());
                // Bound, not written through `st`: `tool_call_id` is MOVED into
                // the frame below. An unconditional `insert` — see site 1.
                let started_at = now_ms();
                st.tool_started_at.insert(tool_call_id.clone(), started_at);
                vec![json!({
                    "sessionUpdate": "tool_call",
                    "toolCallId": tool_call_id,
                    "title": tool_name,
                    "status": "in_progress",
                    "rawInput": args,
                    "tool_started_at": started_at,
                })]
            }
        }
        // `rawOutput` is the tool's result (the RPC `AgentToolResult`): a live
        // partial while the tool runs, final on `tool_execution_end`. It is
        // consumed by the frontend (the `tool-call` `Message` carries it) AND
        // persisted into the tool-call row via `merge_json` (so a resume
        // restores the summary + output).
        RpcEvent::tool_execution_update {
            tool_call_id,
            partial_result,
            ..
        } => vec![json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": tool_call_id,
            "rawOutput": partial_result,
        })],
        RpcEvent::tool_execution_end {
            tool_call_id,
            result,
            is_error,
            ..
        } => vec![json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": tool_call_id,
            "status": if *is_error { "failed" } else { "completed" },
            "rawOutput": result,
        })],
        RpcEvent::session_info_changed { name } => vec![json!({
            "sessionUpdate": "session_info_update",
            "title": name,
        })],
        // (issue #90 item 2) A compaction renders as a TOOL CARD, like `bash`
        // and the rest, because that is the transcript's existing shape for
        // "something ran, here is what it produced" — and what a compaction
        // produces (the summary) was previously shown NOWHERE: it lived only in
        // the `native_messages` `System` row the model is replayed, and the
        // transcript's only trace was the one-liner.
        //
        // So the two `system_chunk` one-liners are GONE, replaced by the
        // announce/settle pair a `ToolCallCard` renders. Removing them also
        // removes the weld they were engineered to dodge: every `system_chunk`
        // shares `{stamp}:system` and the frontend APPENDS same-`messageId`
        // chunks with no separator, so a session that compacts repeatedly reads
        // as one bubble — measured in a real database:
        // `Compacting context…Compaction finishedCompacting context…Compaction
        // finishedCompaction failed: …`. Each compaction now gets its own card.
        //
        // The `compaction_update` STATE frame SURVIVES both events: the
        // indicator, `composerLocked` and the Esc-to-cancel gate read that, and
        // it is session state rather than transcript content (it persists no
        // display row).
        RpcEvent::compaction_start { reason } => {
            st.compaction_seq += 1;
            // Its OWN id per compaction (a long session compacts many times; one
            // id per session would merge every card into one). Stamped like every
            // other id this state mints (ADR 0049), and shaped so no provider
            // `toolCallId` (`call_…`, `chatcmpl-tool-…`) can ever collide with it.
            let id = st.id(&format!("compact:{}", st.compaction_seq));
            st.open_compaction_id = Some(id.clone());
            st.announced_tool_calls.insert(id.clone());
            // Stamped like the other three announce sites so the invariant is
            // "EVERY `tool_call` frame carries `tool_started_at`", with no
            // exception to remember. Its CONSUMER IS NIL TODAY: the compaction
            // card renders through `ToolCallCard`, not `WorkingGroupCard`, and
            // gets no duration display.
            let started_at = now_ms();
            st.tool_started_at.insert(id.clone(), started_at);
            vec![
                json!({
                    "sessionUpdate": "tool_call",
                    "toolCallId": id,
                    "title": COMPACTION_TOOL,
                    "status": "in_progress",
                    // The trigger, as the card's summary line: which of
                    // `manual` / `threshold` / `overflow` opened this card is
                    // information the one-liner never carried.
                    "rawInput": { "reason": reason },
                    "tool_started_at": started_at,
                }),
                json!({
                    "sessionUpdate": "compaction_update",
                    "active": true,
                    "reason": reason,
                }),
            ]
        }
        // The settle lands on the announced card when the pair is intact. A
        // `compaction_end` whose announcement was never seen (a resume, or a
        // Worker that started mid-compaction) still settles SOMETHING:
        // `compute_display_rows` and the reducer both treat an unknown id as a
        // new card, so the outcome is never silently dropped.
        RpcEvent::compaction_end {
            reason,
            result,
            aborted,
            error_message,
            ..
        } => {
            let id = st.open_compaction_id.take().unwrap_or_else(|| {
                // No announcement was seen (a resume, or a Worker that started
                // mid-compaction). Still a UNIQUE id — reusing one bare key for
                // every orphan settle would merge unrelated compactions into one
                // card, the very defect the per-compaction id exists to avoid.
                st.compaction_seq += 1;
                st.id(&format!("compact:{}", st.compaction_seq))
            });
            // `failed` on any error, exactly as a real tool settles; the reason
            // goes where `failureText` reads first (`details.error`), so the
            // header's Failed chip carries the actionable line ADR 0045 composes.
            let raw_output = match error_message {
                Some(m) => json!({
                    "content": [{ "type": "text", "text": m }],
                    "details": { "error": m },
                }),
                None => match result {
                    // pi's `CompactionResult.summary`, in the `AgentToolResult`
                    // shape `normalizeToolOutput` joins.
                    Some(r) => json!({
                        "content": [
                            { "type": "text", "text": r.get("summary").and_then(Value::as_str).unwrap_or_default() }
                        ]
                    }),
                    // `Skipped` — nothing old enough to summarize. Nothing
                    // failed, so it settles `completed`; an EMPTY body would
                    // render as "(no output)", which reads as a tool that ran
                    // and printed nothing rather than "there was nothing to do".
                    None => json!({
                        "content": [{
                            "type": "text",
                            "text": "Nothing old enough to summarize — the transcript is unchanged."
                        }]
                    }),
                },
            };
            vec![
                json!({
                    "sessionUpdate": "tool_call_update",
                    "toolCallId": id,
                    "status": if *aborted || error_message.is_some() { "failed" } else { "completed" },
                    "rawOutput": raw_output,
                }),
                json!({
                    "sessionUpdate": "compaction_update",
                    "active": false,
                    "reason": reason,
                }),
            ]
        }
        // (ADR 0048) An Abandoned attempt's reply is retracted. The id is the one
        // the harness is ON — the retried call REUSES it (`message_start` fires
        // once per assistant message), which is precisely why the discard is a
        // protocol event and not something the reader may infer. Then the line
        // says so, on its own id: reusing the shared `system` key would weld it
        // onto the "Retrying (attempt 1/3…)" line this path emits immediately
        // before.
        RpcEvent::message_retracted => {
            // The SAME lazy form as the `message_update` arm (symmetry, not a
            // hot path — this runs once per discarded attempt).
            let mid = match st.current_message_id.clone() {
                Some(id) => id,
                None => st.id("default"),
            };
            st.retract_seq += 1;
            vec![
                json!({ "sessionUpdate": "message_retracted", "messageId": mid }),
                unique_system_chunk(
                    &st.id(&format!("retract:{}", st.retract_seq)),
                    "Discarded an incomplete reply",
                ),
            ]
        }
        // (issue #190, Decision 3) The turn's reply was cut off by the
        // provider's output cap. The notice is a line of its own on a UNIQUE id,
        // NOT a `system_chunk`: the shared `{stamp}:system` key APPENDS, so a
        // truncation that follows the retry one-liner (or another truncation)
        // welds into one bubble and reads as nonsense (Decision 4). It is
        // deliberately not a field on `turn_end` either — `turn_end.message` is
        // `Value::Null` at every settle site and read by nobody, so an untyped
        // `Value` no consumer reads is invisible in review. The frame is built
        // HERE rather than through `unique_system_chunk` because that helper is
        // shared with the Retraction line, which must NOT gain the disposition
        // key (no parameter was added to it).
        RpcEvent::turn_truncated => vec![json!({
            "sessionUpdate": "agent_message_chunk",
            "content": { "type": "text", "text": "Response was truncated before completion" },
            "messageId": st.truncate_id(),
            "disposition": TRUNCATION_DISPOSITION,
        })],
        // (the turn-loop bound) The agent stopped its own turn at the round /
        // identical-refusal ceiling. The SAME shape as the truncation notice
        // immediately above, for the SAME reasons: a line of its own on a UNIQUE
        // id (the shared `{stamp}:system` key APPENDS, so a cap notice that
        // follows a retry one-liner or a second cap welds into one bubble), and
        // NOT via `unique_system_chunk` — that helper is shared with the
        // Retraction line, which must not gain a disposition key. The frame is
        // built by hand here, exactly as `turn_truncated`'s arm is.
        //
        // This arm is the easy way to ship the feature wrong: the match below
        // ends in `_ => Vec::new()`, so OMITTING it compiles clean, emits
        // nothing, and the disposition never reaches a row — no other test in
        // the engine notices. `a_capped_turn_emits_one_line_on_its_own_message_id`
        // is the pin that reddens on it.
        RpcEvent::turn_capped => vec![json!({
            "sessionUpdate": "agent_message_chunk",
            "content": { "type": "text", "text": "The turn was stopped by the agent's own turn limit before it finished." },
            "messageId": st.cap_id(),
            "disposition": TURN_CAPPED_DISPOSITION,
        })],
        // Error settle paths already emit their specific user-facing notice
        // (`compaction_end`, `auto_retry_end`, etc.); `turn_failed` carries
        // only the stop-reason disposition for the desktop router.
        RpcEvent::turn_failed => Vec::new(),
        // (issue #190, the weld) Every harness one-liner is on its OWN id
        // (`{stamp}:notice:N`), NOT on the shared `{stamp}:system` key: a
        // same-`messageId` `agent_message_chunk` is APPENDED by the desktop
        // reducer with no separator, so consecutive one-liners read as one
        // sentence (measured on a real database: 103 of 104 `:system` rows
        // carried two or more welded lines). ONE counter across all four arms
        // (`notice_id`), because the pair that welds — `Retrying (attempt N/M…)`
        // then `Retry failed` — comes from two of them. Frame COUNT unchanged:
        // one frame per event, as before.
        RpcEvent::auto_retry_start {
            attempt,
            max_attempts,
            ..
        } => vec![unique_system_chunk(
            &st.notice_id(),
            format!("Retrying (attempt {attempt}/{max_attempts}…)"),
        )],
        RpcEvent::auto_retry_end { success, .. } => {
            vec![if *success {
                unique_system_chunk(&st.notice_id(), "Retry succeeded")
            } else {
                unique_system_chunk(&st.notice_id(), "Retry failed")
            }]
        }
        RpcEvent::extension_error { error, .. } => {
            vec![unique_system_chunk(
                &st.notice_id(),
                format!("Extension error: {error}"),
            )]
        }
        // Bookkeeping (no frame): the turn's resolution signal
        // (`agent_settled` — the driver resolves the pending turn), the
        // turn / message boundaries, the queue / entry / bash bookkeeping,
        // and unknown event types (permissive — debug-logged by the
        // reader, never an error).
        _ => Vec::new(),
    }
}

/// (the `list_sessions` path — NOT `load_history`, which returns raw
/// `MessageRow`s and never touches `capabilities_json`): an envelope that
/// (a) fails to parse as JSON, or (b) parses but lacks the `loadSession`
/// key (a pre-swap ACP row) is normalized to `loadSession: false` — so a
/// legacy row shows NO Resume button (the history-only banner is a
/// FRONTEND-side decision driven by `capabilities.loadSession`; there is no
/// error-kind matching in the frontend, so the normalized capabilities are
/// the honest path).
pub fn normalize_capabilities(raw: &str) -> Value {
    let v: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(_) => return json!({ "loadSession": false }),
    };
    if v.get("loadSession").is_some() {
        v
    } else {
        json!({ "loadSession": false })
    }
}

/// Compute the display `messages` rows for one `session-update` (the
/// FROZEN JSON shapes the normalizer emits) — the PURE row-computation
/// half of the ACP-era persistence (the write half is
/// `Store::persist_display` — ADR 0025: the `SqliteStore` writes them via
/// `db.record_message`, the `IpcStore` frames them, the `NoopStore`
/// ignores them).
///
/// The persistence semantics are the ACP-era ones, unchanged: upsert keys
/// (`(session_id, kind, message_key)`), agent-text accumulation per
/// `messageId`, thought segmentation (`{messageId}#{segment}` boundaries),
/// tool-call `merge_json` shallow-merge. (The ACP `content:
/// ToolCallContent[]` diff channel has no RPC input in Phase 1 — pi's tool
/// results carry no diff-structured content — so the `has_diff` branch is
/// gone with the crate types). `pub(crate)` so the native `AgentLoop`
/// (Task 6) computes through the SAME function.
///
/// Returns 0 or more rows (the `_` arm — an update kind without a display
/// row — yields none, and a Retraction returns one row per row it erases).
/// `created_at` is the current time (the write half's
/// `now_ms` stamp — the `SqliteStore`'s `db.record_message` re-stamps it
/// at write time; the `IpcStore` frames it for the Supervisor's writer).
pub fn compute_display_rows(
    update: &Value,
    agent_text_acc: &StdMutex<HashMap<String, String>>,
    tool_call_state: &StdMutex<HashMap<String, Value>>,
    thought_state: &StdMutex<ThoughtState>,
) -> Vec<DisplayRow> {
    let kind = update.get("sessionUpdate").and_then(Value::as_str);
    match kind {
        Some("agent_thought_chunk") => {
            let Some(text) = update
                .get("content")
                .and_then(|c| c.get("text"))
                .and_then(Value::as_str)
            else {
                return Vec::new();
            };
            if text.is_empty() {
                return Vec::new();
            }
            let key = update
                .get("messageId")
                .and_then(Value::as_str)
                .unwrap_or("default")
                .to_string();
            let mut state = thought_state.lock().expect("thought state poisoned");
            if state.open_key.as_deref() != Some(key.as_str()) {
                // New thinking segment: a new messageId, or an intervening
                // segmenting update (see the rule above) cleared `open_key`.
                state.next += 1;
                // (Read before the entry's mutable borrow of `state`.)
                let segment = state.next;
                state.segments.entry(key.clone()).or_default().push(segment);
                state.open_key = Some(key);
                state.current = String::new();
            }
            state.current.push_str(text);
            let row_key = format!("{}#{}", state.open_key.as_ref().unwrap(), state.next);
            let payload = json!({ "text": state.current });
            vec![DisplayRow {
                kind: "agent-thought".to_string(),
                message_key: row_key,
                payload_json: payload,
                created_at: now_ms(),
            }]
        }
        Some("agent_message_chunk") => {
            let Some(text) = update
                .get("content")
                .and_then(|c| c.get("text"))
                .and_then(Value::as_str)
            else {
                return Vec::new();
            };
            if text.is_empty() {
                return Vec::new();
            }
            thought_state
                .lock()
                .expect("thought state poisoned")
                .open_key = None;
            let key = update
                .get("messageId")
                .and_then(Value::as_str)
                .unwrap_or("default")
                .to_string();
            let mut acc = agent_text_acc
                .lock()
                .expect("agent-text accumulator poisoned");
            let entry = acc.entry(key.clone()).or_default();
            entry.push_str(text);
            let mut payload = json!({ "text": entry });
            // (issue #190, durability follow-up) Forward a frame's machine-readable
            // disposition into the row, so a client can hydrate the disposition from
            // disk (the desktop's in-memory `stopReasons` map dies on restart).
            // CONDITIONAL by requirement: every other `agent_message_chunk` payload
            // must stay byte-identical to before (`{"text":"Hello"}` is pinned as a
            // byte string by `the_memory_store_is_not_a_noop_store`), so an
            // unconditional write would redden the existing pins.
            if let Some(d) = update.get("disposition") {
                payload["disposition"] = d.clone();
            }
            vec![DisplayRow {
                kind: "agent-text".to_string(),
                message_key: key,
                payload_json: payload,
                created_at: now_ms(),
            }]
        }
        // (ADR 0048) An Abandoned attempt's reply is erased. The display store has
        // no DELETE, so the rows are OVERWRITTEN with empty text and the reader
        // hydrates an empty row as nothing; the accumulators go with the rows,
        // because the retried call REUSES this message id.
        Some("message_retracted") => {
            let Some(id) = update.get("messageId").and_then(Value::as_str) else {
                return Vec::new();
            };
            let mut rows = Vec::new();
            let streamed_text = {
                let mut acc = agent_text_acc
                    .lock()
                    .expect("agent-text accumulator poisoned");
                acc.remove(id).map(|t| !t.is_empty()).unwrap_or(false)
            };
            if streamed_text {
                rows.push(DisplayRow {
                    kind: "agent-text".to_string(),
                    message_key: id.to_string(),
                    payload_json: json!({ "text": "" }),
                    created_at: now_ms(),
                });
            }
            let segments = {
                let mut state = thought_state.lock().expect("thought state poisoned");
                // The abandoned message's thoughts are CLOSED: the retry opens a
                // FRESH segment (a new row key) rather than continuing text that was
                // just discarded.
                state.open_key = None;
                state.current = String::new();
                state.segments.remove(id)
            };
            if let Some(used) = segments {
                rows.extend(used.into_iter().map(|n| DisplayRow {
                    kind: "agent-thought".to_string(),
                    message_key: format!("{id}#{n}"),
                    payload_json: json!({ "text": "" }),
                    created_at: now_ms(),
                }));
            }
            rows
        }
        Some("tool_call") => {
            let Some(key) = update
                .get("toolCallId")
                .and_then(Value::as_str)
                .map(str::to_string)
            else {
                return Vec::new();
            };
            thought_state
                .lock()
                .expect("thought state poisoned")
                .open_key = None;
            let mut state = tool_call_state.lock().expect("tool-call state poisoned");
            state.insert(key.clone(), update.clone());
            vec![DisplayRow {
                kind: "tool-call".to_string(),
                payload_json: state[&key].clone(),
                message_key: key,
                created_at: now_ms(),
            }]
        }
        Some("tool_call_update") => {
            let Some(key) = update
                .get("toolCallId")
                .and_then(Value::as_str)
                .map(str::to_string)
            else {
                return Vec::new();
            };
            let mut state = tool_call_state.lock().expect("tool-call state poisoned");
            let is_new = !state.contains_key(&key);
            let entry = state
                .entry(key.clone())
                .or_insert_with(|| Value::Object(Default::default()));
            merge_json(entry, update);
            let payload = entry.clone();
            drop(state);
            // A first-seen tool-call update segments the thought stream
            // (the same rule as the ACP `has_diff` branch — a new tool
            // result interrupts the run).
            if is_new {
                thought_state
                    .lock()
                    .expect("thought state poisoned")
                    .open_key = None;
            }
            vec![DisplayRow {
                kind: "tool-call".to_string(),
                message_key: key,
                payload_json: payload,
                created_at: now_ms(),
            }]
        }
        _ => Vec::new(),
    }
}

// (T5/S4, Step B-bis) The second private clock is GONE. This was a `pub(crate)`
// byte-identical copy of `storage/db.rs`'s private `now_ms()`; both now name the
// ONE definition in `fulcrum_harness::clock`, so the `DisplayRow::created_at` stamped
// here and the `created_at` the store writes for the same row cannot drift — the
// "hidden second clock source" the Step B-bis ruling names as the failure mode of
// leaving the duplicate in place.
//
// A re-export rather than a call through `Arc<dyn FulcrumPersistence>` because
// THIS file has no store in scope at the stamp sites — it builds `DisplayRow`s and
// hands them to the caller, which is the whole reason `normalize` needs a clock at
// all. When `normalize` moves to the crate in S5 the trait method is there for it
// to prefer if the call sites change; the point B-bis actually enforces is that
// there is exactly ONE body, and there is.
pub use crate::clock::now_ms;

// (T5/S5b) This module's `temp_db` fixture and THREE of its tests moved to
// `src-tauri/tests/normalize_display_db.rs`. They relocated rather than
// re-pointing at `crate::test_support::MemoryStore` because all three assert the
// `UNIQUE(session_id, kind, message_key)` UPSERT collapse — a row COUNT read back
// out of `messages` — and the double records every `persist_display` call and
// collapses nothing, deliberately. What the remaining ~21 tests here assert is
// which rows the pipeline handed the seam, and the double answers that exactly.
// The three `pub` widenings above (`normalize`, `compute_display_rows`,
// `ThoughtState`) exist so the relocated file can drive the same code; Step A.3.

#[cfg(test)]
mod normalize_tests {
    use serde_json::json;

    use super::{is_bookkeeping_message_id, normalize, TurnState, COMPACTION_TOOL};
    use crate::events::RpcEvent;

    fn ev(v: serde_json::Value) -> RpcEvent {
        serde_json::from_value(v).expect("event should parse")
    }

    /// The `messageId` role rule: a USER `message_start` does NOT advance
    /// the counter; the following ASSISTANT `message_start` numbers the
    /// first assistant chunk `m1` (a role-blind counter would make it
    /// `m2` and break the replay numbering).
    #[test]
    fn message_id_advances_only_for_assistant_messages() {
        let mut st = TurnState::stamped("t");
        let user = ev(json!({
            "type": "message_start",
            "message": { "role": "user", "content": [{ "type": "text", "text": "hi" }] },
        }));
        assert!(normalize(&user, &mut st).is_empty());
        assert_eq!(
            st.msg_counter, 0,
            "a user message_start must NOT advance the counter"
        );
        assert!(st.current_message_id.is_none());

        let assistant = ev(json!({
            "type": "message_start",
            "message": { "role": "assistant", "content": [] },
        }));
        assert!(normalize(&assistant, &mut st).is_empty());
        assert_eq!(st.msg_counter, 1);
        assert_eq!(st.current_message_id.as_deref(), Some("t:m1"));

        let delta = ev(json!({
            "type": "message_update",
            "usage": null,
            "assistantMessageEvent": { "type": "text_delta", "contentIndex": 0, "delta": "Hel" },
        }));
        let frames = normalize(&delta, &mut st);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0]["sessionUpdate"], "agent_message_chunk");
        assert_eq!(
            frames[0]["messageId"], "t:m1",
            "the first assistant chunk keys the stamped m1"
        );
        assert_eq!(frames[0]["content"]["text"], "Hel");
    }

    /// A second assistant message advances the counter to `m2`; the
    /// `*_end` / `*_start` frames carry NO frame (the delta stream already
    /// delivered the content — re-emitting would double the text).
    #[test]
    fn end_and_start_frames_emit_nothing() {
        let mut st = TurnState::stamped("t");
        let _ = normalize(
            &ev(json!({ "type": "message_start", "message": { "role": "assistant" } })),
            &mut st,
        );
        let _ = normalize(
            &ev(json!({ "type": "message_start", "message": { "role": "assistant" } })),
            &mut st,
        );
        assert_eq!(st.current_message_id.as_deref(), Some("t:m2"));

        for t in ["text_end", "thinking_end", "text_start", "thinking_start"] {
            let frames = normalize(
                &ev(json!({
                    "type": "message_update",
                    "usage": null,
                    "assistantMessageEvent": { "type": t, "contentIndex": 0, "content": "x", "delta": "x" },
                })),
                &mut st,
            );
            assert!(frames.is_empty(), "{t} must emit no frame");
        }
    }

    /// `thinking_delta` → `agent_thought_chunk` (the same `messageId` keying
    /// as text deltas).
    #[test]
    fn thinking_delta_maps_to_agent_thought_chunk() {
        let mut st = TurnState::stamped("t");
        let _ = normalize(
            &ev(json!({ "type": "message_start", "message": { "role": "assistant" } })),
            &mut st,
        );
        let frames = normalize(
            &ev(json!({
                "type": "message_update",
                "usage": null,
                "assistantMessageEvent": { "type": "thinking_delta", "contentIndex": 0, "delta": "hmm" },
            })),
            &mut st,
        );
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0]["sessionUpdate"], "agent_thought_chunk");
        assert_eq!(frames[0]["content"]["text"], "hmm");
        assert_eq!(frames[0]["messageId"], "t:m1");
    }

    /// The tool-call frame sequence: `toolcall_start` → `tool_call` (empty
    /// `rawInput`), `toolcall_delta` → `tool_call_update` (`rawInput` once
    /// the accumulated string parses as JSON; an incomplete fragment emits
    /// nothing — retired per Finding 8), `toolcall_end` → `tool_call_update`
    /// with the full `arguments` object + the buffer cleared.
    #[test]
    fn toolcall_frames_accumulate_args() {
        let mut st = TurnState::default();
        let _ = normalize(
            &ev(json!({ "type": "message_start", "message": { "role": "assistant" } })),
            &mut st,
        );

        let start = normalize(
            &ev(json!({
                "type": "message_update",
                "usage": null,
                "assistantMessageEvent": { "type": "toolcall_start", "contentIndex": 0, "id": "tc1", "toolName": "bash" },
            })),
            &mut st,
        );
        assert_eq!(start[0]["sessionUpdate"], "tool_call");
        assert_eq!(start[0]["toolCallId"], "tc1");
        assert_eq!(start[0]["title"], "bash");
        assert_eq!(start[0]["rawInput"], json!({}));

        // An incomplete JSON fragment emits NO frame (the incomplete-fragment
        // emit arm was retired — Finding 8; the buffer still accumulates so
        // the completed delta below emits `rawInput`).
        let partial = normalize(
            &ev(json!({
                "type": "message_update",
                "usage": null,
                "assistantMessageEvent": { "type": "toolcall_delta", "contentIndex": 0, "id": "tc1", "delta": "{\"cmd\":" },
            })),
            &mut st,
        );
        assert!(
            partial.is_empty(),
            "the incomplete fragment emits no frame (Finding 8)"
        );

        // The fragment completes → `rawInput` (the accumulated string
        // parses as JSON).
        let done = normalize(
            &ev(json!({
                "type": "message_update",
                "usage": null,
                "assistantMessageEvent": { "type": "toolcall_delta", "contentIndex": 0, "id": "tc1", "delta": "\"ls\"}" },
            })),
            &mut st,
        );
        assert_eq!(done[0]["rawInput"], json!({ "cmd": "ls" }));

        // `toolcall_end` → the full `arguments` object + the buffer
        // cleared (a later delta for the same id starts fresh).
        let end = normalize(
            &ev(json!({
                "type": "message_update",
                "usage": null,
                "assistantMessageEvent": {
                    "type": "toolcall_end",
                    "toolCall": { "id": "tc1", "name": "bash", "arguments": { "cmd": "ls" } },
                },
            })),
            &mut st,
        );
        assert_eq!(end[0]["rawInput"], json!({ "cmd": "ls" }));
        assert_eq!(end[0]["status"], "in_progress");
        assert!(
            !st.toolcall_args.contains_key("tc1"),
            "the buffer must be cleared"
        );
    }

    /// `tool_execution_*` → `tool_call` (start, with the real `title` +
    /// `rawInput`) / `tool_call_update` (partial `rawOutput` /
    /// completed-or-failed + `rawOutput`).
    #[test]
    fn tool_execution_frames_map_to_updates() {
        let mut st = TurnState::default();
        // `tool_execution_start` CARRIES the tool name + args (the provider
        // already accumulated them), so it maps to a `tool_call` frame (with
        // the real `title` + `rawInput`) — NOT a `tool_call_update` (no
        // `title` → the frontend would display the `toolCallId`, e.g.
        // `chatcmpl-tool-…`, instead of the tool name).
        let start = normalize(
            &ev(
                json!({ "type": "tool_execution_start", "toolCallId": "tc1", "toolName": "bash", "args": { "cmd": "ls" } }),
            ),
            &mut st,
        );
        // The whole-frame pin is RESTRUCTURED rather than extended: the frame now
        // also carries `tool_started_at`, whose value is a `now_ms()` reading, so
        // there is no literal to write. Check the fields this test actually cares
        // about, then the timing key separately.
        assert_eq!(start[0]["sessionUpdate"], "tool_call");
        assert_eq!(start[0]["toolCallId"], "tc1");
        assert_eq!(start[0]["title"], "bash");
        assert_eq!(start[0]["status"], "in_progress");
        assert_eq!(start[0]["rawInput"], json!({ "cmd": "ls" }));
        assert!(
            start[0]["tool_started_at"].is_number(),
            "the announce frame carries the call's START instant, got {}",
            start[0]
        );

        let update = normalize(
            &ev(
                json!({ "type": "tool_execution_update", "toolCallId": "tc1", "toolName": "bash", "args": {}, "partialResult": "out" }),
            ),
            &mut st,
        );
        assert_eq!(update[0]["rawOutput"], "out");

        let end_ok = normalize(
            &ev(
                json!({ "type": "tool_execution_end", "toolCallId": "tc1", "toolName": "bash", "result": "done", "isError": false }),
            ),
            &mut st,
        );
        assert_eq!(end_ok[0]["status"], "completed");
        assert_eq!(end_ok[0]["rawOutput"], "done");

        let end_err = normalize(
            &ev(
                json!({ "type": "tool_execution_end", "toolCallId": "tc1", "toolName": "bash", "result": "boom", "isError": true }),
            ),
            &mut st,
        );
        assert_eq!(end_err[0]["status"], "failed");
    }

    /// The NATIVE-HARNESS flow (no `toolcall_start` at all — the harness
    /// emits `toolcall_delta` + `toolcall_end` only): the FIRST frame for
    /// an id must be a `tool_call` with the real `title` (a
    /// `tool_call_update` for an id the frontend never saw would create a
    /// message with `title = toolCallId`, e.g. `chatcmpl-tool-…`), and
    /// `tool_execution_start` must NOT re-announce (the frontend's
    /// `tool_call` case always APPENDS — a second `tool_call` frame would
    /// duplicate the row).
    #[test]
    fn native_harness_toolcall_end_announces_single_row() {
        let mut st = TurnState::default();
        // `toolcall_delta` (the harness's first frame for the id):
        // buffer only — NO frame.
        for delta in ["{\"cmd\":", "\"ls\"}"] {
            let frames = normalize(
                &ev(json!({
                    "type": "message_update",
                    "usage": null,
                    "assistantMessageEvent": { "type": "toolcall_delta", "id": "chatcmpl-tool-x", "delta": delta },
                })),
                &mut st,
            );
            assert!(
                frames.is_empty(),
                "an unannounced delta must not emit a frame"
            );
        }

        // `toolcall_end` (the name is known here): the ANNOUNCEMENT — a
        // `tool_call` with the real `title` + the full `rawInput`.
        let end = normalize(
            &ev(json!({
                "type": "message_update",
                "usage": null,
                "assistantMessageEvent": {
                    "type": "toolcall_end",
                    "toolCall": { "id": "chatcmpl-tool-x", "name": "bash", "arguments": { "cmd": "ls" } },
                },
            })),
            &mut st,
        );
        assert_eq!(end[0]["sessionUpdate"], "tool_call");
        assert_eq!(end[0]["toolCallId"], "chatcmpl-tool-x");
        assert_eq!(end[0]["title"], "bash");
        assert_eq!(end[0]["status"], "in_progress");
        assert_eq!(end[0]["rawInput"], json!({ "cmd": "ls" }));
        assert!(
            end[0]["tool_started_at"].is_number(),
            "the announce frame carries the call's START instant, got {}",
            end[0]
        );

        // `tool_execution_start` for the ANNOUNCED id: an UPDATE (the
        // frontend applies `title` / `rawInput` / `status` in place), NOT
        // a re-announcement.
        let start = normalize(
            &ev(
                json!({ "type": "tool_execution_start", "toolCallId": "chatcmpl-tool-x", "toolName": "bash", "args": { "cmd": "ls" } }),
            ),
            &mut st,
        );
        assert_eq!(start[0]["sessionUpdate"], "tool_call_update");
        assert_eq!(start[0]["title"], "bash");
        assert_eq!(start[0]["rawInput"], json!({ "cmd": "ls" }));
        assert_eq!(start[0]["status"], "in_progress");

        // `tool_execution_end` completes the single row.
        let done = normalize(
            &ev(
                json!({ "type": "tool_execution_end", "toolCallId": "chatcmpl-tool-x", "toolName": "bash", "result": "done", "isError": false }),
            ),
            &mut st,
        );
        assert_eq!(done[0]["sessionUpdate"], "tool_call_update");
        assert_eq!(done[0]["status"], "completed");
        assert_eq!(done[0]["rawOutput"], "done");
    }

    /// An external-pi `toolcall_start` with an EMPTY `toolName` (the
    /// OpenAI-compatible streaming delivers `function.name` in a LATER
    /// delta) must NOT announce — the announcement is deferred to
    /// `toolcall_end` (where the name is known). A `tool_call` frame with
    /// the empty title would make the frontend display the `toolCallId`
    /// (e.g. `chatcmpl-tool-…`).
    #[test]
    fn empty_toolname_defers_announcement_to_toolcall_end() {
        let mut st = TurnState::default();
        let start = normalize(
            &ev(json!({
                "type": "message_update",
                "usage": null,
                "assistantMessageEvent": { "type": "toolcall_start", "contentIndex": 0, "id": "tc1", "toolName": "" },
            })),
            &mut st,
        );
        assert!(start.is_empty(), "an empty toolName must not announce");

        let delta = normalize(
            &ev(json!({
                "type": "message_update",
                "usage": null,
                "assistantMessageEvent": { "type": "toolcall_delta", "contentIndex": 0, "id": "tc1", "delta": "{\"cmd\":\"ls\"}" },
            })),
            &mut st,
        );
        assert!(delta.is_empty(), "an unannounced id must buffer only");

        let end = normalize(
            &ev(json!({
                "type": "message_update",
                "usage": null,
                "assistantMessageEvent": {
                    "type": "toolcall_end",
                    "toolCall": { "id": "tc1", "name": "bash", "arguments": { "cmd": "ls" } },
                },
            })),
            &mut st,
        );
        assert_eq!(end[0]["sessionUpdate"], "tool_call");
        assert_eq!(end[0]["toolCallId"], "tc1");
        assert_eq!(end[0]["title"], "bash");
        assert_eq!(end[0]["status"], "in_progress");
        assert_eq!(end[0]["rawInput"], json!({ "cmd": "ls" }));
        assert!(
            end[0]["tool_started_at"].is_number(),
            "the announce frame carries the call's START instant, got {}",
            end[0]
        );

        // `tool_execution_start` for the announced id: an update, not a
        // re-announcement (no duplicate row).
        let exec_start = normalize(
            &ev(
                json!({ "type": "tool_execution_start", "toolCallId": "tc1", "toolName": "bash", "args": { "cmd": "ls" } }),
            ),
            &mut st,
        );
        assert_eq!(exec_start[0]["sessionUpdate"], "tool_call_update");
    }

    /// Every ANNOUNCE frame carries the call's own START instant
    /// (`tool_started_at`), and only the announce frame does.
    ///
    /// WHY THIS EXISTS. A tool call's END is already persisted —
    /// `Db::record_message` takes no timestamp argument and stamps its own
    /// `now_ms()` per statement, so a row's `created_at` is its last flush. What
    /// was destroyed was the START: no frame on this wire carried a timing field,
    /// so a consumer holding the announce had no instant to measure from, and the
    /// header's "duration" was a span of arrival stamps. The announce's
    /// `tool_started_at` is the missing end of the pair.
    ///
    /// The second half is the half a future "helpful" change gets wrong: a
    /// `tool_call_update` frame carries NO `tool_started_at`, because the merge
    /// carries it in the ROW (see `the_start_instant_survives_a_later_update`),
    /// not in the frame. Asserting the frame's absence is what stops someone
    /// stamping the settle — which would put a SECOND start on a row that already
    /// has one, and would move the start on every update.
    #[test]
    fn a_tool_call_announce_carries_its_start_instant() {
        let mut st = TurnState::default();
        let frames = normalize(
            &ev(
                json!({ "type": "tool_execution_start", "toolCallId": "tc1", "toolName": "bash", "args": { "cmd": "ls" } }),
            ),
            &mut st,
        );
        assert_eq!(frames.len(), 1, "one announce frame");
        assert_eq!(frames[0]["sessionUpdate"], "tool_call");
        assert!(
            frames[0]["tool_started_at"].is_number(),
            "the announce carries its START instant, got {}",
            frames[0]
        );
        assert!(
            frames[0]["tool_started_at"].as_i64().unwrap_or(0) > 0,
            "the START is a real unix-ms instant, never the epoch's `0` (which would \
             read as a 56-year duration), got {}",
            frames[0]["tool_started_at"]
        );
        assert_eq!(
            st.tool_started_at.get("tc1"),
            frames[0]["tool_started_at"].as_i64().as_ref(),
            "the frame's stamp and the remembered instant are the SAME `now_ms()` reading"
        );

        // The later frame for the SAME id is an UPDATE, and it carries no
        // timing key of its own.
        let later = normalize(
            &ev(
                json!({ "type": "tool_execution_update", "toolCallId": "tc1", "toolName": "bash", "args": {}, "partialResult": "out" }),
            ),
            &mut st,
        );
        assert_eq!(later[0]["sessionUpdate"], "tool_call_update");
        assert!(
            later[0].get("tool_started_at").is_none(),
            "the UPDATE frame carries no start instant — the merge carries it in the \
             ROW, and a second start on the same id would move the start, got {}",
            later[0]
        );
        assert_eq!(
            st.tool_started_at.get("tc1"),
            frames[0]["tool_started_at"].as_i64().as_ref(),
            "a later frame does not move the remembered start"
        );
    }

    /// The bookkeeping one-liners (stable strings for tests) + the
    /// no-frame bookkeeping events (`agent_settled` / `turn_end` / …).
    ///
    /// A compaction event carries TWO frames (issue #90 item 2): the
    /// `ToolCallCard` half of the pair (`tool_call` announce / `tool_call_update`
    /// settle) AND the `compaction_update` STATE frame ("a compaction is
    /// running", with the trigger `reason` — `manual` / `threshold` /
    /// `overflow`), which the renderer's indicator reads and which persists no
    /// display row. The `system_chunk` one-liners these assertions used to pin
    /// are GONE — see the normalize arms for why (the weld).
    #[test]
    fn bookkeeping_events_and_one_liners() {
        let mut st = TurnState::stamped("t");
        let compacting = normalize(
            &ev(json!({ "type": "compaction_start", "reason": "manual" })),
            &mut st,
        );
        assert_eq!(compacting.len(), 2, "the card announce + the state frame");
        assert_eq!(compacting[0]["sessionUpdate"], "tool_call");
        assert_eq!(compacting[0]["title"], COMPACTION_TOOL);
        assert_eq!(
            compacting[0]["toolCallId"], "t:compact:1",
            "the card id is stamped AND unique per compaction (ADR 0049)"
        );
        assert_eq!(
            compacting[1],
            json!({ "sessionUpdate": "compaction_update", "active": true, "reason": "manual" }),
            "the state frame carries the trigger reason"
        );

        let done = normalize(
            &ev(
                json!({ "type": "compaction_end", "reason": "manual", "aborted": false, "willRetry": false }),
            ),
            &mut st,
        );
        assert_eq!(done.len(), 2, "the card settle + the state frame");
        assert_eq!(done[0]["sessionUpdate"], "tool_call_update");
        assert_eq!(
            done[0]["toolCallId"], "t:compact:1",
            "the settle lands on the announced card"
        );
        assert_eq!(
            done[1],
            json!({ "sessionUpdate": "compaction_update", "active": false, "reason": "manual" }),
            "the state frame closes the indicator, with the same reason"
        );

        // A SECOND compaction of the same turn opens its OWN card — the defect
        // the counter exists for (one shared id would merge every card, which is
        // what the shared `system` key did to the one-liners).
        let second = st.id(&format!("compact:{}", st.compaction_seq + 1));
        normalize(
            &ev(json!({ "type": "compaction_start", "reason": "threshold" })),
            &mut st,
        );
        assert_eq!(
            st.open_compaction_id.as_deref(),
            Some(second.as_str()),
            "each compaction gets its own card id, got {:?}",
            st.open_compaction_id
        );

        let retry = normalize(
            &ev(
                json!({ "type": "auto_retry_start", "attempt": 1, "maxAttempts": 3, "delayMs": 1000, "errorMessage": "x" }),
            ),
            &mut st,
        );
        assert_eq!(retry[0]["content"]["text"], "Retrying (attempt 1/3…)");

        for t in [
            "agent_start",
            "agent_end",
            "agent_settled",
            "turn_start",
            "queue_update",
            "bash_execution_update",
        ] {
            let v = match t {
                "turn_start" => json!({ "type": t }),
                "agent_end" => json!({ "type": t, "messages": [], "willRetry": false }),
                _ => {
                    json!({ "type": t, "toolCallId": "x", "toolName": "bash", "args": {}, "partialResult": "p", "result": "r", "isError": false, "steering": [], "followUp": [], "entry": {}, "id": "x", "delta": "d", "message": { "role": "assistant" }, "toolResults": [] })
                }
            };
            assert!(
                normalize(&ev(v), &mut st).is_empty(),
                "{t} must emit no frame"
            );
        }
    }
    /// A `compaction_end` whose `compaction_start` was never seen still lands
    /// (a resume, or a Worker that started mid-compaction): the settle becomes a
    /// card of its own rather than being dropped, because the outcome —
    /// especially a FAILED one carrying ADR 0045's actionable line — is the
    /// thing the user needs and there is no announcement to attach it to.
    ///
    /// The old version of this test pinned the opposite contract: that an
    /// `error_message` REPLACED the `"Compaction finished"` one-liner so the two
    /// `system_chunk`s could not weld into one bubble. The weld is now
    /// unreachable — a compaction emits no `system_chunk` at all — and each
    /// compaction gets its own card id, so repeated compactions cannot merge
    /// either (issue #90 item 2).
    #[test]
    fn a_compaction_end_with_no_announcement_still_settles_its_own_card() {
        let mut st = TurnState::stamped("t");
        let failed = normalize(
            &ev(json!({
                "type": "compaction_end",
                "reason": "overflow",
                "aborted": false,
                "willRetry": false,
                "errorMessage": "Context overflow: not enough older context to compact — try a larger-context model.",
            })),
            &mut st,
        );
        assert_eq!(failed.len(), 2, "the card settle + the state frame");
        assert_eq!(failed[0]["sessionUpdate"], "tool_call_update");
        assert_eq!(failed[0]["status"], "failed");
        assert_eq!(
            failed[0]["toolCallId"], "t:compact:1",
            "an orphan settle mints its OWN stamped id, not a shared bare key"
        );

        // A second orphan in the same turn must NOT land on the first card —
        // that is the merge the per-compaction counter exists to prevent.
        let second = normalize(
            &ev(json!({
                "type": "compaction_end",
                "reason": "threshold",
                "aborted": false,
                "willRetry": false,
            })),
            &mut st,
        );
        assert_eq!(
            second[0]["toolCallId"], "t:compact:2",
            "each compaction gets its own card, got {}",
            second[0]["toolCallId"]
        );
        assert_eq!(
            failed[0]["rawOutput"]["details"]["error"]
                .as_str()
                .unwrap_or_default(),
            "Context overflow: not enough older context to compact — try a larger-context model.",
            "the actionable message is the card's failure text, where failureText reads it"
        );
        assert_eq!(
            failed[1],
            json!({ "sessionUpdate": "compaction_update", "active": false, "reason": "overflow" }),
            "the state frame still closes the indicator"
        );
        assert!(
            !failed
                .iter()
                .any(|f| f["sessionUpdate"] == "agent_message_chunk"),
            "no system one-liner is emitted on any compaction path, got {failed:?}"
        );
    }

    /// (ADR 0048) A real discard is both the erase AND a line saying so, and
    /// the line carries its OWN messageId — the shared `system` key would weld
    /// it onto the retry line emitted immediately before it.
    #[test]
    fn a_retraction_erases_the_current_message_and_says_so() {
        let mut st = TurnState::stamped("t");
        normalize(
            &RpcEvent::message_start {
                message: json!({ "role": "assistant" }),
            },
            &mut st,
        );
        let frames = normalize(&RpcEvent::message_retracted, &mut st);
        assert_eq!(
            frames,
            vec![
                json!({ "sessionUpdate": "message_retracted", "messageId": "t:m1" }),
                json!({
                    "sessionUpdate": "agent_message_chunk",
                    "content": { "type": "text", "text": "Discarded an incomplete reply" },
                    "messageId": "t:retract:1",
                }),
            ]
        );
        assert_eq!(
            st.current_message_id.as_deref(),
            Some("t:m1"),
            "the retried call REUSES the id: a Retraction is not a new message"
        );
    }

    /// Two discards in one turn must not weld (ADR 0048), so the line's id
    /// increments per Retraction — the ids are unique, not shared.
    #[test]
    fn a_second_retraction_gets_its_own_line_id() {
        let mut st = TurnState::stamped("t");
        normalize(
            &RpcEvent::message_start {
                message: json!({ "role": "assistant" }),
            },
            &mut st,
        );
        let first = normalize(&RpcEvent::message_retracted, &mut st);
        let second = normalize(&RpcEvent::message_retracted, &mut st);
        assert_eq!(first[1]["messageId"], "t:retract:1");
        assert_eq!(second[1]["messageId"], "t:retract:2");
    }

    /// A Retraction with no message announced yet is still well-formed (the
    /// `default` id every other chunk falls back to).
    #[test]
    fn a_retraction_before_any_message_start_says_default() {
        let mut st = TurnState::stamped("t");
        let frames = normalize(&RpcEvent::message_retracted, &mut st);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0]["sessionUpdate"], "message_retracted");
        assert_eq!(frames[0]["messageId"], "t:default");
    }

    /// (issue #190, Decision 3 + Decision 4) A truncated turn says so on the
    /// transcript, on its OWN messageId. `turn_end` cannot carry the fact (its
    /// `message` is `Value::Null` at every settle site and read by nobody), and
    /// the shared `system` key would weld the notice onto whatever one-liner
    /// preceded it — so the frame is a one-line `agent_message_chunk` on
    /// `{stamp}:truncate:N`, carrying the machine-readable `"disposition":
    /// "length"` the persistence layer forwards into the row's payload (see
    /// `a_truncation_row_carries_the_length_disposition`). This is a WHOLE-FRAME
    /// equality pin: it reddens when the frame's key set changes.
    #[test]
    fn a_truncation_emits_one_line_on_its_own_message_id() {
        // The unit variant must also PARSE off the wire (the enum is
        // internally tagged by `type`, and the permissive reader routes on that
        // field — `ev(...)` is the real `serde_json::from_value`, so this is the
        // decode path an older/newer peer actually travels).
        let from_wire = ev(json!({ "type": "turn_truncated" }));
        assert_eq!(from_wire, RpcEvent::turn_truncated);
        assert_eq!(from_wire.kind(), "turn_truncated");
        let mut st = TurnState::stamped("t");
        let frames = normalize(&from_wire, &mut st);
        assert_eq!(
            frames,
            vec![json!({
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": "Response was truncated before completion" },
                "messageId": "t:truncate:0",
                "disposition": "length",
            })],
            "exactly ONE frame, on the first minted id"
        );
    }

    /// Two truncations in one session must not weld (Decision 4 — two lines on
    /// the shared `system` key become one bubble), so the notice's id
    /// increments per notice.
    #[test]
    fn a_second_truncation_gets_its_own_line_id() {
        let mut st = TurnState::stamped("t");
        let first = normalize(&RpcEvent::turn_truncated, &mut st);
        let second = normalize(&RpcEvent::turn_truncated, &mut st);
        assert_eq!(first[0]["messageId"], "t:truncate:0");
        assert_eq!(second[0]["messageId"], "t:truncate:1");
        assert_ne!(
            first[0]["messageId"], second[0]["messageId"],
            "two notices on one id weld into one bubble"
        );
        assert_eq!(st.truncate_seq, 2, "the counter advanced once per notice");
    }

    /// The notice is a stamp-namespaced id like every other mint (ADR 0049): a
    /// resumed Worker's notice must not land on its predecessor's row.
    #[test]
    fn two_incarnations_mint_disjoint_truncation_ids() {
        let mut st_a = TurnState::stamped("aaaaaa");
        let mut st_b = TurnState::stamped("bbbbbb");
        let a = normalize(&RpcEvent::turn_truncated, &mut st_a);
        let b = normalize(&RpcEvent::turn_truncated, &mut st_b);
        assert_eq!(a[0]["messageId"], "aaaaaa:truncate:0");
        assert_eq!(b[0]["messageId"], "bbbbbb:truncate:0");
        assert_ne!(
            a[0]["messageId"], b[0]["messageId"],
            "the same counter value in two incarnations must not collide"
        );
    }

    /// (the turn-loop bound) A CAPPED turn says so on the transcript, on its OWN
    /// messageId — the same shape as the truncation notice above, for the same
    /// reasons: `turn_end` cannot carry the fact (its `message` is `Value::Null`
    /// at every settle site and read by nobody), and the shared `system` key
    /// would weld the notice onto whatever one-liner preceded it. The frame is a
    /// one-line `agent_message_chunk` on `{stamp}:cap:N` carrying the
    /// machine-readable `"disposition": "max_turn_requests"` the persistence
    /// layer forwards into the row's payload (see
    /// `a_capped_row_carries_the_max_turn_requests_disposition`). This is a
    /// WHOLE-FRAME equality pin: it reddens when the frame's key set changes.
    ///
    /// It also catches the `_ => Vec::new()` trap: the `normalize` match ends in
    /// a catch-all, so an OMITTED `turn_capped` arm compiles, emits nothing, and
    /// no other test in the engine would notice — the disposition would simply
    /// never reach a row. The empty frame vector is that failure made visible.
    #[test]
    fn a_capped_turn_emits_one_line_on_its_own_message_id() {
        // The unit variant must also PARSE off the wire (the enum is
        // internally tagged by `type`, and the permissive reader routes on that
        // field — `ev(...)` is the real `serde_json::from_value`, so this is the
        // decode path an older/newer peer actually travels).
        let from_wire = ev(json!({ "type": "turn_capped" }));
        assert_eq!(from_wire, RpcEvent::turn_capped);
        assert_eq!(from_wire.kind(), "turn_capped");
        let mut st = TurnState::stamped("t");
        let frames = normalize(&from_wire, &mut st);
        assert_eq!(
            frames,
            vec![json!({
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": "The turn was stopped by the agent's own turn limit before it finished." },
                "messageId": "t:cap:0",
                "disposition": "max_turn_requests",
            })],
            "exactly ONE frame, on the first minted id"
        );
    }

    /// Two caps in one session must not weld (the same reason the truncation
    /// notice gets its own id): two lines on the shared `system` key become one
    /// bubble, so the cap line's id increments per notice.
    #[test]
    fn a_second_cap_gets_its_own_line_id() {
        let mut st = TurnState::stamped("t");
        let first = normalize(&RpcEvent::turn_capped, &mut st);
        let second = normalize(&RpcEvent::turn_capped, &mut st);
        assert_eq!(first[0]["messageId"], "t:cap:0");
        assert_eq!(second[0]["messageId"], "t:cap:1");
        assert_ne!(
            first[0]["messageId"], second[0]["messageId"],
            "two notices on one id weld into one bubble"
        );
        assert_eq!(st.cap_seq, 2, "the counter advanced once per notice");
    }

    /// A stamp is a NAMESPACE, not a suffix to sort by: the same counter value
    /// in two incarnations must produce two different ids, or a resumed Worker
    /// is back in its predecessor's rows (ADR 0049 — the Resume restarts the
    /// loop's counters, so an unstamped `m1` overwrites the first Worker's
    /// `m1`).
    #[test]
    fn two_incarnations_mint_disjoint_ids_for_the_same_counter() {
        let mut st_a = TurnState::stamped("aaaaaa");
        let mut st_b = TurnState::stamped("bbbbbb");
        let start = || {
            ev(json!({
                "type": "message_start",
                "message": { "role": "assistant", "content": [] },
            }))
        };
        assert!(normalize(&start(), &mut st_a).is_empty());
        assert!(normalize(&start(), &mut st_b).is_empty());
        assert_eq!(
            st_a.current_message_id.as_deref(),
            Some("aaaaaa:m1"),
            "the counter is NAMED by the stamp, not sequenced by it"
        );
        assert_eq!(st_b.current_message_id.as_deref(), Some("bbbbbb:m1"));
        assert_eq!(
            st_a.msg_counter, st_b.msg_counter,
            "both incarnations are on counter 1 — the collision is the point"
        );
        assert_ne!(
            st_a.current_message_id, st_b.current_message_id,
            "the same counter value in two incarnations must not collide"
        );
    }

    /// (issue #190, the weld) TWO `auto_retry_start` one-liners must land on
    /// TWO ids. This arm used to call `system_chunk(&st.id("system"), …)`, so
    /// every retry line in a session shared ONE `messageId` — and a same-id
    /// `agent_message_chunk` is APPENDED by the desktop reducer with no
    /// separator, so consecutive one-liners became a single sentence. Measured
    /// on a real database: 103 of 104 `:system` rows carried two or more welded
    /// one-liners, one reading
    /// `"Retrying (attempt 2/5…)Retry succeededRetrying (attempt 3/5…)Retrying (attempt 4/5…)Retrying (attempt 5/5…)Retry failed"`.
    ///
    /// WHOLE-FRAME assertions on purpose: `bookkeeping_events_and_one_liners`
    /// indexes `[0]` and reads only `content.text`, so it pins neither the id
    /// NOR the frame count — an arm that emitted a second frame, or that kept
    /// the shared key, would leave it green.
    #[test]
    fn two_retry_start_lines_get_their_own_ids_and_never_the_shared_key() {
        let mut st = TurnState::stamped("t");
        let start = |attempt: u64| {
            ev(json!({
                "type": "auto_retry_start", "attempt": attempt,
                "maxAttempts": 5, "delayMs": 1000, "errorMessage": "x",
            }))
        };
        let first = normalize(&start(2), &mut st);
        let second = normalize(&start(3), &mut st);
        assert_eq!(
            first.len(),
            1,
            "one event, exactly one frame (the arm's frame count must not change)"
        );
        assert_eq!(
            second.len(),
            1,
            "one event, exactly one frame (the arm's frame count must not change)"
        );
        assert_eq!(
            first,
            vec![json!({
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": "Retrying (attempt 2/5…)" },
                "messageId": "t:notice:0",
            })],
            "the FIRST one-liner of a session is `notice:0` (read-before-advance, \
             the `truncate_id`/`cap_id` convention)"
        );
        assert_eq!(second[0]["messageId"], "t:notice:1");
        assert_ne!(
            first[0]["messageId"], second[0]["messageId"],
            "two one-liners on one id weld into one bubble"
        );
        for frames in [&first, &second] {
            assert_ne!(
                frames[0]["messageId"],
                json!("t:system"),
                "the shared `{{stamp}}:system` key APPENDS — that is the defect"
            );
            assert!(
                is_bookkeeping_message_id(frames[0]["messageId"].as_str().unwrap()),
                "whatever id this arm mints MUST be bookkeeping, or the Subagent \
                 capture hands the parent the harness's own retry banner as the \
                 child's answer"
            );
        }
        assert_eq!(st.notice_seq, 2, "the counter advanced once per one-liner");
    }

    /// THE pair that welds today: `Retrying (attempt N/M…)` immediately followed
    /// by `Retry failed`. They come from DIFFERENT arms (`auto_retry_start`,
    /// `auto_retry_end`), which is why the counter is ONE across the arms rather
    /// than one per arm — a per-arm counter would let exactly these two share
    /// `:0` and weld, which is the bug this task exists to fix.
    #[test]
    fn a_retry_start_and_the_retry_end_that_follows_it_do_not_share_an_id() {
        let mut st = TurnState::stamped("t");
        let start = normalize(
            &ev(json!({
                "type": "auto_retry_start", "attempt": 2, "maxAttempts": 5,
                "delayMs": 1000, "errorMessage": "x",
            })),
            &mut st,
        );
        let end = normalize(
            &ev(json!({
                "type": "auto_retry_end", "success": false, "attempt": 2,
                "finalError": "boom",
            })),
            &mut st,
        );
        assert_eq!(start.len(), 1, "the start arm emits exactly one frame");
        assert_eq!(end.len(), 1, "the end arm emits exactly one frame");
        assert_eq!(start[0]["messageId"], "t:notice:0");
        assert_eq!(end[0]["messageId"], "t:notice:1");
        assert_ne!(
            start[0]["messageId"], end[0]["messageId"],
            "`Retrying (attempt 2/5…)` followed by `Retry failed` is the pair \
             that reads as one sentence today; a per-arm counter would let them \
             share an id, so the counter is SHARED across the arms"
        );
    }

    /// The success arm of `auto_retry_end` and the `extension_error` arm are on
    /// the SAME counter — all four one-liner arms are, because any two of them
    /// can be adjacent and the desktop reducer appends same-id chunks with no
    /// separator. Covers the remaining two of the four call sites (start and
    /// failure are pinned above) plus the full five-line sequence the measured
    /// row showed, so a per-arm counter cannot sneak past.
    #[test]
    fn every_one_liner_arm_shares_one_counter_so_no_two_adjacent_lines_weld() {
        let mut st = TurnState::stamped("t");
        let frames: Vec<Vec<serde_json::Value>> = [
            ev(json!({
                "type": "auto_retry_start", "attempt": 2, "maxAttempts": 5,
                "delayMs": 1000, "errorMessage": "x",
            })),
            ev(json!({
                "type": "auto_retry_end", "success": true, "attempt": 2,
                "finalError": null,
            })),
            ev(json!({
                "type": "auto_retry_start", "attempt": 3, "maxAttempts": 5,
                "delayMs": 1000, "errorMessage": "x",
            })),
            ev(json!({
                "type": "extension_error", "extensionPath": "/e.ts",
                "event": "turn_start", "error": "nope",
            })),
            ev(json!({
                "type": "auto_retry_end", "success": false, "attempt": 3,
                "finalError": "boom",
            })),
        ]
        .iter()
        .map(|e| normalize(e, &mut st))
        .collect();
        let ids: Vec<&str> = frames
            .iter()
            .map(|f| f[0]["messageId"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            vec![
                "t:notice:0",
                "t:notice:1",
                "t:notice:2",
                "t:notice:3",
                "t:notice:4",
            ],
            "five one-liners from three different arms, five distinct ids — the \
             exact sequence of the measured welded row",
        );
        for frames in &frames {
            assert_eq!(frames.len(), 1, "one event, exactly one frame");
            assert_ne!(frames[0]["messageId"], json!("t:system"));
        }
        assert_eq!(
            frames[1][0]["content"]["text"], "Retry succeeded",
            "the success arm's text is unchanged"
        );
        assert_eq!(
            frames[3][0]["content"]["text"], "Extension error: nope",
            "the extension-error arm's text is unchanged"
        );
    }

    /// A stamp is a NAMESPACE (ADR 0049): a resumed Worker restarts `notice_seq`
    /// at 0, so an unstamped `notice:0` would UPSERT into its predecessor's row.
    /// Mirrors `two_incarnations_mint_disjoint_truncation_ids`.
    #[test]
    fn two_incarnations_mint_disjoint_notice_ids() {
        let mut st_a = TurnState::stamped("aaaaaa");
        let mut st_b = TurnState::stamped("bbbbbb");
        let start = || {
            ev(json!({
                "type": "auto_retry_start", "attempt": 1, "maxAttempts": 3,
                "delayMs": 1000, "errorMessage": "x",
            }))
        };
        let a = normalize(&start(), &mut st_a);
        let b = normalize(&start(), &mut st_b);
        assert_eq!(a[0]["messageId"], "aaaaaa:notice:0");
        assert_eq!(b[0]["messageId"], "bbbbbb:notice:0");
        assert_eq!(
            st_a.notice_seq, st_b.notice_seq,
            "both incarnations are on counter 0 — the collision is the point"
        );
        assert_ne!(
            a[0]["messageId"], b[0]["messageId"],
            "the same counter value in two incarnations must not collide"
        );
    }

    /// `notice_id` follows the read-before-advance convention of `truncate_id`
    /// and `cap_id` (NOT `retract`'s pre-increment, which starts at `retract:1`),
    /// and the counter advances once per call.
    #[test]
    fn notice_id_reads_before_it_advances_and_stamps_every_id() {
        let mut st = TurnState::stamped("t");
        assert_eq!(st.notice_id(), "t:notice:0", "the first is `notice:0`");
        assert_eq!(st.notice_id(), "t:notice:1");
        assert_eq!(st.notice_seq, 2, "the counter advanced once per mint");
        // The EMPTY stamp is a test artifact; production always stamps.
        let mut unstamped = TurnState::default();
        assert_eq!(unstamped.notice_id(), ":notice:0");
    }

    /// The bookkeeping set is `system`, `retract`, `truncate`, `cap` and
    /// `notice`, in either id shape — and `default` is NOT in it: that id carries real model
    /// text (a
    /// `message_update` before any assistant `message_start`), and the subagent
    /// capture must still hand it to the parent (ADR 0048's fourth consumer).
    #[test]
    fn the_bookkeeping_predicate_reads_both_id_shapes() {
        for id in [
            "system",
            "retract:1",
            "truncate:0",
            "cap:0",
            "notice:0",
            "a3f9c1:system",
            "a3f9c1:retract:1",
            "a3f9c1:truncate:0",
            "a3f9c1:cap:0",
            "a3f9c1:notice:0",
        ] {
            assert!(is_bookkeeping_message_id(id), "{id} is bookkeeping");
        }
        for id in ["a3f9c1:m1", "a3f9c1:m2#3", "default", "a3f9c1:default"] {
            assert!(
                !is_bookkeeping_message_id(id),
                "{id} carries model output, not bookkeeping"
            );
        }
        // `truncate` (issue #190) joins the set for the same reason `retract`
        // did: the notice is harness bookkeeping, and a Subagent's
        // parent-facing captured text must not carry it.
        assert!(
            is_bookkeeping_message_id("truncate"),
            "the bare pre-stamp truncation id is bookkeeping"
        );
        assert!(
            is_bookkeeping_message_id("anything:truncate:3"),
            "the predicate matches a WORD, not a position"
        );
        assert!(
            is_bookkeeping_message_id(":truncate:0"),
            "the EMPTY-stamp shape (`TurnState::default()`) is bookkeeping too \
             — a position-based rule would miss it"
        );
        // The LOOSENESS is chosen, not accidental: the predicate scans the id's
        // `:`-separated fields for a WORD, it does not decode a POSITION. No
        // reachable id tells the two readings apart (`normalize` is the only
        // `messageId` writer and every id it mints is `{6 hex}:…`, and a stamp
        // can never BE one of the words — they contain non-hex characters), and
        // a stricter "strip a leading 6-hex field, then match" rule would
        // MISCLASSIFY the EMPTY-stamp ids `TurnState::default()` still mints
        // (`:system`, `:retract:1`). The pins below say so.
        assert!(
            is_bookkeeping_message_id("retract"),
            "the bare pre-stamp discard id is bookkeeping"
        );
        assert!(
            is_bookkeeping_message_id("anything:retract:9"),
            "the predicate matches a WORD, not a position"
        );
        assert!(
            is_bookkeeping_message_id(":retract:1"),
            "the EMPTY-stamp shape (`TurnState::default()`) is bookkeeping too \
             — a position-based rule would miss it"
        );
        // `cap` (the turn-loop bound) joins the set for the same reason the
        // other three did: the notice is harness bookkeeping, and a Subagent's
        // parent-facing captured text must not carry it. `cap` is safe on the
        // hex-alphabet rule too — it carries `p`.
        assert!(
            is_bookkeeping_message_id("cap"),
            "the bare pre-stamp cap id is bookkeeping"
        );
        assert!(
            is_bookkeeping_message_id("anything:cap:9"),
            "the predicate matches a WORD, not a position"
        );
        assert!(
            is_bookkeeping_message_id(":cap:0"),
            "the EMPTY-stamp shape (`TurnState::default()`) is bookkeeping too \
             — a position-based rule would miss it"
        );
        // `notice` (issue #190, the one-liner weld) joins the set for the same
        // reason the other four did — and it is the one whose ABSENCE silently
        // corrupts a tool result: the retry/extension one-liners moved OFF the
        // shared `system` key onto `{stamp}:notice:N`, so a word set that omits
        // `notice` lets `SubagentCapture::observe_sink_frame` ACCUMULATE the
        // banner *and* make it `last_message_id`, which is exactly what
        // `captured_text()` returns — the parent would read "Retrying (attempt
        // 2/5…)" as the child's answer. `the_subagent_capture_captures_the_final_text_from_the_sink_frames`
        // hand-writes `"messageId": "system"`, so it stays GREEN while that
        // breaks; `a_notice_line_is_not_captured_as_child_output` is the pin that
        // cannot. `notice` is safe on the hex-alphabet rule — it carries
        // `n`/`o`/`t`/`i`/`c`, so a 6-hex stamp can never equal it.
        assert!(
            is_bookkeeping_message_id("notice"),
            "the bare pre-stamp one-liner id is bookkeeping"
        );
        assert!(
            is_bookkeeping_message_id("notice:0"),
            "the first minted one-liner id is bookkeeping"
        );
        assert!(
            is_bookkeeping_message_id("a3f9c1:notice:0"),
            "the STAMPED shape production mints is bookkeeping"
        );
        assert!(
            is_bookkeeping_message_id("anything:notice:7"),
            "the predicate matches a WORD, not a position"
        );
        assert!(
            is_bookkeeping_message_id(":notice:0"),
            "the EMPTY-stamp shape (`TurnState::default()`) is bookkeeping too \
             — a position-based rule would miss it"
        );
        // `system` STAYS in the set even though no arm writes it any more: rows
        // older Workers wrote are on disk, and a peer on an older crate can
        // still send the key. Deleting the word as dead code would start
        // capturing historical one-liners as child output.
        assert!(
            is_bookkeeping_message_id("system"),
            "`system` is no longer MINTED here, but it is still bookkeeping"
        );
        assert!(
            is_bookkeeping_message_id("a3f9c1:system"),
            "and stamped, for the same historical-rows reason"
        );
    }

    /// (issue #90 item 2) A compaction is presented like a tool: a card the user
    /// can expand to read what the compaction actually produced. Pre-fix the
    /// only trace was the welded one-liner (`Compacting context…Compaction
    /// finished`) and the summary text — the one thing worth reading — was
    /// NEVER rendered: `run_compaction` hardcoded `result: None` and the
    /// summary lived only in `native_messages` (the model's transcript), which
    /// no display row is built from.
    ///
    /// So a successful `compaction_end` carries its summary in `result` and the
    /// normalizer emits the two frames a `ToolCallCard` already knows how to
    /// render: the `tool_call` announcement (pending) and the
    /// `tool_call_update` that settles it with the summary as `rawOutput`.
    #[test]
    fn a_successful_compaction_emits_a_tool_card_carrying_the_summary() {
        let mut st = TurnState::stamped("t");
        let start = normalize(
            &ev(json!({ "type": "compaction_start", "reason": "threshold" })),
            &mut st,
        );
        // The announcement: a `tool_call` (the FIRST frame for an id must be the
        // announcement with a real title — see `announced_tool_calls`).
        let announce = start
            .iter()
            .find(|f| f["sessionUpdate"] == "tool_call")
            .expect("compaction_start announces a tool card, got {start:?}");
        // The title is the stable tool-ish NAME, not prose — the same contract
        // every real tool honours, so `ToolCallCardHeader` renders its own verb
        // ("Compacting" / "Compacted") and the resume merge key
        // (`tool-call|<id>|<title>|<status>`) stays byte-stable.
        assert_eq!(announce["title"], COMPACTION_TOOL);
        assert_eq!(announce["status"], "in_progress");
        // The trigger rides as the card's summary input.
        assert_eq!(announce["rawInput"]["reason"], "threshold");
        let card_id = announce["toolCallId"]
            .as_str()
            .expect("the card has an id")
            .to_string();
        assert!(
            card_id.starts_with("t:"),
            "the id is stamped like every other id this state mints (ADR 0049), got {card_id}"
        );
        // The STATE frame still ships — the indicator is a separate surface from
        // the card, and `composerLocked` reads it.
        assert!(
            start
                .iter()
                .any(|f| f["sessionUpdate"] == "compaction_update" && f["active"] == true),
            "the indicator frame survives, got {start:?}"
        );

        let summary = "User asked for X. Decided Y. Open task: Z.";
        let end = normalize(
            &ev(json!({
                "type": "compaction_end",
                "reason": "threshold",
                "result": { "summary": summary },
                "aborted": false,
                "willRetry": false,
            })),
            &mut st,
        );
        let settle = end
            .iter()
            .find(|f| f["sessionUpdate"] == "tool_call_update")
            .expect("compaction_end settles the card, got {end:?}");
        assert_eq!(
            settle["toolCallId"], card_id,
            "the update lands on the announced card (a new id would append a second one)"
        );
        assert_eq!(settle["status"], "completed");
        // The summary is the card's OUTPUT, in the `AgentToolResult` shape the
        // frontend's `normalizeToolOutput` joins (`content[]` text items).
        assert_eq!(settle["rawOutput"]["content"][0]["text"], summary);
        assert!(
            end.iter()
                .any(|f| f["sessionUpdate"] == "compaction_update" && f["active"] == false),
            "the indicator frame still closes, got {end:?}"
        );
    }

    /// A FAILED compaction settles the same card as `failed` and puts the
    /// actionable line in it, so a collapsed card shows the failure the way every
    /// other failed tool does — the reason reaches the header's Failed tooltip
    /// (`failureText` reads `details.error` first) and the expanded body.
    #[test]
    fn a_failed_compaction_settles_its_card_as_failed_with_the_reason() {
        let mut st = TurnState::stamped("t");
        let start = normalize(
            &ev(json!({ "type": "compaction_start", "reason": "overflow" })),
            &mut st,
        );
        let card_id = start
            .iter()
            .find(|f| f["sessionUpdate"] == "tool_call")
            .and_then(|f| f["toolCallId"].as_str())
            .expect("the card id")
            .to_string();

        let end = normalize(
            &ev(json!({
                "type": "compaction_end",
                "reason": "overflow",
                "aborted": true,
                "willRetry": true,
                "errorMessage": "the summary hit the output token limit",
            })),
            &mut st,
        );
        let settle = end
            .iter()
            .find(|f| f["sessionUpdate"] == "tool_call_update")
            .expect("the card is settled even on failure, got {end:?}");
        assert_eq!(settle["toolCallId"], card_id);
        assert_eq!(settle["status"], "failed");
        // `failureText` reads `details.error` first — that is where the reason goes,
        // so the header's Failed chip carries ADR 0045's actionable line, exactly
        // as every other failed tool does. It is no longer a `system_chunk`
        // one-liner: those welded into one bubble across repeated compactions.
        assert_eq!(
            settle["rawOutput"]["details"]["error"],
            "the summary hit the output token limit"
        );
        // The one-liners are gone: no `agent_message_chunk` at all.
        assert!(
            !end.iter()
                .any(|f| f["sessionUpdate"] == "agent_message_chunk"),
            "the compaction no longer writes a system one-liner, got {end:?}"
        );
    }

    /// A compaction with NO summary to show (a `Skipped` — nothing old enough to
    /// summarize) still settles the card it announced: an unsettled card is a
    /// spinner forever. It settles `completed` with no output, not `failed` —
    /// nothing failed.
    #[test]
    fn a_skipped_compaction_still_settles_its_card() {
        let mut st = TurnState::stamped("t");
        normalize(
            &ev(json!({ "type": "compaction_start", "reason": "manual" })),
            &mut st,
        );
        let end = normalize(
            &ev(json!({
                "type": "compaction_end",
                "reason": "manual",
                "aborted": false,
                "willRetry": false,
            })),
            &mut st,
        );
        let settle = end
            .iter()
            .find(|f| f["sessionUpdate"] == "tool_call_update")
            .expect("a skipped compaction closes its card, got {end:?}");
        assert_eq!(
            settle["status"], "completed",
            "nothing failed — there was simply nothing old enough to summarize"
        );
        assert_eq!(
            settle["rawOutput"]["content"][0]["text"]
                .as_str()
                .unwrap_or_default(),
            "Nothing old enough to summarize — the transcript is unchanged.",
            "the body says why, rather than rendering as '(no output)'"
        );
        assert!(
            !end.iter()
                .any(|f| f["sessionUpdate"] == "agent_message_chunk"),
            "no one-liner on the skip path either, got {end:?}"
        );
        // The indicator still closes — that is what unlocks the composer.
        assert!(
            end.iter()
                .any(|f| f["sessionUpdate"] == "compaction_update" && f["active"] == false),
            "the state frame still closes the indicator, got {end:?}"
        );
    }
}

#[cfg(test)]
mod compute_display_rows_tests {
    use serde_json::{json, Value};

    use super::{compute_display_rows, normalize, ThoughtState, TurnState};
    use crate::events::RpcEvent;
    use std::collections::HashMap;
    use std::sync::Mutex as StdMutex;

    /// The `compaction_update` STATE frame (the renderer's "a compaction is
    /// running" indicator) is bookkeeping, NOT transcript content: it persists
    /// NO display row and leaves the thinking-segment state untouched (a
    /// compaction that lands mid-stream must not split the thought segment
    /// that straddles it). Pinned because the frame falls through
    /// `compute_display_rows`' catch-all `_ => Vec::new()` — a future change
    /// to that catch-all would make it replay as a chat bubble on resume.
    #[test]
    fn a_compaction_update_frame_persists_no_display_row() {
        let text_acc = StdMutex::new(HashMap::new());
        let tool_state = StdMutex::new(HashMap::new());
        let thought_state = StdMutex::new(ThoughtState::default());

        // An OPEN thought segment first, so the no-side-effect half is
        // asserted on live state rather than on a fresh one.
        let opening = compute_display_rows(
            &json!({ "sessionUpdate": "agent_thought_chunk", "messageId": "m1", "content": { "text": "think" } }),
            &text_acc,
            &tool_state,
            &thought_state,
        );
        assert_eq!(opening.len(), 1, "the thought chunk writes a row");

        for active in [true, false] {
            let rows = compute_display_rows(
                &json!({ "sessionUpdate": "compaction_update", "active": active, "reason": "threshold" }),
                &text_acc,
                &tool_state,
                &thought_state,
            );
            assert!(
                rows.is_empty(),
                "the compaction_update frame (active: {active}) persists no display row, got {rows:?}"
            );
        }

        // The thinking-segment state is UNTOUCHED: the next chunk continues
        // the SAME segment (`m1#1`, the text grows) instead of starting #2.
        let after = compute_display_rows(
            &json!({ "sessionUpdate": "agent_thought_chunk", "messageId": "m1", "content": { "text": "ing" } }),
            &text_acc,
            &tool_state,
            &thought_state,
        );
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].message_key, "m1#1", "the segment was not split");
        assert_eq!(after[0].payload_json, json!({ "text": "thinking" }));
    }

    /// `merge_json` carries the announce's `tool_started_at` into the ROW, so the
    /// persisted payload keeps the START past the updates that follow it.
    ///
    /// This is the durability half of the stamp: a frame that carries the instant
    /// is not enough, because the frame is transient — what a consumer reads back
    /// after a restart is `payload_json`. The row's own `created_at` is re-stamped
    /// by every later flush, so it cannot serve as the start; the key carried here
    /// is the only start that survives.
    #[test]
    fn the_start_instant_survives_a_later_update() {
        let text_acc = StdMutex::new(HashMap::new());
        let tool_state = StdMutex::new(HashMap::new());
        let thought_state = StdMutex::new(ThoughtState::default());

        // The announce frame `normalize` writes, with a FIXED stamp so the
        // equality below is an equality and not a tautology.
        let announce = json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "t1",
            "title": "run",
            "status": "in_progress",
            "rawInput": { "cmd": "ls" },
            "tool_started_at": 1_700_000_000_000i64,
        });
        let rows = compute_display_rows(&announce, &text_acc, &tool_state, &thought_state);
        assert_eq!(rows.len(), 1, "the announce writes one row");
        assert_eq!(rows[0].kind, "tool-call");
        assert_eq!(rows[0].message_key, "t1");
        assert_eq!(
            rows[0].payload_json["tool_started_at"],
            announce["tool_started_at"]
        );

        // A partial update, then the settle: neither carries the key, and the
        // merge is ADDITIVE and null-skipping, so the announce's stamp stands.
        for patch in [
            json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1", "rawOutput": "out" }),
            json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": "t1",
                "status": "completed",
                "rawOutput": "done",
            }),
        ] {
            let rows = compute_display_rows(&patch, &text_acc, &tool_state, &thought_state);
            assert_eq!(rows.len(), 1);
            assert_eq!(
                rows[0].message_key, "t1",
                "the update lands on the SAME row"
            );
            assert_eq!(
                rows[0].payload_json["tool_started_at"], announce["tool_started_at"],
                "the start survives a later update instead of being moved or dropped, got {}",
                rows[0].payload_json
            );
        }
    }

    /// (ADR 0048) A Retraction empties the abandoned message's rows — text AND
    /// thoughts — and empties the accumulators, so the retried call that REUSES
    /// the id starts from nothing instead of welding on. The display store has
    /// no DELETE, so "erased" means OVERWRITTEN with empty text.
    #[test]
    fn a_retraction_empties_the_abandoned_rows() {
        let text_acc = StdMutex::new(HashMap::new());
        let tool_state = StdMutex::new(HashMap::new());
        let thought_state = StdMutex::new(ThoughtState::default());

        // The abandoned attempt: text, a thought segment, a tool-call
        // announcement (which CLOSES that segment), then a second segment.
        let drive = [
            json!({ "sessionUpdate": "agent_message_chunk", "messageId": "m1", "content": { "text": "parti" } }),
            json!({ "sessionUpdate": "agent_thought_chunk", "messageId": "m1", "content": { "text": "th" } }),
            json!({ "sessionUpdate": "tool_call", "toolCallId": "t1", "title": "run" }),
            json!({ "sessionUpdate": "agent_thought_chunk", "messageId": "m1", "content": { "text": "second" } }),
        ];
        for u in &drive {
            compute_display_rows(u, &text_acc, &tool_state, &thought_state);
        }

        let rows = compute_display_rows(
            &json!({ "sessionUpdate": "message_retracted", "messageId": "m1" }),
            &text_acc,
            &tool_state,
            &thought_state,
        );
        let erased: std::collections::BTreeSet<(&str, &str)> = rows
            .iter()
            .map(|r| (r.kind.as_str(), r.message_key.as_str()))
            .collect();
        assert_eq!(
            erased,
            [
                ("agent-text", "m1"),
                ("agent-thought", "m1#1"),
                ("agent-thought", "m1#2"),
            ]
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>(),
            "the erased key set is EXACTLY the rows the abandoned message wrote, got {rows:?}"
        );
        for row in &rows {
            assert_eq!(
                row.payload_json,
                json!({ "text": "" }),
                "{} row {} is overwritten empty, not deleted",
                row.kind,
                row.message_key
            );
        }

        assert!(
            !text_acc
                .lock()
                .expect("accumulator poisoned")
                .contains_key("m1"),
            "the text accumulator no longer holds the abandoned id"
        );
        let state = thought_state.lock().expect("thought state poisoned");
        assert_eq!(
            state.open_key.as_deref(),
            None,
            "the abandoned message's thoughts are CLOSED"
        );
        assert_eq!(
            state.current, "",
            "the open-segment buffer does not carry the discarded text"
        );
        drop(state);

        // The retried call REUSES the id, and now writes its own text alone:
        // `done`, never `partidone` (the weld ADR 0048 exists to stop).
        let retried = compute_display_rows(
            &json!({ "sessionUpdate": "agent_message_chunk", "messageId": "m1", "content": { "text": "done" } }),
            &text_acc,
            &tool_state,
            &thought_state,
        );
        assert_eq!(retried.len(), 1);
        assert_eq!(retried[0].kind, "agent-text");
        assert_eq!(retried[0].message_key, "m1");
        assert_eq!(
            retried[0].payload_json,
            json!({ "text": "done" }),
            "the retry streams into the cleared id from nothing"
        );
    }

    /// (ADR 0048) The thought run does NOT start at `#1`: `next` counts
    /// segments for the life of the loop, so a second message's thoughts are
    /// `m2#2`, `m2#3`. Erasing a range from `#1` would UPSERT rows that never
    /// existed, and the UPSERT has no undo — so the erased set is exactly the
    /// keys this message actually used.
    #[test]
    fn a_retraction_erases_exactly_the_keys_that_exist() {
        let text_acc = StdMutex::new(HashMap::new());
        let tool_state = StdMutex::new(HashMap::new());
        let thought_state = StdMutex::new(ThoughtState::default());

        let drive = [
            // The loop's FIRST segment belongs to the FIRST message.
            json!({ "sessionUpdate": "agent_thought_chunk", "messageId": "m1", "content": { "text": "first" } }),
            json!({ "sessionUpdate": "tool_call", "toolCallId": "t1", "title": "run" }),
            // m2's thoughts therefore open at #2, not #1.
            json!({ "sessionUpdate": "agent_thought_chunk", "messageId": "m2", "content": { "text": "second" } }),
            json!({ "sessionUpdate": "tool_call", "toolCallId": "t2", "title": "again" }),
            json!({ "sessionUpdate": "agent_thought_chunk", "messageId": "m2", "content": { "text": "third" } }),
        ];
        let driven: Vec<String> = drive
            .iter()
            .flat_map(|u| compute_display_rows(u, &text_acc, &tool_state, &thought_state))
            .map(|r| format!("{}@{}", r.kind, r.message_key))
            .collect();
        assert_eq!(
            driven,
            vec![
                "agent-thought@m1#1",
                "tool-call@t1",
                "agent-thought@m2#2",
                "tool-call@t2",
                "agent-thought@m2#3",
            ],
            "m2's run is #2..#3 — it does NOT start at #1"
        );

        let rows = compute_display_rows(
            &json!({ "sessionUpdate": "message_retracted", "messageId": "m2" }),
            &text_acc,
            &tool_state,
            &thought_state,
        );
        let erased: std::collections::BTreeSet<(&str, &str)> = rows
            .iter()
            .map(|r| (r.kind.as_str(), r.message_key.as_str()))
            .collect();
        assert_eq!(
            erased,
            [("agent-thought", "m2#2"), ("agent-thought", "m2#3")]
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>(),
            "exactly the keys that existed are erased (no `m2#1`, no other \
             message's row), got {rows:?}"
        );
    }

    /// (ADR 0048) Nothing streamed under this id, so nothing is written: an
    /// empty Retraction must not litter a table the UPSERT can never clean.
    #[test]
    fn a_retraction_of_a_message_that_never_streamed_writes_nothing() {
        let text_acc = StdMutex::new(HashMap::new());
        let tool_state = StdMutex::new(HashMap::new());
        let thought_state = StdMutex::new(ThoughtState::default());

        let rows = compute_display_rows(
            &json!({ "sessionUpdate": "message_retracted", "messageId": "m7" }),
            &text_acc,
            &tool_state,
            &thought_state,
        );
        assert!(
            rows.is_empty(),
            "a Retraction for an id that streamed nothing writes no row, got {rows:?}"
        );
    }

    /// (issue #190, durability follow-up) The truncation notice's row carries a
    /// MACHINE-READABLE disposition, so a client can hydrate the disposition
    /// from disk instead of string-matching English prose (the desktop's
    /// in-memory `stopReasons` map is lost on restart).
    ///
    /// Driven through `normalize` — NOT a hand-written update object — because
    /// the feature is the FRAME→ROW path: `compute_display_rows`'
    /// `agent_message_chunk` arm reads only `content.text` and `messageId`, so
    /// any extra key on the frame is silently dropped unless the arm forwards
    /// it. A test that hand-built the frame would pass with the frame key
    /// missing AND with the row key missing (the silent-green trap).
    #[test]
    fn a_truncation_row_carries_the_length_disposition() {
        let text_acc = StdMutex::new(HashMap::new());
        let tool_state = StdMutex::new(HashMap::new());
        let thought_state = StdMutex::new(ThoughtState::default());
        let mut st = TurnState::stamped("t");

        let frames = normalize(&RpcEvent::turn_truncated, &mut st);
        assert_eq!(frames.len(), 1, "one notice frame per truncation");
        assert_eq!(
            frames[0]["disposition"],
            json!("length"),
            "the FRAME carries the disposition (the row cannot, if it does not)"
        );

        let rows: Vec<_> = frames
            .iter()
            .flat_map(|f| compute_display_rows(f, &text_acc, &tool_state, &thought_state))
            .collect();
        assert_eq!(rows.len(), 1, "the notice persists exactly one row");
        assert_eq!(rows[0].kind, "agent-text");
        assert!(
            rows[0].message_key.ends_with("truncate:0"),
            "the row is the FIRST minted notice id, got {}",
            rows[0].message_key
        );
        assert_eq!(
            rows[0].payload_json["disposition"],
            json!("length"),
            "the ROW payload carries the disposition, got {}",
            rows[0].payload_json
        );
        assert_eq!(
            rows[0].payload_json,
            json!({
                "text": "Response was truncated before completion",
                "disposition": "length",
            }),
            "the payload is EXACTLY the prose plus the key",
        );
    }

    /// (the turn-loop bound) The cap notice's row carries a MACHINE-READABLE
    /// disposition, so a client can hydrate "this turn hit the agent's own round
    /// ceiling" from disk instead of string-matching English prose (the desktop's
    /// in-memory `stopReasons` map is lost on restart) — and, because the value
    /// is the CLIENT's own spelling `max_turn_requests`, the desktop needs no
    /// translation table to read it (see `TURN_CAPPED_DISPOSITION`'s docblock on
    /// the vocabulary asymmetry).
    ///
    /// Driven through `normalize` — NOT a hand-written update object — because
    /// the feature is the FRAME→ROW path: `compute_display_rows`'
    /// `agent_message_chunk` arm reads only `content.text` and `messageId`, so
    /// any extra key on the frame is silently dropped unless the arm forwards
    /// it. A test that hand-built the frame would pass with the frame key
    /// missing AND with the row key missing (the silent-green trap).
    #[test]
    fn a_capped_row_carries_the_max_turn_requests_disposition() {
        let text_acc = StdMutex::new(HashMap::new());
        let tool_state = StdMutex::new(HashMap::new());
        let thought_state = StdMutex::new(ThoughtState::default());
        let mut st = TurnState::stamped("t");

        let frames = normalize(&RpcEvent::turn_capped, &mut st);
        assert_eq!(frames.len(), 1, "one notice frame per cap");
        assert_eq!(
            frames[0]["disposition"],
            json!("max_turn_requests"),
            "the FRAME carries the disposition (the row cannot, if it does not)"
        );

        let rows: Vec<_> = frames
            .iter()
            .flat_map(|f| compute_display_rows(f, &text_acc, &tool_state, &thought_state))
            .collect();
        assert_eq!(rows.len(), 1, "the notice persists exactly one row");
        assert_eq!(rows[0].kind, "agent-text");
        assert!(
            rows[0].message_key.ends_with("cap:0"),
            "the row is the FIRST minted notice id, got {}",
            rows[0].message_key
        );
        assert_eq!(
            rows[0].payload_json["disposition"],
            json!("max_turn_requests"),
            "the ROW payload carries the disposition, got {}",
            rows[0].payload_json
        );
        assert_eq!(
            rows[0].payload_json,
            json!({
                "text": "The turn was stopped by the agent's own turn limit before it finished.",
                "disposition": "max_turn_requests",
            }),
            "the payload is EXACTLY the prose plus the key",
        );
    }

    /// The key is CONDITIONAL by requirement: a normal model chunk carries no
    /// disposition, and its payload must stay byte-identical to before (three
    /// existing tests pin exact payloads, including the byte string
    /// `{"text":"Hello"}` — `the_memory_store_is_not_a_noop_store`).
    #[test]
    fn an_ordinary_chunk_carries_no_disposition_key() {
        let text_acc = StdMutex::new(HashMap::new());
        let tool_state = StdMutex::new(HashMap::new());
        let thought_state = StdMutex::new(ThoughtState::default());

        let rows = compute_display_rows(
            &json!({ "sessionUpdate": "agent_message_chunk", "messageId": "m1", "content": { "type": "text", "text": "Hello" } }),
            &text_acc,
            &tool_state,
            &thought_state,
        );
        assert_eq!(rows.len(), 1);
        assert!(
            rows[0].payload_json.get("disposition").is_none(),
            "a frame with no disposition writes the payload it wrote before, got {}",
            rows[0].payload_json
        );
        assert_eq!(
            rows[0].payload_json,
            json!({ "text": "Hello" }),
            "the ordinary payload is byte-identical to the pre-feature shape"
        );
    }

    /// (0.4.2 log summarising) The display row IS recoverable by replaying the
    /// deltas alone — the claim the release rests on, proven rather than
    /// believed.
    ///
    /// `supervisor.log` used to carry, for every streamed chunk, BOTH the delta
    /// (the `sink-frame` line) and a full snapshot of the accumulated display
    /// row (the `display-upsert` line). 0.4.2 stopped logging the snapshot: that
    /// frame is now one short summary line carrying the row's `kind` +
    /// `message_key` and a byte count, never its payload. The design's load
    /// bearing premise is that the content stays recoverable, because
    /// `compute_display_rows` is a pure reducer over the deltas, which are still
    /// logged verbatim in the SAME file.
    ///
    /// This test proves it by REPLAY, in the shape a log reader would actually
    /// use: drive a realistic interleaved turn, keep ONLY what the two log lines
    /// keep (the delta verbatim; `DisplayRow { kind, message_key }` for the
    /// snapshot — `payload_json` DELIBERATELY DISCARDED, because that is exactly
    /// what the log no longer carries), then fold the delta fragments by
    /// `message_key` and compare against what the reducer really accumulated.
    ///
    /// **The assertion that matters is the key, not the text.** The specific
    /// unproven step named in the plan is `message_key = "{messageId}#{segment}"`,
    /// where `segment` derives from `thought_state.open_key` clearing — "the one
    /// place summarising could lose information that is not recoverable
    /// elsewhere". The turn below therefore contains TWO thought segments under
    /// the SAME `messageId` (the `tool_call` clears the open one between them),
    /// and the fold is keyed by `message_key` ALONE. Fold by the bare `messageId`
    /// instead — the exact collapse the plan was afraid of — and `m1#1`, `m1#2`
    /// and the `m1` reply row weld into one row and the snapshot checks go RED.
    /// See `fold_key` below; that mutation is what gives this test its teeth.
    #[test]
    fn the_display_row_is_recoverable_by_replaying_the_deltas_alone() {
        let text_acc = StdMutex::new(HashMap::new());
        let tool_state = StdMutex::new(HashMap::new());
        let thought_state = StdMutex::new(ThoughtState::default());

        // One realistic turn: reasoning, then reply text, then a tool call
        // (which CLEARS the open thought segment), then MORE reasoning under the
        // SAME messageId — the second segment, the named risk — then the rest of
        // the reply. Interleaved on purpose: the reducer's segmentation depends
        // on the interleaving, so a per-kind test could not exercise it.
        let stream = [
            json!({ "sessionUpdate": "agent_thought_chunk", "messageId": "m1", "content": { "text": "I should " } }),
            json!({ "sessionUpdate": "agent_thought_chunk", "messageId": "m1", "content": { "text": "read the log. " } }),
            json!({ "sessionUpdate": "agent_message_chunk", "messageId": "m1", "content": { "text": "Reading it now. " } }),
            json!({ "sessionUpdate": "tool_call", "toolCallId": "t1", "title": "read" }),
            json!({ "sessionUpdate": "agent_thought_chunk", "messageId": "m1", "content": { "text": "The tail is " } }),
            json!({ "sessionUpdate": "agent_thought_chunk", "messageId": "m1", "content": { "text": "truncated mid-JSON. " } }),
            json!({ "sessionUpdate": "agent_message_chunk", "messageId": "m1", "content": { "text": "It is truncated." } }),
        ];

        /// One chunk's line-PAIR, as 0.4.2 writes it.
        struct Logged {
            /// The `sink-frame` line: the delta, verbatim.
            delta: Value,
            /// The summarised `display-upsert` line: `kind` + `message_key`
            /// ONLY (`src/store_rows.rs`'s `DisplayRow`, minus `payload_json`
            /// and `created_at`). `payload_json` is DISCARDED here exactly as
            /// the log discards it — this is the ONLY row state the replay may
            /// read, and the type is what enforces that.
            summary: Vec<(String, String)>,
            /// The ORACLE — what the row held before the snapshot stopped being
            /// logged. This is NOT the log: it is the truth the replay is graded
            /// against, read here and nowhere else.
            snapshots: Vec<(String, String, Value)>,
        }

        let mut log: Vec<Logged> = Vec::new();
        for delta in &stream {
            let rows = compute_display_rows(delta, &text_acc, &tool_state, &thought_state);
            log.push(Logged {
                delta: delta.clone(),
                summary: rows
                    .iter()
                    .map(|r| (r.kind.clone(), r.message_key.clone()))
                    .collect(),
                snapshots: rows
                    .iter()
                    .map(|r| {
                        (
                            r.kind.clone(),
                            r.message_key.clone(),
                            r.payload_json.clone(),
                        )
                    })
                    .collect(),
            });
        }

        // Non-vacuity of the INPUT: the stream must actually have produced the
        // shape the claim is about — two segments under ONE messageId. Without
        // this the test would pass on a stream that never opened a second
        // segment, and the segment suffix (the fold key) would never be
        // exercised at all.
        let thought_keys: std::collections::BTreeSet<&str> = log
            .iter()
            .flat_map(|entry| entry.summary.iter())
            .filter(|(kind, _)| kind == "agent-thought")
            .map(|(_, key)| key.as_str())
            .collect();
        assert_eq!(
            thought_keys,
            ["m1#1", "m1#2"]
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>(),
            "the driven stream must contain TWO thought segments of the SAME \
             messageId (the named risk), got {thought_keys:?}"
        );

        /// The fold key a log reader would use: `message_key` ALONE. The store's
        /// own upsert key is `(session_id, kind, message_key)`; `session_id` is
        /// constant down one session's stream and `kind` rides on the summary
        /// line, so `message_key` is the whole of the discriminating state.
        ///
        /// MUTATION (non-vacuity): replacing the body with
        /// `message_key.split('#').next().unwrap_or(message_key)` — the bare
        /// `messageId`, the segment dropped — reddens this test at the third
        /// chunk, where the reply's `"Reading it now. "` arrives welded onto the
        /// first thought segment's text. That is precisely the failure mode the
        /// plan named, so seeing it fail is the proof the test measures the
        /// thing rather than merely observing it.
        fn fold_key(message_key: &str) -> &str {
            message_key
        }

        // ── the replay: deltas + summary lines in, whole transcript out ──────
        let mut folded: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        let mut replayed: std::collections::BTreeMap<String, Value> =
            std::collections::BTreeMap::new();
        // Last-wins per key — the UPSERT's own semantics (`storage/batching.rs`:
        // "a later `Display` row for the same key is a complete snapshot").
        let mut truth: std::collections::BTreeMap<String, Value> =
            std::collections::BTreeMap::new();

        for (step, entry) in log.iter().enumerate() {
            let text_rows: Vec<&(String, String)> = entry
                .summary
                .iter()
                .filter(|(kind, _)| kind != "tool-call")
                .collect();
            assert!(
                text_rows.len() <= 1,
                "step {step}: one delta must touch at most ONE text row, or a \
                 fragment has no unambiguous home; got {:?}",
                entry.summary
            );
            for (kind, key) in text_rows {
                let fragment = entry
                    .delta
                    .get("content")
                    .and_then(|c| c.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or_else(|| {
                        panic!(
                            "step {step}: a {kind} row was written for a delta \
                             that logged no text fragment: {}",
                            entry.delta
                        )
                    });
                let home = fold_key(key).to_string();
                let text = folded.entry(home.clone()).or_default();
                text.push_str(fragment);
                let text = text.clone();
                replayed.insert(home, json!({ "text": text }));
            }

            for (kind, key, payload) in &entry.snapshots {
                if kind == "tool-call" {
                    // A tool-call row is NOT an accumulator: the reducer stores
                    // the frame it merged, so the verbatim delta rebuilds it.
                    // Asserted, not assumed.
                    replayed.insert(fold_key(key).to_string(), entry.delta.clone());
                }
                // EVERY intermediate snapshot the log stopped writing is
                // reproducible from the deltas seen so far, keyed by message_key
                // — not just the final one.
                assert_eq!(
                    replayed.get(fold_key(key)),
                    Some(payload),
                    "step {step}: the snapshot the log no longer carries for \
                     `{key}` is NOT reproducible by replaying the deltas alone"
                );
                truth.insert(key.clone(), payload.clone());
            }
        }

        // The claim, in one equality: the whole final transcript — every row,
        // last-wins, exactly as the UPSERT would have stored it — rebuilt from
        // the deltas and the summary lines alone.
        assert_eq!(
            replayed, truth,
            "the rows the reducer persisted are not what the logged deltas replay to"
        );

        // And the KEY, stated plainly: three rows share the messageId `m1` and
        // `message_key` keeps them three separate rows.
        assert_eq!(
            replayed.keys().collect::<Vec<_>>(),
            vec!["m1", "m1#1", "m1#2", "t1"],
            "message_key alone must be a sufficient fold key — a bare-messageId \
             fold collapses m1#1/m1#2/m1 into one row"
        );
        assert_eq!(
            replayed["m1#1"]["text"].as_str(),
            Some("I should read the log. "),
            "segment 1 of m1 is its own row"
        );
        assert_eq!(
            replayed["m1#2"]["text"].as_str(),
            Some("The tail is truncated mid-JSON. "),
            "segment 2 of the SAME messageId is a DIFFERENT row, not welded onto #1"
        );
        assert_eq!(
            replayed["m1"]["text"].as_str(),
            Some("Reading it now. It is truncated."),
            "the reply text is a third, separate row, free of any thought text"
        );

        // `message_key` must ALSO determine `kind`: were one key ever to appear
        // under two kinds, the summary line's `kind` would be ambiguous and the
        // key would not be sufficient on its own after all.
        let mut kinds: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        for entry in &log {
            for (kind, key) in &entry.summary {
                if let Some(seen) = kinds.insert(key.clone(), kind.clone()) {
                    assert_eq!(
                        seen, *kind,
                        "`{key}` appears under two kinds — the summary line's \
                         `kind` is not determined by `message_key`"
                    );
                }
            }
        }
        assert_eq!(
            kinds
                .values()
                .map(String::as_str)
                .collect::<std::collections::BTreeSet<_>>(),
            ["agent-text", "agent-thought", "tool-call"]
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>(),
            "all three row kinds are reachable from the summary line alone"
        );
    }
}
