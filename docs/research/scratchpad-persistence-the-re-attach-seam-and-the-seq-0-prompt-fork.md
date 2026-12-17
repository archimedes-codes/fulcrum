---
status: current
last-verified: 2026-12-08
verified-by: local code research — 7 parallel angles at `5bd855d3` (static reads of the desktop tree + the pinned `fulcrum-harness` 0.12.1 registry source) plus web research — 20+ sources, 2026-12-08. No build or test run; see "Method caveat".
task: tsk_c07a4810-4be4-40bc-88a2-63bf66c6fe10
---

# The Scratchpad becomes a session: the re-attach seam, the seq-0 prompt fork, and what the card got wrong

> ## A note on the citations below
>
> This reading cites files the mail-app documentation pass deleted — `ChatStream`, `SpacesList`,
> `TasksBoard`, `TaskDetailDialog`, `PermissionReport.tsx`, `AgentRow.tsx` — so any LINE-NUMBERED
> citation into them is stale, and a reader following one lands on nothing. Its `status:` stays
> `current` because the FINDING outlives the file: the mechanism it measured is elsewhere or is
> still live. Re-check a path before trusting one here.


> ## What changed since this reading
>
> The Scratchpad's RUST half is live (three registered commands, a real `scratchpad_sessions` table, `isolation.rs` guards, `TenantFilter` reads) and its UI door is gone — nothing in `src/` calls those commands. `ChatWorkspace` and `SpacesList` are deleted. Read the persistence findings as current and the entry path as history.


## Executive Summary

The card's DIRECTION is right and its substrate is better than the card thought — but **three of its load-bearing claims are wrong, and the trap it did not name is bigger than the one it did.**

1. **The (a)/(b) placement puzzle resolves to neither reading.** Reading (b) is **refuted**. `ScratchpadWorkspace.tsx:490-496` mounts `<SidePane>` itself — a sibling of `<main>`, inside `SpaceCwdProvider` — with `storedTitleOverride="Scratchpad"`, an explicit string that short-circuits the whole title chain at `SidePane.tsx:221-236`. `basenameOfPath(activeCwd)` at `:242` is unreachable in scratchpad mode. **The pane already prints `Scratchpad`. There is no mislabel and no second defect to fold into this task.**

2. **THE load-bearing trap the card missed: the engine silently drops `system_prompt` on a resume.** `fulcrum-harness-0.12.1/src/worker/core.rs:468-489` matches `(StartMode::Resume, _)` — a wildcard — so `overrides.system_prompt` crosses the wire (`agent/session/mod.rs:1580`) and is then discarded. A re-attached Scratchpad replays the **seq-0 system row already in `native_messages`**, i.e. the *old* prompt asserting the conversation "will be discarded when cleared or when the app restarts." **The done-when's "the `<scratchpad>` system prompt states the persistence behaviour truthfully" is NOT achievable by editing that string** — the string the model reads is frozen in the stored transcript, and `prepend_system` refuses to run twice. Compaction makes it worse: system rows are preserved verbatim forever. This is a three-way fork (accept / DB rewrite / engine change) and it gates the whole design. See §2.

3. **A second trap, also unmentioned: `resume_session` has no `assert_not_scratchpad_session` guard.** `mod.rs:1986-1988` guards Mail, Task Assistant and Chat only. Harmless today because boot purges the rows. Once they persist, opening a Scratchpad id through the coding surface applies `SessionStartOverrides::default_main()` — full toolset, `skip_upsert_space: false` — and the isolation the tenant exists for is gone.

4. **The good news, verified end to end: the mockup's `<$0.000001` cost row needs zero work** — no Rust, no frontend store. See §6.

5. **Clear is the field's NON-destructive verb.** Every comparable product uses `Clear`/`/clear` for "start over, keep the transcript" and reserves **Delete** or **Archive** for destroying it. Calling a transcript-destroying button "Clear" would make this app the outlier. See §5.

6. **Growth has no bound and never had one beyond the purge.** Every retention verb selects `WHERE is_subagent = 1`; a Scratchpad session is `is_subagent = false`. Field precedent is unanimous at **30 days**. See §4.

## Settled before this report (the operator's decisions)

| Decision | Value |
|---|---|
| Rename | **"Save Session"** |
| Placement | the right sidebar, under the `Scratchpad` title |
| Direction | the Scratchpad becomes a kind of **Session** — the transcript survives a crash, only Clear or Save ends it |
| Sidebar visibility | **STILL HIDDEN** — persistence is about surviving a crash, not about appearing in the list |

Two premises the card carried are **corrected** here and must not be re-litigated:

- **The Scratchpad is NOT tool-limited.** `build_scratchpad_system_prompt` (`agent/session/scratchpad.rs:30-34`) builds the full main toolset plus every host tool. The only narrowing is the user's own `enabled_tools` allowlist, which a normal session gets identically. Genuinely limited tools would be a separate decision.
- **Reading (b) is refuted** — see §3.

