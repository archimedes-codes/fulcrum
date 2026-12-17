---
status: retired
last-verified: 2026-12-08
verified-by: >-
  local research — 5 researcher angles (plumbing seam + test fallout, todos subscription cost, task-prompt
  census against the operator's real database, the activity-line clock, N>1 reachability) + inline
  re-verification of the four load-bearing claims by the orchestrating session; every local figure
  re-measured at main = a23c3bfa, which is 2 commits past the stamp the card's own `investigation`
  artifact used (2b352bea, 2026-12-07). Database figures are a FULL CENSUS of 2,086 persisted
  `subagent` frames, not the 400-frame sample the card's investigation used. Engine-side claims cite
  the sibling checkout /home/daniel/Coding/Fulcrum/fulcrum and name the crate, never a version.

  AMENDED 2026-12-08 at the review pass, one figure only: the corpus has GROWN since the census, and
  the same two queries now read **2,127** `subagent` frames — `task` still present on **100%** of
  them and empty on **none**, and the `tasks` key still on **0**. Every percentage and length figure
  in this file is a figure of the 2,086-frame corpus as measured and is NOT restated against 2,127;
  the counts move as the operator keeps working, and re-deriving them per review would date the
  document rather than strengthen it. The instrument, re-runnable: `SELECT COUNT(*) FROM messages
  WHERE kind='tool-call' AND json_extract(payload_json,'$.title')='subagent'` against
  `~/.local/share/archimedes/fulcrum.db`, opened read-only. The two figures that DID change
  direction are recorded where they are used — § 2's `bash` command lengths (median 257, p90 712,
  max 27,478 across 67,887 frames) and the `SUMMARY_BUDGET` comment in `src/lib/toolOutput.ts`,
  which claimed 120 sat above the 99th percentile of "every measured family" while this file's own
  § 2 puts the command MEDIAN at 257. That claim is withdrawn at the source; the word "percentile"
  appears nowhere in this file.
task: tsk_3be7c01c-e214-4d96-9905-6a93de10f79f
---

# The collapsed `Delegating` header: the summary slot should carry an aggregate, not task prose

> ## What changed since this reading
>
> The header summary it studied is reached through the board read; `TasksBoard` does not exist. `SubagentDelegatingCard` itself is live and unchanged.


**Dated point-in-time record:** the rev this file's front-matter names is a dated coordinate, not an
anchor, and this repo's squash-merge orphans per-issue commits — so re-derive every local figure from
the greps and paths the prose prints rather than from a commit a fresh clone does not hold.

**The settled question.** In the parent chat's **collapsed** `Delegating` header, the summary slot
today spends itself on `truncate(task, 60)` — a 60-character cut of the subagent's task prompt. The
operator wants it replaced by an aggregate: *"Delegating - General: 5m34s - Todo: 3/5 - Bash: 1m3s"*.
Five sub-asks were filed against it (longer text · which agent · how long · current tool and its
clock · todo count). This report measures whether each is available, what it costs, and what the
card's own `investigation` artifact got right, wrong, and stale.

**This is a REPLACEMENT, not an addition and not a second row** — the card says so, and the slot
mechanics agree (one string feeds one `<span>`; there is no room for a parallel segment).

**Scope boundary — this is NOT card #89** (`tsk_9d4f2709`, the subagent DETAIL view's collapsed
"Worked" row). Different surface, different files, different test fallout. Do not merge them.

## Executive summary

**The card's five asks have one hard problem, not two — and it is not the one the card named.**

- **Todo `3/5`, which the card called "the ONLY item with a real cost", is nearly free.** The perf
  objection that justified hedging it **is already false in the code**: the card subscribes to two
  stores above its `open` state, and a todos write does **not** re-render other cards. The
  trade-off the card presented as a genuine decision is mostly a stale doc comment.
- **Ask #1 (the prose), which the card rated "free", is the hard one.** Making the cut longer fixes
  *nothing*: mid-word truncation and boilerplate are both length-independent across 60→200 chars,
  and going longer actively pulls paragraph breaks into a `whitespace-nowrap` slot. **~40% of
  prompts have no non-boilerplate candidate inside `task` at all.**
- **The operator's own mock-up resolves #1 without a decision.** The requested format contains **no
  task prose whatsoever**. "No reason to truncate so short" is not a call for a longer cut — it is
  that the slot stops carrying prose. That reframing is the single most useful thing this report
  found, and it dissolves four of the card's five open questions at once.
- **N>1 largely dissolves, and the card aimed its open question at the wrong mechanism.** `tasks[]`
  is not merely rare — it is **impossible**: the engine schema does not declare it, unknown params
  are hard-rejected *before* dispatch, and the executor reads exactly one `task`. One frame = one
  child = one card. The concurrency the operator sees is *separate calls*, each with its own card.
- **A blocker nobody had recorded:** `rawOutput.details` is `null` on **2,086 of 2,086** subagent
  frames while every other tool persists one. So no `progress` / `results` / `durationMs` /
  `currentTool` is ever persisted for a subagent, and the ephemeral store is never written to disk
  either. That bounds what the header can show for a reloaded transcript, and it is a separate
  defect worth its own card.

**Everything the requested format names is still already computed** — this is hoisting existing
values out of `SubagentRow`, not new data gathering. But the cost profile is inverted from what the
card said: the item it called expensive is cheap, the item it called free needs a product decision,
and there is a **prerequisite defect** (`bash` summaries are unbounded) that must be fixed first.

