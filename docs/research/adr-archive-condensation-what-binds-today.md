---
status: current
last-verified: 2026-12-10
verified-by: 5 dispatched researcher angles + owner re-derivation of every load-bearing figure, 2026-12-10
task: tsk_bb933e5e-fe06-4a30-964f-ca2288d63a16
---

# The ADR archive can be condensed — but deleting files costs 3,976 citations, and slug-preserving costs zero

**Worktree:** `/home/daniel/Coding/Fulcrum/archimedes-adr-current-state`, branch
`feature/adr-current-state-research`, base `4d9191a7` (`main`, v0.20.0). Every command in this report was run
there; every figure was re-derived at that HEAD rather than inherited from the card.

---

## Executive summary

**The goal is achievable and the archive is genuinely in the state the ask describes.** 133 files, 16,193 lines,
81 amendments across 45 files plus a **second, uncounted amendment grammar** of 76 inline markers across 41
files. `status:` is `accepted` on every file that has one and discriminates nothing. There is no current-state
view anywhere.

**Three findings change the shape of the work, and all three are measured rather than argued:**

1. **Deleting ADR files has precedent. Rewriting a *surviving* file's body does not.** ADR 0022 deleted 7 files
   wholesale in commit `056e9742` and left the gaps standing as "the record"; the archive already carries 9 gaps
   and never renumbered. But no commit in the repo's history has ever rewritten a surviving ADR body, and the one
   sanctioned in-place carve-out — ADR 0125's 2026-12-03 amendment — **explicitly excludes** "a deleted sentence"
   and "a changed conclusion". Proceeding is a legitimate owner decision; it must be taken in the open (a new ADR
   superseding ADR 0093's rule), not silently across 22 files that restate it.

2. **The cost is not the prose, it is the citations: 3,976 lines.** ADR numbers are this repo's *dominant*
   citation anchor. Outside `docs/decisions/` there are 3,976 `ADR NNNN` lines — in shipped Rust/TS comments,
   `CONTEXT.md` (120), `docs/features/`, `docs/agents/` — plus 93 full-filename citations and 16
   `file.md:LINE` anchors. **No test, no script and no CI step reads `docs/decisions/`**, so every orphaned
   citation is silent forever.

3. **Slug-preserving delivery gets the entire stated goal at ~zero citation cost.** "A good snapshot of where we
   are now" is achieved by making each surviving file *read as one current statement* — not by deleting files.
   Keeping every number and filename byte-identical makes all 3,976 + 93 citations valid **by construction**;
   only the 16 line-number anchors need repair. Deleting buys a smaller directory and pays 238 orphaned
   citations with no instrument that could ever notice.

**The card's own figures were partly wrong** — see §5. Most consequentially: `status: accepted` is **132, not
133** (`0129` has no front matter at all), and the `## Amendment` census is **half the amendment population**.

---

## Findings

### 1. The archive, measured

| Figure | Value | Command |
|---|---|---|
| Files | **133** | `ls docs/decisions/*.md \| wc -l` |
| Total lines | **16,193** | `cat docs/decisions/*.md \| wc -l` |
| Distinct numbers | **130** | `ls docs/decisions/ \| grep -oE '^[0-9]{4}' \| sort -u \| wc -l` |
| Number gaps | **9** — `0001 0002 0003 0004 0005 0009 0012 0058 0059` | `comm -13 <(ls docs/decisions/ \| grep -oE '^[0-9]{4}' \| sort -u) <(seq -f "%04g" 1 139)` |
| Duplicate numbers | **3** — `0086` `0121` `0131` | `ls docs/decisions/ \| grep -oE '^[0-9]{4}' \| sort \| uniq -d` |
| `status: accepted` | **132** (not 133) | `grep -rh '^status:' docs/decisions/ \| wc -l` |
| Non-empty `superseded-by:` | **10** | `grep -rhn '^superseded-by:.' docs/decisions/ \| wc -l` |
| `## Amendment` headings | **81** across **45** files | `grep -r '^## Amendment' docs/decisions/ \| wc -l` |
| Inline amendment markers | **76** across **41** files | see §5 |
| Date range | 2026-09-22 → 2026-12-09 | `for f in …; do grep -m1 -iE '^[[:space:]]*date:' "$f" …; done \| sort \| uniq -c` |

Amendment distribution (the heavy tail is real but the bulk sits at 2): **88 files @0, 21 @1, 14 @2, 8 @3, 2 @4**
→ `2·4 + 8·3 + 14·2 + 21·1 = 81` ✓.

**82 of 133 files (62%) predate the `fulcrum-harness` crates.io publish (2026-11-08, `src-tauri/Cargo.toml:104`)**
— which is why the anchor-staleness class concentrates there.

### 2. The classification census — the deliverable

Every one of the 133 files classified into the card's closed set. Counts re-derived by hand after the
researcher flagged its own arithmetic as unmeasured; `(a)` is the residual:

| Class | Count | Files |
|---|---|---|
| **(a) Binds as written** | **103** | residual: `133 − 18 − 1 − 8 − 1 − 2` |
| **(b) Binds, mechanism moved** | **18** | `0006 0007 0011 0022 0028 0029 0039 0041 0054 0061 0064 0067 0079 0087 0088 0089 0116 0126` |
| **(c) Superseded, fully** | **1** | `0042` |
| **(d) Superseded, partially** | **8** | `0010 0017 0031 0032 0037 0053 0092 0098` |
| **(e) Narrowed by reference** | **1** | `0119` (only **§7** falls; the front-matter pointer overclaims the whole file) |
| **(f) Needs a ruling** | **2** | `0086-glossary-…`, `0096-…` |

`grep -l 'This supersedes the whole decision' docs/decisions/*.md` → **1** (that is `0042`, and only `0042`).

**(b) is the rewriter's anchor-repair worklist, and its cause is NOT what the card assumed.** The
`fulcrum-core` → `fulcrum-harness` **rename** is already amended in `0091`, `0060`, `0066`, `0068`, `0092`,
`0093`. The unamended breakage is the **files moving out of the repo entirely** — `src/worker/*`,
`src/harness/*`, `src/tools/*` etc. now live in the published crate and are absent from this checkout. Worst
single case: **`0064` carries 7 dead engine anchors with zero amendment.** Worst reader trap: **`0088`** cites
`src/worker/client.rs` and `src/worker/manager/pump.rs` **unlabelled**, so a reader will `ls src/worker/` and
find nothing.

Three distinct families, and one is *not* staleness:

| Family | Example | Verdict |
|---|---|---|
| **F1** desktop → registry crate | `0064`, `0079`, `0087`, `0088`, `0116`, `0126` | genuinely stale; repair = name the crate + pin |
| **F2** desktop → desktop re-home | `src/lib/errors.ts` → `src/lib/ipcError.ts` | genuinely stale; cheap fix |
| **F3** external repo cited as provenance | `0006`/`0007` (ZCode), `0029` (pi docs), `0061` (wry/tauri) | **correct as-is** — do not "repair" |

### 3. The citation blast radius — why the shape of the delivery decides the cost

```
$ git grep -lE "ADR [0-9]{4}" -- . | grep -v '^docs/decisions/' | xargs grep -chE "ADR [0-9]{4}" | paste -sd+ | bc
3976
```

- **3,976** `ADR NNNN` lines outside the directory vs **758** inside (`git grep -chE "ADR [0-9]{4}" -- docs/decisions/ | paste -sd+ | bc`).
- **93** distinct full-filename citations outside the directory.
- **16** `docs/decisions/NNNN-….md:LINE` line-number anchors from outside — these rot on *any* fold, since a fold
  moves every line number.
- Most-cited numbers: `0025` (160), `0090` (159), `0102` (149), `0075` (144), `0082` (140).

**No mechanical protection exists.** `grep -rn 'decisions' scripts/ Makefile package.json` → one hit, and it is
a prose string inside a bash allowlist (`scripts/check-commands.sh:76`). No CI step, no test, no script reads the
directory. ADR 0126:93 states the position: *"a gate over the ADRs could only pass by violating the convention
it is meant to protect."*

**Every one of the 10 superseded files still carries live inbound citations** — none is citation-free:

```
$ for n in 0017 0031 0032 0037 0042 0056 0057 0092 0098 0119; do git grep -chE "ADR $n\b" -- . | paste -sd+ | bc; done
0017→15  0031→63  0032→19  0037→14  0042→19  0056→9  0057→22  0092→26  0098→79  0119→53
```

(A researcher's outside-the-directory-scoped instrument gave 238 total; my instrument includes the directory's
own internal citations. Both agree on the conclusion — there is no safe deletion.)

### 4. The three traps that make a mechanical fold produce a lie

| File | Inbound | The trap |
|---|---|---|
| **`0098`** | **79** | Front matter says superseded by `0107`, but **its core decision STANDS**. `on_enter_skill` is still edited by `NodeSettingsBody.tsx` and rendered by `WorkflowNodes.tsx`. Its own amendment exists to close exactly this misreading: *"the scope is governed by this note, not by the pointer."* Deleting it retires a live column. |
| **`0119`** | **53** | The file-level pointer overclaims. ADR 0120 §7 supersedes **§7 only**. §1–§6 and §8+ bind as written. |
| **`0092`** | **26** | "PARTIALLY SUPERSEDED": three rulings die, three survive verbatim — including the MCP-server rejection, which is the load-bearing half. The file says *"this paragraph is the partial in words."* |

Plus **21 files say "NOT superseded" while carrying an empty `superseded-by:`** — including `0016`, whose
*"record of what was true when the decision was taken"* clause `0082` and `0084` cite as **the governing
convention for the whole directory**.

### 5. Corrections to the card's own figures

| Card claim | Measured | Verdict |
|---|---|---|
| 133 files | 133 | ✓ |
| 81 amendments, 45 files | 81 / 45 | ✓ for the `## Amendment` form — **but that is half the population** |
| `status: accepted` on **everything** | **132** | ✗ `0129-keep-test-double-binaries-out-of-the-shipped-bundle.md` has **no front matter at all** — no `---` fence, no `status:`, no `date:`. Any front-matter parser drops it entirely. |
| 10 non-empty `superseded-by:` | 10 | ✓ |
| 3 duplicate numbers | `0086 0121 0131` | ✓ — and **`0131` is still absent from `AGENTS.md`'s own duplicate list**, which names only `0086`/`0121` |
| "`0040` 4, `0082` 4, `0102` 3, `0125` 3, `0052` 3" | all ✓ | but `0113`, `0092`, `0026`, `0030`, `0095`, `0108` also carry 3 — the tail is wider than listed |
| The engine extraction is "the biggest single cause" of staleness | partly | the **rename** is already amended; the unamended cause is the **file moves out of the repo** (18 files) |

**The second amendment grammar (the finding that would have caused silent data loss):**

```
$ grep -cE '^\*\*AMENDED|^[[:space:]]*>?[[:space:]]*\*+[Aa]mended|^[[:space:]]*>?[[:space:]]*\*\*Superseded|\(Amended' docs/decisions/*.md
→ 76 markers across 41 files
```

Four line-initial forms plus a mid-line `(Amended by ADR NNNN …)` parenthetical. **Load-bearing amendments exist
only in this dialect** — `0037`, `0094` (its D8 reversed by `0095`), `0107` (roster-is-six), `0119` (the
partial-supersession scope note), `0120`, `0137`, `0023`, `0060` (mid-bullet), `0078`, `0090`. **A fold keyed on
`## Amendment` alone silently drops all of them.**

### 6. What must NOT be lost when folding

Five classes, each with the sentence in the corpus that makes it load-bearing:

1. **Falsification claims** — *"That is false on Windows and Linux, and it has been false since this ADR was
   written"* (`0052`). Stronger than "later corrected": it indicts the ADR's own verification. Present-tense
   condensed prose has no home for it.
2. **`## Honest limits` enumerations** — 12 sections across 10 files, and the heading counts are themselves the
   claim ("six, stated as shipped"). `0082`'s amendments closed three limits *and opened a seventh*, so the fold
   has seven where the body states six.
3. **`## Considered Options`** — 77 of 133 files. `0092`'s is itself partially superseded and its amendment says
   *"read the rejected-option bullet with that amendment attached rather than as a live refusal"* — the rejection
   is a **live input to a re-opened decision (E.6)**.
4. **Deletion-record comments in source** — ADR 0102:220: *"These addresses do not exist because this ADR deleted
   them, and that is the claim working, not rotting."* Folding `0092` deletes the provenance for twelve such
   comments. This class is touched **without appearing to**, because it lives in source.
5. **Withdrawn citations** — `0113` withdraws its own citation twice; `0092` withdraws a forward-looking one.
   Keeping the current truth and dropping the withdrawal **re-arms the misuse it was written to stop.**

### 7. The one file that cannot be folded as specified: `0113`

`0113` argues that its own figures must stay dated, and demonstrates it three times: `540` → `721` → `735` code
lines across 16 days, each stamped with its commit and command. Its closing amendment: *"This is the third figure
in this file to age out … **an unstamped present-tense measurement in a governance doc is false within days**."*
It also **refuses to supersede its own earlier amendment**: *"`:23`'s `540` stands … the 2026-12-01 amendment
above stands as the dated record."*

**A condensed statement can hold exactly one figure — which is precisely the unstamped present-tense measurement
the file names as false within days.** The fold does not merely lose information here; it **converts the file
into an exhibit of its own thesis.** Its *rule* folds cleanly; its *evidence apparatus* is the file's main
contribution and cannot.

### 8. The append-only rule, and what it would take to set it aside

Canonical: `docs/decisions/0093-…:118` — *"`docs/decisions/` is **append-only — never edit a merged decision's
body**"*. Restated in **22 files** (19 ADRs + 3 research docs); ADR 0125:763 names ten of them, and four phrase it
without the literal token, so a token grep undercounts (honest range **22–26**). `AGENTS.md` and `CONTEXT.md`
contain **no** such statement — the rule lives exclusively inside `docs/decisions/`.

The one sanctioned exception, `0125`'s 2026-12-03 amendment, carves out a **pure path-token swap** and then
names its own limit: *"It licenses **that substitution alone**. It does not license a changed figure, a changed
count … a reworded clause, **or a deleted sentence**."* And it adjudicates a comparable commit: *"39 deleted lines
inside merged ADRs is not a token swap."*

**So the rewrite is not a carve-out extension — it is a replacement of the convention**, and it needs a new ADR
doing that in the open.

### 9. Two more hazards found while measuring

- **`ADR 0058` is cited by 4 source comments with no file behind it** (`agent/session/router.rs:272`,
  `agent/web/render.rs:5`, `navigation_guard.rs:77,143`). This is not rot — `0058`/`0059` are reserved by the
  unmerged `feature/web-search-and-fetch` and `0063`/`0064` document it explicitly. **It is the proof that a
  rewrite must not renumber**: gaps here are load-bearing, not decorative.
- **`0086-glossary-…`'s authority record is a gitignored path.** Its load-bearing clause names
  `docs/roadmap/frontend-component-extraction-follow-ups.md` "the authority record for the five renames" — and
  `docs/roadmap/` is gitignored (`.gitignore:36`), with only 2 of N roadmap files tracked. A reader of a rewritten
  archive cannot open the document the ADR makes authoritative. This is class **(f)**.

---

## Unresolved contradictions

| # | Contradiction | Both sides |
|---|---|---|
| 1 | **Is condensation sanctioned?** | **No:** no commit ever rewrote a surviving body; `0125`'s carve-out excludes it explicitly; the repo's own 741-line consolidation report reached *"stamp, don't rework"* and *"no figure gets updated."* **Yes:** the owner has decided, and `0022` establishes that whole generations may be deleted. | 
| 2 | **`0113`'s figures** | The file demands both `540`@`94af00d1` and `735`@`11109433` stay dated; a "one current statement" allows one figure. Not resolvable by reading — it is a ruling. |
| 3 | **`0030`'s Deviation 3** | Defined 2026-10-27 ("refused in **EVERY** policy … never widened by Trust"); the 2026-10-28 amendment says that "ceased to be true" and calls the change "the deliberate relaxation of this ADR's original security claim" — while 2026-12-02 says the Deviation definitions stand "not touched by a word". The numbering that records intentional departures now describes a departure that was retracted. |
| 4 | **`0095`'s two justifications** | 2026-12-03 justified the window-control exemption by proximity; 2026-12-04 moved the dock, called the proximity argument weakened, and replaced it with a structural one — without saying it supersedes. A fold must pick one. |
| 5 | **Citation totals** | 3,805 (researcher, `grep -rn`) vs **3,976** (my `git grep`). Both ≈4k; the conclusion is unaffected. Recorded rather than averaged. |

---

## Gaps — and the next step

**The next step is one decision, then a plan.** Nothing below needs more research.

1. **DECIDE the delivery shape** (§Recommendation). This is the only fork that changes the work. Slug-preserving
   costs ~16 line-anchor repairs; deletion costs 238+ orphaned citations and a 3,976-line sweep with no instrument
   to catch a miss.
2. **Rule on the 5 contradictions above** — each is a one-line owner call, and each becomes a paragraph in the
   folded file.
3. **Then plan**, from a session started on this card. The plan needs: the per-file fold order (start with the 18
   `(b)` files — mechanical anchor repair, no ruling needed), the two class-`(f)` rulings, a new ADR superseding
   `0093`'s append-only rule, and a decision on whether `0113` keeps its dated-figure apparatus.
4. **Fix `0129`'s missing front matter** in the same pass — it is the one file any parser drops, and a rewrite
   that normalises front matter will touch it anyway.
5. **Add `0131` to `AGENTS.md`'s duplicate list** while there. The list names only `0086`/`0121` and the card's own
   instrument (`uniq -d`) is what caught the third.

**Out of scope, deliberately:** renumbering anything (gaps are load-bearing — `0058`'s four source citations
depend on it), and re-adjudicating whether any individual decision is still *right*. This report establishes what
binds and what it costs to say so; it does not relitigate what was decided.