---

## Findings

### 1. The purge is one line, and removing it reddens nothing

`src-tauri/src/lib.rs:163` — `let _ = db.purge_scratchpad_sessions();` — is the **only** production caller. The other two grep hits are the definition (`storage/db/scratchpad.rs:88`) and a test (`:165`) that invokes the verb directly.

**Consequence: the removal is silent.** `purge_deletes_only_scratchpad_sessions` (`storage/db/scratchpad.rs:155-170`) stays green while becoming dead code. `let _ =` already discarded the `Result`, so no error surface changes either. A green suite will not tell you the purge is now orphaned — that is a deliberate decision to record, not something the tests will catch.

The card's core trap claim is **confirmed**: `ensureSession` (`src/store/scratchpad.ts:58-60`) returns the in-memory cached session or calls `scratchpad_start_session`, which passes `None` as the resume slot (`establish_worker_session(cwd, None, overrides, sink)`, `agent/session/scratchpad.rs:85`). There is no resume branch. **Deleting line 163 without adding the re-attach leaves transcripts the UI can never reach** — worse than today's honest deletion. The purge is currently load-bearing: it is what keeps "rows exist" and "rows are reachable" equivalent.

### 2. THE seq-0 prompt fork — the decision that gates everything

#### What the code does

`overrides.system_prompt` **does** cross the wire on a resume — the desktop makes no attempt to null it (`mod.rs:1580`, passed unconditionally into `StartEnv::from_parts`). The engine then discards it:

```rust
// fulcrum-harness-0.12.1/src/worker/core.rs:468-489
match (&env.mode, &env.system_prompt) {
    (StartMode::Resume, _) => {                    // <-- the wildcard
        let messages = env.transcript.clone().unwrap_or_default();
        loop_.load_transcript(messages);
        loop_.seed_cost(env.cost_usd.unwrap_or(0.0));
    }
    (StartMode::Fresh | StartMode::FreshChild, Some(sp)) => { loop_.prepend_system(sp.clone()); }
    (StartMode::Fresh, None) => { /* build_main_prompt → prepend_system */ }
    (StartMode::FreshChild, None) => { /* nothing */ }
}
```

`load_transcript` (`FH/src/harness/loop.rs:1322-1327`) *replaces* the whole vec, and the rows come back ordered by seq (`storage/db/messages.rs:200-209`), so the stale prompt is always at index 0. The only other prompt-writing entry point, `prepend_system`, is documented "call AT MOST ONCE per session" and its persist arm hard-refuses once the transcript is non-empty (`FH/src/harness/loop/emit.rs:330-352`). There is **no** `replace_system_prompt` / `set_system_prompt` on `AgentLoop`.

#### Why it is worse than a stale string

The `<scratchpad>` block is not the only thing in seq 0. `build_scratchpad_system_prompt` (`agent/session/scratchpad.rs:25-61`) bakes in four content-bearing things, all of which go stale with no correction:

| Stale content | Built at | Why it lies after a restart |
|---|---|---|
| the `settings.enabled_tools` filter | `scratchpad.rs:32-34` | the envelope's *actual* `enabled_tools` is re-read fresh (`mod.rs:1556-1562`), so prompt and toolset can disagree |
| `discover_skills(Some(cwd))` | `scratchpad.rs:29` | new/removed skills never appear |
| project `AGENTS.md` / `CLAUDE.md` (`<rules>`) | via `build_main_prompt` | edited rules never reach the model — **and the model still believes it read the old ones** |
| the `<scratchpad>` block itself | `scratchpad.rs:42-58` | the persistence claim becomes false, and the model's promotion offer is built on it |

Compaction pins it: `FH/src/harness/compact.rs:480` filters `System` rows out of the compactable range, so the stale prompt is preserved verbatim for the life of the session — not replayed once, but forever.

#### Why `rewind.rs` is the closest analogue AND the wrong template

`rewind.rs` is the in-repo precedent for re-attaching a live session, and it does two discipline steps no Scratchpad path has: `flush_batched` before the re-read (`rewind.rs:95`) and a check that no Worker is live before re-attaching (`rewind.rs:71`). It is safe **because it is a pure restart** — `rewind_session_messages` deliberately preserves the seq-0 system row when its seq-based delete does not line up (`storage/db/messages.rs:318-331`), so the replayed prompt is the original one and is still correct. A Scratchpad re-attach is **not** pure: between start and re-attach the code that builds the prompt may have changed.

#### The three options

