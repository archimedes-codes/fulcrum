use std::collections::HashMap;
use std::sync::atomic::{AtomicBool as StdAtomicBool, Ordering};
use std::sync::Arc;

use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::emit::TurnAccumulator;
use super::AgentLoop;
use super::CompactionRan;
use super::CompactionTrigger;
use crate::harness::provider::openai::content_is_the_sanitise_placeholder;
use crate::harness::provider::{
    ChatMessage, ChatRole, FinishReason, MessageContent, ProviderError, ProviderEvent, ToolCall,
};
#[cfg(test)]
pub(super) use crate::harness::turn_primitives::declared_alias_of;
pub(super) use crate::harness::turn_primitives::{
    batch_signature, refused_before_the_model_could_act, settled_with_nothing_dispatched, TurnFlow,
    TurnLoopState,
};
use fulcrum_harness_coding::policy::Decision;
use fulcrum_harness_coding::tools::{ContentBlock, ImageRef, ToolResult};
use fulcrum_harness_core::core_tool::unknown_param_result;
use fulcrum_harness_core::events::CompactionReason;
use fulcrum_harness_core::events::RpcEvent;

impl AgentLoop {
    /// Prepare the transcript and bookkeeping for a new turn.
    pub(super) fn begin_turn(&mut self, text: &str, images: &[ImageRef]) {
        // (finding 6) A queued compaction belongs to the turn that queued it,
        // and this turn has queued none: `enter_turn()` is the ONE clear of the
        // latch (see [`TurnControl`]) — calling it HERE is what makes the
        // one-turn lifetime a method rather than a rule this function has to
        // remember. Without it the fresh prompt turn inherits the dead turn's
        // `overflow` trigger, compacts for a reason it never hit, and —
        // `run_compaction` having shrunk nothing — settles as an error without
        // a model call.
        self.turn_control.enter_turn();
        let content = if images.is_empty() {
            MessageContent::Text(text.to_string())
        } else {
            let mut blocks: Vec<ContentBlock> = Vec::new();
            if !text.is_empty() {
                blocks.push(ContentBlock::Text {
                    text: text.to_string(),
                });
            }
            for image in images {
                blocks.push(ContentBlock::Image {
                    image: image.clone(),
                });
            }
            MessageContent::Blocks(blocks)
        };
        self.messages.push(ChatMessage {
            role: ChatRole::User,
            content,
            tool_call_id: None,
            tool_calls: None,
        });
        self.persist_transcript_message();
        // The turn's own opening event FIRST — the context frame below is
        // session-scoped bookkeeping, so it must not lead the turn it belongs to.
        self.emit(RpcEvent::turn_start);
        // The prompt turn is in the transcript: measure it NOW. `should_compact()`
        // is read at the TOP of the loop below, so a push that left the
        // `Compactor` untouched was invisible to the turn's FIRST threshold
        // check — a large pasted prompt turn therefore deferred a compaction that
        // was already due by a whole model call (the call that had to send
        // the oversized context to the provider). Cheap: `refresh` sums only
        // the trailing slice. Measured AFTER `turn_start` (the frame is
        // bookkeeping), still BEFORE the first threshold read.
        self.note_context();
    }

    /// Run context compaction if triggered or past threshold.
    pub(super) async fn compact_if_due(
        &mut self,
        turn: &CancellationToken,
        turn_tool_results: &mut Vec<Value>,
    ) -> TurnFlow {
        let trigger = self.turn_control.take();
        let due = trigger.is_some() || self.compactor.should_compact();
        if due {
            let t = trigger.unwrap_or(CompactionTrigger {
                reason: CompactionReason::Threshold,
                will_retry: false,
            });
            let ran = self
                .run_compaction(t.reason, t.will_retry, None, turn)
                .await;
            // (issue #90) Only a `Skipped` overflow ends the turn. Its kept tail
            // is ALONE over the window, so the oversized request is exactly what
            // just failed and a second one cannot succeed — `run_compaction` has
            // already emitted the single `compaction_end` carrying the
            // actionable `error_message`, so emit NOTHING here.
            //
            // A `Failed` overflow does NOT settle: the SUMMARY call is what
            // errored (a truncated summary, a transport hiccup), which is a fact
            // about that call and not about the turn's request, and the
            // transcript is intact — so the turn continues and the model call is
            // re-issued. Settling here was the bug: it left the user watching
            // the indicator clear and typing "continue", the symptom ADR 0045
            // exists to end.
            if t.reason == CompactionReason::Overflow && ran == CompactionRan::Skipped {
                // Site 1 of the ten in
                // `docs/features/abandoned-tool-rows.md` §2: there is NO
                // `TurnAccumulator` in this function's scope — the compaction
                // check runs at the TOP of the turn loop, before the model call
                // that produces one — so nothing has announced a row yet.
                // Derivation for the claim: the only paths into a later loop
                // iteration are a completed batch (which closes every call it
                // processed, `run_tool_batch`, including on cancel) or a
                // `TurnFlow::Continue` from an abandon path (which closes via
                // `close_announced_tool_calls` before it continues), and
                // `acc.tool_calls` is emptied by `std::mem::take` before the
                // batch runs — so a settle reached after the batch sees an empty
                // accumulator by construction. Hence `&[]` is VACUOUS here, not
                // merely convenient: if a call site ever appears that can reach
                // this line with announced calls open, this argument is false
                // and this literal is what must change.
                self.emit(RpcEvent::turn_failed);
                self.settle_error(std::mem::take(turn_tool_results), &[]);
                return TurnFlow::Return;
            }
        }
        TurnFlow::Continue
    }