## Findings

### 1. Ask #1 — the prose. Not "free": longer does not fix it.

**The slot today.** `summarizeToolCallHeader` (`src/lib/toolHeaderSummary.ts`) has no `case
"subagent"`, so it falls through `default:` to `summarizeToolCall` (`src/lib/toolOutput.ts:167-172`):

```ts
case "subagent": {
  const task = str("task");
  if (task) return truncate(task, 60);
  const tasks = input.tasks;
  return Array.isArray(tasks) ? `${tasks.length} tasks` : undefined;
}
```

`truncate` is a hard `s.slice(0, max) + "…"` — UTF-16 code units, no word or grapheme awareness.

**The census (all 2,086 frames, not a 400 sample).** Queried against the operator's real database
`~/.local/share/archimedes/fulcrum.db`, opened read-only. The corpus table is `messages` with
`kind='tool-call'` (94 sessions, 87,159 tool-call frames, 2,086 of them `title='subagent'`) —
`native_messages` holds only 4 sessions and is the *resume* path, not the corpus.

| `rawInput` key | count | % of 2,086 |
|---|---|---|
| `task` | **2,086** | **100.0%** |
| `agentName` | 2,067 | 99.1% |
| `description` | **8** | **0.4%** |
| `tasks` (array) | **0** | **0.0%** |
| `thinking` | **0** | **0.0%** |

Median `task` length is **4,371** chars (p10 1,953 / p90 10,456 / max 33,000). The card's
"median 3,220" was a 400-frame subsample and under-states by 26%; 60 chars is therefore **1.4%** of
a typical prompt, not ~2%.

**`agentName` is a safe segment.** 2,069 values across **5 distinct** names — `general` 954 (45.7%),
`researcher` 679 (32.6%), `reviewer` 321 (15.4%), `explore` 114 (5.5%), `specify` 1. Lengths are 7 /
8 / 10 chars, so the operator's "General" is `general` capitalised and the segment is bounded at 10
chars. No pathological names.

**Why "just make it longer" fails.** Measured on all 2,086:

| cut | truncated | **mid-token (hard cut)** | **first sentence fits** | **newline inside the cut** |
|---|---|---|---|---|
| **60 (today)** | 2,082 | **61.9%** | 32.2% | **4.9%** |
| 80 | 2,080 | 64.7% | 43.1% | 8.4% |
| 120 | 2,073 | 63.2% | 64.9% | 21.7% |
| 200 | 2,059 | **61.9%** | 93.9% | **57.3%** |

Three conclusions:

1. **Mid-word truncation is length-INDEPENDENT** (61.9 → 64.7 → 63.2 → 61.9%). Doubling the cut does
   not land on a word boundary; it cuts a *different* word in half. Only a word-boundary back-off
   fixes it — and back to the last space at 60 chars, **78.8%** still lose a partial word, because
   the median first sentence is 91 chars, longer than the budget.
2. **Boilerplate is length-INDEPENDENT too.** 39.6% of prompts open with a template lead-in, and
   that figure is **identical at every cut length** — the same 827 frames. Going 60→200 removes not
   one boilerplate opening; it shows *more* boilerplate before the payload arrives.
3. **Going longer actively breaks the row.** Prompts contain literal newlines, and the slot is
   `whitespace-nowrap` + CSS `truncate`. At 200 chars, **more than half** of rows would render text
   written as paragraph 2 of a markdown prompt with the paragraph break silently collapsed.

The *only* thing length buys is **sentence completeness** (32.2% → 93.9% at 200). That is narrower
than "better text".

**Template rate is NOT predicted by shortness.** Template-led share by first-sentence length:
**52.2%** at ≤40 chars vs **27.2%** at 121–200. Short is if anything *more* likely boilerplate — the
shortest first sentences in the corpus are `Probe.`, `READ-ONLY.`, `Trivial check.` (6–17 chars),
test-harness prompts carrying zero information.

**The heuristic that does work.** `^You (are|am)\b` splits **54.3% of implementation prompts against
0.0% of non-implementation prompts** — directionally exact in this corpus, one line of regex, and it
targets precisely the failure the operator screenshotted (`You are implementing **Task 1 of 6** of an
approved plan for` is 60 chars of pure persona). **Caveat: it is fitted to one operator's dispatch
vocabulary**; a second operator would not necessarily split that cleanly.

**`description` is the right shape but cannot be primary.** All 8 frames it exists for are strictly
better than the 60-char cut — e.g. `Implement Task 1: proxy_host + connection_host` vs
`You are implementing **Task 1 of 6** of an approved plan for`. Better in 6, a wash in 1, arguably
worse in 1. **It is a fallback candidate, nothing more, at 0.4% presence.**

**The residual that the data cannot resolve.** 39.6% of prompts fail any template gate, and for
those the first sentence *is* the boilerplate — there is nothing to fall back *to* inside `task`
(`description` 0.4%, `tasks[]` 0%, `details` null). So any prose heuristic either shows boilerplate
for ~40% of rows or shows nothing for ~40% of rows. **That is a product call, not a measurement** —
and it is the strongest argument for the operator's own instinct: drop the prose.

### 2. Ask #2 and #3 — which agent, how long. Both free, confirmed.

