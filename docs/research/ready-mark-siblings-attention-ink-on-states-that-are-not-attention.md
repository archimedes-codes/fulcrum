---
status: current
last-verified: 2026-12-02
verified-by: >
  one-pass local audit of `src/` at `main` @ `4fa1a9f3` (no web research) — every claim
  cites a `repo:path:line`. A `researcher` subagent returned nothing and was replaced by an
  `explore` dispatch plus the author's own greps; the two censuses were cross-read, and the three
  findings below were re-verified against the source and its comments by the author alone. NO
  RUNNING APP — see Gaps; that is the exact instrument this card's finding says matters most.
  RE-STAMPED 2026-12-02 for the Amendment at the end of this file — **F3 is DECIDED and
  BUILT** by card **#59**, shipped in **PR #237**, which took the subagent spinner and the `running`
  chip word to `text-foreground`; the audit body above is the pre-fix reading and is
  deliberately not rewritten. Re-read from source at that tree, no running app.
task: tsk_1551871b-15a9-454f-a32d-0d60fdc11225
---

# Siblings of the `ready` mark: three places ink is chosen from the token, not the state

> ## A note on the citations below
>
> This reading cites files the mail-app documentation pass deleted — `ChatStream`, `SpacesList`,
> `TasksBoard`, `TaskDetailDialog`, `PermissionReport.tsx`, `AgentRow.tsx` — so any LINE-NUMBERED
> citation into them is stale, and a reader following one lands on nothing. Its `status:` stays
> `current` because the FINDING outlives the file: the mechanism it measured is elsewhere or is
> still live. Re-check a path before trusting one here.


## Executive Summary

The card's own half of this finding is **closed on `main`** and needs no work. `391d322a`
(2026-11-25, an ancestor of `main`) replaced `CircleCheckIcon`/`text-success` with
`BellRingIcon`/`text-warning` and added the pure `cardMarkOf`
(`src/lib/sessionStatusRollup.ts:119-138`), so a card wears **one** glyph under precedence
`waiting > ready > running` and the contradictory green-tick-beside-amber-`?` pair is
*unrepresentable* rather than discouraged. `docs/features/session-ready-marker.md` § "The mark
on the card" already records it, and `src/components/TaskCardReady.test.tsx:116-138` pins the
ink token, the glyph class (`lucide-bell-ring`), **and** the absence of any `check` token.

What remained open was the card's **process note** — *"a visual mark was chosen from a colour
token's meaning rather than the state's meaning … a palette-correct mark can still be
semantically wrong — the contrast gates all passed."* This report audits the whole status-glyph
surface for siblings of that defect.

**Result: three siblings, none as severe as the green tick, all three the same class** — ink
picked for what a token is *for* rather than for what the state *means*. All three land in one
place, and that is what makes them worth a decision rather than three drive-by fixes: **amber
(`--color-warning`) now means two different things** in this app, and the `ready` fix's own
licence for sharing the hue depends on it not meaning two things.

A fourth observation explains why none of this was caught mechanically: **every colour gate in
the repo is a contrast gate**, and the only semantic guards are per-site token asserts that
freeze a choice already made.

## The settled question

*Across every status glyph in `src/`, which marks take their ink or shape from a token's
conventional meaning rather than from the state's meaning — and would a user conclude the
opposite of what the state asserts?* Scope: every status glyph (board, subagents, checklist,
session marks, codemode, queue/attachment, banners, badges). Depth: one pass.

## The discriminator this audit applied

The app already states it, in the voice of a rule rather than an opinion
(`src/components/workflows/WorkflowNodes.tsx:190-197`):

> *"The amber carries the MEANING and the fill carries the amber; the WORDS stay readable ink.
> This is the app's own split for a tinted state … `docs/css-theme-tokens.md` states it outright:
> status text keeps the bright hues while the functional palette drives fills and borders."*

And `docs/css-theme-tokens.md:44` refuses the exact reasoning behind the green tick, for a
different subject: painting `.rs`/`.py` chips with `--color-destructive`/`--color-success`
*"claims a file failed or was added"* — i.e. **a token's meaning is a claim, and borrowing it
for a state that does not make that claim is a false statement, not a style choice.**

Two tests per mark: (1) does the **shape** contradict what the rest of the app trains that
shape to mean; (2) does the **ink** assert something the state does not assert.

## Findings

### F1 — `bg-destructive` on a benign offer (strongest)

`src/components/SpacesList.tsx:761-767` and `src/components/settings/primitives.tsx:257-262`
each paint a `size-2 rounded-full bg-destructive` dot for `updatePending`:

