---
status: retired
last-verified: 2026-12-01
verified-by: local code + computed WCAG ratios at `main` = `435aca14` (branch
  `feature/running-mark-neutral`) — 4 parallel researcher passes over `src/` and `docs/`,
  every contrast figure re-computed by hand from the hexes in `src/styles/*.css` with
  `src/lib/paletteTestKit.ts:179-193`'s own formula, and the affected vitest files run
  green (61 passed). NO running app graded anything.
task: tsk_529f6689-981b-49ff-9fda-da5d5c37a1f9
---

# The running mark's ink: which neutral, and what the card got wrong

> ## What changed since this reading
>
> The mark it reasoned about rendered on board cards, and the board is gone. The ink decision is still cited by the palette files.


**Settled question.** Card #59 records an owner decision — *a RUNNING mark is neutral, not
amber* — and instructs the implementer to copy the precedent at
`src/components/SessionStatusMark.tsx:123`. This report does not re-debate the decision.
It grounds the card's factual claims against the tree, and resolves the one thing the card
left undecided: **which neutral token**. The owner chose **`text-foreground` for both edits**
(2026-12-01), for the contrast reason in F2, not for the consistency reason the card gives.

## Executive summary

The decision is right and the two edits are real. The card is wrong on three load-bearing
points, and the measurement it omits changes what the fix should *be*:

1. **The precedent it names is a SELECTION ink, not a running ink.** `active` is which row
   you clicked, not whether work is happening. 3 of the 5 callers never pass it, so "copy
   it verbatim" yields `text-foreground-subtlest` on most surfaces.
2. **`text-foreground-subtlest` fails the WCAG 3:1 non-text bar in 2 of 6 light readings**
   (everforest-light 2.56, kanagawa-light 2.21). The card's recommended copy would fix the
   semantics and ship a contrast regression on the glyph it is meant to make correct.
3. **The amber spinner is *already* failing that bar in 5 of 6 light readings** — so
   de-ambring is a contrast fix, not only a semantics fix. That is a stronger argument than
   the one on the card, and it is the one to put in the PR body.

Plus: the card's "two docs call this step 12px and are wrong" is **refuted** (correcting
them would make them wrong), `STATUS_CHIP_STYLES` has **zero test coverage** so its edit is
silent, and **two durable records go false** that the card's deletion instruction does not
cover.

## Findings

### F1 — `SessionStatusMark`'s `ink` is a selection ink; copying it yields `subtlest`

`src/components/SessionStatusMark.tsx:123` is verbatim what the card quotes:

> ```ts
> const ink = active ? "text-foreground" : "text-foreground-subtlest";
> ```