    /// Stream consumption loop: accumulates text, tool calls, and usage deltas,
    /// returning any mid-stream error encountered (or None if completed / cancelled).
    pub(super) async fn consume_stream(
        &mut self,
        stream: &mut (impl futures_util::Stream<Item = ProviderEvent> + Unpin),
        turn: &CancellationToken,
        acc: &mut TurnAccumulator,
    ) -> Option<ProviderError> {
        let mut mid_stream_error = None;
        loop {
            tokio::select! {
                item = stream.next() => {
                    let Some(ev) = item else { break };
                    match ev {
                        ProviderEvent::TextDelta(d) => {
                            // (issue #122) The upstream sanitisation placeholder
                            // must never enter the transcript, the store, or the
                            // user's eyes. FILTER HERE: this is the ONE choke
                            // point every inbound text delta crosses, whatever
                            // the wire — the Anthropic (`anthropic.rs`) and
                            // Responses (`responses.rs`) parsers emit their text
                            // as whole `TextDelta`s and never pass through the
                            // OpenAI SSE parser, so this bolt is their filter.
                            //
                            // EXACT-MATCH ONLY, and deliberately NOT the
                            // empty-check: a whitespace-only delta (`" "`,
                            // `"\n"`) is a chunk providers really send between
                            // words, and dropping it would weld words and
                            // paragraphs together in the transcript — so only
                            // the placeholder itself is dropped, never mere
                            // emptiness (see `content_is_the_sanitise_placeholder`).
                            // A dropped delta is neither EMITTED (the frontend
                            // never sees it) nor ACCUMULATED (it is never
                            // persisted — `acc.text` is the only thing that
                            // becomes the assistant row's content).
                            //
                            // A placeholder SPLIT across deltas is reassembled
                            // and silenced by the OpenAI wire's SSE parser
                            // (`openai.rs::handle_chunk` — the filter of record,
                            // which sees the whole delta stream). Partial
                            // fragments of the literal are never matched HERE: a
                            // run like `"[Sys"` streams, and a banner quoted
                            // inside a longer line streams too.
                            //
                            // Ordering with issue #64: a placeholder-only reply
                            // now accumulates NO text, so it settles as the
                            // genuine empty-turn condition (`Stop` + empty text
                            // + no tool call) and `handle_empty_turn` retries it
                            // on the shared budget, persisting nothing. That is
                            // the desired reading — a placeholder-only model
                            // reply is not a successful turn.
                            if !content_is_the_sanitise_placeholder(&d) {
                                acc.text.push_str(&d);
                                self.emit(RpcEvent::message_update {
                                    usage: acc.usage_value(),
                                    assistant_message_event: json!({
                                        "type": "text_delta",
                                        "contentIndex": 0,
                                        "delta": d,
                                    }),
                                });
                            }
                        }
                        ProviderEvent::ThinkingDelta(d) => {
                            acc.thinking.push_str(&d);
                            self.emit(RpcEvent::message_update {
                                usage: acc.usage_value(),
                                assistant_message_event: json!({
                                    "type": "thinking_delta",
                                    "contentIndex": 0,
                                    "delta": d,
                                }),
                            });
                        }
                        ProviderEvent::ToolCallDelta(d) => {
                            // Counted FIRST, BEFORE the `emit` — and the
                            // position is forced, not stylistic: `d.arguments`
                            // is `Option<String>` and the `json!` below consumes
                            // it through `unwrap_or_default()`, so anything that
                            // reads `d` must come before that move.
                            //
                            // It counts ARRIVALS, not outcomes: nothing in this
                            // arm can decide whether the call ever lands in
                            // `acc.tool_calls` (the assembled `ToolCall` arrives
                            // later, from the parser), and the whole point of
                            // the counter is to be able to say "the stream
                            // carried a tool call" at a settle where
                            // `acc.tool_calls` says it did not.
                            acc.tool_call_deltas += 1;
                            self.emit(RpcEvent::message_update {
                                usage: acc.usage_value(),
                                assistant_message_event: json!({
                                    "type": "toolcall_delta",
                                    "id": d.id,
                                    "delta": d.arguments.unwrap_or_default(),
                                }),
                            });
                        }
                        ProviderEvent::ToolCall(tc) => {
                            let display_tc = self.normalized_for_display(&tc);
                            acc.tool_calls.push(tc.clone());
                            // The frame's `toolCall` is an EXPLICIT three-key
                            // whitelist, not `display_tc` serialized whole.
                            //
                            // (issue #193) `normalized_for_display` is
                            // `tc.clone()` for every non-`ask` tool, so a
                            // `defect` rides that clone, and `ToolCall`'s
                            // DERIVED `Serialize` emits it — `skip_serializing_if`
                            // suppresses it only when it is `None`. That put the
                            // malformed payload's `raw` text (unbounded, and
                            // model-supplied) on a wire this frame reaches:
                            // `EmitPipeline::run` sends every `RpcEvent` on the
                            // events channel to subscribers. Building the object
                            // from named fields makes
                            // the display wire flat BY CONSTRUCTION — the same
                            // discipline `WireToolCall`'s serializer uses on the
                            // request side — so a field added to `ToolCall` later
                            // cannot quietly join it. Pinned by
                            // `the_toolcall_end_frame_carries_only_id_name_and_arguments`.
                            // `normalize`'s `toolcall_end` arm reads exactly these
                            // three keys and nothing else.
                            self.emit(RpcEvent::message_update {
                                usage: acc.usage_value(),
                                assistant_message_event: json!({
                                    "type": "toolcall_end",
                                    "toolCall": {
                                        "id": &display_tc.id,
                                        "name": &display_tc.name,
                                        "arguments": &display_tc.arguments,
                                    },
                                }),
                            });
                            self.emit(RpcEvent::tool_execution_start {
                                tool_call_id: tc.id.clone(),
                                tool_name: tc.name.clone(),
                                args: display_tc.arguments.clone(),
                            });
                        }
                        ProviderEvent::Usage(u, cost) => {
                            acc.usage = Some(u);
                            self.compactor.record_usage(&u, &self.messages);
                            self.last_context_tokens = self.compactor.context_tokens();
                            self.emit_context_usage();
                            self.emit(RpcEvent::message_update {
                                usage: acc.usage_value(),
                                assistant_message_event: Value::Object(Default::default()),
                            });
                            // Issue #87: the provider's cost rides the SAME
                            // event, so it is emitted HERE — where usage already
                            // accumulates — and NOT at a settle point. An attempt
                            // that reported a `Usage` and then died was still
                            // billed, and its money must not be forfeited by a
                            // turn that never settles. EMISSION POINT UNCHANGED
                            // by Fulcrum T2; what changed is the VALUE: this
                            // passes the call's figure to the emitter, which adds
                            // it to the session accumulator and frames the new
                            // TOTAL. `None` adds nothing and emits nothing.
                            self.emit_cost_update(cost);
                        }
                        ProviderEvent::Done(f) => acc.finish = Some(f),
                        ProviderEvent::Error(e) => mid_stream_error = Some(e),
                    }
                }
                _ = turn.cancelled() => return None,
            }
        }
        // The FABRICATION GUARD: this conversion fires ONLY when the stream
        // reported NO error event at all (`mid_stream_error.is_none()`) but
        // ended on a synthesized / bare `Done(Error)` — a stream that simply
        // stopped. It must never overwrite a real tier: `ProviderEvent::Error`
        // sets `mid_stream_error` in the match above, so a wire that reports
        // its in-stream error as a real event lands here with `Some` and this
        // retryable string is never chosen over it.
        //
        // (Finding 1) That distinction is what makes ADR 0045's
        // `context_overflow_is_never_retried` invariant reachable: an overflow
        // reported MID-STREAM has to arrive as
        // `ProviderError::ContextOverflow` — the ladder's only input is
        // `Retryable`, so a fabricated `Retryable` here would turn a
        // compact-in-the-turn recovery into 4 doomed re-issues of the identical
        // oversized bytes. The OpenAI-completions wire used to be unable to
        // deliver one (its parser had no `error` arm, so every in-stream error
        // fell through to this fabrication); with the parser arm in place all
        // three wires report mid-stream auth / overflow as a real
        // `ProviderEvent::Error` and this branch only ever sees a stream that
        // genuinely carried no error.
        if mid_stream_error.is_none() && acc.finish == Some(FinishReason::Error) {
            mid_stream_error = Some(ProviderError::Retryable(
                "the model stream ended without a finish_reason".to_string(),
            ));
        }
        mid_stream_error
    }

    /// Handles a mid-stream error: retry backoff, mid-stream overflow recovery, or settle as error.
    pub(super) async fn handle_mid_stream_error(
        &mut self,
        err: ProviderError,
        turn: &CancellationToken,
        state: &mut TurnLoopState,
        acc: &TurnAccumulator,
    ) -> TurnFlow {
        // A mid-stream `Retryable` error: a bounded re-try (the SAME
        // attempt budget — `next_retry_delay` shares the counter with
        // `call_with_retry`, so a turn never makes more than
        // `max_attempts` model calls).
        if let ProviderError::Retryable(_) = &err {
            return self
                .retry_abandoned_attempt(&err.to_string(), turn, state, acc)
                .await;
        }

        // (ADR 0045) A mid-stream overflow:
        if let ProviderError::ContextOverflow(_) = &err {
            if !state.overflow_recovered {
                state.overflow_recovered = true;
                self.close_announced_tool_calls(&acc.tool_calls);
                if !acc.text.is_empty() || !acc.thinking.is_empty() || !acc.tool_calls.is_empty() {
                    self.emit(RpcEvent::message_retracted);
                }
                self.compactor.turn_abandoned(&self.messages);
                self.turn_control.arm(CompactionReason::Overflow, true);
                return TurnFlow::Continue;
            }
        }

        eprintln!("harness: mid-stream model error: {err}");
        // Site 2 of the ten: `acc` IS in scope — this attempt announced rows
        // and is about to be abandoned without dispatching them, so its calls
        // close before the settle.
        self.emit(RpcEvent::turn_failed);
        self.settle_error(
            std::mem::take(&mut state.turn_tool_results),
            &acc.tool_calls,
        );
        TurnFlow::Return
    }