```
src/components/SpacesList.tsx:765            className="absolute -right-0.5 -top-0.5 size-2 rounded-full bg-destructive"
src/components/settings/primitives.tsx:260   className="absolute -right-0.5 -top-0.5 size-2 rounded-full bg-destructive"
```

The state is `getUpdatePending()` — and its own doc line names it as an offer, not a fault:
*"Whether an **offer is on the table**: the dot, and the install button, both key off this"*
(`src/lib/updateStore.ts:180-183`; true for `phase.kind === "available" | "downloaded"`).

Why this is the class and not a taste call:

- `--color-destructive` is the app's **strongest alarm** hue. Every other consumer of it is a
  genuine failure or a destructive action: `SubagentStatusIcon.tsx:31` (`failed`),
  `ChangesGroupCard.tsx:172`, `IpcErrorLine.tsx:67` (`role="alert"`), `QueueRow.tsx:201`,
  `ToolCallCardHeader.tsx:233`, `SessionConfigSelect.tsx:316,392` (`role="alert"`).
- The state that genuinely means *"come and look at this"* — `ready` — was deliberately given
  **amber**, not red, in this card's own fix.
- **A status token for exactly this purpose already exists and is unused here.**
  `--color-caution` is documented as a *status*, slotting "between `success` and `warning`"
  (`docs/css-theme-tokens.md:69-71`), and it already carries notification meaning in the ramp
  (`src/lib/sessionConfig.ts:117-118`).
- Neither site has a single comment about the colour. Both files carry long comment blocks
  about *geometry* and *class-merge* of the same dot
  (`SubagentDelegatingCard.tsx:55-70` is the same pattern for a sibling), so the hue is the
  part nobody argued — which is how the green tick arrived.

**Wrong conclusion a user draws:** "Settings is in a bad state", so they avoid the one surface
that holds the Install button. The mark suppresses the action it exists to summon.

**Not graded as an inverse:** red-on-offer is a *magnitude* error (alarm too strong), whereas
green-tick-on-`ready` asserted the literal negation of the state. F1 is the same class, a
degree milder.

### F2 — attention ink on three SUCCESS notes (judgement call, needs an owner decision)

Three sites render `text-warning` for *"the action succeeded, and here is a caveat"*:

```
src/components/tasks/TaskDetailProperties.tsx:100   <div role="status" data-testid="move-note" className="text-ui-sm text-warning">
src/components/TaskDetailDialog.tsx:520-522         className="shrink-0 text-ui-sm text-warning"  data-testid="launch-note"  role="status"
src/components/TasksBoard.tsx:578-580               role="status" … <span className="min-w-0 flex-1 text-ui-sm text-warning">
```

The **a11y half is right and carefully argued** — all three are `role="status"`, never
`role="alert"`:

- `src/components/TasksBoard.tsx:574-577`: *"`role="status"`, NOT `role="alert"`: this is not a
  failed action — the card moved … using it here would announce a successful drag as a failure."*
- `src/components/TaskDetailDialog.tsx:516-518`: *"A WARNING, not a failure. … Not an
  `IpcErrorLine`: that is `role="alert"`, and a successful launch is not an alert."*
- `src/store/taskLaunch.ts:148`: *"`note` is a WARNING and never a failure — the Session
  started, the card exists."*

So the code has *already decided* these are not failures, and then painted them with the ink
that this card's fix defines as **"a person is needed now"**. This is the original defect
**inverted**: not success-ink-on-an-attention-state, but attention-ink-on-a-success-state. The
`role` and the `className` disagree inside the same element, which is the same split-brain as a
green tick on `ready`, one hue over.

**The counter-argument, stated because it is real:** the boost note's content is a silent
no-op — `TasksBoard.tsx:560-564` describes it as the destination's `on_enter` boost not firing,
"the difference between a drag that is honest and one that is silently half-done." A half-done
drag may genuinely need a person. **Whether these three are success states or attention states
is an owner decision, not a fact this audit can settle**, and it is the one finding here that
cannot be resolved by reading.

### F3 — amber means "you are needed" and "the model has this" at once (cross-surface)

Two independent sites, one collision:

```
src/components/ChecklistPanel.tsx:135-138   in_progress todo → `◉` in text-warning      (pure progress; nobody is needed)
src/components/SubagentStatusIcon.tsx:26    running subagent → LoaderCircle animate-spin text-warning
src/components/SessionStatusMark.tsx:123    running session  → Spinner in text-foreground / text-foreground-subtlest — NO status ink
```

