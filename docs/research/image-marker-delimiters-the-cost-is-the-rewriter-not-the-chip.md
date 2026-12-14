---
status: superseded-in-part
last-verified: 2026-12-10
verified-by: >-
  local code research — 4 dispatched angles, 1,108 user prompts censused in the live
  SQLite corpus, 2 independent execution probes (one against verbatim copies, one
  against the real vitest suite: 42/42 + 9/9 + 2/2 pass), 2026-12-09. Recommendation
  re-checked against the shipped code on 2026-12-10 (PR (#269)) — see the banner below.
task: tsk_7baf74d3-aeef-4edb-bab9-8858a6928483
---

> ## ⚠️ PARTLY SUPERSEDED — read this before acting on the recommendation below
>
> This report was written against a tree where the marker is spelled bare `image-N`. **The code that
> shipped alongside it spells it `[image-N]`** (a bracket pair, no `#`), and it prices that spelling
> zero times. Its 6 mentions of a bracketed marker are all `[image #N]` — the RETIRED v0.19.0 form,
> with the hashtag — and it rejects that form on its keystroke cost. `[image-N]` is a different
> shape: same delimiter, no `#`, and therefore none of the cost that made the report reject brackets.
> That distinction is the whole reversal, and it is easy to misread the report as having considered
> and declined it.
>
> **Half the recommendation holds. Half is reversed.**
>
> - **HELD, and shipped:** the harm is the rewriter, not the chip. `src/lib/draftMarkerLedger.ts`
>     scopes the rewrite to the spans the app inserted, so prose is no longer deleted or decremented.
> - **REVERSED:** *"close the delimiter question as accepted."* That recommendation priced only the
>     two sigils this report examines — trailing `>` and leading `~` — and never priced the bracket
>     pair the operator proposed. `[image-1]` costs zero Shift presses, collides with neither the
>     Task-mention grammar (no `#`) nor the picker (no interior space), and gives a human reader the
>     delimiter the report correctly identified as missing. Do **not** read "accepted" below as the
>     settled decision; the brackets ship.
> - **STILL TRUE and still worth knowing:** all three spellings (`[image #N]`, `image-N`,
>     `[image-N]`) stay READABLE forever. There is no migration machinery in this repo, so a
>     re-spelling is "add an arm forever", never "replace".
>
> What survives unchanged is the measurement, and it is the more valuable half: a bare `image-N` in
> prose is essentially unobserved, and `markers > attachments` is 0, so the renumber had nothing to
> bite. That is why the corruption was invisible rather than why it was harmless.

# The delimiter question closes as accepted — but the card priced the chip, and the harm is the rewriter

## Executive summary

Card #98 asks whether the bare `image-N` spelling should gain a delimiter sigil. It names its own
deciding factor — *"How often does prose actually say `image-<digit>`? Unmeasured"* — and this report
measures it. The answer is **never, outside the investigation itself**: of 1,107 real user prompts,
exactly one human-typed `image-<digit>` exists, it is the owner arguing *for* the bare spelling, and
it is written inside backticks so it does not even chip. The only prompt in the corpus carrying both a
real marker and a bare `image-N` is **this research's own task card**.

But the card has priced the wrong harm, and that is the more useful finding. It frames the cost as a
**reading** problem — "the reader cannot distinguish a marker from prose" — and the reader here is the
display tokenizer, whose false chip is provably inert. The harm that is real is a **writing** problem
the card never mentions:

> `renumberImageMarkers("compare image-1; also we used image-3 in the benchmark", 3)`
> → `"compare image-1; also we used in the benchmark"`

Prose the user typed is **silently deleted**, on **every** thumbnail-removal click, with **no
pre-check** — and in the queue path the mangled text is saved into the queued prompt and sent
verbatim. That is data corruption of user text, not a wrong-coloured pill.

**Recommendation: split the card in two.** Close the delimiter question as **accepted** (the measured
collision is zero and both proposed sigils cost more than they buy), and file the rewriter corruption
as its own card with a fix that does **not** touch the spelling. The two are independent: a scoped
rewrite fixes the real harm and leaves the chip exactly as it is, while a sigil addresses only a
cosmetic symptom and a model-side ambiguity that no local fix can close.

The card's own escape-hatch claim — *"both are writer-side changes plus one regex arm"* — is
**refuted by execution**: the spelling has **7 load-bearing literals across 4 files**, one of which
(`chatAttachments.ts:290`) is a hand-built RegExp that is not an arm of anything the card's sentence
can see.

## Findings

### 1. The deciding factor is measured: prose collision is unobserved

The corpus is the live SQLite database of real sessions on this machine
(`/home/daniel/.local/share/archimedes/fulcrum.db`), read-only. Denominators, so the counts mean
something:

| Denominator | Count |
|---|---|
| user prompts (`messages` where `kind='user'`) | 1,107 |
| prompts carrying staged images | 37 |
| agent-text / agent-thought / tool-call blocks | 33,133 / 54,739 / 88,503 |
| distinct sessions | ~4,044 |
| date range | 2026-10-04 → 2026-12-09 (≈2 months) |

| Bucket | Count | Instrument |
|---|---|---|
| Real marker (marker text + a staged image in the same message) | 39 prompts | SQL census |
| **Human-typed prose false positive** | **1 (0.09%)** | Angle 1, full census of all 1,108 |
| Machine-composed dispatch prompts quoting the marker syntax | 5 | Angle 1 |
| Prompts carrying **both** spellings — the dangerous conjunction | **1 — this task card** | SQL census |
| Prompts with images: markers == images / **>** / < | 34 / **0** / 3 | SQL census |

The single human hit, verbatim (`messages.id=782374`, zero attachments):

> `the brackets were a leftover to make it look like a token in chat .. but we can do that with
> thise inlinementiontext things.. so the brackets are unwanted .. and to help the clanker you can
> hyphonate it .. like `image-1` instead that way its easy for you to regex since i think thats how
> you're doing it.. and its also easy for humans to type too`

This is not prose misread as a reference — it is the owner **proposing** the spelling. And it is
**safe by shape anyway**: written as `` `image-1` ``, the whole-word tokenizer rejects it
(`BARE_IMAGE_MARKER_RE` is anchored, `src/lib/inlineMentions.ts:43`).

**The `markers > attachments` count is 0**, and that is the strongest single number in the report. It
is the exact condition that would renumber or delete a *real* marker — a prose `image-N` sitting
beside a genuine one. It has never occurred.

Two honesty constraints on these figures, both material:

- **The corpus contains the investigation.** Task titles like `` `image-N` has no delimiters… `` are
  *this card*, persisted into `messages`. Every assistant/thought/tool count is inflated by
  Fulcrum reasoning about this very question and is useless as a measure of "real prose". Angle 1
  flags this for every affected number; I confirm it.
- **The honest reading is not "0.09%", it is "never observed outside the investigation."** One human,
  one machine, ~2 months. The rate for a general population could be higher. What the measurement
  establishes strongly is the *kind* of false positive: when `image-<digit>` appears in this product's
  text, it is almost always in text about images or markers, not in unrelated prose.

The card's "What IS safe" section is confirmed correct, by running both shipped regexes against every
shape it names: `gpt-image-1`, `qwen-image-2.1`, `hero-image-1.png`, `libimage-<hash>.rlib`,
`ximage-1`, `look atimage-1` — **all no chip**. (One asymmetry found and not previously recorded:
`image-46.webp` and Sanity's `image-90e2ca…-362x567-svg` are rescued on the *display* side but **do
match** the writer-side `IMAGE_MARKER_RE`. Zero occurrences in user prompts; a latent difference, not
an observed bug.)

### 2. The cost is both cosmetic and behavioural — and the card conflates them

The card says "the tokenizer chips both" and stops there. Chipping is a *rendering* event. Splitting
the consumers by what a false positive actually changes:

| Consumer | file:line | What a false positive changes | Verdict |
|---|---|---|---|
| Display chip | `inlineMentions.ts:43,79,136-152`; rendered `InlineMentionText.tsx:63-88`, used at `ComposerRow.tsx:231` (overlay) and `MessageBubble.tsx:366` (**user bubbles only**) | A wrong-coloured amber pill. **Nothing else.** | **COSMETIC** |
| `renumberImageMarkers` — composer draft | `chatAttachments.ts:277-338`; caller `useChatAttachments.ts:407` | **Rewrites or deletes prose the user typed** | **BEHAVIOURAL** |
| `renumberImageMarkers` — queue edit | same fn; caller `QueueRow.tsx:366` | Same, and the mangled text is **saved into the queued prompt and sent** | **BEHAVIOURAL** |
| `shiftImageMarkers` — failed-send restore | `chatAttachments.ts:346-365`; caller `useChatAttachments.ts:488` | Prose renumbered *upward*; much narrower window | **BEHAVIOURAL**, narrow |
| `draftIsMarkerOnly` | `chatAttachments.ts:243-251`; 7 guard call sites | Prose can never read as marker-only. The only "false positive" is a draft that literally *is* nothing but `image-N` — the guard's intended target | **NEITHER** |
| The two legacy masks | `expandComposerDraft.ts:37-42`, `useChatPromptDispatch.ts:301-306` | Identity. The bare spelling has no `$`/`@`/`#`, so `expandMentions` passes it through | **NEITHER** |
| The wire | `useChatPromptDispatch.ts` → `session/mod.rs:2044-2244` → engine `turn.rs:518-546`, `provider/openai.rs:1012-1035` | Text goes as one plain string, images as a separate list; **nothing on either side parses the marker back** | **NEITHER** for binding |

**The display half is provably inert**, verified three ways: the chip is a bare
`<span data-mention-chip>` with **no `onClick` and no `href`** (`InlineMentionText.tsx:76-84`); the
overlay backdrop is `pointer-events-none` (`ComposerRow.tsx:229`); and **agent/thought/tool text never
routes through the tokenizer at all** — `AgentMarkdown.tsx` contains **zero** references to
`tokenizeInlineMentions` or `InlineMentionText` (grep-verified), so a false chip cannot even appear in
agent output rendering. This product already has a documented posture of accepting wrong-colour pills.

**The behavioural half is real and I reproduced it by execution**, not by reading. Two independent
probes agree; the stronger one ran the **real** vitest suite read-only from the primary checkout
(`chatAttachments.test.ts` 42/42, `inlineMentions.test.ts` 9/9, `InlineMentionText.test.tsx` 2/2,
after md5-verifying the four relevant files byte-identical across both checkouts):

```
remove #2: "look image-1 and image-2, we used image-3 in the benchmark"
        → "look image-1 and, we used image-2 in the benchmark"     (prose decremented)
remove #3: "compare image-1; also we used image-3 in the benchmark"
        → "compare image-1; also we used in the benchmark"          (prose DELETED, seam eaten)
remove #1: "here is image-1 for the report"
        → "here is for the report"                                  (prose deleted)
```

The caller is **unconditional** — `useChatAttachments.ts:407` runs
`setDraft(renumberImageMarkers(draftRef.current, position))` with no "did this removal actually delete
a marker" pre-check. Note also that pass 2 decrements for *any* N above the removed position, so the
prose only needs a number **above** the removal to be touched.

Worse, in the queue path the corrupted text is **persisted and sent**: `QueueRow.tsx:366` writes the
rewritten draft into the queue entry, and `usePromptQueueFlusher.ts:138` sends `entry.text` verbatim.
That queue editor shows real thumbnails (`QueueRow.tsx:373`), so removal is a natural gesture there.

**One caution against over-reading this.** The repo's own test at `chatAttachments.test.ts:180` pins
`renumberImageMarkers("image-2", 1) === "image-1"` as a **passing, intended** behaviour. The corruption
of a hand-typed marker is currently specified as correct. So this is not a regression to bisect — it is
the parser's documented generosity ("the writer is precise; the reader is necessarily generous",
`chatAttachments.ts:170`) meeting a case nobody priced.

**The residual harm no fix touches:** the *model* may misread prose `image-3` as a reference to the
third image, because the marker text is sent verbatim beside `image_url` parts and the model is the
only resolver. Real, present on every send where prose contains `image-<n>`, and bounded in severity —
one turn of confused reasoning, no data loss, and **no wrong image ever sent**, because binding is
positional at send time and cannot mis-fire.

### 3. The escape hatch does not work as cheaply as the card claims

> *"A trailing `>` or a leading `~` … Both are writer-side changes plus one regex arm, and both keep
> the chip."* — card #98

**Refuted, by execution against verbatim copies of the shipped functions.** The measured population:
**7 load-bearing literals across 4 files**, plus **49 comment lines across 10 files** and **198 test
occurrences across 10 test files** that a re-spelling reddens.

The single most important site is one the card's sentence cannot see:

```ts
// src/lib/chatAttachments.ts:289-292 — inside renumberImageMarkers
const doomed = new RegExp(
  `(^|[^\\w-])image-${removedAt}(?![\\d])|\\[image #${removedAt}\\]`,
  "g",
);
```

A **hand-built RegExp** with the spelling inlined a *third* time, taking the number from the
*interpolated* `removedAt` rather than a capture group. It is not an arm of `IMAGE_MARKER_RE`, so
"one regex arm" does not describe it, and a change that updates only the alternation ships a
half-migrated tree with no compiler help.

Per-candidate pricing (`—` = no change; 🔴 = a bug the candidate introduces):

| Site | keep bare | trailing `image-N>` | leading `~image-N` | brackets `[image #N]` |
|---|---|---|---|---|
| `chatAttachments.ts:177` `imageMarker` | — | 1 line | 1 line | 1 line |
| `chatAttachments.ts:221` `IMAGE_MARKER_RE` | — | 3rd arm + **order rule** | 3rd arm, `~` must be INSIDE | swap arms |
| `chatAttachments.ts:290` **`doomed`** | — | 🔴 **orphan `>`** | — (works unchanged) | ✏️ |
| `chatAttachments.ts:243` `draftIsMarkerOnly` | — | 🔴 **guard fails OPEN** | ✅ by luck | ✅ |
| `chatAttachments.ts:346` `shiftImageMarkers` | — | ⚠️ `>>` if arm order wrong | 🔴 `~~` if pattern not changed | ✅ |
| `inlineMentions.ts:43` `BARE_IMAGE_MARKER_RE` | — | 🔴 **needs a 2nd regex, new file** | 🔴 new regex + new arm | ✏️ |
| masks (`expandComposerDraft`, `useChatPromptDispatch`) | — | — | — | 🔴 **back to primary** |
| comment / test churn | — | 🔴 | 🔴 | 🔴 |

The three findings that decide it:

- **Trailing `>` does not chip at all.** `>` is absent from `TRAILING_PUNCT_RE`
  (`inlineMentions.ts:35` — the class is `[.,;:!?)}\]]`, verified), so it survives to the marker arm
  and poisons the anchored test: `tokenizeInlineMentions("see image-3> above")` → **one text segment,
  no chip**. The candidate that was meant to keep the chip breaks it.
- **Trailing `>` leaves an orphan in the user's draft.** `"image-2>"` renumbers to `">"`;
  `"at the end image-2>"` → `"at the end>"`. User-visible text the app wrote and did not clean up —
  which then fails to chip and fails `draftIsMarkerOnly`.
- **Trailing `>` disarms the fail-closed guard.** `draftIsMarkerOnly("image-1>")` → `false` under the
  shipped pattern, so the capability guards at `useChatPromptDispatch.ts:461,579` see *prose* and let
  a marker-only draft through to an agent that receives no image — precisely the "worse than the empty
  prompt" case those guards exist to block (`chatAttachments.ts:241-246`).

**Leading `~` is the cheaper of the two, but only by accident** — it needs no `doomed` change and its
guard behaviour is correct because `~` already satisfies the `(^|[^\w-])` boundary. That same luck is
the hazard: the shipped pattern **already matches `~image-N`** (consuming `~` as the boundary), so
changing only the writer and not the pattern doubles the sigil on every restore —
`"~image-1 and ~image-2"` shift(+2) → `"~~image-3 and ~~image-4"`.

**Typing cost moves the wrong way.** Keystrokes/Shift to place one marker by hand: `image-3` = **7
keys, 0 Shift**; both sigils = 8 keys, 1 Shift; the retired `[image #3]` = 10 keys, 1 Shift. The bare
spelling is the only one of the four with zero Shift presses — and hand-typing is the **rare** path
anyway: all four staging routes (clipboard paste, WebKitGTK fallback, drag-and-drop, `+` picker) funnel
through `stageFiles` (`useChatAttachments.ts:192-247`), which inserts the marker automatically. The
card's own motivation ("easy to type by hand") is the bare spelling's argument, not a sigil's.

**`~` is not a free glyph.** It already has three owners: shell home-directory paths — **already
claimed by this app's own `file` kind** (`SLASH_PATH_RE`'s `~\/` arm, `inlineMentions.ts:32`; pinned at
`inlineMentions.test.ts:98-105`); GFM/Slack strikethrough; and AsciiDoc subscript, whose spec states
the boundary restriction exists *"to avoid unexpected behavior where `~` and `^` have meaning in other
contexts"*. There is a shipped bug report of exactly this collision in an LLM product:
`anthropics/claude-code#19251` — *"LLM outputs containing such home directory based paths will
frequently trigger this incorrect strike-through formatting."* (Note `~image-3` does not *literally*
collide — `SLASH_PATH_RE` requires the slash — so this is a semantic-owner argument, not a regex one.)