    /// (issue #64) The turn ended `Stop` having streamed NEITHER text NOR a
    /// tool call. That is not a turn: it is the signature of a model that wrote
    /// its tool call as literal `<invoke name="…">` text INTO the reasoning
    /// channel, so the API answers `content: ""` / `tool_calls: null` and the
    /// stream reads as a clean stop.
    ///
    /// The reasoning text is streamed to the UI and it IS persisted — but in the
    /// DISPLAY table, not in the transcript the model reads. `thinking_delta`
    /// becomes an `agent_thought_chunk` frame (`normalize.rs`), which
    /// `compute_display_rows` turns into a `messages.kind = 'agent-thought'`
    /// row, and this loop persists `acc.text` alone into the transcript. So the
    /// intended call is not invisible — it is in the wrong table: nothing that
    /// feeds the next model request, or a transcript reload, ever reads it (the
    /// live database holds 126 713 `agent-thought` rows, 12 of them carrying a
    /// literal `<invoke` block, one of them 11 ms before the empty assistant row
    /// of the SAME session). Pre-fix the loop also accepted this attempt,
    /// persisted the identical 33-byte row `{"role":"assistant","content":"","tool_calls":[]}`
    /// and settled as a clean stop — nothing executed, nothing reported, and the
    /// user re-prompted every single time (13 such turns in 23 519 assistant
    /// rows; ALL 13 followed by a `user` row, 6 of them ending the session).
    ///
    /// A `Retryable` condition like any other, merely detected AFTER the stream
    /// instead of during it, so the recovery is the mid-stream one
    /// ([`Self::retry_abandoned_attempt`]) — the same shared budget, the same
    /// retraction, the same `Continue`; with the budget spent, a VISIBLE
    /// failure. `thinking` deliberately does not gate the detection: non-empty
    /// reasoning IS the shape of this failure. The `eprintln` below is still
    /// mandatory — the Worker never calls `debuglog::init_from_env`, so
    /// `debuglog::log` is a silent no-op in exactly this process — but it is NOT
    /// the only trace the turn leaves: the reasoning text survives in the
    /// display table, and saying otherwise is what stops the next reader from
    /// looking there.
    pub(super) async fn handle_empty_turn(
        &mut self,
        turn: &CancellationToken,
        state: &mut TurnLoopState,
        acc: &TurnAccumulator,
    ) -> TurnFlow {
        eprintln!(
            "harness: empty model turn: `stop` with no text and no tool call \
             (the signature of a tool call emitted as reasoning text — that text is \
             persisted in the DISPLAY table as an `agent-thought` row and never in \
             the transcript, so the display is where the lost call can still be read)"
        );
        self.retry_abandoned_attempt(
            "the model returned an empty reply with no tool call",
            turn,
            state,
            acc,
        )
        .await
    }

    /// (issue #190) The turn's reply was CUT OFF by the provider's output cap
    /// (`FinishReason::Length`) — a terminal disposition, never a retry.
    ///
    /// All three wires map the cap (`map_anthropic_stop_reason`'s `"max_tokens"`,
    /// `map_finish_reason`'s `"length"`, the Responses API's
    /// `incomplete_details.reason == "max_output_tokens"`) and until this function
    /// existed the turn loop read it nowhere: the attempt fell through the #64
    /// gate (whose first conjunct demanded `Some(Stop)`) into the SUCCESS triple,
    /// so the user watched the model's half-sentence — "OK, plans good, I'm going
    /// to write it now" — settle as a completed turn, the composer unlocked, and
    /// nothing happened.
    ///
    /// Not retried, deliberately (Decision 1, ADR 0108): Anthropic documents
    /// re-issuing with a higher `max_tokens`, and that is rejected because
    /// replaying the assistant turn can duplicate a non-idempotent tool call.
    /// openai/codex made the same call (`ResponseIncomplete` →
    /// `RetryPolicy::Never`) for the same stated reason — "blindly replaying a
    /// partially completed response can duplicate tool side effects."
    ///
    /// And its tool calls are NEVER dispatched (Decision 2, see
    /// [`Self::settle_truncated`]). What is kept is the TEXT: it is real content
    /// the model produced, so it is announced, pushed and persisted like any
    /// other reply — a display that shows it while the transcript lacks it
    /// recreates the crash-time display/transcript split
    /// the DESKTOP repo's `docs/roadmap/compaction-recovery-hardening-follow-ups.md` §4
    /// records.
    /// With NO text streamed, nothing is pushed and nothing is persisted: that
    /// is precisely the 33-byte empty row issue #64 exists to prevent, and the
    /// `Length` route has no more claim on it than `Stop` ever had.
    pub(super) async fn handle_truncated_turn(
        &mut self,
        tool_results: Vec<Value>,
        acc: &TurnAccumulator,
    ) -> TurnFlow {
        // `eprintln!`, never `debuglog::log`: the Worker never calls
        // `debuglog::init_from_env`, so `log` is a SILENT NO-OP in exactly the
        // process whose verdict this is (`hostenv.rs` documents the asymmetry).
        eprintln!(
            "harness: turn truncated by the provider's output cap: finish_reason \
             `length` with {} chars of streamed text and {} announced tool call(s) \
             — terminal, not retried (ADR 0108)",
            acc.text.chars().count(),
            acc.tool_calls.len(),
        );
        // (issue #190, the emission order) `RpcEvent::turn_truncated` USED to be
        // emitted here, ahead of everything below. It now sits AFTER the
        // retired-report `auto_retry_end`, immediately before the settle — see
        // the comment there for why the order is load-bearing rather than
        // cosmetic. What has NOT changed is the half that matters to a peer: the
        // notice still precedes `turn_end` / `agent_settled`, so a peer stashes
        // the disposition while it is still listening.
        if !acc.text.is_empty() {
            let message_value = self.assistant_message_value(acc);
            self.emit(RpcEvent::message_end {
                message: message_value,
            });
            self.messages.push(ChatMessage {
                role: ChatRole::Assistant,
                content: MessageContent::Text(acc.text.clone()),
                tool_call_id: None,
                // NEVER `acc.tool_calls`: a truncated call is an argument list
                // the cap cut off, and replaying it to the provider as a
                // request the model finished making would invite the same call
                // back.
                tool_calls: None,
            });
            self.persist_transcript_message();
        }
        // (issue #190 follow-up, F3) Retire a retry report this turn left
        // pending, and CLOSE it honestly. `RetryPolicy::reported` is set only by
        // `note_success()` and cleared only by `next_retry_delay()`, and this
        // route returns before `note_success()` is ever reached (deliberately — a
        // truncated attempt is not a success), so a turn that retried to get here
        // would leave the report outstanding for the NEXT prompt to call a
        // success.
        //
        // THE SHAPE CHOSEN: one `auto_retry_end { success: false }` whose
        // `final_error` names the truncation — the same close
        // `retry_abandoned_attempt`'s budget-EXHAUSTED arm emits (its
        // `self.emit(RpcEvent::auto_retry_end { success: false, .. })` immediately
        // before its `settle_error`), for the same reason: a peer that opened a
        // retry card on the `auto_retry_start` must see it CLOSE, and `normalize`
        // renders the close as the "Retry failed" line. The alternative — retiring
        // the flag silently — would leave that card spinning until some later turn
        // happened to close it, which is the same class of dangling-row bug this
        // file's tool-row discipline refuses elsewhere.
        //
        // Emitted BEFORE the settle for the same ordering reason as
        // `turn_truncated` below: nothing a peer still needs arrives after
        // `agent_settled`. It sits FIRST of the two frames precisely so the
        // notice is the newest display row — see the comment on the emit below
        // for the desktop's positional `dispositionFromRows` rule that requires
        // it.
        if let Some(attempt) = self.retry.retire_pending_report() {
            self.emit(RpcEvent::auto_retry_end {
                success: false,
                attempt,
                final_error: Some(
                    "the retried turn was truncated by the provider's output cap \
                     (finish_reason `length`) — terminal, not retried"
                        .to_string(),
                ),
            });
        }
        // THE NOTICE IS THE LAST FRAME OF THE TURN THAT WRITES A DISPLAY ROW, and
        // that is a positional requirement rather than a style choice. The
        // DESKTOP's `dispositionFromRows` reads the disposition off the page's
        // LAST row, and it can afford to be positional only while nothing newer
        // lands after the notice. While the retry one-liners shared the
        // `{stamp}:system` key that held by accident: a same-`messageId` line is
        // an UPSERT that never gains a newer `id` (`ON CONFLICT … DO UPDATE`
        // writes `payload_json` and `created_at`, never `id`). Now that the
        // retired-report close above renders as a "Retry failed" line on its OWN
        // `{stamp}:notice:N` id it is an INSERT, so emitting it AFTER this frame
        // would outrank the notice, the notice would stop being the tail, and the
        // truncated-turn footer would silently disappear after a restart — on
        // exactly the sessions most likely to be truncated. Hence the one-liner
        // first and the notice last
        // (`a_truncated_turn_emits_the_notice_after_the_retry_close_and_before_the_settle`).
        // The settle below keeps the position it already had relative to this
        // frame — this move changes only the order of the notice against the
        // retry close, nothing else — and `turn_end` / `agent_settled` /
        // `note_context`'s count emit no `agent_message_chunk`, so no one-liner
        // can outrank the notice from below either.
        //
        // What did NOT move is the half a peer depends on: still BEFORE the
        // settle, so a peer stashes the disposition while it is still listening
        // (`RpcEvent::turn_truncated`'s contract).
        self.emit(RpcEvent::turn_truncated);
        // Site 9 of the ten in `docs/features/abandoned-tool-rows.md` §2:
        // NOT vacuous. `consume_stream` has just run and this route reaches no
        // batch, so `acc.tool_calls` holds every row the cut-off attempt opened
        // at `in_progress` and will never dispatch — Decision 2 forbids the
        // dispatch, so the close is the only thing that can end those rows.
        self.settle_truncated(tool_results, &acc.tool_calls);
        // (issue #190 follow-up, F2) Re-anchor the context count, in the SAME
        // position the clean-stop path uses it: AFTER the assistant row is
        // persisted (`loop.rs:1473`, which follows its own
        // `push` + `persist_transcript_message`). This route is the fourth site
        // that persists an assistant row — Decision 3 keeps the streamed text —
        // and without the refresh the displayed/saved count still described the
        // transcript as it was BEFORE the reply landed, so the context bar and
        // the `sessions` row a reload reads both under-reported a real row until
        // some later turn happened to refresh. It sits after the settle (and so
        // after `settle_truncated`'s `turn_abandoned`) for the same reason the
        // clean stop puts it after its own transcript write: the number emitted
        // must be the one the transcript now actually has — on the no-text half
        // that is the corrected anchor `turn_abandoned` just produced, and
        // emitting the pre-correction figure would show the phantom output this
        // branch's other fix exists to remove.
        //
        // `note_context` emits only when the estimate MOVED, so the half where
        // the provider reported usage and the anchor already covers the reply
        // emits nothing (the guard in `emit.rs:274`'s doc).
        self.note_context();
        TurnFlow::Return
    }