`SessionStatusMark.tsx:31-34` documents the borrow out loud: the `?` keeps *"the attention INK
(`text-warning`, the token the todo board's in-progress `◉` and `SubagentStatusIcon`'s running
mark also wear)"*. So amber currently asserts **both** "a person is needed" (the `?`, the bell)
**and** "work is happening / the model holds this" (`◉`, the subagent spinner).

Why this matters *specifically now*: the `ready` fix justifies sharing one hue on a scope
argument — `src/components/TaskCard.tsx:430-433`: *"Since only one mark ever renders, sharing
the hue across the family is coherent rather than ambiguous."* That argument is **sound on the
card** (one glyph, `cardMarkOf` guarantees it) and **does not hold app-wide**, where `◉` and
the subagent spinner put amber on a non-attention state beside the same card's amber bell. The
fix did not create this collision and does not depend on fixing it; it made the collision the
thing that could later make the bell ambiguous.

Note the asymmetry that makes this a finding rather than a palette preference: **the two
running-mark inks disagree with each other** (`SubagentStatusIcon` amber vs
`SessionStatusMark` neutral for the same state, the same spinner shape). One of them is wrong
about what amber means, and both are pinned by tests
(`src/components/CodemodeCard.test.tsx:239` asserts `animate-spin text-warning`).

### Graded `consistent` (state-based reasoning found in code, quoted where decisive)

Not findings; recorded so the next reader does not re-audit them.

| Mark | Where | Why it is right |
|---|---|---|
| subagent `running` / `completed` / `failed` | `SubagentStatusIcon.tsx:26,29,31` | shape and hue both match the state (`completed` genuinely *is* done) |
| todo `completed` / `pending` | `ChecklistPanel.tsx:125-127,149-151` | a checklist row **is** a completion state; `sr-only` word derived from the same branch |
| session `waiting` `?` | `SessionStatusMark.tsx:174-184` | "the Session has stopped and is **asking you something**" (`:29-34`) — shape and hue agree |
| the bell, both surfaces | `TaskCard.tsx:470-481`, `tasks/TaskDetailProperties.tsx:111-114` | the fix; same glyph, same ink, one rule imported (`cardMarkOf`) |
| `auto` / `deadEnd` / missing-column badges | `workflows/WorkflowNodes.tsx:190-243,272` | amber on border + `/10` fill, **words** in `text-foreground`, argued at `:190-197` |
| `+N` / `-M` diff counts | `DiffCount.tsx:15,20` | git's own +/- convention, an external convention the user already carries |
| context-pressure ramp | `src/lib/sessionConfig.ts:110-121` | "Context pressure IS a status ramp"; `caution` is the band success and warning have no room for |
| the `ask` card family | `AskQuestionCard.tsx:386,416-492` | uses `interaction-ask-*`, deliberately **not** `text-warning` |
| `ask` tool row vs session `waiting` | `src/lib/toolOutput.ts:583` (`MessageCircleQuestionIcon`, `text-row-icon`) vs `SessionStatusMark.tsx:174` (`CircleQuestionMarkIcon`, `text-warning`) | two question-mark circles separated by the app's documented **identity-vs-status** split (`docs/css-theme-tokens.md:63-71`): a tool *identity* vs a *status* |
| `CheckIcon` as "copied" (5 sites) / "selected" (`ui/select.tsx:166`, `PalettePicker.tsx:190`) | — | a transient action acknowledgement and a selection indicator, not a state; no status token involved |

### Why no gate can see any of this

The card's process note is mechanically true, and here is the instrument:

- `src/lib/fileIconContrast.test.ts` grades **hue-vs-surface ratios** (3:1 non-text, 4.5:1 text)
  per palette. `slabFloatSeparation.test.ts` grades surface separation;
  `src/components/mutedCaption.test.ts` censuses one caption pair. **All contrast/census
  instruments — none is semantic.**
- The only semantic-shaped asserts are **per-site token pins** that freeze a choice *after* it
  was made and never ask whether it was right: `TaskCardReady.test.tsx:126-128`
  (`toContain("text-warning")`, `not.toContain("text-success")`),
  `ChecklistPanel.test.tsx:72-82`, `CodemodeCard.test.tsx:239-241`,
  `tasks/TaskDetailProperties.test.tsx:181`.
- Nothing in `src/` can distinguish `text-success` from `text-warning` on meaning. The green
  tick therefore passed CI **by construction**, not by luck — which is the durable form of the
  card's note.

### One structural oddity found alongside