### 4. What the wider field does — and one clean negative

- **No product uses a trailing sigil.** Searched five framings; zero on-point hits. Prefix sigils are
  everywhere (`@`, `#`, `$`, `~`, `PROJ-123`); trailing sigils are nowhere. Asymmetry between those two
  facts across that many searches is itself the signal.
- **The closest prior art for this exact job spells the marker `<image-1>`** — NVIDIA NVlabs/Eagle's
  EagleEmbodied data format: *"Use `<image-1>`, `<image-2>`, `<image-3>`, etc. to reference images"*,
  1-indexed, per-conversation. Same word, same hyphen, same numbering, same job — delimited by the
  angle pair the chat ecosystem already uses for mentions (Slack `<@U…>`, Discord `<#C…>`, Teams
  `<attachment id="…">`).
- **Agent CLIs converge on `[Image #N]`** — OpenAI Codex (a first-class typed `placeholder` field),
  qwen-code PR #3519, pi-paster. **But neither has a competing `#` mention grammar**, so the local
  objection that retired `[image #N]` here does not generalise to them.
- **The field's default answer is "don't put it in the text at all."** Slack, Mattermost, Teams, Notion
  and Claude Code all treat attachments as separate structured objects; Claude Code keeps the two
  mechanisms separate (a text marker for *paths*, where `@path` is unambiguous, and a non-text
  attachment for *images*). MCP has no text grammar — URIs resolved out-of-band.
