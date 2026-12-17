---
status: current
last-verified: 2026-12-01
verified-by: local git + local files at ac48f121, `gh api` for server reachability — 4 research angles
  (docs/features re-anchorability; docs/{decisions,agents,reviews,research} classification evidence; the
  two named ADR fix proposals; docs/roadmap removal safety) plus first-hand re-measurement of every
  headline figure in this file by the synthesising session. No web research.
task: tsk_5b255e4d-aef7-461b-a1e5-25f785054381
---

# The `docs/` hash-citation sweep, classified: 324 sites, not 444 — and 84 of them cannot take a PR number

> ## A note on the citations below
>
> This reading cites files the mail-app documentation pass deleted — `ChatStream`, `SpacesList`,
> `TasksBoard`, `TaskDetailDialog`, `PermissionReport.tsx`, `AgentRow.tsx` — so any LINE-NUMBERED
> citation into them is stale, and a reader following one lands on nothing. Its `status:` stays
> `current` because the FINDING outlives the file: the mechanism it measured is elsewhere or is
> still live. Re-check a path before trusting one here.


**The settled question.** PR #231 swept `src/` and shipped ADR 0125 while explicitly leaving `docs/`
alone; this card is that deferred half. The question was not "how do we sweep 444 citations" but **what
the unit of work is**, since the predecessor refused to sweep unclassified sites. This file supplies the
per-directory and per-stratum classification, fixes the two load-bearing ADR sites, and names where the
policy lands. It decides nothing that belongs to a human and left this session undecided.

**Authority read before writing:** `docs/decisions/0125-…` in full — §2 (the content-first anchor
ranking), §3 (quote the evidence before the hash goes, and its corollary *"if you cannot quote the
evidence, the sentence must lose the claim too"*), §5 (`git fetch origin <sha>` is vacuous), §6, §7 (the
instrument), and its `## Consequences` bullet that put `docs/` out of scope *"a decision, not an
oversight"* with **"None of the `docs/` sites has had a load-bearingness read."** That sentence is what
this file exists to retire.

---

## Executive summary

1. **The card's 444 measures a corpus no implementer can see.** 120 sites sit in 22 gitignored
   `docs/roadmap/` files that **do not exist in a fresh worktree** — verified: `git worktree add` produced
   a tree holding 2 of the directory's 24 files. Any session started from this card sees
   **324 sites / 142 distinct hashes**. The card's concentration claim ("two files hold it") is, in a clean
   checkout, **one** file.
2. **"Re-anchor to a PR number" is mechanically possible for 108 of `docs/features/`'s 192 sites and
   impossible for 84.** 17 hashes (42 sites) resolve to a `main` squash carrying **two** `(#NNN)` tags —
   stacked squash-merges — and all 42 sites collapse to **4 collision pairs**. 7 hashes (42 sites) have no
   subject on `main` at all; **2 of those are branch-side merge commits**, which squash-merge erases by
   construction, and those two alone are 35 of the 42 sites.
3. **The largest single holder is a measurement coordinate, not a citation.** In
   `docs/features/improvement-correctness-seams-closeout.md`, `29d9563` appears **33 times** as
   `re-run at \`29d9563\`, same` / `measured at \`29d9563\`, not at \`HEAD\``. The file states why at line
   107: *"that is why the commands above name `29d9563` rather than `HEAD`."* Substituting a PR number
   deletes the address a claim can be re-run against — and the squash that would mint that PR number is
   the very operation that erases the tree the rev denotes.
4. **`docs/agents/` contains broken commands, not stale breadcrumbs.** 2 of its 15 sites are operands
   inside `git diff` invocations the reader is instructed to run; they now fail with `fatal: bad revision`.
   Its fix is *record the output, drop the rev* — a different verb from re-anchoring.
5. **The two named ADR sites are fixed by this session.** For both, **rank 3 (PR number) is dead**:
   neither `main` squash target carries a `(#NNN)` and `gh api …/pulls` returns `[]` for both. So the fix
   is rank-1 (file + symbol + **test name**) plus rank-2, and the test names are verified present at HEAD.
6. **Removing the two tracked `docs/roadmap/` files is the wrong lever for this card** — they contain
   **zero** hash tokens — and it would break 18 tracked prose references, three of them forward
   designations. Decided against; see *`docs/roadmap/`*.

---

## Classification — the artifact the Done-when asks for

Every `docs/` citation now has a declared treatment. A survivor not named here is an oversight.

| Corpus | Sites | Treatment | Rationale |
|---|---:|---|---|
| `docs/roadmap/` (22 gitignored files) | **120** | **out-of-scope-by-disposability** | Absent from a clean checkout; `finish` deletes on ship. Sweeping them is unmeasurable waste. |
| `docs/features/` — commit-inventory tables | 44 | **re-anchor** | The file *pre-authorises* it: `improvement-correctness-seams-closeout.md:124` — *"After merge, the durable record is this doc + the PR diff, so cite the PR number, not these hashes."* Scoped by "The SHAs **below**" to this table only. |
| `docs/features/` — prose citing a change | 42 | **re-anchor** | Unique PR number recoverable. |
| `docs/features/` — measurement coordinates | **34** | **explicitly-marked-historical** | One merge commit (`29d9563` ×33, `93b6901` ×1) used as a tree-state address with no PR identity. Re-anchoring destroys the claim. |
| `docs/features/` — ambiguous PR (17 hashes) | 42 | **re-anchor to rank 1, never to the PR number** | The commit is found uniquely; its PR *number* is not. A wrong PR is worse than an orphan hash. |
| `docs/decisions/` | 48 | **re-anchor** (2 sites fixed here; 46 to plan) | An ADR is cited by number forever; a dead rev inside one is the worst case in the repo. |
| `docs/agents/` — 13 provenance sites | 13 | **re-anchor** | All 15 are real revs; **zero** are example tokens. |
| `docs/agents/` — 2 command operands | 2 | **quote-then-strip** (record the output, drop the rev) | A command a reader runs that fails is a broken instrument. Re-anchoring it to a symbol does not make it runnable. |
| `docs/research/` | 60 | **explicitly-marked-historical**, front-matter route | 19/19 citing files already carry `status:`/`last-verified:`. |
| `docs/reviews/` | 9 | **explicitly-marked-historical**, prose route | 0/2 have front-matter; dating is filename + H1. Real precedent exists in prose (below). |
| `docs/decisions/0125-…` §5, §6 tables | exempt | **exempt** | 0125's own sanctioned shape: tables whose column headings state the tokens are unreachable or not-commits. |
| `docs/research/orphan-commit-hash-citations-in-src.md` | exempt | **exempt** | It is the salvage record. Stripping it destroys the only durable copy of 5 messages. |

### Two things the classification table had to invent, and one it could not

- **`docs/research/` has a real mechanism.** `status:` is live vocabulary; `status: retired` occurs in 2
  of 35 files (`pi-rpc-replaces-acp.md`, `keenable-as-a-search-provider.md`). **No `status: historical` or
  `status: superseded` value occurs anywhere in `docs/research/`** — so a "marked-historical" value would
  be a **new** enum member, and the cheaper route is the existing one: restate in prose that the file's
  revs are point-in-time, as `last-verified:` already implies.