`--color-git-*` defines identity hues for eight git states (`src/styles/theme.css:177-184`,
with dark readings at `:378+`), **inherited by every palette, not re-hued**: no Palette
stylesheet restates the family and 11 of the 13 spec rows name all eight under
`inheritedFromDefault` (`docs/features/palettes.md`, "Tokens that paint nothing", carries the
census and the greps behind it). Governed by `src/lib/paletteCompleteness.test.ts`, the family
has **zero production consumers** — `grep -rn 'text-git-\|bg-git-\|border-git-' src/` outside
palettes and tests is empty. Meanwhile `DiffCount.tsx:15,20` rides the *semantic* tokens for
the same idea. It is this card's class in miniature: a token family built for the right reason
(identity, not status), unused, while the status tokens carry a meaning they weren't for.

## Evidence

| Source | What it establishes | Credibility |
|---|---|---|
| `src/lib/updateStore.ts:180-183` | `updatePending` is an offer, not a fault | primary — the state's own definition |
| `docs/css-theme-tokens.md:44,63-71` | the repo's own "a token's meaning is a claim" rule; `caution` is a status slot | primary — project design doc |
| `src/components/workflows/WorkflowNodes.tsx:190-197` | the ink/fill/word split, stated as a rule | primary — in-repo comment |
| `src/components/TaskCard.tsx:420-449` | the fix's reasoning, incl. the one-mark scope licence | primary |
| `src/components/SessionStatusMark.tsx:29-34` | the amber borrow, documented | primary |
| `391d322a` commit message (`git show 391d322a`) | the original defect and the reversal, incl. the quoted "the app's ONE 'finished' shape" | primary |
| `88dfe50e:src/components/TaskCard.tsx:471` | the comment that chose the tick, verbatim | primary |
| `src/components/TaskCardReady.test.tsx:116-138` | the fix is pinned, incl. "NOT a check" | primary |
| the two dispatched censuses | the surface enumeration this report grades | secondary — author re-verified all three findings at source |

## Unresolved contradictions

1. **F2 is genuinely undecided in the code.** `role="status"` + three comments say "not a
   failure, not an alert"; `text-warning` says "a person is needed". Both are deliberate and
   documented. This report does not pick a side — it names the disagreement and says which
   question the owner must answer.
2. **Whether one hue may carry two meanings app-wide is argued both ways in-repo.**
   `TaskCard.tsx:431-435` argues coherence *scoped to one mark*; `SessionStatusMark.tsx:31-34`
   argues coherence *across surfaces*. Both are true as written; they only conflict if someone
   reads the card's argument as a global licence. Worth one sentence of clarification wherever
   this lands.

## Gaps — the handoff for the next Session

1. **No running app, and that is the gap that matters.** Every grade here is read-from-source.
   This report can show a mark *contradicts a documented teaching*; it cannot confirm any mark
   *reads* right. The card's own lesson is that the green tick was caught only on the live
   board. **F1–F3 each need one glance in the running app before any is treated as settled** —
   start with the Settings dot (F1), it is the cheapest to check and the strongest claim.
2. **No contrast figures measured for F1/F2/F3 per palette.** Deliberate: contrast is not what
   these findings are about (the green tick passed every gate). Use
   `src/lib/paletteTestKit.ts` if a proposed replacement ink needs grading — note
   `text-warning` as 12px *text* is already a recorded defect in five of six light readings
   (`WorkflowNodes.tsx:197-200`), so any fix that turns an amber *mark* into amber *text*
   inherits it.
3. **The "second time today" first instance is not durably recorded anywhere.** `grep` over
   `docs/` and `src/` finds no record of it; `ChatStream.tsx:215,604` name removed
   `bg-warning` *dots*, which is not that incident. **Do not cite a first instance from this
   report** — the evidence is a conversation, not an artefact.
4. **There is no cross-cutting statement of the rule.** The discriminator exists only as one
   instance (`docs/features/session-ready-marker.md` § "The mark on the card") and one comment
   (`WorkflowNodes.tsx:190-197`). **Suggested next step, in order:** (a) promote the class to a
   durable rule — a short section in `docs/features/palettes.md` or `docs/css-theme-tokens.md`,
   or an ADR if the owner wants the trade-off recorded — stating *"a mark takes its ink and
   shape from the state's meaning; a token's conventional meaning is a claim, and borrowing it
   for a state that does not make that claim is a false statement that no contrast gate can
   see"*; (b) decide F1 (change the dot's ink), F2 (owner question: are the three notes
   attention states or success states?), F3 (pick which running-mark ink is right) against it;
   (c) only then consider whether a census-style test is worth building — that question is
   **out of scope here and was not researched** (the owner chose the audit over the gate).
5. **Card hygiene.** This card's `worktree` artifact created
   `bugfix/ready-mark-semantics` at `4fa1a9f3` (worktree
   `/home/daniel/Coding/Fulcrum/archimedes-bugfix-ready-mark-semantics`). It is **unused and
   empty** — consistent with that artifact's own conclusion ("close-as-already-fixed"), and
   removable.