| Option | Cost | Verdict |
|---|---|---|
| **(i) Accept it** | Cheapest. The prompt text would have to be written so it stays true — which it cannot be, because `<rules>`/`<skills>`/`<tools>` are all content. | A defect. The done-when is unsatisfiable. |
| **(ii) Rewrite seq 0 in the DB before the resume** | The only approach needing **no engine change**. The upsert primitive exists (`FH/src/harness/loop/emit.rs:348`; `SessionStore::insert_message` at `agent/harness/store.rs:158-167`) and the Worker reads it back through `load_messages`. Cost: a desktop-side seq-0 rewrite helper, plus `ChatMessage`'s exact serialized shape for a `System` row must be byte-compatible with what `serde_json::to_string(m)` produces at `emit.rs:345` — **unverified, a ~20-minute check that gates this whole option**. Plus the ordering hazard that a rewrite racing the batched persister lands after a flush. | Viable. The desktop hand-edits a row the engine owns. |
| **(iii) Engine change** | Honour `env.system_prompt` on `StartMode::Resume`. Correct — but a `fulcrum` release + a `Cargo.toml:215` pin bump: a second repo and a second review. Note no engine test pins `(Resume, Some(sp))` today, so a future release could change it without a test reddening. | Correct, slowest. |

**Recommendation:** resolve (ii)'s `ChatMessage`-shape question first. If the serialized shape is cheap to match, (ii) ships this feature without a second repo; if it is not, this is a two-PR change and the plan must say so.

### 3. The (a)/(b) placement puzzle — refuted, no second defect

`ScratchpadWorkspace.tsx:489-497` — `<SidePane>` is a sibling of the wrapper `<div>`, itself a sibling of `<main>`, all inside `<SpaceCwdProvider>`:

```tsx
490      <SidePane
491        sessionId={sessionId}
492        storedTitleOverride="Scratchpad"
...
496      />
```

Four independent proofs the title is never a `basenameOfPath` fallback in scratchpad mode:

1. `App.tsx:1031-1032` renders `<ScratchpadWorkspace />` **in place of** the whole `<>…<SidePane /></>` fragment at `:1056-1067`; the `view === "scratchpad"` arm short-circuits it. Exactly one pane mounts.
2. `SidePane.tsx:221-222` — `storedTitleOverride !== undefined ? storedTitleOverride : storeTitle`; `"Scratchpad"` is not `undefined`, so `storeTitle` is never read.
3. `SidePane.tsx:234-236` — the first arm's guard is `storedTitle !== null && storedTitle !== ""`; `"Scratchpad"` is neither, so `firstUserText` (`:237`) and `basenameOfPath(activeCwd)` (`:242`) are both unreachable.
4. Belt-and-braces: `activeCwd` is provably `undefined` anyway — `sessionFieldOf` (`src/lib/sessionLookup.ts:128-143`) walks `sessions`/`historySessions`/`archivedSessions`, and a Scratchpad id is in **none** (pinned by `ScratchpadWorkspace.test.tsx:75-76`).

**Corollary worth recording:** after the move there would be **two** `Scratchpad` titles on screen unless the `<header>` is retired — and the card already asks for that, so the header's whole fate (including its `NotebookPenIcon` and bottom border, leaving nothing else in it) is one decision, not three.

### 4. Growth — the only bound that ever existed is the one being removed

**Every** verb in `storage/db/retention.rs` selects `WHERE is_subagent = 1` (`:325`, `:330`). A Scratchpad session is `is_subagent = false` (`mod.rs:1729`). So **zero** retention verbs ever touched it. Removing `lib.rs:163` removes the only bound that existed, and nothing replaces it: no age bound, no row-count bound, no per-Space bound, no size bound anywhere on `is_subagent = 0` rows.

**A separate defect this makes permanent.** Both Scratchpad delete paths call `delete_session` directly, skipping `delete_session_core`'s flush → `prune_closed_subagent_transcripts_of_parent` → delete sequence (`commands/history.rs:310-328`):

- boot purge — `storage/db/scratchpad.rs:92`
- Clear — `agent/session/scratchpad.rs:105`

And a Scratchpad session **can** have children: `start_scratchpad_session` uses `..SessionStartOverrides::default_main()` (`agent/session/scratchpad.rs:79-83`), and `default_main()` sets `subagent_enabled: true` (`overrides.rs:45`). `db/sessions.rs:501-509` records the measured figure for this orphan class: **1,325 of 2,643 children already orphaned**. The 24h age sweep recovers them today *only because the parent is deleted at boot*; after the change, every Clear orphans children indefinitely. **The prune call stops being hygiene and becomes the only mechanism.**

Worse, the flush in the Clear path is **racy**: `close_session` ends at `wm.detach` (`mod.rs:3118`) and `detach_worker` `tokio::spawn`s the reap, so the router's flush lands on a background task `delete_session` does not wait for — precisely the resurrection hazard `delete_session_core:317-319` names.

**Field precedent is unanimous.** 30 days dominates: Claude Code `cleanupPeriodDays` (default 30, min 1, `0` fails validation, swept at startup), ChatGPT temporary chats (30-day safety copy), ChatGPT deletion (permanent within 30 days), Claude.ai incognito (30 days). Count caps exist too — Copilot Chat on github.com: 100 most recent conversations, messages kept 28 days, emptied conversations auto-removed. Warp bounds by inactivity (new conversation after 3 hours idle); Aider by tokens (`max-chat-history-tokens`). Grok Build's side chat is the only hidden-scratch surface with no numeric bound — but its bound is *structural* (one level, parent-scoped, no nesting), which is a different and arguably stronger mechanism, and **we already have it**.

