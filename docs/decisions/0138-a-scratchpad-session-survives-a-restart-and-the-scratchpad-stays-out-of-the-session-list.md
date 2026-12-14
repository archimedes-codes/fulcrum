---
status: accepted
date: 2026-12-08
superseded-by:
---

# A Scratchpad session SURVIVES a restart and is RE-ATTACHED on entry, its stored seq-0 prompt is REFRESHED because the engine discards it on `Resume`, and the surface stays OUT of the session list with `Clear` still destructive

A **Scratchpad** — the per-Space scratch surface reached from the **Space** tab strip — stops being an **Ephemeral session** and becomes what its own system prompt always claimed: a **Session** in every sense that matters. Its transcript is persisted to `fulcrum.db` like any other, it survives a crash and an app restart, and entering the Space **re-attaches** it rather than replacing it with a fresh one. Three decisions carry that, and each closes a gap the surface shipped with:

1. **The boot purge is gone.** `lib.rs` used to delete every `scratchpad_sessions` row at startup, before the user saw anything. That single call was the only event that actually wiped a transcript — every navigation (a **Space** switch, a **Mode** switch, a remount) already left the rows intact.
2. **`scratchpad_start_session` is renamed `scratchpad_ensure_session` and RESUMES.** It attaches the Space's stored session if one exists and otherwise starts a fresh one, so the store's existing call site needed no new branch. The rename is the honest half: a verb called "start" that resumes is a lie on the wire, and a second `…resume…` name would invite a caller that skips the fresh-start fallback.
3. **The seq-0 system row is REBUILT on every re-attach**, because the engine throws away whatever prompt a resume carries — see §The seq-0 refresh, and why it is not optional.

What the change deliberately does **not** do is make the surface visible. The **Scratchpad** stays HIDDEN from the **Session list** through `scratchpad_session_ids` → `TenantFilter`, exactly as before: persistence is about surviving a crash, not about being listed. And **Clear** stays destructive against field convention (§Clear keeps its name), which is the one place this ADR rules against the convention rather than for it.

**Evidence:** `docs/research/scratchpad-persistence-the-re-attach-seam-and-the-seq-0-prompt-fork.md` is the working memory behind this ADR and stays as authored; three grounding reports extended and corrected it, and the durable record is here. The load-bearing engine fact is verified in the pinned registry source at `~/.cargo/registry/src/*/fulcrum-harness-0.12.1/src/worker/core.rs:468-489`.

## The label was wrong in the direction that matters

The surface advertised "Incognito · not saved unless promoted" and a system prompt saying the conversation "is NOT saved to session history". Both were false in the direction users care about, and the two halves of the falsehood pointed opposite ways:

- The label told the user their scratch work was **at risk during ordinary use**. It was not. `messages[sessionId]` is written by `addUserMessage` inside `sendPrompt` and the rows land in SQLite on every turn; a **Space** switch, a **Mode** switch and a remount all left them intact.
- The prompt implied **durability it did not have**. One restart wiped it, at boot, before the user saw anything.

So the fix is not a re-word. It is making the behaviour match the claim the prompt was already making to the model. The three "Incognito"/"ephemeral"/"not saved" strings are gone from `src/` entirely — `grep -rniE "incognito" src/` returns **0** — and the Rust prompt's own test now asserts their ABSENCE (`agent/session/scratchpad.rs`, the `for liar in ["incognito", "ephemeral", "not saved"]` loop), which is the pin that had never existed: before it, a prompt that kept calling a persistent session ephemeral stayed green.

## The renderer never re-read a persisted transcript, and that is the whole reason the feature was invisible

The Rust half alone would have shipped nothing observable. `messages[scratchpadId]` had exactly **one** writer — `addUserMessage` inside `sendPrompt` (`store/scratchpad.ts`) — so a transcript survived a **Space** click **only while its last turn was still in flight**, and was deleted at the first settle. Worse, `releaseUnseenTranscripts` (`store/sessions.ts`) builds its keep-set from four arms and a **Scratchpad** id is in **none** of them, so `selectSpace` → `releaseUnseenTranscripts(id)` deletes the window outright. The **Worker** session stayed alive and its rows stayed in SQLite; only the UI was gone.