    /// The ONE "abandon this attempt and re-run the turn" recovery, shared by
    /// the two triggers that need it: a mid-stream `Retryable` error and a turn
    /// that stopped empty. It checks the SHARED attempt budget
    /// (`next_retry_delay` shares the counter with `call_with_retry`, so a turn
    /// never makes more than `max_attempts` model calls — no second counter
    /// exists for a reason), announces `auto_retry_start`, races the backoff
    /// against the turn's cancel (finding 8 / the backoff nit — a cancelled turn
    /// must not wait out the delay, up to 8 s), closes any tool call the
    /// abandoned attempt had started, RETRACTS the partial reply when the
    /// attempt streamed anything (ADR 0048: the retry reuses the `messageId`, so
    /// without the retraction the dead attempt welds onto the retry), notes the
    /// abandon with the compactor, and re-runs the turn.
    ///
    /// Budget exhausted: `auto_retry_end { success: false }` + the error settle
    /// — the attempt is NOT replaced by a silently-empty message.
    async fn retry_abandoned_attempt(
        &mut self,
        error_message: &str,
        turn: &CancellationToken,
        state: &mut TurnLoopState,
        acc: &TurnAccumulator,
    ) -> TurnFlow {
        if let Some(delay) = self.retry.next_retry_delay() {
            self.emit(RpcEvent::auto_retry_start {
                attempt: self.retry.attempt(),
                max_attempts: self.retry.max_attempts(),
                delay_ms: delay.as_millis() as u64,
                error_message: error_message.to_string(),
            });
            // The backoff RACES the cancel (finding 8 / the
            // backoff nit — a cancelled turn must not wait out
            // the delay, up to 8 s).
            tokio::select! {
                _ = turn.cancelled() => {
                    // Site 3 of the ten — the asymmetry issue #11 is about.
                    // This arm used to settle and RETURN, skipping the close
                    // loop a few statements below: the path where the backoff
                    // COMPLETED closed this same attempt's announced rows and
                    // the path where it was CANCELLED did not. Same function,
                    // same abandoned attempt, same `acc`. `acc` is in scope
                    // here, so the calls are passed for real.
                    self.settle_cancelled(
                        std::mem::take(&mut state.turn_tool_results),
                        &acc.tool_calls,
                    );
                    return TurnFlow::Return;
                }
                _ = tokio::time::sleep(delay) => {}
            }
            self.close_announced_tool_calls(&acc.tool_calls);
            if !acc.text.is_empty() || !acc.thinking.is_empty() || !acc.tool_calls.is_empty() {
                self.emit(RpcEvent::message_retracted);
            }
            self.compactor.turn_abandoned(&self.messages);
            return TurnFlow::Continue;
        }
        self.emit(RpcEvent::auto_retry_end {
            success: false,
            attempt: self.retry.attempt(),
            final_error: Some(error_message.to_string()),
        });
        // Site 4 of the ten: the budget is spent and this attempt is
        // abandoned for good — `acc` is in scope and its announced rows are
        // never dispatched, so they close before the settle.
        self.emit(RpcEvent::turn_failed);
        self.settle_error(
            std::mem::take(&mut state.turn_tool_results),
            &acc.tool_calls,
        );
        TurnFlow::Return
    }