- **`docs/reviews/` has only prose precedent**, and it is good — `docs/reviews/2026-11-07-codebase-improvement.md:59`:
  > "**Read this before re-running anything below.** This is a dated point-in-time record, deliberately
  > **not** rewritten — the measurements are what was observed. But `feature/codebase-improvement-1107`
  > landed the fixes, so these are **false at HEAD**"
- **`docs/agents/` cannot be marked historical.** AGENTS.md routes to it as *always-loaded current
  context*; a reader is told to run its commands. That is why its 2 command operands are the highest-value
  fix per-site in the whole corpus.

---

## Findings

### F1 — Population, re-measured at `ac48f121`

| Corpus | Sites | Distinct hashes |
|---|---:|---:|
| Tracked `docs/` + `AGENTS.md` + `CONTEXT.md`, excluding the 2 exempt files | **324** | **142** |
| `docs/roadmap/` gitignored files (primary checkout only) | 120 | — |
| Card's figure | 444 | — |

Per directory (tracked): `docs/features/` **192** · `docs/research/` **60** · `docs/decisions/` **48** ·
`docs/agents/` **15** · `docs/reviews/` **9**.

The card predicted `fulcrum-harness-status.md` would hold 101 of the gap. It does (101), and it is
gitignored — which is precisely why the gap is invisible from a worktree.

### F2 — `docs/features/` re-anchorability (86 distinct hashes / 192 sites)

| Class | Hashes | Sites | Meaning |
|---|---:|---:|---|
| UNIQUE-PR | 62 | 108 | one `(#NNN)` on the matched `main` squash — safe to automate |
| AMBIGUOUS | 17 | 42 | matched squash carries **two** `(#NNN)`; 4 collision pairs only: `#133/#144`, `#225/#47`, `#91/#98`, `#148/#150` |
| NO-PR | 0 | 0 | no case where a subject landed without a PR tag |
| ABSENT | 7 | 42 | subject never appears on `main`; `29d9563` (33 sites) + `93b6901` (2) are **merge commits** |

The AMBIGUOUS set is **not** target ambiguity — the subject-grep finds exactly one `main` commit. It is
*number* ambiguity, from stacked squash-merges. Every one of the 17 sits in one of two files
(`litellm-provider-connections.md`, `mcp-known-gaps.md`), so resolving 4 collision pairs by hand clears
42 sites.

### F3 — The big closeout's internal split (120 sites), cross-tabulated by class × shape

| | Inventory table (lines 126–141) | Prose |
|---|---:|---:|
| UNIQUE-PR | **43** ✅ re-anchor | 42 ✅ re-anchor |
| NO-PR / ABSENT | 1 (`93b6901`, merge) | **34** ❌ of which 33 are `29d9563` |

Verbatim, the two shapes:

- **inventory** (`:128`) — `| **F1-F5, F8-F11, …** (tasks 01–07b + 09) | \`b7c71cf\` \`3e4f288\` \`fe2111d\` … + task09's merge \`93b6901\` (its 9 commits \`4040e30\`…\`ee9eaad\`) | provider in-stream error arm, … |`
- **coordinate** (`:429`) — `| parked skip intact | orchestrator | \`grep -n 'it.skip.*needs-auth' …\` → line 153 — re-run at \`29d9563\`, same |`

**Decision recorded:** re-anchor the 86, exempt the 34 with a one-line note naming them branch-side
merge coordinates. This is a **narrowing of the human's "re-anchor every site" answer**, made explicit at
the Phase 4 gate rather than silently obeyed or silently deviated from.

### F4 — `docs/agents/`, all 15 sites, and why 2 are a different failure

Zero sites are example tokens: these files use explicit `<sha>` / `<base>` placeholders when they mean a
runnable pattern, and no site sits inside a fenced block. **There is nothing in `docs/agents/` a sweep
must dodge** — which removes a whole category of false-positive worry.

Two sites are operands inside commands the reader is told to execute:

- `flake-registry.md:356` — *"the union of `61c2e19d`'s two parent diffs is seven"* … `git diff --name-only main...61c2e19d | grep -ciE 'palette|src/styles'` → `0`
- `flake-registry.md:357` — `git diff main...61c2e19d | grep -icE …`

Both now **fail** (`fatal: bad revision`). A third site is a rev-expression operand, `test-counts-and-splits.md:299`
— *"Reproduces only against `6690966d^`"* — same class. And `flake-registry.md:360` predicted this:
*"prefer the run's own output over this SHA once the branch squash-merges: `61c2e19d` is an ancestor of
`feature/tool-registration`'s HEAD today, but it will not survive the merge."*

Also self-referentially unresolvable: `census.md:40` asserts *"`f1d9501f` is not an ancestor of `main`"* —
a claim about a rev that only this clone can name.

### F5 — Cross-file leverage (9 of 62 non-`features` hashes)

`4c06b1de` **5 files / 14 sites** · `936dcafe` 4 files across 4 directories · `2e63869` 2 files / 6 sites
· `f1102039` 6 sites · `2ae39645`, `a958b8d1` 4 each · `6690966d`, `650bfe55`, `a540e23` 2 each.
High-site-count single-file hashes (`61c2e19d` ×6, `f1d9501f` ×3) have **no** cross-file leverage — fixing
one file clears them entirely.

---

## The two named ADR sites: fixed by this session

Both objects **422 on the server** (`gh api …/commits/<full-sha>` — *"No commit found"*), readable only in
this clone, and **held only by the primary checkout's `.git/logs/HEAD`**. Both are packed, so `git prune`
alone spares them and a `gc`/repack takes them.

**Rank 3 is dead for both.** `git log main --fixed-strings --grep="<subject>"` returns 0 hits for each;
the squash targets `c02ae689` and `c9f91f2d` carry no `(#NNN)`, and `gh api …/commits/<squash>/pulls`
returns `[]` for both. **No PR number may be cited for either.** Rank 4 is declined by 0125 §2's own text.

### Site 1 — docs/decisions/0033-file-completion-inserts-a-path-not-content.md (at the line this report measured, 29 at `ac48f121`) → `560f610`

The hash is the **grammatical subject** of the clause granting a bounded exception to this ADR's own
safety property. Deleting it leaves a normative sentence with no subject — so the anchor must be
**replaced, not removed**. §3's ordering obligation is already satisfied: every claim in the sentence
(one round trip / REJECTED-or-EMPTY settles / relative query unaffected) is restated in its own prose and
pinned by named tests.

The replacement uses rank-1 anchors verified at HEAD — `useCompletionDir`
(`src/hooks/useMentionCatalogs.ts:164`, `pending: dirPrefix !== null && rawPending` at `:181`), the
`Enter` gate's `completionPending` prop (`src/components/chat/ComposerRow.tsx:44`, `:99`, branch at
`:237`–`248`) — plus **rank 2 = ADR 0035**, which states the shipped rule on `main`, hash-free, quoting
the same test titles.

**The line number is the one at the rev this report measured** (29 at `ac48f121`); the ADR fold has since
absorbed 0033's amendment stack into one current statement, so the site now lives in that file's "Two clauses
were corrected by the post-review pass (2026-10-10)" bullet and the number is kept only as the
measurement coordinate. The fix this section records is unaffected and its target is intact.