**The pattern is the one two sibling stores already ship**, and the ADR's job here is to say that nothing was invented: `store/taskAssistant.ts`'s `resumedHistory: Record<string, Message[]>` → `loadHistory(id)` → `rowToMessages` → merge is the template, chosen over `store/chat.ts`'s because it is the same per-Space shape with no attach registry and no failure rollback. `useScratchpad` gains `resumedHistory` and `loadingHistory`, `ensureSession`'s **early-return arm** — the arm a re-attach takes — calls a new `loadResumedHistory(sessionId)`, and the merge happens **in the component** through `mergeScratchpadTranscript`, an alias of `mailAi.ts`'s kind-agnostic `mergeMailTranscript`.

Three properties of that choice are worth recording because they are the ones a reader would otherwise have to re-derive:

- **The merge is keyed on the SESSION id, not the Space path.** `resumedHistory[sessionId]`, the same keying both siblings use. That is also why `clearSpace` and `promoteSpace` each `delete` their entry explicitly: the id is gone after **Clear**, so the entry is stale by construction, and "correct by coincidence" is not correct — a reused id would resurrect a destroyed transcript. Both verbs also reset `loadingHistory`, so a later blank pane does not render against a stale flag.
- **The merge lives in the component, not the store**, because that is where both siblings put it (`ChatWorkspace.tsx` calls `mergeChatTranscript`, `TaskAssistantSidecar.tsx` calls `mergeTaskAssistantTranscript`; the only component that imports `mergeMailTranscript` directly is Mail's own sidecar, which owns it). The alias shape is the tenant convention, not an indirection for its own sake.
- **`loadHistory` does not tenant-filter, and cannot need to.** Its Rust side is `messages_page`, `WHERE session_id = ?1` with no join to `sessions`, so a **Scratchpad** session's display rows are reachable by id alone. Tenant exclusion is a **list-level** mechanism, not a per-session one, and a per-session read of a session the caller already holds is not a leak.

**Deliberately skipped, with reasons**, so the next reader does not go looking for them: Chat's `attachedSessionIds` registry (a **Scratchpad** had no resume command until this change added one, and `ensureSession`'s `inFlightStarts` map already dedupes concurrent starts); the `stalled` liveness read; the `resumeToken` rollback machinery; the `acquireResume` counted lock.

## The seq-0 refresh, and why it is not optional

The engine, at `fulcrum-harness-0.12.1/src/worker/core.rs:468-489`:

```rust
match (&env.mode, &env.system_prompt) {
    (StartMode::Resume, _) => {            // <-- the wildcard: system_prompt is DISCARDED
        let messages = env.transcript.clone().unwrap_or_default();
        loop_.load_transcript(messages);   // REPLACES the whole vec, rows ordered by seq
        loop_.seed_cost(env.cost_usd.unwrap_or(0.0));
    }
    ...
```

The `_` wildcard is the whole problem. On `StartMode::Resume` the engine **ignores `env.system_prompt` entirely** and rebuilds its prompt from the transcript it was handed — which means the prompt a **Scratchpad** resume carries is dead on arrival, and the only prompt the model ever sees is the one frozen in the stored seq-0 row. Without a refresh, a re-attached session would run on a system prompt written the day it first started: still telling the model it is ephemeral, still carrying last week's `<skills>` catalog, last week's `enabled_tools` filter, and last week's project `AGENTS.md` rules.

So `refresh_scratchpad_system_row` rebuilds the prompt with `build_scratchpad_system_prompt` — which re-reads skills, rules and project instructions from disk on every call — and writes it back through `insert_native_message` at `seq = 0`. Four contents go stale that way and one call covers all of them.

**The refresh rebuilds the WHOLE prompt rather than patching the false sentences**, and the reason is that a re-attach is not a pure restart: code may have changed between the two, and the model would otherwise keep believing rules it never read. Patching the two sentences that lie would have been cheaper and would have been wrong.

Three guards make the rewrite safe, and each is a failure mode someone had to rule out:

- **It never appends a second System row.** `insert_native_message` is an upsert on `(session_id, seq)`, so the row count is unchanged and `rewind_session_messages`' `role != 'system'` guard keeps protecting it. Appending would break three things at once: `persist_system_message` refuses when `messages.len() != 1`, `system_text()` would join both rows and send two prompts, and compaction's system-head detection would pick the wrong one.
- **A corrupt row ABORTS the re-attach** rather than falling back to the stale prompt. A corrupt row is already a hard failure further down the same path — `establish_worker_session` propagates `DbError::Json` out of `load_messages` — so refusing here turns a brick into a diagnosable error naming this step, instead of a resume that silently runs on a prompt frozen months ago.
- **seq 0 not being a System row is a no-op**, not an overwrite. A compaction summary head is `System` too, and rewriting one would destroy the summary; a caller that wants that to work has to say so.

**The engine is not touched.** Fixing the discard properly would mean a second repo and a pin bump. This change sidesteps it desktop-side, and the ADR records that as a decision rather than a limitation.

## The cap is ONE per Space, and the reason is that N > 1 creates unreachable transcripts

`useScratchpad.sessionsBySpace` is keyed one-session-per-**Space**, and the surface is hidden from the **Session list** — so a Space holding two **Scratchpad** transcripts would hold one the UI can never reach. That is the entire argument for the cap: it is not a retention policy, it is the difference between "at most one" and "some of them are invisible and undeletable".

**At 1 the cap needs no eviction machinery.** A fresh start is the only path that can create a SECOND session for a Space, so it is the only path that needs an eviction, and the eviction is a `delete` of the Space's older row in the same code path. A re-attach re-attaches the SAME session and cannot exceed the cap.

Two details that are easy to read as bugs:

- **The cap counts `scratchpad_sessions` MARKERS, and a promoted session is not one.** `promote_scratchpad_session` deletes the marker row, so a promoted transcript is invisible to `list_scratchpad_sessions` and sits outside the cap by design. That is correct rather than a leak — a promoted session is a normal listed **Session**, governed by normal retention.
- **A failed eviction is LOGGED, not returned.** The new session IS recorded at that point and IS returned to the caller either way, so failing there would report a start that happened as a failure and strand the Space with N > 1 on an error path instead of leaving the orphan for the age-bound sweep to reach.

**No age sweep ships.** Every retention verb filters `is_subagent = 1`, and a **Scratchpad** session is not one, so removing the boot purge removed the only bound that ever existed. The operator chose the per-Space cap of 1 instead of a time bound, which means the bound is structural rather than temporal — see §Follow-ups for what that costs.

## The Scratchpad stays HIDDEN, and that is a separate decision from persisting

The two facts are independent and it is worth saying so, because "it is a Session now" invites "so why is it not in the list". It is a **Session** in the persistence sense — its rows are in `fulcrum.db`, they survive a restart, and they are reachable by id. It is not a **Session** in the list sense: `scratchpad_session_ids` feeds `TenantFilter`, so it appears in no **Session list**, no **History window**, and no host tool that reads the list.

**Save Session** is the only door out, and it is deliberate that it is one click rather than automatic. A transcript the user never chose to keep does not belong in a list they did not put it in.

## Clear keeps its name and stays destructive

Field precedent is unanimous and this ADR goes against it: every comparable product uses **Clear** for "start over" and reserves **Delete** for destruction. The operator's call was to keep both the name and the behaviour — **Clear** deletes the session and its rows, exactly as before.

The tension is recorded rather than smoothed over, and the mitigations are the two things this change protects:

- **`aria-label="Clear scratchpad"` survives the button's move into the side pane**, and it is the only place the destructive OBJECT is named. The visible verb stays ambiguous by design; the accessible name does not.
- **The empty-state copy claims absence from the LIST and never absence of storage** — "Nothing here is saved to your session list unless you click Save Session." That construction is the accurate model for the whole surface, and it is why the copy survived the re-word essentially unchanged while the header's caption ("not saved unless promoted") did not.

**One consequence the re-attach makes sharper:** `resumedHistory` is in-memory and unbounded per session id, so a destroyed transcript must not survive in it. That is why `clearSpace` and `promoteSpace` each `delete` their entry rather than relying on the id being unreachable — the destructive verb is the one place a persistence feature can silently reverse itself.

