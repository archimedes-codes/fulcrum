---
status: accepted
date: 2026-10-30
superseded-by:
---

# Two-stage asynchronous session titling with wire isolation

> ⚠ **This number is shared with another ADR.** A second ADR carries the same number, and
> a bare "ADR 0086" citation cannot tell them apart — **cite the slug, not the number**.
> The files were NOT renumbered: 47 bare citations point at 0086 across the repo, and
> moving one would leave every one of them resolving to the WRONG decision, which is a
> silent mis-direction and worse than an ambiguous one.
>
> The other one is glossary-names-govern-new-code (`0086-glossary-names-govern-new-code-and-are-repaired-on-touch-not-by-sweep.md`).

ADR 0037 introduced single-stage Supervisor-side session titling, executing on the first turn's `agent_end` hook and writing with `WHERE title IS NULL`. In practice, the initial exchange often represents preliminary greetings or setup, resulting in premature or poorly descriptive titles. Additionally, sending the raw session id on title generation requests polluted LiteLLM and proxy session tracking with auxiliary title calls.

We decide:
1. **Two-stage lifecycle (`title_stage: 0 -> 1 -> 2`)**:
   - **Stage 1 (Initial)**: Triggered on turn 1 (`title_stage == 0 && interactions >= 1`). Generates a title from the first exchange (`first_exchange_text`). Advances `title_stage` from 0 to 1.
   - **Stage 2 (Settled / Re-titling)**: Triggered when user interactions reach 5 (`title_stage == 1 && interactions >= 5`). Uses a multi-turn conversation excerpt (`multi_turn_exchange_text`) collecting up to 5 user interactions (prompts and answered `ask` selections) along with closing assistant responses. Advances `title_stage` from 1 to 2.
   - **Settled state**: Turns after stage 2 (`title_stage >= 2`) are complete no-ops and never invoke the model. Resuming a session already at stage 2 never invokes titling. Resuming at stage 1 evaluates interaction count and triggers stage 2 once 5 interactions are reached.
   - **Manual rename invariant**: Any future manual rename command must set `title_stage = 2` so that auto-titling at interaction 5 never overwrites a user-chosen title.
2. **Atomic state transitions**:
   - Stored in SQLite `sessions.title_stage INTEGER NOT NULL DEFAULT 0`.
   - Written conditionally via `UPDATE sessions SET title = ?2, title_stage = ?4 WHERE id = ?1 AND title_stage = ?3`.
   - If the stage changes mid-flight (e.g. concurrent race or external write), the statement matches 0 rows and drops the write harmlessly without counting as a failure.
3. **Wire isolation (`{id}-title`)**:
   - Model requests for titling carry `session_id: Some(format!("{session_id}-title"))` using `TITLE_SESSION_SUFFIX`.
   - The transport layer (`litellm_headers`) detects `TITLE_SESSION_SUFFIX` and emits `x-litellm-session-id: {session_id}-title` with a unique request ID `x-request-id: {session_id}-title-{uuid}`, isolating title queries from main session telemetry.
   - ADR 0109 **removes this bound**: the titling request now always sends `max_tokens: None`. A bounded cap on a thinking route bounds the *visible* output rather than the cost — a probe measured `xhigh` + `max_tokens: 2048` returning 2048 reasoning tokens and zero visible characters — so what bounds a runaway is the 30 s `NAME_REQUEST_TIMEOUT`, not a token budget. See ADR 0109.
   - On `FinishReason::Length`, the cleaned title is accepted only if it has at least 2 words and no newlines.
4. **Failure logging (ADR 0110):** a naming failure is recorded through `fulcrum_harness::diagnostics` to `diagnostics.log`, which is **always on** — no `FULCRUM_DEBUG=1` gate. The gated `debuglog` switch deliberately does not flip, because `supervisor.log` carries the full protocol transcript. The 3-failure budget is unchanged; only its channel moved. See ADR 0110.

Fold addendum (2026-12-12, ADR 0140): the `max_tokens` sub-item under **3. Wire isolation** and the new
**4. Failure logging** were both added in this pass, so this file and its predecessor `0037` do not hand a
reader a superseded `max_tokens: 100` bound or a silent `eprintln!` failure path. Both come from ADRs
`0109` and `0110`, which postdate this file and were never amended into it. Neither edit changes a
decision; `0109` and `0110` remain untouched.
