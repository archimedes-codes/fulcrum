---
status: current
last-verified: 2026-12-04
verified-by: >-
  ORIGINAL PASS: web research against primary sources (W3C normative + Understanding docs, vendor
  theme docs and shipped token files, six palette upstream specs) plus local measurement through
  src/lib/paletteTestKit.ts across 13 readings, measured at HEAD 9ee79c22.
  AMENDMENT PASS, same date: this file landed byte-identical from the research session that produced
  it and has been deliberately edited since, so its front-matter no longer claims one provenance.
  Re-checked at the commit that records ADR 0131 — the accent decision this doc's §7 feeds — and what
  was re-checked is locators and counts, not measurements: §6's two line-number anchors into
  docs/features/palettes.md (both true at the 9ee79c22 pin; the accent bullet above them grew by a net
  31 lines, so at the ADR 0131 record commit both old anchors pointed elsewhere), §6's
  row count, the deleted docs/features/dracula-palette.md citation in Evidence, §8 item 4's count, and
  §8 item 5, now resolved by ADR 0131. NOTHING in §2, §3, §4, §5, §7 or the Alucard table was
  re-measured by the amendment — those figures remain the 9ee79c22 measurements above.
task: tsk_c06189d2-5ccc-4c95-96ee-e144db89dcdf
issue: https://github.com/archimedes-codes/archimedes/issues/246
---

# Surface separation: the fallback ADR 0096 assumed does not exist

> ## A note on the citations below
>
> This reading cites files the mail-app documentation pass deleted — `ChatStream`, `SpacesList`,
> `TasksBoard`, `TaskDetailDialog`, `PermissionReport.tsx`, `AgentRow.tsx` — so any LINE-NUMBERED
> citation into them is stale, and a reader following one lands on nothing. Its `status:` stays
> `current` because the FINDING outlives the file: the mechanism it measured is elsewhere or is
> still live. Re-check a path before trusting one here.


> **Scope note.** This card opened as "`--color-accent` is illegible in every light reading."
> Mid-session the owner widened it: the real complaint is that **elements in the chat have nowhere
> near enough contrast on their background colours**. The accent was re-scoped to a line item inside
> the wider surface question. Both halves are here; §7 is the accent.

## Executive Summary

Three findings, and the middle one is the reason the other two matter.

1. **No standard governs adjacent background fills.** There is no normative WCAG criterion for the
   contrast between a card's fill and the surface it sits on, in WCAG 2.1, 2.2, or the WCAG 3 draft.
   A 3:1 surface-fill floor would be a design-quality gate with **zero normative backing**, and citing
   SC 1.4.11 to justify one misquotes that criterion's scope (§2).

2. **This app's fill deltas are industry-normal.** Material 3's *published* tonal surface ladder is
   **1.04:1–1.50:1**. Measured across all 13 readings in this tree, this app's inter-group ladder hops
   are **1.017–1.314**. Nobody in the survey ships bigger. The axis everyone actually puts a number on
   is the **border** — Primer's is 3:1, and it is the only published figure of its kind found (§3).

3. **Which is exactly where this app is broken.** ADR 0096 permits collapsed surface steps on one
   explicit condition: separation "falls back to the `border-border` that cards and columns already
   carry." **On the transcript that fallback does not exist.** `ToolCallCard.tsx` and `ChatStream.tsx`
   contain zero `border` occurrences; `MessageBubble.tsx:309` says "NO border (asked for)"; and in the
   boot default `.theme-default-dark`, `--color-border` is the page hex itself, so every seam token —
   including `--color-card-border`, which aliases it — is **1.000 against the surface it draws on** (§4).

**Recommendation** (§8, owner-endorsed): **fix the seam, not the hexes.** Do not re-hue 143 default
values, do not invent a 3:1 fill gate. Give the transcript elements the boundary the industry puts its
number on, and give palettes authority over that seam — which today they do not have.

---

## 1. The settled question: what the ladder already decides

Before any of this can be read, the constraints. Five things are **settled** and this report does not
re-open them; each is cited to the record.

| Settled | Source |
|---|---|
| Design the ladder against Dracula's four steps; a palette that collapses a step **degrades** | `docs/decisions/0096-the-surface-ladder-is-designed-against-dracula.md` |
| **A collapsed step is not a bug to fix in the palette** — "the fix is the border that is already there, not a palette edit" | ADR 0096 |
| The Default palette is frozen; its colours were deliberately **not** re-tuned because "no target reading was ever agreed" | `docs/features/palettes.md`; `paletteCompleteness.test.ts` (`leaves the default blocks untouched`) |
| Light ladders may plateau at their top group; the plateau is a **ceiling, not a defect** | `docs/decisions/0105-light-ladders-plateau-at-the-top-and-ladder-groups-are-per-palette-data.md` |
| Alpha is refused on surface tokens — a translucent surface "has no luminance of its own" | ADR 0105 |

Also settled and load-bearing here: **do not invent a hex to clear a floor in a transcribed palette.**
The spec-fidelity gate rejects it by name, and the reason is on record per palette — Kanagawa's
`kanagawa.ts` records "the scheme's three deepest rungs differ by about two percent and that IS the
scheme."

## 2. Is there a standard for adjacent fills? No.

**Verified from W3C primary sources.**

SC 1.4.11 Non-text Contrast has a closed two-clause scope:

> "The visual presentation of the following have a contrast ratio of at least 3:1 against adjacent
> color(s): **User Interface Components** — Visual information required to identify user interface
> components and states… **Graphical Objects** — Parts of graphics required to understand the content…"

There is no third clause for surfaces. The glossary defines a *user interface component* as "a part of
the content that is perceived by users as a single **control** for a distinct function". A chat bubble
is not a control.

The **Boundaries** section is the most directly damaging passage for a surface-separation requirement:

> "This success criterion **does not require that controls have a visual boundary** indicating the hit
> area… a border or other indication of the overall boundary of the hit area is not required, and is
> therefore **not subject to non-text contrast requirements**."

And explicitly, on fills:

> Figure 15: "**Not in scope:** The change of background within the component is not in scope of
> non-text contrast."
> "additional author-supplied visual treatments for hover are not 'required to identify' the hover
> state. Those treatments **can be considered supplemental and do not themselves need to contrast 3:1
> against the background**."

Text is a different matter and is fully in scope: **1.4.3 = 4.5:1** (3:1 large text, where "large" is
18pt/14pt-bold ≈ **24px / 18.5px**), **1.4.6 = 7:1**. Everything in this transcript is under 24px, so
4.5:1 is the operative text number. The "incidental" exemption is narrow — `pure decoration` means text
whose words "can be rearranged or substituted without changing meaning", which excludes timestamps,
muted captions and placeholders. **Brand/palette fidelity is not an exemption**: "text that has
insufficient contrast due to corporate identity or brand guidelines is not exempted."

**WCAG2ICT** applies 1.4.11 to desktop software "directly as written", so none of this changes for a
Tauri app.

**The standards world's nearest neighbours — all of them something else:**

| Instrument | What it actually governs | Number | Status |
|---|---|---|---|
| 1.4.11 UI-component clause | A control's identifying/state info | 3:1 | Normative AA — **not** surface separation |
| 2.4.13 Focus Appearance | Focus indicator area + change | ≥2px perimeter **and** 3:1 | Normative **AAA**, focus only |
| WCAG 3 "Graphical object contrast sufficient" | Graphics required to understand content | **none published** — the draft reads "@@[contrast measure to be determined]" | Working Draft, "Developing" |
| WCAG 3 "Visual depth not relied on" | Elevation-as-meaning | n/a — demands a **non-visual backup, not a ratio** | Working Draft |
| LVTF "Alternative themes" guidance | Dark/high-contrast themes | **no number** | Non-normative, group inactive |
| APCA Lc 45 / Lc 30 / Lc 15 | Graphic objects by size and semantic weight | see below | Not a W3C requirement |

