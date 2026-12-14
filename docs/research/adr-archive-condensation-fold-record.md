---
status: current
last-verified: 2026-12-11
verified-by: every command in this file was run in the worktree
  /home/daniel/Coding/Fulcrum/archimedes-adr-fold-t8 on branch
  feature/adr-archive-fold-task8 at commit 09e05394 (git rev-parse --short HEAD);
  outputs below are pasted as measured, not quoted from any plan.
---

# The ADR archive fold record — census, invariants, gate exits

This record is the proof that the ADR 0140 condensation fold (base `591d4481` → `09e05394`)
lost nothing. No instrument in this repo can check a fold — `scripts/check-file-size.sh` walks
`src-tauri/src src-tauri/tests src` over `*.rs|*.ts|*.tsx`, so `.md` and `docs/` are out of scope
on both axes, and nothing in CI reads `docs/decisions/` — so the proof is this measured census.
Per `docs/agents/census.md` ("No count here is a target. Each is correct only for the commit it
was [measured at]") and ADR 0113, every figure below is stamped with the rev it was measured at
(`09e05394`) and every figure was run, not copied. Where a figure disagrees with a number quoted
in earlier documents, the disagreement is recorded in §7, not averaged away.

## 1. The invariants — command and actual output

Measured at `09e05394`.

**File count — 134. Matches expectation.**

```
$ ls docs/decisions/*.md | wc -l
134
```

Note: the card text says "133 + ADR 0140", but ADR 0140 was already in the base —
`git ls-tree 591d4481 --name-only docs/decisions/ | grep 0140` returns the file, and the base
already has 134 files. The count is unchanged by the fold; ADR 0140 was created by the setup
commits before the base (commit `684d5cd6`), not added during the fold range.

**Filename set unchanged vs the pre-fold base — M only, no A/D/R. Matches expectation.**

```
$ git diff --name-status 591d4481..HEAD -- docs/decisions/ | awk '{print $1}' | sort | uniq -c
     68 M
```

**Nothing deleted — empty. Matches expectation.**

```
$ git diff --diff-filter=D --name-only 591d4481..HEAD -- docs/decisions/
(no output)
```

**Nothing renamed — empty. Matches expectation.**

```
$ git diff --diff-filter=R --name-only 591d4481..HEAD -- docs/decisions/
(no output)
```

**No NEW duplicate ADR number — exactly the three known pre-existing ones. Matches expectation.**
The rule is "no new duplicate", not "empty output": `0086`, `0121` and `0131` each name two files
and are pre-existing (recorded in `AGENTS.md` per commit `0fda649b`).

```
$ ls docs/decisions/ | grep -oE '^[0-9]{4}' | sort | uniq -d
0086
0121
0131
```

**`status:` coverage — 134. Matches expectation** (was 132 before this branch; `0129` was given
front matter by setup commit `964970ae`, and commit `3e19343a` normalised the `superseded-by:` key
on 4 files).

```
$ grep -rl '^status:' docs/decisions/*.md | wc -l
134
```

**`superseded-by:` coverage — every file carries the key. Empty. Matches expectation.**

```
$ for f in docs/decisions/*.md; do grep -q '^superseded-by:' "$f" || echo "$f"; done
(no output)
```

**Non-empty `superseded-by:` values — 10, unchanged. Matches expectation.**

```
$ grep -Hn '^superseded-by:.' docs/decisions/*.md | wc -l
10
```

**ADR 0140 cite coverage — 63 of 134 files** (at `09e05394`; **64** re-measured 2026-12-12 after
`0121-a-search-provider` was folded — §8).

```
$ grep -l 'ADR 0140' docs/decisions/*.md | wc -l
63
```

folded population files + `0113` (its exemption note is the cite) — **this gloss is refuted, see §8**; the
63rd sentence-carrying file is `0132`.
ADR `0140` itself carries no cite of its own (it IS the decision — `grep -c 'ADR 0140'` on it
returns 0), and no file outside the population carries it. The one population file that does NOT
carry the cite is a finding, recorded in §2:
`0121-a-search-provider-is-host-tool-territory-…`.

## 2. What was folded and what was not

### The union command, as given, at this HEAD — 4 files. This is NOT the fold population.

```
$ { grep -l '^## Amendment' docs/decisions/*.md; grep -lE '^\*\*AMENDED|^[[:space:]]*>?[[:space:]]*[-*>[:space:]]*\*+[Aa]mended|^[[:space:]]*>?[[:space:]]*\*\*Superseded|\(Amended' docs/decisions/*.md; } | sort -u
docs/decisions/0053-rust-owned-updater-seam.md
docs/decisions/0090-tasks-are-sqlite-rows-per-space-with-no-foreign-key-to-spaces.md
docs/decisions/0113-a-split-production-unit-gets-a-mirror-test-tree-one-tests-child-per-production-child.md
docs/decisions/0121-a-search-provider-is-host-tool-territory-and-the-search-providers-seam-is-rejected.md
```

Only `0113` still carries a line-initial `## Amendment` heading — it is the exempt file. The
other three are residual marker grammar (see the `0121-a-search-provider` finding below).

**The union that IS the fold population is measured at the base**, because the fold removed the
marker grammar the regex matches. Run over `591d4481` (with `git grep` for the first alternative —
plain `grep -l` loses `0025`, which was amended and then folded, see the figures note):

```
$ { git grep -l '^## Amendment' 591d4481 -- 'docs/decisions/*.md' | sed 's/^591d4481://';
    git grep -lE '^\*\*AMENDED|^[[:space:]]*>?[[:space:]]*[-*>[:space:]]*\*+[Aa]mended|^[[:space:]]*>?[[:space:]]*\*\*Superseded|\(Amended' 591d4481 -- 'docs/decisions/*.md' | sed 's/^591d4481://'; } | sort -u | wc -l
64
```

(45 files carry a line-initial `## Amendment` at the base; the wide second alternative adds 19
more files whose markers are bullets, indented, `**(Amended …` or `**Superseded`-shaped — e.g.
`0023`, `0053`, `0078`, `0090`, `0121-a-search-provider` — to reach 64 distinct files, 0113
among them.)

**Narrow-regex comparison, as the card demands.** Without the load-bearing `-` in
`[-*>[:space:]]`, two files vanish from the base union:

```
$ git grep -lE '^\*\*AMENDED|^[[:space:]]*>?[[:space:]]*[*>[:space:]]*\*+[Aa]mended|^[[:space:]]*>?[[:space:]]*\*\*Superseded|\(Amended' 591d4481 -- 'docs/decisions/*.md' | wc -l
46
```

versus 48 with the dash (`0023` and `0078` matched only via their 2-space-indented bullet
markers). The dash is confirmed load-bearing.

### The fold population — 63. Reproduces the plan's figure.

```
$ { git grep -l '^## Amendment' 591d4481 -- 'docs/decisions/*.md' | sed 's/^591d4481://';
    git grep -lE '^\*\*AMENDED|^[[:space:]]*>?[[:space:]]*[-*>[:space:]]*\*+[Aa]mended|^[[:space:]]*>?[[:space:]]*\*\*Superseded|\(Amended' 591d4481 -- 'docs/decisions/*.md' | sed 's/^591d4481://'; } | sort -u | grep -v '/0113-' | wc -l
63
```

63 from a 64 union — the plan's figures reproduce, with one caveat about the instrument: run with
plain `grep -l '^## Amendment'` on the working tree the first alternative loses `0025` (amended at
the base, folded during the range, so the heading is gone at HEAD but was present in the base —
the union must be measured at the base with `git grep`, not at HEAD). A first pass of this record
used the wrong instrument and got 54; the corrected measurement is 64/63. The HEAD union (4) is
not the population — the fold removed the marker grammar.

**62 of the 63 population files were changed** (per-file intersection with the diff list); the
one not changed is `0121-a-search-provider` — the OPEN QUESTION below, **RESOLVED 2026-12-12**
(§8): at `09e05394` the intersection was 62/63, and re-measured after the fold lands it is
**63 of 63** — nothing in the population is left unfolded.

### How many files were actually CHANGED — 68.

```
$ git diff --name-only 591d4481..HEAD -- docs/decisions/ | wc -l
68
```

### The gap between population (63) and changed (68) — explained

68 changed = 62 population files folded + 6 files changed for reasons outside the population:
`0064`/`0079`/`0087` (Task 5's dead-path-token repair, §4), `0086`/`0088`/`0111` (the
`superseded-by:` key normalisation, commit `3e19343a` — each gained an empty `superseded-by:`
key line; note `0091` was the fourth file of that commit but was already in the population).
`0121-a-search-provider` was in the population but NOT in the changed set at `09e05394` — the
OPEN QUESTION below, **RESOLVED 2026-12-12** (§8): re-measured after its fold, the arithmetic is
**69 changed = 63 population files folded + the same 6 non-population files**, and the cite census
is **64** = the 63 folded population files + `0113`'s exemption note — **but see §8 on that gloss: at
`09e05394` the 63rd sentence-carrying file is `0132`, not `0113`, and `0113` is not sentence-carrying at
all**; ADR `0140`
itself names no cite of its own (it IS the decision), and no non-population file carries it.

**`0113` — deliberately NOT folded, exempt by a recorded prior ruling. Verified.**
- The file is byte-identical between base and HEAD: `git diff --stat 591d4481..HEAD -- 'docs/decisions/0113-*.md'`
  is empty.
- Its appended exemption note IS there, at lines 257–261: *"**Exempt from the 2026-12-10 archive
  condensation (ADR 0140).** This file is its own counter-example: the three coexisting figures for
  `src-tauri/src/commands/tasks.rs` (`540` → `721` → `735`) are the evidence for its stamping
  rule, and a one-statement fold would pin a single unstamped figure…"* — the note also names the
  do-not-touch ruling in `docs/research/docs-hygiene-consolidation-seven-cards-re-measured-at-head.md`.
  The note was already present at the base (added by setup commit `964970ae`).
- Note the nuance the card text gets slightly wrong: `0113` IS in the base union (it still carries
  `**AMENDED` lines at `:179` and `**AMENDED 2026-12-03.**` at `:221` — those amendments are its
  stamping evidence and must survive), so the population figure "union minus 0113" excludes a file
  that is a member.

**`0132` — was left by its batch as "already in folded shape", then FIXED. Verified.**
- At base: 1 `## Amendment` heading, 0 `ADR 0140` cites, 0 fold sentences
  (`git show 591d4481:docs/decisions/0132-*.md | grep -c '^## Amendment'` → 1; same for `'ADR 0140'` → 0).
  It IS a population member — `grep -c 0132` over the base population set → 1.
- At HEAD: `grep -c '^## Amendment' docs/decisions/0132-*.md` → **0**; the file appears in
  `grep -l 'ADR 0140' docs/decisions/0132-*.md` → carries the cite. The fix is commit `410db7d3`
  ("finish the fold in 0092 and 0132 — collapse the duplicated tally, absorb 0132's amendment").
- ⚠ **`410db7d3` is an ancestor of `09e05394`** (`git merge-base --is-ancestor 410db7d3 09e05394` exits 0),
  so "FIXED" means fixed by a commit in the same range — NOT after the census rev. At `09e05394` the file
  already carried the fold sentence. §8's correction used to say "folded after the census was taken", which
  the ancestry check refutes; both places now say what the history supports.

**`0121-a-search-provider-is-host-tool-territory-…` — ⚠ OPEN QUESTION (recorded 2026-12-11 at
`09e05394`) → **RESOLVED 2026-12-12: it WAS in the population, the two briefs that excluded it were
wrong about its marker grammar, and it is now folded.** The original finding is kept in full below
because both halves are durable; the resolution and the re-measured counts are in §8.
The card says this file's mid-line `**Amended by …**` mentions "are prose about OTHER files, not
leading markers on its own stack, so it is not in the fold population" and instructs: *"If it DOES
appear in the union but was not folded, that is a finding: report it as an OPEN QUESTION rather
than explaining it away."*
Measured: the file **DOES appear in the union** — at both the base (it is one of the 64) and this
HEAD (one of the 4):

```
$ grep -nE '^\*\*AMENDED|^[[:space:]]*>?[[:space:]]*[-*>[:space:]]*\*+[Aa]mended|^[[:space:]]*>?[[:space:]]*\*\*Superseded|\(Amended' docs/decisions/0121-a-search-provider-*.md
85:**Amended by `specstream_search`, 2026-11-30 — the two obligations this `Consequences` owed, both
113:**Amended by `specstream_search`, 2026-11-30 — the third item in the enumeration above moved shape, and
131:**Amended by `specstream_search`, 2026-11-30 — the first item in the enumeration above moved shape too,
140:**Amended by ADR 0126, 2026-12-01 — the `narrow` clause in `Consequences` above is SUPERSEDED BY
```

These are line-INITIAL `**Amended by` markers — the wide regex matches them via the bullet-class
alternative (`[-*>[:space:]]` matches the leading `*`, then `\*+[Aa]mended` matches `*Amended`;
the bare `^\*\*AMENDED` alternative would NOT, being uppercase-only). They are amendments to
THIS file's own stack, not prose about other files.
And the file was NOT folded: `git log --oneline 591d4481..HEAD -- 'docs/decisions/0121-a-search-provider*'`
is empty — the file is byte-identical across the whole fold range, and it is the one population
file with no `ADR 0140` cite (§1). **This was recorded as an OPEN QUESTION, not explained away:**
either the population claim ("not in the union") was wrong when the batches were planned, or the
file was dropped from a batch by mistake. Its four amendment blocks predate the base (they cite
`specstream_search` 2026-11-30 and ADR 0126 2026-12-01), so the file may have been defensible
unfiolded on other grounds, but this record has no evidence for that, and the card's stated reason
for its exclusion measurably does not hold.

### The no-amendment residual — measured.

Files in the directory with no amendment of either grammar, at HEAD (needed no fold):

```
$ comm -23 <(ls docs/decisions/*.md | sort) <(sort /tmp/union-wide.txt) | wc -l
130
```

(134 total − 4 in the HEAD union = 130. This is NOT the same set as the never-amended files: 60
of the 130 are folded population files whose markers the fold absorbed — 43 of them carried a
line-initial `## Amendment` at the base. The files that never had an amendment of either grammar
measure: 134 − 64 (base union) = **70**. The card's framing of "residual" as "never needed a
fold" is the 70; the 130 is "no longer matches the grammar at HEAD", which includes the folded.)

## 3. The five must-survive classes — spot-checked, quoted from the folded tree at `09e05394`

**Class 1 — present-tense falsification claims.** `0052`:

```
$ grep -n 'false the day it was written' docs/decisions/0052-*.md
```

Quoted verbatim (`0052` line 38): *"**That last sentence was false the day it was written, and PR
#83 is what made it true.**"* — and line 15: *"**That is false on Windows and Linux, and it has
been false since this ADR was written.**"* The present-tense falsification of the old payload
claim survives, alongside its retraction history.

**Class 2 — `## Honest limits` enumerations whose count is the claim.** `0080`:

```
$ grep -n '## Honest limits' docs/decisions/0080-*.md
174:## Honest limits — two, both named
```

The count is in the heading ("two") and both are enumerated beneath it ("**1. The note never
claims the output was captured in full, and cannot.**" …). `0082` carries the harder variant
(Class 2 + deletion-record): heading *"## Honest limits — SEVEN as shipped, and the count is false
at three points"* with the explicit reasoning: *"the amendments closed limits 4, 1 and 2 and they
ALSO opened a seventh. So the honest count is **seven** — three closed, four still standing, plus
the new one."* — folded to its final count with the closed limits named (1 closed by #105/PR
#114, 2 closed by #106, 4 closed by #111 once-by-operator; 3, 5, 6, 7 open, 7 opened by closing
limit 1). Each original limit text is kept *"exactly as written"* under its status.

**Class 3 — partially-superseded `## Considered Options` whose rejected bullet is a live input.**
`0053`:

```
$ grep -n 'Superseded PARTIALLY' docs/decisions/0053-*.md
11:**Superseded PARTIALLY — one clause falls, and everything else STANDS untouched.** ADR 0121
(2026-11-30) amends this ADR and names, one by one, what it keeps and what it reverses.
```

Followed by *"**What falls: exactly one Consequence, the last one below.**"* — the partial scope
names what keeps standing, so the surviving options remain readable as live inputs.

**Class 4 — deletion-record claims.** `0102`:

```
$ grep -n 'as-deleted' docs/decisions/0102-*.md
191:## The deleted Task-subsystem addresses are **as-deleted**, and one of them was never a full path
```

Beneath it: *"What stands unchanged and is not touched by a word: the decision this ADR records
— the tool registry is the engine's sole dispatch authority… the 26-name invariance census written
before anything was deleted; `tool_specs()` 26 → 19…"* The deletion record (what was deleted, as
deleted) survived the fold.

**Class 5 — withdrawn citations.** `0092`:

```
$ grep -n 'is withdrawn' docs/decisions/0092-*.md
194:about where a symbol lives**, not a path token. The forward-looking citation this sentence granted is withdrawn: a reader
```

The withdrawal statement is intact: the citation is withdrawn because what is wrong is a **claim
about where a symbol lives**, not a path token — the file explains why this is a withdrawn claim
rather than a path-token swap the 0125 carve-out permits (line 193).

### The five dependent clauses

**`0093`'s append-only clause** — verified:

```
$ grep -n 'append-only' docs/decisions/0093-*.md
118:  "Todo board" / "board mark". `docs/decisions/` is **append-only — never edit a merged
```

*"…`docs/decisions/` is **append-only — never edit a merged decision's body**…"* — intact
(lines 118–119).

**`0034`'s house-shape clause** — verified:

```
$ grep -n 'STANDS untouched' docs/decisions/0034-*.md
15:Everything else in 0033 STANDS untouched: `?` inserts a PATH and not contents, …
```

**`0125`'s three clauses** — all verified:
- Two permitted engine-path spellings, line 742: *"**The two permitted spellings for an
  engine-side file.** Both name the crate in a form a reader can follow"* — (1) a crate-relative
  path (e.g. `harness/loop.rs`), (2) an explicitly engine-repo-prefixed path (e.g.
  `fulcrum:src/harness/loop.rs`).
- The defect clause, line 753: *"A token spelled as a **desktop** path (`src-tauri/…`, `agent/…`,
  `crates/…`) whose file is absent here is a **defect, with no exemption**…"*
