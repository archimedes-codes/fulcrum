---
status: current
last-verified: 2026-12-02
task: tsk_8f47d34f-7093-4180-9991-69a71b589d62
verified-by: >-
  Local re-measurement at HEAD f343d98a (2026-12-02) in the worktree
  /home/daniel/Coding/Fulcrum/archimedes-docs-hygiene-consolidation, branch
  feature/docs-hygiene-consolidation off main. Five parallel researcher
  dispatches, each read-only, each verifying git rev-parse --show-toplevel
  before its first command. Instruments named per claim: scripts/check-file-size.sh's own
  code_lines/walk_tracked_files/classify_file/inline_test_split functions extracted by line
  range and eval'd (not reimplemented); python3 + PyYAML for front-matter classification;
  gh api (exit-status branched) against repos/archimedes-codes/archimedes for CI runs and
  commit reachability; git remote prune --dry-run only, the destructive form never run.
  Historical figures re-derived at their own stated bases via git show, never by checkout.
  Every correction in this report is reproducible from the command named beside it.
---

# Docs-hygiene consolidation: seven backlog cards, re-measured at HEAD

> ## A note on the citations below
>
> This reading cites files the mail-app documentation pass deleted — `ChatStream`, `SpacesList`,
> `TasksBoard`, `TaskDetailDialog`, `PermissionReport.tsx`, `AgentRow.tsx` — so any LINE-NUMBERED
> citation into them is stale, and a reader following one lands on nothing. Its `status:` stays
> `current` because the FINDING outlives the file: the mechanism it measured is elsewhere or is
> still live. Re-check a path before trusting one here.


**The settled question.** Card `tsk_8f47d34f` consolidates seven docs/comments defects into one
branch and states *"This is a container, not a discovery. Every defect here is already specified in
its own card… Do not re-derive them."* This report re-derives them anyway, because items 2, 3 and 7
each carry an explicit *"re-measure at your own HEAD, refs move"* instruction — and re-measuring is
what the branch's correctness depends on.

**The answer.** The card's premise is wrong in the direction that matters. These defects are cheap,
but they are **not** already specified. Re-measuring at `f343d98a` falsified or reframed **four of the
seven source cards**, found **one defect no card lists**, and surfaced **a live sentence that invites
deleting two files the card says must be kept.**

## Scope decisions taken (owner, 2026-12-02)

| Item | Decision | Consequence |
|---|---|---|
| 1 | **Include `docs/research/`** in the YAML sweep | 30 files / 36 keys, not 22 / 27 |
| 4 | **Full class** — delete prose totals across all ~8 files | not `commands/tasks.rs` alone |
| 5 | **Shrink to what is true** — stamp dates, fix the `SpaceTabs.tsx` claim, fix ADR 0113's rotted amendment | the "stale-figure sweep" is not run |

## Executive Summary

| # | Card | Claim | Verdict at HEAD `f343d98a` |
|---|---|---|---|
| 1 | #63 | 11 `docs/features/` files silently truncated | **TRUE** — and the card's "2 more" figure is unreproducible; a **third mechanism** is undocumented; `docs/research/` has 8 more |
| 2 | #65 | Durability claim names a dead file | **TRUE, and worse** — `repo-gotchas.md:234` actively instructs the reader to delete the survivors |
| 3 | #66 | Dated ADR arithmetic has moved on | **FALSE** — every figure verifies; purely a *dating* defect, nothing to renumber |
| 4 | #55 | One header says 26, tree holds 27 | **TRUE, and it is a class** — rot in ≥8 files, already self-propagated into a test doc comment |
| 5 | #54-orphan | Size docs "stale throughout" | **LARGELY FALSE** — both correlations reproduce exactly; the ledger is perfect; the human-decision rows were already dropped |
| 6 | #56 | Name the flake with its run IDs | **TRUE, but one of its three run IDs is not evidence** and must be dropped |
| 7 | #67 | 6 prune-orphanable revs | **7**, not 6 — and "unrecoverable" is wrong; all 7 are recoverable |

---

## Findings

### Item 1 — Front-matter YAML sweep (card #63)

#### The 11-vs-3 conflict resolves in the card's favour

An intermediate reading of this session counted 3 truncated files, not 11. **That reading was wrong
and the card is right.** Card #63 says *"the worst are `image-attachments.md`, `model-selection.md` and
`thinking-display.md`"* — that names the extreme cases, not the total. "The worst are" ≠ "there are 3".
The card's 11 is the union of those 3 (which collapse to the 2 characters `PR`) and **8 partial
truncations**:

| File | Intended | Parsed | Lost |
|---|---|---|---|
| `task-board-known-gaps.md` | 25,097 | 12,760 | 12,337 |
| `mcp-known-gaps.md` | 5,670 | 496 | 5,174 |
| `subagent-sessions.md` | 5,206 | 2,922 | 2,284 |
| `permissions-model.md` | 4,765 | 167 | 4,598 |
| `transcript-diff-channel.md` | 3,090 | 1,561 | 1,529 |
| `model-selection.md` | 1,899 | **2** (`PR`) | 1,897 |
| `attention-alert-click-known-gaps.md` | 968 | 30 | 938 |
| `codemode.md` | 630 | 212 | 418 |
| `codemode-known-gaps.md` | 620 | 28 | 592 |
| `image-attachments.md` | 117 | **2** (`PR`) | 115 |
| `thinking-display.md` | 92 | **2** (`PR`) | 90 |

**29,972 characters are silently discarded in that class alone.**

#### Definitive classification — all 34 `docs/features/*.md`

Instrument: `python3` + `PyYAML`, `yaml.safe_load` on the extracted front-matter block, multi-line and
continuation aware. Classes: **A** parses clean but truncates silently · **B** raises · **C** no
front-matter block · **D** correct.

**A = 11 · B = 11 · C = 2 · D = 10.** (The 18 "parse OK" from a naive first pass = 11 class-A + 7
clean; adding `window-state-render-webviews`, which parses and round-trips, gives D = 10.)

Class C is `tool-call-output.md` and `tool-card-zcode-style.md` — both open with `# Heading`, no block
at all.

#### The card's mutual-exclusivity claim is wrong, and it is the trap the fixer hits

Card #63 asserts the two mechanisms are *"mutually exclusive per file"* and that a file missing its
`|`/`>` indicator *"CANNOT truncate silently; it raises the ParserError and fails loudly."* **That is
true of only 6 of the 11 class-B files.** The other **5 are single-line** and fail on a *third,
entirely undocumented* rule — a `: ` (colon + space) inside a plain scalar raises
`ScannerError: mapping values are not allowed here`:

| Class-B subclass | n | Files | Mechanism |
|---|---|---|---|
| Multi-line, missing `|`/`>` | 6 | `backlog-empty-content-and-permission-notes`, `chatstream-decomposition`, `godfile-decomposition`, `improvement-correctness-seams`, `issue-96-temp-dir`, `transcript-render-perf` | `ParserError` from continuation lines |
| **Single-line, `: ` in plain scalar** | 5 | `improvement-boundary-residue`, `litellm-provider-connections`, `manual-list-order`, `palettes`, `task-detail-modal` | `ScannerError: mapping values are not allowed here` |

**The card's "2 more truncated by the missing-indicator mechanism" does not exist in the tree.** A
missing indicator never truncates — it raises. The card's own mutual-exclusivity logic refutes its own
"2 more". Drop that figure from the brief.

#### Two findings that change scope

1. **The defect is per-KEY, not per-file.** A third key, **`re-verified:`**, carries it. Four files need
   **two** keys repaired — `godfile-decomposition-closeout` (rv 2,101),
   `improvement-boundary-residue-closeout` (rv 1,119), `improvement-correctness-seams-closeout`
   (rv 2,275), `transcript-render-perf-known-gaps` (rv 309). A fixer working from the card's
   `verified-by`-only framing leaves these broken.
2. **`docs/research/` has 8 same-class defects** (owner decision: included). Silent:
   `windows-child-console-window` (3,499 → 284, six bare ` #N`, **3,215 chars lost**). Raising:
   `agent-errors-rs-per-family-guarantee…` (2 keys), `commands-tasks-rs-the-split-declined…`
   (2 keys), `database-size-unbounded-transcript-growth`, `edit-task-cannot-clear-a-field`,
   `production-godfile-census-and-the-size-metric` (2 keys),
   `taskdetaildialog-artifact-guard-ownership`, `whole-window-jank-renderer-saturation`.
   **`docs/decisions/` (120 ADRs) is completely clean.** `docs/agents/`, `docs/reviews/`,
   `docs/roadmap/` have **zero** A/B defects (their no-front-matter files are by design, not defects).

#### The fix: one uniform edit — and the tempting fix is actively harmful

**Add `>-` after the key, indent the value by 2 spaces. Nothing else.** For multi-line values the
continuation lines are already at 2 spaces; leave them exactly as they are.

Tested on all 11 class-A files against the true intended length:

| Variant | Result |
|---|---|
| **Add `>-`, leave text untouched** | **11/11 exact** — parsed length == intended length |
| Rewrite ` #N` → `(#N)`, no indicator | **FAILS on 3 files** (`mcp-known-gaps`, `model-selection`, `permissions-model`) → `ScannerError` |
| Both | Parses, but inflates the value +2 chars per `#N`; never byte-exact |

**Why the rewrite variant fails, and why it is harmful even where it parses.** Un-hiding text that was
hidden inside the fake "comment" *exposes a `: ` that was previously swallowed*, converting a class-A
file into a class-B file. And it **rewrites the historical record** — turning `PR #4` into `PR (#4)` —
in files whose prose deliberately distinguishes a PR number from an issue number. `model-selection`
says so in terms: *"the `(#152 #154 #155 #156)` group in its subject is the ISSUE list, not PRs."*
Fix (iii) would destroy that distinction six times in that one file. **The repo's `(#123)` rule is a
rule about plain scalars.** Inside a `|`/`>` block scalar a `#` is literal text — a comment cannot open
there — so the indicator makes the rewrite unnecessary.

Total: **30 files / 36 keys** (22 / 27 in `docs/features/` + 8 / 9 in `docs/research/`), zero textual
rewrites, provably lossless. Proven in scratch copies under `~/.cache/fm-sweep/`: applying the edit to
all 34 `docs/features/` files moves `A=11,B=11` → `A=0,B=0` at exact intended length on **27/27 keys**,
and every file's **body bytes are `md5`-identical after the closing `---`** — the fix is provably
confined to front-matter. Hazard scan: **0 hits** across all 27 values (no trailing whitespace for `>-`
to chomp, no leading indicator character, no tabs).

#### Two corrections to the repo's own mandated procedure

`docs/agents/repo-gotchas.md` ships a re-runnable awk length check and mandates running it HEAD-vs-worktree
after every front-matter edit. That procedure is **correct for its purpose and insufficient for this one**:

- **The awk check cannot verify this fix.** After adding `>-`, the value's first physical line is the
  bare indicator, so **all fixed files print `raw=2 yaml=2`**. "All 2s" is the *success* signature here,
  and it is indistinguishable from the 8 already-healthy block-scalar files. Pass/fail must come from a
  YAML parser.
- **The awk instrument errs in both directions.** 3 **false positives** — `chatstream-decomposition`,
  `godfile-decomposition`, `issue-96-temp-dir` are class **B** (they do not parse at all), but awk cannot
  know that and reports a *silent* truncation for a file that fails **loudly**. And it **understates**
  every multi-line value, because it reads only the first physical line: `backlog-empty-content…` reports
  `raw=88` for a **4,130**-char value; `transcript-render-perf` reports `raw=147` for **3,973**. It is
  blind to all 8 block-scalar files (`raw=2 yaml=2`), and misses 8 of the 11 class-B files entirely.
- It remains right for exactly what it claims: a cheap HEAD-vs-worktree **regression** diff, where both
  sides share its blindness and a delta is still meaningful. **Do not use it to size the problem or to
  declare a file fixed.**

#### Do not touch

- **The 8 files whose values already carry `>-`** (`anthropic-output-ceiling`, `codemode-transcript-contract`,
  `honest-turn-outcome-surfaces`, `keenable-search`, `malformed-tool-call-arguments`,
  `provider-disposition-durability`, `specstream-search`, `supervisor-log-diagnostics`). They contain bare
  `#N` **legally**. A blanket ` #N` → `(#N)` sweep corrupts 8 healthy files.
- **`window-state-render-webviews.md`** — multi-line with no indicator, but its continuation happens to
  fold byte-exact (363 → 363) and contains no ` #` or `: `. It is **fragile, not broken**. "Fixing" it
  changes the parsed value's whitespace and breaks the mandated length check. Flag separately as hardening.
- **Class C (2 files).** Adding front-matter means inventing `status` / `last-verified` / `verified-by`
  content. That is authorship, not repair — **a fabricated `verified-by` is a false claim of verification.**
  Leave, and note the gap.

Instrument artefacts a checker must survive: `last-verified:` parses as `datetime.date` not `str`
(false positive on all 32 files if compared to a character count); an empty `superseded-by:` yields
`None`; a quoted scalar loses its 2 quote characters (reads as a false "2-char truncation"). All three
were hit and fixed while building the instrument.

---

### Item 2 — `docs/roadmap/` durability claim (card #65)

#### Both named files are gone from every ref — and one of the names was never a file