**Why ADR 0035 and not "ADR 0033's amendment / the Enter-hold":** the nickname `the Enter-hold` appears
**0 times in `docs/`** (5 times in `src/` + `src-tauri/` only — it is a code-comment coinage), and
pointing ADR 0033 at ADR 0033 is a self-reference. Consistency with the code comments was traded away on
purpose; the trade is recorded here because a reviewer will otherwise "fix" it back.

**Correction to the card:** it says PR #231 *"pointed eleven `src/` comments at this ADR by number"*.
Measured: **5 added lines** name `ADR 0033` in #231 (67 → 72 total occurrences across 25 files). The
direction of the claim holds exactly — #231 re-anchored this rule at ADR 0033 by number to escape the
hash — the count does not.

### Site 2 — `docs/decisions/0040-…:57` → `4a6dd8d`

**Empty body confirmed**: `%B` = 63 bytes, `%b` = 1 byte (a newline), single parent. Nothing to quote.
The salvage file records the absence at `docs/research/orphan-commit-hash-citations-in-src.md:598` —
*"note: this object has an EMPTY body, subject only, which is why no quote is possible for it"*.

§3's **corollary** applies and costs nothing here, because the tree still shows everything the sentence
asserts: `attentionCandidates` returns a LIST (`src/lib/attention.ts:164`, its doc comment from `:146`
states the mute defect), `AttentionMemory.spent` is an array (`:123`, doc comment from `:117` states the
single-slot defect), and both regressions exist as describe titles on `main` via `c9f91f2d` —
`attentionStep — R5: an announced pause must not mute the pause underneath it`
(`src/lib/attention.test.ts:921`) and `attentionStep — REGRESSION: one alert per pause, for EVERY pause`
(`:980`). **No claim needs to be lost**; the sentence needed an anchor that resolves.

### Deliberate survivors in these two files (recorded so they are not read as oversights)

The card named 2 sites; these two files hold **5**. The other 3 are **out of this session's approved
scope** ("fix only the 2 named ADR sites") and are left in place, classified for the next session:

| Site | Object | State | Treatment |
|---|---|---|---|
| `0040:53` | `6b8b613` | empty body, **never salvaged**, **0 other citations in the repo** | re-anchor to the same rank-1 anchors as `:57`. **Highest-priority residue**: it sits in the *same sentence* as the site fixed here, so that sentence is now half-anchored. |
| `0033:26` | `2e63869` | 422-gone; 5 further sites in `ADR 0034` | re-anchor to `PRUNED_VCS_DIRS` / `is_skipped_dir` + ADR 0034 |
| `0033:29` | `a540e23` | 422-gone; 1 further site in `ADR 0034:58` | re-anchor to `name_is_completable` — **the symbol is already named in the prose**, only the parenthetical dies |

**The half-fixed sentence at `0040:53`/`:57` is the single most urgent item this file hands forward.**
ADR 0125's own consequence is that a per-site plan *"splits those and produces a half-fixed sentence"* —
this session hit that limit while respecting an explicit scope decision, and says so rather than hiding it.

---

## `docs/roadmap/`: out of scope, and the two tracked files stay

**Out of scope by disposability**, per the table above. Verified: the directory holds 24 files in the
primary checkout and **2** in a fresh worktree; `.gitignore:36` is the rule; the 120 sites cannot be
touched by a session started from this card.

**Removing the two tracked files: decided against.** Three findings, each independently sufficient:

1. **They hold zero hash tokens** (`grep -Eco '\b[0-9a-f]{7,8}\b'` → `0` and `0`; both files state
   *"Citations … name symbols, not line numbers"*). They are not this card's subject at all.
2. **18 tracked references point at them**, three of which are *forward* designations an ADR makes to a
   future reader: `ADR 0074:71` *"**survives the plan's deletion**"*, `ADR 0086:43` *"**it stays the
   authority record**"*, `ADR 0093:57`. Also `CONTEXT.md:40`, `ADR 0049:13`, `ADR 0050:14`,
   `docs/research/silent-turn-settle-…:452` (*"cite it, do not re-file it"*),
   `docs/features/transcript-diff-channel.md:39`, and **a source comment** —
   `src/lib/tauriBoundary.test.ts:47` — which is durable prose under ADR 0125 §1.
3. **They are PARTLY-DURABLE.** Facts with no second home include compaction §4's erase-on-Resume vs
   keep-and-mark fork, and the corpus's **only** citation-rot measurement: *"Of the 159 `file:line`
   citations … 4 (2%) are provably dead … the honest figure is somewhere between 2% and ~40%, not the
   '~45%' an earlier review round asserted."* That measurement is part of the empirical basis ADR 0125's
   rule rests on.

Nothing would have **broken**: `grep -rn 'docs/roadmap' scripts/ .github/ Makefile` → the only hit is a
*comment* in `check-temp-dir-census.sh:14`; no test reads the directory (the one doc-scanning test,
`src/lib/subagentSheetLayout.test.ts:75-77`, reads `docs/features/`). So the cost was purely prose
resolution — which is why "nothing breaks" is not a licence here.

### Two stale claims found while proving that (separate card)

`AGENTS.md:402` and `docs/agents/repo-gotchas.md:217` both assert *"Two files in `docs/roadmap/` have no
durable copy in git"* and name `permissions-section.md` and `issue-91-fetch-hidden-window-follow-ups.md`.
**Neither file exists** — not in the working tree, not in the index (`git ls-files` → 0 hits). The actual
two tracked files are precisely the ones that **do** have a durable copy, on `main`
(`git cat-file -e main:docs/roadmap/<file>` succeeds for both). The warning is inverted: the files it
warns about are gone, and the two it does not name are the recoverable ones. `AGENTS.md:399-404` carries
the same claim. **This is a real defect in always-loaded context** and belongs on its own card, not in
this sweep.

---

## Where the policy lands

ADR 0125's `## Consequences` **line 325** is the only place in the tree stating `docs/` scope, and its
`## Considered options` holds **no** `docs/` option (only quote-then-strip-as-general-policy,
re-point-to-squash, and a CI guard — all rejected). 0125 §1 already demonstrates the in-place amendment
pattern (*"The scope sentence is amended in place in `docs/agents/repo-gotchas.md` … Both point here."*).

**Recommendation: amend 0125's `## Consequences` bullet in place**, in the shape of
`docs/decisions/0121-….md:85` (`**Amended by \`specstream_search\`, 2026-11-30 — …**`), because the
disposability argument is the *reason* that bullet exists and a second ADR would duplicate a scope claim
that already has a home. **A new ADR 0126 is warranted only if** the per-directory classification above
wants its own `## Considered options` record — which is defensible, since 0125 declined the
load-bearingness read and this file is that read.

**Numbering, measured:** `ls docs/decisions/ | grep -oE '^[0-9]{4}' | sort | uniq -d` → **`0086` and
`0121`**. AGENTS.md's ADR bullet asserts `0086` is the only duplicate — **stale**. Max is `0125`, so
**`0126` is free** and creates no new duplicate. Gate is *"no NEW duplicate"*, never *"empty output"*.

**Mechanics** (which files are tracked, the `check-ignore` traps, fold-out-first) stay in
`docs/agents/repo-gotchas.md`, which AGENTS.md designates for *"a `docs/roadmap/` deletion"* — and its
bullet at `:217` must be corrected either way (above).