- The disclaimer, line 759: *"### A pure path-token swap is carved out of the append-only rule —
  and the rule it narrows is **not a clause of this ADR**"*.

**`0052`'s present-tense falsification** — verified (Class 1 quotes above; the same lines serve).

**`0102`'s deletion-record claim** — verified (Class 4 quote above; same heading serves).

### The four further verifications

**`0098`'s glued `(PARTIAL — …)` value is byte-identical to `591d4481`.** Verified:

```
$ diff <(git show 591d4481:docs/decisions/0098-*.md | grep '^superseded-by:') \
       <(grep '^superseded-by:' docs/decisions/0098-*.md) && echo BYTE-IDENTICAL
BYTE-IDENTICAL
```

The full-file diff touches other lines (30 insertions, 14 deletions) but zero lines starting
`superseded-by`; the folded body even names the guarantee: *"field itself is deliberately left
glued and annotated — `(PARTIAL — …)` and all — and it is NOT to be [edited]"*.

**`0119`'s body states that only §7 falls.** Verified:

```
$ grep -n '§7 of this ADR falls' docs/decisions/0119-*.md
302:> §7 of this ADR falls**; §1–§6 and §8+ bind as written, which is why this file's front-matter
```

**`0091`'s ruling that its `crates/fulcrum-core/src/…` tokens STAY is intact.** Verified:

```
$ grep -n 'citations stay' docs/decisions/0091-*.md
191:**The `crates/fulcrum-core/src/…` citations stay, and stay for the reason the 2026-11-09 correction above already gives.**
```

The 11 `crates/fulcrum-core/src` tokens in the file are left as written, "deliberately left alone,
not overlooked", per the ruling that quotes fulcrum's own rename commit preserving all 22.

**`0082`'s honest-limits count folded to its final count, with which limits closed named.**
Verified in the Class 2 quote: final count **seven**, limits **1, 2, 4 CLOSED** (named with their
closing PRs/issues), 3, 5, 6, 7 open, the heading itself stating *"SEVEN as shipped, and the count
is false at three points"*.

## 4. The anchors' post-fold state

The 16 line anchors Task 6 re-pointed (commit `96d010e5` "re-point 16 line anchors into the
condensed ADR archive"). The class is closed:

```
$ git grep -nE 'docs/decisions/[0-9]{4}[A-Za-z0-9._-]*\.md:[0-9]' -- . ':!docs/decisions/'
(no output — exit 1)
```

Empty, as expected.

**The 4 dead path tokens Task 5 repaired** (commit `385279d4` "re-anchor 4 dead desktop-shaped
tokens to fulcrum: (ADR 0125 carve-out)") — measured from that commit's diff:

1. `0064`: `agent/harness/prompt.rs:138` → `fulcrum:src/harness/prompt.rs:138`
2. `0064`: `agent/harness/prompt.rs:95-97` → `fulcrum:src/harness/prompt.rs:95-97`
3. `0079`: `agent/harness/prompt.rs` (2 sites, table row) → `fulcrum:src/harness/prompt.rs`
4. `0087`: `agent/harness/provider/mod.rs:109` → `fulcrum:src/harness/provider/mod.rs:109`

(3 files touched, 4 token instances — the commit stat says 3 insertions/3 deletions because two
of the four tokens share lines 1–2's single line.)

The scoped grep over `0064`/`0079`/`0087` is clean:

```
$ grep -nE 'docs/decisions/[0-9]{4}[A-Za-z0-9._-]*\.md:[0-9]' docs/decisions/0064-*.md docs/decisions/0079-*.md docs/decisions/0087-*.md
(no output — exit 1)
```

## 5. The gate results — exit codes

`df -h /tmp` before the harnesses:

```
$ df -h /tmp
Filesystem      Size  Used Avail Use% Mounted on
tmpfs            16G  831M   15G   6% /tmp
```

⚠ The `TMPDIR` target was **pre-created** before running anything — a `TMPDIR` pointing at a
non-existent path makes `mktemp` fail and the command exit 1 with no test output, which reads
exactly like a real red; this happened twice on this card. The pre-creation command run here:

```
$ mkdir -p /var/tmp/adr-fold-final
```

Every result below is an exit code, per `AGENTS.md`: branch on exit codes, never on a grep of
the output.

```
$ TMPDIR=/var/tmp/adr-fold-final bash scripts/check-file-size.sh; echo "size=$?"
file sizes within baseline: 553 production file(s) walked, largest src-tauri/src/agent/session/naming.rs 2007
file sizes within baseline: 445 test file(s) walked, largest src/store/sessions.test.ts 5537
size=0

$ for s in check-file-size check-release-signatures check-temp-dir-census check-test-data-dir check-versions compose-updater-manifest release-notes; do
    TMPDIR=/var/tmp/adr-fold-final bash scripts/$s.test.sh >/dev/null 2>&1; echo "$s=$?"
  done
check-file-size=0
check-release-signatures=0
check-temp-dir-census=0
check-test-data-dir=0
check-versions=0
compose-updater-manifest=0
release-notes=0
```

All eight print `=0`. What they prove and what they do not: these gates prove **nothing else
broke** — the fold touched no code the gates read. They are **blind to the fold itself by
construction** (the size gate does not walk `.md` or `docs/`); the census in §1–§2 is the fold's
proof, and it checks invariants (counts, filename sets, key coverage), not prose quality.

## 6. The decay mechanism

This record is dated (`last-verified: 2026-12-11`) and stamped with the rev it was measured at
(`09e05394`); the fold it describes is not re-stamped, and the record goes false when any of
these happens:

- **A further ADR is added, deleted, renamed, or amended.** The file count (134), the M-only diff
  against `591d4481`, and the delete/rename-empty checks all move. Check with:
  `ls docs/decisions/*.md | wc -l` and `git diff --name-status 591d4481..HEAD -- docs/decisions/`.
- **A further fold or edit touches the population.** The union at HEAD (§2's 4-file residual),
  the changed-file count (68), and the cite census (63) all move. Check with the §2 commands.
- **A further move of engine code** does not invalidate this record directly (the fold's
  invariants are about filenames and front matter, not code), but it decays the anchors this
  record certifies closed. Re-run:
  `git grep -nE 'docs/decisions/[0-9]{4}[A-Za-z0-9._-]*\.md:[0-9]' -- . ':!docs/decisions/'` —
  any output is the anchor class reopening.
- **⚠ The instrument above cannot see the short-form anchor class.** It requires the
  `docs/decisions/NNNN-….md:LINE` path spelling; a bare `NNNN:LINE` anchor — `0081:207`, not
  `docs/decisions/0081-….md:207` — matches it never. That second class exists in the tree
  (`git grep -noE '\b0[0-9]{3}:[0-9]+' -- docs/ ':!docs/decisions/'` gives ~62 hits, most of them
  still resolving) and the fold invalidated members of it: the empty instrument result in §4 closes
  the full-path class **only**. A future fold must not read "the anchor class is closed" from that
  command; check the short form with a second instrument.
- **The base itself moving.** All diffs here are `591d4481..09e05394`; if the branch is rebased
  or `591d4481` ceases to be the recorded pre-fold base, every diff figure must be re-run.

## 7. Figures that moved — where my measurement disagreed with quoted claims

Every figure below was re-measured at `09e05394` with the command shown; where a number moved,
both numbers are recorded and neither is averaged.

1. **Fold population: measured 63 (from a 64-file base union) — the plan's figure REPRODUCES**,
   but only with the right instrument: the first alternative must be run with `git grep` over the
   BASE commit, not `grep -l` over the working tree. `0025` carried a `## Amendment` heading at
   the base and had it folded away by HEAD, so a HEAD-side plain grep loses it; a first pass of
   this record did exactly that and got 54, corrected on re-measurement. With the corrected
   instrument: base union 64, minus `0113` = **63**, of which 62 were changed at `09e05394` (the
   63rd was the OPEN-QUESTION file, `0121-a-search-provider`; it is folded now, so the intersection
   re-measures 63 of 63 — §8). The HEAD union is not the population — the fold removed the
   marker grammar the regex matches.
2. **`0121-a-search-provider` "not in the union" claim: refuted.** It IS in the union (base and
   HEAD) and was NOT folded at `09e05394` — recorded as an OPEN QUESTION in §2, per the card's own
   instruction. **Resolved 2026-12-12** (§8): it is folded, and the exclusion reason the two earlier
   briefs gave was itself refuted — its markers are line-initial and amend its own stack.
3. **Citing lines: 3,976 vs 3,988 — the drift story reproduces exactly.** `3,976` measured at
   `4d9191a7` (the research report's command, `git grep -lE "ADR [0-9]{4}" -- . | grep -v
   '^docs/decisions/' | xargs grep -chE "ADR [0-9]{4}" | paste -sd+ | bc` run at that rev);
   `3,988` reproduced at the ADR 0140 commit `684d5cd6` with the same command. At `09e05394` the
   same instrument gives **3,991** (+3 further drift since 0140 was written). My measured figure
   for this record's rev: 3,991. (All three verified at their revs: 3,976 at `4d9191a7`, 3,988 at
   `684d5cd6`, both with the report's exact command; 3,991 at `09e05394`.)
4. **Full-filename citations: 136 reproduced; 93 refuted.** At `09e05394`, ADR 0140's own command
   (`git grep -ohE 'docs/decisions/[0-9]{4}[A-Za-z0-9._-]*\.md' -- . ':!docs/decisions/' | wc -l`)
   gives **136 occurrences over 77 distinct filenames** — identical to what `684d5cd6` states.
   The older report's **93** does not reproduce under any instrument tried here and matches
   `what-binds-today`'s own verdict that it "does not reproduce and is treated as refuted".
5. **`0042` inbound citations: both quoted figures reproduce — they count different things.** The
   plan's **19** is ADR 0140's instrument over the WHOLE repo including `docs/decisions/` itself:
   `git grep -chE "ADR 0042\b" -- . | paste -sd+ | bc` → **19** ✓. The child's **11 lines across
   4 files** is the outside-the-directory-scoped count in the same `ADR 0042` grammar:
   `docs/features/provider-disposition-durability.md` (1) + `docs/features/subagent-sessions.md`
   (6) + `docs/research/orphan-commit-hash-citations-in-src.md` (2) + `src/store/sessions.ts` (2)
   = **11 lines, 4 files** ✓. No contradiction — scope difference, both recorded.
6. **File count "133 + ADR 0140":** the count 134 is correct but the arithmetic is wrong — ADR
   0140 is already in the base `591d4481` (created pre-base by `684d5cd6`); the fold range added
   no files. Noted in §1.
## 8. The `0121-a-search-provider` gap — RESOLVED, re-measured 2026-12-12

**Stamp for this section only.** Everything above is measured at `09e05394` in the worktree
`/home/daniel/Coding/Fulcrum/archimedes-adr-fold-t8` (the front matter's `verified-by:` line is left
untouched, because its stamp still describes the tree it describes). The figures below were re-measured
on **2026-12-12** in `/home/daniel/Coding/Fulcrum/archimedes-adr-fold-fix3` on branch
`feature/adr-archive-fold-fix3`, at `65a61f2d` **plus** the fold of `0121-a-search-provider` this
section accounts for — the tree the fix commit carries. The base `591d4481` is unchanged, so every
`591d4481..` figure below is comparable with §1–§2. Nothing else in the tree moved: `git status` shows
exactly the two files named here.

**The resolution.** The file WAS in the fold population, and the two earlier briefs that excluded it
were wrong about its marker grammar: they read its four `**Amended by …**` blocks as *mid-line prose
about other files*, and they are line-initial markers on this file's OWN stack — three from the
`specstream_search` sitting of 2026-11-30 and one from ADR 0126 on 2026-12-01, at base lines 85, 113,
131 and 140. The wide regex matches them through the bullet-class alternative, not through
`^\*\*AMENDED`, which is why an uppercase-only instrument missed them. It is now folded to one current
statement: all four markers are absorbed into the body — the `narrow` reversal carried through ADR
0127, which amended ADR 0126's own position the next day — the five-defect enumeration states each item
in its post-amendment shape with **five** standing, and the file carries the standard ADR 0140 cite.
Its front matter, filename, ADR number and H1 are byte-identical, and no figure, test name, symbol or
citation it carried was dropped.

**The counts this moves — re-measured with the commands shown, not adjusted by hand.**

| figure | at `09e05394` (§1–§2) | re-measured after the fold | command |
|---|---|---|---|
| ADR-0140-cite files | 63 | **64** | `grep -l 'ADR 0140' docs/decisions/*.md \| wc -l` |
| files carrying the fold's cite sentence | 62 | **63** | `grep -l 'Condensed to one current statement under ADR 0140' docs/decisions/*.md \| wc -l` |
| population files changed | 62 of 63 | **63 of 63** | intersection of `git diff --name-only 591d4481 -- docs/decisions/` with the base population set |
| population files NOT changed | 1 (`0121-a-search-provider`) | **0** | the same two sets, complemented |
| changed files vs base | 68 | **69** | `git diff --name-only 591d4481 -- docs/decisions/ \| wc -l` |
| changed files vs this branch's tip | 0 | **1** (`0121-a-search-provider`) | `git diff --name-only 09e05394 -- docs/decisions/ \| wc -l` |
| name-status vs base | 68 M | **69 M** — still no A/D/R | `git diff --name-status 591d4481 -- docs/decisions/ \| awk '{print $1}' \| sort \| uniq -c` |
| HEAD-side marker residual | 4 files | **3 files** (`0053`, `0090`, `0113`) | `grep -lE '<the wide regex>' docs/decisions/*.md \| wc -l` |
| `^## Amendment` at the working tree | 1 (`0113`) | **1** (`0113`) | `grep -l '^## Amendment' docs/decisions/*.md` |
| no-amendment residual at HEAD | 130 | **131** (134 − 3) | `comm -23 <(ls docs/decisions/*.md \| sort) <(sort <union>) \| wc -l` |
| file count | 134 | **134** | `ls docs/decisions/*.md \| wc -l` |
| duplicate numbers | `0086 0121 0131` | **`0086 0121 0131`** | `ls docs/decisions/ \| grep -oE '^[0-9]{4}' \| sort \| uniq -d` |
| `status:` coverage | 134 | **134** | `grep -rl '^status:' docs/decisions/*.md \| wc -l` |

The 69-vs-63 arithmetic closes exactly as before, with one member moved across the line:
**69 changed = 63 population files folded + the same 6 non-population files** (`0064`/`0079`/`0087`,
Task 5's dead-path-token repair, §4; `0086`/`0088`/`0111`, the `superseded-by:` key normalisation
`3e19343a`). Verified by set difference rather than by subtraction: the files that changed but are not
in the population are exactly those six.

**What the base figures do NOT move, and must not be re-read as moving.** The base union is still
**64** and the population is still **63** (`… | grep -v '/0113-' | wc -l` → 64 and 63); those are
measured at `591d4481` and a later fold does not rewrite them. The narrow-regex comparison (46 vs 48)
is a base-side instrument check and is untouched, and so is §4's anchor class and §5's gate exits.

**§1's cite-coverage decomposition does not reproduce; its number does.** §1 states 63 citing files at
`09e05394`, and `grep -l 'ADR 0140' docs/decisions/*.md | wc -l` → **63** reproduces exactly, including
at that rev (`git grep -l 'ADR 0140' 09e05394 -- 'docs/decisions/*.md'` → 63). Its gloss — *"the 62
folded population files + `0113`"* — does not. Measured at `09e05394`, the files carrying the fold's
cite *sentence* (`Condensed to one current statement under ADR 0140`) are **62**, and `0113` is not among
them: it carries the string `ADR 0140` in its exemption note, not the fold sentence
(`grep -c 'ADR 0140' docs/decisions/0113-*.md` → 1; `grep -c 'Condensed to one current statement under
ADR 0140' docs/decisions/0113-*.md` → 0). The 63rd sentence-carrying file at `09e05394` is **`0132`**
(`git grep -l 'Condensed to one current statement under ADR 0140' 09e05394 -- 'docs/decisions/0132-*.md'`
→ 1 hit). So the honest decomposition at `09e05394` is **63 citing files = 62 fold-sentence population
files + `0132`**.

`0132`'s fold landed in `410db7d3`, and **that commit is an ANCESTOR of `09e05394`** —
`git merge-base --is-ancestor 410db7d3 09e05394` exits 0 — so the census rev already contained it and no
later fix introduced it. The 63rd sentence-carrying file is not "folded after the census was taken"; it was
folded before it, in the same batch as the other 62. (An earlier draft of this paragraph said exactly that
and was wrong: it described `0132` as arriving after the census, which the ancestry check refutes.)

After this fold the two instruments agree at **64** — the 63 population files that carry the fold sentence,
`0121-a-search-provider` included, plus `0113`'s exemption note. Both numbers are stated
with their own command; neither is averaged with the other.

**Decay note.** §6's second bullet is the one this section exercises: a further fold touching the
population moves the HEAD-side residual (now 3), the changed-file count (now 69) and the cite census
(now 64). The commands are the ones in the table above.
