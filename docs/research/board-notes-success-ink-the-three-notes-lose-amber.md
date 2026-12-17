---
status: retired
last-verified: 2026-12-01
verified-by: three parallel `researcher` subagents over local source at `bfc34f98` (no web research);
  every load-bearing refutation re-verified by the author's own `sed`/`grep` read at the same HEAD.
  Two of the three dispatches returned nothing on first attempt and were retried. NO RUNNING APP —
  see Gaps. Every figure is read-from-source; `node_modules` is absent in this worktree, so no build
  and no test run was performed here.
task: tsk_12063d9b-37a3-47e4-a057-058c16189661
---

# The three board notes lose their amber: what a narrow fix actually touches, and the one claim on the card that is false

> ## What changed since this reading
>
> All three notes it measures lived in deleted components (`TasksBoard`, `TaskDetailDialog`, `tasks/TaskDetailProperties`). The contrast figures are still cited by `src/lib/palettes/*.ts` as the reason those tokens read what they read, so the PALETTE consequence survives even though the components do not.


**Dated point-in-time record:** the three revs this file cites — the branch HEAD its front-matter stamp names above (a merge commit, which squash-merge erases by construction, and which sits above the H1 so no prose marker can precede it), the commit that authored the durable rule this card cites as its authority, and the sibling commit whose own message is quoted below as primary evidence — are dated coordinates, not anchors, and none is reachable from `main` (this repo's squash-merge orphans per-issue commits; the rule itself reached `main` afterwards, under the squash of PR #233), so re-derive every claim below from the paths, symbols, line reads and contrast ratios the prose carries rather than from a commit a fresh clone does not hold.

## Executive Summary

Board card *"The three board notes are SUCCESS states — drop their `text-warning` (DECIDED, not
built)"* is mechanically accurate and its justification is not. The three sites, their roles, their
comments, and the prop-passing are all exactly as described. Three claims do not survive contact with
the tree, and one property of the change is neither on the card nor in the sibling audit and changes
what "done" means:

1. **The card's "TWO runtime sentences, not three" is false as a statement about runtime text.**
   `compact_linked_session` has an `Err(e) => Some(e.to_string())` arm
   (`src-tauri/src/commands/tasks.rs:823`) that surfaces raw `SessionError` Display strings through the
   same amber node — at least three further sentences, and those three are **transport failures**, not
   "there was nothing to compact". The card's premise (this sentence is a success with a caveat) is
   true of the `Ok(false)` arm and false of the `Err` arm.
2. **The owner's recorded rejection does not cover the strongest counter-argument.** The rejected
   comment (`src/components/TaskDetailDialog.test.tsx:608-611`) argues note-vs-**navigation**, not ink.
   `src/store/workflowChain.ts:669-684` independently classifies the same non-null `note` as
   **`launch_refused`**, "not a success for THIS step". That argument is in-tree and was never answered.
3. **The card's "the bell in four files" is wrong: three files**, and `TaskCard.test.tsx:1288` — a
   likely suspect — is the `waiting` `?`, not the bell.
4. **No test asserts the ink of any of the three notes.** The change turns **no test red and no test
   green**. `launch-note` appears in **zero** test files. The change is invisible to the suite in both
   directions, which is the sibling report's "no gate can see this class" finding reproduced exactly —
   and it means the honest completion includes a pin, which runs into finding 5.
5. **Adding that pin to `TasksBoard.test.tsx` has 2 code lines of headroom** — 998 measured against the
   1,000 test gate, **no ledger entry**, and the ratchet counts a JSX `{/* … */}` comment as code.
6. **The `docs/css-theme-tokens.md` "Decided, not yet built" bullet must be NARROWED, not deleted** —
   sibling card #59's change has not landed (`SubagentStatusIcon.tsx:10,26` still `text-warning` at HEAD).

**Sequencing, established before any of this:** the durable rule the card cites as its authority
(`docs/css-theme-tokens.md` § "A mark's ink is a claim") **does not exist on `main`**. It is commit
`10829a68` on `feature/ready-mark-siblings` = **open PR #233** (13 commits ahead of `main`, 0 behind).
This report was written against that branch at its tip `bfc34f98`, at the owner's direction, so the rule
is cited as fact — **but a fix branched from `main` has no such section to cite and must not assume one.**

## The settled question

*For the three Task-board notes the owner has decided are SUCCESS states, what does each actually
render, what is available to replace the amber, and what must a deliberately narrow fix not break?*
Depth: standard, three angles (the sites and their runtime sentences · the replacement-ink inventory ·
the blast radius). **The owner explicitly reserved the choice of replacement ink to themselves, so this
report inventories options with evidence and recommends none.**

## Provenance and base

| | |
|---|---|
| Worktree | `/home/daniel/Coding/Fulcrum/archimedes-board-notes-success-ink` |
| Branch | `feature/board-notes-success-ink`, fast-forwarded onto `feature/ready-mark-siblings` |
| HEAD | `bfc34f98` — **13 commits ahead of `main`, 0 behind** |
| Upstream | `feature/ready-mark-siblings` = **PR #233, OPEN** |
| `make clean` | ran in the primary worktree first; `cargo clean` reported **"Removed 0 files"** — `target/` and `dist/` were already absent |