**No product found persists an agent transcript with no bound of any kind.**

**The boot-path tension, stated plainly:** a destructive sweep in `Db::open` keeps today's stall exposure (which is exactly why `agent/retention.rs:1-9` exists); in the retention tick it is deferred up to 15 minutes and runs only while the app is idle (`agent/retention.rs:298-310`, gated on `Liveness::is_idle()`). There is no third option that is both boot-time and stall-free.

### 5. "Clear" — the field's non-destructive verb

| Product | `Clear` does | Destruction is called |
|---|---|---|
| Claude Code | "Start a new conversation with empty context… **Resume the previous conversation with `/resume`**" — does not delete | `claude purge` |
| VS Code Copilot Chat | "**archive** the current chat and start a new one" | **Delete** ("Permanently remove the conversation") |
| Gemini CLI | clears "the visible session history and scrollback… the underlying session data… might be preserved" | `/chat delete <tag>` |
| GitHub Copilot (github.com) | `/clear` = "Clear conversation" — a **different command** from `/delete` = "Delete a conversation" | `/delete` |
| ChatGPT / Codex app | — | **Delete**, **Archive** |
| Zed / Grok Build | no `Clear` at all | **Archive** (restorable) |

`Clear` is destructive in **exactly three** places, and all three are where nothing persists: Aider (default `--restore-chat-history: False`), Roo Code (uses both verbs for the same non-destructive reset), and GitHub — where `/clear` and `/delete` are nonetheless *different* commands.

**The cautionary precedent:** Cursor replaced Delete with Archive "on purpose so you don't accidentally lose chat history" (May 2026); by 6 July users were demanding both back and staff answered there was "no fixed plan or ETA." **Our two-control design (Save + discard-in-place) is the shape they moved away from and are being asked to return to** — mild evidence it is the right shape, and evidence the naming must be unmistakable.

**"Save Session" is directly precedent-backed:** ChatGPT's promotion verb is literally "**Save** a temporary chat" → "it becomes a regular chat in your history," which also validates dropping "as." The promotion slot has two competing precedents worth naming in copy: **Save/Restore** (ChatGPT) vs **Unarchive/Restore** (Codex CLI `codex unarchive`, Copilot CLI, VS Code).

**On Clear's semantics specifically:** today Clear deletes the session AND its rows (`clear_scratchpad_session`, `agent/session/scratchpad.rs:100-112` → `db.delete_session`). Once the transcript persists, the honest options are (a) Clear keeps deleting — we are the outlier on the verb, so the label must carry the object (its `aria-label="Clear scratchpad"` at `ScratchpadWorkspace.tsx:401` is the only place the object is named today, and no test pins it); (b) Clear starts a new conversation and the old transcript is kept (Claude Code / VS Code shape) — which needs a *third* control for actual deletion, or none at all; (c) rename to Discard/Delete.

### 6. The cost row works today — zero work

Verified through five links, each cited:

1. **The frame is emitted for a Scratchpad session, keyed on its own id.** `FH/src/harness/loop/emit.rs:215-231` — `emit_cost_update` is `AgentLoop`-unconditional; no session-kind branch exists in the engine, and the engine cannot tell a Scratchpad from a coding session (both are `start_session`-shaped).
2. **The Supervisor re-emits verbatim.** `agent/session/router.rs:135-139` — "The ENTIRE UI contract — re-emitted VERBATIM." The `interactive-event` gate at `:53-55` governs persistence only.
3. **The sink is the app's.** `lib.rs:175` builds the one `TauriSink`; `scratchpad_start_session` uses the **main** manager (unlike Chat/Mail, which build their own and re-set the sink).
4. **`App.tsx`'s subscription is mounted in scratchpad VIEW.** `App.tsx:268-270` `case INTERACTIVE_EVENTS.costUpdate: s.applyCost(payload.sessionId, …)`, inside a registration `useEffect` with a `[]` dep array at the component's top level — not inside any `view`/`mode` branch. Stated as a design rule at `:386-389`.
5. **The renderer reaches it without a row.** `SidePane.tsx:307` → `SessionCostLine.tsx:108-124` reads `useInteractive.cost[sessionId]` **first**; the three-list walk at `sessionCost.ts:83` is only a fallback. `moneyOf` returns the literal `"<$0.000001"` at `SessionCostLine.tsx:85`.

**Three bounded caveats, none needing store work:** nothing renders before the first priced call (absence is D5's deliberate contract); the figure is wiped on navigation away and returns on the next frame (the engine's accumulator is the durable one); a *cold* re-attached session cannot show cost until its first frame, because `seedCostFromRow` is unreachable for a tenant whose id is in none of the three lists.