- **Every grammar that has a token shape ships an escape hatch** (CommonMark §2.4 backslash, Slack's
  HTML entities, AsciiDoc's `+`-passthrough, Jira's `{{code}}`). **A no-delimiter spelling has no
  escape hatch by construction** — a structural disadvantage independent of the collision question.
- **Asymmetric (one-sided) delimiters are actively argued for** in grammar design: LatentMD
  (arXiv:2609.06993) measures JSON's `{}` as the *"asymmetric-delimiter control"* achieving 100% parse
  validity where symmetric `"""` fails, and ISO/IEC P4307 calls `\< … \>` *"lexically bulletproof and
  asymmetric"*. But those are delimiter *pairs* with distinct open/close tokens — not a lone trailing
  sigil.
- **Q: any published measurement of `image-<digit>` frequency in prose? Clean negative — none exists.**
  Searched four ways (frequency/corpus studies, false-positive-rate studies of bare numeric-token
  grammars, secret-scanner boundary studies, CodeQL-style FP studies). The collision *classes* are
  confirmed real by naming (`gpt-image-1` is cited in peer-reviewed work; `image_1_url` is a common
  dataset column), and one adjacent datum favours this spelling: figure labels in corpora use
  **`Image 1`** / **`Figure 1.`** — a space, not a hyphen. The hyphenated form is machine-shaped, which
  suggests the collision rate in *prose* is lower than in *markup*.