    /// Dispatch tool calls (concurrent subagents + sequential tools) and append tool messages.
    ///
    /// Returns `(results, refused)`, BOTH index-aligned with `tool_calls`:
    /// `refused[i]` is true exactly where `refused_before_the_model_could_act`
    /// says the engine told the model to re-send call `i` with correct
    /// arguments — the pre-dispatch `unknown_param_error` refusal (which also
    /// carries a parse `defect`), or a dispatched call the EXECUTOR refused for
    /// omitting a `required` parameter (and no advertised alias of it). The first
    /// half reads the SAME `param_errors` vector the dispatch arms below consult
    /// — it is NOT recomputed here, and a caller must not recompute it either,
    /// because two independent readings of the checker is the drift the plan's
    /// Decision 2 rejects. `refused` exists so the caller can build
    /// [`batch_signature`]: `param_errors` is a local of this function and a
    /// signature computed from a second pass would be a second source of truth.
    ///
    /// Note what `refused[i]` does NOT claim. It is not "this call produced an
    /// error result": a call that was ACCEPTED and then DENIED by the permission
    /// gate, one that a person refused at a `sudo_exec` sub-prompt, or one whose
    /// command RAN and FAILED is `false` — each a different problem with a
    /// different remedy, and bounding any of them would end the user's prompt over
    /// a decision they made or a command that merely did not work. The one
    /// dispatched-call shape that DOES count is a call whose advertised
    /// `required` keys are missing (with no advertised alias carrying them) and
    /// that no executor attests it accepted and ran, because that sentence's only
    /// possible use is "send it again, correctly". Cancellation is never a
    /// refusal, on either class (see the function above for the arm-by-arm reason).
    ///
    /// THE DENIAL HALF AND THE `ran` HALF ARE STRUCTURAL, NOT INFERRED, and that is
    /// the whole of the first and fourth exclusions: the dispatch expression yields
    /// `(result, denied, ran)`, the two arms that CONSTRUCT a gate denial
    /// (`gate_tool` answering `false`, and `Decision::Deny`) are the only ones that
    /// set `denied: true`, and the only arm that can set `ran: true` is the one that
    /// forwards `sudo_run_flow`'s third flag. Reading the result's text instead
    /// would make the guard depend on a sentence someone may reword, and a
    /// rewording would silently re-arm the false positive that ends a user's prompt
    /// over their own "no" — or over a password prompt the engine itself told them
    /// to try again. `codemode`'s `run_nested` returns the same pair for the same
    /// reason (there it picks `denied` over `error` as the row's status).
    ///
    /// `ran` is `false` for every arm whose executor cannot attest a run — which
    /// is every arm but `sudo_exec` — so an unattested call stays inside class 2.
    /// That conservatism is load-bearing: it is what keeps `bash {}`, the 303-call
    /// burst shape, counting as a refusal.
    ///
    /// The vector is built to the exact length of `tool_calls` — one push per
    /// dispatch arm, in the same loop — and [`batch_signature`] refuses to sign a
    /// length mismatch, so the alignment is structural at both ends.
    pub(super) async fn run_tool_batch(
        &mut self,
        tool_calls: &[ToolCall],
        turn: &CancellationToken,
    ) -> (Vec<Value>, Vec<bool>) {
        let mut turn_tool_results = Vec::new();
        // (the turn-loop bound) The refusal vector, index-aligned with
        // `tool_calls`, pushed to once per iteration of the dispatch loop below
        // for the same reason `turn_tool_results` is: both halves of the pair
        // `batch_signature` consumes have to be exactly as long as the batch,
        // and a `zip` that stops early on a short vector is the silent
        // mis-alignment this shape forecloses.
        let mut refused: Vec<bool> = Vec::with_capacity(tool_calls.len());
        // (issue #93) The unknown-param check runs HERE, before the `join_all`
        // below, and NOT inside `dispatch_tool`: a `subagent` call is dispatched
        // CONCURRENTLY ahead of the sequential loop, so a check that only ran
        // inside the loop would PREVENT nothing — the wasted config-less child
        // would already exist by the time the rejection was written (the check
        // used to only ANNOUNCE that waste; it now stops it). One
        // `advertised_specs()` per batch — the SAME value `model_request` sends
        // as `tools[]` and the prompt renders into `<tools>` (ADR 0017's
        // byte-identity), so the checker cannot flag a key the model was told
        // to send.
        let specs = self.advertised_specs();
        let param_errors: Vec<Option<String>> = tool_calls
            .iter()
            .map(|tc| crate::harness::tool_specs::unknown_param_error(&specs, tc))
            .collect();
        // The third tuple element is the dispatch hook's OWN "I closed this row"
        // flag. It cannot be inferred from the entry's presence — see the closure.
        let mut subagent_results: HashMap<usize, (ToolResult, Option<f64>, Arc<StdAtomicBool>)> =
            if turn.is_cancelled() {
                HashMap::new()
            } else {
                let me: &Self = self;
                let futures: Vec<_> = tool_calls
                    .iter()
                    .enumerate()
                    .filter(|(idx, tc)| {
                        // A rejected call must never spawn a child (issue #93).
                        // These futures run BEFORE the dispatch loop below, so
                        // the rejection has to gate them HERE — a rejection that
                        // only lives in the loop would have paid for the child
                        // it then refused to report. Cancellation is not
                        // consulted here: the whole batch is already behind `if
                        // turn.is_cancelled()` above.
                        //
                        // `idx` is the call's ORIGINAL index in `tool_calls` —
                        // it comes from the `.enumerate()` BEFORE this filter
                        // and MUST stay that. The dispatch loop below keys
                        // `subagent_results.remove(&idx)` on the same original
                        // index; re-enumerating after this filter ("tidying" it
                        // into a 0-based position among the survivors) silently
                        // mis-keys every child result whenever a batch mixes
                        // rejected and accepted `subagent` calls. Do not
                        // renumber.
                        param_errors.get(*idx).is_none_or(|err| err.is_none())
                            && crate::harness::dispatch::is_enabled_subagent_call(
                                me.enabled_tools(),
                                tc,
                            )
                    })
                    .map(|(idx, tc)| {
                        let args = tc.arguments.clone();
                        // THE EARLY CLOSE, bound to THIS call's own id.
                        //
                        // A concurrent batch resolves its children out of order and
                        // then `join_all`s them, while the row's close is emitted in
                        // the SEQUENTIAL loop AFTER that barrier — so a finished
                        // child's card spins for as long as its slowest batch-mate.
                        // Closing here, at the moment the outcome is in hand, is what
                        // makes `general · 27s` read `27s` instead of the batch's
                        // total. Pinned by
                        // `a_hanging_batch_mate_does_not_strand_the_finished_row`
                        // (`harness/loop/tests/subagents.rs`), which FAILS with this
                        // hook passed as `None`.
                        //
                        // ONE CLOSE PER ROW, and the claim that makes it true: this
                        // hook is the ONLY close a concurrent `subagent` row gets.
                        // The sequential loop below still emits `tool_execution_end`
                        // for every call in the batch, so the two must not both fire
                        // — see the `already_closed` skip in that loop. Emitting
                        // twice is not a cosmetic duplicate: each close rewrites the
                        // display row, and the second one would overwrite the first
                        // with the same payload while doubling the frame count.
                        //
                        // `emit` takes `&self`, which is why this fits inside a
                        // future that holds only a SHARED borrow of the loop (the
                        // same constraint that keeps `fold_child_cost` out here and
                        // in the sequential loop below).
                        // The flag is SHARED, not inferred: the hook sets it when and
                        // ONLY when it emits the close. Inferring it from "a future
                        // existed for this index" is the bug this shape avoids — three
                        // of `dispatch_subagent_with_close`'s exits return BEFORE the
                        // hook runs (an absent dispatcher, a rejected `task`, a
                        // `tools:` refusal), and those rows still need the sequential
                        // loop's close. Keying the skip on the entry's PRESENCE would
                        // strand every one of them: measured, the desktop's
                        // `native_subagent_tool_without_a_manager_returns_an_error_result`
                        // reddens on it, with the turn settling and NO
                        // `tool_execution_end` emitted at all.
                        // `AtomicBool::default()` and NOT `new(false)`: the flag census counts every
                        // `false` literal in this body as one of its twelve flag
                        // answers, and this initialiser is a thirteenth that no arm
                        // owns. `Default` is `false` by definition, so nothing about
                        // the value changes.
                        let closed = Arc::new(StdAtomicBool::default());
                        let close_flag = Arc::clone(&closed);
                        // `move` over `close_flag` and `tc` ONLY — `self` is reached
                        // through `me`, the SHARED borrow already in scope, because a
                        // `move` closure capturing `self` directly would try to take it
                        // by VALUE out of a `&mut self` method.
                        let close = move |result: &ToolResult| {
                            me.emit(RpcEvent::tool_execution_end {
                                tool_call_id: tc.id.clone(),
                                tool_name: tc.name.clone(),
                                result: serde_json::to_value(result.clone()).unwrap_or(Value::Null),
                                is_error: result.is_error,
                            });
                            close_flag.store(true, Ordering::SeqCst);
                        };
                        async move {
                            let outcome = me
                                .dispatch_subagent_with_close(&args, turn, Some(&close))
                                .await;
                            (idx, (outcome.0, outcome.1, closed))
                        }
                    })
                    .collect();
                futures_util::future::join_all(futures)
                    .await
                    .into_iter()
                    .collect()
            };

        for (idx, tc) in tool_calls.iter().enumerate() {
            // THE PAIR: the result, and whether the PERMISSION GATE refused it.
            // The second half exists because a gate denial arrives as
            // `is_error: true` and is a USER decision, not a re-send
            // instruction — see `refused_before_the_model_could_act`'s first
            // exclusion. It is threaded from the two arms that CONSTRUCT the
            // denial rather than inferred from the result text, exactly as
            // `codemode`'s `run_nested` returns `(ToolResult, bool)` for the same
            // reason (its `denied` feeds the row's `denied` status, not `error`).
            // Did the CONCURRENT path already close this row? Answered by the
            // map removal BELOW and the flag it carries, and deliberately so:
            // `run_tool_batch`'s flag census (`source_lints.rs`,
            // `every_denial_marking_site_in_the_batch_is_accounted`) counts every
            // `false` in this body as one of its twelve flag answers, and a
            // `let mut ran = false;` above the match is a THIRTEENTH that no arm
            // owns. `subagent_results` holds one entry per call the futures
            // dispatched, keyed on the call's ORIGINAL index and removed EXACTLY
            // ONCE, so "this iteration took an entry" IS the witness — and it
            // cannot drift from the arm that produced it.
            // THE WITNESS, taken ONCE. `subagent_results` owns one entry per call
            // the futures dispatched, keyed on the call's ORIGINAL index, and the
            // removal below must be the ONLY one — a second `remove` for the same
            // index finds nothing and silently downgrades every concurrent child
            // to "not run". So the entry is held and its PRESENCE is what answers
            // "did the concurrent path run this?", while the entry itself feeds
            // the match.
            let concurrent_result = subagent_results.remove(&idx);
            // Did the dispatch hook already close this row? `Option<bool>` and NOT
            // a `bool` initialised to `false`, on purpose:
            // `source_lints::every_denial_marking_site_in_the_batch_is_accounted`
            // counts every `false` literal in this body as one of its twelve flag
            // answers, and a `let mut already_closed = false;` would be a thirteenth
            // that no arm owns. `None` is also the honest default — "no concurrent
            // run had an opinion about this row" — and it forces every reader to
            // name what happens when there was none.
            let mut already_closed: Option<bool> = None;
            let (result, denied, ran) = if crate::harness::dispatch::is_subagent_call(&tc.name) {
                match concurrent_result {
                    // A child that ran (or that the `SubagentWait` select
                    // itself cancelled) keeps its own result — unchanged.
                    //
                    // Its MONEY, however, is handled here and nowhere else.
                    // `fold_child_cost` adds the child's figure to THIS loop's
                    // accumulator and emits the parent's new total, so the
                    // parent's key has exactly ONE writer. The Supervisor used
                    // to emit a second, parent-keyed roll-up frame for every
                    // child; because a frame is a SNAPSHOT the two writers
                    // raced, and the parent's next frame — whose accumulator
                    // had never seen the child — erased the child's money
                    // (0.003 + child 0.002 + 0.006 stored as 0.009). The fold
                    // lives HERE rather than inside `dispatch_subagent` because
                    // the futures above hold a SHARED borrow of the loop; this
                    // loop is the only party that sees both its own calls and
                    // its children's outcomes, so it is the only legal owner of
                    // a total that spans both.
                    Some((result, child_cost, closed)) => {
                        self.fold_child_cost(child_cost);
                        already_closed = Some(closed.load(Ordering::SeqCst));
                        (result, false, false)
                    }
                    // CANCELLATION BEATS REJECTION: a call that never ran
                    // because the user stopped the turn must not be told to
                    // "fix the key and retry".
                    None if turn.is_cancelled() => (Self::cancelled_tool_result(), false, false),
                    // A rejected `subagent` was filtered out of the futures
                    // above, so it has NO entry here. This arm MUST precede the
                    // `dispatch_tool` fallback: that fallback routes a subagent
                    // call to `dispatch_subagent` (issue #93), so a rejection
                    // placed after it would dispatch the very child it rejects.
                    None if param_errors.get(idx).is_some_and(Option::is_some) => (
                        unknown_param_result(param_errors[idx].as_deref().unwrap_or_default()),
                        false,
                        false,
                    ),
                    None => self.dispatch_tool(tc, turn).await,
                }
            } else if turn.is_cancelled() {
                // Cancellation beats rejection (same rule, the sequential tools).
                (Self::cancelled_tool_result(), false, false)
            } else if let Some(Some(err)) = param_errors.get(idx) {
                // REJECTED, not warned: no dispatch, and deliberately NOT
                // `policy_verdict` / `gate_tool` — a call that will not run
                // must never raise a permission prompt.
                (unknown_param_result(err), false, false)
            } else {
                match self.policy_verdict(tc) {
                    Some(Decision::Ask) => {
                        // (T03) `guard_target` is `Some` exactly for a ROW-3
                        // guard ask (no rule matched, the write lands in an
                        // agent-definition dir, the Space is untrusted) — the
                        // boundary ask stays `None` and keeps its
                        // `trust-space` option list. The value is the RESOLVED
                        // target, so the prompt can name the real directory
                        // `allow-directory` would allow.
                        let guard = self.guard_target(tc);
                        if self.gate_tool(tc, turn, guard.as_deref()).await {
                            // The flag PROPAGATES rather than being pinned to
                            // `false`: a `sudo_exec` that passes this gate and is
                            // then refused at its OWN confirm prompt is still a
                            // person's "no", and this arm is the one that
                            // dispatches it.
                            self.dispatch_tool(tc, turn).await
                        } else {
                            // THE DENIAL ARM. `gate_tool` answers `false` for a
                            // `reject` click, a `Cancelled` (a Stop, or a closed
                            // session) and any outcome that is not one of the
                            // three ALLOW ids — every one of them a user
                            // decision. `denied: true` is the whole point of this
                            // tuple: the result below satisfies class 2 of the
                            // refusal predicate on its face (`is_error`, and for a
                            // malformed call a missing `required` key), and only
                            // this flag says "the user said no" rather than "the
                            // engine asked for a re-send".
                            (
                                ToolResult {
                                    content: vec![ContentBlock::Text {
                                        text: "permission denied".to_string(),
                                    }],
                                    details: None,
                                    is_error: true,
                                },
                                true,
                                // Nothing ran — the gate refused before dispatch.
                                false,
                            )
                        }
                    }
                    // The OTHER denial arm: a policy/rule `Deny` never prompts, so
                    // no user click is involved, but it is still the gate refusing
                    // rather than the executor — the user's own rule said no, and
                    // `deny_tool_result`'s wording is deliberately the executor's,
                    // which is exactly why `is_error` alone cannot tell the two
                    // apart. `codemode`'s sibling marks this arm `denied` too.
                    Some(Decision::Deny) => (self.deny_tool_result(tc), true, false),
                    // (finding 6) What reaches here: `Some(Decision::Allow)`,
                    // `None` (an ungated tool), and `Some(Decision::Confine)`
                    // — and `Confine` can ONLY be `bash`, because
                    // `decision_for`'s fourth parameter is the `PolicedTool`
                    // type and its `Confine` arm is spelled for `Shell` alone:
                    // a path tool's `Decision` is structurally incapable of
                    // being `Confine` (pinned by
                    // `path_tool_decisions_can_never_be_confine_at_the_type_level`).
                    // So dispatching IS the confined run: the `bash` executor
                    // reads `ctx.file_policy.shell` and sandboxes itself
                    // (Task 5's Landlock). Before the type, this arm silently
                    // ingested a `Confine` a mis-threaded `is_shell` boolean
                    // could produce for a path tool — an unsandboxed `read`
                    // under a tier that meant refusal; that combination is now
                    // unrepresentable at the SOURCE rather than explained here.
                    //
                    // The flag PROPAGATES. This is the arm a `sudo_exec` takes
                    // (`sudo_exec` is not a `POLICIED_TOOLS` name, so
                    // `policy_verdict` answers `None` and its confirm prompt is
                    // the only human decision in its path), so pinning `false`
                    // here would drop the refusal on the floor and re-arm the
                    // over-count this excludes.
                    _ => self.dispatch_tool(tc, turn).await,
                }
            };
            let result_value = serde_json::to_value(&result).unwrap_or(Value::Null);
            // (the turn-loop bound) THE REFUSAL, decided from the SAME
            // `param_errors` the arms above consulted (class 1 — never a second
            // `unknown_param_error` pass) plus the executor's own verdict and the
            // advertised `required` list (class 2). Computed HERE, per call,
            // inside the loop that produced the result, so the vector cannot
            // drift out of step with the batch.
            refused.push(refused_before_the_model_could_act(
                tc,
                param_errors.get(idx).and_then(Option::as_ref),
                &result,
                &specs,
                turn.is_cancelled(),
                denied,
                ran,
            ));
            turn_tool_results.push(result_value.clone());
            // ONE CLOSE PER ROW. A `subagent` call in a CONCURRENT batch has
            // already been closed by the dispatch futures' own hook (see the
            // `close` binding above), at the moment its child resolved rather
            // than here after the batch barrier — that is the whole point of the
            // hook. Emitting again would rewrite the same display row a second
            // time and double the frame count, so the concurrent path skips this
            // emission and keeps the transcript push and the persist below,
            // which are NOT duplicates and must still run for every call.
            //
            // The discriminator is `concurrent_result`, taken above the match:
            // `Some` means this iteration took the call's own entry out of
            // `subagent_results`, so the concurrent path ran it and its dispatch
            // hook already closed the row. Every other case — a rejection, a
            // cancellation, a sequential tool — never had an entry, so it is
            // closed here exactly as before.
            if already_closed != Some(true) {
                self.emit(RpcEvent::tool_execution_end {
                    tool_call_id: tc.id.clone(),
                    tool_name: tc.name.clone(),
                    result: result_value,
                    is_error: result.is_error,
                });
            }
            self.messages.push(ChatMessage {
                role: ChatRole::Tool,
                content: MessageContent::Blocks(result.content.clone()),
                tool_call_id: Some(tc.id.clone()),
                tool_calls: None,
            });
            self.persist_transcript_message();
        }
        self.note_context();
        // (the turn-loop bound) The refusal vector, index-aligned with
        // `tool_calls` by construction — one `push` per dispatch above, in the
        // same loop — NOT a second `unknown_param_error` pass (see this
        // function's docblock for why a recompute is the drift).
        debug_assert_eq!(
            refused.len(),
            tool_calls.len(),
            "one refusal per call in the batch"
        );
        (turn_tool_results, refused)
    }