---

## Evidence

| Claim | Source | Credibility |
|---|---|---|
| 324 tracked / 120 gitignored / 444 total | ADR 0125 §7 instrument run in both the primary checkout and a fresh worktree at `ac48f121` | direct measurement, this session |
| Re-anchorability 62/17/0/7 | subject-grep → `main` squash → `(#NNN)`, all 86 distinct `docs/features/` hashes | direct measurement; method validated on a sample before the full run |
| Closeout cross-tab 43/42/1/34 | class × line-range cross-tabulation, own script | direct measurement |
| `560f610`, `4a6dd8d`, `2e63869`, `a540e23`, `6b8b613` server-gone | `gh api repos/…/commits/<full-sha>` → 422, run authenticated at this HEAD | official source |
| Rank 3 dead for both ADR sites | `git log main --grep` 0 hits; squash targets `c02ae689`/`c9f91f2d` lack `(#NNN)`; `gh api …/pulls` → `[]` | direct measurement |
| `4a6dd8d` empty body | `%B` 63 B, `%b` 1 B, single parent | direct measurement |
| Rank-1 anchors resolve at HEAD | every symbol and test title grepped present (`attention.test.ts:921`/`:980`, `useAttentionAlert.test.ts:768`, `useMentionCatalogs.ts:164`, `ComposerRow.tsx:44/:99`) | direct measurement |
| Roadmap files hold 0 tokens | `grep -Eco` → 0, 0 | direct measurement |
| 18 inbound references | `grep -rn` over `git ls-files` | direct measurement |
| Nothing reads `docs/roadmap/` | greps over `scripts/`, `.github/`, `Makefile`, `src/`, `src-tauri/`, test configs | direct measurement, negative result |
| Front-matter conventions | 19/19 `docs/research/` citing files; `status: retired` in 2 of 35; 0/2 in `docs/reviews/` | direct measurement |

**Method note.** `gh api` was used for server reachability only. `git fetch origin <sha>` was **not** used
anywhere — ADR 0125 §5 proves it vacuous for an object this clone already holds.

## Unresolved Contradictions

- **The card's own figures do not reproduce.** 444 → 324 tracked + 120 gitignored; "eleven `src/`
  comments" → 5; `docs/decisions`+`docs/features` reachable share is **46%** at this HEAD against 0125's
  48%. All are consistent with 0125 §7's own warning that these numbers rot; none changes a decision.
- **`0040:53` vs `:57` scope.** The scope decision was "fix only the 2 named sites"; the evidence says
  they are one sentence. Scope was respected, the residue is recorded above rather than fixed quietly.
- **Whether `29d9563` is exempt or should be translated.** "Translate the coordinate to a durable
  description of the tree state" was offered and not chosen; the exemption is what is decided. If a future
  reader finds an exempt coordinate unreadable, translation is the fallback, not re-anchoring.

## Gaps

- **A card's `spec_path` may name one of the two tracked roadmap files.** Neither carries `task:`
  front-matter, so no card id is discoverable from the tree; `src-tauri/src/storage/db/rows.rs:378`
  documents `spec_path` as *"A Task is NOT a `docs/roadmap/*.md`"*, so the schema tolerates it but the
  board is the only place that knows.
- **The salvage deadline is not reproducible from a linked worktree.** `git reflog expire --dry-run
  --expire-unreachable=30.days.ago --all` here prints thousands of `keep` lines and **0** `prune` lines,
  against the upstream report's figure at a different HEAD. Do not quote the deadline from a worktree.
- **Author intent at `0040:53`/`:57`** (credit-for-a-landing vs evidence-of-a-defect) is a prose
  judgement. This session read both as credit, which is why rank-1 replaced them without a quote.
- **Doc→src line references have already drifted** (e.g.
  `docs/reviews/2026-10-10-composer-caret-and-the-stale-picker.md:22` names `ChatStream.tsx:451, 498`;
  the comment is at `:459`). Pre-existing, caused by #231's own edits; 0125 already records that no guard
  covers doc→src line refs. Out of scope here, adjacent to it.
- **Three counts inside the roadmap files were not re-derived** (9 `.closest()` reads, 35 barrel mockers),
  and both files contain claims now **false at HEAD** (`Badge` "ZERO importers" — `PalettePicker.tsx:5`
  imports it, production via `AppearanceSection.tsx:24`; and follow-ups §8's duplicate is fixed by #155
  via a different route than §8 sketches). If the roadmap files are ever declared durable, these need
  fixing first.

## Next step

**A fresh Session starts from this card and plans the sweep from the classification table above.** In
order: (1) fix `docs/decisions/0040:53` — the half sentence this session created by respecting scope;
(2) the remaining 46 `docs/decisions/` sites, `2e63869`/`a540e23` first for their ADR-0034 leverage;
(3) `docs/features/` — 86 re-anchors, resolving the **4 collision pairs by hand**, exempting the 34
coordinates; (4) the 2 broken `docs/agents/` commands as quote-then-strip; (5) mark `docs/research/` +
`docs/reviews/` historical in prose; (6) amend 0125's `## Consequences` with this policy. **Separate
cards, not this one:** the inverted `docs/roadmap/` durability claim in `AGENTS.md:399-404` and
`repo-gotchas.md:217`, and the `0121` duplicate AGENTS.md does not mention.

## Re-stamp at `92822352` (this branch)

**Appended, not edited.** Everything above stands as the record of what was true at `ac48f121`, measured
by the session that wrote it. ADR 0125 §7 and this file's own convention are that a figure is stamped
with the commit it was measured at, and the house pattern (ADR 0016, ADR 0082) is to leave the original
readable and correct it below rather than overwrite it. This section was written on
`bugfix/orphan-hash-citations-in-docs-sweep`, which recovered this file by cherry-picking the sole commit
of the never-merged `bugfix/orphan-hash-citations-in-docs` — subject: *"docs(docs): classify the 324
docs/ hash citations PR #231 scoped out; fix the 2 named ADR sites"*, body preserved verbatim in PR
#241's squash commit — onto `main` at `92822352`. Every number below is re-measured here, at that
cherry-pick, which is the last commit to touch anything the instrument reads; the re-stamp commit adds
only this section, and this file is one of the instrument's three exempt files, so the figure cannot move
with it.

