---
status: current
last-verified: 2026-12-09
verified-by: >-
  local research — 4 researcher angles (wire protocol + ACP spec, the persistence seam, in-repo
  duration precedent, industry convention) plus inline re-verification of every contested claim by
  the orchestrating session at main = 977162f6. Three of the card's own load-bearing claims were
  REFUTED and are corrected below; one angle's headline claim ("timestampSpanSeconds has zero
  hits") was also refuted by measurement and discarded. The reducer-semantics and which-clock
  findings were EXECUTED as throwaway vitest probes against the real reducer and the real
  component (7 assertions, then deleted — no probe is shipped), not read off the source.
  Engine-side claims cite the sibling checkout /home/daniel/Coding/Fulcrum/fulcrum
  (fulcrum-harness, pinned by crates.io in this repo's Cargo.lock) and name the crate, never a
  version.
task: tsk_92d3b9fb-2e2b-4a99-846d-88f14259c831
---

# A tool call's DURATION is never recorded — but the END already is, and it is the START that is lost

> ## A note on the citations below
>
> This reading cites files the mail-app documentation pass deleted — `ChatStream`, `SpacesList`,
> `TasksBoard`, `TaskDetailDialog`, `PermissionReport.tsx`, `AgentRow.tsx` — so any LINE-NUMBERED
> citation into them is stale, and a reader following one lands on nothing. Its `status:` stays
> `current` because the FINDING outlives the file: the mechanism it measured is elsewhere or is
> still live. Re-check a path before trusting one here.


> **Baseline stamp (added 2026-12-09 at desktop HEAD `b5b8d21d`; the body below is the record as
> written at `977162f6`, kept verbatim).** Every measurement in this report was taken at desktop
> `977162f6` — main's tip then, and still main's tip when this stamp was added — with the engine
> sibling at `d8fe944`. **The fix landed after this report was written** and moved several of its
> anchors, so no `file:line` citation in the body is current at HEAD:
>
> - the display span function was **renamed `timestampSpanSeconds` → `workSpanSeconds`** and its
>   input changed from a span of `at` stamps to earliest tool `startedAt` → latest tool `at`
>   (desktop `7f78b8e8`; the `startedAt` field itself landed one commit earlier, `c5897ca8`).
>   **`timestampSpanSeconds` no longer exists anywhere in `src/`** — `grep -rn timestampSpanSeconds
>   src/` returns nothing at desktop HEAD `b5b8d21d`, run 2026-12-09.
> - the engine now ships the announce's START instant on every `tool_call` frame (engine `8eed372`,
>   "feat(normalize): every tool_call frame carries its START instant (#51)"), and the desktop pin
>   moved to `fulcrum-harness` 0.12.4 (desktop `2ab88573`). The version is quoted as the measured
>   state of the pin at this stamp, never as a citation — read the pin from `src-tauri/Cargo.toml`
>   and `Cargo.lock` when you need it.
> - the single span test this report names by line was **rewritten**, and §12's count moved; both are
>   re-measured at `b5b8d21d` in §12, and the Evidence block carries the full re-audit.
>
> The fix-landing hashes are branch-local at the time of writing and will be orphaned by the squash,
> so they are named here only as the dated note's description of *what changed*, with every change
> stated in words alongside (ADR 0125 §3, quote-first); they are not citations.

## Executive summary

The card that filed this found a real defect and diagnosed its mechanism incorrectly. **Three of
its load-bearing claims do not survive contact with the code**, and the correct diagnosis is both
sharper and cheaper than the one it filed.

The card's premise — *"Part 1 must record the end time and persist it — a payload/schema change"* —
is **inverted**. The end time is *already persisted*. What is destroyed is the **start**:

1. **While a group is running**, `timestampSpanSeconds` is **unreachable**. The live clock wins
   (`WorkingGroupCard.tsx:188`, `liveDurationSec ?? timestampSpanSeconds(messages)`), and
   `liveDurationSec` is seeded *unconditionally* on every running entry (`:178`, with a comment
   explaining why). The start-time span is dead code on this path.
2. **After a restart**, the span does **not** vanish to 0. The persisted `messages.created_at` is
   re-stamped on every flush by a code path that takes **no timestamp argument at all**, so it holds
   the *last flush* — an end-ish instant, not a start. The reloaded span is therefore a span of
   **end-ish stamps**: closer to the truth than the card says, and entirely by accident.
3. **The missing instant is the START.** `tool_call_update` spreads `...prev` and discards the
   settle frame's arrival stamp, and `hydrateRow` overwrites what remains with `row.createdAt`.

So the defect is not "we never record the end". It is: **one label, two different quantities,
neither of which is the thing the label names.** A running row prints wall-clock-since-first-render
(includes render latency, dies with the process). A hydrated row prints the gap between last-flush
stamps of different calls (a real approximation of elapsed work, arrived at unintentionally, and
unpinned by anything).