`row.agentName` is already resolved through a 5-source chain (`src/components/SubagentDelegatingCard.tsx:496-503`:
`progress.agent` → `result.agent` → `storeEntry.agentName` → `rawInputItem.agent` → `rawInput.agent`),
defaulting to `"subagent"`, and is already on the `SubagentRowDescriptor` (`:536`). Duration is
already computed at `:170-177`. A 1s ticker already runs (`:544-551`).

**Two facts that constrain the format:**

- **The verb is rendered by the row, not the summary** — `toolVerb` returns `Delegating`/`Delegated`
  (`src/lib/toolOutput.ts:582`). A summary string beginning `Delegating · …` prints the verb twice.
- **`formatDuration` never emits hours** (`src/lib/toolOutput.ts:203-211`) — 3,724 s prints `62m4s`,
  not `1h02m`. A long-running delegate reads `62m4s`.

**The repo's segment separator is `·`, not `-`.** Four sites, including the one precedent for
multi-segment summaries — `toolHeaderSummary.ts:100`, `truncate(answers.join(" · "), 80)`. The `-` in
the operator's mock-up is very likely ticket-ASCII rather than a considered choice, but it is a real
divergence and worth an explicit decision.

**Width is a non-issue.** The requested literal string is **52 chars** — *shorter* than today's
68 (`Delegating` + 60 + ellipsis). And the row already absorbs unbounded text: `bash`'s summary arm
returns the raw command with no `truncate`, measured across 67,887 real frames at median 257, p90
712, **max 27,478 chars**. The row's real budget is the viewport's leftover pixels, not a length
constant — so a longer aggregate degrades by ellipsis, never by layout break.

### 3. Ask #5 — todo `3/5`. Nearly free; the card's perf objection is already false.

The card presented this as "the one design trade-off". Four measured facts collapse it.

**(a) The claim is stale.** `SubagentDelegatingCard.tsx:75-76`'s `SubagentRow` doc says "collapsed
cards subscribe to nothing at all". But the **card** calls:

```ts
const entries = useSubagents((s) => s.entries);          // :406
const select  = useSubagentSelection((s) => s.select);   // :407
const [open, setOpen] = useState(false);                 // :408
```

Both selectors sit **above** the `open` state, so they run collapsed or not. `s.entries` is the whole
subagents map, whose identity changes on every progress write. The card also holds a 1 Hz ticker
(`:544-551`) live whenever any child runs. The clause is scoped prose about `SubagentRow`, and is
false as applied to the card — **today, before any todos read**.

**(b) A todos write does not re-render other cards.** All three writers spread-and-replace
(`applyTodoUpdate` `src/store/interactive.ts:628-644`, `applyTodoClear` `:746-760`, `dismissSession`
`:853-855`). So a write to `todos[A]` changes the *map's* identity but **copies sibling values'
references intact**. A per-key selector `s.todos[childSessionId]` therefore bails on zustand's
default `Object.is` for every other card. **The "every collapsed card in the feed" cost does not
exist for the per-key read** — only for a whole-`s.todos` read (the shape
`src/hooks/useChecklists.ts:159` uses).

**(c) The cost precedent is stronger than the objection.** `SubagentRow` **already** reads
`useInteractive` for cost (`:94-104`) and `useSessions` for messages (`:91-93`). A todos read is "a
second map out of a store already bound" — verbatim the argument `src/components/TasksBoard.tsx:450-453`
makes for `readyMarks`. Marginal cost: one more selector with an `Object.is` bail.

**(d) There is no cheaper source.** Subagent boards are **never persisted** — the router
deliberately refuses (`src-tauri/src/agent/session/router.rs:1510`, asserted at `:1530-1535`:
"subagent todos must not be written to db"), so `sessions.todos_json` cannot help. The
transcript-scan route is exactly what ADR 0073 removed and re-refused
(`docs/decisions/0073-*:25,32`, restated as a rule at `src/hooks/useChecklists.ts:88-90`). And
`checklistsOf` is **not** a shortcut: it is keyed to `activeSessionId` via `SidePane.tsx:311` and
filters on `parentSessionId`, so a card for a non-active session gets nothing from it.