**The two revs this section used to name for those two commits are retired (2026-12-02).** They were
`0b9e5ad7` (the cherry-picked original) and `338cb051` (the cherry-pick on the sweep branch), and both
were **branch-local hashes** — the exact class ADR 0125 §2 forbids as a citation, "not as a dating anchor,
not as credit for a landing". Neither is an ancestor of `main`, and both are **unresolvable in a fresh
`main`-only clone** (verified by cloning this repo `--single-branch --branch main` and running §7's own
`git rev-parse --verify -q "${h}^{commit}"`). They are still **server-OK by full SHA** — `gh api …/commits/<sha>`
returns exit 0 for both, because PR #241's own ref holds the objects — so this retirement is §2 compliance,
not a salvage, and that distinction is exactly the one §5's server-reachability column exists to keep. They
are replaced here by rank 3 (PR #241) plus the quoted subject, which is what §2's ranking prescribes for
credit-for-a-landing, and by a role name for the measurement coordinate. **Nothing is lost by the
substitution**: both commit messages survive verbatim inside the squash commit's body — measured, not
assumed: 40 non-blank body lines each, 0 missing from `git log -1 --format=%B` on `main`'s PR #241 commit.
This is the one place in the tracked corpus where this card's own instrument minted the rot it was sent to
sweep, and it is fixed in place rather than appended below, because a rev no clone can resolve cannot be
made honest by proximity.

**Re-measured with only this edit applied** (§7's instrument, `{7,8}`, tracked, kept = resolves to a commit
**and** is not an ancestor of `main`): the corpus reads **389** off-`main` sites in 26 files where it read
**390** before, of which the three exempt files hold **35** (ADR 0125) + **151** (the salvage record) +
**92** (this file, was 93), so the **non-exempt residual is unchanged at 111**. The retired sites are
subtracted from the exempt column only, exactly as the arithmetic above intends:
`111 = 389 − 35 − 151 − 92`. Two tokens naming the retired revs remain in this file **on purpose**, in the
paragraph above — they are the retirement notice, and §7's instrument still counts them as hits, which is
the point being recorded rather than an oversight.

### Population: 324 → 325 → 323

| Measured at | Sites | Distinct tokens | Files |
|---|---:|---:|---:|
| `ac48f121` (this file's original run) | 324 | 142 | — |
| `main` = `92822352`, before the cherry-pick | **325** | **143** | **56** |
| the sweep branch, after the cherry-pick | **323** | **141** | **56** |

**All three numbers, deliberately** — the first two are the population, the third is this branch's
progress, and reading only the last one hides the fact that the corpus grew while this card sat unmerged.

- **`ac48f121` → `92822352` is exactly one site, and it is not this card's doing.** `f1b0cbdd` was added
  at `docs/agents/repo-gotchas.md:238` by **PR #233** (`435aca14`). Verified:
  `git log -S'f1b0cbdd' ac48f121..main -- docs/agents/repo-gotchas.md` names `435aca14` and nothing else.
  That file is therefore **2** sites, not 1 — `:237 9cb94746` and `:238 f1b0cbdd` — so **`docs/agents/`
  moved 15 → 16** and the tracked total 324 → 325. Nothing else in the tree changed: `docs/features/` 192,
  `docs/research/` 60, `docs/decisions/` 48 and `docs/reviews/` 9 read identically at both commits. The
  new site is a *measurement coordinate* — line 238 reads *"Re-measured at `f1b0cbdd`: the same command
  prints…"* — which is exactly the class this file's F3 §3 already says must not be re-anchored, and it
  arrived **after** the classification table was written. The table is now one site short of complete.
- **`92822352` → this branch is the 2 sites the cherry-pick removes** (`0033:29 560f610`, `0040:57 4a6dd8d`).
  Both tokens leave the population entirely — neither appears anywhere else in the tracked corpus — which
  is why sites and tokens both fall by exactly 2 (325→323, 143→141) and the file count stays at 56.

### The card's 444, and what the missing 120 actually are

The card's own figure is **444**. **120** of those are `docs/roadmap/` sites sitting in **untracked,
gitignored** files (`.gitignore:36` is the rule), so a session started from the card in a clean checkout
sees 325, not 444. Re-verified here: `git ls-files docs/roadmap/` → **2 files**, and the two of them
together hold **0** hash tokens (`grep -Eco '\b[0-9a-f]{7,8}\b'` → `0` and `0`). The roadmap files are not
this card's subject at all; the 120 belong to files that do not exist in this worktree. This is why the
instrument is `git ls-files`-driven rather than `grep -r` — the exclusion is structural, not a filter to
remember.

### The server strata, now enumerated (the original run left this a carried claim)

This file's Evidence table carried the server state for **5** objects only, and ADR 0125 §7 warned the
server sweep had never been run over the whole `docs/` population. It has now been run over all 143
distinct tokens at `92822352` (`gh api repos/…/commits/<full-sha>`, authenticated, full 40-char shas):

| Stratum | Distinct objects | Sites |
|---|---:|---:|
| **422 — gone server-side**, readable only in this clone | **21** | **35** |
| Present on the server, unreachable from `main` | 122 | 290 |

**19 of the 21 are unsalvaged** — they appear nowhere in
`docs/research/orphan-commit-hash-citations-in-src.md`, so no durable copy of their message exists and a
`gc`/repack takes them (`git prune` alone spares them; they are packed). The 2 that are salvaged are
`560f610` and `4a6dd8d`, the two sites this branch's cherry-pick fixes. Re-measured on this branch the
stratum reads **19 gone / 33 sites** — the same 2 objects leaving, which is the check that the fix removed
the objects from the population rather than merely deleting two mentions of them. **Task 2 is the salvage
of the 19.** Largest holders: `2e63869` 6 sites, `ebbe8ed` 5, then `3ce1319` / `8d5da2b` / `9202099` /
`a540e23` / `d3d6d090` at 2 each, and 13 singletons.

### Re-anchor sub-classes at this HEAD, whole corpus

The table above reports F2's split for `docs/features/` only (86 tokens / 192 sites). Run over the **whole**
tracked population at `92822352` — all 143 tokens / 325 sites — with the same method (subject-grep → the
matched `main` squash → count its `(#NNN)` tags):

| Class | Tokens | Sites |
|---|---:|---:|
| PR-UNIQUE — exactly one tag on the matched squash | **86** | **174** |
| PR-AMBIG — the matched squash carries 2+ tags | **26** | **63** |
| PR-TAG-0 — matched a `main` squash that carries no tag | **1** | **5** |
| NO-SUBJECT-MATCH — the subject never appears on `main` | **30** | **83** |

**Method caveat, and it is load-bearing: the PR tag count comes from the matched squash's *subject*, never
its body.** Three traps, all measured here:

1. `git log main --grep="<subject>"` matches **subject OR body**, and a squash-merge's body contains the
   per-commit subjects of every commit the squash folded. Matching on exact subject *equality* instead
   collapses 142 of 143 tokens into NO-SUBJECT-MATCH — it is not a stricter version of the same method, it
   is a broken one. Reading the tag off the matched commit's **body** is the opposite failure: a squash body
   quotes branch-side commit messages that carry other PRs' numbers, and mints tags the squash never claimed
   (measured: the squash `13821faf` carries **1** subject tag and **11** distinct `#NNN` refs in its body).
2. **A token can match more than one `main` squash, and then `head -1` is a decision, not a fact.** Exactly
   one token does here — `f1b0cbdd`, which matches both `435aca14` `(#233)` and `6ca62433` `(#230)` because
   #230's body quotes #233's commit subject. `git log` is newest-first, so `head -1` lands on `435aca14`,
   which is the right answer; a re-run that sorts differently gets a wrong PR number for it. This is the
   multi-match case, and it is booked as PR-UNIQUE in the table above because the *tag count* is 1 — a run
   that books multi-match as ambiguous instead reads **85 / 173 · 27 / 64 · 1 / 5 · 30 / 83**.
3. The split is **instrument-sensitive** beyond that. Counting `(#NNN)` in the subject reads the table above;
   counting any `#NNN` anywhere in the subject (so prose mentions like *"the PR #206 decline reason"* also
   count) and treating a multi-match as ambiguous reads **76 / 162 · 36 / 75 · 1 / 5 · 30 / 83**. All three
   partition the same 143 / 325. Anyone re-running this must state which rule they used, or the numbers look
   like a disagreement about the corpus when they are a disagreement about the regex. **PR-TAG-0 is stable
   across all of them** — one token, `ebbe8ed`, 5 sites.

Of the 30 NO-SUBJECT-MATCH tokens, **4 are merge commits** (`29d9563` 33 sites, `93b6901` 2, `61c2e19d` 6,
`17000d0d` 2 — 43 of the 83 sites between them), which squash-merge erases by construction; the other 26
are single-parent branch-side commits. This supersedes F2's `docs/features/`-scoped `ABSENT 7 / 42`.

### One correction to this file's own text

The classification table's `docs/decisions/` row reads *"48 sites (2 fixed here; 46 to plan)"*. **The total
is right; the split is not.** `docs/decisions/` at `92822352` holds 48 sites, of which **43** sit outside
the two named files and **5** sit inside them (`0033:26 2e63869`, `0033:29 560f610`, `0033:29 a540e23`,
`0040:53 6b8b613`, `0040:57 4a6dd8d`). The cherry-pick fixes **2**; **3 are left as residue** — Task 3, and
`0040:53` is the half-anchored sentence *Deliberate survivors* already flags as the most urgent item handed
forward. So the residue after this branch is **43 + 3 = 46**, which is the same total the original row gave,
reached by a route that does not hide the 5 inside the two files the reader is told are done.

## The completed classification table — all 325 sites, one verdict each

**Appended, not edited**, in this file's own convention: the table at *Classification — the artifact the
Done-when asks for* stands above exactly as the session that wrote it wrote it, and this section completes
it. The original table could not be complete — it was written at `ac48f121`, and it left `docs/decisions/` as
"46 to plan" because the sweep had not run. The Re-stamp above called it *"one site short of complete"*; the
section *The original table did not sum* below finds that was an understatement — **it summed 31 short**, and
the extra 30 were a whole unclassified slice of `docs/features/`. **The population this table counts is the
325 sites measured at `main` = `92822352`** (the canonical instrument, tracked
files only, the three exempt files excluded; 56 files, 143 distinct tokens). It is counted **at its
measurement point, not re-measured here** — the instrument now reads **104** on this branch, and a table
built from a re-run would silently drop every site that was *rewritten away* rather than *re-anchored*,
which is precisely the class of oversight this table exists to make impossible.

Verdicts are the card's vocabulary — **re-anchor** / **quote-then-strip** / **explicitly-marked-historical**
/ **out-of-scope-by-disposability** — plus **exempt**. Counts are stamped at this branch's HEAD on
**2026-12-02** (Tasks 1–7 merged; the tip is a branch-local commit that the squash will orphan, so it is
dated rather than named — writing that hash here would be the exact defect this card sweeps, and a branch
name does not survive the squash either), and the treatment column names the task that executed each row.

| Corpus | Sites | Verdict | Executed by | Still carries a hash at HEAD |
|---|---:|---|---|---:|
| `docs/features/` — re-run coordinates (`29d9563` ×33, `93b6901` ×2) | **35** | **exempt** | Task 6 declared, Task 8 ratified in ADR 0125's amendment | **35** |
| `docs/features/` — closeout commit-inventory table (lines 126–141: 43 sites, of which 1 is a coordinate) | **42** | **re-anchor** | Task 6 | 0 |
| `docs/features/` — closeout prose citing a change | **43** | **re-anchor** | Task 6 | 0 |
| `docs/features/` — the 15 files outside the closeout | **72** | **re-anchor** | Task 6 | 0 |
| `docs/decisions/` — `0033` + `0040`, the 5 named-file sites | **5** | **re-anchor** | Task 1 removed **2** (`0033:29 560f610`, `0040:57 4a6dd8d`, the cherry-pick); Task 3 removed the **3 residue** (`0033:26 2e63869`, `0033:29 a540e23`, `0040:53 6b8b613`) | 0 |
| `docs/decisions/` — the other 13 files | **43** | **re-anchor** | Task 5 | 0 |
| `docs/agents/` — provenance revs | **14** | **re-anchor** | Task 4 | 0 |
| `docs/agents/` — command operands (reader-runs-them) | **2** | **quote-then-strip** | Task 4 | 0 |
| `docs/research/` — 19 files | **60** | **explicitly-marked-historical** (prose) | Task 7 | **60** |
| `docs/reviews/` — 2 files | **9** | **explicitly-marked-historical** (prose) | Task 7 | **9** |
| `AGENTS.md`, `CONTEXT.md` | **0** | nothing to do — 0 sites in the population | — | 0 |
| **Tracked population at `main`** | **325** | | | **104** |
| `docs/roadmap/` — 22 untracked gitignored files | **120** | **out-of-scope-by-disposability** | not executable — a measurement, not a judgement | not measurable |

**The sum, spelled out so a non-summing table cannot hide an oversight:**
`35 + 5 + 43 + 16 + 157 + 9 + 60 = 325`. Grouped as the card asked for it: 35 exempt + 5 (Task 3, the two
named files) + 43 (Task 5, `docs/decisions/`) + 16 (Task 4, `docs/agents/`) + 157 (Task 6,
`docs/features/`) + 9 (Task 7, reviews) + 60 (Task 7, research) = **325**. And the table's own ten rows sum
the same way: `35 + 42 + 43 + 72 + 5 + 43 + 14 + 2 + 60 + 9 = 325`. The `docs/decisions/` row splits
`5 + 43 = 48`, matching F1; the four `docs/features/` rows split `35 + 42 + 43 + 72 = 192`, matching F1's
per-directory figure exactly and making the rows **disjoint** — no site appears twice, which is the property
the original table lacked (see the next section).

**And the card's 444 reconciles without residue.** F1 already had it: **324** tracked at `ac48f121` + **120**
untracked `docs/roadmap/` = **444**, the card's figure exactly. This table counts the tracked half at the
later `main` = `92822352`, where it is **325** — the one-site difference is the PR #233 site that moved
`docs/agents/` from 15 to 16 — so the same sum reads **445** here. One mechanism explains both, and neither
total was ever wrong; they are the same corpus at two commits.

### The original table did not sum, and this is the oversight it hid

This section's whole reason to exist is the card's warning that **a table that does not sum is how an
oversight hides inside a classification**, so the original table's arithmetic gets stated before its
corrections. Its nine tracked rows read `44 + 42 + 34 + 42 + 48 + 13 + 2 + 60 + 9` = **294**, against a
population of **325**. **The hole was 31 sites**, and it was two things at once:

- **30 `docs/features/` sites had no row.** The first three rows are scoped to the closeout file and sum to
  `44 + 42 + 34 = 120`, exactly that file's population — so they were never the whole of `docs/features/`.
  The fourth row (the 42 AMBIGUOUS sites) reaches into the two files that hold the ambiguous hashes
  (`litellm-provider-connections.md` 24 + `mcp-known-gaps.md` 20 = 44 sites, 42 of them AMBIGUOUS), leaving
  **2** there plus **28** in the 13 files outside all of those — **30 sites in 15 files** that no row named.
  F1's own per-directory line said `docs/features/` was **192**, so the table was silently 30 short of its
  own finding; the file even wrote *"Every `docs/` citation now has a declared treatment"* two lines above
  the table.
- **1 `docs/agents/` site arrived after the table was written** (PR #233, already traced in the Re-stamp).

`30 + 1 = 31`, which closes the gap to 325 exactly. **Nothing in those 30 sites was exotic** — all were
re-anchored by Task 6 — which is the point: the missing rows were not hiding a hard case, they were hiding
an unfinished corpus behind a confident heading. Task 6 re-anchored 157 `docs/features/` sites, and `157 =
42 + 43 + 72`, i.e. the two closeout rows **plus the 72 that had no row**.

### Corrections to the original table's counts

- **`docs/features/` coordinates: 34 → 35.** The original row read `29d9563` ×33 + `93b6901` ×**1**. Measured
  at `main`, `93b6901` appears **twice** — line 128 (inside the inventory table) and line 474 (in prose) — so
  the coordinate class is **35**, not 34. This is the *same* one-site drift the Re-stamp already traced for
  `docs/agents/`: the original table was written at `ac48f121` and the population grew before the sweep ran.
  The exemption's *rationale* is untouched; only its count moved.
- **`docs/features/` inventory-table: 44 → 42, and prose: 42 → 43.** The original inventory row counted all
  sites in lines 126–141 as re-anchorable. Measured, that range holds **43** sites, one of which is
  `93b6901` at line 128 — a coordinate, not a citation, so it belongs in the exempt row: **42** re-anchored
  from the table. The remaining closeout non-coordinate sites are **43**, one more than the original prose
  row claimed. The three closeout rows now sum `42 + 43 + 35 = 120`, matching the file exactly. F3's
  cross-tab (`43 inventory / 42 prose / 34 coordinate / 1 NO-PR`) is the same measurement read with the
  coordinate split differently; this is the reading that makes the rows disjoint.
- **A missing row added: the 15 `docs/features/` files outside the closeout — 72 sites, re-anchor.** This is
  the 30-site hole above, made a row. They are not a footnote to the closeout; 44 of the 72 sit in the two
  files whose PR numbers are ambiguous, which is where F2's "resolve 4 collision pairs by hand" work
  actually landed.
- **`docs/decisions/` "2 fixed here; 46 to plan" → 5 + 43, all executed.** The Re-stamp already corrected
  the *split*; this row records that both halves have now been done, and that "46 to plan" is spent.
- **`docs/agents/` 15 → 16**, per the Re-stamp (`repo-gotchas.md:238`, PR #233). Split 14 re-anchor + 2
  quote-then-strip, as F4 predicted; F4's 13 + 2 was against the 15-site population.
- **`docs/research/` 60 and `docs/reviews/` 9: unchanged, and now executed.** Both were *planned* verdicts
  above; Task 7 wrote the markers. 19 research files and 2 review files carry one, and all 69 sites remain.
- **The two new rows the prior session could not know.** (1) **The 19 salvaged messages.** Task 2 quoted the
  full text of the 19 server-gone objects that had no durable copy into
  `docs/research/orphan-commit-hash-citations-in-src.md`; those objects are a *salvage* treatment, not a
  citation treatment — the site that names a removed object is naming it, which is §6's distinction. (2)
  **The 3 residue sites.** `0033:26`, `0033:29` and `0040:53` were recorded above as *out of scope, left in
  place, classified for the next session*. They are no longer residue: Task 3 fixed them, and `0040:53` —
  the half-anchored sentence this file called the most urgent item handed forward — is closed.

### The residual, stated honestly: 104 sites carry a hash **by decision**

The instrument on this branch reads **104 sites / 37 distinct tokens / 22 files** (exclusions applied). Every
one is a decided survivor, and each is named above:

| Residual class | Sites | Files | Why it stays |
|---|---:|---:|---|
| Re-run coordinates (`docs/features/`) | **35** | 1 | An address a claim is re-run against, not a citation. Both objects are **server-present**; ADR 0125's amendment carries the exemption and the reason a PR number cannot substitute. |
| `docs/research/` marked-historical | **60** | 19 | Dated artefacts. The rev is part of the record of what was observed on a day; rewriting it falsifies the artefact to tidy a count. Each file now carries a prose marker. |
| `docs/reviews/` marked-historical | **9** | 2 | Same, on the prose route — 0/2 have front-matter, and `2026-11-07:59` is the precedent. |
| **Total residual** | **104** | 22 | |

**And three exempt files, which the instrument excludes and which are exempt in prose, not by filter.** At
this HEAD they hold **279** off-`main` sites between them: ADR 0125 itself **35** (28 in §5/§6 + the 7
coordinate tokens its amendment adds), the salvage report **151**, this file **93**. With the three `grep -v`
exclusions removed the same instrument reads **383 sites / 25 files** at this HEAD and **481 / 58** at
`main` = `92822352`; `325 = 481 − 28 − 128` and `104 = 383 − 35 − 151 − 93`. Each of the three says in its own
body that it is exempt and why. **The exemption must be declared in prose, not enforced by a filter** — a
filter makes a deliberate survivor indistinguishable from a directory nobody looked at, which is the exact
ambiguity this table exists to close.

### The two 35s are **disjoint** — do not merge them

| | What it counts | Objects | Sites | Server |
|---|---|---:|---:|---|
| **Exempt** | re-run coordinates that stay | **2** (`29d9563`, `93b6901`) | **35** | **present** (both re-tested at this HEAD through `gh api`, branched on exit status) |
| **Gone** | objects the server refuses with `422` | **21** | **35** (22 `docs/decisions/`, 6 `docs/reviews/`, 6 `docs/features/`, 1 `docs/research/`) | **422 — gone everywhere** |

**Measured intersection: 0 sites.** Neither coordinate is in the 21-object set, and no `422` object is a
coordinate. The 21-object / 35-site stratum was re-derived first-hand for this section — all 143 distinct
tokens of the 325-site population through `gh api repos/…/commits/<full-sha>`, full 40-char shas, branched on
exit status per ADR 0125 §5 — and it reproduces the Re-stamp's figure exactly. **A reader who merges the two
sets will either salvage objects the server still serves or delete dead objects that were decided to stay.**
Of the 21, **19** had no durable copy of their message and were salvaged by Task 2; the other 2 (`560f610`,
`4a6dd8d`) are the two sites Task 1's cherry-pick removed, which is why the stratum reads 19 objects / 33
sites after this branch.

### What this file promised, and what was actually done

*Next step* above listed six items in order. All six are closed, with two ordering deviations worth naming:
(1) `0040:53` — closed by Task 3, and Task 3 took all 5 named-file sites in one pass rather than the residue
alone, which is what ADR 0125's own per-hash consequence recommends for a half-fixed sentence; (2) the 46
`docs/decisions/` sites — closed as **43** by Task 5, because 3 of the 46 were the residue, already counted
in row 5; (3) `docs/features/` — closed by Task 6, **157** re-anchored with the 4 collision pairs resolved by
hand, and the coordinate class **exempted at 35 rather than 34** (correction above); (4) the 2 broken
`docs/agents/` commands — closed by Task 4 as quote-then-strip, together with 14 provenance revs; (5) mark
`docs/research/` + `docs/reviews/` historical in prose — closed by Task 7, 69 sites across 21 files;
(6) **amend ADR 0125's `## Consequences`** — closed by Task 8, as an appended `## Amendment (2026-12-02)`
plus a `## Considered Options (amendment)`, **not** a new ADR. The recommendation above left that last choice
open ("*a new ADR 0126 is warranted only if…*"); the human chose the amendment, `0126` has since been taken
by PR #232, and the amendment carries the rejected-uniform-policy option that a second ADR would otherwise
have held. **Still on its own card, and untouched here:** the inverted `docs/roadmap/` durability claim at
`AGENTS.md:399-404` and `repo-gotchas.md:217`, and the `0121` duplicate `AGENTS.md` does not mention.

### Post-script: what merging `origin/main` after the measurement point added — **7 sites, in one file, not two**

The table above counts **325** sites at `main` = `92822352` and counts them **at that measurement point, deliberately** — restated here rather than implied, because this branch then merged current
`origin/main` = `23381ef6` and the merge moved the corpus. Nothing above is edited; every figure below was
re-measured first-hand with §7's instrument (`{7,8}`, tracked files only, the three exempt files excluded,
kept = the token resolves to a commit **and** is not an ancestor of the commit the population is measured
against) at each of the three commits named.

| Measured at | Filtered population | Files |
|---|---:|---:|
| `main` = `92822352` (the table's measurement point) | **325** — 16 `agents` / 48 `decisions` / 192 `features` / 60 `research` / 9 `reviews` | 56 |
| `origin/main` = `23381ef6` (post-merge `main`) | **332** — same, `research` 67 | 57 |
| this branch's HEAD (post-merge, Tasks 1–8 executed) | **111** | 23 |

**The merge's delta is +7 sites, and all 7 are in one file, not split across the two new research files.**
Three `docs/` files arrived between the two `main`s (`git diff --diff-filter=A 92822352 23381ef6`): ADR 0127
and the two research notes. Measured individually:

- **`docs/research/board-notes-success-ink-the-three-notes-lose-amber.md` — 7 sites on 3 tokens**: the branch
  HEAD its front-matter `verified-by:` stamp names ×3 (lines 4, 46, 63 — the first inside the stamp, above the
  H1), the commit that authored the durable rule the card cites as its authority ×1 (45), and the sibling
  commit whose own message is quoted as primary evidence ×3 (238, 261, 441). All three resolve to commits and
  none is an ancestor of `origin/main`, so all seven are real instrument hits. All three are **server-present**
  — `gh api …/commits/<full-sha>` for all three returned **exit 0**, branched on exit status per §5 — and all
  three are held by the ref `origin/feature/ready-mark-siblings`. They are **not named by hash here**: this
  section is exempt material and the tokens are dead to `main`, so they are identified by role, the way Task
  7's markers identify theirs; the instrument above is what pins them to lines.
- **`docs/research/enabled-tools-does-not-gate-narrow-replace-or-intersect.md` — 0 sites.** Its three
  hash-shaped tokens are: the measurement-point `main` squash named above ×3 (lines 4, 456, 502), which **is**
  an ancestor of `origin/main` and is therefore rejected by the instrument as a compliant rank-4 citation; the
  crates.io registry hash inside a filesystem path (453), which resolves to **no commit object**; and the tail
  of the front-matter `task:` UUID (5), which likewise resolves to **no commit object**. It carries **no
  marker**, and that is not an oversight: the marker's sentence asserts that the revs a file names are
  unreachable from `main`, and here that sentence would be **false** — the file says so of itself at
  `:500-502`, "*No branch-local hash is used as a citation.*" Marking it would manufacture a dead coordinate
  where the instrument finds none.
- **`docs/decisions/0127-….md` — 0 hash tokens of any shape**, so nothing to declare.

**So the card's "+7 sites across 2 files" is corrected here to +7 across 1 file**, and the correction is
written rather than quietly absorbed: a reader sent to find a second marked file would hunt for a survivor
that does not exist, which is the mirror image of the hole this file's non-summing table used to hide.

**The post-merge residual is therefore 111 sites, and every one of them is decided**: **35** exempt re-run
coordinates + **67** `docs/research/` marked-historical (60 + the 7 above) + **9** `docs/reviews/`
marked-historical = **111**. The `docs/research/` file count moves 19 → **20**. The arithmetic of the marked
set, measured: `docs/research/` holds **38** tracked files, **20** carry sites and **20** carry a marker, and
those two sets **coincide exactly**; 2 files carry no hash token at all, and the remaining 16 carry
hash-shaped tokens that are all either `main`-reachable or not commits — which is why the marker count tracks
the *site-carrying* count and not the directory.

**These 7 sites do not touch the two 35s, and those two 35s remain disjoint.** The 7 sit on 3 objects, none
of which is one of the **2** coordinate objects the *Exempt / Gone* table names above and none of which the
server refuses — all three return **exit 0**, not `422` — so that table keeps its **measured intersection of
0 sites**, and the reminder stands: the **35 exempt re-run coordinates** are not the **35 sites citing the
21 `422`-gone objects**, and the new 7 belong to neither set. (The two coordinates are named by role rather
than by hash here, so this section adds **0** hash tokens of its own.)

**Marker placement, measured.** The marker is the first body line under the H1, **line 14**; the file's first
instrument hit is **line 4**, inside the YAML `verified-by:` stamp *above* the H1, which **no prose marker can
precede** — the same limit Task 7 recorded for the front-matter-stamped files, whose precedent this follows
(`drop-seeded-discuss-stage.md` and `edit-task-cannot-clear-a-field.md` name the stamp's rev from below it;
`whole-window-jank-renderer-saturation.md` names one the stamp *deliberately* avoids). The marker identifies
its three revs **by role** — the branch HEAD the stamp names, the commit that authored the durable rule, the
sibling commit whose message is quoted as evidence — and quotes **no hash**, so it adds **0** tokens: the
instrument reads **111 before and 111 after** this section and the marker, and the only diff is the line
numbers below line 12 of that file shifting by 2.

**Unfiltered reconciliation, re-run at all three commits.** With the three `grep -v` exclusions removed the
same instrument reads **488 sites / 59 files** at `origin/main` = `23381ef6`, **390 / 26** at this HEAD (the
pre-merge branch tip read **383 / 25**; the +7 is this file), against **481 / 58** at `main` = `92822352`.
The exemption identity still closes: `111 = 390 − 35 (ADR 0125) − 151 (the salvage report) − 93 (this file)`,
and the three exempt files are exempt **in prose, not by filter**, exactly as stated above.

**One claim the merge made stale, left standing.** The marked file asserts its authority — `docs/css-theme-tokens.md`
§ "A mark's ink is a claim" — *"does not exist on `main`"*. That was true of the `main` its base held. Measured
now, the rule is on `main`: the squash of PR #233 landed it *before* `main` = `92822352`. The prose is **not
rewritten** — §Consequences' accounting idiom, correction below rather than inside the artefact — and the
marker carries the correction in a parenthesised clause ("*the rule itself reached `main` afterwards*"). Every
measurement in that file is untouched, and none of this section's additions quote a dead hash.