## The header retires, and the buttons move to the side pane

The workspace `<header>` is gone. It carried an `<h1>Scratchpad</h1>`, a caption naming the surface ephemeral, and the two buttons; the first two were claims this ADR falsifies, and the third had nowhere better to live. The buttons move into the **Side pane** through its `headerActions?: ReactNode` slot, rendered bare between the session title's cost line and the checklist panel — the slot's `undefined` costs zero DOM nodes, so no surface that does not pass it changes.

Both `data-testid`s survive the move (`scratchpad-promote`, `scratchpad-clear`) and both **render even when there is no live session**, disabled rather than absent. That is load-bearing: a control that vanishes with its session is indistinguishable from a control that was never built, and the disabled state is what tells the user the action exists but does not apply yet. The pane's slot renders unconditionally, which is what makes it possible.

**Layout, chosen and stated because no test can check it:** the two buttons **stack** (`flex-col`, each `w-full justify-start`) rather than sharing a row. The arithmetic: `size="sm"` is `h-6 gap-1 px-2`, and the pane is 320 px default clamped 240–480, so a 240 px pane leaves ~208 px of content width for a "Save Session" label plus a "Clear" label plus two icons plus the inter-button gap. That is tight enough that the row would wrap or clip at the minimum width, and a stacked pair costs one line of vertical space in a pane that already scrolls.

**One free correctness win falls out of merging at the renderer:** `canPromote`'s `messages.length > 0` arm reads the same binding the transcript renders from, so a re-attached transcript enables **Save Session** with no change to the predicate.

## Considered Options

- **Patch the two lying sentences in the stored prompt instead of rebuilding it.** Rejected. The prompt carries four things that go stale, and a re-attach is not a pure restart — code, skills and project rules may all have changed. A patch would have been cheaper and would have left the model believing rules it never read.
- **Add a separate `scratchpad_resume_session` command beside `scratchpad_ensure_session`.** Rejected, and the rename is the reason. A store that called a resume-only verb would lose the fresh-start fallback for a Space with no stored transcript, and a second wire name would invite exactly that caller. The Rust surface stays at three commands.
- **A 30-day age sweep** (the field's dominant bound — Claude Code's `cleanupPeriodDays`, ChatGPT temporary chats, Claude.ai). Rejected in favour of the structural cap of 1: a time bound needs a scheduler, a migration for existing rows, and a policy number nobody chose from evidence. At 1 the bound needs no machinery at all.
- **Make the Scratchpad appear in the session list now that it is durable.** Rejected. Visibility is a separate decision with separate consequences (it would land in `list_sessions`, in the **History window**, and in every host tool that reads them), and the user's own **Save Session** click is the moment they have expressed that preference.
- **Keep the header and re-word it.** Rejected on a design question no test answers: retiring it leaves `<main>`'s `AsciiPlasma` background and `rounded-xl` looking after a `border-b` + `relative z-10` element disappears, and the alternative was a header whose only remaining content is a title the pane already shows.
- **Push the merge into the store.** Rejected because both sibling tenants merge in the component, and a store that merged would have to own the live-message subscription too — which lives in `useSessions` and is shared with every other surface.

## Consequences

- **`load_history` is now called from a surface that used to never read history.** It is unpaginated on this path (no `limit`), so a very long **Scratchpad** transcript is hydrated in one page. Acceptable at a **Scratchpad**'s scale and identical to both siblings' resume path; if it ever is not, the fix is a `limit` here, not a new command.
- **`resumedHistory` is unbounded per session id and is never swept.** `releaseUnseenTranscripts` cannot see it (a **Scratchpad** id is in none of its keep-set arms), which is what makes the explicit `delete` in `clearSpace` / `promoteSpace` the only bound. This is the renderer-side counterpart of the tenant-store leak already recorded for Chat, Mail and the **Task Assistant**.
- **The seq-0 refresh runs on EVERY re-attach, not once.** A session re-attached ten times rebuilds its prompt ten times, each time reading the skills catalog and project rules from disk. That is the price of "the model reads today's prompt", and it is one read-modify-write per entry, not per turn.
- **The prompt is model-facing prose that this ADR now owns.** The absence assertions in `agent/session/scratchpad.rs` are the pin; a re-word that reintroduces any of the three claims reddens it.