## Amendment (2026-12-02) — F3 DECIDED and built

**F3 is closed on the half that was fixable by reading, and card #59 built it**,
shipped as **PR #237** (subject *"A RUNNING mark is neutral, not amber — the spinner and the
status word"*). The owner ruled in favour of **neutral**: the subagent spinner no longer wears
amber, so
`SubagentStatusIcon` and `SessionStatusMark` now agree about what a spinning glyph means
and amber is no longer painted on a state that does not need a person. The asymmetry this
finding turned on — *"one of them is wrong about what amber means"* — is resolved in
favour of `SessionStatusMark`. `CodemodeCard.test.tsx`'s `animate-spin text-warning` pin
moved with the fix, so the pin named above as the thing freezing the wrong choice now
freezes the right one.

**Which neutral, and why not the obvious one.** The ink is `text-foreground`, written
unconditionally — **not** `SessionStatusMark`'s `active ? … : …` ternary, despite that
line being the precedent the card pointed at. Two reasons, both in
`docs/research/running-mark-neutral-ink.md`:

- `active` is a **selection** ink, not a running ink. It answers "which row did you
  click", and three of the five callers never pass it, so copying the ternary would ship
  `text-foreground-subtlest` on most surfaces rather than the brighter value.
- `text-foreground-subtlest` **fails the WCAG 1.4.11 3:1 non-text bar** in two light
  readings — everforest-light 2.5586, kanagawa-light 2.2086, each against its own
  `--color-panel`. A fix that trades amber for a fainter failing ink fixes the semantics
  and ships a contrast regression on the very glyph it was meant to correct.
  `text-foreground` clears 3:1 in every gradeable reading.

**The chip word was a SECOND violation, and it is fixed too.** `STATUS_CHIP_STYLES.running`
painted the bare word `running` amber at `text-ui-xs` — 10px at the default 14px UI font —
which is the defect `docs/features/session-ready-marker.md` § "Glyph, never a coloured
word" names, in a component nobody had graded. It carries zero test references of its own,
so the edit is silent without a new assertion; `SubagentDetailHost.test.tsx` now supplies
one. It went to `text-foreground` on the same 4.5:1 text argument, not the 3:1 glyph one.

**The open half is `ChecklistPanel`'s `◉`.** The in-progress todo glyph at
`src/components/ChecklistPanel.tsx:137` is the third amber "work is happening" mark F3
counted, and card #59 does not touch it. Amber therefore *still* means two things
app-wide, and the scope-limit paragraph in `docs/css-theme-tokens.md` § "A mark's ink is a
claim" now names that `◉` as the only remaining co-wearer — as an **open question, not an
endorsement**. No owner has ruled on it.

**F2 is NOT open — it shipped, and this amendment's first draft said otherwise.** An
earlier revision of this paragraph asserted "F2 is likewise still open". That was true
when the paragraph was drafted and is false on `main`: **PR #236** (`1a5e441e`, "the three
board notes are success states — neutral ink, and the boost's failure keeps its alert")
moved all three notes to `text-foreground`. Re-measured at this commit, not carried over:
`tasks/TaskDetailProperties.tsx:100` `move-note`, `TaskDetailDialog.tsx:561` `launch-note`
and `TasksBoard.tsx` `boost-note` all render `text-foreground`, and each has an ink pin
(`TasksBoardNoteInk.test.tsx`, `TaskDetailDialog.test.tsx`,
`tasks/TaskDetailProperties.test.tsx`). The boost's FAILURE arm kept `text-destructive` +
`role="alert"`, so F2 was resolved as a correction of *which* states are attention states,
not as a ruling that amber is wrong for failures. F1 (the dot's ink) and the `◉` above are
the owner decisions that remain. F2's finding body and its two Gaps entries above are
**left as written** — they are the dated audit record of the tree at `435aca14`, and this
paragraph is where the correction lives, per this file's own convention.

**What is deliberately NOT rewritten above.** F3's code block still shows
`SubagentStatusIcon.tsx:26    running subagent → LoaderCircle animate-spin text-warning`,
and the "Graded `consistent`" table still grades the subagent `running` / `completed` /
`failed` row as *"shape and hue both match the state"*. Both describe the tree this audit
read at `4fa1a9f3`, and both were true there. A dated record is evidence about the moment
it was written, not a mirror of the current tree: rewriting them would destroy the proof
that the amber spinner once looked defensible to a careful reader, which is the whole
reason this report exists. Read those two places as pre-fix. Everything else in this
amendment — and only there — describes the fix.