`permissions-section.md` and `issue-91-fetch-hidden-window-follow-ups.md` are **absent from disk, from
the index, and from every commit tree on every ref** (verified by walking `git log --all --format=%H`
and `git ls-tree -r` per commit — zero hits for either path).

The two names fail differently, and the difference matters for the fix:

- **`issue-91-fetch-hidden-window-follow-ups.md`** was *never* tracked — the doc itself already says so
  at `:254`. It was a genuinely unrecoverable untracked file and it is simply gone. The doc's
  "reconstruct it" guidance is moot.
- **`permissions-section.md`** never existed under that exact name — but **a 15-file
  `permissions-section-*` family did, and it was tracked**: added 2026-10-28 across `aa0075f8` /
  `998dba47` / `be2046d4` / `9415fbea`, deleted wholesale in **`a7c2850f`** (2026-10-29, *"docs: correct
  the last two falsified glossary entries; drop the in-flight plan set"*). So the doc is wrong **in kind,
  not just in count**: those files are fully recoverable from `a7c2850f^` — the exact opposite of "no
  durable copy in git". `docs/features/permissions-model.md` (tracked) is the shipped successor page.

#### The direction of the claim has inverted

At HEAD, `ls docs/roadmap/` and `git ls-files docs/roadmap/` return **the same two files**. The directory
holds **zero** untracked files; `git ls-files --others --ignored --exclude-standard docs/roadmap/`
**prints nothing**. "Two files in that directory have no durable copy in git at all" describes an
**empty set**.

The `~22 gitignored files` framing is *not* in `AGENTS.md` or `docs/agents/` — it lives in
`docs/research/off-main-hash-citations-in-docs-the-classification.md` at `:30, :64, :535, :608, :616`,
which carries `last-verified: 2026-12-01`. Under the repo's own rule that is **dated history**, not a
current claim. Flagged, not corrected.

#### The finding that matters most is not on the card

`docs/agents/repo-gotchas.md:232-234` characterises the two tracked survivors as *"a small legacy
residue from runs that force-added them"* and concludes *"**That residue is what to clean up**, never
the pattern to copy."*

**That is false for both survivors, and it is a live instruction to delete them.** Their provenance is
the opposite of force-add residue:

| | `compaction-recovery-hardening-follow-ups.md` | `frontend-component-extraction-follow-ups.md` |
|---|---|---|
| Lines | 317 | 208 |
| Commit-hash tokens | **0** | **0** |
| Tracked files citing it by name | **8** | **7** |

**13 distinct tracked referrers**: `CONTEXT.md`; ADRs `0049`, `0050`, `0074`, `0086`, `0093`;
`docs/features/improvement-boundary-residue-closeout.md`, `docs/features/transcript-diff-channel.md`;
`docs/research/silent-turn-settle-after-announcing-a-write.md`; reviews `2026-10-19`, `2026-10-22`,
`2026-10-30`; and **`src/lib/tauriBoundary.test.ts:47`** — a live source citation.

Their own provenance refutes the label outright. Commit **`26d0282b`** (2026-10-23) is titled *"docs:
write the follow-ups file that survives the plan's deletion on ship"* and states in its body: *"Every
'deliberately not fixed' note this program wrote was scheduled to vanish with it… Precedent exists and
is explicit: `compaction-recovery-hardening-follow-ups.md`, which has carried accepted and resolved
items since 2026-10-14."* Both carry front-matter `status: approved`.

**The keep decision stands; the reason the doc gives is wrong, and the wrong reason reads as a to-do.**
This is the highest-consequence clause in either defect. Zero hash tokens also explains why the
off-main-hash sweep never needed to touch them.

#### Instrument verified as documented

```
git check-ignore docs/roadmap/compaction-recovery-hardening-follow-ups.md        → exit=1  (tracked)
git check-ignore --no-index -v docs/roadmap/…                                    → .gitignore:36:docs/roadmap/  exit=0
grep -n "docs/roadmap" .gitignore                                                → 36:docs/roadmap/  (number still correct)
```

`AGENTS.md`: the false clause is **`:402-403`** ("Two files in that directory have no durable copy in
git at all"). The check-ignore clause at `:400-402` and the green-suite clause at `:407-409` are
correct. `:387-397` (the force-add bullet, "14 files" / "4,500-line refactor") is explicitly historical —
no change. `:196-201` ("plans … deleted on ship") — no change.

---

### Item 3 — ADR-collision arithmetic (card #66): the card is wrong, nothing needs updating

**Every numeric claim in the section verifies.** At HEAD: **120 files, 118 distinct numbers**; the gate
`ls docs/decisions/ | grep -oE '^[0-9]{4}' | sort | uniq -d` prints **exactly** `0086` and `0121`; all
four filenames at `:315-318` are present and match verbatim.

| Claim | Classification | Truth |
|---|---|---|
| "TWO numbers each used by two files" + 4 names | undated, present tense | **True** — stamp it |
| 2026-11-02: 81 files / 80 distinct, prints `0086` | **explicitly dated** | **Honest** — reproduces at `4124bde8`. **Preserve unchanged** |
| 2026-12-01: 117 files / 115 distinct | **explicitly dated** | **Honest** — reproduces at `6ca62433`. **Preserve** |
| `0121` landed on `ec5f4f37`, `4fa1a9f3` | dated by commit | **True** — `ec5f4f37` 2026-11-27 adds one, `4fa1a9f3` 2026-11-30 adds the other |
| `0088`/`0087` taken → shipped `0089` | narrative history | **True** — all three present |
| "0001–0089 held 80 distinct, so 9 are missing" | **undated, present-tense-looking** | **Still true** — same nine gaps (`0001`–`0005`, `0009`, `0012`, `0058`, `0059`) hold across the whole 0001–0127 range. Stamp, don't rework |
| `e0f3811e` / `0101` / `0102` / shipped `0103` | dated by commit | **True** |

**So DEFECT 2 is purely a dating defect** — two undated present-tense claims and a missing current
snapshot. **No figure gets updated.** The fix is additive: stamp the opener with HEAD + the current
totals, name the commit beside each dated snapshot, and add the current-agreement caveat.

**One precision note worth capturing.** `117/115` is honest but ambiguous: 2026-12-01 alone moved it
`117/115 → 118/116 → 119/117` across `6ca62433 → ac48f121 → 92822352`. Naming the commit removes the
ambiguity without touching the number — which is precisely what the card asked for.

**The directory-vs-index hazard is currently unobservable.** At HEAD the two sets are **identical**: 120
files each, 118 distinct each, `--others --exclude-standard` empty, `--others --ignored` empty, basename
diff empty. The reasoning at `:331-335` is sound; the divergence is simply not present today. Say so
rather than weakening the rule — a concurrent in-flight wave at width ≥2 is exactly what re-introduces it.

**`AGENTS.md` is already consistent.** `:311` and `:319` name **both** `0086` and `0121`, and `:317-323`
states the gate as *"no NEW duplicate, not 'no duplicate'"* with the "a gate that always fails is worse
than no gate" rationale. **No change required** — an earlier report claiming otherwise is refuted.
`AGENTS.md:312` ("re-measure with the command below rather than trusting this list") is the precedent
sentence `repo-gotchas.md` should mirror.

---

### Item 4 — Prose totals (card #55): one line is a class

#### The counting trap, confirmed and widened

```
grep -c '#\[tauri::command\]' src-tauri/src/commands/tasks.rs   → 27
grep -c 'tauri::command'      src-tauri/src/commands/tasks.rs   → 28   ← line 3 spells it in prose
```

**The trap is worse than one file.** The *bracketed* pattern also matches doc-comment prose elsewhere, so
`grep -c '#\[tauri::command\]'` disagrees with the real command count in **7 of 39 files** in that
directory (`settings.rs` 18 vs 15, `window_state.rs` 4 vs 2, `spaces.rs` 6 vs 5, and four test files that
report 1–3 but hold 0). This is the exact failure `docs/agents/test-counts-and-splits.md:13-24` already
documents for `#[test]`, and that file states the rule at `:7-8`: **"No total is recorded in this file on
purpose. A test count is correct only for one commit."** `commands/tasks.rs` violates a rule the repo
already wrote down — **and its prescribed re-count instrument is the instrument that file says is wrong.**

#### The rot is a class, and it self-propagated in one commit

Re-measured every prose count in `src-tauri/src/commands/` (39 files) plus the two adjacent carriers:

| Site | Says | Measured |
|---|---|---|
| `commands/tasks.rs:3,6,7,10,14,34,39` | TWENTY-SIX / twenty-sixth / twenty-five / twenty-fifth | 27 / 26 / 26 |
| `src-tauri/src/lib.rs:524,530` | "twenty-five entries", "bring the block to twenty-five" | **27** |
| `src-tauri/src/lib.rs:543` | "The ten Stage/flag entries" | **11** |
| `scripts/check-commands.sh:53-54` | "what the walk measures on this tree **TODAY** — 46 registered, 45 consumed, 373 files" | **82, 81, 523** |
| `commands/tasks/tests/stages.rs:401` | quotes `"TWENTY-SIX commands"` | rot **by quotation** |
| `commands/tasks/tests/mod.rs:17-19` | "the three `workflow_runs` commands… all five" | **two**, four |
| `commands/tasks/tests/workflows.rs:9` | "ten-name pin" | the pin lists **11** |
| `commands/settings.rs:3-4` | "the two wire DTOs (`ModelDto`, `KnownProviderDto`)" | **4** (`ProviderBudgetDto`, `ProviderBudgetDtoResponse` also) |
| `commands/files/mod.rs:1-13` | enumerates 2 of 3 commands | **`list_completion_entries:184` named nowhere** |
| `commands/spaces.rs:1` | "read-only views plus the dialog's folder check" | 3 of 5 are **writers** |

**The rot propagated into three files in a single commit.** `ec5f4f37` added `workflow_advance_advice`
(27th command) and updated **none** of: the `tasks.rs` header, the `lib.rs` registration comment, the
`stages.rs` test doc comment that quotes the header, or `check-commands.sh`. The repo contains a
hand-narrated counter-example of the opposite philosophy at `src/lib/tauriBarrel.test.ts:1211`
(`toHaveLength(79)` with a comment walking `78 -> 79`), so both strategies coexist — which is why the
decision has to be made explicitly rather than by drift.

**The missing command.** `workflow_advance_advice` appears in the whole file only at `:1631` (its
signature) and `:1639` (its `Db` call). Not in the header, not in a section banner, not as a `[link]`.
**A reader of the header cannot learn it exists.** `start_task_session` is absent from the enumeration
*by design* (named separately at `:10-11` as the exception); `workflow_advance_advice` is absent completely.

**Clauses that survive** (so the fix is surgical, not a sweep): `agents.rs:1` (2 ✓), `attention.rs:1`
(2 ✓), `update.rs:1` and `:649` (3 ✓), `open.rs:1` (1 ✓), `history.rs:65` (5 ✓), `tasks.rs:39`'s
**numerator** (NINE ✓ — 6 `db_call` + 2 `wire_call` + `start_task_session`; `workflow_advance_advice`
rides `board_call` so the nine is unchanged — only its **denominator** rots), `tasks.rs:42` (6 ✓),
`tasks.rs:971-974` (SEVEN of eight ✓), `tasks/tests/stages.rs:397` (ELEVEN ✓),
`tasks/tests/workflows.rs:1-3` (four ✓, self-consistent with its pins), `tasks/tests/artifacts.rs:1`
(2 ✓), `history/tests/mod.rs:5` (5 ✓), `history/tests/triggers.rs:4` (8 ✓).

Two near-misses worth recording rather than filing as rot: `tasks.rs:1201` counts correctly but names a
type that does not exist in Rust (`StageDto` is the **TypeScript mirror's** name; the Rust type is
`storage::db::rows.rs:201 StageRow`); and `tasks.rs:1342`'s "eight Stage commands" is correct under the
#179 scope and wrong under a plain reading (9 stage verbs today, `set_stage_position` joined later) —
it needs a **scope word**, not a number change.

#### No guard exists — and `make check` does not run the one that does

`scripts/check-commands.sh` reads no module header and asserts no count. Its own text is explicit
(`:22-25`): *"a legitimate 47th command must never require a coordinated edit here… It is a BLIND-WALK
tripwire and NOT a count pin."* Verified live (exit 0): `ok 82 registered command(s), 81 consumed
name(s) … in 523 file(s)` against floors `45/45/45/100`. It guards **membership in both directions**,
which is a real guard, and is orthogonal to prose totals.

No test anywhere asserts a count. Every registration pin is a `lib.contains("commands::tasks::<name>,")`
membership check — including `the_workflow_run_commands_registered_in_the_invoke_handler_are_exactly_two`,
which **is not a count assertion despite its name** (a two-name loop plus one negative). The three tests
that `include_str!("../../tasks.rs")` read **function bodies**, never the header. **The header is read by
nobody and enforced by nothing.**

Aggravating: **`make check` runs zero of the `scripts/*.test.sh` harnesses** (`grep -n check-commands
Makefile` → no match), so CI's `Shell scripts` job is the only gate — exactly the done-when note on this
card.

**Scope decision (owner): full class.** Delete totals across `commands/tasks.rs`, `src-tauri/src/lib.rs`,
`scripts/check-commands.sh`, `commands/settings.rs`, `commands/files/mod.rs`, `commands/spaces.rs`, and
`commands/tasks/tests/{mod,workflows,stages}.rs`; repair the two missing-command enumerations; fix the
propagated quotation. The repo already ships the right pattern twice: **live re-extraction plus a floor,
never a number.** Whether to add a *new* guard remains open (see Gaps).

---

### Item 5 — The orphaned size-governance sweep (card #54's "Also found"): largely false at HEAD

#### The two "unreproducible" correlations reproduce exactly

`docs/research/production-godfile-census-and-the-size-metric.md:499-504` carries `r = 0.820` (size ~
**absolute** churn) and `r = 0.057` (size ~ **relative** churn); `AGENTS.md:193` quotes the 0.057. Card
#54 claims both **fail to reproduce** at the census's own base, "measured −0.087 and 0.486".

**Both reproduce to three decimal places at the census's own base `4c06b1de`.** So do `r=0.863`
(exactly), `r=0.501`, all four fix-density bands (1.92/1.29/2.70/1.79 vs the recorded
1.91/1.34/2.61/1.79), and 21 of 22 per-file rows.

Reproduction requires four things the census never states — the reason the claim looked credible:

| Component | The census's actual definition | How it was proven |
|---|---|---|
| File set | its own two walks, minus `/tests?/` and `.test.` | 48 + 248 = **296**, matching its own "296 production files" |
| n = 111 | **pre-`#[cfg(test)]` raw** lines ≥ 200 | full raw ≥ 200 gives 117; **pre-cfg raw gives exactly 111** |
| Size variable | **pre-`#[cfg(test)]` raw**, *not* code lines | its churn table's "Prod lines" column (`db.rs 4,146`, `naming.rs 846`, `errors.rs 942`) is pre-cfg raw exactly — not raw (4,148/2,958/1,719) and not code (2,100/560/497) |
| Churn | Σ(added+removed) from **pathspec-limited** `git log --numstat <rev> -- <path>` | reproduces its own commit stats (p99 25,878 exactly) |

**What the card's −0.087 / 0.486 actually are.** A ~200-combination grid search (4 size variables × 4
denominators × 2 churn instruments × 4 file sets × 3 tree/history pairings) found: **−0.087** is real but
on a *different quantity* — it needs code lines or whole-file raw as the size variable, never the census's
pre-cfg raw. **`0.486` is not absolute churn at all — it is size ~ COMMIT COUNT** (every hit is a
commit-count correlation; ~absolute churn on that same set is +0.716). **The card compared the census's
absolute-churn row against a commit-count correlation and recorded the difference as a correction.**

**Verdict: HONEST HISTORY, and the census's real defect is that it names no instrument** — the same sin it
accuses the 2026-11-07 audit of at `:458` ("names no instrument and is therefore not re-runnable").
`AGENTS.md:193` and `file-size.md:82` quoting `r = 0.057` as a standing fact with no base or instrument is
the stale-current-tense part; at HEAD the same instrument yields +0.040 and **the conclusion — relative
churn is noise — survives and strengthens.**

#### The ledger is not drifted, it is perfect

All **11 production** and **18 test** rows match their files' measured code lines exactly. `check-file-size.sh`
exits 0 and **`--update` is a byte-for-byte no-op on both ledgers** (md5s unchanged; verified without
mutating the tree). The apparent 13-vs-11 gap is not drift: 13 files exceed the 700 seed and **2 are
exempt** (`archimedes-film/scene.ts` 729, `palettes/everforest.ts` 707 — the only two in
`exemption_table`). 13 − 2 = 11 = the row count. Test: 18 files > 1000 = 18 rows.

**The card's "human decision" sub-item no longer exists.** `commands/update.rs` (633) and
`src/store/tasks.ts` (654) are below the 700 seed and **their rows were already dropped**, in `92822352`
(2026-12-01: `-734 …update.rs`, `-710 …store/tasks.ts`). The card's "four production and two test rows
overstate" was **true at its base** — exactly `config.rs` 1293→1283, `errors.rs` 1135→1086, `update.rs`
734→633, `tasks.ts` 710→649, `SettingsPage.test.tsx` 2134→2070, `tasks.test.ts` 1076→1072 — and is
**0 + 0 at HEAD**. Per the card's own instruction this session would have escalated a `--update` decision;
**there is nothing left to decide**, and inventing one to ask about would be worse than silence.

#### The right diagnosis is dates, not numbers

14 of the 25 stale cells reproduce **digit-for-digit at `2fb9a2a7`** — the commit
`scripts/check-file-size.sh:89` explicitly stamps. The doc's prose says *"measured at this commit"*
while the stamp lives **only in the script header**. That is a missing date, not a wrong number.

**Provably, an unstamped re-measurement is wrong again within a day:** the doc's own self-correction block
at `:305-310` was **entirely accurate** on 2026-12-01 (`698/375/323`, `17/64`, `13/47`, `9/40`, `8/18`,
`13/18` all verified exact at `6ca62433`) and has already drifted — one added test file
(`TasksBoardNoteInk.test.tsx`) and one file crossing ≥600 (`commands/tasks/tests/board.rs` 594→790).
That is the exact failure the same file names at `:119-122`. **Stamp `2fb9a2a7` into the section headings
(`:32`, `:101`); that converts fourteen "stale" cells into honest history in one edit.**

Verified at HEAD and **must not be touched**: `seams.rs` 92 (and the 221-vs-92 explanation at `:135-143`,
including the exact 110-line `impl TaskStore for Db` span at `94af00d1`); the nine-file `db/` worked
example at `:125-126`; every gate/seed/harness figure (`:63, 98-99, 157, 166, 172-173, 181-190, 194,
222-223, 238-241`); "zero un-ledgered production files at or above 800"; the 1,680-line inline
`#[cfg(test)]` region; all four census correlations and all 22 per-file rows; both ledgers.

#### What genuinely remains (owner-approved scope)

1. **`SpaceTabs.tsx` was never split.** `docs/features/godfile-decomposition-closeout.md:197-198` claims
   *"ChatStream.tsx and SpaceTabs.tsx were already DONE by issue #135."* At HEAD `SpaceTabs.tsx` is **one
   file, 183 code lines / 666 raw**; `git show dd7ed4fb --numstat` on it is **`2  2`** (a 2-line import
   touch) while `ChatStream.tsx` in the same commit is **`198  1041`** — a real decomposition; and
   `chatstream-decomposition-closeout.md` mentions SpaceTabs **zero times**. The census never claimed it
   was split — it lists it at `:129` as a file the *code* ranking removes (683 raw / 190 code, "487
   comment lines carry the ARIA/geometry argument"). **One sentence fused a verified decomposition to an
   invented one.** Delete the SpaceTabs half, keep ChatStream's. No governance consequence — 183 is far
   under the 700 seed.
2. **ADR 0113's dated amendment has itself rotted.** `:23`'s "one 540-code-line file" is honest history
   (reproduces exactly at `94af00d1` and `1355cd2a`) and is already properly handled by a dated amendment
   at `:178-190` that prints its own command — **do not touch it**. But that amendment asserts *"Measured
   at this HEAD … 721 code lines"* and *"18:721"*: at HEAD the file is **735** at ledger line **17**, and
   its "zero headroom to the 800 gate" is **65 lines of headroom**. The correction has gone stale inside.
3. **Stamp the dates** as above.

Also stale-current-tense if a future visit wants them: `file-size.md:24` (`router.rs` 2384/1471 →
2337/1309), `:86-87` (`errors.rs` 1135/497 → 1086/448), `:111-112` (`update.rs` 734 → 633, out of the
band), `:211-214` (51/35 → 54/36; "exactly once" repo-wide → 3, the third added *after* the doc was
written), `:267-268` (1973/721/37% → 2043/735/35%), `:20` (the 62–71% band is 35–71% at HEAD, and the doc
self-flags this at `:268`).

**One claim that is not merely stale but broken:** `file-size.md:215-219`'s grep **exits 2, not 1**,
because it names `census.md` as a bare filename that does not resolve (the real path is
`docs/research/production-godfile-census-and-the-size-metric.md`), and `repo-gotchas.md:32` now carries a
`revisit` hit. Fix the path or retire the claim.

---

### Item 6 — The `WebSearchSection.test.tsx` flake (card #56): ship the entry, drop one run ID

#### All three run IDs resolve — but one cannot be evidence

| Run | Resolves | What it actually is |
|---|---|---|
| `46657698521` | **YES** | CI, head `3406827e`, **attempt 1** ubuntu job `142678511661` = failure at step `pnpm test`; **attempt 2 green** |
| `46657686717` | **YES** | CI, head `3406827e`, **attempt 1** macos job `142678470104` = failure; **attempt 2 green** |
| `46651245879` | YES (metadata) | **NOT EVIDENCE.** The macos job `142655706913` **never reached a runner**: `steps: []`, `runner_name` empty, log gone (`BlobNotFound`), cancelled after 900 s queued. **Its own ubuntu leg passed the file.** |

Two corrections the entry must carry:

- **Drop `46651245879`**, or keep it only with the sentence *"the macOS leg was cancelled in the queue with
  0 steps; it is not an observation of this failure."* A job that never started cannot have run `pnpm test`.
  Citing it puts a non-evidentiary handle in the registry — a milder form of the dead-handle defect the
  file exists to prevent.
- **Both valid runs report top-level `conclusion: success`** (they were re-attempted). The entry must name
  **attempt 1**, or a reader following the file's own prescribed `gh run view <id>` sees four green ticks
  and concludes the card lied. `gh run view <id> --attempt 1` does work.

The card's premise is confirmed: `git for-each-ref --contains` returns **0 refs** for both `3406827e` and
`7964a399`. The objects are dangling locals today; the run IDs are the only durable handle.

**Durability deadline to record:** the junit artifacts expire **2026-12-08**. Job logs are retrievable now;
the durable payload is the test **name** plus the run IDs, per the file's own rule.

#### Two further observations the card does not cite — textbook registry material

| Run | Leg | SHA | Discriminator | Diff reaches `src/`? |
|---|---|---|---|---|
| `46845876309` | ubuntu red | `a970f17d` | **sibling `push` run `46845865277` at the SAME SHA: all four legs green**, ubuntu ran `✓ WebSearchSection.test.tsx (28 tests) 2966ms` | 8 files, `grep -c '^src/'` → **0** |
| `46855119504` | macos red | `6a5e50b8` | **other three legs green** at that SHA; `run_attempt: 1` (never re-run) | 8 files, `^src/` → **0** |

Four observations, two OS legs, four SHAs, three suite sizes (5553/5557/5576), **always exactly one
failure, always this test**, and `git show --stat --format=""` on all four prints files that cannot reach
a `.tsx`. Each matches an existing entry's template — `46845876309` is the `a_slow_stream_completes…`
shape (*"a `pull_request` run failed while its sibling `push` run at the same SHA passed"*), `46855119504`
is the `resolve_derives` shape (*"the ubuntu, Windows and Shell-scripts legs were all GREEN"*).

#### The tmpfs theory: measured, and no

`AGENTS.md:239-245` defines that class by its tell — *"The tell is **'0 tests ran'**"*. Here **5,553 tests
ran, 5,551 passed, one is named**, the file reports `28 tests | 1 failed` with a per-test duration, and
there is no `ENOENT`. **The tell is absent by construction.** Card #56 said "plausible, not measured"; it
can now read **measured: no**. The adjacent jsdom fact that *is* in play is the one vitest prints —
`Environment jsdom was created 232 times · 173.85s, 42% of tracked time` — but that is load *context*,
not the tmpfs failure mode.

#### Mechanism located — and the card's story is wrong

There is **no `fireEvent` before the failing assertion**. The un-awaited thing is the **mount** read, hidden
behind a helper whose docstring promises more than it delivers:

```ts
/** The rendered `SettingsRow` shell for a label, once its async status read has landed. … */
async function rowFor(label: string): Promise<HTMLElement> {
  const rows = await screen.findAllByText(label);
```

`findAllByText("SpecStream")` matches the row's **static heading**, present in the first commit whether or
not `getSearchProviderKeys()` has resolved. So `rowFor` resolves on the first poll of a node that never
depended on the read. *"Once its async status read has landed"* is the claim; *"as soon as the label
exists"* is the behaviour.

**The CI DOM dump proves the component answered correctly** — badge `…` + `Retry SpecStream key status
read` + `Save` disabled is exactly `status === undefined` (`WebSearchSection.tsx:520`). The mount read had
simply not landed. That is what makes this a test-timing entry, not a product-defect entry.

**The same file already measured this hazard and fixed it once.** At `:748` the sibling test carries
`await act(async () => {});` with a comment explaining that under the defect `waitFor` *"discriminated by
TIMING OUT, and in the passing case it resolves on its first poll."* `grep -n "await act(async"` →
`:579, :629, :748, :914, :922` — **none in the `clears with an empty field` test**. `:644` and `:670` are
the two bare `getByText("configured")`-after-`rowFor` reads with no flush. **The asymmetry is the defect's
address.** Supporting datum: the failing test is **fast** — 78 ms / 33 ms against `testTimeout: 20_000` —
the signature of returning early, not of losing a CPU fight.

**Root cause stays open, as the card requires.** The evidence locates the hazard and excludes two theories
(tmpfs class — tell absent; component bug — DOM shows the correct `unknown` state). It does **not** explain
why the window opened now rather than at `89a65296`, which introduced the file. The entry must not present
a fix as settled.

#### Format

**Correction to this session's own brief:** the registry has **12** flake entries, not 14 — two of its
`- **…**` bullets (`:14`, `:17`) are the file's *rules*. Place the new entry by **append at the end**
(after `paletteTestKit`, `:370`): git shows every prior addition was a pure append (`df580de6`,
`c05c7cc4`), so there is no subject ordering to honour. If ordering were imposed, `Reasoning.test.tsx`
(`:72`) is the tightest sibling — frontend `.test.tsx`, load-gated, "do not fix it by X, which only moves
the flake". Format induced from all 12: bold opener = the claim with path and test name in backticks, then
*mechanism → observations (run IDs bolded) → load signature → what NOT to do*, closing with *"It needs an
owner, not a drive-by fix."*

**This is a NEW entry, not a duplicate.** Zero hits in the registry for `WebSearchSection`, `SpecStream`,
`TestingLibraryElementError`, or `Unable to find an element`. The one `configured` hit (`:225`) is a
substring inside a Rust `EADDRINUSE` message in the OIDC entry — different language, layer and mechanism.

---

### Item 7 — The `git remote prune` hazard (card #67): 7 revs, and "unrecoverable" is wrong

`git remote prune origin --dry-run` at HEAD reproduces the card's 8 doomed refs exactly. **The destructive
form was never run.**

| rev | Cited by | Sole holder | Verdict | Server-OK |
|---|---|---|---|---|
| `25eeaa12` | `src/lib/palettes/default.ts:52` | `origin/feature/ready-mark-siblings` | PRUNE-ORPHANABLE | **YES** |
| `f23487a1` | `src/lib/palettes/default.ts:54` | same | PRUNE-ORPHANABLE | **YES** |
| `bfc34f98` | `board-notes-success-ink-…:4, :48, :65` | same | PRUNE-ORPHANABLE | **YES** |
| `10829a68` | `board-notes-success-ink-…:47` | same | PRUNE-ORPHANABLE | **YES** |
| `6a173d70` | `board-notes-success-ink-…:240, :263, :443` | same | PRUNE-ORPHANABLE | **YES** |
| `f1b0cbdd` | `off-main-hash-citations-…:409, :411, :412, :415, :475` | same | PRUNE-ORPHANABLE | **YES** |
| **`338cb051`** ← **the card missed this one** | `off-main-hash-citations-…:374` | `origin/bugfix/orphan-hash-citations-in-docs-sweep` | PRUNE-ORPHANABLE | **YES** |

Line numbers drifted from the card's table (`f1b0cbdd` was `405-411,:471`) — its own re-measure caveat
holds. Independent enumeration over **all 1,003 tracked files** (not just the three named dirs): 1,595
citation sites → 561 distinct tokens → 247 resolve locally → **131 on-main · 56 held-by-survivor · 29
unreferenced · 7 prune-orphanable.** The definitive set is exactly those 7.

**Token-extraction traps, all three real.** (1) Unanchored `{7,8}` yields 6,425 tokens, 6,010 of them
spurious windows sliced out of lockfile integrity hashes — `\b` anchors are mandatory. (2) 314 of the 561
anchored tokens are not commits at all: test fixtures (`0000001`, `1664525`) and CSS 8-digit alpha
(`fcf8ecbd`, `6e6a8633`). (3) **`git rev-parse --short` emits 8 chars here, so `{7}` with a trailing `\b`
matches nothing** — demonstrated: `{7}` finds **zero** tokens on `default.ts:52-54` where `{7,8}` finds
both real citations. **All 7 orphanable revs are 8-hex and therefore invisible to `{7}`.**

**The card's recovery framing is wrong.** All 7 are server-OK, and recovery was proven properly — not with
`git fetch origin <sha>`, which the repo correctly documents as **vacuous** in a clone that already holds
the object, but by fetching into a **throwaway `git init` repo holding nothing**: it **succeeds** for
`25eeaa12`, `f1b0cbdd`, `338cb051`. Root cause: all 8 branch heads are deleted server-side, yet PR #233 is
`closed, merged: true` with `head_sha` still resolvable — **GitHub retains `refs/pull/*/head` forever.**
Contrast `0b9e5ad7`, which genuinely fails `upload-pack: not our ref` and is permanently lost. **The honest
claim is "recoverable, but only by a bare fetch into an empty repo," not "gone."**

Timing nuance: prune does not break `rev-parse` in *this* clone immediately — objects sit in a pack until
`gc` (default 2 weeks). But the doomed remote-tracking refs have **no reflog**, so prune removes their last
durable ref instantly, and the hazard that bites deterministically is a **fresh `--single-branch --branch
main` clone**, which never had the ref.

#### Fix option 3 is written, run, and verified

Baseline at HEAD, run as-is: block 1 → **2 lines** (the sweep already landed, down from the recorded 28);
block 2 → **70 O / 252 R**.

The replacement shell keeps the primary output **byte-identical** (block 1 `diff`s clean; block 2 still
prints exactly `70 O` / `252 R`) and reports what `|| continue` silently skips today: **48 sites / 16
tokens** in block 1, **43 sites / 32 tokens** in block 2 — **91 sites / 48 distinct tokens** total.

Two warnings for whoever lands it:

1. **Keep `{7,8}`.** Narrowing to `{7}` finds zero of the 7 orphanable revs.
2. **The report needs noise suppression or it reads as 91 fresh violations.** The set is genuinely mixed:
   real dead citations surface (`docs/decisions/0081-…:146-151` cites six revs in a "Hash / Verdict"
   table, none resolvable, all silently skipped today) — **but so does known noise**: CSS alpha values and
   the `src-tauri/Cargo.toml` **fulcrum** dependency pins (`12488ee`, `b52ce68`, `ae1fe97`, `7f21099`,
   `162bf48`), which are hashes of a *different* repo and correctly unresolvable here. The heading must be
   **"unresolvable, not absent"** and must say those are expected members. A second suppression for
   `Cargo.toml` pins and palette/CSS data files keeps the list from being ~50% colour values.

**Insertion point for option 2** is a new top-level bullet between `repo-gotchas.md:91` and `:92`, adjacent
to the `gh api` STDOUT entry. Note that `:79`'s *"unrecoverable anywhere"* is over-strong against today's
measurement, and `:80-81`'s *"over-counts dead"* is the **same** PR-ref retention mechanism that makes prune
survivable — the new bullet should cross-reference it.

---

## Evidence

| Source | Credibility | Note |
|---|---|---|
| `scripts/check-file-size.sh` functions extracted by line range (`:380-391`, `:404-420`, `:437-450`, `:549-553`, `:635-658`) and eval'd | **Highest** — the instrument's own bytes | The script has **no per-file mode**; eval'ing its bodies is the only way to get comparable numbers without reimplementing (which would drift) |
| `git show <rev>:<path>` for all historical re-measurement | **Highest** — no checkout, no tree mutation | `4c06b1de` is **not an ancestor of HEAD** (squash-orphan, as the census itself warns at `:34`) but the object exists, so re-derivation was possible read-only |
| `python3` + `PyYAML` front-matter classification, all 34 + 39 files | **High** — the parser that actually runs | Cross-checked against the shipped awk instrument and the disagreement explained in both directions |
| `gh api` against `archimedes-codes/archimedes` for 5 CI runs + 8 revs | **High** — GitHub's own record | **Exit status branched, never captured output** — the repo's documented trap is that `gh api` writes its error body to STDOUT, so `2>/dev/null` does not suppress a 404 and a truthiness test on captured output is **true for every failure** |
| Throwaway `git init` fetch-by-SHA test | **High** — the only non-vacuous form | Directly implements the repo's own lesson that `git fetch origin <sha>` proves nothing in a clone that holds the object |
| `~/.cargo/registry/src/*/fulcrum-harness-0.12.0/src/` | High, **unused** | Pulled for the deferred card #64; see Gaps |
| Card bodies (`get_task`), 8 cards | Medium — **dated measurements** | Every card was accurate at its own base; the disagreements are dates, not errors |

**No card in this set was wrong about what it measured.** Cards #54, #63, #65, #66 and #67 were each
verified correct at their own stated bases (`6ca62433`, `4fa1a9f3`, `92822352`, `bd00e246`, `4c06b1de`).
The falsifications here are all the same event: `main` moved ~10 commits in two days, and these documents
record measurements without stamps. **That is the through-line of the whole branch** — and it is the same
defect `file-size.md:119-122` already names as *the* governance-doc failure.

## Unresolved Contradictions

1. **Card #54's "Also found" list vs HEAD.** It hands the item-5 work a list that is false at HEAD on the
   correlations, the ledger drift, and the row overstatement, and true only on `SpaceTabs.tsx`. Both states
   are correct at their own dates. **Nothing needs adjudicating; it needs recording** — which is what the
   owner's "shrink to what is true" decision does.
2. **`AGENTS.md:193`'s `r = 0.057` vs the census.** The figure is honest history *at its base* and quoted as
   a standing fact. At HEAD the same instrument yields +0.040. **The conclusion survives and strengthens**;
   only the base and instrument are missing. Left as a stamp, not a re-derivation.
3. **Two philosophies of counting coexist in this repo.** `test-counts-and-splits.md:7` forbids totals;
   `tauriBarrel.test.ts:1211` hand-narrates one; `check-commands.sh` ships floors and refuses pins. The
   item-4 fix chooses a side for the ~8 affected files. It is not recorded anywhere as a decision.

## Gaps

**Deferred by owner decision (card #64, "ADRs cite rank-1 symbols that moved into the fulcrum-harness
crate").** It stays its own card. This session established the two prerequisites a planning session needs:
the pinned crate is **`fulcrum-harness 0.12.0`** (`Cargo.lock`), its source **is** present locally at
`~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fulcrum-harness-0.12.0/src/`, **`.cargo/config.toml`
is absent** (only `.example`), and a sibling engine checkout exists at `/home/daniel/Coding/Fulcrum/fulcrum`
— so **the desktop builds the crates.io pin, never the sibling**, and an edit to the sibling followed by a
`cargo test` here reports green having tested none of that edit. Per-symbol classification against the crate
source was not run.

**Open for the planning session:**

1. **Item 4: add a guard, or not?** The cheap option is the pattern the repo already owns twice — a live
   re-extraction plus a floor, never a number. Card #55 leaves this genuinely open, and the
   self-propagation evidence (`ec5f4f37` rotted four sites at once) is the argument for it.
2. **Item 7's option 1** (re-anchor the 7 revs per ADR 0125 §2) was not scoped. The owner chose options 2
   and 3. Note `src/lib/palettes/default.ts:52/:54` are **census coordinates** ("read 47/31/20/3 at
   `25eeaa12`") — those want quote-then-strip, not a PR number, because the numbers themselves are the claim.
3. **`file-size.md:199`** ("the harness fails 6 assertions") is **unverifiable read-only** — proving it
   requires reverting `HARD_GATE` to 1,000, which is a write.
4. **Why the flake's race window opened now** rather than at `89a65296`, which introduced the file. Unknown.
5. **`6a5e50b8` has never been re-attempted** (`run_attempt: 1`), so "went green on re-run" cannot be
   claimed for that observation — only for `3406827e` (both runs, attempt 2) and `a970f17d` (sibling run).
6. **`docs/reviews/` was not audited for prose totals** — only `src-tauri/src/commands/*.rs` was. The class
   is proven broader than one file twice over, so this is a known-unmeasured, not a believed-clean.
7. **Item 1's class C (2 files with no front-matter)** needs an authorship decision this branch should not
   make silently.
8. **The `--update` ledger question is closed, not open** — recorded here so a later session does not
   re-open a decision whose subject no longer exists.

## Next step for the planning session

Plan from the **Scope decisions** table above; it is the owner's settled answer on the three items whose
blast radius moved. Sequence notes worth honouring:

- **Item 1 first**, and run the parser check after *every* edit, not once at the end — the previous sweep
  damaged three files mid-edit (4,672 → 73 chars) and caught it only by HEAD-vs-worktree length diffing.
  The mandated awk check **cannot** confirm this fix; use a parser for pass/fail and awk only for regression.
- **Item 2's highest-consequence edit is one sentence** — `repo-gotchas.md:234`'s "That residue is what to
  clean up". Fix it before anything else on that item, and **do not delete the two tracked roadmap files**.
- **Item 4 touches `src-tauri/` source files** (doc comments only) and `scripts/check-commands.sh`, so it is
  the only item on this branch that can break the Rust build or a shell harness. `make check` runs neither
  `check-commands.sh` nor the other six `scripts/*.test.sh`; **CI's `Shell scripts` job is their only gate**
  — run all seven locally and branch on exit codes, never on a grep of the output.
- **Item 5 is three small edits**, not a sweep. Stamp `2fb9a2a7` into the section headings rather than
  renumbering — an unstamped re-measurement is demonstrably wrong again within a day.
- **Items 3, 6, 7 are single-bullet / single-section edits** with verified text already drafted.
- The whole branch is markdown + comments, so `check-file-size.sh` and the seven `scripts/*.test.sh`
  harnesses are the gate that matters. `docs/` is **outside** the size guard's walk (`git ls-files --
  src-tauri/src src-tauri/tests src`), so no size gate applies to the markdown itself.