The card's own claim *"Durable record: `docs/css-theme-tokens.md` § 'A mark's ink is a claim', the dated
'Decided, not yet built' bullet"* is **true of PR #233 and false of `main`**, verified by
`grep -rn "ink is a claim"` over `main` (empty) and `git show feature/ready-mark-siblings:docs/css-theme-tokens.md`
(section at `:93`). A second durable record also exists only on that branch:
`docs/research/ready-mark-siblings-attention-ink-on-states-that-are-not-attention.md`, whose finding **F2**
is this card. That report **declined to decide** ("Whether these three are success states or attention
states is an owner decision, not a fact this audit can settle"); this card supplies the decision, so this
report is its continuation, not a replacement. Neither report is superseded.

## Findings

### F1 — The three sites: card CONFIRMED, with one structural nuance

All three verified at HEAD. The card's line numbers drift slightly; these are measured.

| Site | Element | `role` | Ink | Comment arguing "not an alert" |
|---|---|---|---|---|
| `src/components/TasksBoard.tsx:573/578/580` | `boost-note` **div** → child **span** | `role="status"` on the **div** | `text-warning` on the **span** | `:574-577`, verbatim below |
| `src/components/TaskDetailDialog.tsx:520-528` | `launch-note` div | same element | same element | `:516-517` |
| `src/components/tasks/TaskDetailProperties.tsx:99-103` | `move-note` div | same element | same element | **none** |

**Card path correction:** the card places this file at `src/components/tasks/TaskDetailDialog.tsx`. It is
at **`src/components/TaskDetailDialog.tsx`** — there is no `tasks/TaskDetailDialog.tsx`. Only
`TaskDetailProperties.tsx` lives under `tasks/`.

CONFIRMED: exactly **two** carry the comment; `move-note` has none and its `role="status"` is pinned by
`src/components/tasks/TaskDetailProperties.test.tsx:151-155` and
`src/components/TaskDetailDialog.edit.test.tsx:445`. The card is right to warn against writing that all
three carry it.

**Nuance the card omits, and it matters for the fixer.** `move-note`'s "warning, not a failure" argument
*does* exist — in prose, not at the site: `docs/features/task-detail-modal.md:159-160`, *"A `boostNote`
(a warning, not a failure: the card moved, but a `compact` column with no live Session compacted nothing)
renders as a `role="status"` line, `data-testid="move-note"`, in the Properties column."* So a fixer who
wants a symmetric comment has an already-blessed sentence to copy rather than new prose to invent.

**Second nuance: the rule is being applied one step outside its own wording.**
`docs/css-theme-tokens.md:103-105` says *"**A status mark** takes its ink and its SHAPE from the STATE's
meaning"* and its two tests are "applied per mark" (`:107`). All three sites here are **prose sentences,
not marks**. The bridge is F2's sentence in the sibling report (`:118-122`), and that bridge is literally
imprecise for `boost-note`: `role="status"` sits on the container `div` and `text-warning` on a child
`span` — **different elements**, so "the `role` and the `className` disagree inside the same element"
does not hold there. Worth one sentence in the rule if the fixer touches it.

**Third nuance, and it cuts against the decision.** Both existing comments *open by naming the thing a
WARNING*: `TasksBoard.tsx:560` *"both are **warnings** rather than failures"*, `TaskDetailDialog.tsx:516`
*"**A WARNING**, not a failure"*, and `TaskDetailDialog.tsx:106-107` *"The launch's **WARNING** (the
skipped-column case)"*. They argue against `role="alert"`. **Nothing in either argues for neutral ink.**
`text-warning` is named for warnings.

### F2 — Producers: two producers, three DOM nodes, but at least FOUR possible strings

The card's structural claim is right; its exhaustive form is wrong.

**`boost-note` and `move-note` share ONE store field — CONFIRMED.**
`src-tauri/src/commands/tasks.rs:151` `const NO_LIVE_SESSION: &str = "no live session to compact";` →
`MoveTaskOutcome.boost_note` (`:116`, camelCase-serialised `:109`) → `src/lib/tauri/types.ts:825-827` →
`src/lib/tauri/commands/tasks.ts:164-170` → `src/store/taskMove.ts:306-310`, which is **the only
production write** of `boostNotes` (exhaustive grep: type `:71`, the two writes, init
`src/store/tasks.ts:796`, dismiss `:965-971`, optimistic clear `taskMove.ts:292-297`, `reset()`).
The prop-passing claim is verbatim: `TaskDetailDialog.tsx:510` **`moveNote={boostNote}`**. Consequence
the card does not mention: `TaskDetailDialog` is mounted only from `TasksBoard.tsx:682-694` with the
**same** `activeSpacePath` key the board reads, so with a detail dialog open and a live note **the same
sentence renders twice on screen at once, in amber, from one store entry.**

