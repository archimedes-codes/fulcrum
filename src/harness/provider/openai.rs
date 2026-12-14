//! The OpenAI-compatible chat-completions stack: `OpenAiCompatibleProvider`,
//! its request-body mapper, the `SseStream` line/chunk parser, and the shared
//! raw-bytes `LineAssembler` (`pub(super)` so the other SSE parsers in
//! this module still use it).
//!
//! The wire is frozen (ADR 0024); the transport discipline (client,
//! status map, LiteLLM headers) lives in [`super::transport`].

use std::collections::{BTreeMap, VecDeque};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use futures_util::{Stream, StreamExt};
use serde_json::json;
use serde_json::Value;

use super::transport::{build_client, litellm_headers, map_response};
use super::types::{
    cap_defect_raw, cost_usd_from_usage, parse_error_chunk, ArgumentDefect, ChatRole, FinishReason,
    MessageContent, ModelRequest, Provider, ProviderError, ProviderEvent, ToolCall, ToolCallDelta,
    Usage, WireToolCall,
};
use crate::tools::ContentBlock;

// ── (issue #122) the shared sanitisation-placeholder vocabulary ───────────
//
// ONE definition of the upstream literal, read by the inbound SSE filter below,
// by the outbound `request_body` guard, and — through their own imports — by
// the loop's `consume_stream` bolt and the Worker's three guards, so no copy
// can drift.
//
// This module is the home for it (not `harness/loop/turn.rs`, which the plan
// proposed): `mod turn` is PRIVATE to `harness::loop`, so a definition there is
// unreachable from the wire and the Worker without widening `loop.rs` — a file
// outside this task's file set. `openai.rs` is the crate-visible seam the other
// SSE parsers already import from (`LineAssembler`, `parse_arguments`), and
// ADR 0054 puts the wire vocabulary on the wire anyway.

/// (issue #122) The literal placeholder LiteLLM's `_sanitize_empty_text_content`
/// (`factory.py`, `modify_params=True`) substitutes for empty/whitespace string
/// content. It is PRODUCED UPSTREAM — this repo's transcripts only ever *echo*
/// it, and grep across `src/` and `src-tauri/src/` finds zero producers — so
/// both the inbound stream filter and the outbound `request_body` guard key on
/// this ONE definition.
pub const EMPTY_CONTENT_SANITISE_PLACEHOLDER: &str =
    "[System: Empty message content sanitised to satisfy protocol]";

/// True when `text` IS the upstream sanitisation placeholder and nothing else —
/// optionally wrapped in whitespace or in mention-ish `*` / `` ` `` decoration (a
/// client that renders the banner as markdown emphasis).
///
/// EXACT-MATCH ONLY, never a substring: a longer line that merely *quotes* the
/// banner ("what does `[System: … protocol]` mean?") is real text and must
/// stream untouched.
///
/// This is the predicate the two STREAMING drop sites use — the loop's
/// `consume_stream` and the SSE parser's accumulator. Those sites deliberately
/// do NOT use [`content_is_effectively_empty`]: a whitespace-only delta (`" "`,
/// `"\n"`) is a legitimate chunk that providers really send between words, and
/// dropping it would silently weld words and paragraphs together in the
/// transcript. Only the placeholder is dropped; empty stays empty.
pub(crate) fn content_is_the_sanitise_placeholder(text: &str) -> bool {
    let trimmed = text.trim();
    !trimmed.is_empty()
        && trimmed.replace(['*', '`'], "").trim() == EMPTY_CONTENT_SANITISE_PLACEHOLDER
}

/// True when a WHOLE content value is nothing anyone ever meant to say:
/// empty / whitespace-only, or the upstream sanitisation placeholder.
///
/// Used where the value is a message's entire content and "there is no content
/// here" is the decision to make — the outbound `request_body` guard (an empty
/// assistant `content` is exactly what LiteLLM rewrites, so it must never be
/// sent) and the subagent guards (a child that produced nothing is not a
/// `Completed`). Also used per text block (and per `Text` content) by
/// `tool_content_wire` and the Anthropic tool-result sanitiser (issue #148),
/// where an effectively-empty text must become `TOOL_EMPTY_OUTPUT_PLACEHOLDER`.
/// NOT for the streaming drop sites — see
/// [`content_is_the_sanitise_placeholder`].
pub fn content_is_effectively_empty(text: &str) -> bool {
    text.trim().is_empty() || content_is_the_sanitise_placeholder(text)
}

/// (issue #148) The placeholder an EMPTY tool result is sent as on the wire.
///
/// LiteLLM → Vertex AI Claude turns a `role: "tool"` message into an Anthropic
/// `tool_result` and applies prompt caching; an empty text block there is
/// rejected with HTTP 400 `cache_control cannot be set for empty text
/// blocks`. A `tool` message must keep its `content` (it pairs with
/// `tool_call_id`), so an empty one is REPLACED with this literal — the same
/// string the UI shows for empty tool output. Shared with the Anthropic wire
/// (`anthropic.rs`), which imports it from here. Shaping happens only where
/// the request is built (ADR 0054); the durable transcript is never rewritten.
///
/// The substitution covers all THREE provider wires an effectively-empty
/// tool result can travel: OpenAI chat completions (`openai.rs`
/// `tool_content_wire`), Anthropic (`anthropic.rs`
/// `anthropic_tool_result_content`), and the OpenAI Responses `function_call_output`
/// path (`responses.rs` `responses_tool_output_wire`, issue #148).
pub(crate) const TOOL_EMPTY_OUTPUT_PLACEHOLDER: &str = "(no output)";

/// A client for the OpenAI-compatible chat-completions API (OpenAI,
/// OpenRouter, `tama`, …).
#[derive(Debug)]
pub struct OpenAiCompatibleProvider {
    /// The API base (e.g. `https://openrouter.ai/api/v1` — the client
    /// appends `/chat/completions`).
    pub base_url: String,
    /// The `Authorization: Bearer` key.
    pub api_key: String,
    /// The `stream_options.include_usage` LATCH (the `stream_options`
    /// retry-and-latch): `true` until a request carrying the field is
    /// REJECTED for mentioning it — from then on every request omits it.
    /// Internal per-instance state (NOT a knob), hence not `pub`.
    accepts_stream_options: AtomicBool,
    /// The provider's expanded + validated CUSTOM headers (R1, issue #129) —
    /// applied by `build_client` as `default_headers` on every completion
    /// request. `None` = no custom headers (the byte-identical default).
    pub custom_headers: Option<std::collections::BTreeMap<String, String>>,
}

impl OpenAiCompatibleProvider {
    /// The production constructor (a fresh client — usage reporting ON
    /// until this instance learns otherwise; the latch is PER INSTANCE, so
    /// one hostile proxy does not disable usage for the whole process).
    /// The `None`-headers shorthand: no custom headers (issue #129).
    pub fn new(base_url: String, api_key: String) -> Self {
        Self {
            base_url,
            api_key,
            accepts_stream_options: AtomicBool::new(true),
            custom_headers: None,
        }
    }

    /// The header-carrying constructor (issue #129, R1): the same client as
    /// [`Self::new`], but the provider's EXPANDED + VALIDATED custom-header
    /// map rides every completion request via `build_client`'s
    /// `default_headers`. A struct literal cannot replace this — the private
    /// `accepts_stream_options` latch is set only by these constructors.
    pub fn with_custom_headers(
        base_url: String,
        api_key: String,
        custom_headers: Option<std::collections::BTreeMap<String, String>>,
    ) -> Self {
        Self {
            base_url,
            api_key,
            accepts_stream_options: AtomicBool::new(true),
            custom_headers,
        }
    }

    /// The `stream_options` retry-and-latch (the `complete()`'s status
    /// gate): the FIRST streaming call asks for `stream_options.include_usage`
    /// (an OpenAI-compatible stream carries NO `usage` chunk unless asked —
    /// and a usage-less session freezes the context bar and can never trip
    /// compaction). A FEW strict proxies reject the unknown field with a
    /// 400, which would otherwise be a `Fatal` on EVERY model call — so on
    /// a rejection that MENTIONS the field, re-issue once WITHOUT it and
    /// latch the omission for this instance's lifetime.
    ///
    /// The gate is the error's MESSAGE as well as its tier (the body, which
    /// `map_response` embeds verbatim): an unrelated 400 (a bad model, a
    /// malformed body) stays the `Fatal` it always was and is NOT re-tried.
    /// A false positive — a 400 whose text happens to name the field for
    /// another reason — costs one extra request and then loses usage
    /// reporting for this session, where the loop's local estimate takes
    /// over. The ONE tier that is never eligible is `ContextOverflow` (ADR
    /// 0045): its body names `stream_options` as often as not (a proxy that
    /// echoes the request it rejected), and re-issuing the oversized prompt
    /// cannot succeed.
    async fn send_model_request(
        &self,
        client: &reqwest::Client,
        url: &str,
        req: &ModelRequest,
    ) -> Result<reqwest::Response, ProviderError> {
        let builder = |body: &Value| {
            let mut b = client.post(url).bearer_auth(&self.api_key);
            for (name, value) in litellm_headers(req.session_id.as_deref()) {
                b = b.header(name, value);
            }
            b.json(body)
        };
        let stream_options =
            req.options.stream && self.accepts_stream_options.load(Ordering::Relaxed);
        let resp = builder(&request_body(req, stream_options))
            .send()
            .await
            .map_err(|e| ProviderError::Retryable(format!("request failed: {e}")))?;
        let err = match map_response(resp).await {
            Ok(resp) => return Ok(resp),
            Err(e) => e,
        };
        // The retry is gated on BOTH halves: a client error (a 4xx →
        // `Fatal` — a 429/5xx is the `Retryable` the `RetryPolicy` already
        // handles, and re-issuing here would skip its backoff) that NAMES
        // the field. The overflow tier is excluded BY NAME (ADR 0045), not
        // merely by not being a `Fatal`: re-issuing an oversized prompt just
        // re-sends the oversized bytes, and latching would drop usage
        // reporting for the whole session — the very signal the context bar
        // and the compaction threshold read. Naming the tier here keeps that
        // true whatever the tier gate becomes.
        if !stream_options
            || matches!(err, ProviderError::ContextOverflow(_))
            || !matches!(err, ProviderError::Fatal(_))
            || !is_stream_options_rejection(&err)
        {
            return Err(err);
        }
        // A usage-request rejection is permanent for this endpoint — latch
        // it BEFORE the retry (the retry itself carries no field, so a
        // SECOND rejection cannot re-latch from here).
        self.accepts_stream_options.store(false, Ordering::Relaxed);
        let resp = builder(&request_body(req, false))
            .send()
            .await
            .map_err(|e| ProviderError::Retryable(format!("request failed: {e}")))?;
        map_response(resp).await
    }
}

/// The accumulated per-`index` tool-call state (fragments arrive as
/// `id` / `name` / `arguments` pieces).
#[derive(Default)]
struct ToolAcc {
    id: Option<String>,
    name: Option<String>,
    /// The argument fragments concatenated (JSON text).
    arguments: String,
}

/// Assembles raw response bytes into complete `\n`-terminated lines
/// (shared by ALL the SSE parsers — the OpenAI [`SseStream`] and the two
/// `event:`-tagged ones, [`AnthropicStream`] / [`ResponsesStream`]). The
/// buffer holds RAW BYTES (a network chunk may split a multi-byte
/// codepoint; a per-chunk `from_utf8_lossy` would replace each half with
/// U+FFFD before line assembly — only COMPLETE lines are converted;
/// finding 9).
pub(super) struct LineAssembler {
    /// The not-yet-`\n`-terminated tail of the response (RAW bytes — an
    /// incomplete trailing multi-byte sequence is held back between
    /// chunks and only converted once its line is complete).
    buf: Vec<u8>,
}

impl LineAssembler {
    pub(super) fn new() -> Self {
        Self { buf: Vec::new() }
    }

    /// Append a raw chunk; return every complete line it contains.
    ///
    /// (`drain(..=pos)`, NOT `split_off`: `split_off(at)` returns the
    /// portion AFTER `at` and keeps the before-portion in `self` — the
    /// exact opposite of what is needed here.)
    pub(super) fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(chunk);
        let mut lines = Vec::new();
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=pos).collect();
            lines.push(String::from_utf8_lossy(&line).into_owned());
        }
        lines
    }

    /// The not-yet-`\n`-terminated tail (a stream end — a tail that ends
    /// mid-codepoint is truncated on the wire; the lossy conversion is
    /// the only option there). `None` when nothing is buffered.
    pub(super) fn finish(&mut self) -> Option<String> {
        if self.buf.is_empty() {
            return None;
        }
        // `mem::take`, not `drain(..).collect()` — same result (the whole
        // buffer handed over, `buf` left empty) without the extra
        // allocation (`clippy::drain_collect`, rustc 1.99).
        let line = std::mem::take(&mut self.buf);
        Some(String::from_utf8_lossy(&line).into_owned())
    }
}

/// The SSE line/chunk parser: turns raw response bytes into
/// [`ProviderEvent`]s (content / reasoning / tool-call deltas,
/// `finish_reason` → `Done`, `usage` → `Usage`).
pub(super) struct SseStream {
    /// The raw byte stream (`reqwest::bytes_stream`, mapped to `Vec<u8>`).
    raw: BoxStream<'static, Result<Vec<u8>, reqwest::Error>>,
    /// The raw-bytes line assembler (the multi-byte-codepoint safety —
    /// finding 9).
    lines: LineAssembler,
    /// Events parsed but not yet delivered.
    pending: VecDeque<ProviderEvent>,
    /// Per-`index` tool-call accumulation (flushed as `ToolCall`s at
    /// `finish_reason` / stream end).
    tool_acc: BTreeMap<u32, ToolAcc>,
    /// A `finish_reason` chunk was seen (no synthetic `Done` at end).
    finished: bool,
    /// A combined `Usage` was emitted (exactly once — the trailing
    /// `usage` chunk, the first one to carry BOTH token counts).
    usage_emitted: bool,
    /// The raw stream is exhausted (the stream ends after `pending`).
    exhausted: bool,
    /// (issue #122) The run of `delta.content` text held back from the event
    /// stream because it is still a STRICT PREFIX of the upstream sanitisation
    /// placeholder — it might be the placeholder arriving split across chunks.
    ///
    /// Bounded by construction: it only ever holds a strict prefix of the
    /// placeholder (at most `EMPTY_CONTENT_SANITISE_PLACEHOLDER.len() - 1`
    /// bytes) plus the ONE chunk that either completes it (→ dropped) or
    /// diverges from it (→ released as a single `TextDelta`).
    ///
    /// It is flushed (released or dropped) at EVERY site that ends the text
    /// run — a `finish_reason`, a transport error, a non-text event that must
    /// keep its order, and the stream tail — so `poll_next` never returns
    /// `None` while text is held, and nothing held is ever LOST.
    stream_text_accum: String,
}

impl SseStream {
    pub(super) fn new(raw: BoxStream<'static, Result<Vec<u8>, reqwest::Error>>) -> Self {
        Self {
            raw,
            lines: LineAssembler::new(),
            pending: VecDeque::new(),
            tool_acc: BTreeMap::new(),
            finished: false,
            usage_emitted: false,
            exhausted: false,
            stream_text_accum: String::new(),
        }
    }

    /// Append a raw chunk; process every complete line it contains.
    fn push(&mut self, chunk: &[u8]) {
        for line in self.lines.push(chunk) {
            self.handle_line(&line);
        }
    }

    /// Handle one SSE line (`data: <json>`; `:`-comments and other
    /// fields are ignored, as is `data: [DONE]`).
    fn handle_line(&mut self, line: &str) {
        let Some(payload) = line.trim().strip_prefix("data:") else {
            return;
        };
        let payload = payload.trim();
        if payload.is_empty() || payload == "[DONE]" {
            return;
        }
        let Ok(chunk) = serde_json::from_str::<Value>(payload) else {
            return;
        };
        self.handle_chunk(&chunk);
    }