    /// Close every tool row an ABANDONED attempt announced — the ONE close
    /// implementation behind issue #11.
    ///
    /// A `tool_call` row is opened when the model finishes NAMING a call
    /// (`consume_stream`'s `ProviderEvent::ToolCall` arm emits `toolcall_end` +
    /// `tool_execution_start`, and `normalize` renders either as a `tool_call`
    /// frame at `status: "in_progress"`). It leaves `in_progress` ONLY on a
    /// `tool_call_update` carrying `completed`/`failed`, which `normalize`
    /// derives from `tool_execution_end` ALONE (`normalize.rs`, the
    /// `RpcEvent::tool_execution_end` arm of `normalize`'s `match`) — it has
    /// no arm for `turn_end` / `agent_settled`. So an attempt that announced
    /// calls and then died without dispatching them leaves those rows spinning
    /// forever: the desktop reads a Subagent frozen on a stale tool name with a
    /// climbing duration while its tool count and cost keep rising.
    ///
    /// Three constraints are load-bearing here, each because of what breaks if
    /// this is "tidied":
    ///
    /// - **The caller passes the ordered `Vec<ToolCall>`, never
    ///   `TurnState::announced_tool_calls`.** That `HashSet` (`normalize.rs:72`)
    ///   is insert-only (no removal anywhere in the file) and it ALSO holds
    ///   compaction card ids (`compact:N`, minted in `normalize`'s
    ///   `RpcEvent::compaction_start` arm) which are closed
    ///   by `compaction_end`, not by `tool_execution_end` — closing from the set
    ///   would emit a bogus failed tool close for every compaction card the
    ///   session ever opened. The `Vec` is transcript order, which is what the
    ///   desktop reads these frames as.
    /// - **Frames only, never transcript rows.** No `ChatMessage { role: Tool }`
    ///   is pushed and nothing is appended to `turn_tool_results`: an abandoned
    ///   attempt persists NO assistant row, because the abandon path reaches
    ///   none of the `persist_transcript_message()` call sites — the user
    ///   prompt (`begin_turn`), the dispatched tool result (`run_tool_batch`),
    ///   the accepted assistant message (`handle_turn` over in `loop.rs`)
    ///   and the truncated reply ([`Self::handle_truncated_turn`], the fourth,
    ///   issue #190) — and neither `compactor.turn_abandoned` (watermark
    ///   arithmetic) nor `message_retracted` (an outbound frame to the Client)
    ///   writes the transcript. So a tool-result message here would dangle with no
    ///   preceding assistant `tool_calls` for the provider to pair against —
    ///   the orphan the provider 400s on. The fourth site does NOT weaken that:
    ///   a truncated turn persists its assistant row with `tool_calls: None`, so
    ///   even on the route that DOES write an assistant row there is nothing for
    ///   a tool result to pair against.
    /// - **The result text is `abandoned_tool_result()`, unchanged.** Several
    ///   tests pin it byte-for-byte; it is honest about the reason — the tool did
    ///   not FAIL, it was discarded.
    ///
    /// This stays a private `fn`, not `pub(super)`, and that visibility is part
    /// of the invariant: the parent module reaches a close only through the
    /// `pub(super)` settle functions, so it cannot open a close without settling.
    fn close_announced_tool_calls(&self, tool_calls: &[ToolCall]) {
        for tc in tool_calls {
            let result = Self::abandoned_tool_result();
            let result_value = serde_json::to_value(&result).unwrap_or(Value::Null);
            self.emit(RpcEvent::tool_execution_end {
                tool_call_id: tc.id.clone(),
                tool_name: tc.name.clone(),
                result: result_value,
                is_error: true,
            });
        }
    }

