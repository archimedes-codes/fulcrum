---
status: live
last-verified: 2026-12-11
verified-by: >-
  everything below re-measured at `69d922ea` on 2026-12-11 — the tree of this branch at its base,
  `git rev-parse --short HEAD` → `69d922ea` — by direct instruments: `grep -rn "mktemp" src-tauri/`
  (zero matches); `find src-tauri -name 'sandbox*.rs'` (nothing); the content grep
  `grep -n 'mktemp\|sandbox' scripts/check-temp-dir-census.sh`, which is what anchors the stale
  citation (the comment block sits at `:521-526`, and the same justification repeats at `:1260`
  and `:1266`, so this record cites the file plus the quoted comment text rather than line numbers
  alone); 18c's own awk predicate re-run against both size ledgers — it prints the literal
  `entry 16: 1151 > 1109` against `scripts/file-size-baseline-test.txt` and nothing against
  `scripts/file-size-baseline.txt`; the comparison inside that predicate then measured with its
  own forced-form instrument and found NUMERIC, not the textual one an earlier reading of the same
  awk asserted (section (#3) records the measurement, the refutation, and what it leaves standing); the prebuilt `--lib` test binary built from this exact commit
  (`target/debug/deps/fulcrum_lib-999b383d802fd51d`, built 2026-12-11 from a clean tree at
  `69d922ea`, run with `--exact --test-threads=1` and full filter paths, every row scored on a
  non-zero pass count and never on an exit code), over the four named tests under `TMPDIR` unset
  (all four pass), under a non-repo btrfs directory (all four pass) and under the repo checkout
  itself (the two git-premise tests FAIL with exit 101, the two readdir-cap tests pass in every
  row). THE CARD'S CAUSE IS NOT A CLEAN BILL OF HEALTH AND WAS RE-MEASURED FOUND WRONG: card (#107)
  asserted that `TMPDIR` set anywhere reddens four tests because `ignore`'s `require_git` walk
  consults a parent chain that can resolve outside `/tmp`; re-measured at `69d922ea` the
  parent-chain probe is real (`ignore` 0.4.33 `Ignore::add_parents` probes `parent/.git` for every
  ancestor up to `/`, `dir.rs:218-246`, consumed at `dir.rs:560-561`) but it CANNOT fire from
  `/tmp`, which has no `.git` ancestor; the corrected mechanism is that the two git-premise tests
  fail only when `TMPDIR` points INSIDE a repository, the two readdir-cap fixtures take their
  directory from `/dev/shm` first and never consult `TMPDIR` on Linux, and all four pass with
  `TMPDIR` unset, `=/tmp`, or `=` a non-repo directory. This file records what the tree measured,
  not what the card asserted — the tree wins. Related: PR (#273), the run that measured the four
  findings this file durably records, numbered (#1)-(#4) in its section headings.
---

# Repo harness — known gaps

Accepted, unfixed defects in this repo's own checking harness — the shell guards and the size
ledgers under `scripts/` — plus the record of one stale instruction this repo has carried. They
live here because the plan family that measured them (`docs/roadmap/`-deleted plans) is deleted on
ship, and the card bodies that recorded them are not repo artifacts; per AGENTS.md's Docs rule a
durable fact or accepted defect moves to `docs/features/` while the branch is open. Read this
before "fixing" any of the four below, and before concluding that a guard's green says anything
about the thing its comment claims. One of the four (#3) is not a defect: it records a claim this
file made, the measurement that refuted it, and the two smaller things that remain of it.

## `scripts/check-temp-dir-census.sh` cites a file that left the tree (#1)

**The defect.** The census's comment block — the `-type d` justification at `:521-526`, with the
same claim repeated in the self-test's case-8 comment at `:1260` and `:1266` (line numbers as of
`69d922ea`; the durable anchor is the quoted text, located with
`grep -n 'mktemp\|sandbox' scripts/check-temp-dir-census.sh`) — says the `-type d` filter is
load-bearing because of files minted by "`sandbox.rs`'s confined-shell Landlock positive control":

> `-type d` IS LOAD-BEARING, and it is not a rounding decision. Two `tmp.*`
> REGULAR FILES per run are minted by `TMPDIR=/tmp mktemp` inside `sandbox.rs`'s
> confined-shell Landlock positive control
> (`a_confined_command_works_normally_inside_the_boundary`,
> `a_confined_shell_can_still_do_ordinary_things` — the only two such sites in
> `src-tauri/`).

At HEAD there are no such sites and no such file:

- `grep -rn "mktemp" src-tauri/` → **zero matches** (re-measured 2026-12-11 at `69d922ea`).
- `find src-tauri -name 'sandbox*.rs'` → **nothing** (re-measured 2026-12-11 at `69d922ea`).
- `src-tauri/src/agent/tools/sandbox.rs` was deleted in `eb8ac18b` (2026-11-05, "Move the engine
  into fulcrum-core: harness, tools, mcp, providers, worker (Fulcrum T1–T8) (#158)"); the engine's
  tests now live in the sibling `archimedes-codes/fulcrum` checkout, whose tests are not runnable
  from this repo at all.
- Neither test name appears in the `--lib` binary's 1445-entry `--list`
  (`… --list | grep -c ': test$'` → `1445`; grepping that list for the two names → nothing).

The same stale justification repeats at `:1260` and `:1266`, inside the self-test's case-8 comment
("A regression here means someone made the guard permanently red over `sandbox.rs`'s two confined
`TMPDIR=/tmp mktemp` files").

**Why it is not red.** The guard still passes: its subject is `crash-*.log` files in the test-data
directory, not these tests, so nothing about the census run changed when `sandbox.rs` left. This is
a stale justification in a comment, not a failing check — which is exactly why nothing caught it.

**Accepted, not fixed.** Editing a shell script's comment in a docs task is out of scope, and the
census's `-type d` reasoning may still be right for a reason nobody has re-derived (the fulcrum-side
tests may still mint those files; this repo's greps cannot see them). Do not "simplify" `-type d`
away on the strength of this section alone — the census's own comment says a permanently red guard
is a guard nobody reads, and that argument predates the citation going stale.

**Re-check:** `grep -rn "mktemp" src-tauri/` and `find src-tauri -name 'sandbox*.rs'`. Both are
expected to be empty at HEAD; when they stop being empty, this section is the stale one and the
census is right again.

## `scripts/file-size-baseline-test.txt` has an out-of-order row (#2)

**The defect.** Entry 16 of the TEST ledger is `1151
src-tauri/src/storage/batching/tests/mod.rs`, sitting *below* entry 15, `1109
src-tauri/tests/provider_oauth_flow.rs`. The ledger's own header says "largest first", and
`scripts/check-file-size.sh` writes it numerically descending
(`LC_ALL=C sort -t"$TABS" -k1,1rn -k2,2`, `check-file-size.sh:664`). Measured directly at
`69d922ea` (2026-12-11): rows 14-17 read `1152`, `1109`, `1151`, `1072` — the two middle figures
are swapped.

**Why nothing catches it.** 18c's ordering predicate
(`scripts/check-file-size.test.sh`, "the ledger's recorded figures run largest-first") runs only
against the **production** ledger — `real_baseline` is bound at `check-file-size.test.sh:1171` to
`scripts/file-size-baseline.txt`; the test ledger is held as a path string but gets no sortedness
assertion. Every `sort` in `check-file-size.sh` ranks freshly-measured data, and `read_baseline`
treats the ledger as a set — so a hand-edited or half-updated out-of-order ledger produces a
perfectly green guard. Re-measured at `69d922ea`: running 18c's own awk predicate against the TEST
ledger prints `entry 16: 1151 > 1109` (the literal output — no prefix); against the production
ledger it prints nothing.

**The attribution is `4cce1441`, measured from history, and it reproduces** (2026-12-08, *feat
(scratchpad): the session survives a restart — persist, re-attach, and stop claiming it is
incognito*). Both commits are `main`-reachable. At `94af00d1` the row sits in
order: its figure is `1079`, two rows below `1109 …/provider_oauth_flow.rs`, so the book is
correctly descending (`… 1124 fulcrum_seams.rs, 1109 provider_oauth_flow.rs, 1086
db/tests/sessions.rs, 1079 batching/tests/mod.rs …`). At `4cce1441` the same row's figure is edited
**in place**, `1079 → 1151`, and `1151` outruns its neighbours, so the inversion is born; the
commit's own ledger diff is the whole story — `1079` becomes `1151` **without moving**, which
puts the figure above `1109`'s row but leaves the row where it stood. That reading survives because
an in-place
figure edit is exactly the change no instrument can see: the guard has no ordering variable at all
and no assertion checks the test book, so raising a figure past its neighbour is green everywhere.
`sort` itself is not the culprit (measured in isolation, the exact sort command orders
`1152/1109/1151/1072/1051` correctly descending).

**Mechanism and attribution are different claims, and neither stands in for the other.** The
interrupted-`--update` hazard is real and stays recorded — a bare run re-sorts unconditionally, so
one that died between the two books would leave both internally sorted — and it is why this row was
first read as an interrupted run, from the reproduction alone. What the history settles is which
mechanism produced THIS row, and it is not that one.

**Accepted, not fixed.** Repairing it needs a hand-move or `--update`, and `--update` rewrites
**both** ledgers — measured on an isolated copy at `69d922ea`: the production book loses two rows
(`agent/provider_auth/refresh.rs`, `App.tsx`) and re-measures **three figures** — `config.rs`
**1301→1281**, `MessageList.tsx` **771→756**, `tray.rs` **909→905** — while the test book
re-measures **five named figures** and `skills.test.ts` and `provider_oauth_flow.rs` move position —
and that run's own summary counted the movement as a **sixth** test figure even though its per-row
list substantiates only the five, the discrepancy being recorded rather than papered over. Both
tallies are `docs/agents/file-size.md`'s item 4, whose per-row list is the authority here; the run
was **not** re-executed to settle the count, because re-running `--update` is the one mutation this
record exists to warn against. That is a ratchet change, not a docs change. See
`docs/agents/file-size.md` for the placement rule (a `N` row goes where
`LC_ALL=C sort -k1,1rn` puts it — after every row larger,
before every row smaller) and for why the duplicate-row trap matters more than this one.

**Re-check:** 18c's predicate against the file —

```bash
awk -F'\t' '!/^#/ && NF == 2 { seen++; if (seen > 1 && $1 > prev) print "entry " seen ": " $1 " > " prev; prev = $1 }' scripts/file-size-baseline-test.txt
```

Expected output while this defect is live: the literal line `entry 16: 1151 > 1109`. Expected
after a repair: nothing.

## The 18c ordering predicate compares NUMERICALLY — and its coverage, not its comparator, is the gap (#3)

**The claim this section replaces, and why it was refuted.** An earlier reading of this file asserted
that 18c's ordering predicate compares the ledger's figures textually, on the strength of a `-F'\t'`
split carrying no `+0`, and argued a digit-count crossing from it. **That claim was false and is not
restated anywhere in this file.** It is recorded here anyway, because the reasoning that produced it
reproduces itself in the next reader: the awk really does have no `+0`, so the next person to read
line 1227 really does conclude the same thing.

```bash
assert_eq "the ledger's recorded figures run largest-first" "" \
  "$(awk -F'\t' '!/^#/ && NF == 2 { seen++; if (seen > 1 && $1 > prev) print "entry " seen ": " $1 " > " prev; prev = $1 }' "$real_baseline")"
```

**The measurement that refuted it — 2026-12-11, re-run against the committed scripts at `69d922ea`;
`git diff --stat 69d922ea HEAD -- scripts/` prints nothing, so every figure in this section is the
same figure the earlier reading measured.** One awk, one pair, three ways of comparing it. `FIRES`
means the predicate's `print` would have run:

```bash
printf '1086\tx\n909\ty\n' | awk -F'\t' '{if(NR==1){p=$1}else{
  printf "verbatim       : %s\n",(($1>p)?"FIRES":"silent");
  printf "forced-string  : %s\n",((($1"")>(p""))?"FIRES":"silent");
  printf "forced-numeric : %s\n",((($1+0)>(p+0))?"FIRES":"silent");}}'
```

    verbatim       : silent
    forced-string  : FIRES
    forced-numeric : silent

(GNU Awk 5.4.1.) **Verbatim tracks the numeric reading and disagrees with the textual one.** The
pair is `1086` over `909` — the ledger's own digit-count crossing, entries 8 → 9 of
`scripts/file-size-baseline.txt`, `src-tauri/src/agent/errors.rs` at `1086` and
`src-tauri/src/commands/tray.rs` at `909` — and it is the discriminating pair: forcing the operands
to strings is the only one of the three readings that would have fired.

**The mechanism is POSIX's strnum rule, and it has nothing to do with `+0`.** A field assigned from a
split is a *string* — `-F'\t'` does change how awk tokenises — but a string that looks like a number
is tagged a **strnum** and carries its numeric value along with its text, so a comparison against
another numeric-looking operand is a **numeric** comparison however the field arrived. `-F'\t'` is
why `"909"` and `"1109"` are different strings at all; it is not what decides how they compare. The
rule also fires on a figure carrying its neighbour, which is the same rule seen from the far side: a
`999` row sitting ABOVE a `1000` row — a real inversion — prints `verbatim : FIRES` while the
forced-string reading prints `silent`, measured 2026-12-11 with the instrument above fed `999`
first and `1000` second. Read the other way round, a `1000` row above a `999` one — correct
descending order, no inversion — prints `verbatim : silent` and the forced-string reading `FIRES`,
the same shape as the pair this section opens with. The first half is the case that matters: a
string reading would have let a real inversion pass.

**What the real predicate actually does.** Run against the committed ledger, verbatim:

- `scripts/file-size-baseline.txt` → **nothing**. `1086` at entry 8 above `909` at entry 9 is
  correctly DESCENDING and must print nothing; it does. Under the refuted reading it would have
  printed `entry 9: 909 > 1086` and reddened a correctly-ordered ledger — that contradiction is why
  the reading was wrong, not merely unproven.
- `scripts/file-size-baseline-test.txt` → the literal `entry 16: 1151 > 1109`, gap #2's row and
  gap #2's only symptom.
- A synthetic two-row book holding a real `708` → `736` inversion (`736` BELOW `708`) →
  `entry 2: 736 > 708`. The predicate catches the inversion it exists to catch.

**The durable lesson, which is worth more than the claim it replaces.** The absence of `+0` does not
make an awk field comparison textual, and there is no textual-comparison warning printed anywhere to
warn you. An instrument can look wrong and be right; the way to settle it is to force both operands
to the reading in doubt and compare, which is the instrument above — not to read the source and
reason from its shape. A second, smaller reason the old claim never reproduced: the digit-count
argument was built on a pair the predicate never sees. `1086` and `909` are never compared with each
other, because `prev` is the previous entry's figure; the pair only exists as an abstraction, and the
abstraction was the wrong one.

**Accepted, not fixed — and what is actually left.** Two things survive the refutation, and neither
is a defect in the predicate:

- **The ordering property is unchecked by the GUARD and checked only for the PRODUCTION book by the
  harness.** `grep -c '\bprev\b' scripts/check-file-size.sh` → **0**: the guard never looks at order
  at all, every `sort` in it ranks freshly-measured data and `read_baseline` treats the ledger as a
  set, so an out-of-order ledger is green to the guard and red only in 18c — which CI's `scripts`
  job runs, as its **`Test the file-size ratchet check`** step (`run: bash
  scripts/check-file-size.test.sh`, in the `Shell scripts` job of `.github/workflows/ci.yml`; the step
  name is the anchor and no line number is quoted, because the number moves whenever anything above it
  changes — ADR 0125 §2 ranks file + symbol + test name first and does not rank `file:LINE` at all)
  and `make check` does not (`Makefile:424-429` is
  `cargo fmt --check`, `clippy`, `cargo test`, `pnpm build`, `pnpm test`). The test ledger gets no
  sortedness assertion at all, which is gap #2 and is the part worth acting on.
- **18c could be pointed at the TEST ledger too.** That is a RECOMMENDATION, not a defect: nothing is
  broken today, the predicate is correct as written, and adding a comparison is a shell-harness
  change that must be re-measured against 18c's own TEETH case in the same change. It is listed here
  only so it is not mistaken for an oversight.

The sibling to read is `docs/agents/file-size.md`, in its ledger-ordering section — that is where a
reader repairing an out-of-order row actually needs to go, for the placement rule and for why the
duplicate-row trap outweighs this one. It does not carry the refuted comparator: its own ordering
item was corrected to NUMERIC in this same review round, and `docs/agents/repo-gotchas.md` says
NUMERIC too, so there is no stale sibling left to name here.

**Re-check:** the three-way instrument above, then the predicate verbatim against both ledgers
(`scripts/file-size-baseline.txt` and `scripts/file-size-baseline-test.txt`) and against a synthetic
inversion such as `708`-then-`736`. Expected, while this holds: `silent / FIRES / silent` for the
pair, nothing against the production ledger, `entry 16: 1151 > 1109` against the test ledger,
`entry 2: 736 > 708` for the inversion. A `silent` forced-string reading would mean the strnum rule
no longer holds on the awk in use and this section needs re-deriving, not re-quoting.

## The AGENTS.md TMPDIR bullet was stale, and the card's replacement cause was wrong too (#4)

**The old claim, verbatim** (`AGENTS.md:238-246` at `69d922ea`, recorded here so a reader who finds
the old text in an old branch or a stale checkout knows which is right):

> - **`TMPDIR` is not a usable workaround for temp-dir pressure in the Rust
>   suite.** Two `commands::files` tests (`completion.rs`, `space_walk.rs`, via
>   `assert_readdir_disagrees_with_sorted_order`) PANIC on unix unless the temp
>   dir's `readdir` is unsorted — i.e. a tmpfs — because their "the survivors are
>   the alphabetically first" assertion needs raw order to disagree with the sort.
>   Two `sandbox` tests shell out to `TMPDIR=/tmp mktemp`, pinning `/tmp`
>   explicitly. So pointing `TMPDIR` at a real disk fixes most tests and breaks
>   those four. (Both halves re-measured, not copied from the plan that recorded
>   them.)

Two of its four load-bearing clauses are false at `69d922ea`, and the card that recorded the
finding (card #107, run measured under PR #273) asserted a cause that is **also** wrong.

**The measured matrix at `69d922ea`** (2026-12-11; instrument: the prebuilt `--lib` binary
`target/debug/deps/fulcrum_lib-999b383d802fd51d`, built from this exact commit from a clean
tree, run with `--exact --test-threads=1` and full filter paths; every cell scored on a non-zero
pass count, never on an exit code — a zero-match filter also exits 0):

| `TMPDIR` | `git::non_git_directory_returns_none` | `completion::…_without_an_ancestor_repository` | `completion_dir_truncates_at_the_cap` | `space_walk::collect_files_truncation_keeps_the_alphabetically_first_entries_not_readdir_order` |
|---|---|---|---|---|
| *(unset)* | ok, 1 passed / 1444 filtered out | ok, 1/1444 | ok, 1/1444 | ok, 1/1444 |
| `/home/daniel/tmpdir-rge` (btrfs, verified non-repo: `git rev-parse` → fatal) | ok, 1/1444 | ok, 1/1444 | ok, 1/1444 | ok, 1/1444 |
| **the repo checkout itself** | **FAILED, exit 101**, `panicked at src-tauri/src/commands/git.rs:167:9` | **FAILED, exit 101**, `panicked at …/files/tests/completion.rs:484:5` | ok, 1/1444 | ok, 1/1444 |

(The `/tmp` row of the original matrix is omitted here because this run re-measured three rows,
not four; `/tmp` was measured earlier the same day at the same commit and behaved like the
non-repo row.)

**The correction, in the three sentences that carry it:**

1. The four tests are **not** broken by a non-default `TMPDIR`. The two readdir-guarded fixtures
   (`completion_dir_truncates_at_the_cap`,
   `collect_files_truncation_keeps_the_alphabetically_first_entries_not_readdir_order`) take their
   directory from `tmpfs_base_candidates()`, whose first candidate is `/dev/shm`
   (`test_support.rs:220-227`, consumed via `support.rs:96-114`), and never consult `TMPDIR` on
   Linux while `/dev/shm` is writable.
2. The two git-premise fixtures (`commands::git::tests::non_git_directory_returns_none`,
   `completion_dir_treats_a_gitignore_as_inert_without_an_ancestor_repository`) **are** sensitive
   to `TMPDIR`, but only when the `TMPDIR` directory sits **inside a repository** — `ignore`
   0.4.33's parent-chain probe (`dir.rs:218-246`, gate at `:560-561`) and `git rev-parse`'s own
   discovery both walk up to a `.git`. `/tmp` has no `.git` ancestor (verified:
   `cd /tmp && git rev-parse --show-toplevel` → `fatal: not a git repository`), so the common case
   is safe.
3. The advice that survives is narrower than the bullet's: scope `TMPDIR` to the one frontend
   command **and point it somewhere that is not inside a repository**.

The card (#107) said `TMPDIR` set *anywhere* reddens the four tests because "`ignore`'s
`require_git` walk consults a parent chain that can resolve outside `/tmp`". The mechanism is real;
the conclusion is not — a parent-chain probe from `/tmp` finds no `.git` and cannot fire, and the
four tests pass everywhere except inside a repository. **Where the card and the tree disagree, the
tree wins, and this file says so.**

**The correction's commit.** The `AGENTS.md` rewrite lands in the same run as this file, under the
commit subject `docs: correct the TMPDIR bullet — the four tests are not TMPDIR-sensitive any more`
(Task 1 of the same consolidation); a reader holding an old branch will see the old bullet there,
and this section is the record of which text is right and why. The old bullet itself was written in
`5b18d1e3` (2026-10-25, "docs: record the TMPDIR/readdir portability fact in AGENTS.md") — one day
**before** `df86df8f` (2026-10-26, "test: one self-removing scratch-dir guard in test_support
(#96 task 01)") moved the two cap fixtures onto `/dev/shm` first, which is when the bullet's
premise stopped being true.

**Re-check:** the matrix above, re-run with the newest `--lib` binary
(`ls -t target/debug/deps/fulcrum_lib-* | grep -v '\.d$' | head -1`) and the four full filter
paths under `--exact --test-threads=1`, once with `TMPDIR` unset and once with `TMPDIR` set to the
checkout itself. **Do not export `TMPDIR` repo-wide** — prefix one command with it. If
`non_git_directory_returns_none` now *passes* with `TMPDIR` set to the checkout, stop: the
ancestor-probe behaviour has changed and this section needs re-deriving, not re-quoting.