The local instrument Angle 3 recommended, run: **standalone `image-<digit>` in tracked `docs/*.md` =
0 occurrences**; in non-test `src/` = 9, and **all 9 are comments explaining the marker itself**.

### 5. What the docs already settle — and the one binding constraint

- **ADR 0137 mentions the marker exactly once**, in a rejected option, and **constrains nothing about
  the spelling** — `grep -n "marker\|mask"` over the whole file returns zero hits. Its only bearing is
  that it *retired the collision the marker used to have*, which is why the masks are now legacy-only
  and why a new spelling can skip them entirely. Its `%`-vs-`#` argument is **glyph-agnostic** and
  applies to any new single glyph: a new prefix *"inherits the collision problem that put `#` behind a
  flag, with no flag."*
- **The binding constraint comes from the predecessor report** (`docs/research/…sigil…` on branch
  `feature/image-marker-sigil`, commit `887e3777`, card #86). It established that **there is no
  migration machinery and no precedent for any** — `UPDATE messages` / `UPDATE native_messages` return
  zero hits, and the rule is stated at `migrations.rs:20-22`. Its consequence, quoted:

  > *"Any re-spelling is display-only going forward, and legacy `[image #N]` rows keep that spelling
  > forever. A fix must therefore keep recognising the old literal, not replace it."*

  So a third spelling is **"add an arm forever"**, not "replace and migrate" — which is exactly the
  cost §3 prices. That report also **explicitly left this fork open** (*"the keep-vs-drop call is left
  open; it is an intent decision, not a finding"*) and framed it as *display purity vs
  machine-authored provenance*. **Card #98 cannot use provenance to prefer a sigil over the bare
  spelling: both are equally machine-authored-looking to a human reader.** The sigil buys no
  provenance the bare spelling lacks.

### 6. Two defects this research surfaced that are NOT card #98

1. **`CONTEXT.md:232-234` is stale on `main`, independent of any spelling decision.** The glossary
   heading still reads `**Image marker** (\`[image #N]\`)` — naming the retired spelling. And its
   closing clause, *"Immune to the `#` **Mention** grammar, which leaves an unmatched token verbatim,"*
   is wrong twice over: the shipped spelling has no `#` so it was never exposed to that grammar, and
   immunity for text that *does* carry a `#` comes from the **mask**, not from being unmatched. The
   entry also says nothing about the marker now being a first-class chip. The predecessor report flagged
   one of these sentences and it is **still unfixed**.
2. **Comments cite an ADR invariant that does not say what they claim.** `inlineMentions.ts:21`,
   `skills.ts:287,300` cite *"ADR 0031 invariant 3"* for a rule that it does not state — ADR 0031's
   invariant 3 is about **emergent tag safety of the interpolated name** (I read all three numbered
   invariants). Five more sites (`skills.ts:554,708`, `skills.test.ts:504,1603`,
   `ChatStreamMentionPicker.test.tsx:483,852`) cite an **"invariant 5"** that does not exist — the ADR
   has three. The real source of the shared-shape rule is ADR 0031's *opening paragraph*, scoped to the
   three mention prefixes, and ADR 0031 is `superseded-by: 0032`. A reviewer deciding this card from
   those comments will believe a constraint that does not exist.

## Evidence

**Corpus** (read-only, `file:…?mode=ro`): `/home/daniel/.local/share/archimedes/fulcrum.db`. Two
older copies sampled and both contributed **zero** raw candidates.

**Repo**: `/home/daniel/Coding/Fulcrum/archimedes-image-marker-delimiters` @ `977162f6` (clean
`main`, nothing modified, nothing committed). Every claim above carries its `file:line`.

**Credibility ranking of the sources behind §4:** official source code and specs (Mattermost's
`text_formatting.tsx` and `constants.tsx`, OpenAI Codex's `chat_composer.rs`, CommonMark 0.31.2, MCP
spec, Unicode UAX #29) > vendor docs (Slack, Discord, Anthropic's prompt-injection guidance, Asciidoctor,
reStructuredText) > maintainer/issue-tracker evidence (`claude-code#19251`, `codex#2589`,
`qwen-code#3519`, `JRACLOUD-99455`) > peer-reviewed (LatentMD arXiv:2609.06993, boundary-mutation
arXiv:2609.02983, ISO/IEC P4307). Claims labelled INFERRED are reasoning across several sources, not a
single citation.

**Verified by execution vs by reading.** The **behavioural** findings (§2) are the stronger evidence:
one probe ran the real vitest suite from the primary checkout, md5-verifying the relevant files
identical first. The **spelling-cost** findings (§3) were executed against *verbatim copies* under
`/tmp`, because `node_modules` is not installed in this worktree and installing was out of scope — a
transcription slip would not have been caught, though the copies' fidelity was diffed against
`awk`-extracted source regions and every regex literal and arithmetic expression is character-identical.
The two probes **agree** wherever they overlap.

## Unresolved contradictions

1. **Angle 1's display-side counts rest on a Python port, not the shipped module.** It could not run
   `node` (repeatedly SIGKILLed under memory pressure — the machine had 360–864 MB free of 30 GB with
   5.6 GB swapped). Its *binding* numbers I reproduced independently with SQL; its *chip* counts (1,108
   prompts → 43 messages emitting an `image` chip → 70 chips) remain a port. Angle 4's real-vitest run
   does not contradict them, but did not re-derive them either.
2. **The live DB was being written during the run.** Row counts drifted (`messages` 179,415 → 177,481)
   and the WAL was advancing, so every figure is ±0.2% from drift. Not checkpointed, because that would
   be a write.
3. **Two `agent-thought` rowid bands could not be scanned** even at the smallest band size, under the
   same memory pressure (~83 raw candidates unproven). Those rows never render as mentions, so the gap
   cannot change the user-facing conclusion — but it is a gap.

## Gaps

1. **Conjunction likelihood is reasoned, not measured.** The renumber path is proven reachable and
   unconditional, but how often a real user types prose `image-N` into a draft *while* having staged
   attachments *and* clicks a thumbnail removal is a product judgement. This is the one number that
   would settle how urgent §2's fix is, and it is not measurable from this corpus.
2. **One human, one machine, ~2 months.** The 0.09% figure has a wide interval. Re-measure on a
   different install before treating it as a population rate.
3. **Model-side behaviour is asserted from the wire shape, not observed.** No live model was run to
   characterise how often it mis-binds prose as a reference.
4. **No React render was exercised** for either sigil, and the caret-parity claim in
   `InlineMentionText.tsx:7-11` was not measured for a longer marker.
5. **Compaction across a spelling boundary is untested.** The engine's compactor stringifies `Image`
   blocks as the literal `[image]`, so a summary can contain `[image]` beside a user marker; a third
   spelling widens that surface.
6. **Zulip's mention glyph and org-mode's image syntax were not verified** from primary sources.

## Next step

**Split this card.** The delimiter question is answered: **close #98 as accepted** — the measured
collision is zero, both proposed sigils cost more than they buy, and the trailing `>` variant actively
breaks the chip and disarms a fail-closed guard.

Then **file a separate card for the rewriter**, scoped to `renumberImageMarkers` /
`shiftImageMarkers` only: make the rewrite operate on markers the **writer** produced (an occurrence
ledger or span list held by `useChatAttachments`, populated at `insertAtCaret`) rather than on a regex
over the whole draft. That fix is confined to `chatAttachments.ts` plus two hook call sites, touches
neither the tokenizer, the masks, the guards, nor the wire — and **must not be sold as fixing the
model-confusion harm**, which needs the delimiter or nothing. Price the display fix as ≈free, the
rewriter fix as small and local, and the sigil as addressing only the model-side ambiguity.

Two smaller follow-ups fall out of §6 and belong on the docs-hygiene container rather than here: the
stale `CONTEXT.md` image-marker entry, and the phantom ADR 0031 invariant citations.