    /// Handle one parsed chunk (a `choices[0].delta` + optional
    /// top-level `usage`; an `error` chunk is classified first — see the
    /// error arm below).
    fn handle_chunk(&mut self, v: &Value) {
        // (issue #122) The ONLY chunk that may extend the held run is one that
        // carries `delta.content`. Any OTHER chunk (`usage`, a `reasoning`
        // fragment, `tool_calls`, a `finish_reason`) ends the text run, so the
        // held prefix is released (or dropped) BEFORE it is handled — otherwise
        // a held `TextDelta` would overtake events that arrived after it. For
        // the ordinary stream this is a no-op: nothing is ever held unless the
        // run so far is a strict prefix of the sanitisation placeholder.
        //
        // The `content` chunk itself is NOT flushed here — that is the whole
        // point of the hold (the chunk that COMPLETES a split placeholder
        // usually also carries the `finish_reason`, so flushing first would
        // emit the placeholder before it could be recognised).
        let delta_text = v
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("delta"))
            .and_then(|d| d.get("content"))
            .and_then(Value::as_str);
        if delta_text.is_none() {
            self.flush_stream_text();
        }
        // A trailing chunk may carry `usage` with an empty `choices`.
        // The wire `u64` token counts saturate to `u32::MAX` (a silent
        // `as u32` would TRUNCATE — a 4 GB token count would wrap to a
        // small one).
        if let Some(u) = v.get("usage").and_then(|u| {
            u.get("prompt_tokens")
                .and_then(|t| t.as_u64())
                .zip(u.get("completion_tokens").and_then(|t| t.as_u64()))
        }) {
            // The GATE above is unchanged and deliberate: both counts must
            // be present, so a chunk carrying a cost and no token pair
            // emits NO event — a cost-only emission path would make this a
            // SECOND `Usage` producer and hand T09 money detached from the
            // counts D4 pairs it with (pinned by
            // `sse_cost_only_usage_chunk_emits_no_usage_event`).
            // The money rides the SAME usage object the counts were read
            // from (D4, AMENDED: the body, not a header). Purely ADDITIVE
            // — the token arithmetic above is untouched.
            //
            // Exactly-once (the same `#108` defect class the anthropic
            // `usage_emitted` guard fixes): the trailing `usage` chunk is
            // emitted ONCE — a proxy re-sending it must not push a second
            // frame the roll-up would sum as money that was not spent. This
            // guard WRAPS the push, it does NOT early-return:
            // `handle_chunk` continues past this block to the
            // `choices[0].delta` handling and the `finish_reason`
            // flush+`Done`, and a chunk that carries BOTH `usage` and a
            // delta/finish_reason must still deliver them (pinned by
            // `sse_usage_emitted_once_from_two_chunks`).
            if !self.usage_emitted {
                self.usage_emitted = true;
                self.pending.push_back(ProviderEvent::Usage(
                    Usage {
                        input_tokens: u32::try_from(u.0).unwrap_or(u32::MAX),
                        output_tokens: u32::try_from(u.1).unwrap_or(u32::MAX),
                    },
                    v.get("usage").and_then(cost_usd_from_usage),
                ));
            }
        }
        // (Finding 1) An in-stream `error` chunk (the HTTP status was 200 —
        // the error is IN the stream: `data: {"error":{…}}`). Checked HERE,
        // BEFORE the `choices` deref below, because an error chunk carries no
        // `choices` at all: the deref used to `return` and the chunk was
        // discarded in silence, the stream end synthesized
        // `Done(FinishReason::Error)`, and `turn.rs` fabricated a `Retryable`
        // from it — 4 doomed ladder retries against a bad key, and ADR 0045's
        // mid-stream overflow recovery unreachable on this wire. Classified by
        // `parse_error_chunk` (types.rs) — the ONE classifier of the three
        // wires, so an auth body is the `Auth` tier here exactly as it is on
        // Anthropic, and the settings UI's auth keying works on every provider.
        //
        // AFTER the usage block ON PURPOSE: a chunk carrying BOTH `usage` and
        // `error` still delivers its `Usage` (the usage gate WRAPS its push, it
        // does not early-return, so the `usage_emitted` latch is not skipped).
        //
        // FLUSH SEAM (issue #122): the error ends the text run, so anything the
        // placeholder-prefix hold is keeping is released BEFORE the push —
        // mirroring the transport-error arm and the `finish_reason` flush seam:
        // nothing the hold keeps may overtake the error event.
        if let Some(e) = parse_error_chunk(v) {
            self.flush_stream_text();
            // THE FLUSH-SKIP, reported at the latch. `exhausted` here makes
            // `poll_next`'s early `if this.exhausted` return `Ready(None)`
            // without ever reaching the `Poll::Ready(None)` block, and the
            // stream-end flush sits inside that block behind `if !this.finished`
            // — so a call in flight at this moment is never flushed. The line is
            // gated on a NON-EMPTY `tool_acc` because that is the only condition
            // under which a real call is being lost, and it is what keeps a
            // healthy turn silent (an in-stream error with no call in flight is
            // an ordinary failure the loop retries, not a lost call).
            if !self.tool_acc.is_empty() {
                emit_harness_line(&tool_calls_dropped_at_stream_error(
                    "openai",
                    "in-stream-error",
                    self.tool_acc.len(),
                    self.tool_acc.values().any(|acc| acc.name.is_some()),
                ));
            }
            self.exhausted = true;
            self.pending.push_back(ProviderEvent::Error(e));
            return;
        }
        let Some(choice) = v.get("choices").and_then(|c| c.get(0)) else {
            return;
        };
        let Some(delta) = choice.get("delta") else {
            return;
        };
        // A single chunk can carry BOTH a `reasoning` fragment and a
        // `content` fragment (some providers batch the thinking's tail
        // with the text's head — the transition chunk). The thinking
        // block PRECEDES the text block in the model's output, so the
        // `ThinkingDelta` must be emitted BEFORE the `TextDelta` — the
        // reverse order would make the frontend start the text block
        // first and file the thinking's tail under a SECOND thinking
        // block (the "missing last word" bug).
        if let Some(thinking) = delta
            .get("reasoning")
            .or_else(|| delta.get("reasoning_content"))
            .and_then(|c| c.as_str())
        {
            // (issue #122) A `reasoning` fragment ends the text run: release
            // (or drop) anything held BEFORE pushing it, so the held text —
            // which arrived earlier on the wire — keeps its order.
            self.flush_stream_text();
            self.pending
                .push_back(ProviderEvent::ThinkingDelta(thinking.to_string()));
        }
        if let Some(text) = delta.get("content").and_then(|c| c.as_str()) {
            // (issue #122) THE FILTER OF RECORD for the upstream sanitisation
            // placeholder. This parser is the only seam that sees the WHOLE
            // `delta.content` stream, so it is the one place a placeholder
            // SPLIT across chunks can be reassembled and recognised — which is
            // what lets every other guard in this fix be an exact match
            // instead of a substring scan.
            //
            // The rule is a PREFIX HOLD, not a suffix guess (`ends_with(']')`
            // would hold legitimate streaming text): accumulate, and
            //   * if the run IS the placeholder → drop it (silenced at the
            //     parse seam: it never becomes a `TextDelta`, so the loop, the
            //     transcript and the UI never see it);
            //   * else if the run is still a STRICT PREFIX of the placeholder →
            //     hold it for the next chunk (bounded: at most
            //     `EMPTY_CONTENT_SANITISE_PLACEHOLDER.len() - 1` bytes);
            //   * else → release the whole run as ONE `TextDelta`, exactly as if
            //     it had streamed in a single chunk.
            //
            // Why this cannot eat real content: a genuine message either
            // diverges at the first character (released immediately, so the
            // common path is byte-identical to before) or diverges at the first
            // character that cannot continue the placeholder. Every delta is
            // released in arrival order; the only observable difference is that
            // a few leading chunks of a message that STARTS like the
            // placeholder coalesce into one `TextDelta` — and downstream only
            // appends to `acc.text`, so chunk granularity is invisible.
            //
            // RECORDED EXACT-MATCH TRADE-OFF: a text whose ENTIRE accumulated
            // run equals the placeholder is dropped here. That covers the
            // upstream notice, and also a model echoing the literal verbatim or
            // a proxied transcript replay of it. A user typing the placeholder
            // as their PROMPT is unaffected by this inbound seam (a prompt
            // travels outbound, out of the transcript), and a user QUOTING the
            // banner inside a longer line is untouched — such a run cannot be a
            // strict prefix of the placeholder, so it is never held.
            self.stream_text_accum.push_str(text);
            if content_is_the_sanitise_placeholder(&self.stream_text_accum) {
                self.stream_text_accum.clear();
            } else if self.stream_text_accum.len() < EMPTY_CONTENT_SANITISE_PLACEHOLDER.len()
                && EMPTY_CONTENT_SANITISE_PLACEHOLDER.starts_with(&self.stream_text_accum)
            {
                // A strict prefix — might be the split placeholder's head.
            } else {
                let held = std::mem::take(&mut self.stream_text_accum);
                self.pending.push_back(ProviderEvent::TextDelta(held));
            }
        }
        if let Some(calls) = delta.get("tool_calls").and_then(|t| t.as_array()) {
            // (issue #122) A tool call ends the text run (a chunk may carry
            // BOTH the tail of a held text prefix and its first `tool_calls`
            // fragment): release the held text BEFORE the tool-call events so
            // the arrival order survives.
            self.flush_stream_text();
            for call in calls {
                let Some(index) = call.get("index").and_then(|i| i.as_u64()) else {
                    continue;
                };
                let index = index as u32;
                let acc = self.tool_acc.entry(index).or_default();
                let mut partial = ToolCallDelta {
                    index,
                    id: None,
                    name: None,
                    arguments: None,
                };
                if let Some(id) = call.get("id").and_then(|i| i.as_str()) {
                    acc.id = Some(id.to_string());
                    partial.id = Some(id.to_string());
                }
                let function = call.get("function");
                if let Some(name) = function
                    .and_then(|f| f.get("name"))
                    .and_then(|n| n.as_str())
                {
                    // `name` fragments accumulate (the provider may split
                    // the name across chunks); `id` is set once.
                    match &mut acc.name {
                        Some(existing) => existing.push_str(name),
                        None => acc.name = Some(name.to_string()),
                    }
                    partial.name = Some(name.to_string());
                }
                if let Some(args) = function
                    .and_then(|f| f.get("arguments"))
                    .and_then(|a| a.as_str())
                {
                    acc.arguments.push_str(args);
                    partial.arguments = Some(args.to_string());
                }
                self.pending
                    .push_back(ProviderEvent::ToolCallDelta(partial));
            }
        }
        // A `finish_reason` closes the turn: flush the accumulated tool
        // calls first (the `AgentLoop` needs them before it sees the
        // `Done`), then the `Done` itself.
        if let Some(reason) = choice.get("finish_reason").and_then(|f| f.as_str()) {
            // (issue #122) FLUSH SEAM: a `finish_reason` ends the text run, so
            // anything the placeholder-prefix hold is keeping is released (or
            // dropped) HERE — BEFORE the tool calls and the `Done`, so the held
            // text keeps its position and nothing is lost when the stream ends
            // on this chunk. (A chunk that carries BOTH the completing content
            // fragment and the `finish_reason` reached this point with the run
            // already recognised — a completed placeholder was dropped by the
            // content block above, and a diverged run was already released.)
            self.flush_stream_text();
            self.flush_tool_calls();
            self.pending
                .push_back(ProviderEvent::Done(map_finish_reason(reason)));
            self.finished = true;
        }
    }

    /// FLUSH SEAM (issue #122): release or drop whatever the placeholder-prefix
    /// hold is keeping. Called at EVERY point that ends the text run — a chunk
    /// that carries no `delta.content` (so: `usage`, `reasoning`, `tool_calls`,
    /// a `finish_reason`), a transport error, and the stream tail — because a
    /// strict prefix of the placeholder can otherwise be held until the stream
    /// ends, and:
    ///
    /// * a real message that merely STARTS like the placeholder (e.g. `"["`)
    ///   must not lose its head — it is RELEASED here as one `TextDelta`;
    /// * a run that is the placeholder (or only whitespace around it) is DROPPED;
    /// * `poll_next` must never return `None` while text is held, and must never
    ///   park on `Poll::Pending` while the raw stream is done.
    ///
    /// The known trade-off is DELAY, never loss: a provider that stalls
    /// mid-prefix holds that run's text until the next chunk diverges it or the
    /// stream ends. The hold's SIZE is bounded by the placeholder's own length
    /// plus one chunk (see `stream_text_accum`).
    fn flush_stream_text(&mut self) {
        let held = std::mem::take(&mut self.stream_text_accum);
        if held.is_empty() || content_is_the_sanitise_placeholder(&held) {
            return;
        }
        self.pending.push_back(ProviderEvent::TextDelta(held));
    }

    /// Emit the accumulated tool calls as complete `ToolCall` events
    /// (dropping any index that never arrived with a `name`).
    ///
    /// The drop is LOUD. It was a bare `continue` — the silent-discard shape
    /// this whole change exists to close: the model made a call, its argument
    /// fragments streamed, and the turn settled as a success having dispatched
    /// nothing, with no line anywhere. This is the site the settle-site line's
    /// "where the call went is the provider parser's account" resolves to.
    fn flush_tool_calls(&mut self) {
        for (index, acc) in std::mem::take(&mut self.tool_acc).into_iter() {
            let Some(name) = acc.name else {
                emit_harness_line(&tool_call_dropped_with_no_name(
                    "openai",
                    "flush",
                    index,
                    acc.id.as_deref(),
                    &acc.arguments,
                ));
                continue;
            };
            // (issue #193) The defect rides the call — see `parse_arguments`.
            let (arguments, defect) = parse_arguments(&acc.arguments);
            self.pending.push_back(ProviderEvent::ToolCall(ToolCall {
                id: acc.id.unwrap_or_default(),
                name,
                arguments,
                defect,
            }));
        }
    }
}

/// Map a wire `finish_reason` string to a [`FinishReason`] (an unknown
/// value is a normal stop — some providers use `content_filter`, …;
/// it is logged so a new provider-side value is diagnosable, not
/// silent).
fn map_finish_reason(reason: &str) -> FinishReason {
    match reason {
        "stop" => FinishReason::Stop,
        "tool_calls" => FinishReason::ToolCalls,
        "length" => FinishReason::Length,
        "error" => FinishReason::Error,
        _ => {
            eprintln!("harness: unknown finish_reason {reason:?} — treating as a stop");
            FinishReason::Stop
        }
    }
}

/// Parse accumulated argument text as JSON, PRESERVING the malformed-ness
/// (issue #193).
///
/// The tuple is `(arguments, defect)`:
/// - an EMPTY / whitespace-only payload is legitimate (a tool with no
///   arguments) → `({}, None)`;
/// - a payload that parses → `(value, None)`;
/// - a payload that does NOT parse → `({}, Some(defect))` carrying the parse
///   error and the raw text up to
///   [`MAX_DEFECT_RAW_BYTES`](crate::provider_types::MAX_DEFECT_RAW_BYTES)
///   verbatim. `{}` — nothing is repaired, and that is deliberate: the
///   coercion victims are `write` and `edit`, and completing truncated JSON
///   into a written file is worse than refusing.
///
/// **The cap is applied HERE, at the parse site** — the single place all three
/// wire parsers construct an `ArgumentDefect` (this function is imported by
/// `anthropic.rs` and `responses.rs`, so one bound covers three wires). It is
/// applied here and not only where the sentence quotes it because the field is
/// not disk-only after all: `persist_transcript_message` →
/// `StoreFrame::Insert` → the daemon's `store_frame` puts `content_json` —
/// `defect.raw` included — on the socket to every client, so an unbounded
/// `raw` is an unbounded broadcast and an unbounded transcript row. The
/// interpolation site (`tool_specs.rs`'s `quoted_defect_raw`) keeps its own
/// bound from an earlier round; both are the same constant, so they cannot
/// drift. Below the cap the stored bytes are exactly the bytes that arrived.
///
/// The `{}` is unchanged from before this fix; what changes is that the
/// collapse is no longer the ONLY record of the failure. Before, an unparseable
/// payload and an empty one were indistinguishable, so the tool's refusal said
/// ``missing `path` parameter`` — a lie when the model had sent `path` and its
/// JSON arrived broken — and the model re-sent the identical call. The defect is
/// what lets `unknown_param_error` say what actually happened.
///
/// A top-level JSON STRING (`"abc"`) is a SEPARATE failure class this plan
/// deliberately does not touch: it parses `Ok`, so it carries no defect, and it
/// simply has no object keys, which makes it silently uncheckable by
/// `unknown_param_error`'s `as_object()?`. It stays out of scope; if a real
/// payload ever shows it, it needs its own defect arm.
///
/// The `eprintln!` stays: the log is the operator's witness, the defect is the
/// model's.
pub(super) fn parse_arguments(args: &str) -> (Value, Option<ArgumentDefect>) {
    if args.trim().is_empty() {
        return (Value::Object(Default::default()), None);
    }
    match serde_json::from_str(args) {
        Ok(v) => (v, None),
        Err(e) => {
            eprintln!("harness: malformed tool-call arguments — using {{}}: {e}");
            (
                Value::Object(Default::default()),
                Some(ArgumentDefect {
                    error: e.to_string(),
                    raw: cap_defect_raw(args),
                }),
            )
        }
    }
}

// ── (supervisor-log diagnostics) the discarded tool call ─────────────────
//
// Three kinds of tool-call DISCARD across the three provider parsers were
// silent: no `eprintln!`, no `debuglog::log`, no event frame, no tool-error
// result. A dropped call left the turn settling as a success having dispatched
// nothing, with no line anywhere saying a call had been discarded — and the
// settle-site line (`loop/turn.rs::settled_with_nothing_dispatched`) can only
// say a call was STREAMED and never dispatched; its tail, "where the call went
// is the provider parser's account", points HERE.
//
// The message builders live in this file and are `pub(super)`, the
// `parse_arguments` / `LineAssembler` arrangement: ONE definition of the
// sentence read by all three wires, so the three cannot drift into three
// spellings of the same event. They are pure `-> String` for the reason
// `settled_with_nothing_dispatched` gives — every other `harness: ` site in the
// engine is an `eprintln!` inline in a `&mut self` method and therefore
// untestable, since `[dev-dependencies]` carries no stderr-capture crate.
//
// # The two sinks, and why both
//
// `provider/mod.rs::log_wire` documents this in full and this follows it
// exactly — including the part this block used to get wrong TWICE. It once said
// neither half reaches a file from inside a Worker; that was true of the Worker
// that existed then and is no longer true of this one. The Worker now arms the
// channel with the `start` envelope's `diagnosticsDir` (`worker/core.rs`'s
// `Inbound::Start` arm), so whether the `record` half lands is a property of the
// ENVELOPE, not of the process:
//   * Supervisor sent `diagnosticsDir` → BOTH halves are written: `record` to
//     `<datadir>/archimedes/diagnostics.log`, `eprintln!` to stderr (and into
//     `supervisor.log` through the drain, when the var is set). The duplicate is
//     the design, not a defect — see the paragraph below on what deleting either
//     half would cost;
//   * no `diagnosticsDir` (an old Supervisor, the `fulcrum serve` daemon, every
//     `StartEnv::from_parts` fixture) → the `record` half is a no-op and the
//     `eprintln!` half survives ONLY with `ARCHIMEDES_DEBUG=1`, because its reader
//     is the `worker/client.rs` drain task feeding `debuglog`, which returns at its
//     first statement without the var.
//
// Both halves stay in BOTH states. With the var set the `eprintln!` is the only
// thing an UNARMED Worker writes at all, and `record` is the only thing an ARMED
// Worker writes in a default launch; neither is redundant and neither may be
// deleted on the strength of the other. `record` takes the line WITHOUT the
// `harness: ` prefix, as `log_wire`'s and `settled_with_nothing_dispatched`'s do —
// which is why the builders answer the prefix-free form and `emit_harness_line`
// adds it for the stderr half.
//
// # What may appear in the `record` payload
//
// `diagnostics`' rule is "a `record` call site may not contain user content.
// Not a transcript, not a prompt, not a model answer, not a token, not a bearer,
// not a file body." These payloads carry a parser name (one of three static
// strings), a stage name (one of a handful of static strings), an integer index,
// an integer byte LENGTH, and two integers. The only third-party value is the
// tool-call `id`, which the provider's wire supplied — so it goes through
// [`super::one_field_per_line`] before it is interpolated, for the reason
// `log_wire` states for `m.id`: `diagnostics.log` is newline-delimited and a
// `\n` in a provider-supplied field FORGES A LINE in a file a supporter reads.
// The builder takes `args: &str` and emits `args_bytes`, its LENGTH — never the
// arguments, which are model output and are exactly what the rule forbids.

/// One tool-call discard, as the two sinks take it (no `harness: ` prefix).
///
/// `stage` distinguishes the two places a nameless accumulated call is lost —
/// `flush` (the acc never arrived with a `name`, so `flush_tool_calls` drops it)
/// and `output-item-done` (the Responses `output_item.done` item carried no
/// `name`, so the PARSE site skipped it and the flush never sees a call to
/// blame). They are different defects on the same wire and a supporter reading
/// the file has to be able to tell them apart.
///
/// `id` is THIRD-PARTY text and is sanitised here, at the one place the sentence
/// is built, so no call site can forget to. The `{:?}` then quotes it and escapes
/// anything the sanitizer turned into a space — belt and braces, because a
/// forged line is the failure this file's whole payload rule exists to prevent.
pub(super) fn tool_call_dropped_with_no_name(
    parser: &str,
    stage: &str,
    index: u32,
    id: Option<&str>,
    args: &str,
) -> String {
    let id = super::one_field_per_line(id.unwrap_or(""));
    format!(
        "tool call dropped with no name: parser={parser} stage={stage} index={index} \
         id={id:?} args_bytes={} — a call with no name cannot be dispatched, so the \
         model's call is lost and the turn settles without it",
        args.len()
    )
}

/// The calls lost because the stream-end flush became unreachable: `exhausted`
/// is set at the latch, `poll_next`'s early `if this.exhausted` returns
/// `Ready(None)`, and the stream-end block the flush sits behind is never
/// reached. Named for the LATCH rather than the loss, because the latch is where
/// the information still exists — by the time the stream ends, `tool_acc` has
/// been skipped past and there is nothing left to ask.
///
/// `in_flight` is `tool_acc.len()` and `named_any` says whether any of them had
/// a `name` — the two facts that separate "the provider never named the call"
/// (the discard above, which reports it precisely) from "a complete call was
/// simply never flushed".
pub(super) fn tool_calls_dropped_at_stream_error(
    parser: &str,
    stage: &str,
    in_flight: usize,
    named_any: bool,
) -> String {
    format!(
        "tool calls dropped at a stream error: parser={parser} stage={stage} \
         in_flight={in_flight} named_any={named_any} — the stream-end flush is \
         unreachable once the stream is exhausted, so a call the model had \
         already streamed was lost"
    )
}

/// Write one of the lines above to BOTH sinks (see the module comment for why
/// there are two and why neither is redundant). `msg` is the prefix-free form.
pub(super) fn emit_harness_line(msg: &str) {
    eprintln!("harness: {msg}");
    crate::diagnostics::record(msg);
}

impl Stream for SseStream {
    type Item = ProviderEvent;

