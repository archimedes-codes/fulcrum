---
status: retired
last-verified: 2026-12-01
verified-by: design dialogue with the owner + local code grounding at this HEAD (no web research); every
  claim below cites a file path or a measurement run in this sitting. Amended 2026-12-01 after
  implementation — the four owner answers and the corrections are dated in place below and the paths and
  test names the design carried were re-run against the tree rather than copied forward
task: tsk_22bf5762-192e-47e9-879f-99b5174ef00c
---

# Task Archiving — approved design

> ## What changed since this reading
>
> No `stages` table and no `tasks` table exist — `Db::open` creates `sessions`, `messages`, `native_messages`, `search_provider_keys` and `scratchpad_sessions`, and nothing else. The design was approved; the system it designed for is gone.


**Dated point-in-time record:** the six revs this design cites below — each named as the commit that closed, corrected or pinned something — are dated coordinates, not anchors, and none is reachable from `main` (this repo's squash-merge orphans per-issue commits); four of the six are held by no ref at all in this clone. The durable record is the behaviour: re-derive each claim from the paths, symbols and test names the prose carries rather than from a commit a fresh clone does not hold.

The WHAT and WHY for archiving a **Task** off the **Task board**, and with it every **Session** linked to
that Task. This is not a plan: the numbered, TDD-stepped breakdown is `specify`'s work in a session started
from the card, and it starts from this file.

## The ask, in the owner's words

> I want the ability to archive a task, like a new kind of thing on the workflow, that you can join to that
> acts as an archive … we have the done col, but i kind of want to archive stuff thats done from the done
> col, this also includes automatically archiving all sessions attatched to that task.

Sharpened in dialogue to three decisions:

1. **The archive is a column**, not a new kind of thing — "an Archive Stage you drag to, and every Stage is
   already a column, so nothing new is built", made condensed by default and click-to-expand.
2. **Archived Tasks stay reachable by the existing tools** — "archived tasks can also be found by the
   existing tools, they are just archived".
3. **It is automatic** — "a card reaching the Done column archives itself (and its Sessions)", on the
   **Auto-chain** mechanism rather than a new one.

## Terminology (settled)

**Archive stage** — the **Stage** whose slug is `archive`. A fixture column of every Space's board: seeded,
connected by an ordinary **Stage transition**, and not deletable. It is an ordinary row of `stages` and is
configured by the **workflow settings panel** like any other column.

**Archived task** — a **Task** whose `stage_slug` is the **Archive stage**'s slug. A **view** property in the
same sense as **Archived session**: the card is off the working part of the board, and nothing about the
Task itself has changed. It is openable, editable, has its **Task artifact**s, and can be dragged back out.

**Archive cascade** — the act of archiving every **Session** linked to a Task as it arrives in the **Archive
stage**: set `sessions.archived`, then close the live ones. The same two effects, in the same order, that
archiving one Session by hand already produces (ADR 0016).

All three are now in `CONTEXT.md`, added in this change alongside the amendment to **Detached task** and the
qualifier on **Stage**.

Two pre-existing terms this design deliberately does **not** reuse, and why:

- **`archived`** already names the Session flag. This design reuses the *flag* (that is the cascade) but not
  the *mechanism* — a Task's archived-ness is a Stage value, not a new column.
- **`Detached task`** (CONTEXT.md) carries `_Avoid_: archived task (nothing archived anything)`. That clause
  becomes false on the day this ships and **must be amended**, not left (see *Docs that become false*).

## Findings that shaped the design

These are the constraints the design had to satisfy; each was read in the tree, not assumed.

**F1 — The column already exists as a capability.** `AddStageField` → `Db::create_stage` derives the slug
from the label, and `NodeDestinations` draws edges. Typing "Archive" in the **Workflows editor** today
produces a real column with slug `archive` and a `done → archive` edge. Nothing is needed to *have* it.

**F2 — "The existing tools still find them" is free under a column and expensive under a flag.**
`list_board` / `get_task` / `edit_task` / `move_task` / `get_artifact` address a card by `tsk_…` and filter
only on `space_path`. A `stage_slug` value therefore needs **zero** changes to any of them. A new
`tasks.archived` column would have to be threaded through `get_board`, `list_tasks`, `list_board`,
`create_task`'s stage validation, and every tool's `details` shape, and then filtered in each.

**F3 — The Auto-chain always starts a Session in the destination, and never fires on a hand-drag.**
`store/workflowChain.ts::finishLink` calls `settle.launch(next)`, which moves the card **and** starts a
Session in the destination column. So a plain `done --auto--> archive` would make the Archive generate
Sessions. Separately, `advise.rs` arm 1 refuses unless `sessions.ready == 1`, i.e. unless the Session called
`mark_done` — so a card dragged to Done by hand never advances. Both had to be designed around (see *The
cascade*).

**F4 — The model cannot move a card into the Archive, and that removes the hardest plumbing.**
`Db::move_task` with `MoveAuthor::Model` refuses any **forward-reachable** destination
(`edges::forward_reachable`, D7/D8: forward moves belong to the Auto-chain). The Archive is downstream of
`done` by construction, so the model's door is already closed. This matters because that door —
`agent/host_tools::run(db, origin, is_subagent, tool, params)` — holds **only** an `Arc<Db>` and no
`SessionManager`, so it could not perform the cascade anyway. It does not need to be able to.
_(**Corrected 2026-11-28 — the mechanism this finding names is false; its conclusion survives.**
`a958b8d1` closed this door DIRECTLY: `Db::move_task`'s `MoveAuthor::Model` arm tests
`is_archive_slug(to_stage)` before the reachability walk and answers `BoardError::ArchiveMoveRefused`.
It is SECOND in that chain and not first: the `board_strict` gate above the `match` on the author
reads the card's own row and may answer `StrictMoveRefused` ahead of it on a strict Space, and that
refusal refuses too, so nothing lands either way. So "refuses any **forward-reachable** destination"
is not the gate that shuts the model out, and "The Archive is downstream of `done` by
construction" is false outright: nothing in the schema orders the Archive after anything, it merely
*starts* at `MAX(sort_order) + 1` at the insert that seeds it, `reorder_stages` writes any
`sort_order` it is handed with no Archive check, and `forward_reachable`'s `sort_order + 1` fallback
never applies over a configured `next_slugs` — so a board whose owner never named the Archive, a
`sort_order` hole left by a deleted column, or a board dragged with the Archive first each left it
unreachable and let the model's write land. **What survives is the second half — the half the design
was actually built on:** `agent/host_tools::run(db, origin, is_subagent, tool, params)` holds **only**
an `Arc<Db>` and no `SessionManager`, so that door could not perform the cascade anyway. The door is
closed because the act cannot be performed there, not because the graph happens to point away from
the Archive. The same claim was corrected in two places beside this one: `e1238bfe` amended
`CONTEXT.md`'s **Archive cascade** entry (and recorded that ADR 0124 never made the claim) and
`700616ad` fixed `commands/tasks/archive_cascade.rs`'s header; ADR 0124's amendment carries the
mechanism now. **The date is measured, not inherited:** `git log -1 --date=short --format=%ad` at this
HEAD prints **2026-11-28**, and every commit on this branch after this doc's own `a7ff9c8d`
(2026-11-27) carries that date — while the neighbouring amendments in `docs/decisions/` are dated
**2026-12-01**, so this note deliberately disagrees with them rather than copying them. The refusal
sentence, re-measured at this HEAD: `grep -rn "only a person may move a card into the Archive"
src-tauri/src` → **3** lines (the `#[error(...)]` in `storage/db/mod.rs`, the re-spelled copy in
`agent/board_error_map.rs`, and the pin in `storage/db/tests/archive.rs`).)_

**F5 — The storage layer must return a fact, never perform the act.** `db/advise.rs` records it as measured,
not stylistic: "`storage` never names `crate::agent`" (`grep -rn "crate::agent" src-tauri/src/storage/` → one
hit, a comment). The existing `on_enter` / `compact` boost is the precedent: `Db::move_task` returns
`{ on_enter }` and `commands/tasks.rs` fires the boost. The archive cascade follows the same shape.

**F6 — A STORED generated column cannot be added to an existing table.** Tested at this HEAD:
`ALTER TABLE tasks ADD COLUMN archived INTEGER GENERATED ALWAYS AS (stage_slug='archive') STORED` →
`Error: cannot add a STORED column`. So the truly un-driftable mirror is unavailable on upgrade, and a
generated column is only reachable via a table rebuild — which this repo does exactly once, for a foreign-key
fix, inside an `unchecked_transaction`.

**F7 — A trigger-backed mirror works, but the repo has no trigger precedent.** Tested at this HEAD: an
`AFTER UPDATE OF stage_slug` trigger keeping `archived` in step answered `1` on move-in and `0` on move-out.
But `grep -c TRIGGER src-tauri/src/storage/db/mod.rs` → **0**, and all **22** `gate()` migrations are column
adds. A trigger would be a new mechanism plus a backfill plus schema-pin tests meeting a `sqlite_master` row
type they have never read.

**F8 — `tasks.stage_slug` has exactly three writers.** `create_task`'s INSERT, `move_task`'s UPDATE (all
doors funnel through this one statement), and `delete_stage`'s bulk relocation. The third is a single
`UPDATE … WHERE stage_slug = ?2` that **deliberately** is not a per-card `move_task` — its own comment calls
the per-card version "the five-compactions bug".

**F9 — `archived task` is a currently-banned term.** CONTEXT.md's **Detached task** entry lists it under
`_Avoid_` with the reason "nothing archived anything".

## The design

### 1. The Archive is a fixture Stage

A row in `stages` like any other: `slug = 'archive'`, `label = 'Archive'`, no `on_enter_skill`, `auto = 0`,
`on_enter = 'none'`. It is drawn as an ordinary node in the **Workflows editor** and connected with an
ordinary **Stage transition**.

- **Seeded for new Spaces** by a 6th `DEFAULT_STAGES` entry. _(Wrong as shipped — it is NOT a tuple entry;
  see correction 9 below.)_
- **Inserted into existing Spaces** by an insert-if-missing in `seed_default_stages` that runs **outside**
  the existing `count > 0` early return. This is why no migration is needed: a row seed needs no `ALTER` to
  ride, no marker column, and no once-only flag — `stages` is keyed `(space_path, slug)`, so the insert is
  naturally idempotent and a Space that already made its own Archive is left alone.
- **Not deletable.** `delete_stage` refuses the Archive slug by name. This is forced, not stylistic: because
  the seed re-inserts on every board read, a permitted delete would silently revive the column on the next
  read. A column you cannot delete is honest; one that returns after you delete it is not.
- **Renamable.** `rename_stage` writes `label` only and the slug is frozen (existing behaviour), so a Space
  that calls it "Graveyard" still keys on `archive`.

**The reversal this records.** CONTEXT.md's **Stage** entry says "nothing may key off a slug as though it
were a constant", and `backlog`/`research`/`approved`/`doing`/`done` are named there as only a seed. This
design makes one slug load-bearing. **ADR 0124**
(`docs/decisions/0124-the-archive-stage-is-the-one-stage-a-slug-may-name-and-an-archived-task-is-a-column-value.md`)
records the exception and states why the danger the rule guards against — a rename orphaning cards — does not
apply, because a rename cannot change a slug. Written in this change. The slug is a single Rust `const` plus a
single TS mirror, pinned by a test that asserts the two agree; it is not sprinkled through the codebase.

Rejected: a `stages.archives` boolean flag (a new column through `gate()`, and the archive becomes something
you switch on rather than something you build on the canvas — the owner explicitly chose the column); a 4th
`on_enter` value (zero migration, but `on_enter` means "what boost runs on entry" and `fresh` sitting in it
is already inert per `docs/features/task-board-known-gaps.md` §3 — a 4th value makes that field three
unrelated things).

### 2. Archived-ness is derived in the read, not stored

`TASK_COLUMNS` gains an 11th entry, `(stage_slug = 'archive') AS archived`, **appended last** so no
positional index in any of the three writers moves — the same convention `next_outcomes` and `ready` each
followed for the same reason. `TaskRow` gains `archived: bool`; `TASK_ROW_FIELDS` and its
`const _: [(); TASK_COLUMNS.len()] = [(); TASK_ROW_FIELDS]` arity tie move with it.

Drift is structurally impossible: there is no second copy of the fact to keep honest. This is the property
that killed the stored mirror (F6/F7) and it is the reason the design is cheaper than the flag it replaced.

Two accepted limits, stated so nobody rediscovers them as bugs:

- The derived value cannot be indexed, so it cannot be filtered efficiently in a `WHERE`. At board scale
  (a Space's cards, one `get_board` read) this costs nothing; if a Space ever holds enough archived cards to
  care, the fix at that point is the table rebuild F6 names, and it will be a measured decision rather than
  a pre-paid one.
- `archived` is a value the database computes, not a column a person sees in a `.dump`.

**Bulk relocation cascades too.** `delete_stage` moving a column's cards into the Archive archives their
Sessions in the same act, so no card can sit in the Archive with live Sessions attached. The owner chose this
over the alternative that matches the existing `on_enter` rule (which deliberately does *not* fire per card
during a relocation), on the grounds that the invariant "nothing in the Archive is still running" is worth
more than the symmetry.

### 3. The cascade

`Db::move_task`'s `MoveOutcome` gains `archives: bool` — a **fact**, never an act (F5). Two doors act on it,
and both are Tauri commands that can hold a `SessionManager`:

| Door | Today | Change |
|---|---|---|
| `commands/tasks.rs::move_task` — a person's drag **and** the Auto-chain (which moves via `moveTaskVerb` → this command) | already holds `State<Arc<SessionManager>>` for `compact_linked_session` | one more arm beside the `compact` one |
| `commands/tasks.rs::delete_stage` — bulk relocation into Archive | `State<Arc<Db>>` only | gains `State<Arc<SessionManager>>` and cascades per relocated card |
| `agent/host_tools` `move_task` — the model | `Arc<Db>` only | **no change** — F4 means it cannot receive an archive move |

The act is ADR 0016's existing order, per linked Session: **set `sessions.archived`, then close the live
ones** (reaping the **Worker process**). Transcripts stay, every Session remains openable and resumable, and
the flag is sticky — exactly what archiving one Session by hand does today. Un-archiving a Task does **not**
un-archive its Sessions: the flag is per-Session and sticky by the same ADR 0016 rule, and silently reversing
a person's Session state as a side effect of a drag is a wider blast radius than the drag owns. (A person
un-archives Sessions from the sidebar's Archived section, which is where that control already lives.)

**The Auto-chain must not launch a Session in the Archive.** `advise.rs` gains one field on `AdvanceAdvice`
meaning *"this destination starts nothing"*, derived in Rust from the destination row, and
`workflowChain.ts::finishLink` moves the card without calling `launch` when it is set. Deriving the same
answer in TypeScript by comparing a slug would put a second authority beside the one the whole `advise.rs`
refactor exists to be the only one — that refactor's own header records what the second authority cost
(`workflow_runs` held **0 rows** against 456 Sessions in a week).

A chain that arrives in the Archive **ends there**: the Archive is not `auto`, so `chainEndsHere` is already
true and the run closes `manual` with no change to the bound logic in ADR 0119.

### 4. The board renders it condensed

`get_board` returns the Archive column **exactly as it returns any other** — no read-side filtering, which is
what preserves F2. `TaskColumn` gains a condensed arm: a narrow collapsed strip carrying the label, the card
count, and an expand control, in place of the `w-72` column and its cards.

- **Collapsed by default, click to expand.** Expand state is component `useState` and is **not** persisted —
  the choice `ArchivedSection.tsx` already makes for sessions (`grep -rn "persist(" src/store/*.ts` → 0).
- **A collapsed column still accepts a drop.** A drop on the collapsed strip expands the column and lands the
  card there, which is what makes *un-archiving by dragging a card out* possible. The three nested drag
  surfaces (`columnProps` on the column, `dragProps` on the card, the reorder hook on the slot) are unchanged
  in shape: the column keeps `columnProps` and `STAGE_COLUMN_ATTRIBUTE` when collapsed, so the drop target
  still exists and `useDragCard` still sees it. The reorder hook's `ids` slice is the one thing a collapsed
  column must not hand a stale copy of.
- `create_task` with no explicit slug files the card at `ORDER BY sort_order ASC, slug ASC LIMIT 1`, so a new
  card still lands in `backlog`; appending the Archive at the bottom cannot regress that.

### 5. Tools, canvas, and the rest of the surface

- **`list_board`** returns archived cards as it does today (F2 is the feature, not a gap) and each row gains
  the derived `archived` bool, so a model reading the board can tell an archived card from a live one.
- **No new verb.** Un-archiving is `move_task` out of the Archive, which a person does by dragging; the model
  cannot do it (F4) and is not given a route.
- **Workflows editor**: the Archive node is present and undeletable, so `NodeSettingsBody`'s delete block
  refuses it by name with a sentence saying why, beside the existing `LastStage` and `StageReferenced`
  refusals.
- **`TaskDetailDialog`** needs no new state: the destination buttons come from the transition graph, so a
  `done → archive` edge already produces the button.

## File-size and test-count constraints on the implementer

`scripts/check-file-size.sh` is a **ratchet**: a baselined file may not gain even one code line, and
`src/store/tasks.ts` is baselined at **710**. Measured at this HEAD (the `grep -vcE` classifier):

| File | Code lines | Status |
|---|---|---|
| `src-tauri/src/storage/db/mod.rs` | 692 | under the 800 gate, close to it — the seed change lands here |
| `src-tauri/src/commands/tasks.rs` | 662 | under; the cascade arms land here |
| `src-tauri/src/storage/db/rows.rs` | 290 | under |
| `src-tauri/src/storage/db/stages.rs` | 321 | under |
| `src/components/TasksBoard.tsx` | 301 | under |
| `src/store/tasks.ts` | **710** | **baselined — must not grow** |

So the move/cascade work stays in `taskMove.ts` (91) or a new sibling, not in `tasks.ts`. `AGENTS.md`: the
default move is to extract.

Test counts are compiler-derived or wrong (`AGENTS.md`). `DEFAULT_STAGES` is a fixed-size
`[(&str, &str, Option<&str>); 5]` and pins name the five columns. The sites, read from the tree (and note
ADR 0107's own prose cites a test name that does not exist — use these):
`get_board_seeds_the_five_default_stages_once` (`storage/db/tests/board.rs`),
`fresh_database_gets_every_gated_column_from_schema_and_seeds_five`
(`storage/db/tests/stage_lifecycle.rs`), and two prose `.expect("get_board seeds the five stages")`
messages in `tests/worker_e2e.rs`. Enumerate with `cargo test -- --list` and prove **loss = 0** — never
assert a total.
_(This paragraph is the planning-time reading and it aged twice over. Both `fn` names above were
RENAMED by the implementation — see item 5 below. And the two `.expect("get_board seeds the five
stages")` messages were correctly located at planning time: `git grep -c "get_board seeds the five
stages" 5bcdc3d4` prints **2** in `tests/worker_e2e.rs` plus one each in
`agent/host_tools/tests/{verbs,shape}.rs`. Task 1 (`3c0f59ed`) DELETED the two in `worker_e2e.rs` —
`grep -rn "seeds the five stages" src-tauri/tests` now prints **0** lines — while the two in
`host_tools/tests/` survive and still carry the phrase, which now names a five-column seed against a
six-column board. Those two are the live stale ones._
_(**Corrected 2026-11-28 — and that last sentence is now the stale part of this correction.** The two
`host_tools/tests/` strings are fixed: `a958b8d1` reworded both to `.expect("get_board seeds the six
stages")`, alongside three siblings that carried the same wrong count (`commands/tasks/tests/board.rs`
×2, `storage/db/tests/board.rs`) and `auto_guards.rs`'s "the shipped board has five columns". Re-measure
rather than trusting either reading: `grep -rn "seeds the five stages" src-tauri` exits **1** at this HEAD
with no output at all — the phrase is gone from the Rust tree, not merely relocated. It survives in exactly
two documents, both of which are records rather than claims about the tree: this parenthetical, and ADR 0124's
Consequences bullet. The `src-tauri/tests` figure in the sentence above was already **0** when it was written
and is **0** now, so that half of the reading aged well; what did not survive is "Those two are the live stale
ones", which was true between `3c0f59ed` and `a958b8d1` — both dated 2026-11-28, so the window that sentence
described is measured in commits and not in days._

## Docs this change makes false, and their status

1. **`CONTEXT.md` → Detached task** — `_Avoid_: archived task (nothing archived anything)` (F9).
   **AMENDED in this change**: the ban is withdrawn, and the entry now states how an Archived Task differs
   from a Detached one (they are orthogonal — an archived Task of a closed Space is both).
2. **`CONTEXT.md` → Stage** — "nothing may key off a slug as though it were a constant". **QUALIFIED in this
   change**: one named exception, `archive`, pointing at ADR 0124, with a note that a second fixture is a new
   ADR. (The seed list becoming six is a code change this design specifies, not a doc change.)
   **Corrected 2026-12-01: that parenthetical was wrong.** The **Stage** entry also ENUMERATES the seed — it
   named five slugs — so the roster moving to six made the glossary itself false and the list had to be
   amended too. A doc that lists the data is a doc about the data.
3. **`docs/features/task-board-known-gaps.md` §1** — the "there is no delete verb for tasks" evidence stands,
   and becomes MORE load-bearing: archiving is the only way off a board. The file's board-command count and
   table-set framing shift with the new column and seed. **Still to do — implementation.**
   **DONE 2026-12-01** — and the count had moved independently of this change (it reads **27**, re-measured by
   `grep -c '#\[tauri::command\]' src-tauri/src/commands/tasks.rs`, the BRACKETED needle, because the
   unbracketed one counts a prose spelling of itself). §1's two dead `db.rs`-era paths, §3's stale
   `StageEditor` reference, and **§5's third amendment** (the reversal this change causes) are all in. §1's
   evidence itself needed no change — no delete verb for tasks shipped — only its two cited paths.
4. **ADR 0124** — **WRITTEN in this change**:
   `docs/decisions/0124-the-archive-stage-is-the-one-stage-a-slug-may-name-and-an-archived-task-is-a-column-value.md`.
   Number verified against the directory: `ls docs/decisions/ | grep -oE '^[0-9]{4}' | sort | uniq -d` returns
   `0086` alone (the pre-existing duplicate), and `0124` is absent. It amends ADR 0107's "the seed is five".
5. **CONTEXT.md terms** — **ADDED in this change**: **Archive stage**, **Archived task**, **Archive cascade**,
   each with an `_Avoid_` list, all three marked *Specced, NOT built* following the **Handoff** entry's
   precedent for an approved-but-unshipped term.
   **Updated 2026-12-01**: all three SHIP on this branch, so the *Specced … NOT built* marker is dropped from
   each — that marker was the only part of the three entries that aged. The **Handoff** entry keeps its own
   marker, because it is still unbuilt.

## Open questions for `specify`

_(Answered — see **The answers** below. This list is kept as written, because it is the record of what
was genuinely open at design time; every one of the five now has a decision against it.)_

- **Does the seeded Archive column arrive connected or unconnected?** Seeding `done → archive` makes existing
  Spaces archive automatically the moment they upgrade, which changes a board's behaviour under a person who
  asked for nothing. Seeding the column alone means the person draws the edge. The design above assumes
  **unconnected**, and this is the highest-value thing to confirm before planning.
- **`MoveOutcome.archives` or a wider `on_enter`-shaped fact?** One boolean is the smallest thing that works;
  if the implementer expects more destination-driven acts, say so before the wire shape is frozen by
  `host_tools/tests/shape.rs`.
- **The collapsed column's reorder slice.** The exact rule for what `useDragReorder`'s `ids` holds while
  collapsed — the design says "must not be stale", the mechanism is a planning decision.
- **Whether `list_board` should offer an `include_archived` argument.** The owner's stated intent is that
  archived cards stay findable by the existing tools, so the default is "always included"; if that turns out
  to flood a model's board read, the filter is the escape hatch and it is a wire change.
- **Does the cascade reach Subagent sessions?** `task_sessions` links only the launched Session, and
  `get_board`'s link read notes that no linked Session is a subagent today. Whether archiving a parent should
  flag its children is a scope decision this design does **not** make.

## The answers (2026-12-01)

ADR 0124 handed the five open questions above to the implementation session. The mapping is NOT 1:1 and
should be read as it is: **three** of the five were answered by the owner (the connected/unconnected
question, the `include_archived` question, and the subagent-reach question), the owner decided a **fourth
thing that was not on the list at all** (the originating Session gets closed), and the remaining TWO of
the five — the `MoveOutcome` wire shape and the collapsed column's reorder slice — are mechanism decisions
rather than scope calls, so they are recorded below with what actually shipped rather than as owner
decisions. Nothing below is inferred from silence: the four owner answers are marked as the owner's.

**1. The seeded Archive column arrives UNCONNECTED — the design's assumption is now the decision.**
No `done → archive` edge is seeded. Seeding it would make every existing Space archive automatically on
upgrade, changing a board's behaviour under someone who asked for nothing. The person draws the edge. This
is what ADR 0124's Consequence meant by "`specify` should confirm it, not inherit it silently" — that
question is now answered, and the seed ships `next_slugs` NULL exactly as the five defaults ship it (ADR 0099's
deliberately-unbackfilled graph), so an upgrade connects nothing.

**2. The cascade reaches only the Sessions DIRECTLY linked to the card.** Not a parent's child / subagent
Sessions. The reason is mechanical rather than a judgement about blast radius: `task_sessions` is written
only by `start_task_session`, and that verb never creates a subagent — so the children are not in the set
the cascade reads. Archiving a parent flags and closes what the card owns, and the children are left alone.

**3. The originating Session is closed too.** If a card auto-advances into the Archive, the cascade closes
the Session that called `mark_done`. The reasoning is the owner's: the task is done, so its Session should
end. It is safe because `mark_done` has already been answered by the time the chain moves the card — the
Session is not mid-request when it is closed, it has already got its reply.

**4. No `include_archived` argument.** Archived cards stay in `list_board` unfiltered and every row carries
the derived `archived` bool. This is F2 taken to its conclusion — the filter was the escape hatch, and it
was declined. Un-archiving is a person dragging the card out of the column, and the model is deliberately
given **no route** to do it: `move_task` with `MoveAuthor::Model` refuses any forward-reachable destination
(F4), so the Archive is unreachable in both directions for a model.

**5. The wire shape question — what shipped, since this was the one the design left to the implementer.**
`MoveOutcome` grew a second **independent** boolean, `archives`, beside `on_enter`; it did not widen
`on_enter` into an `on_enter`-shaped act, for the reason the rejected-option reasoning already gave (that
field means "what boost runs on entry" and `fresh` already sits in it inert). The two facts are read
independently, because a column can legitimately be `auto`, named `archive`, and carry a boost — all three
fire. The "starts nothing" fact landed on the OTHER type, `AdvanceAdvice.starts_nothing`, mirrored to
`startsNothing` on the TS wire and required rather than optional. So the answer to "one boolean or a wider
fact" was **two booleans on two different types**, because the two doors ask different questions: "did this
move archive the card" (the person's drag, the relocation) and "will arriving there start anything" (the chain).

**6. The reorder slice — the mechanism the design left to planning.** The rule is **the slice is always the
truth; the arm only changes what renders.** `useDragReorder` and the expand `useState` sit ABOVE the
condensed branch in `tasks/TaskColumn.tsx` and run unconditionally, so `ids` keeps reading the full
`column.tasks` in both arms. A collapsed arm that handed the hook the rendered (empty) slice would answer a
reorder from a list that is not the column, and `reorderTasks` writes the slice INDEX as each card's stored
`sort_order` — a short list would renumber cards nobody dragged. Pinned behaviourally: expand, drag one
archived card onto its sibling, the whole slice comes back.

## Corrections to this document (2026-12-01)

Verified against the tree during planning, not during the design sitting. None of these changes a
conclusion above — F1–F9, the two rejected storage spellings, and the cascade's shape all stand. They are
paths and counts that were wrong in the design, and they are recorded here because this file is the entry
point a future reader starts from.

1. **`DEFAULT_STAGES` and `seed_default_stages` are in `storage/db/stages.rs`, not `db/mod.rs`.** `mod.rs`
   holds `Db::open`, `gate`, `SCHEMA` and `BoardError`; the `From<BoardError>` matches are split across two
   files — `HostToolError` in `db/mod.rs`, `TasksError` in `agent/board_error_map.rs`.
2. **The row/wire types are in `storage/db/rows.rs`, not `db/tasks.rs`:** `TASK_COLUMNS`, `TaskRow`,
   `TASK_ROW_FIELDS`, the arity tie (`const _: [(); TASK_COLUMNS.len()] = [(); TASK_ROW_FIELDS]`),
   `task_row_from`, `MoveOutcome`, `AdvanceAdvice`, `BoardRow`, `TaskDetail`, `MoveToolOutcome`,
   `TaskCardView`.
3. **`src/components/StageEditor.tsx` does not exist** — deleted by `5d3bba91` (ADR 0120). The stage-field
   owner is `src/components/workflows/NodeSettingsBody.tsx`, rendered by `NodeSettingsPanel.tsx`, whose
   `error` line is the panel's ONLY error surface. §5's reference to the "workflow settings panel" is right;
   any sentence naming the dialog is not.
4. **`agent/host_tools.rs` does not exist** — it is the directory `agent/host_tools/` (`mod.rs`, `specs.rs`,
   `exec/mod.rs`, `exec/board.rs`, `exec/session.rs`). F4's `run(db, origin, is_subagent, tool, params)` is
   reached through `mod.rs`; the board verbs are in `exec/board.rs`.
5. **There is no schema-pin test that reads `sqlite_master` for stages.** The stage-seed pins are
   `get_board_seeds_the_five_default_stages_once` and
   `fresh_database_gets_every_gated_column_from_schema_and_seeds_five` (both RENAMED by this change — the
   rename history is immediately below). The only `sqlite_master` readers in the tree are in
   `db/tests/workflow_runs.rs` and
   `db/tests/open.rs`, and they pin `workflow_runs` and `messages`, not `stages`. (The only other
   `sqlite_master` readers are two PRODUCTION ones in `db/mod.rs`, part of the `native_messages`
   rename-recovery, also not `stages`.) F7's claim that a trigger
   would meet "a `sqlite_master` row type they have never read" is therefore about a shape no test reads at
   all, which makes it STRONGER than stated, not weaker.
   **And the two pin names this document and ADR 0107 cite are dead now — by RENAME, and both were
   true when written.** `fresh_database_gets_the_three_new_columns_from_schema_and_seeds_five` (the
   name 0107 prints) and `get_board_seeds_the_five_default_stages_once` both existed at `c55f68cf`
   (2026-11-14), the commit that wrote 0107 — `git grep -c "fn <name>" c55f68cf -- src-tauri` prints
   **1** for each. `12854f94` (2026-11-24) renamed the first to
   `fresh_database_gets_every_gated_column_from_schema_and_seeds_five`, and this change renamed both
   to `get_board_seeds_the_five_default_stages_plus_the_archive` and
   `fresh_database_gets_every_gated_column_from_schema_and_seeds_six`.
   **DEVIATION from the planning text, measured:** the planning notes asserted that 0107's name "has
   never existed" and that `grep -rn "fresh_database_gets_the_three_new_columns" src-tauri/src` prints
   0 as proof of invention. The 0 is real but it proves only absence AT THIS HEAD, after two renames —
   the name is present in the tree 0107 was written against, which is what its prose was honestly
   citing. What genuinely never existed is ADR 0124's spelling of it,
   `…_from_a_schema_and_seeds_five` ("from **a** schema"), which appears nowhere in `src-tauri/`. The
   durable rule is unaffected and is the one `docs/agents/test-counts-and-splits.md` gives: cite a name
   to grep for (`grep -rn "fn get_board_seeds\|fn fresh_database_gets" src-tauri/src`), never a
   remembered string or a line number.
6. **`src/store/tasks.ts` is at 649 code lines, not 710.** 710 is its LEDGER CEILING
   (`scripts/file-size-baseline.txt`), not its size. Measured with the ratchet's own classifier,
   `grep -vcE '^[[:space:]]*(//|\*|/\*|$)' src/store/tasks.ts` → **649**. The constraint is unchanged — a
   baselined file may not gain even one code line — but the headroom is ~61 lines, not zero.
7. **`seed_default_stages` has exactly two callers:** `Db::get_board` (`db/board.rs`) and `Db::create_task`
   (`db/tasks.rs`). Putting the Archive insert inside it covers both, which is what §1's "no migration
   needed" claim rests on. (Re-check with `grep -rn "seed_default_stages(" src-tauri/src/` — a third caller
   would still be covered by the same insert, so this is about the argument's completeness, not its safety.)
8. **`stages` has `PRIMARY KEY (space_path, slug)`,** so the Archive seed is a naturally idempotent
   `INSERT OR IGNORE` — no once-only flag, no marker column, no `gate()` migration. This is the fact §1's
   bullet depends on, stated here because the design asserted the property without citing the key.

Two more the implementation surfaced, both MEASURED rather than reasoned, since neither is a path:

9. **The Archive is not a sixth `DEFAULT_STAGES` entry, and it must not become one.** `DEFAULT_STAGES` is
   still `[(&str, &str, Option<&str>); 5]`; a sibling `seed_archive_stage` inserts the sixth slug OUTSIDE
   the `count == 0` early return. A sixth tuple entry would be inserted only at ZERO rows, so every existing
   Space would keep living without the column — the exact failure ADR 0124 was written to prevent. The board
   a person sees is six columns; the tuple is five.
10. **`delete_stage`'s refusal of the Archive slug runs BEFORE its destination check** (Refusal 0, ahead of
    every other check), so a call that supplied a destination relocates nothing on its way to being refused.