**One test pins the span** (`WorkingGroupCard.test.tsx:255`); **no test asserts a tool-call's `at`
at all** — every reducer/store tool-call test uses `toMatchObject`, so it cannot fail if the arm
changes. The blast radius is small. The decision about *what to store* is not.

## Findings

### 1. The header has two clocks behind one label, and only one of them is a duration

`src/components/WorkingGroupCard.tsx:188` —
`const durationSec = liveDurationSec ?? timestampSpanSeconds(messages);`

| Path | What prints | Is it a duration? | Survives restart? |
|---|---|---|---|
| Group running | `liveDurationSec` = `Date.now() - firstStartTimeRef.current` (`:58-60`, seeded `:141-143`, `:178`) | **Yes**, wall clock since first render | No — a `useRef` seeded during render |
| Group mounted settled (every hydrated transcript) | `timestampSpanSeconds` = `last.at - first.at` (`:75-82`) | **No** — a span of `at` stamps, whichever end those are | Yes, recomputed from disk |

**VERIFIED by execution.** A throwaway probe rendering the real component confirmed: a settled
mount with `at` 10 000 / 24 000 prints `14 seconds`; the *same* fixture with the second call
`pending` prints **no** `14 seconds` — the live clock has already taken the slot.

A second consequence: `timestampSpanSeconds` returns `undefined` for **two different states** —
`messages.length < 2` (`:76`, genuinely nothing to report) and `diffMs < 1000` (`:80`, **a duration
that exists but is sub-second**). The row cannot distinguish "unmeasurable" from "fast". That is the
Part 2 question in miniature, and it exists *today*, before any storage change.

### 2. The persisted `created_at` is an END time. The card has this backwards.

**Every instant this report compares is the same unit and the same clock**: `tool_started_at` (the
announce's START) and the `created_at` column are both **unix milliseconds**, both stamped by the
engine's `clock::now_ms()` — which reads `SystemTime::now().duration_since(UNIX_EPOCH)` and takes
`as_millis()`, so a start, an end, and a rendered span are never off by a factor of a thousand
(engine `src/clock.rs`; crate named, version never quoted).

`Db::record_message` takes **four parameters and no timestamp**
(`src-tauri/src/storage/db/messages.rs:28-42`):

```rust
pub fn record_message(&self, session_id: &str, kind: &str, message_key: Option<&str>, payload_json: &str)
// ... ON CONFLICT ... DO UPDATE SET payload_json = excluded.payload_json, created_at = excluded.created_at
    params![session_id, kind, message_key, payload_json, now_ms()]   // ← a FRESH stamp, per statement
```

The engine *does* send a per-update `DisplayRow.created_at` (engine `src/normalize.rs:963`, `:997` —
`created_at: now_ms()` on both the `tool_call` and `tool_call_update` arms), and the desktop
**discards it**: `persist_display` (`src-tauri/src/agent/harness/store.rs:118-131`) calls the 4-arg
form, so the engine's value has nowhere to go.

**Therefore:** a tool call that streams updates lands **one row** (keyed
`(session_id, kind, toolCallId)`) whose `created_at` is the instant of its **last** flush. The column
is an end-ish instant. The module doc says as much — *"transcript order is `id` … never this column"*
(`messages.rs:65-67`).

`record_messages_batch` (`messages.rs:91`) stamps **one `now` for the whole batch**, so on the
batched path the floor is "time since the last drain of that session", bounded by
`DEFAULT_FLUSH_INTERVAL` = 250 ms (`src-tauri/src/storage/batching.rs:276`) but unbounded if the
session then goes quiet.

### 3. Executed: the live path keeps START and throws away the settle

Against the real `applySessionUpdate`, with a settle frame arriving 30 s after the call:

- `case "tool_call_update"` spreads `...prev` and reassigns `title`/`status`/`diff`/`rawInput`/
  `rawOutput` only — **`at` survives untouched** (`reducer.ts:377-390`; batch twin `:524-531`).
- The settle's arrival stamp appears **nowhere** in the resulting row (`JSON.stringify` of the
  message does not contain it).
- A sequential 3-call run where call 3 takes 30 s reports a span of **2 seconds**.

So live, `at` is a **START**. On disk, `created_at` is an **END**. The same field name means
different ends of the call on either side of the restart — which is why the label cannot be trusted
on either path.

### 4. `timestampSpanSeconds` was a fallback written beside a correct clock, then never revisited

`git log --oneline --all -- src/components/WorkingGroupCard.tsx` puts its birth at `6bfc6595`, in
the same diff as the live timer:

```
+  const durationSec = liveDurationSec ?? timestampSpanSeconds(messages);
+            {!anyPending && durationSec !== undefined && (
```