    fn poll_next(self: Pin<&mut SseStream>, cx: &mut Context<'_>) -> Poll<Option<ProviderEvent>> {
        let this = self.get_mut();
        loop {
            if let Some(event) = this.pending.pop_front() {
                return Poll::Ready(Some(event));
            }
            if this.exhausted {
                return Poll::Ready(None);
            }
            match this.raw.poll_next_unpin(cx) {
                Poll::Ready(Some(Ok(chunk))) => this.push(&chunk),
                Poll::Ready(Some(Err(e))) => {
                    // A mid-stream transport failure is retryable (the
                    // `AgentLoop`'s `RetryPolicy` re-issues `complete()`).
                    //
                    // (issue #122) FLUSH SEAM: the failure ends the text run,
                    // so release (or drop) anything the placeholder-prefix hold
                    // is keeping BEFORE the `Error` event — the retry re-issues
                    // the call, but text that was already delivered must not be
                    // swallowed by the hold.
                    this.flush_stream_text();
                    // THE FLUSH-SKIP, reported at the latch — see the in-stream
                    // `error` arm above for why `exhausted` here makes the
                    // stream-end flush unreachable, and why the gate is a
                    // non-empty `tool_acc`.
                    if !this.tool_acc.is_empty() {
                        emit_harness_line(&tool_calls_dropped_at_stream_error(
                            "openai",
                            "transport-error",
                            this.tool_acc.len(),
                            this.tool_acc.values().any(|acc| acc.name.is_some()),
                        ));
                    }
                    this.exhausted = true;
                    this.pending
                        .push_back(ProviderEvent::Error(ProviderError::Retryable(format!(
                            "stream error: {e}"
                        ))));
                }
                Poll::Ready(None) => {
                    this.exhausted = true;
                    // The stream ended: process the last (un-`\n`ed) line,
                    // flush any tool calls, and synthesize a `Done` if the
                    // provider never sent a `finish_reason`. (A tail that
                    // ends mid-codepoint is truncated on the wire — the
                    // lossy conversion is the only option there.)
                    if let Some(tail) = this.lines.finish() {
                        this.handle_line(&tail);
                    }
                    // (issue #122) FLUSH SEAM: the raw stream is over, so this
                    // is the LAST chance for text the placeholder-prefix hold
                    // is keeping. A strict prefix that never became the
                    // placeholder (a real message that merely starts like it —
                    // `"["`) is released HERE as one `TextDelta`; a run that IS
                    // the placeholder is dropped. Without this the held head of
                    // a legitimate message would be silently LOST at stream end,
                    // and `poll_next` would return `None` with text still held.
                    this.flush_stream_text();
                    if !this.finished {
                        this.flush_tool_calls();
                        this.pending
                            .push_back(ProviderEvent::Done(FinishReason::Error));
                    }
                }
                Poll::Pending => return Poll::Pending,
            }
        }
    }
}

/// The accumulated per-block tool-call state for the Anthropic wire (a
/// `tool_use` content block: the `id` + `name` arrive at
/// `content_block_start`, the `input` JSON text accumulates as
/// `input_json_delta` fragments).

#[async_trait]
impl Provider for OpenAiCompatibleProvider {
    async fn complete(
        &self,
        req: &ModelRequest,
    ) -> Result<BoxStream<'static, ProviderEvent>, ProviderError> {
        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));
        // The request-level bounds (finding 4 — an IDLE-based bound, NOT a
        // TOTAL request bound): a `reqwest` `.timeout()` applies "from when
        // the request starts connecting until the response body has
        // finished" — it kills HEALTHY slow streams too (a legitimately
        // long streaming call — e.g. a 4k-token compaction summary at
        // 5-10 tok/s on a slow local OpenAI-compatible endpoint, the
        // harness's target deployment per ADR 0014 ≈ 7-14 min — is cut
        // mid-stream → `Retryable` → re-issued from scratch up to 5× →
        // compaction/turn permanently fails). Instead:
        // - `connect_timeout`: a generous CONNECT bound (the TCP connect +
        //   TLS handshake — a stalled connect ERRORS `Retryable`, it does
        //   not hang the turn until the user Stops).
        // - `read_timeout`: the time BETWEEN BYTES on the body (5 min of
        //   SILENCE = a stalled provider ERRORS `Retryable` — the
        //   `RetryPolicy`'s backoff; a healthy slow stream that dribbles
        //   bytes keeps flowing, no matter how long it runs).
        let client = build_client(
            Duration::from_secs(30),      // a generous CONNECT bound
            Duration::from_secs(5 * 60),  // 5 min of SILENCE = a stalled provider
            self.custom_headers.as_ref(), // R1 (issue #129): the ONE completion seam
        );
        // The request + status gate (the `stream_options` retry-and-latch
        // lives in `send_model_request`).
        let resp = self.send_model_request(&client, &url, req).await?;

        // `bytes_stream` yields `bytes::Bytes`; map to `Vec<u8>` so the
        // stream type does not name the `bytes` crate.
        let raw: BoxStream<'static, Result<Vec<u8>, reqwest::Error>> =
            resp.bytes_stream().map(|r| r.map(|b| b.to_vec())).boxed();
        Ok(Box::pin(SseStream::new(raw)))
    }
}

/// Does a `ProviderError` say the endpoint REJECTED the request for its
/// `stream_options` field? The `map_status` message embeds the error body
/// verbatim (`status {status}: {body}`), so a strict proxy's complaint —
/// "Unrecognized field: stream_options", "Unsupported parameter:
/// stream_options", … — is in there. Matched on the lowercased `usage`-
/// request marker: any wording that names the field, on any tier. A
/// genuine `Auth` error never names it, so the tiers stay intact.
fn is_stream_options_rejection(err: &ProviderError) -> bool {
    err.to_string()
        .to_ascii_lowercase()
        .contains("stream_options")
}

/// (issue #148) The OpenAI WIRE form of a `tool` message's content, with the
/// empty cases replaced by [`TOOL_EMPTY_OUTPUT_PLACEHOLDER`].
///
/// * `Text` that is empty / whitespace-only / the LiteLLM sanitise banner
///   ([`content_is_effectively_empty`]) → the placeholder string.
/// * `Blocks` → the same OpenAI content parts as [`MessageContent::to_wire`]
///   (`text` / `image_url` data-URI), but with every effectively-empty text
///   block dropped; images are always kept. If no part is left (`Blocks([])`,
///   or only empty text) → the placeholder string, never an empty array.
/// * Anything else is passed through verbatim.
///
/// Only used for `ChatRole::Tool`: `MessageContent::to_wire` stays untouched
/// because it also serves user / assistant content.
fn tool_content_wire(content: &MessageContent) -> Value {
    let placeholder = || Value::String(TOOL_EMPTY_OUTPUT_PLACEHOLDER.to_string());
    match content {
        MessageContent::Text(t) => {
            if content_is_effectively_empty(t) {
                placeholder()
            } else {
                Value::String(t.clone())
            }
        }
        MessageContent::Blocks(blocks) => {
            let mut parts: Vec<Value> = Vec::with_capacity(blocks.len());
            for b in blocks {
                match b {
                    ContentBlock::Text { text } => {
                        if !content_is_effectively_empty(text) {
                            parts.push(json!({ "type": "text", "text": text }));
                        }
                    }
                    ContentBlock::Image { image } => {
                        parts.push(json!({
                            "type": "image_url",
                            "image_url": {
                                "url": format!("data:{};base64,{}", image.mime_type, image.data),
                            },
                        }));
                    }
                }
            }
            if parts.is_empty() {
                placeholder()
            } else {
                Value::Array(parts)
            }
        }
    }
}

/// Build the OpenAI-compatible request body from a [`ModelRequest`]
/// (`stream: true` is always sent; `None` options are omitted). The
/// message `content` goes through the OpenAI WIRE form
/// ([`MessageContent::to_wire`]) for every role EXCEPT `tool` — a plain
/// string for `Text`, an array of OpenAI content parts (`text` /
/// `image_url` data-URIs) for `Blocks`. A `tool` message goes through
/// [`tool_content_wire`], which replaces empty content with
/// [`TOOL_EMPTY_OUTPUT_PLACEHOLDER`] (issue #148). An assistant
/// `tool_calls` is serialized in the OpenAI shape (`{ id, type: "function",
/// function: { name, arguments: <string> } }`).
///
/// `stream_options.include_usage` is sent when `ask_usage` is set (the
/// provider's latch — see `send_model_request`), on TOP of the request's
/// own `stream` flag.
fn request_body(req: &ModelRequest, ask_usage: bool) -> Value {
    // The `System` messages NEVER travel in the position the transcript put
    // them: they fold into ONE leading `system` message (see
    // [`ModelRequest::system_text`]), because the ChatML-family templates
    // many OpenAI-compatible servers run reject a `system` message anywhere
    // else outright. Everything else keeps its order — a `System` message is
    // never a link in a `tool_calls` / `tool_call_id` pair, so hoisting it
    // cannot break a tool turn.
    let system = req.system_text();
    let mut messages: Vec<Value> = Vec::with_capacity(req.messages.len() + 1);
    if !system.is_empty() {
        messages.push(json!({ "role": "system", "content": system }));
    }
    messages.extend(
        req.messages
            .iter()
            .filter(|m| m.role != ChatRole::System)
            .map(|m| {
                // The content is the OpenAI WIRE form (`MessageContent::to_wire`
                // — `Text` → a string, `Blocks` → an array of OpenAI content
                // parts with `image_url` data-URIs), NOT the `ContentBlock`'s
                // own pi-shaped serialization (the DB / transcript / tool-result
                // shape). The remaining fields keep their wire shape.
                let mut obj = serde_json::Map::new();
                obj.insert(
                    "role".to_string(),
                    serde_json::to_value(m.role).expect("role serialization cannot fail"),
                );
                // (issue #122) THE OUTBOUND ROOT-CAUSE GUARD. An empty/whitespace
                // assistant message must never send `"content": ""` on the
                // OpenAI-compatible wire: LiteLLM's `_sanitize_empty_text_content`
                // rewrites it into the placeholder and SAVES that back into
                // history — so the placeholder would be authored by OUR shape,
                // re-read on the next turn, and every inbound filter in this repo
                // would sit permanently downstream of a self-perpetuating
                // history. `isinstance(content, str)` is false for an OMITTED
                // field, so omitting it (the OpenAI contract does not require
                // `content` on an assistant message that carries `tool_calls`)
                // makes the upstream sanitizer a no-op.
                //
                // Shaping HERE, not in the transcript — ADR 0054: the wire's shape
                // is corrected where the request is built.
                //
                // Deliberately narrow, and pinned by the tests below:
                //   * only a `Text` that is empty-ish / the placeholder, AND only
                //     on a message that carries `tool_calls`, is omitted;
                //   * a tool-call-less assistant message keeps its `"content": ""`
                //     (that shape is the transcript's, and issue #64's
                //     `handle_empty_turn` already retries such a turn instead of
                //     letting it round-trip);
                //   * `Blocks` is untouched (an array fails LiteLLM's `str` check);
                //   * a `tool` message's `"content"` is REQUIRED to pair with its
                //     `tool_call_id`, so it is never dropped — but (issue #148) an
                //     EMPTY one is REPLACED with `TOOL_EMPTY_OUTPUT_PLACEHOLDER` by
                //     `tool_content_wire`, because LiteLLM → Vertex Claude rejects
                //     an empty `tool_result` text block under prompt caching.
                let empty_text_with_calls = m.tool_calls.is_some()
                    && match &m.content {
                        MessageContent::Text(t) => content_is_effectively_empty(t),
                        MessageContent::Blocks(_) => false,
                    };
                if m.role == ChatRole::Tool {
                    // (issue #148) Never an empty `""` / empty text part: the
                    // placeholder REPLACES it. Never omitted either — a `tool`
                    // message's `content` pairs with its `tool_call_id`.
                    obj.insert("content".to_string(), tool_content_wire(&m.content));
                } else if !empty_text_with_calls {
                    obj.insert("content".to_string(), m.content.to_wire());
                }
                if let Some(id) = &m.tool_call_id {
                    obj.insert("tool_call_id".to_string(), Value::String(id.clone()));
                }
                if let Some(calls) = &m.tool_calls {
                    obj.insert(
                        "tool_calls".to_string(),
                        Value::Array(
                            calls
                                .iter()
                                .map(|tc| {
                                    serde_json::to_value(WireToolCall {
                                        id: &tc.id,
                                        name: &tc.name,
                                        arguments: &tc.arguments,
                                    })
                                    .expect("JSON serialization cannot fail")
                                })
                                .collect(),
                        ),
                    );
                }
                Value::Object(obj)
            }),
    );
    let mut body = json!({
        "model": req.model,
        "messages": Value::Array(messages),
        "stream": req.options.stream,
    });
    // An OpenAI-compatible stream carries NO `usage` chunk unless the
    // request asks for it — and a usage-less session is worse than a
    // cosmetic problem: the `AgentLoop`'s `last_context_tokens` and the
    // `Compactor`'s usage ANCHOR are BOTH fed by the `Usage` event, so
    // without it the context bar freezes at its first estimate and
    // auto-compaction can NEVER trip (an unbounded transcript until the
    // provider 400s). Streaming-only: OpenAI rejects `stream_options`
    // with `stream: false`.
    if req.options.stream && ask_usage {
        body["stream_options"] = json!({ "include_usage": true });
    }
    if !req.tools.is_empty() {
        body["tools"] = req
            .tools
            .iter()
            .map(|t| {
                json!({
                    "type": "function",
                    "function": {
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.parameters,
                    },
                })
            })
            .collect::<Vec<_>>()
            .into();
    }
    if let Some(t) = req.options.temperature {
        body["temperature"] = json!(t);
    }
    if let Some(m) = req.options.max_tokens {
        body["max_tokens"] = json!(m);
    }
    // Vendor quirk (GPT-5.5+ over Chat Completions — the OpenAI API rejects
    // `reasoning_effort` alongside function tools: "Function tools with
    // reasoning_effort are not supported"). Suppressed for the `gpt-5.5`
    // family WHEN THE REQUEST CARRIES TOOLS; the Responses wire accepts both
    // (which is exactly why responses-mode models derive there — see
    // `is_gpt_5_5_or_newer_completions_quirk`). A suppressed level means
    // "provider default" for that turn — what the 400 would force anyway.
    //
    // THE GATE IS EXACT (plan VF#5b): it fires ONLY on the Chat Completions
    // wire — this is `OpenAiCompatibleProvider`'s ONE body builder and
    // `responses.rs` has its own `responses_request_body` (it never calls
    // this function), so `reasoning` on the Responses wire is untouched.
    // Predicate: `is_gpt_5_5_or_newer_completions_quirk(&req.model)
    // && !req.tools.is_empty()`.
    let suppress_reasoning =
        is_gpt_5_5_or_newer_completions_quirk(&req.model) && !req.tools.is_empty();
    if let Some(r) = &req.options.reasoning_effort {
        if !suppress_reasoning {
            body["reasoning_effort"] = json!(r);
        }
    }
    body
}