    /// Settle a CANCELLED turn: close what the abandoned attempt announced,
    /// then `turn_end` followed by `agent_settled`.
    ///
    /// `announced` is the abandoned attempt's `acc.tool_calls` — the calls it
    /// opened rows for and will never dispatch. It is `&[]` wherever no attempt
    /// is in scope (see the ten-site table in
    /// `docs/features/abandoned-tool-rows.md` §2); the close MUST precede
    /// `turn_end`, because `normalize` closes a row on `tool_execution_end` and
    /// on nothing that follows it.
    pub(super) fn settle_cancelled(&mut self, tool_results: Vec<Value>, announced: &[ToolCall]) {
        self.close_announced_tool_calls(announced);
        self.compactor.turn_abandoned(&self.messages);
        self.emit(RpcEvent::turn_end {
            message: Value::Null,
            tool_results,
        });
        self.emit(RpcEvent::agent_settled);
    }

    /// Settle a FAILED turn: close what the abandoned attempt announced, then
    /// `turn_end` followed by `agent_settled`. See [`Self::settle_cancelled`]
    /// for what `announced` is and why the close comes first.
    pub(super) fn settle_error(&mut self, tool_results: Vec<Value>, announced: &[ToolCall]) {
        self.close_announced_tool_calls(announced);
        self.compactor.turn_abandoned(&self.messages);
        self.emit(RpcEvent::turn_end {
            message: Value::Null,
            tool_results,
        });
        self.emit(RpcEvent::agent_settled);
    }