But `active` is documented at `:86` as *"The session this mark's row/tab is about → the
brighter ink"*, and `SpaceTabs.tsx:529-532` says so out loud: *"`active` drives the INK
(rather than being the session's own activity)"*. It is orthogonal to `status`.

Three of the five production callers **never pass `active`**, so their running spinner is
`text-foreground-subtlest` always:

| Caller | Passes `active`? | Running ink |
|---|---|---|
| `spaces/SessionRow.tsx:184` | yes | `fg` iff row selected |
| `SpaceTabs.tsx:541` | yes | `fg` iff tab selected |
| `TaskCard.tsx:484` | **no** | **`subtlest`, always** |
| `tasks/TaskDetailProperties.tsx:120` | **no** | **`subtlest`, always** |
| `TaskDetailDialog.tsx:471` | **no** | **`subtlest`, always** |

And the test does not pin what the card implies it pins. `SessionStatusMark.test.tsx:128-130`
asserts `text-foreground` / `subtlest` on **`status="stored"`** — it is the selection test
(`it("takes the brighter ink for the ACTIVE session…")`). The running test, `:44-49`, asserts
`role="status"` and `animate-spin` and **nothing about ink**.

**Consequence.** "Copy it" is not a token choice, it is three token choices plus a new
`active` prop on a component that has no notion of selection. The owner's answer is the
single unconditional ink in F2.

### F2 — COMPUTED: the amber spinner already fails 3:1, and so does `subtlest`

The spinner is a 16px SVG glyph (`size-4`, lucide 24-viewBox at `stroke-width: 2`), so the
bar is **WCAG 1.4.11 non-text UI, 3:1** — not the text bar. The repo states that bar itself
(`src/lib/fileIconContrast.test.ts:7-9`: *"icon glyphs (16px, non-text UI), so 3:1 is the
WCAG non-text minimum"*).

Measured by hand from the hexes in `src/styles/*.css`, against each reading's own
`--color-panel` — the surface the subagent row actually paints
(`SubagentDelegatingCard.tsx:422`, `CodemodeCard.tsx:173,415`):

| Light reading | panel | `warning` (today) | `foreground` | `foreground-subtlest` |
|---|---|---|---|---|
| default-light | `#ffffff` | **2.9989** | ungradeable¹ | ungradeable¹ |
| ayu-light | `#ebeef0` | 3.24 | 5.81 | 4.24 |
| catppuccin-light | `#dce0e8` | **1.98** | 6.04 | 3.73 |
| everforest-light | `#fdf6e3` | **2.12** | 5.18 | **2.56** |
| kanagawa-light | `#d5cea3` | **2.29** | 4.66 | **2.21** |
| rose-pine-light | `#fffaf3` | **2.16** | 7.00 | 3.84 |

¹ `src/lib/palettes/default.ts:306-313` declares both `textUngradeable` — they alias Tailwind
v4 `oklch()` and have no hex reading in this repo. Do not quote a number for them.

**All seven dark readings pass on all three inks.** The defect is light-only.

Three things follow:

- **`text-warning` fails 3:1 in 5 of 6 light readings.** The running spinner is a live
  contrast defect today, in the same readings where the repo already records amber text as a
  defect. De-ambring fixes it. This is the argument the PR body should lead with.
- **`text-foreground-subtlest` fails 3:1 in 2 of them** (everforest 2.56, kanagawa 2.21).
  The card's recommended copy would trade one failing ink for another.
- **default-light's amber is 2.9989, not 3.00.** Three places record it as "measures 3.00"
  (`TaskCard.tsx:449`, `TaskCardReady.test.tsx:44`, `docs/features/session-ready-marker.md:364`)
  — rounding a sub-threshold value up into a pass. Not this card's job to fix; noted because
  it is the reason the amber spinner has never looked like a defect.

**Decision (owner, 2026-12-01): `text-foreground` on both edits.** It is the only neutral
that clears 3:1 on the glyph *and* 4.5:1 on the word in every gradeable reading.

### F3 — The chip word is a separate, genuine text defect, and `text-foreground` fixes it

`src/components/SubagentDetailHost.tsx:101-108` renders `{selected.status}` — the bare
lowercase word `running` — at `text-ui-xs`:

> ```tsx
> <span className={cn("shrink-0 text-ui-xs", STATUS_CHIP_STYLES[selected.status])}>
>   {selected.status}
> </span>
> ```

`text-ui-xs` is **10px** at the default UI font: `--text-ui-xs: calc(var(--ui-font-size) - 4px)`
(`src/styles/theme.css:18`) with `:root { --ui-font-size: 14px }` (`src/styles/base.css:42`)
and the Rust default `fn default_font_size() -> u32 { 14 }`
(`src-tauri/src/config/settings_types.rs:60-62`). It is user-settable in `[12, 20]`
(`src/lib/settings.ts:7-8`), so the real range is **8–16px**; every fixed px figure in prose
is a default-font claim.

This is the one place where `text-ui-xs` and the text-contrast defect meet, and the bar is
**WCAG 1.4.3 text, 4.5:1**. On its own surface (`bg-background`, `SubagentDetailHost.tsx:88`):

| Light reading | `warning` | `foreground` |
|---|---|---|
| default-light | 2.82 | ungradeable |
| ayu-light | 3.58 | 6.02 |
| catppuccin-light | 2.15 | 6.57 |
| everforest-light | 1.91 | 4.66 |
| kanagawa-light | 2.46 | 5.00 |
| rose-pine-light | 2.05 | 6.66 |

`text-warning` fails 4.5:1 in **all six**; `text-foreground` clears 4.5:1 in **all five
gradeable**. So the second edit fixes its case at its actual surface. (It does not fix that
ink generically — `foreground` still misses 4.5 on a chip/raised step in everforest 4.05 and
catppuccin 4.39, both already recorded as exemptions.)

The 2.12 Everforest figure the card cites **reproduces**: `#dfa000` on `#fdf6e3` computes to
**2.1240**. Note it is the card/plateau reading, not the worst — `src/lib/palettes/everforest.ts:481-485`
records 1.7582 on the chrome band with `expiresAt: 4.5`.

### F4 — REFUTED: "two existing docs call this step 12px and are wrong"

The card warns: *"Two existing docs call this step '12px' and are wrong at the default
font."* **There are exactly two `docs/` files containing `12px`, and neither names `ui-xs`
or any token at all:**

- `docs/features/session-ready-marker.md:362` — *"`text-warning` as 12px *text* is a recorded
  defect (2.12 Everforest light)"*
- `docs/research/ready-mark-siblings-attention-ink-on-states-that-are-not-attention.md:248`
  — same phrasing, forwarding to `WorkflowNodes.tsx:197-200`

Their 12px describes the **`text-ui-sm`** sites, which genuinely are 12px
(`theme.css:17`, `- 2px`): `TasksBoard.tsx:580`, `TaskDetailDialog.tsx:522`,
`tasks/TaskDetailProperties.tsx:100` — all `text-ui-sm text-warning`. **Do not "correct"
either doc to 10px**: that makes each wrong about the 2.12 measurement it anchors and
silently rewrites why the ready bell is a glyph. State 10px for *this* card's site only. If
a size token is ever added to those sentences, add the token name (`text-ui-sm`), not a
number. The same "12px" phrasing recurs in `src/` comments (`WorkflowNodes.tsx:197`,
`TaskCard.tsx:442,448`, `TaskCardReady.test.tsx:42`, `TaskCard.test.tsx:1284,1429`,
`WorkflowsCanvas.test.tsx:1297`) — same advice.

The size error is **inert for contrast** either way: WCAG ratios come from hexes, and 10px
and 12px are both "normal text" at the same 4.5:1 bar. Only becoming a glyph changes the bar.

### F5 — "Glyph, never a coloured word" does not claim global reach

`docs/features/session-ready-marker.md:361-364` is a bullet inside the ready mark's own
bullet list; every clause argues about *that* mark on `bg-card`. Its imperative title is
local scope. The only place the phrase becomes a cross-surface prohibition is
`docs/css-theme-tokens.md:155`, which invokes `"Glyph, never a coloured word"` as a general
rule and cites that file for it.

So the authority for edit 2 is **imported from a sentence that does not claim global reach**.
The decision is still right on its own terms (F3 — the word fails 4.5:1 in all six light
readings, which is a sufficient reason by itself). But if the rule is to be app-wide, that
bullet needs one clause extending its scope. The sibling research doc's Unresolved §2
(`:225-228`) already asks for exactly that sentence.

### F6 — Pins: the card's list is complete, with two omissions

`grep` over `src/**/*.test.ts(x)` finds 20 `text-warning` hits, **8 real assertions**, of
which **exactly 2 are reachable** from these edits:

| file:line | `it(...)` | Subject | Edit 1? | Edit 2? |
|---|---|---|---|---|
| `CodemodeCard.test.tsx:239` | "maps statuses to the row glyphs" | `StatusIcon` running glyph | **RED — edit it** | no |
| `CodemodeCard.test.tsx:430` | "keeps an unknown-status row running while the parent streams" | same glyph, `default:` arm | **RED — edit it** | no |
| `ChecklistPanel.test.tsx:80` | three-state indicators | `◉` | no | no |
| `SessionStatusMark.test.tsx:60` | waiting question mark | `?` glyph | no | no |
| `TaskCard.test.tsx:1288` | card waiting | `?` glyph | no | no |
| `TaskCardReady.test.tsx:126` | ready card glyph | bell | no | no |
| `TaskDetailDialog.test.tsx:1384` | "Ready" + BellRing | bell | no | no |
| `tasks/TaskDetailProperties.test.tsx:188` | ready claim | bell | no | no |
| `SidePane.test.tsx:752` | context 70–89% | the ramp (`contextRamp.label`) | no | no |
| `sessionConfig.test.ts:185,186` | `contextRampFor` | pure fn return | no | no |
| `WorkflowsCanvas.test.tsx:1302` | workflow node card | **negative** pin | no (goes more green) | no |

The bell, the `◉`, the ramp, and the three board notes are genuinely unreachable — separate
components, no shared import. **Do not widen.** The card's pin list is correct.

**Omission 1 — edit 2 has zero test coverage.** `STATUS_CHIP_STYLES` appears in exactly
three places repo-wide: its definition, an import, and one use. No test references it.
`SubagentDetailHost.test.tsx:81` and `:277` assert only `getByText("running")`. So edit 2
breaks nothing **and confirms nothing** — a silent edit. If the chip's ink is meant to
change, that needs a **new** assertion, not an edit to an existing one.

**Omission 2 — three passages cite the running mark's amber as precedent for the bell's
amber**, and go false after the fix:

- `src/components/SessionStatusMark.tsx:31-32` — *"the token the todo board's in-progress
  `◉` and `SubagentStatusIcon`'s running mark also wear"*
- `src/components/TaskCard.tsx:428` — *"`SubagentStatusIcon` already uses for running"*
- `src/components/TaskCardReady.test.tsx:31-32` — *"the attention ink this row already uses
  for the `?` and `SubagentStatusIcon` already uses for running"*

These are load-bearing **arguments**, not decoration: all three justify the bell's amber by
pointing at the running mark's amber. No gate catches this — the source-reading gates
`stripJsComments` before matching, and nothing greps these sentences.

**Baseline: green.** `npx vitest run CodemodeCard SubagentDetailHost SessionStatusMark
SubagentDelegatingCard` → **4 files, 61 passed** (`TMPDIR` on real disk). Add
`SubagentDelegatingCard.test.tsx:792` to the pre/post set: its subject *is* a `StatusIcon`
running glyph, but it probes `document.querySelector("svg.animate-spin")`, so it survives an
ink change and would only break if the spin were removed.

Suggested replacement for both pins (the order-sensitive substring form is what was there
today; the token-list form matches the house style in `TaskCardReady.test.tsx:125-126`
and is what this PR actually ships):

```tsx
const running = glyphClass(rows[0]).split(/\s+/);
expect(running).toContain("animate-spin");
expect(running).toContain("text-foreground");
```

**Why the split, restated because the first draft of this suggestion got it wrong:** a
single `toContain("animate-spin text-foreground")` on the unsplit string is still an
order-sensitive substring check, so it passes for `text-foreground-subtlest` — the exact
wrong ink this finding exists to prevent, and the one `SessionStatusMark` uses when a row
is unselected. Splitting first makes each assertion grade one whole token.

### F7 — Two more records go false; the deletion condition cannot be honoured as written

The card names one durable record and one deletion. There are three records and the
deletion is not executable by one card alone.

1. **`docs/css-theme-tokens.md` § "A mark's ink is a claim", the bullet** (`:144-157`) — the
   card's named target. It is **one unit for two cards** ("DELETE this bullet when both
   close") with **no per-half marker**, so the first closer must either leave a false "not
   yet built" standing or rewrite the bullet down to the surviving half — which is a
   rewrite, not the deletion asked for. Nothing in the tree records which half closed. It
   also calls itself *"a dated record"* while carrying **no date**; the date exists only in
   commit metadata (`435aca14`).
2. **The scope-limit paragraph, same section (`:135-142`)** — asserts app-wide that amber
   *"also sits … on `SubagentStatusIcon`'s running spinner"*. **False after this card**, and
   the deletion condition never mentions it. Deleting only the bullet leaves a false
   statement in the section above it.
3. **`docs/research/ready-mark-siblings-attention-ink-on-states-that-are-not-attention.md`** —
   **the record the card missed.** F3 (`:140-164`) is this exact decision, recorded as
   **open**: *"the two running-mark inks disagree with each other … One of them is wrong
   about what amber means"*, and Gaps §4 lists *"F3 (pick which running-mark ink is right)"*
   as an owner decision. This card closes it. `last-verified: 2026-12-01` needs re-stamping.

Also worth knowing before planning:

- **`STATUS_CHIP_STYLES` has zero `docs/` footprint.** Once the bullet is deleted, no doc
  names that constant or its rule.
- **`docs/css-theme-tokens.md` has no front-matter at all** (no `status:` / `last-verified:`),
  so its durable record carries no freshness stamp.
- **`docs/` is a Tailwind source.** `src/index.css:33` excludes only
  `docs/css-theme-tokens.md`; spelling a class name in prose in any other doc can add a
  declaration to the built stylesheet (the sibling branch measured +41 bytes). Verified here:
  `pnpm build` before and after this report is **byte-identical**
  (`index-Cc1udlHR.css`, 166,006 bytes, md5 `e1de7f81016d069ea3ae8c2b67d64b09`) —
  `text-foreground` and `text-foreground-subtlest` are already emitted from `src/`.
- **Expect a merge collision** with the sibling card in `docs/css-theme-tokens.md:135-157`
  and `docs/features/session-ready-marker.md` around `:356`. Whichever card lands second
  owns the bullet deletion and lands on top of the other's edit to the same 14 lines.

## Unresolved contradiction

`src/components/ChecklistPanel.tsx:139`'s amber `◉` is a **third** amber "work is happening"
mark that neither this card nor its sibling touches (pinned by
`ChecklistPanel.test.tsx:80`). After this card: the subagent spinner is neutral, the session
spinner is neutral, and the todo `◉` is still amber for the same meaning. F3's collision is
half-cleared and nothing in the tree records why the remainder is acceptable. The scope-limit
paragraph (`:139-141`) names the `◉` as a co-offender, so after this card it names the *only*
remaining one — worth one clause saying that is deliberate, or a follow-up card.

## Gaps

- **No running app graded anything.** Every figure here is read-from-source or computed from
  hexes. The sibling doc's own lesson is that only a human looking at the live board caught
  the green tick, and no contrast gate can see an ink's *meaning*. Before the ink is called
  settled, one glance at a running subagent in light and dark, in every palette, is the only
  instrument that grades the claim this card is making.
- **Default light/dark `text-foreground` is ungradeable** (`default.ts:306-313`), so the two
  most-used readings have no machine-graded number for the chosen ink. The nearest available
  figures are hand-measured and mutually inconsistent (`TaskCard.tsx:444` says 2.36/2.18 for
  `subtlest`, `WorkflowNodes.tsx:180` says 2.38/2.18, and neither reproduces from
  `theme.css:527,687`). Do not quote any of them as verified.
- **The `bg-selected` surface is not graded anywhere.** The sidebar row paints `bg-selected`
  (`SessionListRow.tsx:164`) while the graded `selected:` surface is `color-card-selected`, a
  different token with zero `src/` consumers.
- **`text-warning` as amber text at 10px exists at two more sites** not in the docs'
  three-site list: `SubagentDetailHost.tsx:116` and `SubagentDelegatingCard.tsx:521` (both a
  `MutedCaption` overridden to `text-warning`, the issue-#47 *resolve-miss* caption — a word,
  not a status mark, and out of scope here).

## Next step

Plan from this report, in this order: **(1)** both edits to `text-foreground` in
`src/components/SubagentStatusIcon.tsx:10` and `:26` (one file, both sites — leaving one
amber is the failure this report exists to prevent); **(2)** the two `CodemodeCard` pins at
`:239` and `:430`; **(3)** a **new** assertion for the chip, since none exists; **(4)** the
three prose passages in F6 and the scope-limit paragraph in F7; **(5)** F3 in the sibling
research doc from open to decided; **(6)** the bullet — rewrite to the surviving half if the
sibling card has not landed, delete only when both have. Resolve the `ChecklistPanel` `◉`
question in the Unresolved section before or alongside step 4.