`6ba731d6` fixed the **shape** and says so in its message — *"Verified: 1s → 7s while running, 7s
frozen after settle"* — and touched the number nowhere.

**No ADR, no commit message, and no test states an intent to use a start-time span.** It is an
omission, not a decision. (`docs/decisions/0055-subagent-liveness-is-tool-boundaries-not-duration.md`
is the closest ADR and is about backend reaping, not display — though it is evidence the repo has
already concluded a wall-clock duration is the wrong *liveness* signal.)

### 5. A comment in the same file now contradicts the code — and a plan that trusts it plans against a non-existent gate

`WorkingGroupCard.tsx:236-239` still asserts:

> `The elapsed segment stays gated on !anyPending — while a group is running the live timer has not
> been seeded (it is set when the group settles), so a running row would print the span of START times`

Both premises are false. The segment is **not** gated (`:249` is `{durationSec !== undefined && …}`,
no `!anyPending`), and the timer **is** seeded while running (`:178`, whose comment explains at
length why it must be). `6ba731d6` rewrote the code and left the comment. The same file says the
opposite at `:246-248`.

### 6. The engine already ships exactly this field — for the object one level up

Engine `src/subagent_types.rs:106-119`: `SubagentMetrics.duration_ms`, measured with a **monotonic**
clock (`Instant::now()` → `.elapsed()`, engine `src/worker/manager/subagent_flow.rs:1054`, `:1316`),
crossing as `durationMs` and rendered today by this repo at
`src/components/SubagentDelegatingCard.tsx:85-96` (`now - startedAt` while running,
`metrics.durationMs` once settled).

Same engine, same emit site, one field apart: **per-subagent duration exists; per-tool-call is
absent.** The asymmetry is the cleanest statement of what is missing.

The struct's sibling field is also the precedent for the *encoding*: `cost` is documented as
*"`None` = no call reported a cost — NOT zero; `Some(0.0)` = a call reported a real zero, which IS
a figure."* An absent duration must not collapse to `0`.

### 7. A terminal frame does arrive — but it is not always there, and not always about a tool

Engine `src/normalize.rs:549-558` emits `tool_call_update` with `status: completed|failed` on
`tool_execution_end`, synchronously in the same body that observes the result
(`src/harness/loop/emit.rs:47-61`) — so the frame is on the wire within a handful of instructions.

Three qualifications, all of which a naive "terminal frame ⇒ tool ended then" reading gets wrong:

- **Frames can be LOST.** `tokio::sync::broadcast::channel(256)` (engine `src/worker/client.rs:517`)
  whose `Lagged` arm logs and `continue`s (engine `src/worker/manager/pump.rs:57-77`). This repo
  documents the same hazard independently at `src/lib/subagentActivity.ts:280-289`, and
  `finalizeSessionMessages` (`reducer.ts:553-559`) papers over it by marking still-`pending` rows
  `failed` at close. **An orphan row has no end, live or persisted.**
- **`tool_call_update` is not tool-only.** Compaction emits one (engine `src/normalize.rs:616-670`)
  and the Supervisor synthesises one for a torn-down child's open rows (engine
  `src/worker/manager/subagent_flow.rs:1626-1635`). The frame's identity must be trusted, not just
  its status.
- **Renderer batching undoes precision.** `src/store/sessions.ts:2778` takes **one `Date.now()` per
  `requestAnimationFrame` batch** for every frame in it, so tools settling inside one frame share a
  stamp. The engine went to real trouble to avoid exactly this on its side (the concurrent
  early-close hook, engine `src/harness/loop/turn.rs:1252-1256`), and the renderer re-introduces it.

### 8. There is no ACP peer on this wire, so ACP's field rule is not a binding constraint

`grep -rn "agent-client-protocol" Cargo.toml src-tauri/Cargo.toml` returns nothing. The `sessionUpdate`
vocabulary is ACP-*shaped* but the transport is a private stdio JSONL protocol between two first-party
processes; `docs/research/pi-rpc-replaces-acp.md` (`status: retired`) records the replacement.