    /// Settle a TRUNCATED turn (issue #190): close what the cut-off attempt
    /// announced, then `turn_end` followed by `agent_settled`. See
    /// [`Self::settle_cancelled`] for what `announced` is and why the close comes
    /// first.
    ///
    /// **The body is `settle_error`, delegated.** It used to be `settle_error`
    /// MINUS `compactor.turn_abandoned`, and the docblock justified the omission
    /// with two claims. Both are false, and the arithmetic that says so is in
    /// `compact.rs`: `record_usage` (`:72`) writes `usage_watermark =
    /// messages.len() + 1` — the `+1` anticipates the reply the caller is about
    /// to append — and `turn_abandoned` (`:104`) early-returns on
    /// `usage_watermark <= messages.len()`. So the call does different things on
    /// the two halves of this route, and neither is what the old text claimed:
    ///
    /// * **text streamed** — [`Self::handle_truncated_turn`] pushes the reply
    ///   BEFORE settling, so `watermark == len`, the guard fires, and the call is
    ///   a NO-OP: Δ = 0 on `context_tokens`, `usage_base`, `usage_watermark` and
    ///   `pending_output`. The harm the old docblock predicted — "discount a real
    ///   message and reset the count to the bare anchor" — is unreachable. That
    ///   is what `turn_abandoned`'s own guard exists to prevent, and
    ///   `compact.rs:83-85` says in terms that the call is "safe to call on
    ///   EVERY turn exit" precisely BECAUSE it is a no-op when the append
    ///   happened (`:99-103` is the guard that buys that). This function
    ///   inverted that.
    ///   Pinned as the Δ = 0 fact by
    ///   `a_truncation_that_streamed_text_leaves_the_context_count_where_usage_put_it`.
    /// * **nothing streamed** — nothing is pushed, so `watermark == len + 1 >
    ///   len`, the guard does NOT fire, and the call ACTS. This is the half the
    ///   old text dismissed as "a no-op anyway", and acting on it is the whole
    ///   point. Leaving the call out left `context_tokens` at **150** instead of
    ///   **100** for a `Usage { input: 100, output: 50 }` + `Done(Length)` with no
    ///   text — 50 output tokens for a reply that was never persisted, with **0**
    ///   assistant rows in the transcript and the watermark still pointing at
    ///   index 1. The next turn then reads the threshold against that number: at
    ///   a window whose threshold sits between 100 and 150 it emitted **1
    ///   `compaction_start` and 3 model calls instead of 0 and 2** — a spurious
    ///   compaction, an extra summary call, the transcript rewritten. And the
    ///   inflation is self-perpetuating, because the watermark window swallows
    ///   that next prompt too (`refresh` estimates only `messages[watermark..]`).
    ///   Pinned by
    ///   `a_truncation_that_streamed_nothing_does_not_leave_phantom_output_tokens`
    ///   (the counter) and
    ///   `a_truncation_that_streamed_nothing_does_not_compact_the_next_turn`
    ///   (the spurious compaction — the pin that would have caught this).
    ///
    /// The wrapper therefore stays for its NAME and its docs, not for its body:
    /// the ten-site settle table in `docs/features/abandoned-tool-rows.md` §2
    /// names `settle_truncated` at site 9, and the `announced`-column discipline
    /// there depends on that name existing to carry a derivation. Two divergent
    /// copies of the same settle is what this function was, and the divergence
    /// was the bug.
    ///
    /// What does NOT change is the other half of this function's reason to exist.
    /// It NEVER dispatches. A truncated call's `arguments` arrived cut off
    /// mid-object, so `parse_arguments` hands back `{}` — and since issue #193
    /// that same `{}` arrives WITH a `defect`, which makes
    /// `unknown_param_error`'s HEAD ARM fire first and refuse the call there.
    ///
    /// The route this paragraph used to describe is therefore closed TWICE over,
    /// and both closures point the same way:
    /// * the checker now refuses a defective call before the permission gate and
    ///   the executor are ever consulted, naming the parse error instead of the
    ///   missing parameter (that arm deliberately fires for EVERY defective call,
    ///   disabled or unknown tool included — see rule 0 in `tool_specs`);
    /// * and this route never reaches the checker at all. The old chain —
    ///   `unknown_param_error` PASSING (it checks only EXTRANEOUS keys, and `{}`
    ///   has none), the permission gate returning `Allow` because there is no
    ///   `path` to judge, and the executor then refusing with ``write: missing
    ///   `path` or `content` parameter`` — could not run here, because
    ///   `handle_truncated_turn` settles and returns BEFORE any batch is
    ///   dispatched. So the accurate verb is not that the calls are REFUSED at
    ///   this layer, one station earlier: they are never dispatched, and
    ///   [`Self::close_announced_tool_calls`] CLOSES each one's row with
    ///   `abandoned_tool_result()`'s sentence — the same treatment this
    ///   docblock's own first paragraph states ("close what the cut-off attempt
    ///   announced") and §2's site 9 derives.
    ///
    /// Either way the misleading card never renders: a red refusal blaming the
    /// model for a parameter the output cap never let it send (566 such rows are
    /// measured in this machine's DB). Industry is unanimous that a length stop
    /// never executes — `vercel/ai`'s `isToolExecutionAllowedFinishReason`, pi's
    /// `failToolCallsFromTruncatedMessage`, opencode's `pendingCalls()` returning
    /// `[]`, codex never dispatching `partial_output`, and Anthropic's own SDK
    /// Tool Runner, which maps `max_tokens → "stop"` with the docstring "its
    /// tool_use blocks must not be executed." The gate is therefore per-turn, and
    /// the per-call refinement (cline's "a closed JSON object cannot be the
    /// prefix of a longer one") buys nothing, because
    /// [`Self::close_announced_tool_calls`] already gives each call its own
    /// precise error either way. Decision 2 / ADR 0108. The one thing the defect
    /// does NOT change is that conclusion: a truncated call closes with
    /// `abandoned_tool_result()`'s sentence and NEVER with the head arm's,
    /// because this route settles before the batch that would have run the
    /// checker ever starts — pinned by
    /// `a_truncated_turns_tool_calls_are_closed_as_abandoned_and_never_dispatched`.
    pub(super) fn settle_truncated(&mut self, tool_results: Vec<Value>, announced: &[ToolCall]) {
        // Identical to an errored exit — INCLUDING the `turn_abandoned` this used
        // to skip. See the docblock: skipping it was measured to inflate the
        // count by the phantom reply's output and to buy a spurious compaction on
        // the NEXT turn.
        self.settle_error(tool_results, announced);
    }
}