**`launch-note` renders `missingColumnNote` and nothing else — CONFIRMED.**
`src/store/taskLaunch.ts:371-376`:

> `` `This Space has no \`${wanted}\` column, so T${task.number} stayed in \`${task.stageSlug}\`.` ``

`:639` and `:1352` are the only two non-null `note` assignments in the module; every other outcome is
`note: null`. Its doc (`:365-370`) warns: *"The sentence is byte-identical to the pre-#179 one and is
pinned in THREE files — do not reword it as a side effect of touching this module."*

**REFUTATION — the "ONE literal" framing breaks on the `Err` arm.** Verified by direct read at HEAD
(`src-tauri/src/commands/tasks.rs:806-825`):

```rust
Ok(true)  => None,
Ok(false) => Some(NO_LIVE_SESSION.to_string()),
Err(e)    => Some(e.to_string()),
```

`Err(e)` surfaces a `SessionError` Display string **directly as the note text**. Reachable strings
(`src-tauri/src/agent/session/mod.rs:2350-2382`, `src-tauri/src/agent/errors.rs:47-81`):

- `"i/o error: the session's WorkerManager is not attached"`
- `"unknown session: {id}"`
- `"command failed: the session's Worker is not running; the compaction could not be requested: {e}"`

Those three assert **"the boost was owed and could not even be requested"** — which is precisely the
"silently half-done" case `TasksBoard.tsx:563-564` describes. They arrive in the same amber node with no
role distinction. **If the decision's justification is "this sentence is a success with a caveat", the
`Err` arm is not covered by it**, and a fix that de-ambers the node de-ambers those too.

**Second discrepancy, unresolved by anything in the tree.** `src-tauri/src/commands/tasks.rs:466` says
*"`None` — no link at all — is what surfaces [`NO_LIVE_SESSION`]"*, and
`src-tauri/src/commands/tasks/tests/board.rs:218-222` asserts a card with no linked Session surfaces that
sentence. But `:812` is `let chosen = pick_compact_target(from_stage, links)?;` inside a function returning
`Option<String>` — the `?` on `None` returns `None`, i.e. **no note at all** for a card with no linked
Session. `NO_LIVE_SESSION` reaches the surface only via `Ok(false)`: a link exists and the Session it names
is stored rather than live. Comment and code disagree; the test only asserts `pick_compact_target` itself.
Someone must decide which is the bug, because it changes what the sentence means on screen.

### F3 — What each sentence actually asserts

**`Ok(false)` → "no live session to compact".** `tasks.rs:144-150` states the case in its own voice:
*"Spec §5's caveat 2, stated rather than implied: `Ok(false)` from `compact_session` means the Session is
stored rather than live, so the boost the user configured simply did not happen."* Happened: the card's
`stage_slug` write committed, one transaction. Did not happen: the destination's configured
`on_enter: compact` handoff — no compaction frame was sent. **Nothing is left pending and nothing can be
retried**: there is no verb that re-fires a boost, the note's only affordance is `Dismiss`
(`TasksBoard.tsx:583-594`), and the next move in that Space clears it optimistically (`taskMove.ts:290-297`,
*"A fresh move clears the previous warning: it described a DIFFERENT drop"*). **This arm supports the card.**

**`missingColumnNote`.** Happened: a Session started and is working. Did not happen: **the move the person
clicked for** — the card is still in the column they tried to leave, with a live Session pointed at it.
This is the one sentence where something may genuinely need a person. `src/store/taskLaunch.ts:148-150`
nonetheless rules: *"`note` is a WARNING and never a failure — the Session started, the card exists."*

### F4 — Counter-evidence (inventoried, not adjudicated)

Recorded **and rejected by the owner**, verbatim (`src/components/TaskDetailDialog.test.tsx:608-611`):

> *"THE NOTE WINS OVER THE NAVIGATION. The Session did start, but the thing the user clicked for — the
> card moving — did not, and a note about a CARD belongs on the surface showing the card. Navigating away
> would bury the only sentence that explains it."*

That comment argues **note vs navigation** — stay open, don't switch the view. It does not argue ink. The
sibling report attributes the rejected counter-argument to the **boost** note (`TasksBoard.tsx:560-564`)
instead. Both exist; only the boost one was recorded as rejected.

**Counter-evidence the rejection does NOT cover:**

1. **`src/store/workflowChain.ts:669-684` — the strongest, and absent from F2.** The app's own
   auto-advance code classifies a non-null `note` as **`launch_refused`**: *"THE MOVE WAS SKIPPED, and a
   Session that started anyway is **not a success for THIS step** … Closing `manual` on that would write
   'the card moved to Implement' into the chain's history for a card a person can see sitting in Research."*
   The codebase calls this outcome a **refusal** on one surface and (per this card) a **success** on another.