For the record: the upstream spec's `tool_call` / `tool_call_update` field tables define **no timing
field in any version**
(https://agentclientprotocol.com/protocol/v1/tool-calls), and its extensibility rules say
*"Implementations MUST NOT add any custom fields at the root of a type that's part of the
specification"* while offering `_meta` with reverse-DNS keys
(https://agentclientprotocol.com/protocol/v1/extensibility). So if the wire ever becomes
conformant again, a root-level `endedAt` would be spec-illegal and `_meta` the only legal ride. The
spec has **no stated posture on timing** — it is silent, and no ACP-repo RFD proposing tool-call
timing was found.

### 9. Storage: the payload is the cheap home, and there is an exact precedent

**`payload_json` reads are schemaless and defensive.** `hydrateRow` parses to
`Record<string, unknown>` and narrows every access
(`src/lib/transcript/reducer.ts:566-570`); unknown keys are ignored structurally, and the module doc
states the intent — *"`payloadJson` is disk bytes, parsed defensively."*

**The precedent is the same use case.** Engine `src/normalize.rs:887-897` adds `payload["disposition"]`
with no migration and no struct change, explicitly *so a client can hydrate the disposition from
disk (the desktop's in-memory `stopReasons` map dies on restart)*. Read back defensively at
`src/lib/transcript/reducer.ts:188-196`. Note its *conditioned* write — the comment reasons that an
unconditional write would redden an existing byte-exact pin.

**Byte cost, measured** (one numeric field on realistic payloads): **+24 B** on a 196 B bash row,
**+24 B (0.12 %)** on a 20 KB row. Not an argument either way.

**A new column is materially more expensive, on both sides of the engine boundary:**

- `MessageRow` is **engine-owned** — `src-tauri/src/storage/db/mod.rs:47` is
  `pub use fulcrum_harness::store_rows::{MessageRow, SessionRow};`, and the engine is a
  **crates.io pin** (`src-tauri/Cargo.toml:215`, `Cargo.lock:1713-1716`). A field addition is an
  engine edit + publish + `Cargo.lock` commit.
- The engine **hard-rejects an unexpected column**: `verify_shapes` returns `DbError::SchemaFork` on
  any extra column (engine `src/db/mod.rs:487-503`), pinned by `fulcrum/schema-sha.txt`.
- Desktop-side: `MESSAGE_COLUMNS: [&str; 6]` + a compile-time arity tie + `message_row_from`
  (`src-tauri/src/storage/db/rows.rs:103-133`), the INSERT/UPDATE SQL, the TS mirror
  (`src/lib/tauri/types.ts:1375-1385`), and the hand-maintained `GATED` registry
  (`src-tauri/src/storage/db/tests/open.rs:1033`) — which has **no `messages` column today**, so
  there is no fixture precedent to copy.
- There is **no numbered migration system**: `migrations.rs` is five named idempotent backfills, and
  the schema is `CREATE TABLE IF NOT EXISTS` plus probe-guarded `ALTER TABLE ADD COLUMN` in `Db::open`
  (`src-tauri/src/storage/db/mod.rs:289-780`, the helper at `:74-93`). `PRAGMA user_version`
  versions the **retention sweep**, not the schema (`retention.rs:258`, `:279`) — hijacking it would
  be wrong.

**Deriving from `created_at` alone is not a storage option but it is where the real finding is** —
see §11.

### 10. `at` is cheap to change, with exactly one ordering read to watch

Every `.at` read on a `Message` was enumerated. **None is transcript order** (`tailSignatureOf`,
`src/components/chat/transcriptScrollHelpers.ts:7-20, never reads it) and none is identity
(`mergeDedupeKey` for a tool call is `tool-call|<id>|<title>|<status>`, engine-side
`src/lib/transcript/identity.ts:65-66` — `at` is an added discriminator, not the identity).

The two real `tool-call` consumers:

- **`src/lib/subagentActivity.ts:407`** — `now - inFlightTool.at` is a **live clock** for the
  in-flight tool line. **This is why re-stamping `at` is the wrong fix:** it would convert every
  `bash: 1m29s` into `0s`. The repo has already ruled on this exact hazard, verbatim, at
  `subagentActivity.ts:343-357` — *"The per-tool CLOCK … is NOT safe to surface in a collapsed
  header: an orphaned tool row (the settle never arrived) strands it."*
- **`src/components/ChangesGroupCard.tsx:75`** — `messages.reduce((a, b) => (b.at >= a.at ? b : a))`
  orders members to pick which to name, but only while `anyPending` and on a *different* unit type.

### 11. The framing this report replaces, in one line

> The card filed: *"record the END, it is missing."*
> The measurement: **the END is already on disk (as `created_at`, by accident and unpinned); the
> START is what is destroyed on hydrate.** So the question is not "where do we put an end time" but
> **"what preserves the start across a restart, and do we then trust an end-ish column as the end?"**

Adopting "`end = created_at`" would be an **accidental contract**: nothing pins it (`store.rs:265`
sends `created_at: 2` then `4` and asserts **neither** — the test proves row count and payload
refresh only), and `messages.rs:65-67` explicitly disclaims the column as an ordering key. It would
break silently on any change to `record_message`'s signature.

### 12. Blast radius: one test

Executed at this HEAD: `WorkingGroupCard.test.tsx` + `reducer.test.ts` → **53 passed**.

> **Re-measured at `b5b8d21d`, 2026-12-09 (the fix pass): the pair now passes 66 tests** (19 + 47),
> not 53. Instrument: `npx vitest run src/components/WorkingGroupCard.test.tsx
> src/lib/transcript/reducer.test.ts` → `Test Files 2 passed (2)` / `Tests 66 passed (66)`; the
> per-file split is vitest's own `(19 tests)` line. **The executed number is what the runner prints —
> not a grep of `it(`**, which under-counts `reducer.test.ts` at 43 because 4 of its tests sit inside
> the `it.each` at `:874`; `docs/agents/test-counts-and-splits.md` states the rule (a count that is
> not compiler/runner-derived is wrong). The growth 53 → 66 is the fix's own witnesses across THREE
> commits: `c5897ca8` +4 reducer `startedAt` tests (executed 53 → 61), `7f78b8e8` +3 net
> `WorkingGroupCard` tests — the measured-span, the omission and sub-second witnesses, the last
> replacing the one it rewrote in place (61 → 64) — and `fdb232b4` +2, the kind-filter and
> precedence witnesses (64 → 66). Everything below is the record as written at `977162f6`; the one
> test it names by line was rewritten — see the bullet under it and the Evidence block's re-audit.

- **The only pin on the span:** `WorkingGroupCard.test.tsx:255` *"displays elapsed duration from
  timestamps on settled groups"* — fixtures `at` 10 000 / 24 000, asserts `screen.getByText("14
  seconds")`. It pins the arithmetic, and **cannot distinguish** "14 seconds because a span" from
  "14 seconds because a real duration".
  *(At `b5b8d21d` this test was rewritten as *"prints the group's measured work span once settled"* —
  it still asserts `14 seconds`, now from a `startedAt`/`at` fixture, and the file gained the
  precedence and kind-filter witnesses named in the re-measurement above.)*
- **Duration-blind end-to-end tests:** `ChatStream.test.tsx:2528` stamps both frames with the same
  `Date.now()`; `TranscriptUnitList.test.tsx:103` gives every tool `at: 4`. Both fall under the
  `< 1000 ms` guard and assert nothing about a clock.
- **The reducer cannot fail on an `at` change:** `reducer.test.ts:231` and `store/sessions.test.ts:340`,
  `:360` all use `toMatchObject` and never assert `at`, despite passing `at: 100/150/200`.
  `reducer.test.ts:739` *("produces the exact same result as folding applySessionUpdate without
  mutating input")* **would** catch a batch/singular divergence — the real risk if a fix lands in only
  one of the two arms.
- `transcriptRow.test.tsx:80-103` renders the component with **no `at` field at all** (`as never`), so
  both `.at` reads are `undefined` — a live NaN-shape hole in a test, not in production.

### 13. Part 2 — what to show when a duration is genuinely unknown (left open, deliberately)

The repo has **three** conventions and they are *not* interchangeable:

| Convention | Where | Pinned by |
|---|---|---|
| **Omit the segment** | `SubagentDelegatingCard.tsx:263-268` (`durationMs !== undefined && > 0`) | `SubagentDelegatingCard.headerSummary.test.tsx:240` *"omits the clock when the child's elapsed span is not positive"* |
| **A muted admission label** | `Reasoning.tsx:362-373` → `Thought · a few seconds`, same `text-foreground-subtlest`, row keeps its shape | `Reasoning.test.tsx:40`, `MessageBubble.test.tsx:59` |
| **Em-dash** | `AgentRow.tsx:140` etc. — **settings/agents surfaces only, never a duration** | `skills.test.ts:432` actively asserts `not.toContain("—")` |

The subject already omits (`durationSec !== undefined && …`). The sibling it was built to match —
`WorkingGroupCard.tsx:119` names `Thought · N seconds` as the design target — is the one that prints
an **admission label** instead. Note the sibling has its own instance of this defect: it never reads
`message.at`, so **after a restart every settled thought reads `Thought · a few seconds` forever**.

**This is a product decision, not a research finding, and the owner left it open on purpose.** The
next session decides it. Two constraints it must respect: today's `undefined` conflates "nothing to
report" with "fast" (§1), and an absent duration must not collapse to `0` (§6, the `cost` precedent).

### 14. Industry convention (context, not prescription)

Settled durations in comparable agent UIs are **turn/task-level totals from client-stamped instants**
(Claude Code's `Sautéed for 23s`, Zed's `Used 4 tools · 6s`, Gemini's "Execution time"); per-*tool-call*
durations appear only where a local runner measures them. **A span of message start times is not a
pattern anyone else uses.** OpenTelemetry supplies the principled vocabulary this repo should borrow:
a duration is derived from start + end instants; **an unended span is a first-class detectable state,
never a zero** (`end_time_unix_nano = 0` would claim "ended at the Unix epoch"); in-process durations
use a monotonic clock. Providers send no tool timing (Anthropic's stream events, OpenAI's single
fixed `created`), which is why arrival-stamping is the client's job here.

## Evidence

**Baseline of the measurements below** (front-matter `verified-by`, restated): desktop `977162f6`,
engine sibling `d8fe944`, 2026-12-09. The fix landed afterwards — see the baseline stamp below the
title — so the line numbers in this block are the ones measured at `977162f6`, not HEAD's.

**This repo** — worktree `/home/daniel/Coding/Fulcrum/archimedes-tool-call-duration`, branch
`feature/tool-call-duration`, `977162f6`, tree clean at measurement time. All paths relative to that
root.

- `src/components/WorkingGroupCard.tsx:58-60, 75-83, 119, 139-143, 155-188, 236-249`
- `src/lib/transcript/reducer.ts:188-196, 285-292, 342-354, 357-391, 486-499, 503-537, 553-559, 566-570, 595, 609, 621, 642, 650`
- `src/lib/sessionTypes.ts:33-48` · `src/lib/tauri/types.ts:1077-1094, 1120-1123, 1261, 1375-1385`
- `src/lib/subagentActivity.ts:280-289, 343-357, 407` · `src/lib/toolGroups.ts:3-10` · `src/lib/transcript/identity.ts:65-66` · `src/lib/transcript/unitKeys.ts:20-41`
- `src/components/Reasoning.tsx:106-156, 356-384` · `src/components/SubagentDelegatingCard.tsx:81-96, 263-268` · `src/components/ChangesGroupCard.tsx:70-80`
- `src/components/chat/transcriptScrollHelpers.ts:7-20` · `src/store/sessions.ts:270, 2775-2798` · `src/lib/batchSessionUpdates.ts`
- `src-tauri/src/storage/db/messages.rs:20-44, 65-67, 88-105, 107-113` · `src-tauri/src/storage/db/mod.rs:47, 74-93, 289-780, 918-919` · `src-tauri/src/storage/db/rows.rs:103-133` · `src-tauri/src/storage/db/migrations.rs` · `src-tauri/src/storage/db/retention.rs:258, 279` · `src-tauri/src/storage/db/tests/open.rs:1033` · `src-tauri/src/storage/batching.rs:276`
- `src-tauri/src/agent/harness/store.rs:69, 118-131, 262-319` · `src-tauri/src/agent/harness/mod.rs:80` · `src-tauri/Cargo.toml:215` · `Cargo.lock:1713-1716`
- Tests: `src/components/WorkingGroupCard.test.tsx:52, 161, 187, 209, 247, 255, 299` · `src/components/ChatStream.test.tsx:2528` · `src/components/chat/TranscriptUnitList.test.tsx:103` · `src/components/lib/transcriptRow.test.tsx:80-145` · `src/lib/transcript/reducer.test.ts:231, 739` · `src/store/sessions.test.ts:340, 360` · `src/components/Reasoning.test.tsx:40, 165` · `src/components/SubagentDelegatingCard.headerSummary.test.tsx:240` · `src/lib/skills.test.ts:432`
- Docs: `docs/research/pi-rpc-replaces-acp.md` · `docs/research/subagent-delegating-header-summary-text.md:293-297` · `docs/decisions/0055-subagent-liveness-is-tool-boundaries-not-duration.md`

**Engine** — sibling checkout `/home/daniel/Coding/Fulcrum/fulcrum` (`d8fe944`, the engine HEAD at
the baseline above), read-only, = the crates.io-pinned `fulcrum-harness`. Crate named, version not
quoted in the body.

- `src/normalize.rs:549-558, 616-670, 887-897, 963, 997` · `src/events.rs:172-178` · `src/clock.rs:39-45`
- `src/harness/loop/emit.rs:47-61` · `src/harness/loop/turn.rs:1252-1256, 1302-1309` · `src/subagent_types.rs:104-119` · `src/worker/manager/subagent_flow.rs:1054, 1316, 1626-1635`
- `src/worker/client.rs:517` · `src/worker/manager/pump.rs:57-77` · `src/worker/sink.rs:35-72`
- `src/db/mod.rs:487-503` · `src/db/schema.rs:370-386` · `schema-sha.txt` · `src/store_rows.rs:90-102, 236`

**Web:** https://agentclientprotocol.com/protocol/v1/tool-calls · https://agentclientprotocol.com/protocol/v1/extensibility · https://agentclientprotocol.com/protocol/v2/extensibility · https://docs.rs/agent-client-protocol/latest/agent_client_protocol/v1/schema/struct.ToolCallUpdate.html

**Commits:** `6ba731d6` (the shape fix) · `6bfc6595` (birth of `timestampSpanSeconds`) — both
verified `main`-reachable (`git merge-base --is-ancestor <hash> origin/main`) at the 2026-12-09
re-check, when `origin/main` was still `977162f6` itself · `977162f6` (this report's dated baseline;
main's tip at measurement time and at re-check time).

### Re-verification at HEAD `b5b8d21d` (2026-12-09, the fix pass)

Every `file:line` citation above and in the body was re-checked at desktop HEAD `b5b8d21d`
(`git status --porcelain` empty, so HEAD is the working tree) with `sed -n '<line>p'` on each cited
file plus symbol greps; engine citations were re-checked against the sibling at its own baseline
`d8fe944` via `git show d8fe944:<path>` (the sibling has since moved to `8eed372` — the engine fix
— so a reader comparing against the sibling's CURRENT tree will see the engine's own drift, which is
the fix landing, not this report misquoting). The disposition, per citation class:

- **Still exact at HEAD** (kept as `file:line`): `messages.rs:28` (`record_message`'s signature),
  `messages.rs:85` (`record_messages_batch`), `batching.rs:276` (`DEFAULT_FLUSH_INTERVAL` = 250 ms),
  `store.rs:118` (`persist_display`), `db/mod.rs:47` (the `MessageRow` re-export),
  `rows.rs:103-133` (`MESSAGE_COLUMNS` + `message_row_from`), `open.rs:1033` (`GATED`),
  `retention.rs:260, 281` (the `user_version` read/write — the body's `:258, :279` drifted by 2),
  `subagentActivity.ts:407` (the in-flight clock) and `:343-357` (the orphaned-row CLOCK quote,
  verbatim), `ChangesGroupCard.tsx:75` (the newest-member pick), `transcriptScrollHelpers.ts:7-20`
  (`tailSignatureOf`), `sessions.ts:2778` (the per-rAF-batch `Date.now()`),
  `reducer.test.ts:739` (the batch/singular fold test — the line number survived the file's growth),
  `Reasoning.test.tsx:40`, `MessageBubble.test.tsx:59`,
  `SubagentDelegatingCard.headerSummary.test.tsx:240`, `skills.test.ts:432`, and the engine's
  `client.rs:517`, `subagent_flow.rs:1054, 1316`, `turn.rs:1252-1256`, `emit.rs:47-61`,
  `subagent_types.rs:106-119`, `normalize.rs:549-558` — all re-printed exactly as cited at their
  stated baselines.
- **Moved; re-anchored to symbol** (the symbol is the citation; the line moves with every edit):
  the whole `WorkingGroupCard.tsx` population (`timestampSpanSeconds` `:75-83` → now
  `workSpanSeconds`; the span fold `:188` → `durationSec` in the component body; the
  `firstStartTimeRef` seed and live clock → `elapsedSecondsSince` + the `useEffect`; the stale
  comment `:236-249` → the rewritten docblock, now *correct*), `reducer.ts` (`tool_call_update`
  arm `:377-390` and its batch twin `:524-531` → the two `case "tool_call_update"` arms, whose
  `...prev` spreads now also carry `startedAt` forward per the in-arm NOTE comments;
  `finalizeSessionMessages` `:553-559`; the `hydrateRow` payload narrowing `:566-570`; the
  disposition read `:188-196` → `dispositionFromRows`), `sessionTypes.ts` (`:33-48` → the `Message`
  union, whose `tool-call` member now carries `startedAt`), `tauri/types.ts` (`:1375-1385` →
  `interface MessageRow`; the two `tool_started_at` fields are new at HEAD), `SubagentDelegatingCard.tsx`
  (`:85-96` → `childDurationMs`; `:263` → the `durationMs > 0` gate, still exact by line),
  `Reasoning.tsx` (`:362-373` → the `a few seconds` admission label), `identity.ts` (`:65-66` →
  `mergeDedupeKey`'s `tool-call|<id>|<title>|<status>` case), `AgentRow.tsx:140` →
  `components/agents/AgentRow.tsx:140` (the path gained a directory; the line did not move).
- **Test-file citations rewritten by the fix; re-anchored by test name** (line numbers retired —
  these files grew by the fix's own witnesses): `WorkingGroupCard.test.tsx:255` → *"prints the
  group's measured work span once settled"* (the old *"displays elapsed duration from timestamps on
  settled groups"* was REWRITTEN — its own docblock says so, and it still asserts `14 seconds`, now
  from a `startedAt`/`at` fixture); `ChatStream.test.tsx:2528` → *"folds a run of two consecutive
  tool calls into one collapsed group row"*; `TranscriptUnitList.test.tsx:103` → the fixture's
  `at: 4` (now at the fixture block, `:34`); `reducer.test.ts:231` and `sessions.test.ts:340, 360`
  → the `toMatchObject` tool-call assertions (now at `reducer.test.ts:245`, `sessions.test.ts:352`
  and the test names *"creates a tool-call message on tool_call"* / *"updates the existing tool call
  on tool_call_update"*); `transcriptRow.test.tsx:80-145` → the `as never` fixtures (now `:76, :100,
  :182`).
- **Engine citations whose line moved in the engine's own fix commit** (re-checked at `d8fe944`,
  where the body was written, and left as the body recorded them): `normalize.rs:963, 997`
  (`created_at: now_ms()` — still present at the sibling's HEAD, now at `:958, :998`),
  `db/mod.rs:487-503` (`verify_shapes` — the file is at `fulcrum/src/db/mod.rs` in both trees, and
  the function starts at `:366` in both, so the body's range was the function's *body*, which this
  re-check did not re-walk; the symbol is the anchor), `schema.rs:370-386`.
- **Claims the fix OBSOLETED, stated so the body is not misread at HEAD:** §1's "the start-time span
  is dead code" and §3's "`startedAt` survives untouched" describe the pre-fix reducer; at HEAD the
  `tool_call_update` arms carry the in-arm NOTE that `startedAt` needs no line because the `...prev`
  spread carries it, and `hydrateRow` reads `readStartedAt(payload.tool_started_at)` (symbol-anchored
  in `src/lib/transcript/reducer.ts`). §5's stale-comment finding is FIXED at HEAD — the docblock
  above `durationSec` now states the precedence correctly. §12's "no test asserts a tool-call's `at`"
  is no longer true (`reducer.test.ts` now pins `startedAt`/`at` with `toEqual` — its own comment
  names the reason: `toMatchObject` would accept an absent `startedAt`). §14's "no timing field in
  any version" described the ACP spec, not this wire, and is unchanged by it.
- **Counters that moved at HEAD** (each with its instrument): `grep -rn timestampSpanSeconds src/`
  → no output (exit 1); the §12 pair re-run → **66 passed** (details in §12);
  `git merge-base --is-ancestor` for `977162f6`, `6bfc6595`, `6ba731d6` against `origin/main` → all
  reachable; desktop `Cargo.lock` → `fulcrum-harness` 0.12.4 (crates.io source); engine sibling
  `git log d8fe944..HEAD` → one commit, `8eed372`, tree clean.

## Unresolved contradictions

1. **Angle 2's headline claim — "`timestampSpanSeconds` does not exist anywhere, zero hits" — is
   REFUTED by measurement.** `grep -rn "timestampSpanSeconds" src/` returns **3** sites (`:75`,
   `:188`, `:239`) and the `diffMs < 1000` guard is at `:81`. Discarded. Recorded because a
   researcher returning a confident false negative on the most basic grep is a credibility signal
   about that angle's *other* claims — which is why §2, §9 and §11 were each re-verified directly
   rather than accepted.
2. **The card's "the duration DISAPPEARS after a restart" is REFUTED.** The span does not go to 0;
   `created_at` differs per row, so a reloaded group still prints a number — of a different quantity
   (§2, §3).
3. **Angles 1 and 3 independently concluded the span is unreachable while running.** Both are kept
   and were executed (§1).

## Gaps

- **The end-to-end error of a frame-derived end time is NOT MEASURED** — not refuted either. The
  rAF batch-mate bias (`sessions.ts:2778`), the `Lagged` drop rate, and IPC/render lag are all
  reasoned about from code, never quantified against a real run. If a plan chooses a
  client-stamped end, **measure it before trusting it**.
- **Whether the `fulcrum serve` daemon ever opens `fulcrum.db` is UNVERIFIED.** The engine's
  `SchemaFork` on an added column is verified code (engine `src/db/mod.rs:487-503`), but whether it
  reaches the desktop's file is not — this is the one place the column option's cost could be
  overstated.
- **No measurement of how often orphan rows occur in practice** (a settle frame lost to `Lagged`),
  which is the population for which *no* storage option produces a duration.
- **`fulcrum-harness`'s own tests are not runnable from this repo**, so every engine-side claim is a
  read, not an execution.
- **No `pnpm test` run at this HEAD** — only the two targeted files (§12) plus the throwaway probes.
  The full bar was not run, and this session shipped no code, so that is stated rather than glossed.

## Next step

**Plan from this report, and start by settling the inverted premise before choosing any storage.**
Concretely, the next session's first decision is not "payload field vs column" — it is *which end to
persist*, because §11 shows the end is already on disk and the start is what is lost. A plan written
against the card's original framing would add a second end time to a row that already has one.

Then, in order:
1. Decide whether `created_at`'s end-ish meaning gets **pinned by a test** or replaced by an explicit
   field. Adopting it as an accidental contract is the one option §11 argues against.
2. Fix the stale comment at `WorkingGroupCard.tsx:236-239` (§5) — it contradicts the code and will
   mislead the next reader regardless of what ships.
3. Make **Part 2** (§13) a decision, not a default. It is currently an omission that conflates
   "fast" with "unmeasurable" *today*, independent of any storage change.
4. Add the `at` assertion the reducer tests are missing (§12) — they use `toMatchObject` and cannot
   fail on an `at` change, which is precisely the field this whole question is about.