**APCA** gives Lc 45 (fine-detail pictograms), Lc 30 ("large/solid semantic… non-text elements"), Lc 15
("non-semantic non-text that needs to be discernible… dividers… **Designers should treat anything below
this level as invisible**"). Lc 15 is the only number that could describe a card edge, and it is a
*discernibility floor*, not a separation target. Its author states the category directly:

> "**(UX) Aesthetic Contrast** — Simply anything that is purely decorative, non-readable, not needed for
> understanding content. It can include contrasts that may be helpful for organizing content but are not
> strictly necessary. **These have no standard** other than to not distract nor interfere…"

APCA's polarity asymmetry is also worth knowing before quoting a dark-mode ratio as evidence: it claims
"WCAG 2.x contrast cannot be used for guidance designing 'dark mode'", because WCAG **overstates**
separation on dark backgrounds. So this app's dark-reading ratios are conservative, not flattering.

**Verdict: a surface-separation floor is a design-quality gate. Label it as one.** The repo's existing
language is mostly careful ("3:1 UI floor", "3:1 glyph floor"), but `docs/features/session-ready-marker.md:365`
("a 14px stroked mark is WCAG non-text UI (the 3:1 class)") is the phrasing that drifts toward the
misreading; extended from a glyph to a fill it is wrong.

**One genuine normative exposure this research did find**, and it is not the bubble fill: if a
selectable row's **selected state** is carried *solely* by a fill, the state clause of 1.4.11 applies
at 3:1. That is `--color-card-selected` / `bg-selected` territory, and it is where an auditor would
push. Mitigated in practice where a glyph or label colour also changes.

## 3. What themeable software actually does

**Verified from vendor primary sources.** The survey covers VS Code, GitHub Primer, Material 2→3, Zed,
JetBrains, Obsidian, Slack.

### The fill deltas everyone ships are tiny

**Material 3** publishes its tonal surface roles. Computed with WCAG relative luminance against the
base `surface` tone:

| role | light tone | vs surface | dark tone | vs surface |
|---|---|---|---|---|
| surface | 98 | — | 6 | — |
| container-lowest | 100 (white) | 1.05 | 4 | 1.04 |
| container-low | 96 | 1.05 | 10 | 1.08 |
| container | 94 | 1.11 | 12 | 1.13 |
| container-high | 92 | 1.17 | 17 | 1.29 |
| container-highest | 90 | 1.23 | 22 | 1.50 |

**Material 3 publishes no contrast ratio between any two of these.** The most widely implemented
elevation system in production ships card-on-surface separations of **1.05–1.50:1**.

**Measured in this tree** (own instrument, this session): inter-group ladder hops are
`default light 1.058 / 1.035 / 1.073 / 1.062`, `dracula dark 1.098 / 1.109 / 1.208`,
`kanagawa dark 1.020 / 1.021 / 1.058 / 1.156 / 1.194`, `ayu light 1.106 / 1.010 / 1.017 / 1.026`,
`everforest light 1.314 / 1.058 / 1.086 / 1.046 / 1.063`. **Same band as Material**, occasionally
tighter. This is not an outlier app.

**Material 2 → 3, the reversal.** Material 2 encoded elevation as an overlay alpha, reproducible from
the shipped formula in `ElevationOverlayProvider.java`:
`alphaFraction = (4.5 * log1p(elevationDp) + 2) / 100` → 1dp 5.12%, 8dp 11.89%, 24dp 16.48% — i.e.
**~1.12:1 at 1dp, ~1.6:1 at 24dp**. Material 3 replaced it: "Surface with elevation overlay has been
replaced with tonal surface colors… maintenance to the elevation overlay has been discontinued."

**Read the stated reason carefully, because it is easy to over-read.** Google says tint was bound to
the wrong axis — "dedicated surface color roles that are **no longer tied to elevation**", chosen "based
on the **containment needs** of their products". Google does **not** say the deltas were too small. The
replacement's deltas are no bigger (§table above). The lesson is *name a containment role, pair it with
an outline* — not *widen the step*.

### The mechanism everyone uses for a guaranteed boundary is the border

- **Primer** (the only hard number found anywhere): "**Borders communicate the boundaries of an input,
  and are considered non-text contrast… Borders of an input must meet a contrast ratio of 3:1.** This is
  calculated by the border's computed color value compared to the computed background color the input is
  placed on." And: "**Inputs without visible borders must use their background color instead.** In this
  case, the required contrast ratio is **3:1**, with the computed input background color and the color of
  the background of what the input is placed on." Buttons are explicitly exempt.
- **Primer's high-contrast rule** states the fallback exactly: "**If a softer background color must be
  used, make use of borders around elements to increase contrast.**" Its cards are *same fill as page +
  hairline border + resting shadow*; there is no elevation-with-fill ladder at all.
- **VS Code**'s designated remedy is `contrastBorder` — "An extra border around items across the UI to
  increase the contrast". Its newest card abstraction is `surface.background` + `surface.border` + a
  distinct `modernUI.shellBackground` behind it. **Its chat ships both** `chat.requestBubbleBackground`
  *and* `chat.requestBorder`, plus a nested `chat.requestCodeBorder`.
- **Zed** names the problem better than anyone: `element.background` is "the background of an element
  that **should have a different background than the surface it's on**… For an element that should have
  the **same** background as the surface it's on, use `ghost_element_background`" — and pairs every
  surface rung with `border` ("usually a high contrast color") and `border.variant`.
- **Obsidian** names the relationship outright: `--background-primary-alt` = "**Background for surfaces
  on top of primary background**" (measured 1.06–1.27) plus `--background-modifier-border` hairlines.

Nobody in the survey separates a message/card from its container by typography or layout alone.

### Nobody gates themes on surface separation

| Vendor | Validation on theme colours | Surface-separation rule |
|---|---|---|
| VS Code | Hex format + one transparency regex; derives many colours itself | **None.** No published "keep panels distinguishable" guidance |
| GitHub | Applies 3:1 to its **own components'** input borders | Explicitly exempts its own themes: "**All Day and Night sub-themes do not need to meet WCAG color contrast requirements**" (G174); Dark Dimmed is *deliberately* low-contrast |
| Zed | JSON schema, **zero** `pattern`/`minimum`/`maximum` on colours | "These are **suggestions, not requirements**" |
| JetBrains | Hex format only | None published |
| Obsidian | Automated review exists | Published criteria are files/metadata/versioning; **no colour criterion** |
| Slack | No theme-author surface at all | n/a |

GitHub holding nine of its own themes exempt is the strongest available evidence that a mature vendor
considered this gate and declined it. Zed's maintainers describe the failure mode this card is about —
"Change one color, and you're suddenly playing whack-a-mole with readability issues across your entire
interface" — and their answer is **tooling and recommended links**, explicitly not requirements.

## 4. The real defect: ADR 0096's fallback is false on the transcript

This is the finding. Everything above is context for it.

**The claim** (`ADR 0096`): a palette that collapses a step degrades "with separation falling back to
the `border-border` **that cards and columns already carry**." ADR 0105 narrowed which palette's tables
the gate grades and left this layout premise standing.

**What the transcript elements actually carry** (verified this session):

| Element | Border? | Token | Fill |
|---|---|---|---|
| `MessageBubble.tsx` user band | **NONE** — `:309` "NO border (asked for)" | — | `bg-composer` |
| `ToolCallCard.tsx` | **ZERO `border` occurrences in the file** | — | `bg-panel` (`:99`) |
| `ChatStream.tsx` | **ZERO `border` occurrences** | — | `bg-chat` (`:594`, `:642`) |
| `SubagentDelegatingCard.tsx` | `border-t border-border/40` between rows only | `border-border` @40% | `bg-composer` |
| `CodemodeCard.tsx`, `FileSummaryCard.tsx`, `DiffBlock.tsx` | yes | `border-border` | `bg-panel` / `bg-card` |
| `chat/ComposerRow.tsx` | **NONE**, pinned borderless by test | — | `bg-composer` |

Three gaps, all load-bearing:

1. **The three most-used surfaces in the transcript carry no border at all** — the message band,
   `ToolCallCard`, and the composer island. Two of them are pinned borderless *by test*, so this is not
   drift. For those, "the border that cards and columns already carry" describes a border that does not
   exist. The only thing separating them from their container is geometry (`m-1`, `rounded-xl`).
2. **Not one transcript element uses `border-card-border`.** ADR 0096's amendment re-routed the seam
   token onto 17 non-test components — `TaskCard`, `ui/card.tsx`, onboarding — and **zero** transcript
   components. The seam ADR 0096 carefully tuned is not the seam the transcript draws. **The premise was
   written from the Task board and is true there.**
3. **Where the fallback border does exist, it is often the fill itself.** Verified in this tree:

```
.theme-default-dark {
  --color-background: #161616;
  --color-frame:      #161616;
  --color-border:     #161616;   /* == the page, and the chrome */
  --color-card-border: var(--color-border);   /* == the page */
}
```

   In the **boot default**, every resting seam is the page colour: 1.000 against the page and the frame,
   1.278 against the card fill, 1.111 against the panel. `FileSummaryCard` wears
   `border border-border bg-card`; in `.theme-dracula-dark` `--color-border` is `#343746`, which **is**
   `--color-card` → **1.000**. Same collision in `.theme-catppuccin-dark` (`#313244` = `card`). The
   fallback is a no-op on the very card that carries it.

   **`--color-input-border` is `var(--color-border)` in all 13 readings** — never independently tuned in
   any palette. It is the one seam token with **zero per-palette authority**, which is why the composer
   island had to opt out per *component* rather than per palette.

**Measured cost of a seam gate** (this session, 39 seam/host pairs across 13 readings, threshold 1.10):
**2 fail** — `ayu dark` card-border on card 1.078, `catppuccin light` card-border on card 1.076. The
`default dark` border-vs-page case is **not** caught by that pair set, because `border` is not a member
of `SURFACE_TOKEN_PATTERN` and is graded nowhere (§5).

## 5. Why the suite cannot see any of this

- **The ladder gate asserts order, never magnitude.** `paletteTestKit.ts`:
  `require(plateauAllowed ? at >= prev : at > prev, …)` on raw `lumOf` — no epsilon, no ratio. Within a
  group, `distinct.size <= 1` **asserts byte-equality**; that is what declaring two tokens in one group
  *means*. So `--color-composer == --color-background` is not a tolerated accident, it is the sanctioned
  idiom: **9 of 13 readings do exactly that** (ayu ×2, catppuccin ×2, dracula, everforest ×2, kanagawa
  ×2), and it is recorded as intentional in four independent places ("that is the point of naming
  regions").
- **The `at === prev` → `"level with"` branch has no test that can produce it.** Verified:
  `grep -rn 'level with' src --include=*.test.ts` → no hits. All four ladder mutation fixtures produce a
  *darker* step, never an equal one.
- **ADR 0105's light-plateau allowance is unreachable on real data.** Re-implementing the predicate over
  all 13 readings' `ladderGroups`: every inter-group sequence is strictly ascending (`>`), including
  `default light`, whose plateau lives entirely *inside* one group. The rule is currently dead code; it
  becomes load-bearing only if someone splits a plateau into two equal groups.
- **No gate measures a border's contrast against the surface it draws on.**
  `SURFACE_TOKEN_PATTERN` (`paletteSpec.ts`) is
  `/^color-(background|background-win-alt|chat|inspector|composer|frame|header|panel|card|popover|popover-header|input|input-focused|tab|tab-active|menu|menu-hover|toast|tooltip|tooltip-tag|secondary|tag|context-track|terminal-bg)$/`
  — verified: **no `border`, no `surface` alternative.** `color-border` appears only in
  `themeTokens.test.ts`'s hex-*equality* collision list and as a pinned Dracula literal. This is the gap
  that let §4's regression through.
- **`--color-surface` / `--color-surface-hover` / `--color-hover` are outside every gate.** Declared only
  in `theme.css`, in the frozen `INHERITED` census so no palette may restate them, and absent from
  `SURFACE_TOKEN_PATTERN` — and per ADR 0105 an alpha surface would be refused a ladder slot anyway.
  Every dark reading therefore shares one `.dark` white overlay (5% / 10%), measured at **1.06–1.16**
  against its own page. Consequence: `hover:bg-surface-hover`, the app's **only** row-hover affordance,
  is **the same physical colour in all six dark palettes**.
- **The closest anti-collapse test names the wrong tokens.** `slabFloatSeparation.test.ts` asserts
  `--color-card` and `--color-panel` differ from `--color-background` across all 13 readings — real, and
  it caught the `bg-chat` pill bug — but it does not touch `composer` or any other pair.

## 6. A related, verified doc-rot finding

**Five** durable statements are **false in the tree today**, and none of the five changes was recorded
when this section was written. They split **three about borders** and **two about the accent** — and the
accent pair is not a footnote, it is the evidence §7's decision rests on, so a fix that follows "the
three stale border statements" literally leaves the two that mattered most. The split is named here so it
survives the table, and the two **accent** rows carry a "**Fixed:**" clause in their "Reality now" cell
recording what closed them (ADR 0131); the three **border** rows carry no such clause, because they are
still open and §8 item 4 still asks for them.

| Statement | Where | Reality now |
|---|---|---|
| "`--color-border` is 2.51 on panel and 2.05 on card… `#6272a4` clears the 3:1 UI floor on the page (3.03)" | the Dracula **"Contrast ceilings"** bullet in `docs/features/palettes.md` — the bullet that opens "`--color-border` is 2.51 on panel and 2.05 on card — by spec instruction" | Dracula's border is `#343746`, which **is** `--color-card`: **1.000** on card, 1.208 on the slab, 1.339 on the page |
| "`--color-popover-border` aliases `--color-border` (Comment `#6272a4`)" | `src/styles/dracula.css:87` | Alias survives; value is now `#343746` |
| "in Dracula — **the only palette whose `--color-border` is opaque**" | `src/components/settings/primitives.tsx:32-33` | False twice: default dark's is opaque too, and Dracula's is the *card* step, not the page step |
| "each Palette's light `--color-accent` **against its own page**: … everforest **3.13**" | the accent bullet in `docs/features/palettes.md`'s Open follow-ups (now the **CLOSED (ADR 0131)** bullet, which quotes the "3.13" it is retracting) | 3.13 is Everforest light's figure on **panel** (`#fdf6e3`); on its own **page** (`#efebd4`) it is **2.81**. The other five figures in that list are page values, so the list mixes two surfaces under one label. **Fixed:** the bullet was rewritten to grade the two planes the label actually sits on |
| "`SubagentDelegatingCard.tsx:438` renders the thinking level with `text-accent`, and that is the token's **ONLY** consumer in production" | the same accent bullet in `docs/features/palettes.md`'s Open follow-ups | There are **two** non-test consumers, and the cited line has moved. Locate by `className: "text-accent"`, not by path:line. **Fixed:** ADR 0131 retired the role, both sites now use the neutral caption ladder, and neither is cited by line number |

**Cause**, by blame: `c888a73b` ("loads of design fixes") moved every palette's border to a dark neutral
— and moved `.theme-default-dark --color-border` from `rgba(255,255,255,0.1)` to `#161616`, creating the
page-equality in §4. `73b0bdd4` ("lots more touchups") moved several again. **Both commits touched zero
`docs/` files.** The only test edit was a pinned literal.

This is the same silent-pass class the card already tracks separately (the identity-hue gate's
hardcoded `LIGHT_BG = "#f8f8f8"`, `fileIconContrast.test.ts:283`) — different token family, same failure
shape: **nothing grades a border, so a border may be moved to invisibility with no signal.**

## 7. The accent, as the line item it turned out to be

> **STATUS — this line item is decided.** §7's findings went to **ADR 0131,
> `docs/decisions/0131-the-accent-is-not-a-text-colour.md`**, which **retired the accent-as-text role**
> rather than re-tuning it, and re-hued the two role violations named in finding 3 below. The hexes and
> ratios in this section are the measurements that decided it, taken before that change, and are left as
> measured; §8 item 5 is closed by the same ADR. Where this section says a hue "sits at L\* …", that is
> the value it had when it was still painted as text.
>
> **Read this first: "no light reading" is about this app's registry, not about the palette family.**
> Six of the seven palettes ship a light reading *in this app*; Dracula does not, because
> `palettes.ts` declares it `modes: ["dark"]`. That is a registration fact, not a fact about Dracula.
> **Dracula does have an official light variant — Alucard** — and this repo already knows it:
> `docs/decisions/0027` states "There IS an official light variant, Alucard Classic", and
> `docs/features/palettes.md` carries it as **deferred, not rejected**. It is excluded from the six-reading
> count only because it is not registered. It matters below precisely because it is the one family in this
> set whose maintainers authored a light reading themselves — and what they did with their accent hues
> there settles the card's central question.

The card's premise — "six authors independently made the same mistake, or the role does not belong at
body-copy contrast" — has a clean answer: **the role is wrong.**

Re-measured at this HEAD with the kit's own resolver (accent on page / on panel):

| Reading | accent | on page | on panel | L\* |
|---|---|---|---|---|
| rose-pine light | `#f4ede8` | **1.06** | 1.12 | 94.2 |
| catppuccin light | `#dc8a78` | **2.17** | 2.00 | 65.6 |
| default light | `#bd93f9` | **2.27** | 2.41 | 68.4 |
| ayu light | `#22a4e6` | **2.65** | 2.40 | 63.8 |
| everforest light | `#3a94c5` | **2.81** | 3.13 | 58.1 |
| kanagawa light | `#4d699b` | **3.72** | 3.46 | 44.3 |
| *all 7 dark readings* | — | *6.41–13.86* | *6.34–14.80* | *63–91* |

**Verified findings:**

1. **No palette spec documents an accent-as-body-text role.** Dracula and Kanagawa have **no accent
   token at all** (the word "accent" appears once in the Dracula spec, about focus rings; zero times in
   Kanagawa's colour tables). Everforest's "accents" row is the seven syntax hues. Rosé Pine's Accent
   table has a *Usage* column and no foreground claim.
2. **The two that do name one define it as a FILL.** Ayu ships `common.accent.tint` **plus a paired
   `common.accent.on`** ink. Catppuccin's own General Usage table says "**On Accent | Base**" — accents
   are surfaces you write Base on — and documents `rosewater` only as **Cursor / Macros / color17**, never
   as text.
3. **Two are role violations independent of any ratio.** `rose-pine.css:464` sets the light accent to
   `#f4ede8`, which is Rosé Pine's `highlightLow` — documented "cursor line", "current line background",
   "subtle row striping". **A background token painted as text.** `catppuccin.css` paints `rosewater`
   (cursor) as text in both readings. HIG states the rule directly: "**Avoid redefining the semantic
   meanings of dynamic system colors… don't use the `separator` color as a text color.**"
4. **Every system that ships accent-as-text holds it at L\* 40–46.** M3 `tertiary` = tone 40, L\* 40.0,
   6.15 on surface; Primer `fgColor-accent` L\* 45.9, 4.88–5.19; Fluent `colorBrandForeground1` L\* 44.9,
   5.38; Bootstrap `{color}-text-emphasis` L\* 19.1, 13.51. **Four of these six sit at L\* 58–68**
   (default 68.4, catppuccin 65.6, ayu 63.8, everforest 58.1), rose-pine sits at 94, and the sixth —
   kanagawa `#4d699b` at **44.3** — lands **inside** the band. That is not a footnote to this finding,
   it is its limit: kanagawa clears the hue test and still read **3.72** against its own page — and for
   this reading that figure is also its composer plane, since `--color-composer` is declared `#dcd5ac`,
   the page hex (the table at the head of this section grades it as "on page") — so the band is
   necessary and not sufficient. What the band buys is a
   legible **interactive** accent; it is not a licence to paint de-emphasised metadata, and both
   consumers here were de-emphasis metadata.
   **Dracula is the only one of the six that publishes a documented light variant — Alucard — and it
   re-darkens *every* hue into exactly that band** (verified against the official
   `dracula/dracula-theme` palette table, measured with this repo's own luminance maths):

   | hue | Classic | L\* | Alucard | L\* | ΔL\* | Alucard on `#f8f8f8` |
   |---|---|---|---|---|---|---|
   | Purple | `#bd93f9` | 68.4 | `#644ac9` | 40.9 | −27.5 | **5.88** |
   | Cyan | `#8be9fd` | 87.4 | `#036a96` | 42.0 | −45.4 | 5.64 |
   | Green | `#50fa7b` | 87.7 | `#14710a` | 41.2 | −46.5 | 5.82 |
   | Orange | `#ffb86c` | 80.0 | `#a34d14` | 43.0 | −37.0 | 5.45 |
   | Pink | `#ff79c6` | 68.8 | `#a3144d` | 35.6 | −33.2 | 7.15 |
   | Red | `#ff5555` | 60.3 | `#cb3a2a` | 46.8 | −13.5 | 4.73 |
   | Yellow | `#f1fa8c` | 95.6 | `#846e15` | 47.1 | −48.5 | 4.68 |

   Every Alucard hue lands at **L\* 35.6–47.1** — the design-system accent-as-text band — and **all seven
   clear 4.5 on the default-light page**, where the app currently paints the *dark* hue `#bd93f9` at 2.27.
   This is the same palette family, authored light, doing the thing this card is asking six other palettes
   to do.
5. **The token's shape is the one no surveyed system uses.** All five systems ship either a paired
   `on-accent` ink, a separate darker `-text-emphasis` token, or both. This app has a **text-only accent
   with no paired ink**, consumed by exactly **two** `text-accent` sites (`SubagentDelegatingCard.tsx:189`,
   `SubagentDetailHost.tsx:181` — note: **two**, not the one the card states), both tiny metadata labels
   sitting beside `text-foreground-subtle` siblings. **And in every surveyed system the accent is an
   emphasis/interaction colour; de-emphasis is always a separate neutral ladder.**

**Counter-evidence, reported fairly:** Material 3, Fluent and Primer **do** use the accent as text
(M3's text-button label is `primary`; Primer's is "Accent text for links and interactive elements"). So
"accent is never a text colour" is **false**. What is true is narrower and more useful: where an accent
is text it is (a) at **L\* 40–46 in light mode**, (b) used for **interactive/emphatic** labels, not
de-emphasised metadata, and (c) paired with an on-accent ink for the fill case. **This token violates
(b) and (c) in every reading** — no consumer was interactive and there is no paired ink anywhere in the
app — **and (a) in five of the six**; kanagawa is the exception that proves the shape of the rule, since
it satisfies the hue band alone and still read 3.72.

**Do not** let a sweep pattern-match on the old `#001d3d`: `--color-interaction-ask-surface` legitimately
carries dark tints as *fills* (now `color-mix` per-palette), and `--color-accent` is in
`MEANINGFUL_TOKENS`, so any new hex must stay distinct from the status set, diff/interaction hues,
`brand`, `primary`, the thinking ramp, the row pair, `film-glyph` and `border`.

## 8. Recommendation — fix the seam, not the hexes

Owner-endorsed as a design direction, not a finding.

**Why not the fills.** Re-hueing to clear a 3:1 fill floor would (a) chase a requirement no standard
asserts, (b) put this app *outside* the band every mature system ships — Material 3's widest step is
1.50:1, well under 3:1, (c) violate the spec-fidelity gate by inventing hexes in transcribed palettes,
(d) violate the frozen default blocks, and (e) re-decide ADR 0096/0105 on no new evidence.

**Why the seam.** It is the mechanism every surveyed vendor uses when a boundary must be *guaranteed*
perceivable, it is the only place anyone publishes a number (Primer 3:1), it is what ADR 0096 already
promised, and ADR 0096 explicitly says the fix for a flat reading "is the border that is already there,
not a palette edit" — **the border is simply not there on the transcript.** It also respects the W3C
LVTF guidance, which recommends borders over shadows precisely because "background colors may go away"
across themes.

Concretely, in priority order, as decisions for the next session — not a plan:

1. **Give the transcript elements a real seam.** `ToolCallCard`, the composer island, and the message
   band are the three surfaces with neither a fill step nor a border in 9 of 13 readings. `slabFloatSeparation.test.ts`
   already establishes the precedent of pinning the *component* affordance rather than trusting the palette.
2. **Give palettes authority over the seam.** `--color-input-border` is `var(--color-border)` in all 13
   readings and `--color-card-border` in 5 — so a palette literally cannot express "my seam is not my
   page". Note ADR 0096's warning: a new `--color-*` token enters the declaration arithmetic and the
   frozen-blocks gate, so "a colour decision becomes a five-layer CSS change". Prefer re-authority over
   new tokens.
3. **Grade the seam.** Add the missing gate: a border token's contrast against the surface it draws on.
   Cost measured: 39 seam/host pairs, **2 fail today** at 1.10. This is the gate whose absence let §6's
   regression through silently. Observe it failing first.
4. **Fix the remaining stale doc statements** in §6. The table carries **five** rows — three about
   borders and two about the accent — and the split must be followed, not the total: the two **accent**
   rows are closed by ADR 0131 (see §7's status note), the three **border** rows are still open here.
   And record the
   `--color-border == --color-background`
   equality in default dark, which appears **nowhere** in `docs/`.
5. **Decide the accent's role, then its hexes.** **This item is now decided: ADR 0131,
   `docs/decisions/0131-the-accent-is-not-a-text-colour.md`, retired the accent-as-text role outright
   rather than choosing between the two options below, and re-hued the two readings whose accent was not
   a text hue in its own spec at all — so this line item is closed and the rest of this list is not.**
   The choice was *retire `text-accent`* (weight/icon, per
   HIG and Dracula's own "Bold: strong emphasis") or *move it to L\* 40–46 per mode*. For default light,
   Alucard's own `#644ac9` is a measured candidate at **5.88 on `#f8f8f8`** — and it is the strongest
   single argument against the card's "maybe 4.5 is the wrong bar for this role" hypothesis: **the same
   palette family, authored by its own maintainers as a light variant, re-darkens every hue into the
   text band rather than lowering the bar.** Six palettes failing the floor is weak evidence the floor is
   wrong; the one family in this set that actually shipped a light reading passing it is strong evidence
   the floor is right and the transcription picked dark hues for a light plane. Note `docs/decisions/0027`
   and `docs/features/palettes.md` already carry **Alucard Classic as deferred, not rejected**, and both
   record that the registry now makes adding it cheap (`modes: ["dark"]` → `["light", "dark"]`). If
   Alucard ever ships, default light's accent and Alucard's are the same decision and should be made
   together. Six hexes is six chances to collide with `MEANINGFUL_TOKENS`. Fixing rose-pine's
   background-as-text and catppuccin's cursor-as-text is a role correction, not a contrast fix, and stands
   regardless of which option is chosen.

**Open design question the next session must answer, which this report cannot:** what is the right
threshold for a seam? A border that *is* a control boundary is 3:1 under 1.4.11 (Primer applies exactly
this). A decorative hairline is not — Bootstrap ships `-border-subtle` at 1.77 on white, and 1.4.11's
own text exempts non-required boundaries. A single number across both would be wrong.

## Unresolved Contradictions

- **Primer contradicts itself.** Color-usage says "step 8 is considered the **minimum contrast value**
  for interactive control borders against `bgColor-muted`"; the accessibility page says borders "must
  meet a contrast ratio of **3:1**". Light step 8 `#d0d7de` on `#f6f8fa` computes to **~1.34**, not 3:1.
  Either "minimum" means a scale floor, or input borders resolve to a darker token. **Not resolved.**
- **Kanagawa claims "**The colors maintain a `4.5:1` contrast ratio, complying with WCAG 2.1 | Level
  AA**" with no stated scope. 5 of 19 documented foreground-ish tokens measure under 4.5 on `sumiInk1`
  (3.22–4.48); 15 of 26 against the cursorline. The claim may cover only syntax-on-default-background.
  **Cannot be resolved from the spec.**

## Gaps

- **`m3.material.io` and `m2.material.io` are JS/cookie-gated** and could not be read directly. M3 tone
  numbers come from Google's `material-components-android` `docs/theming/Color.md` (primary from Google,
  component-library docs rather than the design spec). The M2 overlay table is **reproduced from the
  shipped `log1p` formula**, which is stronger than a mirror but is *implementation*, not spec.
- **No peer-reviewed adjacent-surface threshold was found.** None is cited. If one exists, its scope is
  text/icons and it would not change §2.
- **Nothing was observed in a running app.** Every figure is declared hexes through
  `paletteTestKit.ts`'s own resolver, composited flat. The repo's own `docs/css-theme-tokens.md` records
  this exact limit: "No colour instrument reads meaning, only contrast… The instrument that catches this
  class is a person looking at the running app." **The recommendation in §8 should be verified against a
  rendered transcript before it is planned.**
- **Whether Lotus's / Latte's sub-3:1 planes carry glyphs in practice** is marked `UNVERIFIED` by the
  repo itself — grep-derived, never an app run.
- **No vendor addresses chat rows as a surface** except VS Code's `chat.*` keys. Absence of evidence
  about informal theme rejection during review (JetBrains' `platform-theme-colors.html` was
  unretrievable).
- **`--color-sidebar`** is listed in ADR 0096's own census and has been **deleted** from the tree —
  verified, 0 declarations in `theme.css`. The Dracula **"Token map"** bullet in
  `docs/features/palettes.md` — the one that reads "`#282a36` — the page, AND the sidebar:
  `--color-sidebar` is an alias of `--color-background`" — still describes it in the present tense. ADR 0096's "eight groups" is also stale (both default readings now declare five). Its
  "4 to 6 distinct hexes per reading" figures reproduce exactly, but the census **excluded `color-mix`
  values** — which removes `--color-chat`, the app's most-used surface, and `--color-inspector`. In
  `.theme-default-light` `--color-chat` composites to **exactly the page hex, 1.0000**; that pairing is
  recorded nowhere in `docs/`. So 0096's census is a **strictly weaker instrument** than the gate ADR
  0105 built three days later, and quoting it as evidence about flatness quotes a census that removed
  the flattest pair.

## Evidence — source details and credibility

Credibility order: W3C normative > vendor primary docs/shipped code > upstream palette specs > vendor
blog > community. Local claims cite `repo:path`, located by content, not by line number.

**W3C (normative / Understanding — primary):**
- SC 1.4.11 Understanding — https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast.html (the
  "Boundaries" section, Figure 15 "Not in scope", the hover passage, the input-adjacent-colour example)
- SC 1.4.11 normative — https://www.w3.org/TR/WCAG22/#non-text-contrast · 2.1 identical:
  https://www.w3.org/TR/WCAG21/#non-text-contrast
- Glossary `user-interface-component` — https://www.w3.org/TR/WCAG22/#dfn-user-interface-components
- `essential`, `pure decoration` — https://www.w3.org/TR/WCAG22/#dfn-essential
- SC 1.4.3 / 1.4.6 thresholds and the pt→px note —
  https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html ·
  https://www.w3.org/WAI/WCAG22/Understanding/contrast-enhanced.html
- WCAG2ICT (desktop applicability) — https://www.w3.org/TR/WCAG2ICT/
- WCAG 3 draft, "@@[contrast measure to be determined]" — https://www.w3.org/TR/wcag-3.0 · status:
  https://www.w3.org/WAI/standards-guidelines/wcag/wcag3-intro/
- WCAG 3 interactive-element scope language —
  https://www.w3.org/WAI/WCAG3/informative/interactive-components/control-information/interactive-element-contrast-sufficient
- LVTF "Alternative themes (high contrast, dark mode)" —
  https://github.com/w3c/low-vision-a11y-tf/discussions/139 (non-normative, group inactive)

**APCA / ARC (authoritative on its own algorithm; not a W3C requirement):**
- Lc ladder — https://git.apcacontrast.com/documentation/APCA_in_a_Nutshell.html
- APCA Readability Criterion — https://readtech.org/ARC/tests/bronze-simple-mode/?tn=intro
- "Aesthetic Contrast… has no standard" (A. Somers, W3C LVTF list) —
  https://lists.w3.org/Archives/Public/public-low-vision-a11y-tf/2021Mar/0001.html

**Vendors (primary docs / shipped source):**
- VS Code theme-colour reference — https://code.visualstudio.com/api/references/theme-color (region +
  `*.border` keys, `surface.background`/`surface.border`/`modernUI.shellBackground`, `chat.request*`,
  `contrastBorder`) · guide: https://code.visualstudio.com/api/extension-guides/color-theme
- VS Code schema, proving no contrast check —
  https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/workbench/services/themes/common/colorThemeSchema.ts
  and `…/colorUtils.ts` (`ColorTransformType`, the transparency-only `pattern`)
- Primer colour usage — https://primer.style/product/getting-started/foundations/color-usage (scale-band
  roles, "make use of borders around elements to increase contrast")
- Primer accessibility, the 3:1 border rule and the theme exemption —
  https://primer.style/accessibility/design-guidance/color-considerations
- Primer box shadow — https://primer.style/product/css-utilities/box-shadow · token guide:
  https://github.com/primer/primitives/blob/main/DESIGN_TOKENS_GUIDE.md
- Material 3 tone-based surfaces — https://m3.material.io/blog/tone-based-surface-color-m3
- Material theming roles + overlay deprecation —
  https://github.com/material-components/material-components-android/blob/master/docs/theming/Color.md ·
  dark theme + nesting caveat: `…/docs/theming/Dark.md`
- Material 2 overlay formula —
  https://raw.githubusercontent.com/material-components/material-components-android/master/lib/java/com/google/android/material/elevation/ElevationOverlayProvider.java
- Material colour-utilities tone/contrast arithmetic —
  https://github.com/material-foundation/material-color-utilities/blob/main/concepts/contrast_for_accessibility.md
- Material Web tokens — https://github.com/material-components/material-web/blob/main/docs/theming/color.md
  (shipped `@material/web` 2.5.0, M3 v34.0.21)
- Flutter / androidx confirm the same migration — https://docs.flutter.dev/release/breaking-changes/new-color-scheme-roles ·
  https://developer.android.com/jetpack/androidx/releases/compose-material3 ·
  https://developer.android.com/develop/ui/compose/designsystems/material3
- Zed theme schema (`element` vs `ghost_element`, zero numeric constraints) —
  https://zed.dev/schema/themes/v0.2.0.json · publishing: https://zed.dev/docs/extensions/themes ·
  maintainers on the failure mode: https://zed.dev/blog/theme-builder
- JetBrains theme structure — https://plugins.jetbrains.com/docs/intellij/theme-structure.html ·
  https://plugins.jetbrains.com/docs/intellij/themes-customize.html
- Obsidian colour variables + submission gate —
  https://raw.githubusercontent.com/obsidianmd/obsidian-developer-docs/main/en/Reference/CSS%20variables/Foundations/Colors.md ·
  https://raw.githubusercontent.com/obsidianmd/obsidian-developer-docs/main/en/Themes/App%20themes/Submit%20your%20theme.md
- Slack theming (no author contract) — https://slack.com/help/articles/205166337-Change-your-Slack-theme

**Design systems, accent role:**
- Apple HIG colour (accent on background, don't redefine semantic colours) —
  https://developer.apple.com/design/human-interface-guidelines/color · typography (weight for emphasis):
  https://developer.apple.com/design/human-interface-guidelines/typography
- Fluent 2 tokens — https://fluent2.microsoft.design/color-tokens ·
  https://microsoft.github.io/fluentui-design-tokens
- Bootstrap 5.3 colour (`-text-emphasis` / `-bg-subtle` / `-border-subtle`) —
  https://getbootstrap.com/docs/5.3/customize/color/

**Upstream palette specs:**
- Rosé Pine roles — https://github.com/rose-pine/palette/blob/main/README.md ·
  https://rosepinetheme.com/en/palette/highlight-low · values:
  https://github.com/rose-pine/palette/blob/main/source/index.ts
- Catppuccin style guide ("On Accent | Base", rosewater = cursor) —
  https://github.com/catppuccin/catppuccin/blob/main/docs/style-guide.md · `accent: boolean` typing:
  `@catppuccin/palette` 1.8.0 (`mod.d.ts`, `palette.js`)
- Ayu accent tint + paired `on` — https://github.com/ayu-theme/ayu-colors/blob/master/themes/dark.yaml ·
  `…/themes/light.yaml`
- Everforest palette table — https://github.com/sainnhe/everforest/blob/master/palette.md
- Kanagawa (no accent token; the unscored 4.5:1 claim) —
  https://github.com/rebelot/kanagawa.nvim#color-palette · https://github.com/rebelot/kanagawa.nvim#accessibility ·
  `lua/kanagawa/themes.lua`, `lua/kanagawa/colors.lua`
- Dracula spec (no accent role) — https://draculatheme.com/spec · **Alucard palette table (official,
  verified this session)** — https://github.com/dacula/dracula-theme#color-palette-oss (the `### Alucard`
  table; `draculatheme.com/alucard` 404s, so the README is the live primary source)

**Local (this tree, located by content per AGENTS.md):**
`src/lib/paletteTestKit.ts` (`lumOf`, `contrast`, `resolveToHex`, `gradePalette`, `listPaletteSpecs`,
`GRADED_TEXT_TOKENS`, the ladder predicate) · `src/lib/paletteSpec.ts` (`SURFACE_TOKEN_PATTERN`,
`FloorRule`, `TextSurfaceSet`) · `src/lib/palettes/*.ts` (the `ladderGroups` tables) ·
`src/styles/theme.css` (`.theme-default-dark` border/background/frame equality) ·
`src/styles/{dracula,ayu,catppuccin,everforest,kanagawa,rose-pine}.css` ·
`src/lib/{paletteCompleteness,themeTokens,slabFloatSeparation,fileIconContrast}.test.ts` ·
`src/components/{MessageBubble,ToolCallCard,ChatStream,SubagentDelegatingCard,SubagentDetailHost,
CodemodeCard,FileSummaryCard,DiffBlock,TaskNumberBadge}.tsx` ·
`docs/decisions/{0027,0062,0071,0072,0096,0097,0105}-*.md` · `docs/features/palettes.md` (whose **Dracula**
section is that record now — the separate `docs/features/dracula-palette.md` this card first cited was
folded into it and deleted) ·
`docs/css-theme-tokens.md` · `docs/research/five-more-palettes-and-the-default-rename.md` ·
commits `c888a73b`, `73b0bdd4` (blame only, no git mutation run).

**Community (corroborating, not authoritative):** existence of third-party VS Code theme-audit tooling
(e.g. https://github.com/mickaellherminez/vscode-theme-audit) — cited only as evidence that the gap
§3 describes is real enough that people build tools for it.

## Next step (the handoff)

Plan from §8, in that order, starting with **the seam gate (#3) so it is observed failing before any
fix lands** — the repo's own rule, "a pin that passes on the broken thing is worse than no pin". Verify
the recommendation against a rendered transcript first (§Gaps). Do not re-open §1's settled decisions
without new evidence. Keep this card's changes separate from the identity-hue / `LIGHT_BG` follow-up
named in the card body: same silent-pass class, different token family, and merging them hides which
gate change belongs to which fix.