2. **`src/store/taskMove.ts:302-305`** — *"`boostNote` is a WARNING, not a failure — the card moved.
   Rendering it is spec §5's caveat 2 made visible … a drag that looked perfect while quietly skipping its
   side effect is this repo's documented **silent-green** shape."* "Silent-green" is the repo's heaviest
   category and it is applied to exactly these notes in six places (`taskLaunch.ts:150`, `types.ts:822-824`,
   `tasks.rs:105,148-150`, `TasksBoard.test.tsx:573-574` *"THE SILENT-GREEN PIN … The sentence must be on
   screen"*, `tasks.test.ts:460-463`).
3. **`src/components/TasksBoard.test.tsx:556`** titles the block *"TasksBoard — the boostNote **warning**"*.
4. **`src/lib/palettes/kanagawa.ts:369`** justifies its amber text floors on the assumption
   *"`text-warning` is overwhelmingly copy"*.
5. **`SessionStalledBanner.tsx:81,84` and `NewSessionErrorBanner.tsx:65,67`** are `role="alert"` +
   `border-warning bg-warning/10` + a `text-warning` line. A reader could reasonably have taken
   "we chose `text-warning` but not `role="alert"`" as a deliberate **middle rung**: warn, don't alarm.

**Counter-evidence that SUPPORTS the card and is not in F2.** `src/components/workflows/WorkflowNodes.tsx:192-201`
and its negative pin `src/components/workflows/WorkflowsCanvas.test.tsx:1294-1302` establish the app's own
split for a tinted state — *"The amber carries the MEANING and the fill carries the amber; the WORDS stay
readable ink"* — and that test asserts `not.toMatch(/(^|\s)text-warning(\s|$)/)` on the **words**. All three
notes are `text-ui-sm` = `calc(var(--ui-font-size) - 2px)` (`src/styles/theme.css:17`, `--ui-font-size: 14px`
in `src/styles/base.css:42`) = **12px amber text**, which that same comment calls *"the worst token in five
of the six light readings (Everforest light 2.12, Rosé Pine light 2.16, Catppuccin light 2.31)"* and
*"the live defect the board's own card T20 records"* (board **#20**, still in `research`). **These three
sites are therefore already a recorded contrast defect, independent of the success/attention question.**

### F5 — Replacement ink: inventory only, no recommendation

The owner reserved this choice. Ten options were inventoried; the eight that are actually reachable:

| Option | Token / pattern | Graded by a gate? | Worst measured light reading in the tree | Rules it satisfies / violates |
|---|---|---|---|---|
| A | `text-foreground` | Yes — `GRADED_TEXT_TOKENS`, text, 4.5; **ungradeable in both Default readings** | 4.29 everforest (`everforest.ts:454`), 5.17 catppuccin (`:381`), 4.66 kanagawa (`:345`); ayu/rose-pine clear; **Default not measured anywhere** | satisfies the ink/fill/word split and "never a coloured word"; loses the tint entirely |
| B | `text-foreground-subtle` | Yes, 4.5; **ungradeable in Default** | **2.55** everforest (`:460`), 4.05 catppuccin, 3.08 kanagawa, 4.85 rose-pine | satisfies both rules; `kanagawa.ts:345` says this token *"carries timestamps and secondary labels"* — a note is a different role |
| C | `text-foreground-subtlest` | Yes, 4.5 — **the most-exempted token in the tree**; ungradeable in Default | **2.11** everforest (`:466`), **2.21** kanagawa (`:351`), 3.20 catppuccin, 3.51 rose-pine, 4.24 ayu | `session-ready-marker.md:363-364` names *this* ink as a **second** recorded small-size defect (2.36 / 2.18 on `bg-card`) |
| D | `text-caution` | Yes, 4.5 | 3.05–4.32 (`default.ts:323` 4.32 … kanagawa 3.09) | `caution` **IS** a status (`css-theme-tokens.md:69-71`), so a coloured word in it sits inside "Glyph, never a coloured word"; PR #233 used it as a **fill** (`6a173d70`), not as words |
| E | `text-success` | Yes, 4.5 | 2.17 catppuccin (`:405`), 2.23 everforest, 2.46 kanagawa | the notes *are* success states, so the claim is made — but green-tick-equals-DONE is the app's teaching (`css-theme-tokens.md:109-114`) and the decision says "lose their amber", not "gain green" |
| F | `border-warning/60 bg-warning/10 text-foreground` | Words graded (A); **the fill has NO gate** | words as A; the `/10` fill **not measured here** | is the split `WorkflowNodes.tsx:192-197` states outright; already at `WorkflowNodes.tsx:204,238,272` |
| G | glyph ≥14px + neutral words (`MutedCaption` idiom) | Text half graded (B/C); glyph is the 3:1 non-text class, **not graded for components** | glyph: `text-warning` 3.00 on white `bg-card` (`TaskCard.tsx:449`) | is `session-ready-marker.md:362-365`'s own prescription |
| H | `text-interaction-ask-foreground` / `-confirmation-foreground` | **No contrast floor names either** | not measured here | outside the status-hue prohibition; the sibling report grades `AskQuestionCard.tsx:386` as *"deliberately **not** `text-warning`"* |

Also inventoried and rejected as candidates on their own evidence: `text-row-verb` / `text-row-icon`
(no floor at all, and ADR 0062 scopes them to a transcript row's glyph/verb, `theme.css:120-139`), and
`text-muted-foreground` / `bg-muted` (**used at 8 sites in `src/components/ui/` but declared in no
`src/styles/*.css`** — the same class of hole `docs/features/palettes.md:86` documents for
`text-secondary-foreground`, "Tailwind emits no utility").

**Three constraints bite regardless of which option is chosen.**

1. **`--color-foreground`, `-subtle` and `-subtlest` are ALL ungradeable in both Default readings** —
   `default.ts:353-355` *"aliases Tailwind v4's `--color-neutral-800`, which is `oklch()` with no hex
   reading in this repo"*. For the palette a fresh install gets, options A/B/C have **no measured number
   anywhere in the tree** — only two hand quotes (`WorkflowNodes.tsx:180-184`,
   `session-ready-marker.md:363-364`) that disagree by 0.02 and are reproduced by no gate.
2. **"Glyph, never a coloured word"** (`docs/features/session-ready-marker.md:362-365`, verbatim:
   *"`text-warning` as 12px *text* is a recorded defect (2.12 Everforest light), and
   `text-foreground-subtlest` on `bg-card` is 2.36 / 2.18 with no palette gate able to see it"*)
   condemns **any** status hue on 12px words — including `caution` and `success`.
3. **No gate grades a component fill.** `6a173d70`'s own message: *"NOT GATED. No contrast gate graded
   this change and none can: no check in the suite grades a component fill against the surface it sits
   on."* So option F's tint is unprotected by construction.

**Registry facts verified at HEAD (docs are NOT stale here).** `src/lib/palettes.ts:107-167` holds **7
palettes**; Dracula is dark-only, the other six ship light + dark = **13 readings (6 light, 7 dark)**,
matching `docs/features/palettes.md:9` and the 13 `.theme-*` blocks across `src/styles/*.css`.
`GRADED_TEXT_TOKENS` (`src/lib/paletteTestKit.ts:510-518`) grades exactly seven tokens as **text at a
4.5 floor** across resting/raised/selected surfaces (`:999-1001`), a sub-4.5 floor must carry `expiresAt`
(`:973-981`), and **the kit grades no fill**. The only status-fill grading in the repo is
`paletteCompleteness.test.ts:2001-2047`, Dracula only, against `--color-context-track`.

### F6 — Blast radius: narrower than the card fears, with one real trap

**Files a narrow fix edits: exactly three, one line each.**

1. `src/components/TasksBoard.tsx:580` — drop `text-warning` from `"min-w-0 flex-1 text-ui-sm text-warning"`
2. `src/components/TaskDetailDialog.tsx:522` — drop it from `"shrink-0 text-ui-sm text-warning"`
3. `src/components/tasks/TaskDetailProperties.tsx:100` — drop it from `"text-ui-sm text-warning"`;
   **`:114` in the same file must not change**

**Tests that change: none.** Verified directly: no test asserts the className, `class`, or ink of any of
the three notes. `grep -rn "launch-note" src/ --include='*.test.*'` returns **zero hits** — that element
is referenced by no test at all. The note assertions that exist are testid + `textContent` +
`getAttribute("role")` only (`TasksBoard.test.tsx:575-576,596,615-617`;
`TaskDetailDialog.test.tsx:604-613` via `getByRole("status")`;
`TaskDetailProperties.test.tsx:151-155`; `TaskDetailDialog.edit.test.tsx:443-445`). **There are no
snapshots in the repo** — no `__snapshots__/`, no `.snap`, zero `toMatchSnapshot`. Any red from a
three-line diff is a mistake in the diff, not a stale pin.

**Card correction.** *"the bell in four files"* is **three**: `TaskCardReady.test.tsx:126`,
`tasks/TaskDetailProperties.test.tsx:188`, `TaskDetailDialog.test.tsx:1384`.
`TasksBoardReady.test.tsx` queries `task-card-ready` (`:173,324,361,477`) but asserts only
count/tagName/pill containment — no ink. And `TaskCard.test.tsx:1288` is the **`waiting` `?`**, not the bell.

**Must stay green, and the amber each protects:**

| Pin | Protects |
|---|---|
| `tasks/TaskDetailProperties.test.tsx:181/188` + `TaskDetailDialog.test.tsx:1384` | the **`property-ready-glyph` BellRing** at `TaskDetailProperties.tsx:114` — **the same file as `move-note`**; highest-risk edit site |
| `TaskCardReady.test.tsx:126` (`not.toContain("text-success")` at `:127`) | `TaskCard.tsx:481` ready bell |
| `TaskCard.test.tsx:1288`, `SessionStatusMark.test.tsx:60` | the `waiting` `?` (`SessionStatusMark.tsx:182`) |
| `ChecklistPanel.test.tsx:80` | the SidePane TODOS in-progress `◉` (`ChecklistPanel.tsx:137`) |
| `CodemodeCard.test.tsx:239,430` | `SubagentStatusIcon.tsx:26` `animate-spin text-warning` — **sibling card #59's target** |
| `SidePane.test.tsx:747,752` + `sessionConfig.test.ts:185,186` | the context-usage ramp 70–89% (`sessionConfig.ts:120`) |
| `WorkflowsCanvas.test.tsx:1300-1302`, `App.test.tsx:478`, `SpaceTabs.test.tsx:285` | **negative** pins — amber must stay absent; a removal cannot redden them |

Ten `text-warning` source occurrences survive the change in nine files
(`ChecklistPanel.tsx:137`, `SessionStatusMark.tsx:182`, `SubagentStatusIcon.tsx:10,26`,
`TaskCard.tsx:481`, `TaskDetailProperties.tsx:114`, `NewSessionErrorBanner.tsx:67`,
`SessionStalledBanner.tsx:84`, `SubagentDelegatingCard.tsx:521`, `SubagentDetailHost.tsx:116`,
`sessionConfig.ts:120`). **`text-warning` is a shared hue with in-scope and out-of-scope hits in the same
file — a blanket `replace_all` in any of these files silently destroys amber.**

**No source-text scanner reads any of the three files from disk.** Every literal-path `readFileSync` in
the suite targets other files (`TaskCard.tsx`, `NewTaskDialog.tsx`, `SessionListRow.tsx`, `ui/badge.tsx`,
`settings/primitives.tsx`, `settings/SettingsPage.tsx`, `store/tasks.ts`, `store/taskLaunch.ts`,
`lib/tauri/types.ts`). `slabFloatSeparation.test.ts:507` is the only scanner naming `TasksBoard.tsx` and
matches `/"([^"]*m-1[^"]*rounded-xl[^"]*)"/` — the note span carries neither token, so it cannot match.
`mutedCaption.test.ts` fingerprints the **adjacent pair** `text-ui-xs text-foreground-subtlest` (`:78`,
baseline `["src/components/MutedCaption.tsx"]`) — so `text-ui-sm` + either foreground tier is outside it.
`classNameConvention.test.ts` set-equality is safe for a token dropped from a static string.

**Two ways a fix CREATES a break that does not exist today:**

1. Retarget a note onto the adjacent pair `text-ui-xs text-foreground-subtlest` → reddens the
   `mutedCaption.test.ts` census.
2. Express the ink as a template literal / ternary / array instead of a static string or a `cn()` call →
   reddens `classNameConvention.test.ts`. **All three sites are static string literals today and none uses
   `cn()`** (`TasksBoard.tsx` and `TaskDetailProperties.tsx` do not import it; `TaskDetailDialog.tsx:10`
   imports it and uses it at `:336`/`:602`, not at the note), so `cn` cannot silently drop a class here —
   but wrapping the note in `cn()` would make the ink overridable in exactly the way
   `EmptyListLine.test.tsx:42-44` pins.

**The trap: `TasksBoard.test.tsx` is at 998 code lines against a 1,000 test gate with NO ledger entry.**
Measured with the ratchet's own instrument (`grep -vcE '^[[:space:]]*(//|\*|/\*|$)'`):

| File | code lines | in ledger? | headroom |
|---|---|---|---|
| `src/components/TasksBoard.test.tsx` | **998** | **no** | **2 — +3 is a hard-gate red** |
| `src/components/TaskDetailDialog.test.tsx` | 938 | no | 62 |
| `src/components/TaskDetailDialog.edit.test.tsx` | 474 | no | 526 |
| `src/components/tasks/TaskDetailProperties.test.tsx` | 417 | no | 583 |
| `src/components/TaskDetailDialog.tsx` | 445 | no | 355 |
| `src/components/TasksBoard.tsx` | 297 | no | 503 |
| `src/components/tasks/TaskDetailProperties.tsx` | 296 | no | 504 |

`bash scripts/check-file-size.sh` is green at HEAD. A whole-line `//` comment is free; **a JSX
`{/* … */}` comment inside a rendered block counts as code** — a limit pinned by the script's own test at
`check-file-size.sh:29-31`. So the honest completion of an untested change (finding 4: add a pin) has two
lines of room in the natural file, and the sanctioned route is a new subject file per ADR 0113, precedent
spelled out at `TasksBoardReady.test.tsx:22-27`. (A stale self-reference sits there: `:24` still says
"`TasksBoard.test.tsx` is 914 code lines"; actual 998.)

**`noUnusedLocals` / `pnpm build` cannot be tripped here.** All three classNames are static string
literals, so no import is orphaned by a class-token removal. `TaskDetailDialog.tsx`'s `cn` stays live at
`:336`/`:602` even if the whole note block went; `BellRingIcon` in `TaskDetailProperties.tsx:2` is used at
`:111`, untouched.

**Stale prose no test will catch.** The census instrument is stated at `src/lib/palettes/default.ts:45-46`
and was **re-run at HEAD, reproducing 22 exactly**:
`find src/components src/lib -name '*.ts*' -not -name '*.test.*' | grep -v 'src/lib/palettes/' | xargs grep -ohE "text-warning([^-a-z0-9]|$)" | wc -l`.
Three of those 22 are the sites in this card, so the figure becomes **19**, going stale in five sentences
across two files: `default.ts:33`, `:70-72` ("15 to 22"), `:289`, `:305`, and the cross-file citation
`rose-pine.ts:480`. Separately `catppuccin.ts:399` counts its own scope (re-measured 20, verified) and
claims *"a one-occurrence lead over `text-warning`"* — after the change that lead becomes four. **No test
computes or asserts any of these numbers**, so they rot silently. `docs/features/palettes.md` names no
`text-warning` figure and is unaffected.

**`docs/css-theme-tokens.md`'s bullet must be NARROWED, not deleted.** It reads *"DELETE this bullet when
both close"* and covers two decisions. The RUNNING-mark half is **unclosed at HEAD**:
`src/components/SubagentStatusIcon.tsx:10` is still `running: "text-warning"` and `:26` still
`cn(className, "animate-spin text-warning")` (verified by direct read), and the local branch
`feature/running-mark-neutral` is not merged and carries docs commits only. So the correct edit is to
narrow the bullet to the surviving decision and fix its "both" / plural wording. Its parenthetical
*"`move-note` has no comment there — its `role="status"` is pinned by a test instead"* stays true either way.

Everything else stays true: `docs/features/task-detail-modal.md:159-160` and `:169,172-173` make no ink
claim about the notes; `docs/features/session-ready-marker.md:335,346,362-365` are all about the bell;
`SessionStatusMark.tsx:29-34` names only `◉` and the spinner, never the notes; `docs/agents/*.md` has zero
hits. The sibling report's `:106-111` quotes all three sites **with** `text-warning` and becomes a dated
historical quote — which is normal for a research record and needs no edit.

**Mechanical bar.** `make check` (`Makefile:355-360`) is `cargo fmt --all -- --check` →
`cargo clippy --all-targets` → `cargo test` → `pnpm build` → `pnpm test`. **CI is strictly stronger**: it
has a `Shell scripts` job whose entire content is the seven `scripts/*.test.sh` harnesses that `make check`
never runs (`.github/workflows/ci.yml:383-457`, plus `check-file-size.sh` at `:481`). A TypeScript-only
change still needs those seven run locally. `Tailwind source-scan hazard`: `src/index.css:33` excludes only
`../docs/css-theme-tokens.md`, so **`docs/features/*.md` and `docs/research/*.md` ARE scanned** — do not
spell a previously-unused class into them, including into this report.

**Local verification.** This worktree has **no `node_modules`**, so `pnpm install` is a prerequisite.
`/tmp` is a tmpfs at 74% — a full `pnpm test` may report `Tests no tests` / ~170 failed files, whose tell
is `0 tests ran`; prefix `TMPDIR=/real/disk` **for the frontend command only** (a repo-wide export reddens
four Rust tests that need a tmpfs). Commands: `npx vitest run` over `TasksBoard.test.tsx`,
`TasksBoardReady.test.tsx`, `TaskDetailDialog.test.tsx`, `TaskDetailDialog.edit.test.tsx`,
`tasks/TaskDetailProperties.test.tsx`, **plus `src/lib/toolDetailsRegistry.test.ts` run explicitly** (the
`npx vitest run src/components` glob silently skips it), plus the amber-guard files in the table above,
plus `pnpm build` and `bash scripts/check-file-size.sh`. All four note-owning test files call
`resetStores()` (`TasksBoard.test.tsx:256-270`, `TasksBoardReady.test.tsx:227`,
`TaskDetailDialog.test.tsx:236`, `TaskDetailDialog.edit.test.tsx:161`); `TaskDetailProperties.test.tsx`
needs none, it is props-only. **`docs/agents/flake-registry.md` has zero hits for any file in scope.**

## Evidence

| Source | Establishes | Credibility |
|---|---|---|
| `src-tauri/src/commands/tasks.rs:806-825` (author `sed` read at HEAD) | the `Err(e)` arm surfaces raw error strings as note text | **primary — the refutation** |
| `src-tauri/src/commands/tasks.rs:144-150, 466, 812` | what the sentence means; the comment/code disagreement | primary |
| `src/store/taskMove.ts:302-310` | the sole writer; "silent-green shape" | primary |
| `src/store/taskLaunch.ts:148-150, 365-376, 639, 1352` | `launch-note`'s only producer; "never a failure"; the do-not-reword warning | primary |
| `src/store/workflowChain.ts:669-684` | `launch_refused`, "not a success for THIS step" | **primary — uncovered counter-evidence** |
| `src/components/TaskDetailDialog.tsx:510` | `moveNote={boostNote}` — the two-node sharing | primary |
| `src/components/TaskDetailDialog.test.tsx:604-613` | the rejected argument, verbatim; role-based not ink-based | primary |
| author's `grep` over `src/**/*.test.*` for the three testids | **no ink pin exists on any note**; `launch-note` in zero tests | primary, re-run by the author |
| `docs/css-theme-tokens.md:93, 103-105, 135-142, 144-157` | the rule, its mark-scoped wording, the amber licence's scope, the "Decided" bullet | primary |
| `docs/research/ready-mark-siblings-…md:104-135` | F2, F3; the report that declined to decide | primary (predecessor) |
| `src/components/workflows/WorkflowNodes.tsx:192-201` | the ink/fill/word split; the 12px amber-text defect with figures | primary |
| `docs/features/session-ready-marker.md:362-365` | "Glyph, never a coloured word" | primary |
| `src/lib/paletteTestKit.ts:510-518, 965-1001` | what the contrast gate grades, at what floor | primary |
| `src/lib/palettes/default.ts:33,45-46,289,305` + `rose-pine.ts:480` + `catppuccin.ts:399` | the 22 census and its instrument; re-run at HEAD, reproduces | primary |
| `src/lib/palettes/{everforest,catppuccin,kanagawa,ayu,rose-pine}.ts` exemption tables | the per-palette measured ratios quoted in F5 | primary |
| `git show feature/ready-mark-siblings:docs/css-theme-tokens.md` vs `main` | the rule is PR #233-only | primary |
| `scripts/check-file-size.sh` instrument, re-run per file | the 998/1000 headroom | primary, re-measured |
| three `researcher` dispatches | the enumeration all three reports grade | secondary — the author re-verified every load-bearing claim by direct read |

## Unresolved contradictions

1. **Is the `Err`-arm case a success state?** The card says the notes are; the code routes transport
   failures through the same node with no role distinction. Not resolvable by reading — **owner call**,
   and it is the one finding that could shrink or widen the fix.
2. **`workflowChain.ts` calls the same outcome `launch_refused`; this card calls it a success.** Both are
   in-tree, both deliberate, and the owner's recorded rejection does not reach it.
3. **`tasks.rs:466`'s comment vs `:812`'s `?`** — which is the bug? Unresolved by anything in the tree.
4. **The rule's own wording is mark-scoped; this change is prose-sentence-scoped.** `css-theme-tokens.md:103-107`
   says "A status **mark**". Worth one clarifying sentence wherever this lands.

## Gaps — the handoff for the next Session

1. **No running app, and this is the gap the predecessor report says matters most.** Every grade here is
   read-from-source; `6a173d70` ends its own record *"STILL UNVERIFIED BY EYE"*. Before the fix is treated
   as settled, look at the live board with a `boost-note` visible — and note finding F2's consequence, that
   with a detail dialog open **the same sentence shows twice at once, in amber**, which is a thing only the
   running app reveals.
2. **The `Err` arms' reachability is reasoned, not measured.** `Ok(false)` is pinned
   (`src-tauri/src/agent/session/tests/mod.rs:3365-3381`); **no Rust test drives `compact_linked_session`
   at all** — only `pick_compact_target` and `handoff_instructions`
   (`src-tauri/src/commands/tasks/tests/board.rs:191,228`). Proving the `Err` path reaches the UI needs a
   new Rust test, and that test is also the natural place to settle contradiction 3.
3. **The Default palette's whole foreground family has zero measured ratios** (`oklch()`, no hex in the
   tree, `default.ts:352-359`/`:479-486`). For the palette a fresh install gets, options A/B/C are ungraded.
4. **No gate grades a component fill**, so option F's tint is unprotected by construction.
5. **The change is invisible to the suite in both directions** — nothing can see the fix, and nothing can
   see a later re-ambering. If a pin is added, `TasksBoard.test.tsx` has **2 code lines** of headroom and
   the sanctioned route is a new subject file per ADR 0113.
6. **Sequencing, restated for whoever plans from this report:** branch from `feature/ready-mark-siblings`
   (PR #233) or wait for it — on `main` the rule and the "Decided" bullet do not exist, so the card's
   citation is dangling there. And the "Decided, not yet built" bullet **narrows, it does not delete**,
   because sibling card #59 (`SubagentStatusIcon` still amber at HEAD) is still open.

**Suggested next step, in one line:** plan from this report starting with the owner question in
contradiction 1 (does the decision cover the `Err`-arm strings?), because it decides whether the fix is
three class-token deletions or three deletions plus a role/ink split on the `boost-note` node — and then
the five mechanical follow-throughs: narrow the `css-theme-tokens.md` bullet, refresh the census figures in
`default.ts` / `rose-pine.ts` / `catppuccin.ts`, and add the pin in a new subject file rather than in
`TasksBoard.test.tsx`.

---

**Re-measured 2026-12-12 (card #112 review round 2): the "seven `scripts/*.test.sh` harnesses" in the
Mechanical bar above is now eight.** `ls -1 scripts/*.test.sh | wc -l` → **8**; the eighth is
`check-lib-size.test.sh`, the harness card #112 added for `check-lib-size.sh`, and CI's `Shell scripts`
job runs it (`grep -oE 'run: bash scripts/[a-z0-9.-]+\.test\.sh' .github/workflows/ci.yml | wc -l` → **8**,
the same eight files). The sentence above is left as written on purpose: this is a dated research record
and the figure was true when it was measured, so it is amended here by date rather than rewritten in
place — the convention `docs/features/task-board-known-gaps.md`'s dated re-measurement series uses.