/// The GPT-5.5+ Chat-Completions quirk family (T3b / #131): a CONSERVATIVE
/// model-name prefix list. `req.model` is the catalog's BARE id (the loop's
/// `model_request` uses `model.id`), matched case-insensitively.
///
/// Deliberately narrow: the `gpt-5.5` family (plus the `gpt-5.6` / `gpt-5.7`
/// minors if they appear) and NOTHING else — a future `gpt-6` or a renamed
/// family is NOT blindly matched; extending the list is this one line. No other
/// model-name branching exists in this file (the wire is derived, not guessed).
fn is_gpt_5_5_or_newer_completions_quirk(model: &str) -> bool {
    const PREFIXES: [&str; 3] = ["gpt-5.5", "gpt-5.6", "gpt-5.7"];
    let lower = model.to_ascii_lowercase();
    PREFIXES.iter().any(|p| lower.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::super::test_util::{chat_message, collect, keys_of_names};
    use super::super::types::{ChatMessage, ChatRole, MessageContent, ModelOptions, ToolSpec};
    // The cap on `ArgumentDefect::raw`, asserted by name rather than by a
    // literal so a change to the constant reddens the tests instead of quietly
    // making their fixtures shorter than the bound.
    use super::super::types::MAX_DEFECT_RAW_BYTES;
    use super::*;
    use crate::tools::{ContentBlock, ImageRef};
    // Test-only (the raw-server request counter): importing it at the module
    // head would be an unused import in the non-test build.
    use std::sync::atomic::AtomicU32;

    /// Build an `SseStream` over RAW byte chunks (the `&str` helper below
    /// cannot split a multi-byte codepoint mid-byte — `&str` is valid
    /// UTF-8; this one can).
    fn sse_stream_bytes(chunks: &[Vec<u8>]) -> SseStream {
        let data: Vec<Vec<u8>> = chunks.to_vec();
        let raw: BoxStream<'static, Result<Vec<u8>, reqwest::Error>> =
            futures_util::stream::iter(data.into_iter().map(Ok)).boxed();
        SseStream::new(raw)
    }

    /// Build an `SseStream` over canned raw chunks (no HTTP).
    fn sse_stream(chunks: &[&str]) -> SseStream {
        // Owned data so the stream is `'static` (independent of `chunks`).
        let data: Vec<Vec<u8>> = chunks.iter().map(|c| c.as_bytes().to_vec()).collect();
        sse_stream_bytes(&data)
    }

    /// The message helpers are PURE `-> String`, which is the whole reason they
    /// exist (`settled_with_nothing_dispatched` states it): every other `harness: `
    /// site in the engine is an `eprintln!` inline in a `&mut self` method and
    /// therefore untestable, since `[dev-dependencies]` carries no stderr-capture
    /// crate. This pins the three facts the nameless line must name, the one it
    /// must NEVER name, and the sanitizer that keeps a provider-supplied `id` from
    /// forging a line in `diagnostics.log`.
    #[test]
    fn the_nameless_message_names_index_id_and_argument_length() {
        // The index and the byte count are deliberately DIFFERENT numbers: with
        // both at the same value, an implementation that swapped the two fields
        // would satisfy both assertions below.
        let args = "{\"path\":\"/tmp/x\"}";
        let msg = tool_call_dropped_with_no_name("openai", "flush", 7, Some("call_9"), args);
        assert_eq!(args.len(), 17, "the fixture's own byte count");
        assert!(
            msg.contains("index=7"),
            "the index — which of the stream's calls was lost; got {msg:?}"
        );
        assert!(
            msg.contains("id=\"call_9\""),
            "the id, quoted (`{{:?}}`) so an empty or odd one still reads as a \
             field; got {msg:?}"
        );
        assert!(
            msg.contains("args_bytes=17"),
            "the argument buffer's LENGTH — a call that streamed 200 bytes of \
             arguments is a different incident from one that streamed none; got \
             {msg:?}"
        );
        // The house style, and the payload rule, in one assertion each.
        assert!(
            msg.contains('—'),
            "the consequence clause is introduced by an em dash like every other \
             `harness: ` line; got {msg:?}"
        );
        assert!(
            !msg.starts_with("harness:"),
            "the helper answers what `record` takes — the call site adds the \
             `harness: ` prefix for the stderr half; got {msg:?}"
        );
        assert!(
            !msg.contains(args),
            "the ARGUMENTS themselves never ride the line: they are model output, \
             and `diagnostics`' rule is not a model answer — only their length \
             does; got {msg:?}"
        );

        // A missing `id` (a proxy that sent none) is an empty field, not a
        // fabricated one and not a panic.
        let msg = tool_call_dropped_with_no_name("anthropic", "flush", 0, None, "");
        assert!(
            msg.contains("id=\"\" args_bytes=0"),
            "no id is reported as no id, and an empty buffer as zero bytes — the \
             helper invents nothing; got {msg:?}"
        );
    }

    /// `acc.id` is THIRD-PARTY text — it comes off the provider's wire — and
    /// `diagnostics.log` is newline-delimited, so an unsanitised `\n` in it FORGES
    /// A LINE in a file a supporter reads. `provider/mod.rs` sanitises the
    /// third-party `m.id` for exactly this reason and this reuses that sanitizer.
    #[test]
    fn a_provider_supplied_id_cannot_forge_a_diagnostics_line() {
        let msg = tool_call_dropped_with_no_name(
            "openai",
            "flush",
            0,
            Some("x\n1700000000000 provider wire=litellm model=evil base=http://x"),
            "{}",
        );
        // The load-bearing assertion: no REAL newline anywhere in the payload.
        // (The `{:?}` that quotes the field would escape one anyway — which is
        // why the next assertion checks the sanitizer RAN rather than trusting
        // the quoting to hide the damage. Two mechanisms, and the test proves the
        // first one is live.)
        assert!(
            !msg.contains('\n'),
            "the payload is ONE line — a forged second line would be attributed \
             to this crate by anyone reading the file; got {msg:?}"
        );
        assert!(
            msg.contains("\"x 1700000000000"),
            "the newline was REPLACED BY A SPACE by `one_field_per_line` (not \
             merely escaped by the `{{:?}}`), so the sanitizer is live at this call \
             site and a future refactor that drops the call reddens this; got \
             {msg:?}"
        );
        // The same for a carriage return and the Unicode line separators, which
        // `one_field_per_line` also covers.
        for hostile in ["a\r\nb", "a\u{2028}b", "a\t\u{0}b"] {
            let msg = tool_call_dropped_with_no_name("openai", "flush", 0, Some(hostile), "{}");
            assert!(
                !msg.contains('\n') && !msg.contains('\r'),
                "{hostile:?} cannot break the line either; got {msg:?}"
            );
        }
    }

    /// The latch message: the two facts that say HOW MANY calls were lost and
    /// whether any of them was named — the second separates "the provider never
    /// named it" (the other line reports that precisely) from "a complete call was
    /// simply never flushed".
    #[test]
    fn the_latch_message_names_the_count_and_whether_any_call_was_named() {
        let msg = tool_calls_dropped_at_stream_error("responses", "transport-error", 3, false);
        assert!(
            msg.contains("in_flight=3"),
            "the COUNT is the fact that makes the loss visible at all; got {msg:?}"
        );
        assert!(
            msg.contains("named_any=false"),
            "whether any acc had a name; got {msg:?}"
        );
        assert!(
            msg.contains("parser=responses") && msg.contains("stage=transport-error"),
            "the parser and the arm, so three wires' lines stay separable; got \
             {msg:?}"
        );
        assert!(
            msg.contains('—') && !msg.starts_with("harness:"),
            "the em-dash consequence clause, and the prefix-free form `record` \
             takes; got {msg:?}"
        );
    }

    /// The same, with a TRANSPORT failure as the LAST item of the raw stream —
    /// the shape `poll_next`'s `Poll::Ready(Some(Err(e)))` arm sees (a
    /// `read_timeout` on a stalled provider, a reset connection). The helper
    /// above cannot express it: it maps every chunk to `Ok`.
    fn sse_stream_failing(chunks: &[&str]) -> SseStream {
        let mut data: Vec<Result<Vec<u8>, reqwest::Error>> =
            chunks.iter().map(|c| Ok(c.as_bytes().to_vec())).collect();
        data.push(Err(transport_error()));
        let raw: BoxStream<'static, Result<Vec<u8>, reqwest::Error>> =
            futures_util::stream::iter(data).boxed();
        SseStream::new(raw)
    }

    /// A real `reqwest::Error`, built the only way a test can without a socket:
    /// `http://` has an empty host, so `RequestBuilder::build` answers `Err`
    /// with a `Builder`-kind error. All the arm under test does with the value is
    /// format `{e}` into its own `Retryable`, so the KIND is irrelevant — what the
    /// fixture needs is an `Err` item AFTER a chunk was consumed.
    fn transport_error() -> reqwest::Error {
        reqwest::Client::new()
            .get("http://")
            .build()
            .expect_err("`http://` has no host, so the request cannot be built")
    }

    // ── (supervisor-log diagnostics) the tool call the parser discarded ─────
    //
    // Every tool-call DISCARD on this wire was silent — no `eprintln!`, no
    // `record`, no event frame, no tool-error result — so a turn that dispatched
    // nothing settled as a success with no line anywhere saying a call had been
    // dropped. The settle-site line (Task 2) says a call was STREAMED and never
    // dispatched and ends "where the call went is the provider parser's account";
    // these are the lines that answer it.
    //
    // # What these tests can and cannot assert
    //
    // The `diagnostics::record` half, on the recorded file's bytes. The
    // `eprintln!` half is NOT assertable from a lib unit test and this does not
    // pretend otherwise — it is `provider/mod.rs`'s
    // `the_chosen_wire_is_logged_at_construction` limit, restated rather than
    // papered over: the stderr line's only production reader is the Worker-stderr
    // drain task in `worker/client.rs`, which needs a spawned Worker process. The
    // stderr half is covered here by carrying the SAME payload, not by an
    // assertion on its bytes.

    /// The stems of EVERY line this work adds, on ANY of the three wires. The
    /// healthy-turn test asserts none of them appears, so its empty assertion
    /// guards against instrumenting a site that fires on a GOOD turn — including
    /// one in a sibling parser whose code this fixture happens to reach.
    const DISCARD_STEMS: [&str; 2] = [
        "tool call dropped with no name",
        "tool calls dropped at a stream error",
    ];

    /// The recorded lines carrying one of those stems — the assertion surface.
    /// Filtered by stem rather than counted whole, because `diagnostics` is
    /// process-global: a sibling test that reaches `record` without the env lock
    /// can append its own line here (the `provider wire=` construction line,
    /// e.g.), and it must neither satisfy nor spoil these.
    fn discard_lines(lines: &[String]) -> Vec<String> {
        lines
            .iter()
            .filter(|l| DISCARD_STEMS.iter().any(|stem| l.contains(stem)))
            .cloned()
            .collect()
    }

    /// How many of `lines` END with `want` — `record` prefixes `<epoch-millis> `,
    /// so the match is a suffix match (as `settle_diagnostics.rs` and
    /// `provider/mod.rs` both do it).
    fn ending_with(lines: &[String], want: &str) -> usize {
        lines.iter().filter(|l| l.ends_with(want)).count()
    }

    /// Arms the process-global diagnostics channel at a fresh scratch dir for ONE
    /// test and disables it again on the way out — the
    /// `loop/tests/settle_diagnostics.rs` pair, folded into ONE guard.
    ///
    /// The fold is the point: as two locals the dir can drop BEFORE the global is
    /// cleared, and the next `record` anywhere in the process then
    /// `create_dir_all`s the removed dir back into existence and writes into it
    /// for the rest of the run. `Drop::drop` clears the global first, by
    /// construction.
    struct ArmedDiagnostics {
        dir: crate::test_support::ScratchDir,
    }
    impl Drop for ArmedDiagnostics {
        fn drop(&mut self) {
            crate::diagnostics::init(None);
        }
    }

    /// Arm the channel. Every caller holds `test_support::env_lock()` across the
    /// call AND its assertions — the contract `diagnostics` states for its
    /// process-global target. The lock is taken ONCE per test: `env_lock` is
    /// non-reentrant and a second call inside one test self-deadlocks.
    fn arm_diagnostics(tag: &str) -> ArmedDiagnostics {
        let dir = crate::test_support::ScratchDir::in_env_temp("openai-discard-diag-", tag);
        crate::diagnostics::init(Some(dir.to_path_buf()));
        ArmedDiagnostics { dir }
    }

    /// The armed file's lines. A missing file means nothing was recorded, which is
    /// a legitimate answer for the negative tests (`record` creates the file on
    /// its first write).
    fn recorded_lines(dir: &std::path::Path) -> Vec<String> {
        let path = dir.join(crate::diagnostics::FILE_NAME);
        match std::fs::read_to_string(&path) {
            Ok(text) => text.lines().map(str::to_string).collect(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => panic!("the scratch diagnostics file is readable: {e}"),
        }
    }

    /// Truncate the armed file so each assertion is proven by ITS OWN line (the
    /// `provider/mod.rs::reset_diagnostics_file` precedent).
    fn reset_diagnostics_file(dir: &std::path::Path) {
        let path = dir.join(crate::diagnostics::FILE_NAME);
        match std::fs::write(&path, "") {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => panic!("the scratch diagnostics file can be truncated: {e}"),
        }
    }

    /// One `chat/completions` chunk carrying a single `tool_calls` fragment.
    ///
    /// Built with `json!` rather than the hand-escaped literals the neighbouring
    /// fixtures use, for ONE reason: the expected line names `args_bytes`, the
    /// BYTE length of the text the acc ends up holding, and an escaped literal
    /// makes that number a claim about my escaping rather than about the data.
    /// `json!` makes the fixture's argument text byte-identical to the constant
    /// the assertion quotes.
    fn tool_call_chunk(arguments: &str, id: Option<&str>, name: Option<&str>) -> String {
        let mut call = serde_json::Map::new();
        call.insert("index".to_string(), json!(0));
        if let Some(id) = id {
            call.insert("id".to_string(), json!(id));
        }
        let mut function = serde_json::Map::new();
        if let Some(name) = name {
            function.insert("name".to_string(), json!(name));
        }
        function.insert("arguments".to_string(), json!(arguments));
        call.insert("function".to_string(), Value::Object(function));
        format!(
            "data: {}\n\n",
            json!({ "id": "c1", "choices": [ { "index": 0,
                "delta": { "tool_calls": [ Value::Object(call) ] } } ] })
        )
    }

    /// The argument text every fixture below streams. The nameless fixture splits
    /// it across two chunks; the byte length is what the expected line names.
    const ARG_TEXT: &str = "{\"path\":\"/x\"}";

    /// The EXACT payload for a nameless acc dropped at the flush — spelled out in
    /// full, deliberately NOT re-derived from the message helper. A test that
    /// called the helper to build its own expectation would pass whatever the
    /// helper chose to say; a literal reddens when the sentence changes.
    const WANT_NAMELESS: &str = "tool call dropped with no name: parser=openai \
         stage=flush index=0 id=\"call_x\" args_bytes=13 — a call with no name \
         cannot be dispatched, so the model's call is lost and the turn settles \
         without it";

    /// The EXACT payload for the call in flight when the stream dies on the error
    /// latch. `stage` names the arm, so the two latch sites stay distinguishable
    /// in a file a supporter reads end to end.
    const WANT_LATCH_INSTREAM: &str = "tool calls dropped at a stream error: \
         parser=openai stage=in-stream-error in_flight=1 named_any=true — the \
         stream-end flush is unreachable once the stream is exhausted, so a call \
         the model had already streamed was lost";

    const WANT_LATCH_TRANSPORT: &str = "tool calls dropped at a stream error: \
         parser=openai stage=transport-error in_flight=1 named_any=true — the \
         stream-end flush is unreachable once the stream is exhausted, so a call \
         the model had already streamed was lost";

    /// THE defect on this wire: a `tool_calls` fragment stream that never carries
    /// a `function.name`. The acc is assembled, both argument fragments arrive, and
    /// the flush drops the call in silence — `acc.name` is `None`, the `continue`
    /// swallows it, and nothing anywhere records that the model made a call.
    ///
    /// The `record` half is the assertion that reddens. The "no `ToolCall`" half is
    /// a PIN of the pre-existing behaviour the new line is bolted to (a call with
    /// no name could never be dispatched, and still cannot), and its witness is the
    /// two deltas — which prove the fragments reached the acc, so the recorded line
    /// is credited to a DISCARD and not to a script that streamed nothing.
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn a_tool_call_with_no_name_is_dropped_and_the_drop_is_recorded() {
        let _guard = crate::test_support::env_lock();
        let armed = arm_diagnostics("nameless");
        reset_diagnostics_file(armed.dir.path());

        // The fixture's argument text is exactly `ARG_TEXT`, in two fragments —
        // so the `args_bytes` the expected line names is 13 by construction, and
        // the assertion below is checking the LINE, not my arithmetic.
        assert_eq!(ARG_TEXT.len(), 13, "the number the expected line quotes");
        let events = collect(sse_stream(&[
            &tool_call_chunk("{\"pa", Some("call_x"), None),
            &tool_call_chunk("th\":\"/x\"}", None, None),
            "data: {\"id\":\"c1\",\"choices\":[{\"index\":0,\"delta\":{},\"\
             finish_reason\":\"tool_calls\"}]}\n\n",
            "data: [DONE]\n\n",
        ]))
        .await;

        // The witness: the fragments arrived and were accumulated — the acc
        // existed, with arguments in it — so the absence below is the DISCARD and
        // not an empty accumulator.
        let deltas = events
            .iter()
            .filter(|e| matches!(e, ProviderEvent::ToolCallDelta(_)))
            .count();
        assert_eq!(
            deltas, 2,
            "both argument fragments reached the acc (the drop is downstream of \
             them), got {events:?}"
        );
        // The PIN: the nameless call is not dispatched — unchanged behaviour.
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, ProviderEvent::ToolCall(_))),
            "a call with no name cannot be dispatched, so it is dropped (and \
             always was), got {events:?}"
        );

        let lines = discard_lines(&recorded_lines(armed.dir.path()));
        assert_eq!(
            ending_with(&lines, WANT_NAMELESS),
            1,
            "the discard is recorded EXACTLY ONCE, with no `harness: ` prefix on \
             the `record` half (the `log_wire` convention) and naming the parser, \
             the stage, the index, the id and the argument-buffer length; want a \
             line ending with {WANT_NAMELESS:?}, got:\n{lines:#?}"
        );
    }

    /// The in-stream `error` arm: the HTTP status was 200 and the error is IN the
    /// stream, so the arm sets `exhausted` and pushes the `Error` — and the
    /// stream-end flush sits behind `if !this.finished` inside the
    /// `Poll::Ready(None)` branch that `exhausted` makes UNREACHABLE. A call in
    /// flight at that moment is lost, and until now it was lost silently.
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn an_in_stream_error_with_a_call_in_flight_records_the_drop() {
        let _guard = crate::test_support::env_lock();
        let armed = arm_diagnostics("instream-error");
        reset_diagnostics_file(armed.dir.path());

        let events = collect(sse_stream(&[
            &tool_call_chunk(ARG_TEXT, Some("call_x"), Some("read")),
            "data: {\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n",
        ]))
        .await;

        // The witness: the call streamed (name and all) and the stream really did
        // end on the latch this site logs at.
        assert!(
            matches!(
                &events[events.len() - 1],
                ProviderEvent::Error(ProviderError::Retryable(m)) if m.contains("Overloaded")
            ),
            "the fixture ends on the in-stream error, got {events:?}"
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, ProviderEvent::ToolCall(_))),
            "the flush never runs on this path — that IS the loss being reported, \
             got {events:?}"
        );

        let lines = discard_lines(&recorded_lines(armed.dir.path()));
        assert_eq!(
            ending_with(&lines, WANT_LATCH_INSTREAM),
            1,
            "the error latch reports the call it is about to lose, naming the \
             count; want a line ending with {WANT_LATCH_INSTREAM:?}, got:\n\
             {lines:#?}"
        );
    }

    /// … and the transport-error arm: the same latch, set from `poll_next` (a
    /// `read_timeout` on a stalled provider, a reset connection).
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn a_transport_failure_with_a_call_in_flight_records_the_drop() {
        let _guard = crate::test_support::env_lock();
        let armed = arm_diagnostics("transport-error");
        reset_diagnostics_file(armed.dir.path());

        let events = collect(sse_stream_failing(&[&tool_call_chunk(
            ARG_TEXT,
            Some("call_x"),
            Some("read"),
        )]))
        .await;

        assert!(
            matches!(
                &events[events.len() - 1],
                ProviderEvent::Error(ProviderError::Retryable(m)) if m.contains("stream error")
            ),
            "the fixture ends on the transport error, got {events:?}"
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, ProviderEvent::ToolCall(_))),
            "the transport arm does not flush — the call is lost, got {events:?}"
        );

        let lines = discard_lines(&recorded_lines(armed.dir.path()));
        assert_eq!(
            ending_with(&lines, WANT_LATCH_TRANSPORT),
            1,
            "the transport latch reports the call it is about to lose; want a line \
             ending with {WANT_LATCH_TRANSPORT:?}, got:\n{lines:#?}"
        );
    }

    /// THE GUARD ITSELF, on the latch: an error with NO call in flight records
    /// nothing. This is the assertion that makes `!self.tool_acc.is_empty()`
    /// load-bearing rather than decorative — an in-stream error is an ORDINARY
    /// failure the loop retries, and every one of them would otherwise write a
    /// "tool calls dropped" sentence into the always-on file for a turn that had
    /// no call to lose. `provider/mod.rs`'s construction line fires on every
    /// provider; if this line did too the file would stop being readable end to
    /// end, which is the whole reason the module caps its own volume.
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn a_stream_error_with_nothing_in_flight_records_no_drop() {
        let _guard = crate::test_support::env_lock();
        let armed = arm_diagnostics("error-empty-acc");
        reset_diagnostics_file(armed.dir.path());

        // Text only, then the error — the acc map is NEVER touched, so
        // `tool_acc.len()` is 0 when the latch is set.
        let events = collect(sse_stream(&[
            "data: {\"id\":\"c1\",\"choices\":[{\"index\":0,\"delta\":{\"\
             content\":\"thinking out loud\"}}]}\n\n",
            "data: {\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n",
        ]))
        .await;

        // The witness: the error really did land (the latch WAS reached) and no
        // tool call was ever streamed — so the empty assertion below measures the
        // gate and not a path that never ran.
        assert!(
            matches!(
                &events[events.len() - 1],
                ProviderEvent::Error(ProviderError::Retryable(_))
            ),
            "the fixture reached the error latch, got {events:?}"
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, ProviderEvent::ToolCallDelta(_))),
            "no tool-call fragment arrived, so `tool_acc` is empty at the latch, \
             got {events:?}"
        );

        let lines = discard_lines(&recorded_lines(armed.dir.path()));
        assert!(
            lines.is_empty(),
            "an error with NO call in flight lost nothing, so the gate must hold \
             it shut; got:\n{lines:#?}"
        );
    }

    /// The other half of the guard: the SAME call, the stream ending CLEAN. Here
    /// the flush runs and the call is dispatched, so nothing was lost and the latch
    /// line must not appear. Without this, the new site would fire at the ordinary
    /// end of every stream and the always-on file would carry a failure sentence
    /// for a turn that worked.
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn a_clean_stream_end_with_a_call_in_flight_records_no_drop() {
        let _guard = crate::test_support::env_lock();
        let armed = arm_diagnostics("clean-end");
        reset_diagnostics_file(armed.dir.path());

        let events = collect(sse_stream(&[
            &tool_call_chunk(ARG_TEXT, Some("call_x"), Some("read")),
            "data: [DONE]\n\n",
        ]))
        .await;

        // The witness: the stream ended with no `finish_reason` and the flush ran
        // anyway — the call was dispatched, so there is nothing to report.
        assert!(
            events
                .iter()
                .any(|e| matches!(e, ProviderEvent::ToolCall(_))),
            "a clean end flushes the call — the path the latch line must stay off, \
             got {events:?}"
        );

        let lines = discard_lines(&recorded_lines(armed.dir.path()));
        assert!(
            lines.is_empty(),
            "a stream that ended clean dispatched its call, so no latch line may \
             fire; got:\n{lines:#?}"
        );
    }

    /// … and the same gate at the TRANSPORT latch, whose `tool_acc` is reached by
    /// a different fixture (the `Err` item arrives from `poll_next`, not from
    /// `handle_chunk`) — so the in-stream test above cannot pin it.
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn a_transport_failure_with_nothing_in_flight_records_no_drop() {
        let _guard = crate::test_support::env_lock();
        let armed = arm_diagnostics("transport-empty-acc");
        reset_diagnostics_file(armed.dir.path());

        // Text only, then the transport failure — no `tool_calls` fragment, so the
        // acc map is NEVER touched and `tool_acc.len()` is 0 at the latch.
        let events = collect(sse_stream_failing(&[
            "data: {\"id\":\"c1\",\"choices\":[{\"index\":0,\"delta\":{\"\
             content\":\"thinking out loud\"}}]}\n\n",
        ]))
        .await;

        assert!(
            matches!(
                &events[events.len() - 1],
                ProviderEvent::Error(ProviderError::Retryable(_))
            ),
            "the fixture reached the transport latch, got {events:?}"
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, ProviderEvent::ToolCallDelta(_))),
            "no tool-call fragment arrived, so `tool_acc` is empty at the latch, \
             got {events:?}"
        );

        let lines = discard_lines(&recorded_lines(armed.dir.path()));
        assert!(
            lines.is_empty(),
            "a transport failure with NO call in flight lost nothing, so the gate \
             must hold it shut; got:\n{lines:#?}"
        );
    }

    /// The healthy-turn guard, and the one that keeps this change from becoming
    /// noise: a well-formed tool call, streamed and dispatched, records NOTHING.
    ///
    /// The fixture uses WELL-FORMED arguments on purpose. `parse_arguments`'s
    /// `harness: malformed tool-call arguments` line predates this task and fires
    /// on bad JSON, so a malformed fixture would redden this assertion for a reason
    /// unrelated to the guard. (A NAMELESS call can never double-fire with it — a
    /// nameless call is dropped BEFORE `parse_arguments` is reached.)
    ///
    /// The assertion covers BOTH stems, so it also reddens if the `done`
    /// de-duplication or the placeholder filters are ever instrumented — every one
    /// of which fires on a good turn.
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn a_healthy_tool_call_turn_records_no_drop_line() {
        let _guard = crate::test_support::env_lock();
        let armed = arm_diagnostics("healthy");
        reset_diagnostics_file(armed.dir.path());

        let events = collect(sse_stream(&[
            &tool_call_chunk(ARG_TEXT, Some("call_x"), Some("read")),
            "data: {\"id\":\"c1\",\"choices\":[{\"index\":0,\"delta\":{},\"\
             finish_reason\":\"tool_calls\"}]}\n\n",
            "data: [DONE]\n\n",
        ]))
        .await;

        // The witness: this IS a healthy turn — the call was assembled and
        // dispatched with well-formed arguments, so the empty assertion below
        // measures a guard and not a dead path.
        assert!(
            events.iter().any(|e| matches!(
                e,
                ProviderEvent::ToolCall(t) if t.name == "read" && t.defect.is_none()
            )),
            "the fixture dispatched a complete, well-formed call, got {events:?}"
        );

        let lines = discard_lines(&recorded_lines(armed.dir.path()));
        assert!(
            lines.is_empty(),
            "a turn that streamed and dispatched its call lost nothing, so no \
             discard line may be written; got:\n{lines:#?}"
        );

        // The POSITIVE CONTROL, so the assertion above cannot be vacuous by way of
        // a channel that records nothing at all: the same armed channel takes the
        // same sentence when the guard IS satisfied. If this half stops writing,
        // the empty assertion above has stopped meaning anything.
        crate::diagnostics::record(WANT_NAMELESS);
        let after = discard_lines(&recorded_lines(armed.dir.path()));
        assert_eq!(
            ending_with(&after, WANT_NAMELESS),
            1,
            "the armed channel DOES take this line — so the empty assertion above \
             measured the guard, not a dead sink; got:\n{after:#?}"
        );
    }

    // ── object safety / the seam ───────────────────────────────────────

    /// The `Provider` trait is object-safe (a `Box<dyn Provider>` compiles)
    /// so a second provider (Anthropic) can be added later.
    #[test]
    fn provider_trait_is_object_safe() {
        let provider: Box<dyn Provider> = Box::new(OpenAiCompatibleProvider::new(
            "https://example.com/v1".to_string(),
            "k".to_string(),
        ));
        let _ = provider;
    }

    // ── SSE parsing ────────────────────────────────────────────────────

    // ── (issue #122) the upstream sanitisation placeholder, inbound ─────

    /// (issue #122) The SSE parser is the FILTER OF RECORD: it is the only seam
    /// that sees the whole `delta.content` stream, so a placeholder LiteLLM
    /// SPLIT mid-token across two `delta.content` fragments is reassembled by
    /// the prefix hold and SILENCED before it can become a `TextDelta` — the
    /// loop, the transcript and the UI never see it.
    #[tokio::test]
    async fn sse_streamed_placeholder_content_is_silenced() {
        let events = collect(sse_stream(&[
            // LiteLLM splits the string mid-token across TWO `delta.content`
            // fragments, and the second one carries the `finish_reason`.
            "data: {\"choices\":[{\"delta\":{\"content\":\"[System: Empty message \"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"content\":\"content sanitised to satisfy protocol]\"},\"finish_reason\":\"stop\"}]}\n\n",
        ]))
            .await;
        assert_eq!(
            events,
            vec![ProviderEvent::Done(FinishReason::Stop)],
            "the split placeholder is reconstructed and SILENCED (no `TextDelta`)"
        );
    }

    /// (issue #122) The guard rail of the prefix hold: legitimate streaming text
    /// is untouched. `"he"` is not a prefix of the placeholder, so it is
    /// released on its own chunk exactly as it was before this fix — the split
    /// terminal deltas still reach the UI (the byte-identical common path).
    #[tokio::test]
    async fn sse_does_not_silence_legitimate_content() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[{\"delta\":{\"content\":\"he\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"content\":\"llo\"},\"finish_reason\":\"stop\"}]}\n\n",
        ]))
            .await;
        assert_eq!(
            events,
            vec![
                ProviderEvent::TextDelta("he".to_string()),
                ProviderEvent::TextDelta("llo".to_string()),
                ProviderEvent::Done(FinishReason::Stop),
            ],
            "a run that cannot be the placeholder is released per chunk, \
             byte-identical to the pre-fix stream (the `he`/`llo` split reaches the UI)"
        );
    }

    /// (issue #122) The FLUSH SEAM, loss half: a legitimate message that merely
    /// STARTS like the placeholder (here, a bare `"["`) is held as a strict
    /// prefix, and the stream then ends WITHOUT ever diverging it. The held head
    /// is RELEASED at the stream tail — never silently dropped — and the
    /// synthesized `Done` follows it (so `poll_next` never returns `None` with
    /// text still held).
    #[tokio::test]
    async fn a_held_placeholder_prefix_is_released_at_the_stream_tail() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[{\"delta\":{\"content\":\"[\"}}]}\n\n",
        ]))
        .await;
        assert_eq!(
            events,
            vec![
                ProviderEvent::TextDelta("[".to_string()),
                // No `finish_reason` ever arrived, so the tail synthesizes the
                // `Done(Error)` (the pre-existing behaviour) — AFTER the text.
                ProviderEvent::Done(FinishReason::Error),
            ],
            "the held head of a legitimate `[`-starting message is released at \
             stream end, not lost (the recorded trade-off is DELAY, never loss)"
        );
    }

    /// (issue #122) The FLUSH SEAM, diverge half, plus the ordering rule: a run
    /// that starts like the placeholder and then diverges is released as ONE
    /// `TextDelta` (the coalesced head) BEFORE the events that arrived after it
    /// — here the `finish_reason` chunk's `Done`, and a `usage`-only chunk that
    /// cannot carry content. The banner QUOTED inside a longer line is the
    /// infinitely-likely user case this pins: it can never be a strict prefix of
    /// the placeholder, so it streams untouched.
    #[tokio::test]
    async fn a_diverged_held_prefix_is_released_in_arrival_order() {
        let events = collect(sse_stream(&[
            // A strict prefix — held.
            "data: {\"choices\":[{\"delta\":{\"content\":\"[System: Empty\"}}]}\n\n\
             // A `usage`-only chunk: it ends the text run, so the held head is
             // released BEFORE the `Usage` (arrival order preserved).
             data: {\"choices\":[{\"delta\":{}}],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":1}}\n\n\
             // The line that turns it into a quoted banner: released as-is.
             data: {\"choices\":[{\"delta\":{\"content\":\" message content sanitised to satisfy protocol] means what?\"},\"finish_reason\":\"stop\"}]}\n\n",
        ]))
            .await;
        assert_eq!(
            events,
            vec![
                ProviderEvent::TextDelta("[System: Empty".to_string()),
                ProviderEvent::Usage(
                    Usage {
                        input_tokens: 1,
                        output_tokens: 1
                    },
                    None
                ),
                ProviderEvent::TextDelta(
                    " message content sanitised to satisfy protocol] means what?".to_string()
                ),
                ProviderEvent::Done(FinishReason::Stop),
            ],
            "a banner quoted inside a longer line is NEVER silenced, and held \
             text keeps its position in the event order (got {events:?})"
        );
    }

    /// (issue #122) The third split shape: the placeholder arrives in THREE
    /// fragments, and a real message's tail follows the silenced run in the same
    /// stream. The placeholder is dropped, the real text survives, in order.
    #[tokio::test]
    async fn a_three_way_split_placeholder_is_silenced_and_the_real_tail_survives() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[{\"delta\":{\"content\":\"[Sys\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"content\":\"tem: Empty message content sa\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"content\":\"nitised to satisfy protocol]\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"content\":\"the real answer\"},\"finish_reason\":\"stop\"}]}\n\n",
        ]))
            .await;
        assert_eq!(
            events,
            vec![
                ProviderEvent::TextDelta("the real answer".to_string()),
                ProviderEvent::Done(FinishReason::Stop),
            ],
            "the three-way split placeholder is silenced; the text after it \
             survives (got {events:?})"
        );
    }

    /// (issue #122) The DON'T-FILTER-TOO-MUCH rail at the byte level: a
    /// whitespace-only delta is a chunk providers really send between words, so
    /// the SSE seam releases it rather than dropping it (the streaming drop sites
    /// key on the PLACEHOLDER, never on emptiness — see
    /// `content_is_the_sanitise_placeholder`). Dropping `" "` would weld two
    /// words into one in the transcript.
    #[tokio::test]
    async fn a_whitespace_only_delta_is_released_not_dropped() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"content\":\" \"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"content\":\"world\"},\"finish_reason\":\"stop\"}]}\n\n",
        ]))
            .await;
        let text: String = events
            .iter()
            .filter_map(|e| match e {
                ProviderEvent::TextDelta(t) => Some(t.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            text, "hello world",
            "the space between the words survives the filter (got {events:?})"
        );
    }

    /// (issue #122) The predicate pair, pinned directly: the exact placeholder
    /// (bare, padded, or markdown-decorated) is the placeholder; a longer line
    /// that quotes it, a strict PREFIX of it, and an empty string are not. The
    /// prefix case is the whole reason the SSE seam holds instead of matching
    /// per-chunk, and the empty case is the reason the streaming sites must not
    /// use `content_is_effectively_empty`.
    #[test]
    fn the_placeholder_predicate_is_exact_and_never_matches_a_prefix() {
        assert!(content_is_the_sanitise_placeholder(
            EMPTY_CONTENT_SANITISE_PLACEHOLDER
        ));
        assert!(
            content_is_the_sanitise_placeholder(&format!(
                "  {EMPTY_CONTENT_SANITISE_PLACEHOLDER}\n"
            )),
            "surrounding whitespace is decoration"
        );
        assert!(
            content_is_the_sanitise_placeholder(&format!("*{EMPTY_CONTENT_SANITISE_PLACEHOLDER}*")),
            "markdown emphasis around the banner is decoration"
        );
        // NOT the placeholder: a strict prefix (the split head — the SSE seam
        // HOLDS this rather than matching or dropping it), a longer line that
        // quotes it, and emptiness.
        assert!(!content_is_the_sanitise_placeholder("[Sys"));
        assert!(!content_is_the_sanitise_placeholder(&format!(
            "what does {EMPTY_CONTENT_SANITISE_PLACEHOLDER} mean?"
        )));
        assert!(!content_is_the_sanitise_placeholder(""));
        assert!(!content_is_the_sanitise_placeholder("   "));
        // `content_is_effectively_empty` is the WHOLE-VALUE predicate: it adds
        // emptiness (the outbound guard and the subagent guards) and keeps the
        // exact-match property.
        assert!(content_is_effectively_empty(""));
        assert!(content_is_effectively_empty(" \n "));
        assert!(content_is_effectively_empty(
            EMPTY_CONTENT_SANITISE_PLACEHOLDER
        ));
        assert!(!content_is_effectively_empty("[Sys"));
        assert!(!content_is_effectively_empty("real text"));
    }

    #[tokio::test]
    async fn sse_content_and_finish_reason() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[{\"delta\":{\"content\":\"He\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"content\":\"llo\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
             data: [DONE]\n\n",
        ]))
        .await;
        assert_eq!(
            events,
            vec![
                ProviderEvent::TextDelta("He".to_string()),
                ProviderEvent::TextDelta("llo".to_string()),
                ProviderEvent::Done(FinishReason::Stop),
            ]
        );
    }

    /// (Finding 1) An in-stream `error` chunk on the chat-completions wire
    /// is a REAL tier, not a fabricated one. Until the parser had an error
    /// arm this chunk was discarded at the `choices` deref (an `error`
    /// chunk carries no `choices`), the stream end synthesized
    /// `Done(FinishReason::Error)`, and `turn.rs` turned that into
    /// `Retryable("the model stream ended without a finish_reason")` — 4
    /// doomed ladder retries against a key that cannot become valid. The
    /// Anthropic wire reports the same body as `Auth` in ONE call, and the
    /// settings UI keys off the auth tier.
    #[tokio::test]
    async fn sse_mid_stream_auth_error_is_reported() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[],\"error\":{\"type\":\"authentication_error\",\"message\":\"Bad key\"}}\n\n",
        ]))
        .await;
        assert_eq!(
            events,
            vec![ProviderEvent::Error(ProviderError::Auth(
                "authentication_error: Bad key".to_string()
            ))],
            "an in-stream `error` chunk is a real `Auth` tier, terminal \
             (no synthesized `Done`, no retryable fabrication)"
        );
        // The message survives the classification (the UI shows it).
        match &events[0] {
            ProviderEvent::Error(ProviderError::Auth(msg)) => {
                assert!(msg.contains("Bad key"), "got {msg:?}");
            }
            other => panic!("expected an Auth error, got {other:?}"),
        }
    }

    /// (ADR 0045) The overflow half of the same arm: an over-window prompt
    /// reported INSIDE the stream must reach the loop as
    /// [`ProviderError::ContextOverflow`], which `retry.rs`'s
    /// `context_overflow_is_never_retried` forbids the ladder from touching
    /// (the loop compacts in the turn instead). The `is_context_overflow_text`
    /// check runs BEFORE the `kind` match, so a `Fatal`-looking
    /// `invalid_request_error` kind keeps the overflow tier.
    #[tokio::test]
    async fn sse_mid_stream_context_overflow_is_reported() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[],\"error\":{\"type\":\"invalid_request_error\",\"message\":\"prompt is too long: 213462 tokens > 200000 maximum\"}}\n\n",
        ]))
        .await;
        assert_eq!(
            events,
            vec![ProviderEvent::Error(ProviderError::ContextOverflow(
                "invalid_request_error: prompt is too long: 213462 tokens > 200000 maximum"
                    .to_string()
            ))],
            "an in-stream overflow is the overflow tier (ADR 0045) — the \
             loop compacts it in the turn, the ladder never re-issues it"
        );
        match &events[0] {
            ProviderEvent::Error(ProviderError::ContextOverflow(msg)) => {
                assert!(msg.contains("prompt is too long"), "got {msg:?}");
            }
            other => panic!("expected a ContextOverflow error, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn sse_reasoning_deltas() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"think\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"content\":\"done\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
        ]))
        .await;
        assert_eq!(
            events,
            vec![
                ProviderEvent::ThinkingDelta("think".to_string()),
                ProviderEvent::TextDelta("done".to_string()),
                ProviderEvent::Done(FinishReason::Stop),
            ]
        );
    }

    /// A single chunk can carry BOTH a `reasoning` fragment and a
    /// `content` fragment (some providers batch the thinking's tail with
    /// the text's head — the transition chunk). The thinking block
    /// PRECEDES the text block in the model's output, so the
    /// `ThinkingDelta` must be emitted BEFORE the `TextDelta` — the
    /// reverse order makes the frontend start the text block first and
    /// file the thinking's tail under a SECOND thinking block (the
    /// "missing last word" bug).
    #[tokio::test]
    async fn sse_chunk_with_reasoning_and_content_orders_thinking_first() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"Fedora.\",\"content\":\"This project\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"content\":\" builds\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
        ]))
        .await;
        assert_eq!(
            events,
            vec![
                ProviderEvent::ThinkingDelta("Fedora.".to_string()),
                ProviderEvent::TextDelta("This project".to_string()),
                ProviderEvent::TextDelta(" builds".to_string()),
                ProviderEvent::Done(FinishReason::Stop),
            ]
        );
    }

    #[tokio::test]
    async fn sse_tool_call_fragments_accumulate() {
        // `name` and `arguments` split across chunks (as the real API
        // streams them); the `id` arrives only in the first fragment.
        let events = collect(sse_stream(&[
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"function\":{\"name\":\"re\"}}]}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"ad\",\"arguments\":\"{\"}}]}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"path\\\": \\\"/x\\\"}\"}}]}}]}\n\n\
             data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n",
        ]))
        .await;
        // Three `ToolCallDelta`s, then the accumulated `ToolCall`, then
        // `Done(ToolCalls)` — the `ToolCall` precedes the `Done`.
        assert_eq!(
            events,
            vec![
                ProviderEvent::ToolCallDelta(ToolCallDelta {
                    index: 0,
                    id: Some("call_1".to_string()),
                    name: Some("re".to_string()),
                    arguments: None,
                }),
                ProviderEvent::ToolCallDelta(ToolCallDelta {
                    index: 0,
                    id: None,
                    name: Some("ad".to_string()),
                    arguments: Some("{".to_string()),
                }),
                ProviderEvent::ToolCallDelta(ToolCallDelta {
                    index: 0,
                    id: None,
                    name: None,
                    arguments: Some("\"path\": \"/x\"}".to_string()),
                }),
                ProviderEvent::ToolCall(ToolCall {
                    id: "call_1".to_string(),
                    name: "read".to_string(),
                    arguments: json!({ "path": "/x" }),
                    defect: None,
                }),
                ProviderEvent::Done(FinishReason::ToolCalls),
            ]
        );
    }

    /// Exactly-once `Usage` on the openai wire (#108): a proxy that
    /// re-sends the trailing `usage` chunk must not push a second frame
    /// the cost roll-up would sum as money that was not spent.
    ///
    /// The SECOND `usage` chunk ALSO carries a `choices[0].delta.content`
    /// and a `finish_reason` — so a guard written as an early `return`
    /// from `handle_chunk` (which would exit PAST the `choices[0].delta`
    /// handling and the `finish_reason` flush + `Done` that follow the
    /// usage block) fails this pin on the MISSING `TextDelta` / `Done`,
    /// not merely on the `Usage` count. A `Usage`-count-only pin passes
    /// against that buggy guard; the full-vector assert is what makes
    /// this a real pin.
    #[tokio::test]
    async fn sse_usage_emitted_once_from_two_chunks() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":5}}\n\n\
             data: {\"choices\":[{\"delta\":{\"content\":\"hi\"},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":5}}\n\n",
        ]))
        .await;
        // ONE `Usage` frame, then the text, then the `Done` — nothing
        // dropped, nothing doubled.
        assert_eq!(
            events,
            vec![
                ProviderEvent::Usage(
                    Usage {
                        input_tokens: 10,
                        output_tokens: 5,
                    },
                    None
                ),
                ProviderEvent::TextDelta("hi".to_string()),
                ProviderEvent::Done(FinishReason::Stop),
            ],
            "two `usage` chunks emit ONE Usage and lose no delta/`Done` (got {events:?})"
        );
    }

    #[tokio::test]
    async fn sse_usage_chunk() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[{\"delta\":{\"content\":\"x\"}}]}\n\n\
             data: {\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":5}}\n\n\
             data: [DONE]\n\n",
        ]))
        .await;
        // No `finish_reason` on the wire: a synthetic `Done(Error)` closes
        // the stream (the `Usage` still arrives).
        assert_eq!(
            events,
            vec![
                ProviderEvent::TextDelta("x".to_string()),
                ProviderEvent::Usage(
                    Usage {
                        input_tokens: 10,
                        output_tokens: 5,
                    },
                    None
                ),
                ProviderEvent::Done(FinishReason::Error),
            ]
        );
    }

    /// (ADR 0046) The ANTI-DOUBLE-COUNT pin. On this wire `prompt_tokens`
    /// is ALREADY the whole prompt — cached tokens included — and
    /// `prompt_tokens_details.cached_tokens` is a SUBSET of it, so the
    /// count passes through UNCHANGED and the detail is NOT read at all.
    /// (The Anthropic wire reports its cache fields as DISJOINT parts and
    /// DOES sum them; copying that "for consistency" here would add the
    /// entire cached prefix a second time, over-read the **Anchor** and
    /// make compaction arrive EARLY — that tempting edit is exactly what
    /// this test exists to break.)
    #[tokio::test]
    async fn sse_usage_does_not_add_the_cached_tokens_detail() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":1000,\"completion_tokens\":5,\"prompt_tokens_details\":{\"cached_tokens\":800}}}\n\n\
             data: [DONE]\n\n",
        ]))
        .await;
        assert_eq!(
            events,
            vec![
                // A `usage`-only chunk carries an EMPTY `choices`, so the
                // only events are the `Usage` and the synthetic `Done`
                // (no `finish_reason` arrived).
                ProviderEvent::Usage(
                    Usage {
                        input_tokens: 1000,
                        output_tokens: 5,
                    },
                    None
                ),
                ProviderEvent::Done(FinishReason::Error),
            ]
        );
    }

    /// `LineAssembler::finish` is shared by all three SSE parsers, so its
    /// contract is pinned directly: a non-empty tail is returned ONCE as
    /// lossy text and the buffer is left empty (a second call yields `None`),
    /// and a never-written assembler reports `None`.
    #[test]
    fn line_assembler_finish_returns_tail_once_then_none() {
        let mut a = LineAssembler::new();
        assert_eq!(a.finish(), None, "empty assembler has no tail");

        // An unterminated tail (no trailing '\n') is flushed as-is.
        assert!(a.push(b"data: partial").is_empty(), "no newline, no line");
        assert_eq!(a.finish(), Some("data: partial".to_string()));
        assert_eq!(a.finish(), None, "the tail is consumed, not replayed");

        // A complete line is returned by push (terminator included —
        // `handle_line` strips it), leaving nothing to flush.
        assert_eq!(a.push(b"data: whole\n"), vec!["data: whole\n".to_string()]);
        assert_eq!(a.finish(), None, "complete lines leave no tail");

        // A tail that ends mid-codepoint is truncated lossily (the only
        // option once the wire is done).
        assert!(a.push("你好".as_bytes()[..4].as_ref()).is_empty());
        let tail = a.finish().expect("split codepoint still flushes a tail");
        assert!(tail.contains('\u{FFFD}'), "got {tail:?}");
    }

    #[tokio::test]
    async fn sse_chunks_split_mid_line() {
        // The raw bytes may split a `data:` line anywhere — the line
        // buffer must reassemble it.
        let events = collect(sse_stream(&[
            "data: {\"choices\":[{\"de",
            "lta\":{\"content\":\"ab\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{},\"fin",
            "ish_reason\":\"length\"}]}\n\n",
        ]))
        .await;
        assert_eq!(
            events,
            vec![
                ProviderEvent::TextDelta("ab".to_string()),
                ProviderEvent::Done(FinishReason::Length),
            ]
        );
    }

    /// (finding 9) The raw bytes may split a MULTI-BYTE codepoint between
    /// chunks (CJK is 3 bytes, emoji is 4). A per-chunk `from_utf8_lossy`
    /// would replace each half with U+FFFD BEFORE line assembly, corrupting
    /// the reassembled text. The buffer must hold RAW bytes and convert
    /// only COMPLETE lines: the reassembled text is byte-identical at
    /// every possible split point.
    #[tokio::test]
    async fn sse_multibyte_chars_survive_chunk_boundaries() {
        // CJK (3-byte) + emoji (4-byte) content.
        let text = "你好🌍世界🚀";
        let payload =
            format!("data: {{\"choices\":[{{\"delta\":{{\"content\":\"{text}\"}}}}]}}\n\n");
        let bytes = payload.as_bytes();
        // Split the raw bytes at EVERY offset — including the middle of a
        // 3-byte and a 4-byte codepoint. Each reassembly must be
        // byte-identical (no U+FFFD).
        for split_at in 1..bytes.len() {
            let events = collect(sse_stream_bytes(&[
                bytes[..split_at].to_vec(),
                bytes[split_at..].to_vec(),
            ]))
            .await;
            let reassembled: String = events
                .iter()
                .filter_map(|e| match e {
                    ProviderEvent::TextDelta(t) => Some(t.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(
                reassembled, text,
                "split at byte {split_at} corrupts the text (got {reassembled:?})"
            );
            assert!(
                !reassembled.contains('\u{fffd}'),
                "split at byte {split_at} yields a replacement character"
            );
        }
        // A 4-byte emoji split across THREE chunks (1+1+2 bytes) — the
        // worst case: two codepoint boundaries inside one codepoint.
        let eb = bytes;
        let start = eb
            .iter()
            .position(|&b| b == 0xF0)
            .expect("the emoji's lead byte is present");
        let events = collect(sse_stream_bytes(&[
            eb[..start + 1].to_vec(),
            eb[start + 1..start + 2].to_vec(),
            eb[start + 2..].to_vec(),
        ]))
        .await;
        let reassembled: String = events
            .iter()
            .filter_map(|e| match e {
                ProviderEvent::TextDelta(t) => Some(t.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(reassembled, text, "the 1+1+2 split reassembles identically");
    }

    #[test]
    fn finish_reason_mapping() {
        assert_eq!(map_finish_reason("stop"), FinishReason::Stop);
        assert_eq!(map_finish_reason("tool_calls"), FinishReason::ToolCalls);
        assert_eq!(map_finish_reason("length"), FinishReason::Length);
        assert_eq!(map_finish_reason("error"), FinishReason::Error);
        // An unknown value is a normal stop.
        assert_eq!(map_finish_reason("content_filter"), FinishReason::Stop);
    }

    #[test]
    fn parse_arguments_handles_empty_and_malformed() {
        assert_eq!(
            parse_arguments(""),
            (Value::Object(Default::default()), None)
        );
        assert_eq!(
            parse_arguments("  "),
            (Value::Object(Default::default()), None)
        );
        // (issue #193) An unparseable payload still becomes `{}` — nothing is
        // repaired — but it now ALSO carries the defect, so the tuple's first
        // element alone is no longer the whole answer.
        let (args, defect) = parse_arguments("{not json");
        assert_eq!(args, Value::Object(Default::default()));
        let defect = defect.expect("an unparseable payload carries a defect");
        assert_eq!(defect.raw, "{not json");
        assert_eq!(parse_arguments(r#"{"a":1}"#), (json!({ "a": 1 }), None));
    }

    /// (issue #193) The defect names itself: a non-empty parse error and the
    /// raw text the provider sent, BYTE-IDENTICAL up to the cap. The verbatim
    /// `raw` is the half the model needs — the sentence that used to be a lie
    /// ("missing `path` parameter") is replaced by one that shows what
    /// actually arrived, which is what stops the identical re-send.
    ///
    /// The payload here is far SHORTER than `MAX_DEFECT_RAW_BYTES`, which is
    /// what makes byte-identity assertable at all: below the cap the stored
    /// bytes are exactly the sent bytes, and that is the property a resume
    /// depends on. The over-cap half is the next test's.
    #[test]
    fn a_malformed_payload_carries_the_error_and_the_raw_text() {
        // Truncated mid-object: the shape the real 566 rows carry.
        let raw = r#"{"path": "/tmp/x", "content": "truncated he"#;
        let (args, defect) = parse_arguments(raw);
        assert_eq!(
            args,
            Value::Object(Default::default()),
            "the defect is PRESERVED, never repaired — `arguments` stays `{{}}`"
        );
        let defect = defect.expect("a payload that failed to parse carries its defect");
        assert!(
            !defect.error.is_empty(),
            "the parse error is named, not swallowed"
        );
        assert!(
            raw.len() < MAX_DEFECT_RAW_BYTES,
            "the fixture must sit under the cap or this assertion is vacuous"
        );
        assert_eq!(
            defect.raw.as_bytes(),
            raw.as_bytes(),
            "`raw` is byte-identical to what the provider sent, up to the cap"
        );
    }

    /// (issue #193, review FIX 4) `defect.raw` is BOUNDED, and the bound is
    /// named. The field used to be unbounded in all three parsers, on the
    /// argument that it was disk-only. The provider half of that is true and
    /// pinned — all three request builders are hand-built whitelists — but the
    /// disk half was never the only destination:
    /// `persist_transcript_message` serialises the whole `ChatMessage` into
    /// `content_json`, `IpcStore::insert_message` forwards it verbatim as
    /// `StoreFrame::Insert`, and the daemon's `store_frame` puts that same
    /// `content_json` on the socket as `{"type":"transcript-insert",
    /// "contentJson": …}`. An 8 MB truncated `write` body was therefore
    /// broadcast to every socket client and written into a transcript row, on
    /// the strength of a comment that said it could not leave the disk.
    ///
    /// The bound is the same 2 KB the debug log cuts every IPC line at
    /// (`debuglog::MAX_LINE_BYTES`), it is applied HERE at the parse site
    /// rather than at the sentence-interpolation site (which a previous commit
    /// already bounded), and it keeps the stored value byte-exact UP TO the
    /// cap — a resume rebuilds the sentence from the head of what arrived,
    /// which is where the keys live. The cut is at a character boundary and
    /// the stored value names the true length, so the truncation is visible in
    /// the data rather than something a reader has to infer.
    #[test]
    fn a_long_malformed_payload_is_capped_and_names_its_true_length() {
        let raw = format!(r#"{{"path": "/tmp/x", "content": "{}"#, "あ".repeat(4000));
        assert!(
            raw.len() > MAX_DEFECT_RAW_BYTES * 2,
            "the fixture must clear the cap with room to spare"
        );
        let (_, defect) = parse_arguments(&raw);
        let defect = defect.expect("a payload that failed to parse carries its defect");

        // The STORED VALUE — head and note together — fits the NAMED constant.
        // The bound is on what a consumer stores and broadcasts, so the note
        // is inside it rather than added to it.
        assert!(
            defect.raw.len() <= MAX_DEFECT_RAW_BYTES,
            "`raw` is bounded at the parse site INCLUDING its note: {} bytes \
             stored, cap {}",
            defect.raw.len(),
            MAX_DEFECT_RAW_BYTES
        );
        // The true length is named, so the cut hides nothing.
        let note = format!("… (truncated, {} bytes total)", raw.len());
        assert!(
            defect.raw.ends_with(&note),
            "the capped `raw` names the TRUE length of what arrived; the last \
             60 chars stored are {:?}",
            defect.raw.chars().rev().take(60).collect::<String>()
        );
        // Byte-exact UP TO the head budget: the head is untouched, and the
        // head is what a resume needs (it is where the keys arrived). The
        // budget is the cap minus the note's own length, and the cut walks
        // back to a character boundary, so re-derive it the same way rather
        // than hard-coding a byte count.
        let mut end = MAX_DEFECT_RAW_BYTES - note.len();
        while !raw.is_char_boundary(end) {
            end -= 1;
        }
        assert_eq!(
            defect.raw.as_bytes(),
            format!("{}{}", &raw[..end], note).as_bytes(),
            "the stored `raw` is the sent bytes up to the last boundary at or \
             below the head budget, plus the note — nothing else rewritten"
        );
        // A multi-byte cut must not panic and must not split a codepoint.
        assert!(
            !defect.raw.contains('\u{fffd}'),
            "the cap lands on a character boundary, never a replacement char"
        );
    }

    /// The cap is a cap, not a truncation of everything: a payload at or under
    /// it is stored byte-exact with NO note appended, so the overwhelmingly
    /// common case is unchanged by the bound.
    #[test]
    fn a_payload_at_the_cap_is_stored_byte_exact_with_no_note() {
        let exact = "b".repeat(MAX_DEFECT_RAW_BYTES);
        let (_, defect) = parse_arguments(&exact);
        assert_eq!(
            defect.expect("defect").raw,
            exact,
            "at the cap: byte-exact, no note"
        );

        // One byte over the cap: the note appears, and the head shrinks by the
        // note's length so the whole stored value still fits.
        let over = "b".repeat(MAX_DEFECT_RAW_BYTES + 1);
        let (_, defect) = parse_arguments(&over);
        let stored = defect.expect("defect").raw;
        let note = format!("… (truncated, {} bytes total)", over.len());
        assert_eq!(
            stored,
            format!("{}{}", "b".repeat(MAX_DEFECT_RAW_BYTES - note.len()), note),
            "one byte over the cap: the head gives way to the note so the \
             stored value fits the constant, and the true length is named"
        );
    }

    /// (issue #193) THE distinction this whole track exists to draw: an empty
    /// payload is LEGITIMATE (a tool with no arguments) and carries NO defect,
    /// while a malformed one carries one — even though both end up as `{}` in
    /// `arguments`. A tool's "missing `path`" refusal is honest for the first
    /// and a lie for the second, and `defect` is precisely the field that
    /// tells them apart.
    #[test]
    fn an_empty_payload_carries_no_defect() {
        for empty in ["", "   ", "\n", "\t\n "] {
            let (args, defect) = parse_arguments(empty);
            assert_eq!(
                args,
                Value::Object(Default::default()),
                "an empty payload is `{{}}` — unchanged by this fix"
            );
            assert!(
                defect.is_none(),
                "an empty payload ({empty:?}) is legitimate: no defect, and the \
                 absence of the field IS the distinction"
            );
        }
    }

    /// A wire `usage` token count that exceeds `u32::MAX` SATURATES
    /// (a silent `as u32` would truncate — 4 GB of tokens would wrap to
    /// a small count).
    #[tokio::test]
    async fn sse_usage_saturates_on_u32_overflow() {
        let events = collect(sse_stream(&[
            &format!(
                "data: {{\"choices\":[],\"usage\":{{\"prompt_tokens\":{},\"completion_tokens\":5}}}}\n\n",
                u32::MAX as u64 + 1
            ),
        ]))
        .await;
        match &events[0] {
            ProviderEvent::Usage(u, _) => {
                assert_eq!(u.input_tokens, u32::MAX, "saturated, not truncated");
                assert_eq!(u.output_tokens, 5);
            }
            other => panic!("expected a Usage event, got {other:?}"),
        }
    }

    // ── the per-call cost off the BODY's usage object (D4, AMENDED) ─────

    /// The cost rides the SAME trailing usage chunk the token counts come
    /// from — the field LiteLLM injects when the client asks for the usage
    /// chunk (`stream_options.include_usage`, which this client already
    /// sends), confirmed live by probe P1.
    #[tokio::test]
    async fn sse_usage_chunk_carries_the_provider_cost() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":5,\"cost\":0.000011662}}\n\n\
             data: [DONE]\n\n",
        ]))
        .await;
        assert_eq!(
            events,
            vec![
                ProviderEvent::Usage(
                    Usage {
                        input_tokens: 10,
                        output_tokens: 5,
                    },
                    Some(0.000011662)
                ),
                ProviderEvent::Done(FinishReason::Error),
            ]
        );
    }

    /// A usage chunk with counts and NO money is `None` — the ordinary
    /// case on a direct OpenAI endpoint, and on a LiteLLM CACHE HIT even
    /// on a cooperative proxy (probe P6). Absence is per-CALL and is not
    /// zero.
    #[tokio::test]
    async fn sse_usage_chunk_without_cost_reports_none() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":5}}\n\n\
             data: [DONE]\n\n",
        ]))
        .await;
        assert_eq!(
            events,
            vec![
                ProviderEvent::Usage(
                    Usage {
                        input_tokens: 10,
                        output_tokens: 5,
                    },
                    None
                ),
                ProviderEvent::Done(FinishReason::Error),
            ]
        );
    }

    /// A malformed money value is `None` — never a panic, never a clamp,
    /// and never a `Some(0.0)` that the UI would render as a free `$0.00`.
    /// The token counts still arrive: a provider that lies about money
    /// still told the truth about tokens.
    #[tokio::test]
    async fn sse_usage_malformed_cost_is_none_not_a_panic() {
        for malformed in [json!("abc"), Value::Null, json!({}), json!(-0.5)] {
            let payload = json!({
                "choices": [],
                "usage": {
                    "prompt_tokens": 10,
                    "completion_tokens": 5,
                    "cost": malformed,
                },
            });
            let events = collect(sse_stream(&[&format!("data: {payload}\n\n")])).await;
            assert_eq!(
                events,
                vec![
                    ProviderEvent::Usage(
                        Usage {
                            input_tokens: 10,
                            output_tokens: 5,
                        },
                        None
                    ),
                    ProviderEvent::Done(FinishReason::Error),
                ],
                "a malformed cost ({malformed}) is None, not a panic"
            );
        }
    }

    /// REGRESSION GUARD (a recorded residue, not a RED pin): the existing
    /// `prompt_tokens` × `completion_tokens` gate is UNCHANGED, so a usage
    /// chunk carrying a cost and no token pair emits NO `Usage` event.
    /// Inventing a cost-only emission would make this parser a SECOND
    /// `Usage` producer and feed T09 money detached from the counts D4
    /// pairs it with. Asserts an ABSENCE, so it is green before the change
    /// as well as after.
    #[tokio::test]
    async fn sse_cost_only_usage_chunk_emits_no_usage_event() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[],\"usage\":{\"cost\":0.000011662}}\n\n\
             data: [DONE]\n\n",
        ]))
        .await;
        assert!(
            !events.iter().any(|e| matches!(e, ProviderEvent::Usage(..))),
            "a cost with no token pair emits NO Usage (got {events:?})"
        );
    }

    /// The honest non-finite case, pinned where it is OBSERVABLE (the
    /// wire, not the reader): a `1e999` cost is rejected by serde_json at
    /// the CHUNK level (`number out of range`), the parser's `let Ok(…)
    /// else` swallows it, and the effect is NO event at all — not
    /// `Some(inf)`. A reader-level "non-finite → None" pin would be a
    /// tautology (a non-finite cannot exist as a `serde_json::Number`),
    /// which is why the claim lives here instead.
    #[tokio::test]
    async fn sse_usage_chunk_with_an_unparsable_number_emits_no_usage_event() {
        let events = collect(sse_stream(&[
            "data: {\"choices\":[{\"delta\":{\"content\":\"x\"}}]}\n\n\
             data: {\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":5,\"cost\":1e999}}\n\n\
             data: [DONE]\n\n",
        ]))
        .await;
        assert!(
            !events.iter().any(|e| matches!(e, ProviderEvent::Usage(..))),
            "the whole chunk fails to parse, so NO Usage is emitted (got {events:?})"
        );
        // The chunk that DID parse still delivered its text — the failure
        // is scoped to the one bad line, not to the stream.
        assert!(
            events
                .iter()
                .any(|e| matches!(e, ProviderEvent::TextDelta(t) if t == "x")),
            "the good chunk is unaffected (got {events:?})"
        );
    }

    // ── request-body mapping ───────────────────────────────────────────

    #[test]
    fn request_body_maps_the_request() {
        let req = ModelRequest {
            model: "m".to_string(),
            messages: vec![
                ChatMessage {
                    role: ChatRole::System,
                    content: MessageContent::Text("sys".to_string()),
                    tool_call_id: None,
                    tool_calls: None,
                },
                ChatMessage {
                    role: ChatRole::Assistant,
                    content: MessageContent::Text(String::new()),
                    tool_call_id: None,
                    tool_calls: Some(vec![ToolCall {
                        id: "call_1".to_string(),
                        name: "read".to_string(),
                        arguments: json!({ "path": "/x" }),
                        defect: None,
                    }]),
                },
                ChatMessage {
                    role: ChatRole::Tool,
                    content: MessageContent::Blocks(vec![ContentBlock::Text {
                        text: "file".to_string(),
                    }]),
                    tool_call_id: Some("call_1".to_string()),
                    tool_calls: None,
                },
            ],
            tools: vec![ToolSpec {
                name: "read".to_string(),
                description: "Read a file".to_string(),
                parameters: json!({ "type": "object" }),
            }],
            options: ModelOptions {
                temperature: Some(0.2),
                max_tokens: Some(64),
                reasoning_effort: Some("high".to_string()),
                stream: true,
            },
            session_id: None,
        };
        let body = request_body(&req, true);
        assert_eq!(body["model"], "m");
        assert_eq!(body["stream"], true);
        let temperature = body["temperature"]
            .as_f64()
            .expect("temperature is a number");
        assert!(
            (temperature - 0.2).abs() < 1e-6,
            "temperature is passed through (got {temperature})"
        );
        assert_eq!(body["max_tokens"], 64);
        assert_eq!(body["reasoning_effort"], "high");
        assert_eq!(body["tools"][0]["type"], "function");
        assert_eq!(body["tools"][0]["function"]["name"], "read");
        // The message roles + the tool-result `tool_call_id`.
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][2]["role"], "tool");
        assert_eq!(body["messages"][2]["tool_call_id"], "call_1");
        // `Blocks` content serializes as an array of OpenAI parts (the
        // `to_wire` shape — `ContentBlock::Text` verbatim).
        assert_eq!(body["messages"][2]["content"][0]["type"], "text");
        // `stream_options.include_usage` — an OpenAI-compatible stream
        // carries NO `usage` chunk unless the request asks for it, and a
        // usage-less session freezes the context bar and NEVER trips the
        // compaction threshold.
        assert_eq!(body["stream_options"]["include_usage"], true);

        // ── EXACT-FIELD-SET PINS (the leak guard) ───────────────────────
        // Same pin as in `request_body_serializes_tool_calls_in_the_openai_wire_shape`,
        // on the fixture that carries ALL THREE roles. A transcript-only field
        // (e.g. a future `finish_reason` on `ChatMessage`) must never appear
        // here — `ChatMessage` is both the transcript type and the type the
        // request body is built from.
        assert_eq!(
            keys_of_names(&body["messages"][0]),
            vec!["content", "role"],
            "the folded `system` message is exactly `role` + `content`"
        );
        assert_eq!(
            keys_of_names(&body["messages"][1]),
            vec!["role", "tool_calls"],
            "an assistant carrying `tool_calls` with empty `Text` is exactly \
             `role` + `tool_calls` (issue #122 omits the empty `content`)"
        );
        assert_eq!(
            keys_of_names(&body["messages"][2]),
            vec!["content", "role", "tool_call_id"],
            "a `tool` message is exactly `role` + `content` + `tool_call_id` \
             — a transcript-only field must not appear here"
        );
    }

    /// A `Text`-content `ChatMessage` test literal (the request-body
    /// tests' shape; `naming.rs`'s helper of the same name).
    fn text(role: ChatRole, t: &str) -> ChatMessage {
        ChatMessage {
            role,
            content: MessageContent::Text(t.to_string()),
            tool_call_id: None,
            tool_calls: None,
        }
    }

    /// A request whose messages put a `System` message ANYWHERE BUT index 0
    /// still gets ONE leading `system` message on the wire.
    ///
    /// This is not cosmetic. The harness's compaction summary is a `System`
    /// message and it sits at index 1 — right after the preserved leading
    /// system prompt (`compact::run_compaction`) — so every compacted
    /// session's SECOND-plus request has a non-leading `system` message. The
    /// ChatML-family chat templates vLLM / SGLang serve for Qwen, DeepSeek
    /// and Hermes models ASSERT against that shape:
    /// `{%- if not loop.first %}{{- raise_exception('System message must be
    /// at the beginning.') }}` — and because vLLM EXECUTES the template to
    /// auto-generate its response parser, the refusal is a 400
    /// `invalid_request_error` naming the TEMPLATE, not the messages, before
    /// the model ever runs. The completions wire therefore folds every
    /// `System` message into one `system` message at index 0, exactly as the
    /// Anthropic (`system`) and Responses (`instructions`) wires already do
    /// — the transcript keeps its shape, only the request is re-shaped.
    #[test]
    fn request_body_folds_every_system_message_into_one_leading_message() {
        let req = ModelRequest {
            model: "m".to_string(),
            messages: vec![
                text(ChatRole::System, "sys"),
                // The real shape: index 1 is a compaction summary.
                text(ChatRole::System, "Summary of previous conversation:\nabc"),
                text(ChatRole::User, "hi"),
                text(ChatRole::Assistant, "yo"),
                // A `System` message that arrives mid-conversation is
                // hoisted into the fold, never left where it was.
                text(ChatRole::System, "late"),
            ],
            tools: vec![],
            options: ModelOptions {
                temperature: None,
                max_tokens: None,
                reasoning_effort: None,
                stream: true,
            },
            session_id: None,
        };
        let body = request_body(&req, false);
        let msgs = body["messages"].as_array().expect("messages is an array");
        // The three conversation messages + ONE folded system message.
        assert_eq!(msgs.len(), 3, "the three System messages fold to one");
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(
            msgs[0]["content"], "sys\n\nSummary of previous conversation:\nabc\n\nlate",
            "the system texts keep their order, joined the way the other two wires join them"
        );
        // The conversation itself is UNTOUCHED, in order.
        assert_eq!(msgs[1]["role"], "user");
        assert_eq!(msgs[1]["content"], "hi");
        assert_eq!(msgs[2]["role"], "assistant");
        assert_eq!(msgs[2]["content"], "yo");
        // THE invariant every strict ChatML template asserts.
        assert!(
            msgs[1..].iter().all(|m| m["role"] != json!("system")),
            "no `system` message anywhere but index 0: {msgs:?}"
        );
    }

    /// The fold never INVENTS a `system` message: with no `System` messages
    /// (a child session with no system prompt, a summary at index 0) the
    /// first wire message is the first conversation message.
    #[test]
    fn request_body_adds_no_system_message_when_the_request_has_none() {
        let req = ModelRequest {
            model: "m".to_string(),
            messages: vec![text(ChatRole::User, "hi")],
            tools: vec![],
            options: ModelOptions {
                temperature: None,
                max_tokens: None,
                reasoning_effort: None,
                stream: false,
            },
            session_id: None,
        };
        let body = request_body(&req, false);
        let msgs = body["messages"].as_array().expect("messages is an array");
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0]["role"], "user");
    }

    /// A NON-streaming request carries no `stream_options` (the field is
    /// streaming-only — OpenAI 400s on it with `stream: false`).
    #[test]
    fn request_body_omits_stream_options_when_not_streaming() {
        // The `sample_request` fields, restated (that fn inlines its
        // `messages`); only `stream` differs.
        let req = ModelRequest {
            model: "m".to_string(),
            messages: vec![ChatMessage {
                role: ChatRole::User,
                content: MessageContent::Text("hi".to_string()),
                tool_call_id: None,
                tool_calls: None,
            }],
            tools: vec![],
            options: ModelOptions {
                temperature: None,
                max_tokens: None,
                reasoning_effort: None,
                stream: false,
            },
            session_id: None,
        };
        let body = request_body(&req, true);
        assert_eq!(body["stream"], false);
        assert!(
            body.get("stream_options").is_none(),
            "stream_options is streaming-only"
        );
    }

    /// The model-request wire form is the OpenAI shape: `Text` → a plain
    /// string; `Blocks` → an array of content parts — a `Text` block
    /// verbatim, an `Image` block as an `image_url` **data-URI** (the
    /// pi-shaped `data` (base64, no prefix) + `mimeType` fields composed
    /// into `data:<mime>;base64,<data>` — the model never sees the
    /// pi-shaped `image` block).
    #[test]
    fn to_wire_is_the_openai_request_shape() {
        // `Text` → a plain string.
        assert_eq!(
            MessageContent::Text("hello".to_string()).to_wire(),
            json!("hello")
        );
        // `Blocks` → an array of OpenAI content parts.
        let blocks = MessageContent::Blocks(vec![
            ContentBlock::Text {
                text: "before".to_string(),
            },
            ContentBlock::Image {
                image: ImageRef {
                    data: "BASE64DATA".to_string(),
                    mime_type: "image/png".to_string(),
                },
            },
        ]);
        assert_eq!(
            blocks.to_wire(),
            json!([
                { "type": "text", "text": "before" },
                {
                    "type": "image_url",
                    "image_url": { "url": "data:image/png;base64,BASE64DATA" }
                }
            ])
        );
    }

    /// The assistant `tool_calls` go on the wire in the OpenAI shape:
    /// `{ id, type: "function", function: { name, arguments: <JSON string> } }`
    /// — nested `function`, a `type` tag, and `arguments` as a STRING (a
    /// non-conformant flat shape is a 400 at the second model call of
    /// every tool-using turn).
    #[test]
    fn request_body_serializes_tool_calls_in_the_openai_wire_shape() {
        let req = ModelRequest {
            model: "m".to_string(),
            messages: vec![
                ChatMessage {
                    role: ChatRole::Assistant,
                    content: MessageContent::Text(String::new()),
                    tool_call_id: None,
                    tool_calls: Some(vec![
                        ToolCall {
                            id: "call_1".to_string(),
                            name: "read".to_string(),
                            arguments: json!({ "path": "/x", "limit": 10 }),
                            defect: None,
                        },
                        ToolCall {
                            id: "call_2".to_string(),
                            name: "bash".to_string(),
                            arguments: Value::Object(Default::default()),
                            // (issue #193) A DEFECT-CARRYING call, deliberately
                            // in this fixture: `WireToolCall`'s own `Serialize`
                            // writes `id` / `type` / `function` and nothing
                            // else, so the defect cannot reach the request body
                            // even when it is PRESENT. The `keys_of_names` pin
                            // below is what proves it — the whole point is that
                            // a provider must never see this field.
                            defect: Some(crate::harness::provider::ArgumentDefect {
                                error: "EOF while parsing an object".to_string(),
                                raw: r#"{"command": "ls"#.to_string(),
                            }),
                        },
                    ]),
                },
                ChatMessage {
                    role: ChatRole::Tool,
                    content: MessageContent::Text("out".to_string()),
                    tool_call_id: Some("call_1".to_string()),
                    tool_calls: None,
                },
            ],
            tools: vec![],
            options: ModelOptions {
                temperature: None,
                max_tokens: None,
                reasoning_effort: None,
                stream: true,
            },
            session_id: None,
        };
        let body = request_body(&req, true);
        let calls = body["messages"][0]["tool_calls"]
            .as_array()
            .expect("assistant tool_calls are present");
        // `call_1`: nested `function`, a `type` tag, `arguments` as a
        // JSON **string** (not an object).
        assert_eq!(calls[0]["id"], "call_1");
        assert_eq!(calls[0]["type"], "function");
        assert_eq!(calls[0]["function"]["name"], "read");
        assert_eq!(
            calls[0]["function"]["arguments"],
            "{\"limit\":10,\"path\":\"/x\"}"
        );
        // `call_2`: an empty-arguments call serializes to `"{}"`.
        assert_eq!(calls[1]["id"], "call_2");
        assert_eq!(calls[1]["type"], "function");
        assert_eq!(calls[1]["function"]["name"], "bash");
        assert_eq!(calls[1]["function"]["arguments"], "{}");
        // The `tool` message keeps its `tool_call_id` (no `tool_calls`).
        assert_eq!(body["messages"][1]["tool_call_id"], "call_1");
        assert!(body["messages"][1].get("tool_calls").is_none());

        // ── EXACT-FIELD-SET PINS (the leak guard) ───────────────────────
        // `request_body` is a field-by-field WHITELIST (`role` / `content` /
        // `tool_call_id` / `tool_calls`), but nothing tested that. A
        // transcript-only field (e.g. a future `finish_reason` on
        // `ChatMessage`) must NEVER appear here: the transcript and the
        // request body share `ChatMessage`, and a strict proxy rejects the
        // unknown field with a 400 — a Fatal on EVERY model call.
        // (NousResearch/hermes-agent#48523, xberg-io/liter-llm#292,
        // run-llama/llama_index#14701.)
        assert_eq!(
            keys_of_names(&body),
            vec!["messages", "model", "stream", "stream_options"],
            "the OpenAI body carries exactly these keys (`stream_options` \
             because this fixture asks for usage on a streaming request — \
             it is OpenAI-only; the Anthropic / Responses builders take no \
             `ask_usage`)"
        );
        assert_eq!(
            keys_of_names(&body["messages"][0]),
            vec!["role", "tool_calls"],
            "an assistant message carrying `tool_calls` and empty `Text` \
             content is exactly `role` + `tool_calls` (issue #122 omits the \
             empty `content`) — a transcript-only field must not appear here"
        );
        assert_eq!(
            keys_of_names(&body["messages"][1]),
            vec!["content", "role", "tool_call_id"],
            "a `tool` message is exactly `role` + `content` + `tool_call_id` \
             — a transcript-only field must not appear here"
        );
        // (issue #193) THE DEFECT LEAK PIN. `call_2` above carries a defect and
        // this is the object it became on the wire: exactly the three
        // OpenAI-contract keys. `ToolCall`'s own `Serialize` would emit
        // `defect` when present — `WireToolCall`'s hand-written one is what
        // keeps it off, and this is the pin that says so. A provider that saw
        // an unknown field here answers 400 on every tool-using turn.
        assert_eq!(
            keys_of_names(&calls[1]),
            vec!["function", "id", "type"],
            "a DEFECT-CARRYING tool call is exactly `id` + `type` + `function` \
             on the request wire — `defect` must never reach a provider"
        );
        assert!(
            calls[1].get("defect").is_none(),
            "`defect` is absent, not null: {}",
            calls[1]
        );
    }

    // ── (issue #122) the outbound empty-content guard ──────────────────

    /// An assistant message that called tools must NEVER carry
    /// `"content": ""` on the OpenAI-compatible wire: LiteLLM's
    /// `_sanitize_empty_text_content` rewrites an empty `str` content into the
    /// placeholder AND SAVES that back into history, which is the root cause of
    /// the leaked `[System: Empty message content sanitised to satisfy
    /// protocol]` banner. `isinstance(content, str)` is false for an OMITTED
    /// field, so omitting it (the OpenAI contract does not require `content` on
    /// an assistant message that carries `tool_calls`) keeps the upstream
    /// sanitizer a no-op. Shaping here, not in the transcript — ADR 0054.
    #[test]
    fn request_body_omits_content_for_an_empty_text_assistant_message_with_tool_calls() {
        // The three empty spellings the sanitizer rewrites: empty, whitespace,
        // and the placeholder itself (a replayed poisoned row).
        for empty in [
            String::new(),
            "   \n\t ".to_string(),
            EMPTY_CONTENT_SANITISE_PLACEHOLDER.to_string(),
        ] {
            let req = ModelRequest {
                model: "m".to_string(),
                messages: vec![ChatMessage {
                    role: ChatRole::Assistant,
                    content: MessageContent::Text(empty.clone()),
                    tool_call_id: None,
                    tool_calls: Some(vec![ToolCall {
                        id: "call_1".to_string(),
                        name: "read".to_string(),
                        arguments: json!({ "path": "/x" }),
                        defect: None,
                    }]),
                }],
                tools: vec![],
                options: ModelOptions {
                    temperature: None,
                    max_tokens: None,
                    reasoning_effort: None,
                    stream: true,
                },
                session_id: None,
            };
            let body = request_body(&req, true);
            assert!(
                body["messages"][0].get("content").is_none(),
                "an assistant tool-call message with content {empty:?} sends NO \
                 `content` field (never an empty string), got {}",
                body["messages"][0]
            );
            // The `tool_calls` still ride (the guard omits `content`, never the calls).
            assert!(
                body["messages"][0]["tool_calls"].is_array(),
                "the tool_calls survive the guard"
            );
        }
    }

    /// The GUARD RAIL: the guard is about the WIRE, not about the transcript's
    /// shape. An assistant message with no `tool_calls` keeps its `"content": ""`
    /// — such a turn is the empty-turn condition issue #64 already retries via
    /// `handle_empty_turn` (and never persists), so it is not this guard's case,
    /// and silently dropping the field would change a shape the transcript owns.
    #[test]
    fn request_body_keeps_content_for_an_empty_text_assistant_message_without_tool_calls() {
        let req = ModelRequest {
            model: "m".to_string(),
            messages: vec![ChatMessage {
                role: ChatRole::Assistant,
                content: MessageContent::Text(String::new()),
                tool_call_id: None,
                tool_calls: None,
            }],
            tools: vec![],
            options: ModelOptions {
                temperature: None,
                max_tokens: None,
                reasoning_effort: None,
                stream: true,
            },
            session_id: None,
        };
        let body = request_body(&req, true);
        assert_eq!(
            body["messages"][0]["content"],
            Value::String(String::new()),
            "the empty `content` of a tool-call-less assistant message is the \
             transcript's shape, not the wire's to rewrite"
        );
    }

    /// The other two guard rails: a `Blocks` content is never an empty `str` on
    /// the wire (LiteLLM's `isinstance(content, str)` is false for an array, so
    /// there is nothing to sanitize), and a `tool` message's `"content"` is
    /// REQUIRED to pair with its `tool_call_id`, so it is never omitted — an
    /// empty one is REPLACED with the `(no output)` placeholder (issue #148:
    /// LiteLLM → Vertex Claude rejects an empty `tool_result` text block under
    /// prompt caching), and real text is never touched.
    #[test]
    fn request_body_keeps_content_for_blocks_tool_messages_and_real_text() {
        let req = ModelRequest {
            model: "m".to_string(),
            messages: vec![
                ChatMessage {
                    role: ChatRole::Assistant,
                    content: MessageContent::Blocks(vec![ContentBlock::Text {
                        text: String::new(),
                    }]),
                    tool_call_id: None,
                    tool_calls: Some(vec![ToolCall {
                        id: "call_1".to_string(),
                        name: "read".to_string(),
                        arguments: Value::Object(Default::default()),
                        defect: None,
                    }]),
                },
                ChatMessage {
                    role: ChatRole::Tool,
                    content: MessageContent::Text(String::new()),
                    tool_call_id: Some("call_1".to_string()),
                    tool_calls: None,
                },
                ChatMessage {
                    role: ChatRole::Assistant,
                    content: MessageContent::Text("real".to_string()),
                    tool_call_id: None,
                    tool_calls: Some(vec![ToolCall {
                        id: "call_2".to_string(),
                        name: "bash".to_string(),
                        arguments: Value::Object(Default::default()),
                        defect: None,
                    }]),
                },
            ],
            tools: vec![],
            options: ModelOptions {
                temperature: None,
                max_tokens: None,
                reasoning_effort: None,
                stream: true,
            },
            session_id: None,
        };
        let body = request_body(&req, true);
        assert!(
            body["messages"][0]["content"].is_array(),
            "a `Blocks` content is an array on the wire — never an empty `str`, \
             so it is untouched: {}",
            body["messages"][0]["content"]
        );
        assert_eq!(
            body["messages"][1]["content"],
            Value::String(TOOL_EMPTY_OUTPUT_PLACEHOLDER.to_string()),
            "an empty `tool` message keeps a `content` (it pairs with \
             `tool_call_id`) — the `(no output)` placeholder, never `\"\"`"
        );
        assert_eq!(
            body["messages"][2]["content"],
            Value::String("real".to_string()),
            "real text is never touched"
        );
    }

    #[test]
    fn request_body_assistant_with_tool_calls_followed_by_empty_tool_result() {
        let req = ModelRequest {
            model: "m".to_string(),
            messages: vec![
                ChatMessage {
                    role: ChatRole::Assistant,
                    content: MessageContent::Text(String::new()),
                    tool_call_id: None,
                    tool_calls: Some(vec![ToolCall {
                        id: "call_1".to_string(),
                        name: "read".to_string(),
                        arguments: json!({ "path": "/test" }),
                        defect: None,
                    }]),
                },
                ChatMessage {
                    role: ChatRole::Tool,
                    content: MessageContent::Text(String::new()),
                    tool_call_id: Some("call_1".to_string()),
                    tool_calls: None,
                },
            ],
            tools: vec![],
            options: ModelOptions {
                temperature: None,
                max_tokens: None,
                reasoning_effort: None,
                stream: true,
            },
            session_id: None,
        };
        let body = request_body(&req, true);
        let msgs = body["messages"].as_array().expect("messages array");
        assert_eq!(msgs.len(), 2);

        // Assistant content is omitted
        assert_eq!(msgs[0]["role"], "assistant");
        assert!(
            msgs[0].get("content").is_none(),
            "assistant content must be omitted when empty with tool_calls: {}",
            msgs[0]
        );
        assert_eq!(msgs[0]["tool_calls"][0]["id"], "call_1");

        // Tool message content is "(no output)"
        assert_eq!(msgs[1]["role"], "tool");
        assert_eq!(msgs[1]["tool_call_id"], "call_1");
        assert_eq!(msgs[1]["content"], TOOL_EMPTY_OUTPUT_PLACEHOLDER);
    }

    /// Serialize ONE `tool` message with `content` through `request_body` and
    /// return that message's wire object (`messages[0]` — there is no system
    /// message, so the tool message is first).
    fn tool_message_wire(content: MessageContent) -> Value {
        let req = ModelRequest {
            model: "m".to_string(),
            messages: vec![ChatMessage {
                role: ChatRole::Tool,
                content,
                tool_call_id: Some("call_1".to_string()),
                tool_calls: None,
            }],
            tools: vec![],
            options: ModelOptions {
                temperature: None,
                max_tokens: None,
                reasoning_effort: None,
                stream: true,
            },
            session_id: None,
        };
        request_body(&req, true)["messages"][0].clone()
    }

    /// (issue #148) An empty, whitespace-only, or sanitise-banner `Text` in a
    /// `tool` message must serialize as `(no output)` on the OpenAI wire
    /// to avoid Vertex AI Claude rejecting empty text blocks with HTTP 400.
    #[test]
    fn request_body_replaces_empty_tool_text_with_no_output_placeholder() {
        for empty in [
            String::new(),
            "   ".to_string(),
            "\n\t ".to_string(),
            EMPTY_CONTENT_SANITISE_PLACEHOLDER.to_string(),
        ] {
            let m = tool_message_wire(MessageContent::Text(empty.clone()));
            assert_eq!(
                m["content"],
                Value::String(TOOL_EMPTY_OUTPUT_PLACEHOLDER.to_string()),
                "empty tool text {empty:?} must be replaced by `{TOOL_EMPTY_OUTPUT_PLACEHOLDER}`"
            );
            assert_eq!(
                m["tool_call_id"], "call_1",
                "tool_call_id pairing must survive"
            );
            assert_eq!(m["role"], "tool");
        }
    }

    /// (issue #148) `Blocks` in a `tool` message that are empty or contain only
    /// effectively-empty text must serialize as the string `(no output)` (never
    /// an empty array or an array of empty text objects).
    #[test]
    fn request_body_replaces_empty_tool_blocks_with_no_output_placeholder() {
        let cases = [
            MessageContent::Blocks(vec![]),
            MessageContent::Blocks(vec![ContentBlock::Text {
                text: String::new(),
            }]),
            MessageContent::Blocks(vec![
                ContentBlock::Text {
                    text: "  ".to_string(),
                },
                ContentBlock::Text {
                    text: EMPTY_CONTENT_SANITISE_PLACEHOLDER.to_string(),
                },
            ]),
        ];
        for content in cases {
            let m = tool_message_wire(content);
            assert!(
                m["content"].is_string(),
                "empty tool blocks must serialize as a string, not an array: {}",
                m["content"]
            );
            assert_eq!(
                m["content"],
                Value::String(TOOL_EMPTY_OUTPUT_PLACEHOLDER.to_string()),
                "empty tool blocks must be replaced by `{TOOL_EMPTY_OUTPUT_PLACEHOLDER}`"
            );
            assert_eq!(
                m["tool_call_id"], "call_1",
                "tool_call_id pairing must survive"
            );
            assert_eq!(m["role"], "tool");
        }
    }

    /// (issue #148) Real text and images in tool messages are preserved; in a
    /// mixed `Blocks` the empty text block is dropped and the image kept; a
    /// longer string quoting the banner is untouched.
    #[test]
    fn request_body_preserves_real_text_and_mixed_tool_blocks() {
        // Text("real output") -> "real output"
        let m = tool_message_wire(MessageContent::Text("real output".to_string()));
        assert_eq!(m["content"], Value::String("real output".to_string()));

        // Blocks with multiple text lines
        let m = tool_message_wire(MessageContent::Blocks(vec![
            ContentBlock::Text {
                text: "line one".to_string(),
            },
            ContentBlock::Text {
                text: "line two".to_string(),
            },
        ]));
        assert_eq!(
            m["content"],
            json!([
                { "type": "text", "text": "line one" },
                { "type": "text", "text": "line two" }
            ])
        );

        // Blocks with empty text and image -> empty text dropped, image kept
        let m = tool_message_wire(MessageContent::Blocks(vec![
            ContentBlock::Text {
                text: String::new(),
            },
            ContentBlock::Image {
                image: ImageRef {
                    data: "AAAA".to_string(),
                    mime_type: "image/png".to_string(),
                },
            },
        ]));
        assert_eq!(
            m["content"],
            json!([
                {
                    "type": "image_url",
                    "image_url": {
                        "url": "data:image/png;base64,AAAA"
                    }
                }
            ])
        );

        // Blocks with image and text caption keeps both in order
        let m = tool_message_wire(MessageContent::Blocks(vec![
            ContentBlock::Image {
                image: ImageRef {
                    data: "AAAA".to_string(),
                    mime_type: "image/png".to_string(),
                },
            },
            ContentBlock::Text {
                text: "caption".to_string(),
            },
        ]));
        assert_eq!(
            m["content"],
            json!([
                {
                    "type": "image_url",
                    "image_url": {
                        "url": "data:image/png;base64,AAAA"
                    }
                },
                { "type": "text", "text": "caption" }
            ])
        );

        // Quoted banner inside longer sentence is untouched
        let quoted = format!("saw {EMPTY_CONTENT_SANITISE_PLACEHOLDER} in the log");
        let m = tool_message_wire(MessageContent::Text(quoted.clone()));
        assert_eq!(m["content"], Value::String(quoted));
    }

    /// The display wire keeps the FLAT `ToolCall` shape (`{ id, name,
    /// arguments }` — the `toolcall_end` / `tool_execution_start` events):
    /// the OpenAI wire shape is request-side only.
    ///
    /// TWO cases, and the second makes the pin non-vacuous in the direction that
    /// is actually load-bearing. `ToolCall`'s docblock in `provider_types.rs`
    /// names THIS test as the guard that reddens if the `skip_serializing_if`
    /// attribute is dropped, and a review claimed the `defect: None` fixture
    /// could not do that. **Measured, that claim is false**: serde's derived
    /// `Serialize` for an `Option` without the attribute writes the key with a
    /// `null` value, so deleting the attribute puts `"defect": null` on every
    /// transcript row and the `None` case's `assert_eq!` reddens (verified by
    /// mutation — `left` gains `"defect": Null`). The `None` fixture is therefore
    /// NOT vacuous for that mutation.
    ///
    /// It IS vacuous for the mutation next door, and that is the hole worth
    /// closing: replacing `skip_serializing_if = "Option::is_none"` with a bare
    /// `skip_serializing` — an unconditional skip — leaves the `None` case
    /// passing byte-for-byte while silently dropping a REAL defect from every
    /// transcript row. `run_compaction` and `persist_transcript_message` both
    /// re-serialize the message whole into `native_messages.content_json`, so
    /// that mutation loses the defect on disk and a resume can no longer rebuild
    /// the honest sentence. Only a `Some` fixture can see it, so the second case
    /// asserts what the first cannot: `defect` is present exactly when it is
    /// `Some`. Measured both ways — the bare `skip_serializing`
    /// mutation reddens the second case and leaves the first green, which is the
    /// asymmetry a single-fixture pin hides.
    ///
    /// Note what the pair does NOT assert, because this docblock used to claim
    /// it: the two cases are not OPPOSITE key sets. Both are supersets of
    /// `{id, name, arguments}` — the first is that set exactly, the second is
    /// that set plus `defect`. The whole content of the pair is the presence or
    /// absence of that ONE key; calling it an opposite set oversells a one-key
    /// difference as a shape difference, and the second case's own key-list
    /// assertion says so ("exactly the three wire keys plus `defect`").
    ///
    /// What stays flat in BOTH cases is the shape: no nested `function`, no
    /// `type` tag. The frame-level half of this guard — the `toolcall_end`
    /// frame's `toolCall` value is a three-key whitelist, so a `Some` defect
    /// never reaches a DISPLAY wire — lives at the loop level in
    /// `the_toolcall_end_frame_carries_only_id_name_and_arguments`, because a
    /// serialization test cannot see the frame the loop builds.
    #[test]
    fn tool_call_display_wire_stays_flat() {
        let tc = ToolCall {
            id: "call_1".to_string(),
            name: "read".to_string(),
            arguments: json!({ "path": "/x" }),
            defect: None,
        };
        let v = serde_json::to_value(&tc).expect("serialization cannot fail");
        assert_eq!(
            v,
            json!({ "id": "call_1", "name": "read", "arguments": { "path": "/x" } })
        );
        assert!(
            v.get("function").is_none(),
            "no nested `function` on the display wire"
        );
        assert!(v.get("type").is_none(), "no `type` tag on the display wire");

        // THE NON-VACUOUS HALF: a call that CARRIES a defect. The key MUST be
        // here — this is the transcript shape, and a defect that does not survive
        // into `content_json` is a defect a resume cannot name. Reddens on an
        // unconditional `skip_serializing`, which the case above cannot see.
        let defective = ToolCall {
            id: "call_2".to_string(),
            name: "write".to_string(),
            arguments: json!({}),
            defect: Some(ArgumentDefect {
                error: "EOF while parsing an object at line 1 column 43".to_string(),
                raw: r#"{"path": "/tmp/x", "content": "truncated he"#.to_string(),
            }),
        };
        let v = serde_json::to_value(&defective).expect("serialization cannot fail");
        assert_eq!(
            v,
            json!({
                "id": "call_2",
                "name": "write",
                "arguments": {},
                "defect": {
                    "error": "EOF while parsing an object at line 1 column 43",
                    "raw": r#"{"path": "/tmp/x", "content": "truncated he"#,
                },
            }),
            "a `Some` defect IS serialized, byte-exact and FLAT (an object of \
             `error` + `raw` — no `function`, no `type`), so the transcript row \
             carries it to disk"
        );
        let mut keys: Vec<String> = v
            .as_object()
            .expect("a tool call is an object")
            .keys()
            .cloned()
            .collect();
        keys.sort();
        assert_eq!(
            keys,
            vec![
                "arguments".to_string(),
                "defect".to_string(),
                "id".to_string(),
                "name".to_string()
            ],
            "exactly the three wire keys plus `defect` — and `raw` is stored \
             whole here because this fixture sits under \
             `MAX_DEFECT_RAW_BYTES`; above it the parse site caps the field \
             (`cap_defect_raw`) and the refusal sentence caps the interpolation \
             (`tool_specs`' head arm) at the same constant"
        );
    }

    /// (review FIX 6) The property the reasoning above is ACTUALLY about.
    ///
    /// The key list is a proxy. What matters is that a RESUME can rebuild the
    /// honest refusal sentence, and a resume reads a `ChatMessage` back out of
    /// `content_json` — so the real assertion is
    /// `to_string` → `from_str` → the defect is still there and still names the
    /// same error and the same raw text. That is a round-trip, not a key set: a
    /// key list can be right while a `Deserialize` impl that ignored the field
    /// still lost the defect, and only the round-trip can see that.
    #[test]
    fn a_transcript_round_trip_rebuilds_the_defect_a_resume_needs() {
        let raw = r#"{"path": "/tmp/x", "content": "truncated he"#.to_string();
        let message = ChatMessage {
            role: ChatRole::Assistant,
            content: MessageContent::Text(String::new()),
            tool_call_id: None,
            tool_calls: Some(vec![ToolCall {
                id: "call_2".to_string(),
                name: "write".to_string(),
                arguments: json!({}),
                defect: Some(ArgumentDefect {
                    error: "EOF while parsing an object at line 1 column 43".to_string(),
                    raw: raw.clone(),
                }),
            }]),
        };
        // Exactly what `persist_transcript_message` writes and what
        // `load_messages` reads back.
        let content_json = serde_json::to_string(&message).expect("serializes");
        let loaded: ChatMessage =
            serde_json::from_str(&content_json).expect("a transcript row reloads");

        let rebuilt = loaded
            .tool_calls
            .as_deref()
            .and_then(|calls| calls.first())
            .and_then(|call| call.defect.as_ref())
            .expect(
                "a resume rebuilds the defect — this is the whole reason the \
                     field is serialized at all",
            );
        assert_eq!(rebuilt.raw, raw, "the raw text survives the row verbatim");
        assert_eq!(
            rebuilt.error,
            "EOF while parsing an object at line 1 column 43"
        );
        assert_eq!(loaded, message, "the message round-trips whole");

        // And the half the `skip_serializing_if` carries: a message with NO
        // defect must not grow a `null` key on every row.
        let clean = ChatMessage {
            role: ChatRole::Assistant,
            content: MessageContent::Text("hi".to_string()),
            tool_call_id: None,
            tool_calls: Some(vec![ToolCall {
                id: "call_1".to_string(),
                name: "read".to_string(),
                arguments: json!({ "path": "/x" }),
                defect: None,
            }]),
        };
        let clean_json = serde_json::to_string(&clean).expect("serializes");
        assert!(
            !clean_json.contains("defect"),
            "no `\"defect\":null` on a well-formed row: {clean_json}"
        );
        let reloaded: ChatMessage = serde_json::from_str(&clean_json).expect("reloads");
        assert_eq!(reloaded, clean);
        assert!(
            reloaded.tool_calls.as_deref().unwrap()[0].defect.is_none(),
            "an absent defect stays absent across the row"
        );
    }

    #[test]
    fn request_body_omits_none_options_and_empty_tools() {
        let req = ModelRequest {
            model: "m".to_string(),
            messages: vec![],
            tools: vec![],
            options: ModelOptions {
                temperature: None,
                max_tokens: None,
                reasoning_effort: None,
                stream: true,
            },
            session_id: None,
        };
        let body = request_body(&req, true);
        assert!(body.get("tools").is_none());
        assert!(body.get("temperature").is_none());
        assert!(body.get("max_tokens").is_none());
        assert!(body.get("reasoning_effort").is_none());
    }

    // ── the GPT-5.5+ Chat-Completions quirk (T3b / #131) ────────────────

    /// A request for ONE model, with or without tools, carrying a level.
    fn quirk_request(model: &str, tools: bool) -> ModelRequest {
        ModelRequest {
            model: model.to_string(),
            messages: vec![chat_message(
                ChatRole::User,
                MessageContent::Text("hi".to_string()),
                None,
                None,
            )],
            tools: if tools {
                vec![ToolSpec {
                    name: "read".to_string(),
                    description: "Read a file".to_string(),
                    parameters: json!({ "type": "object" }),
                }]
            } else {
                vec![]
            },
            options: ModelOptions {
                temperature: None,
                max_tokens: Some(64),
                reasoning_effort: Some("high".to_string()),
                stream: true,
            },
            session_id: None,
        }
    }

    /// The quirk: OpenAI rejects `reasoning_effort` together with function
    /// tools on Chat Completions — the level is SUPPRESSED for the `gpt-5.5`
    /// family when the request carries tools.
    #[test]
    fn request_body_suppresses_reasoning_effort_with_tools_on_gpt_5_5() {
        for model in ["gpt-5.5", "gpt-5.5-mini", "GPT-5.5"] {
            let body = request_body(&quirk_request(model, true), true);
            assert!(
                body.get("reasoning_effort").is_none(),
                "{model} + tools must NOT carry `reasoning_effort` (the provider 400s): {body}"
            );
            // The rest of the body is untouched (tools still ride).
            assert_eq!(body["tools"][0]["function"]["name"], "read");
            assert_eq!(body["model"], model);
        }
    }

    /// No tools → no conflict → the level stays (the quirk is the PAIR).
    #[test]
    fn request_body_keeps_reasoning_effort_without_tools_on_gpt_5_5() {
        let body = request_body(&quirk_request("gpt-5.5", false), true);
        assert_eq!(body["reasoning_effort"], "high");
        assert!(body.get("tools").is_none());
    }

    /// No regression: every OTHER model keeps `reasoning_effort` alongside
    /// tools (the permissive default is unchanged).
    #[test]
    fn request_body_keeps_reasoning_effort_with_tools_on_other_models() {
        for model in [
            "gpt-4o",
            // The near-miss the CONSERVATIVE prefix list must not match: a
            // plain `gpt-5` is not the 5.5 family.
            "gpt-5",
            "gpt-5-mini",
            // A future major version is NOT blindly matched.
            "gpt-6",
            "claude-3-5-sonnet",
            "m",
        ] {
            let body = request_body(&quirk_request(model, true), true);
            assert_eq!(
                body["reasoning_effort"], "high",
                "{model} + tools keeps `reasoning_effort` (no regression)"
            );
        }
    }

    /// The permissive default: an unknown model with no tools still carries the
    /// level (the gate is the model prefix AND the tools, never either alone).
    #[test]
    fn request_body_keeps_reasoning_effort_when_no_tools_and_unknown_model() {
        let body = request_body(&quirk_request("some-unknown-model", false), true);
        assert_eq!(body["reasoning_effort"], "high");
    }

    /// The predicate's truth table (a documented prefix list — extending the
    /// family is one line, NOT a pattern match).
    #[test]
    fn is_gpt_5_5_or_newer_completions_quirk_prefix_truth_table() {
        for model in [
            "gpt-5.5",
            "gpt-5.5-2026-01",
            "gpt-5.6",
            "gpt-5.7",
            "GPT-5.5",
        ] {
            assert!(is_gpt_5_5_or_newer_completions_quirk(model), "{model}");
        }
        for model in [
            "gpt-5",
            "gpt-5-mini",
            "gpt-4o",
            "gpt-6",
            "o3",
            "claude-3-5-sonnet",
            "5.5",
            "gpt-55",
        ] {
            assert!(
                !is_gpt_5_5_or_newer_completions_quirk(model),
                "{model} is NOT the quirk family"
            );
        }
    }

    // ── the `stream_options` latch vs the overflow tier (ADR 0045) ──────

    /// A raw HTTP server that answers EVERY request with `status` + `body` and
    /// counts what it served. The COUNT is the observable: a latch that fires
    /// re-issues the request, so "exactly one request" is what "the latch did
    /// not fire" looks like from outside.
    async fn rejecting_server(
        status: u16,
        body: &'static str,
    ) -> (
        std::net::SocketAddr,
        std::sync::Arc<AtomicU32>,
        tokio::task::JoinHandle<()>,
    ) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("the listener binds");
        let addr = listener.local_addr().expect("the listener has an address");
        let hits = std::sync::Arc::new(AtomicU32::new(0));
        let hits_task = hits.clone();
        let server = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    return;
                };
                hits_task.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 4096];
                let mut data = Vec::new();
                while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                    let Ok(n) = stream.read(&mut buf).await else {
                        return;
                    };
                    if n == 0 {
                        break;
                    }
                    data.extend_from_slice(&buf[..n]);
                }
                let head = format!(
                    "HTTP/1.1 {status} Nope\r\ncontent-type: application/json\r\ncontent-length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(body.as_bytes()).await;
            }
        });
        (addr, hits, server)
    }

    /// A streaming request (the latch only applies to one — `stream_options`
    /// is what the first streaming call asks for).
    fn streaming_request() -> ModelRequest {
        ModelRequest {
            model: "m/1".to_string(),
            messages: vec![],
            tools: vec![],
            options: ModelOptions {
                temperature: None,
                max_tokens: None,
                reasoning_effort: None,
                stream: true,
            },
            session_id: None,
        }
    }

    /// (ADR 0045) A context-overflow 400 must NEVER trip the
    /// `stream_options` retry-and-latch, even when its body names BOTH the
    /// field and the overflow (a LiteLLM-style proxy echoing the request it
    /// rejected). The re-issue is pointless — the same oversized bytes fail
    /// the same way — and latching silently loses usage reporting for the
    /// rest of the session, which is the one signal the context bar and the
    /// compaction threshold read. The error surfaces untouched so the loop can
    /// compact instead.
    #[tokio::test]
    async fn a_context_overflow_never_trips_the_stream_options_latch() {
        let body = r#"{"error":{"message":"Unrecognized field: stream_options — and prompt is too long: 213462 tokens > 200000 maximum"}}"#;
        let (addr, hits, server) = rejecting_server(400, body).await;
        let provider = OpenAiCompatibleProvider::new(format!("http://{addr}/v1"), "k".to_string());
        let err = match provider.complete(&streaming_request()).await {
            Ok(_) => panic!("a 400 is an error"),
            Err(e) => e,
        };
        assert!(
            matches!(err, ProviderError::ContextOverflow(_)),
            "the overflow body decides the tier, got {err:?}"
        );
        // Give a re-issue (which would be immediate) the chance to land.
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "the overflow is returned untouched — no re-issue without `stream_options`"
        );
        assert!(
            provider.accepts_stream_options.load(Ordering::Relaxed),
            "the latch stays closed: usage reporting survives the overflow"
        );
        server.abort();
    }

    /// The OTHER half of the pin: the latch still works for the case it
    /// exists for (a plain `Fatal` 400 that names the field) — so the overflow
    /// exclusion cannot quietly disable it for everything.
    #[tokio::test]
    async fn a_fatal_stream_options_rejection_still_latches() {
        let body = r#"{"error":{"message":"Unrecognized field: stream_options"}}"#;
        let (addr, hits, server) = rejecting_server(400, body).await;
        let provider = OpenAiCompatibleProvider::new(format!("http://{addr}/v1"), "k".to_string());
        let err = match provider.complete(&streaming_request()).await {
            Ok(_) => panic!("both requests are rejected"),
            Err(e) => e,
        };
        assert!(
            matches!(err, ProviderError::Fatal(_)),
            "a field rejection is still Fatal, got {err:?}"
        );
        assert_eq!(
            hits.load(Ordering::SeqCst),
            2,
            "the rejection is re-issued once, without the field"
        );
        assert!(
            !provider.accepts_stream_options.load(Ordering::Relaxed),
            "and the omission is latched for this instance"
        );
        server.abort();
    }
}