### 7. The frontend re-attach — a Rust-only change leaves an empty pane

`releaseUnseenTranscripts` (`src/store/sessions.ts:235-309`) builds its keep-set from four arms: the named id, `state.sessions`, in-flight `inTurn`, subagent entries. **A Scratchpad id is in none of them** — it lives in `useScratchpad.sessionsBySpace` (`store/scratchpad.ts:17`) and never enters `state.sessions`. It is immune only *mid-turn*, via `beginTurn` (`store/scratchpad.ts:118`), and `turnCompleted` takes the belt off when the turn settles.

Reproduction path: press a Space row → `selectSpace` → `releaseUnseenTranscripts(id)` (`sessions.ts:1583`) with a keep-set that does not contain the Scratchpad id → `useSessions.messages[scratchpadId]` deleted → `ScratchpadWorkspace.tsx:89-91` reads `undefined` → `:110` renders `NO_MESSAGES` → `MessageList` draws `EmptyStateFilm`. **The session is still alive in Rust and its rows are still in SQLite; only the window is gone.**

**There is no "extra ids to keep" hook** — the signature takes exactly one id, and `sessions.ts` does not import `useScratchpad`. But pinning is the wrong fix: nothing ever calls `openSession` for a Scratchpad id, so a pinned window would never be re-read.

**Two sibling stores already ship the correct fix.** `src/store/taskAssistant.ts:108-119` is the better template than Chat — same per-Space shape, no attach registry, no failure rollback:

```
resumedHistory: Record<string, Message[]>  →  loadHistory(id, no limit)  →  rowToMessages  →  merge
```

`load_history` (`commands/history.rs:163-173`) does **not** tenant-filter — `messages_page` is `WHERE session_id = ?1` with no join to `sessions` and no tenant predicate (`storage/db/messages.rs:138,158`). A Scratchpad session's display rows are reachable by id alone. Tenant exclusion is a **list-level** mechanism, not a per-session one.

**Needed (5) and deliberately skipped (4):**

| Needed | Precedent |
|---|---|
| `resumedHistory` field on `useScratchpad` | `taskAssistant.ts:22`, `mailAi.ts:119`, `chat.ts:101` |
| a `loadHistory` re-read in `ensureSession`'s existing-return arm | `taskAssistant.ts:108-119` |
| `mergeMailTranscript(resumed, live)` at `ScratchpadWorkspace.tsx:110` | `ChatWorkspace.tsx:139-143`, `TaskAssistantSidecar.tsx:97-104` |
| thread a loading flag into `isLoadingHistory` (hard-coded `false` at `:445`) | else the re-attach flash renders `EmptyStateFilm` |
| add `loadHistory` to **both** `vi.mock` factories | `ScratchpadWorkspace.test.tsx:17-29` and `store/scratchpad.test.ts:10-18` both spread `importActual` |

Skipped, with reasons: Chat's `attachedSessionIds` registry (a Scratchpad has **no resume command** — `commands/scratchpad.rs` has exactly three — and `ensureSession`'s `inFlightStarts` at `:61-62` already dedupes), the `stalled` liveness read, the `resumeToken` rollback machinery, and the `acquireResume` counted lock.

**One free correctness win:** `canPromote`'s `messages.length > 0` arm (`ScratchpadWorkspace.tsx:202`) reads the same binding as the renderer, so doing the merge at `:110` enables "Save Session" on a re-attached transcript without touching the predicate.

### 8. The truthfulness sweep