**The selector shape matters.** A per-key read returning the stored array reference is safe. A
selector returning `{ completed, open }` as a fresh object is the forbidden shape — the repo
restates this nine-plus times, most explicitly at `src/lib/sessionLookup.ts:31-37` ("a symptom that
**HANGS the test suite rather than failing it**"). `useChecklists.ts:105-107`'s `?? {}` warning is
about defaults *inside* the selector, and `checklistsOf` already puts its default outside
(`:107`).

**The residual, stated honestly.** The card's render body is not trivial — `extractTargetInfo`
(`:411`), an `Object.values().filter` (`:413`), the `taskKeys` loops (`:428-443`), a per-task `find`
inside `rowSources.map` (`:459-479`). A todos read multiplies that body by the number of
`todos_update` frames per child turn, and those writes are **unbatched, 1:1 with frames**
(`src/App.tsx:257-259` sits outside the batcher at `:156-166`). Against that: the body already
re-runs every second on the ticker. **Nobody has measured either side**, and
`docs/features/transcript-render-perf-known-gaps.md:129-133` instructs *measure first* for exactly
this area — while `:104-107` argues card-level re-render is already the cheap, already-paid-for
case. `ADR 0134` reads like a ban on reading `details` but is scoped to the task board's
`TaskCardView` and does not reach the todo count.

**Verdict: the trade-off is materially weaker than the card described.** Whether to still take it is
the human's call, but it is not being asked to trade a real property for a feature — the property is
already gone.

### 4. Ask #4 — the tool and its clock. The NAME is safe; the DURATION is the risk.

**Where the value comes from.** `getActivityDisplay(row, sessionMessages, now)`
(`src/lib/subagentActivity.ts:269-273`) has 12 arms in precedence order; for a running child the
live one is **arm 4, `inFlightTool`** (`:352-377`), which reads the **child's own transcript** — not
the progress envelope. Arms 6–10 (`progress.currentTool`, `progress.toolCalls`,
`progress.recentOutput`, `progress.output`, `result`) are **dead**: `RawProgressItem`
(`:23-43`) is a declared shape with no producer in either repository, recorded in a compiler-pinned
tuple of 15 unpresented keys (`src/lib/toolDetailsRegistry.test.ts:620,652,657-659`).

So the transcript is not the *better* of two sources — it is the **only** source, and its residual
defect is unmitigated by any alternative.

**The stranded clock, precisely.** An open tool row means one of two things and *the transcript alone
cannot tell them apart* (`:306-312`): genuinely running (`run_tool_batch` executes a batch one at a
time, so the EARLIEST open row is the one executing), or **orphaned** — the settle never arrived.
Three producers, all reachable: `settle_error` / `settle_cancelled` emit no `tool_execution_end`,
`message_retracted` drops agent text but not the tool row, and the pump's `Lagged` arm `continue`s.

The fix already in place is **position-based**: find the last settled row, then take the earliest
open row *after* it (`:333-341`). So an orphan with any settled row after it stops speaking, and
control falls to arm 5. **The residual is admitted, not fixed** (`:343-351`):

> THE RESIDUAL, and it is not fixable here: an orphan followed ONLY by open rows still wins, because
> that arrangement is byte-identical to a legitimate mid-batch transcript, and `at` does not separate
> them either (…) Position is the only signal the transcript carries, which is exactly why the
> durable fix is Engine-side.

The symptom, in the source's own words: the line freezes on `bash: cargo test · 1m29s` "while the
tool count and the cost — different sources, both still live — keep climbing" (`:326-331`), pinned
by `src/lib/subagentActivity.test.ts:296-330`.

**Four reasons the DURATION is unsafe in a collapsed header, in ascending severity:**

1. **Unbounded string in a narrowed slot.** `summarizeToolCall`'s `bash` arm returns the raw
   `command` with **no `truncate`** (`src/lib/toolOutput.ts:49-52`). Only 5 of its arms are bounded
   (40/60/60/60/80). The bounded twin `subagentActivityLine` (`:352-397`) truncates every segment —
   and has **zero callers**, flagged for deletion in
   `docs/reviews/2026-10-30-codebase-improvement.md:278-290`. So the bounded version is the one being
   thrown away, and a collapsed header inherits an arbitrary-length string in a slot *narrower* than
   the row it replaces.
2. **Two different durations coexist.** `bash: 1m3s` measures from the tool's own `at` stamp
   (`subagentActivity.ts:370-376`); the metadata line's duration measures `now - storeEntry.startedAt`
   (`SubagentDelegatingCard.tsx:171-172`). On the expanded row they sit on adjacent lines with
   context. A collapsed header gives the reader no way to know they are different quantities, and
   both read as "how long".
3. **The residual freeze is real and unmitigated** frontend-side; the durable fix is Engine-side and
   named-but-absent. **No staleness indicator exists anywhere** — `grep "No activity"` across `src/`
   returns 0 hits, the `▸` glyph is constant, and `"Starting..."` means "no transcript yet", not
   "went quiet". `lastChildAgentTextAt` (`SubagentDelegatingCard.tsx:243-252`) already computes the
   stamp but only uses it for the outside-the-bubble timestamp — **the code exists; the gate does
   not**, and it is additive and cheap.
4. **Decisively, the collapsed header deletes the only detector of the freeze.** Today the activity
   line is line 3 of 3 inside a `SubagentRow`, directly beneath the metadata strip carrying the
   climbing tool count and cost (`:307-320`) — which is *precisely* the source comment's own
   argument at `:329`. Show only the activity line and a frozen clock is **indistinguishable from a
   long-running tool**.

**Two things that narrow the exposure:** `mapPersistedStatus`
(`src/lib/transcript/reducer.ts:54-64`) already collapses every unresolved status to `failed` on
hydration ("An unresolved status ON DISK is not 'still open'"), so an orphan cannot outlive one
process; and a **completed** child cannot mislead at all — arm 2 emits no `duration` key
(`subagentActivity.ts:286-299`), the metadata duration is latched from
`result?.progressSummary` → `storeEntry.metrics` → `endedAt - startedAt`, and the ticker is cleared.

**Three options, for the human — not decisions made here:**

- **(A) Show the name, omit the clock.** Removes reason 4 entirely and reason 3 with it. Costs
  "how long has this been running", the stated point of the feature.
- **(B) Show the clock plus a staleness gate.** Swap the duration for a quiet idle affordance when
  both ages exceed a bound. The only frontend-only mitigation available.
- **(C) Show it ungated and accept it.** Defensible only if the Engine-side settle lands.

**Not a judgment call:** if the clock ships, the `bash` summary needs a character budget **first**.
That is a defect the design would move into a narrower slot, not create.

### 5. N>1 — largely dissolved, and the card asked about the wrong mechanism.

The card asked what the header shows when a call has multiple tasks. **The answer is: never more than
one, and not for the reason the card assumed.**

**`tasks[]` is impossible, not rare.** Three independent locks, all in the engine sibling checkout:

1. The schema declares exactly six properties — `task`, `agentName`, `model`, `thinking`,
   `systemPrompt`, `tools` — and `tasks` is not one
   (`fulcrum:src/harness/tool_specs.rs:301-316`).
2. **Unknown params are hard-rejected before dispatch** (`:575-623`), and the check runs *before* the
   concurrent `join_all` specifically so no child is spawned for a call that will be refused
   (`fulcrum:src/harness/loop/turn.rs:1200-1214`, gating at `:1241`). The rejection text is
   ``unknown param(s) for `subagent`: `tasks` — the call was rejected, fix the key and retry.``
3. The executor reads exactly one `task` (`fulcrum:src/interactive/mod.rs:161-197`) and
   `dispatch_subagent` spawns **one** child from it (`fulcrum:src/harness/dispatch.rs:286,305-319`).

The advertised set is pinned by an exact-equality test
(`fulcrum:src/harness/tool_specs.rs:1380-1405`), so adding `tasks[]` reddens it. **Census agrees: 0
of 2,086 frames carry any `tasks` key**, while 2,086 carry `task`.

So `extractTargetInfo`'s `tasks[]` parse (`src/lib/subagentActivity.ts:93-111`) parses a parameter
the wire can never carry, and `summarizeToolCall`'s `` `${tasks.length} tasks` `` fallback
(`toolOutput.ts:170-171`) is **unreachable and untested**. The only constructions of `tasks[]` in
the repo are synthetic fixtures.

**The card-level multi-row path is de-duplication, not fan-out.** `SubagentDelegatingCard.tsx:470-474`
pushes an entry with an empty `task` that is not already claimed — a rescue for an entry the join
missed. With one `task` and no `details`, `matchingStoreEntries` can hold at most the one matching
entry, and that entry has a non-empty `task`, so the guard at `:471` skips it.

**Grandchildren are excluded by construction** — `allSessionEntries` filters on strict
`e.parentSessionId === sessionId` (`:414-416`), and a grandchild's parent is the *child*. Confirmed
empirically: 935 gen-1 children, **0** gen-2. `useSubagents` is also memory-only, never persisted
(`src/store/subagents.ts:13-20`), capped at `MAX_CLOSED_ENTRIES = 20`.

**What the operator actually sees is separate calls, and each gets its own card.** Measured by two
independent persisted proxies, agreeing:

| peak concurrent `subagent` calls per session | sessions | share |
|---|---|---|
| 1 | 159 | 69.1% |
| 2 | 62 | 27.0% |
| 3 | 7 | 3.0% |
| 4 | 1 | 0.4% |
| **5** | 1 | 0.4% |

**71 of 230 sessions (30.9%) ever reached ≥2; peak = 5.** Cross-checked three ways: a same-millisecond
batch proxy (121 batches >1, max 5), a `sessions.parent_session_id` sweep-line (max 5), and the
engine's `join_all` over accepted batch-mates (`fulcrum:src/harness/loop/turn.rs:1215-1256`).

**Since each call renders its own `SubagentDelegatingCard`, every header is N=1.** The card's open
question — first child + `+N`, or an aggregate count — **does not arise for the header**. It would
arise inside a single card only if a de-dup path ever fires, which is not a rendering question.

**If a convention is still wanted** (for the de-dup edge, or if nesting is ever enabled), the in-repo
precedent is `src/hooks/useChecklists.ts:130-144`: a repeated agent name gets `` `${agentName} ${nth}` ``
— space plus arrival index, **first arrival bare**, counted over the **rendered** set only (pinned by
`src/hooks/useChecklists.test.ts:199-200,231-234`). Note it is an *ordinal* convention while
`+N` is a *cardinality* one — not the same shape, so "reuse the precedent" is not free.

**One hard constraint worth carrying forward:** 69.1% of sessions are strictly single at peak, so
whatever is chosen must be **byte-identical to today's header for N=1** — otherwise a third of all
sessions pay a regression to serve 31%. Only `first child +N` meets that bar (the suffix is simply
absent at N=1); the aggregate provably regresses the majority case.

### 6. The edge — zero children, and what the slot renders when the summary is `undefined`.

`summarizeToolCall`'s `subagent` arm returns `undefined` when `task` is absent and `tasks` is not an
array — and `tasks` is always absent (§5). The slot is a ternary whose last branch is `null`
(`src/components/ToolCallCardHeader.tsx:223-227`), so **the header renders icon + verb only**:
`Delegating`, with the chevron immediately after the word. No placeholder, no ellipsis.

**Today the zero-child case is indistinguishable from a malformed call**, and 28 of 2,086 frames
(1.3%) are stuck `in_progress` with no settle. A new format must decide whether to emit a placeholder
here or keep the clean bare verb.

**On a frame with no `rawInput` at all** (`summarizeToolCall` early-returns on non-object input,
`toolOutput.ts:44`), today's header shows **no summary whatsoever**. Any seam that synthesises a
summary from the store introduces header text where there is currently none — and newly exposes
`src/components/MessageBubble.test.tsx:500,502` to the name-collision risk below.

### 7. Where the string is built — three seams, one ruled out by measurement.

The slot is a **five-arm precedence chain** (`src/components/ToolCallCardHeader.tsx:208-227`):
`files → headerChips → isShell/command → summary → null`. `SubagentDelegatingCard` passes
`files={[]}`, `isShell={false}`, `command={undefined}` (`:562-566`), so today it lands in the
`summary` arm — one `<span className="min-w-0 truncate text-ui-sm text-foreground-subtlest">`.

**(a) `case "subagent"` in `summarizeToolCallHeader` + a prop override.** The function takes only
`(title, rawInput, rawOutput)` and cannot reach durations, so the aggregate must be *passed in* — a
4th parameter threaded through two call sites. Blast radius is narrow: `WorkingGroupCard` can never
see a `subagent` (`src/lib/toolGroups.ts:13` excludes it), and `MessageBubble` routes `subagent` to
`SubagentDelegatingCard` rather than `ToolCallCard`.

**(b) `headerChips` from the card.** One file, no `lib/` change at all, no signature change. The prop
already exists (`ToolCallCardHeader.tsx:151`). `CodemodeCard.tsx:419-448` is the precedent — and the
**only** producer in the repo. Its discipline is deliberately different from the summary slot: a
count-capped (`MAX_HEADER_CHIPS = 5`), `shrink-0`-per-item, `overflow-hidden` flex row whose overflow
is reported by an explicit `+N` badge rather than an ellipsis. **Copying it imports those chip
conventions by convention, not by contract** — its only test coverage is
`CodemodeCard.test.tsx:140-141`, and no test exercises the `+N` path or the wrapper testid.

**(c) A store read inside `ToolCallCardHeader` — ruled out, on three measured grounds.** That
component is shared by **six** surfaces (its 3 direct importers, plus `ToolCallCard`'s 3). It is
deliberately excluded from `toolDetailsRegistry`'s `READERS` walk because it is a component boundary,
not a data-reading layer (`src/lib/toolDetailsRegistry.test.ts:428-444`). And
**`src/lib/themeTokens.test.ts:1262` pins the three row files' muted-utility total at an exact
`toBe(19)`** — `ToolCallCardHeader` is credited 6, and a span *added* to it reddens the gate (the
file's own comment anticipates *moving* a span between the three files being safe, not adding one).

**(a) vs (b) is a genuine open call.** (a) keeps `ToolCallCardHeader` dumb and reuses the summary
arm's CSS; (b) has the smaller diff and touches no shared `lib/`. Not decided here.

**Does the header have the data at the point it needs it? Yes.** `rows: SubagentRowDescriptor[]` is
an unconditional local `const` at `SubagentDelegatingCard.tsx:479` — not memoised, not gated on
`open` — and the header renders at `:555`, in the same `return`. Each descriptor carries `sessionId`
(`:535`) and `agentName` (`:536`). **No hoisting is needed to reach those.**

One exception: the exact `sessionToolCount` figure is computed only *inside* `SubagentRow`, from a
per-child `useSessions` subscription the card does not hold (`:162-173`), and the row *prefers* it
over the weaker `progress?.toolCount` / `result?.progressSummary?.toolCount` (`:225-228`). Reproducing
the row's precedence at card level means subscribing to each child's messages — which is the
subscription question again. `formatDuration` already produces the `${m}m${s}s` shape the ask implies.

### 8. Test fallout — worse than the card recorded, in three classes it did not name.

**Good news first.** **Zero** tests match the header by verb regex — all 30 render sites use the
`expandCard()` helper's `data-testid="tool-call-toggle"` handle (`SubagentDelegatingCard.test.tsx:43`).
And **no test pins the 60-char cut in the component suite** (0 hits for `truncate`, `…`, or `60`). The
only pin anywhere is `src/lib/toolOutput.test.ts:525-529`, on `summarizeToolCall` itself — which
seams (a) and (b) both leave untouched.

**Class 1 — four count pins that assume the header echoes the task.** These break because an
aggregate contains no task text, dropping each count from 2 to 1:

| line | assertion |
|---|---|
| `SubagentDelegatingCard.test.tsx:1165` | `getAllByText("review the diff")` → `toHaveLength(2)` |
| `:227` | `getAllByText("Task 3: ClaimHeaderAutoDao registration")` → `toHaveLength(2)` |
| `:714` | `getAllByText("Task 5: UserDao case normalization")` → `toHaveLength(2)` |
| `:197`, `:199` | `getByText(...)` — singular, so **2 matches throws** |

Pin `:1165`'s own comment states the assumption: *"The task text appears twice once open — the
header's one-line summary and the directory row."*

**Class 2 — name collisions.** If the header names the agent, `getByText` on that same name throws on
2 matches. Candidates: `:196` `getByText("reviewer")`, `:198` `getByText("explorer")`, `:687`
`getByText("coder")`, `:712` `getByText("subagent")`. This is the sharpest edge, and it is created by
*adding* information the card wants.

**Class 3 — the exact `toBe(19)` gate** (`src/lib/themeTokens.test.ts:1233-1265`), above.

**Two secondary couplings.** `metadataLine()` (`:1035-1044`) queries `div.font-mono.text-ui-xs` and
asserts length 1 — a `headerChips` node using that class pair collides and breaks `:1076`, `:1083`,
`:1093` (`CodemodeCard`'s chips use `font-mono` but `text-ui-sm`, so following the precedent avoids
it — an unstated coupling). And `getAllByRole("button")[0]` at `:690` assumes the header is the first
button; a chip containing a `<button>` breaks that ordering *and* the
`button button, button a, button input` = 0 pin (`ToolCallCard.test.tsx`).

**Files.** Only two test files render a `subagent` header at all:
`SubagentDelegatingCard.test.tsx` (33 `title="subagent"` occurrences, 32 renders) and
`MessageBubble.test.tsx` (2). Contrast **card #89**, whose affected files contain no `tool_call`
frames whatsoever — the two cards' test work is genuinely independent.

**Stale counts to fix while here** (found, not corrected — this session wrote no code):
`SubagentDelegatingCard.test.tsx:36-41` says "30 render sites" and "23 of 30" (measured 32–33);
`ToolCallCardHeader.tsx:179` cites `transcriptRow.test.tsx:102` for the no-`bg-*` rule, which is
actually at **`:127`** (`src/components/lib/transcriptRow.test.tsx`).

## Evidence

### Credibility and method

All local claims were read in the worktree
`/home/daniel/Coding/Fulcrum/archimedes-delegating-header` at `main` = `a23c3bfa`, on branch
`feature/subagent-delegating-header-summary`, with `git rev-parse --show-toplevel` confirmed before
each angle's first read. **No code was written or committed by any angle.** Database access was
read-only throughout (`file:…?mode=ro`); the file's mtime moved during the session because the
running app was checkpointing its WAL, not because of any query.

The four claims that most change the conclusion were re-verified by the orchestrating session rather
than taken from a subagent: the card's two subscriptions above `open` (`:406-408`), the four
`toHaveLength(2)` / `getByText` pins, the engine schema's six properties plus the unknown-param
rejection, and `themeTokens.test.ts`'s exact `toBe(19)` with its three-file row list.

### Two traps a re-measurement must know

- **The corpus table is `messages`, not `native_messages`.** The latter holds 142,864 rows across
  only **4** sessions (2 carry nearly all of them) — it is the resume path. `messages` is the
  projected-frame corpus: 94 sessions, 2,086 subagent frames.
- **A `LIKE` scan over `native_messages` gets SIGKILL'd** on this box (the ~1 GB WAL forces a full
  pass). What works is `mode=ro` + `PRAGMA cache_size=-262144` + a keyset batch loop
  (`WHERE rowid>? ORDER BY rowid LIMIT 500`), which reads all 142,864 rows in ~0.6 s.

### A discarded figure, disclosed

The first concurrency query used `GROUP BY session_id, 2` intending the `toolCallId` column — but
inside `GROUP BY`, `2` is an **ordinal**, so it grouped by the literal string `'subagent'`, collapsed
each session to one row, and reported **0 overlapping pairs**. It was caught by a control query whose
per-`toolCallId` count came back 1.0, which was impossible given the 1,859/199/28 status spread. Every
concurrency figure in §5 is from the corrected query. **Anyone re-deriving these should copy the
corrected SQL verbatim** — the wrong version returns a confident zero.

### Key sources

| claim | source |
|---|---|
| the summary slot's five-arm chain and the exact span classes | `archimedes:src/components/ToolCallCardHeader.tsx:208-227` |
| the `subagent` summary arm | `archimedes:src/lib/toolOutput.ts:167-172` |
| the card's two subscriptions above `open` | `archimedes:src/components/SubagentDelegatingCard.tsx:406-408` |
| "collapsed cards subscribe to nothing at all" | `archimedes:src/components/SubagentDelegatingCard.tsx:75-76` |
| the spread-and-replace todos writers | `archimedes:src/store/interactive.ts:628-644`, `:746-760`, `:853-855` |
| the store-already-bound argument | `archimedes:src/components/TasksBoard.tsx:450-453` |
| subagent todos are never persisted | `archimedes:src-tauri/src/agent/session/router.rs:1510`, asserted `:1530-1535` |
| transcript scans are refused for boards | `archimedes:docs/decisions/0073-*:25,32`; `archimedes:src/hooks/useChecklists.ts:88-90` |
| the activity line's 12 arms and the in-flight arm | `archimedes:src/lib/subagentActivity.ts:269-273`, `:352-377` |
| the admitted stranded-clock residual | `archimedes:src/lib/subagentActivity.ts:343-351` |
| the freeze symptom, in the source's own words | `archimedes:src/lib/subagentActivity.ts:326-331`; `archimedes:src/lib/subagentActivity.test.ts:296-330` |
| orphans close on hydration | `archimedes:src/lib/transcript/reducer.ts:54-64` |
| `bash` summaries are unbounded | `archimedes:src/lib/toolOutput.ts:49-52`; bounded twin `:352-397` with zero callers |
| the engine schema's six params | `fulcrum:src/harness/tool_specs.rs:301-316` (crate named, version deliberately not quoted) |
| unknown params rejected before dispatch | `fulcrum:src/harness/tool_specs.rs:575-623`; `fulcrum:src/harness/loop/turn.rs:1200-1214` |
| one child per call | `fulcrum:src/interactive/mod.rs:161-197`; `fulcrum:src/harness/dispatch.rs:286,305-319` |
| the schema is exact-equality pinned | `fulcrum:src/harness/tool_specs.rs:1380-1405` |
| the repeated-name convention | `archimedes:src/hooks/useChecklists.ts:130-144`; pinned `archimedes:src/hooks/useChecklists.test.ts:199-200,231-234` |
| the exact `toBe(19)` gate | `archimedes:src/lib/themeTokens.test.ts:1035-1039`, `:1233-1265` |
| the no-`bg-*` row rule | `archimedes:src/components/lib/transcriptRow.test.tsx:127`; ADR 0062 |
| perf: measure first | `archimedes:docs/features/transcript-render-perf-known-gaps.md:104-107`, `:129-133` |

## Unresolved contradictions

1. **The stale doc comment.** `SubagentDelegatingCard.tsx:75-76`'s "collapsed cards subscribe to
   nothing at all" is false at the card level today and **unpinned** — no test enforces it, and a
   comparable claim in `src/components/tasks/TaskColumn.tsx:99` is likewise prose-only. Git history
   puts it in `73b0bdd4` ("lots more touchups", 58 files, empty body) with no ADR, no benchmark and
   no render-count test behind it. **If the todos subscription is taken, this comment must be
   corrected, deleted, or turned into a real source-scan pin** (`src/components/TaskCard.test.tsx:564`
   is the in-repo pattern). Leaving prose that names a property the code violates is the drift risk,
   and nothing catches it today.
2. **`docs/features/subagent-sessions.md:563-570` names `todoBoardsOf` / `useTodoBoards`** — neither
   exists; the code is `checklistsOf` / `useChecklists`. Neutral to this change, but a reader will be
   misled by it, and it is adjacent to §3.
3. **Two durations, one label.** §4's reason 2 is a naming collision the design would inherit: both
   the tool's elapsed time and the child's elapsed time read as "how long" in a slot with no
   surrounding context. Not resolvable by choosing a source — it needs a convention.

## Gaps

1. **Whether children usually have todos at all — the largest open item.** Subagent boards are never
   persisted (§3), so the database cannot answer it, and the 235 sessions with `todos_json` are
   non-subagent. `src/hooks/useChecklists.ts:88` says a child with no `todos_update` board has no
   board, and `docs/features/subagent-sessions.md:213-214` says the child gets the todo-guidance line
   only "when the child has `manage_todo_list`" — but the per-agent allowlist composition that
   decides it was never traced. **If children rarely carry a board, `3/5` is usually empty and the
   whole trade-off is moot.** Measure this before planning the todos segment.
2. **Instantaneous N>1 share.** 30.9% is "ever reached ≥2 over a session's life". The number that
   would justify spending header width is not recoverable from persisted data, and true
   simultaneous-child count is not persisted anywhere (`useSubagents` is memory-only). Peak 5 is a
   **floor**, not a measurement.
3. **No render-count measurement was run.** The worktree has no `node_modules`, so no suite, profiler
   or harness ran. The zustand `Object.is` bail and the "fresh selector result re-renders forever"
   behaviour are taken from nine-plus documented restatements in-repo
   (`src/lib/sessionLookup.ts:31-37` most explicit) — consistent and load-bearing, but second-hand.
   The `todos_update` frames-per-child-turn count is unknown and is the number that turns §3's
   "near zero" into a figure.
4. **The stranded clock's real frequency.** 28 of 2,086 frames (1.3%) are stuck `in_progress`, but
   how often that actually strands a *visible* line, and for how long, is measured nowhere.
   `docs/research/board-tool-hang-subagent-task-response-misroute.md` is about the liveness reaper,
   not this display. **No `docs/` file records the symptom at all** — the entire record lives in
   source comments and test names, which is worth fixing independently of this card.
5. **No character budget exists for the unbounded summary arms**, and no test does either: every
   `bash` fixture in the repo is ≤10 chars (`ls -la`, `cargo test`). The longest pinned string
   anywhere is 61 chars. So §4's reason 1 is a real, unquantified risk.
6. **Engine producers are asserted, not verified.** `settle_error` / `settle_cancelled` / `Lagged` /
   `run_tool_batch` are named by source comments; the engine is a sibling crate and its internals are
   not readable from this checkout. Treat them as reported, not measured.
7. **Truncation width was not measured in pixels.** The "container width minus siblings" model is
   inferred from `inline-flex` + `max-w-full` + `min-w-0` + `self-start`, not probed in a browser. No
   test anywhere asserts the header's rendered width, wrapping or ellipsis, so **no existing gate
   would catch a regression in either direction**.

## Next step

**Plan from this report** — start a session from the card, which carries this file's path.

The first task should be the **`bash` summary character budget** (`src/lib/toolOutput.ts:49-52`). It
is a prerequisite for ask #4 regardless of any other decision, it is a defect this design would move
into a *narrower* slot rather than create, and it is independently worth fixing.

Two more things to settle before the render change, in this order:

- **Gap 1 (do children have todos?)** — it decides whether the `3/5` segment ships at all, and it is
  the one measurement that could void a third of the design.
- **§4's clock options A/B/C** — a human call, not a measurement. Option A is the safe default;
  option B is the only frontend-only mitigation and needs a gate that does not exist yet.

Two decisions the report deliberately did **not** make, both recorded above for the planner:
seam **(a) vs (b)** in §7, and whether the stale doc comment in `SubagentDelegatingCard.tsx:75-76`
gets corrected, deleted, or pinned by a test.