### The two leaks this change makes permanent

Both are pre-existing, both are found rather than introduced, and **neither is fixed here** — they are recorded because this change makes each one worse, and a reader who finds them here should not conclude they were overlooked.

1. **The `space_index` title leak.** `mail/space_index/mod.rs` calls `list_sessions(false)` and `session_recency()` **raw, with no `TenantFilter`**, so **Scratchpad** titles reach the `list_spaces_context` **Host tool** — which a **Scratchpad** session has itself. Today the leak lasts one boot, because the boot purge deleted the rows; **after this change it is permanent, cumulative and model-facing.**
2. **The fail-open hidden-set read.** Both `TenantFilter` call sites — `agent/session/mod.rs` and `commands/history.rs` — build their filter with `hidden_space_session_ids().unwrap_or_default()`, and the apply-verbs short-circuit on an EMPTY filter. A transient DB read error therefore makes **every** persisted **Scratchpad** session visible. The blast radius was one boot's worth of rows; it is now every **Scratchpad** ever started.

### Follow-ups (each filed as a board card)

1. **The `space_index` unfiltered session read** — add the `TenantFilter` to both raw calls in `mail/space_index/mod.rs`. Note the asymmetry `storage/db/sessions.rs` already documents: `list_sessions` filters rows carrying `cwd`, `session_recency` carries none and folds `cwd` keys to ids through `session_cwds()` first.
2. **The fail-open tenant read** — `.unwrap_or_default()` on a DB read that gates a privacy boundary should be a hard failure, or the filter should distinguish "no hidden sessions" from "could not read the hidden set".
3. **No age or count bound at all on a persistent Scratchpad transcript.** The cap of 1 bounds transcripts PER SPACE, not total rows across Spaces, and every retention verb filters `is_subagent = 1`. A user with many Spaces now accumulates one unbounded transcript each.
4. **The rest of the surface is still undocumented.** This ADR covers the persistence decision only; the feature shipped with no ADR, no `docs/features/` entry and no `CONTEXT.md` entry, and the non-persistence half of it (the toolset, the prompt's structure, the promote path) still has none.

## What each test proves

- `agent/session/scratchpad.rs`'s `for liar in ["incognito", "ephemeral", "not saved"]` loop — the built prompt must contain NEITHER claim. Before this change nothing asserted the absence, so a prompt that kept calling a persistent session ephemeral stayed green.
- `store/scratchpad.test.ts` — a second `ensureSession` for the same Space re-reads history and populates `resumedHistory` (and makes exactly ONE wire call, so a re-attach cannot start a second session); `loadingHistory` is cleared in a `finally`, so a REJECTED history read leaves the pane un-spinning rather than rendering a spinner forever; `clearSpace` and `promoteSpace` each `delete` their `resumedHistory` entry and reset the flag.

## The cap sentence was false as written, and two of the mechanisms it leans on shipped wrong

Four corrections stand, against four clauses of this ADR: the cap sentence in §The cap is ONE per Space,
the delete ordering the whole surface depends on, the entry-time trigger §The label was wrong in the direction that matters assumes, and one clause about the seq-0 abort. Nothing else in this ADR changes: the boot purge stays gone, `scratchpad_ensure_session` still resumes, the seq-0 row is still rebuilt on every re-attach, the surface is still HIDDEN, and **Clear** still keeps its name and stays destructive. This ADR is **not** superseded and its `status` is unchanged. The four corrections are recorded as a distinct section — and this ADR exists in part because the prose it replaced lied about persistence, so an overstated sentence left standing would be precisely the failure the branch was created to end.

**1. The marker-less window, and how it closed. The sentence "A re-attach re-attaches the SAME session and cannot exceed the cap" was FALSE on this branch until `80b398cf`, and it is qualified here rather than left standing.** The cap counts `scratchpad_sessions` MARKERS while `list_scratchpad_sessions` selects markers ONLY, and `record_scratchpad_session` wrote the marker AFTER `establish_worker_session` minted the id — so a session could exist with no marker yet. The next entry then saw no marker, fell through to a fresh start, minted a second id, and the cap's `id != &session_id` filter **deleted the transcript the feature exists to preserve** — silently, because a successful eviction logs nothing and only a FAILED one logs. `Db::claim_scratchpad_session` closes it in ONE transaction: the marker write and the eviction of the Space's other MARKED sessions commit together, so the eviction can never reach a marker-less id. The window that survives is a session the creating call is itself making, and it is harmless in both directions — nothing one call creates can be destroyed by the next. **The honest form of the cap sentence is therefore: a re-attach re-attaches the SAME session, and the cap is enforced by a transaction that cannot destroy an un-marked session.**

**2. The delete ordering, and the plan that prescribed it wrongly.** `clear_scratchpad_session` used a PER-SESSION flush (`flush_batched(session_id)`) while the batching buffer is keyed by the id the persister was handed — so a CHILD subagent's rows sit under the CHILD's id, a per-session flush drains nothing for them "while looking like it did", and they landed AFTER the parent's delete, leaving `messages.parent_session_id` dangling. The prune made it worse: it selects CLOSED children, so a still-emitting child survives it and `delete_session` cascades the parent's rows before any flush runs. Both Scratchpad delete paths now mirror `commands/history.rs::delete_session_core` — **whole-buffer `flush()` → prune → `delete_session`**. **The PLAN prescribed the per-session form** (`docs/roadmap/plan.md:439-441`) and cited `delete_session_core` two lines later as the model; the two cannot both be satisfied and the plan was wrong. It is named here so the next reader does not re-cite it.

**3. The entry-time trigger, without which the Rust half shipped unobservable.** A frontend commit (`22b8eb63`) added the `useEffect` that calls `ensureSession` on **Space** entry. Before it, nothing on the renderer drove the re-attach, so the resume never fired and the persisted transcript was never re-read — which is why §The label was wrong in the direction that matters could state "entering the **Space** re-attaches it" while being true of the Rust half only. The trigger is part of the decision, not plumbing: the same commit's second half stopped that entry turn from duplicating the user's message.

**4. The seq-0 abort now says what it costs, and the index rationale is corrected.** The corrupt-row abort described in §The seq-0 refresh is unchanged and stays deliberate — but it WAS SILENT, so a bricked **Scratchpad** offered the user no named way out and every later entry into that Space failed the same way, leaving **Clear** as the only lever and **Clear** is deliberately ambiguous (§Clear keeps its name). The error now names the session, the step that failed, that the stale prompt was NOT used, and that clearing starts a NEW transcript — pinned by `the_brick_error_names_the_session_the_failed_step_and_that_clear_starts_a_new_transcript`, since an error message nobody pins is an error message that gets rewritten. Separately, `idx_scratchpad_sessions_space`'s schema comment claimed its two columns were "the read's ORDER BY" and that `idx_task_assistant_sessions_space` set the precedent for a tie-break column. Both clauses were wrong: the read tie-breaks `session_id` ASCENDING, which the index does not carry, and the Task Assistant index carries no tie-break at all and orders `tas.session_id DESC` — a direction `storage/db/scratchpad.rs`'s own measurements show the planner IGNORES behind `created_at DESC`. The comment now states what the index does, and the index itself is unchanged: the tie-break sorts ≤1 row per Space, so a third column was not worth widening the one table the Space-entry path touches.

- `components/chat/ScratchpadWorkspace.test.tsx` — the `<h1>`, the `<header>` element and the privacy word are absent at runtime; both `data-testid`s resolve and still report `.disabled === true` with no live session, and are NOT inside the workspace `<main>`; the label reads "Save Session" and `aria-label="Clear scratchpad"` survives; and a re-attach renders the stored turn MERGED with the live one. **These four were completely unpinned before this commit** — the only user-visible-copy assertion in the whole Rust+TS surface was the Rust prompt's — so a half-finished re-word shipped green until they existed. Each was mutation-verified: reverting the merge, restoring the privacy word, or gating the buttons on a live session each reddens exactly the cases named above.
Condensed to one current statement under ADR 0140 (2026-12-11); its amendment stack is absorbed here.