`grep -rniE "scratchpad|incognito" docs/` → **0 hits, all six subdirectories.** The feature shipped in `6bfc6595` (PR #256, 49 files, +3413/−233) carrying **no durable prose at all** — no ADR, no `docs/features/` entry, no `CONTEXT.md` entry. `grep -rniE "incognito"` tree-wide → **7 hits in 4 files**: `agent/session/scratchpad.rs:44`, `storage/db/scratchpad.rs:4,42`, `ScratchpadWorkspace.tsx:62,379,419`.

**The card named four UI strings. The sweep found more comments than strings.** Beyond the card's four, three it missed are load-bearing:

| file:line | Verbatim | Note |
|---|---|---|
| `lib.rs:162` | `// Ephemeral Scratchpad sessions never outlive an app restart.` | the purge's OWN comment — goes with the call |
| `storage/db/scratchpad.rs:42-43` | `/// Used to keep incognito Scratchpad sessions out of …` | one of the 7 `incognito` hits |
| `store/scratchpad.ts:42` | `/** Promote … into a normal persistent Session. */` | "normal persistent" implies the alternative is not persistent |

Plus `commands/scratchpad.rs:1`, `lib/tauri/commands/scratchpad.ts:1-3`, `SpacesList.tsx:164`, `ScratchpadWorkspace.tsx:61-67` (four false clauses in one doc block), `storage/db/scratchpad.rs:1-8` and `:85-87`, `agent/session/scratchpad.rs:1-8`, `store/scratchpad.ts:16`.

**The `<scratchpad>` system prompt, clause by clause** (`agent/session/scratchpad.rs:41-59`):

| Line | Clause | Verdict |
|---|---|---|
| `:44` | "an ephemeral, incognito session inside this Space" | **FALSE ×2**; "inside this Space" survives |
| `:47` | "This conversation is NOT saved to session history" | **FALSE flatly** |
| `:47-48` | "will be discarded when cleared or when the app restarts" | "when cleared" survives **only if Clear still purges**; "app restarts" becomes FALSE |
| `:48` | `unless the user clicks "Save as Session"` | the `unless` construction collapses — persistence is now unconditional, so it must be re-cast as a **visibility** condition |
| `:49-50` | "You have full access to this Space's tools…" | **TRUE, unchanged** |
| `:51-54` | the promotion offer | **survives, but its reason inverts** — see below |
| `:56` | "Active Space path: {}" | **TRUE** |

**Does the promotion offer still make sense? Yes — and its reason inverts, which is the substantive finding.** Two justifications were fused into it: the *rescue* reading ("your scratch work is about to be thrown away — save it") **dies**, because there is no cliff any more; the *graduation* reading **survives and is stronger**, because the Scratchpad stays hidden from the session list, `session_recency`, Archived and Detached, so promoting is still the only way to get a durable, listed, findable, titled conversation out of a Space. Storing a transcript does not make it reachable.

**A model reading only the `<scratchpad>` block after this change will keep telling the user their work is at risk when it is not.** That is the surface where the lie does the most damage, because it is the one thing the user cannot see or correct — and per §2 it is the surface a re-attach cannot fix by editing the string.

### 9. The test churn — measured, with one silent failure

| Pin | Line | Assertion | Verdict |
|---|---|---|---|
| prompt button name | `agent/session/scratchpad.rs:167` | `prompt.contains("Save as Session")` | **BREAKS** — and it is why the button rename and the prompt string are ONE change, not two |
| purge contract | `storage/db/scratchpad.rs:155-170` | `assert_eq!(purged, 1)` … | **stays GREEN while becoming dead code** |
| purge RUNS at boot | — | — | **GAP: no test anywhere asserts this.** `lib.rs:163` is `let _ =` inside `run()`, which no test boots |
| test *title* | `ScratchpadWorkspace.test.tsx:80` | "…when Save as Session is clicked" | **goes STALE SILENTLY** — the assertion at `:92` is testid-driven |
| Clear deletes | `ScratchpadWorkspace.test.tsx:120-121` | `messages["sp-1"]` undefined | **holds only if Clear still deletes** — and it is the right red if Clear becomes a no-op |
| disabled state | `ScratchpadWorkspace.test.tsx:63-64` | `.disabled === true` on both testids | **holds** if the buttons move into the always-rendered slot; **goes red** (as "the button vanished") if gated on `sessionId !== null` |
| sidebar isolation | `ScratchpadWorkspace.test.tsx:75-77` | `sessions).toHaveLength(0)` | holds — and its comment is the *accurate* model for the new copy: it claims absence from the LIST, never absence of storage |
| composer aria-label | `ScratchpadWorkspace.test.tsx:66,130,157,174,224-226` | `getByLabelText("Scratchpad message")` ×5 | holds — but **five sites break at once** if the label changes |
| ~15 more | various | marker semantics, door order, barrel lists | hold |

**No test anywhere asserts on any user-visible Scratchpad copy** except that single `prompt.contains`. The MutedCaption (`:379`), the empty-state pair (`:419`, `:422`), the `<h1>` (`:376`) and `aria-label="Clear scratchpad"` (`:401`) are **completely unpinned** — a half-finished re-word ships green. And nothing asserts the *absence* of "ephemeral"/"not saved" in the prompt, which is precisely the assertion this change needs.

**`SidePane.test.tsx` churn — 4 certain, 3 conditional, and the cheap path is ruled out:**

| Pin | Line | Assertion | Breaks on a new column child? |
|---|---|---|---|
| A | `:1372` | `column.children).toHaveLength(2)` (bare render) | **YES** |
| B | `:1443` | `column.children).toHaveLength(2)` (badged + cost) | **YES** |
| G | **`:1479`** | **`container.textContent).toBe("Model")`** (no session) | **YES, unconditionally** |
| H | **`:204`** | **`container.textContent).toBe("Model")`** (no session) | **YES, unconditionally** |
| C/D/E | `:1421,1444,1447` | `.children[0]` = title, `.children[1]` = cost | only by index — safe at index 2 |
| F | `:1346` | `costIndex === titleIndex + 1` | no, if the row is after the cost line |
| M/N | `:1408,1410,1465` | title div's last child must be a TEXT_NODE | **rules out nesting the buttons in the title div** |
| K/L | `:1278`, `:188` | no `absolute` button; no button named `"Model"` | markup constraints |

**G and H are the real cost, not the count pins.** They assert the *entire frame's* text is `"Model"` in the no-session state, and their stated purpose (`:196-204` — "Read on `container` rather than on the block, so a stray label elsewhere in the frame would show up here") is to catch strays. **Rewriting them is a weakening that needs a reason, not convenience.**

**The zero-churn alternative does not exist.** Nesting the buttons inside the title div — the trick `SidePane.tsx:289-297` documents at length for `TaskNumberBadge` — breaks M and N.

### 10. The seam

**Recommendation: one new optional prop, `headerActions?: ReactNode`, on `SidePane`.** The props surface goes 5→6 and only 1 of 3 call sites sets it (`App.tsx:1065` passes nothing; `ChatWorkspace.tsx:356-362` passes five data props; only `ScratchpadWorkspace.tsx:490-496` would pass a slot). It fits the established pattern exactly — four of the five existing props (`SidePane.tsx:74-84`) exist so a non-`useSessions` surface can inject its own data, each documented as *data-shaped*, never *caller-shaped*.

Rendered **bare** (no wrapper `div`), `undefined` costs zero DOM nodes and zero `gap-3` slots — which is precisely the property pins A and B exist to protect. Position: a column child after `<SessionCostLine>` (`SidePane.tsx:307`) and before `<ChecklistPanel>` (`:311`), matching the mockup's title → cost → buttons order.

**Rejected:** a scratchpad-specific slot or `variant` discriminator — it puts a surface name into a shared component's type, the opposite of how the existing overrides are written, and a `variant` would fork the pane's layout, which the doc at `SidePane.tsx:33-56` argues against.

**The pane must not compute `canPromote`/`canClear`.** Those derive from the Scratchpad store (`ScratchpadWorkspace.tsx:199-209`, `:337-348`); pushing them into `SidePane` would make a shared component read a store it does not otherwise touch.

### 11. Read paths — what stays hidden, and the two leaks

Sidebar isolation is **safe**: `tenant_filter.rs:112-121` is pure id membership (`HashSet::contains`), cardinality-blind, so one row and five filter identically. A marked Scratchpad session stays out of the sidebar, Archived, Settings → Detached, and the Landing-Session choice.

Two leaks, both pre-existing and both made permanent:

1. **`space_index` leaks Scratchpad titles.** `mail/space_index/mod.rs:104,108` calls `list_sessions(false)` and `session_recency()` **raw — no `TenantFilter`**. A Scratchpad row is `is_subagent = 0`, `archived = 0`, so it is returned; the naming pass does title Scratchpad sessions. Up to 5 per Space. Those titles reach `list_spaces_context` host tools (`specs.rs:404-407`) — **which a Scratchpad session has itself** (`agent/session/scratchpad.rs:31`), as do Mail and Chat. Today the leak lasts one boot; after the change it is permanent and cumulative, and model-facing.
2. **Fail-open on read error.** Both filter call sites use `.unwrap_or_default()` (`mod.rs:1831`, `history.rs:433`). A transient DB read error yields an **empty** hidden set, and `apply_tenant_exclusions*` short-circuits on an empty filter (`tenant_filter.rs:109-111`, `:175-177`) — so **every** Scratchpad session becomes visible. Today it leaks at most one boot's sessions; after the change it leaks every one ever created.

---

## Evidence and credibility

| Claim class | Instrument | Credibility |
|---|---|---|
| Desktop-tree behaviour | static reads at `5bd855d3`, cited `repo:path:line` | source code — highest |
| Engine behaviour | the pinned crates.io source `~/.cargo/registry/src/…/fulcrum-harness-0.12.1/src/`, cited `FH/…` | source code — highest. **Cite the pin, never the sibling checkout**: per `AGENTS.md`, `/home/daniel/Coding/Fulcrum/fulcrum` is not what the build consumes |
| Live DB figures | read-only `mode=ro&immutable=1` on `~/.local/share/archimedes/fulcrum.db` | measured, but **the app was running** — see the caveat |
| Field precedent | official docs first, then vendor forums marked `[blog]` | official docs > forum staff replies |

**Measured DB state** (last checkpointed, `immutable=1`): `sessions` 3,975 · `messages` 174,919 · `native_messages` 140,795 · `spaces` 7 · `task_assistant_sessions` 3 · `chat_sessions` 7 · **`scratchpad_sessions` 0**. File 1.11 GiB + a 1.0 GiB WAL; `freelist_count` 7 (~9,000× below the 256 MiB VACUUM threshold); `user_version = 1`, i.e. the subagent sweep has run on this file.

**One apparent contradiction with the card, resolved in the card's favour.** The card states the live DB holds **1** Scratchpad session (`arch_ed55bab7-…`); this report's read found **0**. The two agree: `immutable=1` reads the base file and **ignores the 1 GiB WAL**, so a row written after the last checkpoint is invisible to it. The card's figure is the more recent one and this report does not refute it — it only means **no figure here is a clean measurement**. Do not quote either number as settled; re-read with the app stopped if it matters.

Beyond that caveat: **the Scratchpad population is effectively unmeasured either way**, so every growth figure in this report is a projection from the shape of the code, not a measurement. `docs/decisions/0118-…` is the model for stating such a figure.

---

## Unresolved contradictions

**None between sources.** Two apparent disagreements resolved cleanly:

- The card said reading (b) meant a mislabelled title; §3 refutes it with four independent proofs. **The card is wrong; the code is right.**
- Two angles independently reached `rewind.rs` for different reasons. Both are correct — it is the closest analogue for *discipline* (flush before the re-read, never re-attach over a live Worker) and the wrong template for *purity* (§2).

---

## Gaps — the handoff

### Settled by evidence; no decision needed

- Reading (b) is refuted; the title half of the mockup is already satisfied.
- The cost row needs zero work (§6).
- The engine drops `system_prompt` on a resume (§2) — this is a fact, not a risk.
- No retention verb ever touched a Scratchpad session (§4).
- "Clear" is the field's non-destructive verb; "Save Session" is precedent-backed (§5).
- The recommended seam is `headerActions?: ReactNode` (§10).
- `docs/` owes a NEW ADR and a NEW `CONTEXT.md` entry — there is nothing to amend (§8).
- **ADR number `0138` is free.** `ls docs/decisions/ | grep -oE '^[0-9]{4}' | sort | uniq -d` prints `0086`, `0121`, `0131`; `0138` is absent from the directory and is not a new duplicate. Recommended title, carrying both decisions because the second is the one a reader will assume the opposite of: `0138-a-scratchpad-session-survives-a-restart-and-the-scratchpad-stays-out-of-the-session-list.md`.

### Needs an operator decision — in this order

1. **The seq-0 prompt fork (§2).** Gates everything. **Next step: verify `ChatMessage`'s serialized shape for a `System` row** and whether a DB seq-0 rewrite actually reaches the model. ~20 minutes. If cheap → option (ii), one repo. If not → this is a two-PR change (engine + desktop) and the plan must say so.
2. **Clear's name and semantics (§5).** Keep "Clear" and let the `aria-label` carry the object; rename to Discard/Delete; or make it non-destructive (which needs a third control for actual deletion, or none).
3. **The growth bound (§4).** A 30-day age sweep, a per-Space cap (which needs the missing `space_path` index — `scratchpad_sessions` has none, while both sibling tenant tables carry one), or defer to a follow-up card. Note the boot-path tension and that a count cap is a *preference*, so it wants a `settings.json` key rather than a `const`.
4. **Scope.** This is: Rust re-attach + a per-Space accessor + a resume guard + `skip_upsert_space` on the resume + a flush-before-re-read + frontend `resumedHistory` + a merge + two `vi.mock` factories + the prompt rewrite + ~25 test pins + an ADR + a glossary entry. **It may want splitting** — the persistence half and the UI half are separable, and the UI half is the half with no engine dependency.

### Not this feature, but they belong on the board

- **`0131` is a THIRD undocumented ADR duplicate pair.** `AGENTS.md:318-319` and `docs/agents/repo-gotchas.md:550-567` both say the expected `uniq -d` output is only `0086` and `0121`. Both `0131` files (`0131-draft-only-agent-mail-host-tools.md`, `0131-the-accent-is-not-a-text-colour.md`) are tracked on `main`. Needs a docs correction.
- **The `space_index` leak (§11)** — Scratchpad titles reachable by Mail/Chat models through `list_spaces_context`, unfiltered.
- **The fail-open hidden-set read (§11)** — a transient DB error makes every persisted Scratchpad session visible.
- **The skipped subagent prune (§4)** — every Clear orphans a Scratchpad session's children; the 24h sweep only saves it while the boot purge exists.
- **`docs/` has zero coverage of the Scratchpad** — a surface whose system prompt instructs the model about its own persistence shipped with no durable sentence anywhere in the repo.

### What a planning session should do first

Start with decision 1's 20-minute verification — it is the only unknown that can change the shape of the whole change. Then decide whether the UI half ships separately, because it carries no engine dependency and unblocks the operator's three original asks (rename, remove the header, move the buttons) on its own.

## Method caveat

Every Rust and TypeScript claim in this report is a **static read** at `5bd855d3`. No `cargo test`, no `pnpm test`, no build was run: this worktree has no `node_modules`, and the two test pins named as blockers (`the_schema_marker_is_the_first_version` at `agent/retention/tests/mod.rs:92-98`, `each_cluster_schema_omits_exactly_one_gated_column` at `storage/db/tests/open.rs:1028`) are named from their source text, not from a red run. Per `AGENTS.md`'s own standard — "a mutation that still compiles and changes what something returns tests behaviour" — that bar is unmet here, and the implementer must re-verify the churn list empirically rather than trusting §9's counts.