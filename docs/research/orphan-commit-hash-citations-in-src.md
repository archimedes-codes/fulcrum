---
status: current
last-verified: 2026-12-01
verified-by: >-
  Every count re-measured at HEAD `4fa1a9f3` in the primary checkout, not copied from the card. Three
  researcher subagents (per-site load-bearingness of the 23 sites / the in-repo policy corpus and guard
  family / salvage and gc risk) plus primary re-verification of each load-bearing claim: the 13 hashes
  and their strata, the 23-site census, the repo-wide 365/158 figure, the `gh api` server test on all
  67 locally-ref-less hashes, the `ADR 0121` collision, the missing `task07b` plan doc, and the five
  `src-tauri/` sites. The definitive reachability instrument here is
  `gh api repos/archimedes-codes/archimedes/commits/<full-sha>`, NOT `git fetch origin <sha>` — the
  latter is vacuous for an object the clone already holds (measured with `GIT_TRACE=1`: no ssh, no
  upload-pack). One disclosed deviation: the salvage researcher ran `git fetch origin <sha>` variants,
  which changed nothing (loose count, pack mtimes, and reflog md5 verified unchanged before/after).
task: tsk_fed59553-cfeb-43c2-92b9-1ee0e31345d6
issue: https://github.com/archimedes-codes/archimedes/issues/229
---

# Orphan commit-hash citations in `src/`: which are load-bearing, and what policy each class needs

> ## A note on the citations below
>
> This reading cites files the mail-app documentation pass deleted — `ChatStream`, `SpacesList`,
> `TasksBoard`, `TaskDetailDialog`, `PermissionReport.tsx`, `AgentRow.tsx` — so any LINE-NUMBERED
> citation into them is stale, and a reader following one lands on nothing. Its `status:` stays
> `current` because the FINDING outlives the file: the mechanism it measured is elsewhere or is
> still live. Re-check a path before trusting one here.


## Executive Summary

The card's counts are right. Its **mechanism is wrong**, and the mechanism is what decides the fix.

1. **The `src/` numbers hold exactly**: 23 citations, 13 distinct hashes, 12 files, at `4fa1a9f3`. The
   card's unnamed 13th hash is `bc77cb8` (`src/lib/tauriBoundary.test.ts:36`). **`src-tauri/` carries 5
   more the card never measured**, so "`src/`" is not the whole first-party-code surface it implies.
2. **"Dead" is three strata, not two.** GitHub retains `refs/pull/*/head` forever (119 heads, verified
   sha-identical to the local mirror). 8 of the 13 resolve on the server; **5 do not and never will**
   (`gh api` → 422). None of the 23 is reachable from `main`.
3. **Load-bearingness splits cleanly**: A (stranded reader) = 4, B (self-contained) = 4, C (decorative) =
   15, D (undecidable) = 0. The card named `skills.ts` as "the one real violation"; it is **one of four**,
   and the three worst sit in `toolDetailsRegistry.test.ts` — a file the card rated no differently from
   the other eleven.
4. **The card's central open question answers itself from the objects, not from taste.**
   *Quote-then-strip is impossible for 3 of 13* (empty-bodied commits) and *unnecessary for 5 of 13*
   (the full message is already durable verbatim in a `main`-reachable squash). **Re-point is therefore
   the default move; quoting is reserved for the narrow case where a number is the claim.**
5. **A fact that removes all fear from executing the fix: 0 of the 23 citations are in a string
   literal.** All 23 are in comments. No fix can break a test, rename a test title, or trip the size
   ratchet.

## The settled question

> For each bare, unreachable commit-hash citation in tracked `src/` prose, is the hash load-bearing or
> decorative — and what policy does each class need?

Scope decisions taken before research: **`src/` scope**, with the repo-wide figure as context; **standard
depth**; the CI guard gets a one-line recommendation, not a design.

---

## Findings

### F1 — Reachability is three strata, and the instrument matters

Measured with `git merge-base --is-ancestor` against all 250 local refs, then `gh api` against the
server. GitHub advertises 197 refs: 119 `refs/pull/N/head` + 15 heads + 31 tags + `HEAD`.

| Stratum | Hashes | What a reader has |
|---|---|---|
| On the server (a `refs/pull/*/head` reaches it) | `0966c4c0` `3ebab9e2` `9fa594e` `c4c10a0` `bc77cb8` `db4f4ca` `29b16df` `1483d94` — **8** | Nothing in a plain clone (`refs/pull/*` is not in `.git/config`'s fetch refspec). Recoverable with the one-line fetch `docs/agents/repo-gotchas.md:22` already documents. |
| `gh api` → **422 "No commit found"** | `2562452` `560f610` `86afd0d` `4a6dd8d` `73d667fd` — **5** | **Nothing, anywhere.** Confirmed unrecoverable from origin. |
| Reachable from `main` | — **0 of 13** | — |

**Instrument warning — this is the report's most transferable finding.** `git fetch origin <sha>` is
**vacuous** as a server test: for an object the clone already holds, git never contacts the server
(`GIT_TRACE=1` shows only a local `rev-list` and a `FETCH_HEAD` write — no ssh, no upload-pack). Every
fetch-by-sha "success" proves locality, not server availability. The sound instruments are `gh api
…/commits/<full-sha>` (used here) or a scratch clone elsewhere on disk.

**Second instrument warning.** The local-ref containment test (`git for-each-ref --contains`) **over-counts
"dead"**: `2c164287` resolves via `gh api` yet is reachable from no local ref and no advertised server
ref, and PR #190 404s. GitHub can serve commits reachable from nothing it advertises. So the repo-wide
44-on-server / 23-gone split in F7 is *conservative* (the true gone-count may be lower). It does **not**
touch the `src/` five — those returned 422 directly.

### F2 — The four class-A sites, worst first

These are the only sites where removing the hash destroys a claim.

| # | Site | Hash | The stranding sentence |
|---|---|---|---|
| **A1** | `src/lib/skills.ts:482` | `2562452` | *"(Reverted here; commit `2562452` **and its message are the record of the attempt**.)"* — the prose nominates the object as the version of record, and it is one of the five the server 422s on. `docs/decisions/0035-…:31` records the *reversal* but not the scoping decision. |
| **A2** | `src/lib/toolDetailsRegistry.test.ts:60` | `1483d94` | *"re-checked against the tree at this task's HEAD (`1483d94`…) … THE DISTINCT KEY UNION WAS THE FROZEN 34, BYTE-FOR-BYTE — no key added, no key dropped."* A verification whose tree is unreachable **and unreproducible**: `grep 'details: Some(json'` → **0 hits in `src-tauri/`** (the engine moved to `fulcrum`). |
| **A3** | `src/lib/toolDetailsRegistry.test.ts:47` | `29b16df` | *"(`docs/roadmap/improvement-correctness-seams-task07b-details-registry.md`, §"The frozen producer list", re-derived at HEAD `29b16df`)"* — **both anchors are void**: the hash is off-`main`, and the named doc was never tracked on any branch (`git log --all -- '*task07b*'` → 0 hits; `docs/roadmap/` is gitignored at `.gitignore:36`). |
| **A4** | `src/lib/toolDetailsRegistry.test.ts:217` | `29b16df` | *"Re-derived from the tree ONCE at plan time (vet round 2, **HEAD 29b16df**) … see the grep in §The frozen producer list"* — same claim, one rung milder. Provenance of a **frozen 40-key wire contract**. |

**The card understated this by 4×.** It listed `toolDetailsRegistry.test.ts` as one of twelve undifferentiated
files; it holds three of the four worst sites, and its `:60` carries a class-A and a class-C hash *inside
one sentence*.

### F3 — Why "quote-then-strip" cannot be the general policy

The card asked: *strip-and-replace, or quote-then-strip?* The objects answer.

| Class | Hashes | Consequence |
|---|---|---|
| **Full message already durable** in a `main`-reachable squash (0 non-empty body lines missing) | `0966c4c0`→`cb28abd0` · `9fa594e`/`c4c10a0`/`bc77cb8`→`371e6dc5` · `db4f4ca`→`47432a38` — **5** | Quoting is **unnecessary**. Re-point only. |
| **Nothing to quote** — empty body | `4a6dd8d` (63 bytes, subject only) · `29b16df`, `1483d94` (merge commits, empty) — **3** | Quoting is **impossible**. Re-point or delete, forced. |
| Reasoning already in tracked prose; **only quantitative tails** are object-only | `2562452` `560f610` `86afd0d` `73d667fd` `3ebab9e2` — **5** | Quoting worth doing **only for the numbers** (F4). |

**Adopted policy (per the decision on this report):** *re-point to the squash commit or PR number as the
default; quote only where a number is the claim.* The full-message-quoting recipe `AGENTS.md` prescribes
stays correct in principle — ADR 0084 executed it once — but it does not apply to 8 of these 13.

**The numbers that are object-only** (these are the "number is the claim" cases the policy preserves;
they exist in no tracked file and die with the objects):

| Hash | Object-only quantitative facts |
|---|---|
| `2562452` | *"restoring the whole-remainder derivation reddens 4 tests (the 2 unit cases and the 2 component cases) and nothing else"*; the exact revert expression `remainder.slice(0, remainder.lastIndexOf("/") + 1)`; *"Three tests carry the decision"* |
| `86afd0d` | Blast radius: *"renaming the local `hits` variable … the whole 119-test file loads zero tests"*; *"leaves 1461 green"*; *"flipping the Mention predicate to fuzzyMatch reddens exactly ONE test"*; *"Unique detection value: none"* |
| `73d667fd` | Gate snapshot *"pnpm test 180 files / 3824 passed / 1 skipped"* + *"cargo test 969 passed / 0 failed"*; the assembled census equation `120 = 89 structural + 25 descriptors + 6 ramp` (the components appear in tracked prose, the equation does not) |
| `560f610` | *"rejection is a settlement"* (the clause that prevents a permanently-dead Enter); *"PERMANENT for a directory that cannot be read"*; that `useCompletionDir`'s five tests were updated deliberately |
| `3ebab9e2` | The `disable-model-invocation` still-inlines rationale; the five-pin replacement accounting; `18,076 -> 169 bytes` — **already durable** in `9b9bbe7b`'s body, so not at risk |

Recover them with `git log -1 --format='%B' <full-sha>` **in this clone only**. See F5 — this is a deadline.

### F4 — The fix is mechanically safe: 0 of 23 citations are in a string literal

All 23 sit on comment lines (verified with a comment/block-comment/string state machine, not a line-prefix
test). A repo-wide grep finds **no hash from the 13 inside any `it`/`test`/`describe` title or assertion
string**. Therefore no fix can change a test title or break an assertion. Three caveats:

1. **One site is prose inside a `/** … */` block on a line beginning with a backtick** —
   `src/components/CodemodeCard.test.tsx:40`. A naive `^\s*(//|\*|/\*|$)` classifier mis-scores it as
   code. The file is in **neither** size ledger, so no ratchet moves.
2. **The size ratchet is comment-blind and growth-only** (`scripts/check-file-size.sh:14`), so deleting
   prose cannot trip it in either direction. Three of the eight citation-bearing files *are* baselined
   (`ChatStreamDirectoryCompletion.test.tsx` 1241, `paletteCompleteness.test.ts` 1559,
   `skills.test.ts` 1395) — irrelevant here, but it would matter for an *additive* fix.
3. **The real mechanical risk is `file:line` drift in docs citing these files, and it is already
   realised.** `docs/research/specstream-search-integration-…:160` cites `toolDetailsRegistry.test.ts:662`
   (now the `percent` row); `docs/research/drop-seeded-discuss-stage.md:157` cites `taskPrompt.ts:50`;
   `docs/reviews/2026-10-10-composer-caret-…:22` cites `ChatStream.tsx:451, 498` around the `560f610`
   citation at `:459`. **No guard exists for doc→src line refs.** This is consistent with the corpus's
   own rule — *"match on the test name, never the line number"* — which is also unenforced.

### F5 — The salvage deadline is live and already past zero

Auto-maintenance is **armed and requesting**: `git maintenance is-needed --auto` exits 0 *right now*
(also for `--task=gc` and `--task=loose-objects`). 15,687 loose objects against `gc.auto` = 6700 — 2.3×
the threshold. A cruft pack from a prior gc sits in the pack dir (252 objects, mtime 2026-10-12), and
`.git/objects/a7/tmp_obj_pQkWt0` (2026-11-27) is an interrupted `pack-objects` temp file.

No `gc`/`prune`/`repack` config is set anywhere (local, global, system) — **every default applies**:
`gc.pruneExpire` = 2 weeks, `gc.reflogExpire` = 90 days, `gc.reflogExpireUnreachable` = **30 days**,
`gc.cruftPacks` = true, `maintenance.auto` = true.

The five doomed objects survive **solely on `.git/logs/HEAD`**. `git reflog expire --dry-run` at gc's own
defaults marks 815 of 2848 entries for pruning, and names four of the five:

```
prune commit: fix: hold Enter still while an out-of-Space descent's rows are in flight    (560f610, 52 d)
prune commit: test: pin the picker's two filters by driving the picker, not its source text (86afd0d, 52 d)
prune commit: fix: derive the completion directory from the path part, not the whole token (2562452, 52 d)
prune commit: fix: an announced pause must not mute the pause underneath it               (4a6dd8d, 49 d)
keep commit: refactor(themes): rename the default Palette from zai to default            (73d667fd, 18 d — safe until 2026-12-12)
```

All four are already past `gc.reflogExpireUnreachable`. `git prune -n` removes 6,939 objects and
**none of the 13** — because fsck treats reflogs as roots. So the kill sequence is `git gc` (expires
reflogs, then repacks/prunes in one invocation), `git maintenance run`, or any reflog wipe followed by a
prune. `git prune` alone spares the four **packed** ones (`2562452`, `560f610`, `86afd0d`, `4a6dd8d` are
packed, and `git-prune(1)`: *"unreachable, packed objects will remain"*) — they need a repack.

Mitigating: no hook, `Makefile` target, `scripts/*.sh`, CI file, cron, or timer in this repo invokes
`gc`/`prune`/`repack`; every `.git/hooks` entry is a `.sample`. The trigger is git's own auto path —
which has so far detached and written nothing — or a human. Note a human has run `git fsck --lost-found`
twice here (2026-10-18, 2026-11-18), so someone reaches for plumbing.

**`.git/lost-found` is not a backup**: 406 files, every one exactly 41 bytes — the bare sha, not the
object. None of the 13 is in it.

**The `pr/*` refs are stable, and the card's worry there is unfounded.** 71 `refs/remotes/pr/*` came from
one manual fetch on 2026-11-06 (reflog: `fetch -q origin +refs/pull/*/head:refs/remotes/pr/*`, all 71 with
one timestamp, never updated). They are **not** pruning candidates — `git remote prune` and `git fetch
--prune` only touch refs under a *configured* fetch refspec, and `refs/remotes/pr/*` matches neither.
The 2026-12-01 `ghpull/*` fetch got 119 heads vs the older 71; 70 of 71 are byte-identical (PR #164 was
force-pushed between them). **Not one of the 13 depends solely on `pr/*`** — the card's "8 of 13 depend on
them" is true but harmless, and `3ebab9e2` is the only one covered by `ghpull/*` alone (there is no
`pr/178`).

### F6 — `AGENTS.md`'s rule does not clearly cover code comments, and the data says it never applied there

Two normative statements exist:

- `AGENTS.md:350-355` — *"in durable prose, cite the **squash commit** or the **PR number**, and when a
  hash is the evidence for a claim, quote the text verbatim so the claim survives the object."*
- `docs/agents/repo-gotchas.md:11-28` — the evidence-bearing long form, and the only place giving a
  re-runnable instrument.

**Both say "in durable prose" and both immediately scope their measurement to `docs/decisions` +
`docs/features`.** No statement anywhere extends or narrows the rule to `.ts`/`.rs` doc-comments. That
word is the load-bearing ambiguity, and it is a **human decision, not a measurement**.

The reachability asymmetry is the evidence that it was never followed in code:

| Tree | Hash citations | Reachable from `main` |
|---|---|---|
| `docs/decisions` + `docs/features` + `docs/research` | 830 sites | 397 (~48%) |
| `src/` (TypeScript) | 27 tokens / 23 real citations | **0** |
| `src-tauri/` (Rust) | 8 | **2** (`text.rs:7` `24b8e06a`, `fake_worker.rs:15` `eb8ac18b` — both `parents=2` squash commits, exactly the durable class) |

Code comments show precisely the distribution a rule that never applied to them would produce.

**Corpus shape (what a new rule must be consistent with).** The rule is *culturally binding and
mechanically inert*: recited by name in seven files, reproduced in full in four ADRs, **enforced by
nothing**. There is **no ADR** on citation convention — the rule lives in the *gotchas* corpus, not the
*decisions* corpus, despite `AGENTS.md:196-201` prescribing an ADR for durable decisions with rejected
alternatives. Two ADRs (0119, 0120) had to restate the reasoning inline because there was nothing to
point at.

**The corpus has already extended the rule past its normative text.** ADR 0119/0120 add a **third**
option and rank it *above* `AGENTS.md`'s two: *"the **PR number** or — better, because it cannot be
orphaned at all — the **file, the symbol and the test name**."* `AGENTS.md` does not contain that option.

House style, by measured prevalence:

| Shape | Count | Note |
|---|---|---|
| `ADR NNNN` / `issue #NNN` cross-ref | 1,302 + 302 in `src/`; ~1,278 in docs | Overwhelmingly dominant, structurally orphan-proof |
| `PR #NNN` | 127 doc sites, 17 in `src/` | The rule's own first choice; well-used in docs, thin in code |
| file / symbol / test name | 195 distinct in docs, **13 in `src/`** | The 0119/0120 promotion |
| date / `last-verified:` / crate version | 64/64 front-matter docs | |
| **reachable squash hash** | **4 sites total in the whole tree** | The rarest shape |
| **bare orphan hash** | 288 doc + 18 `src`/`src-tauri` sites | Currently the *modal* shape in code comments |

Two known blockers to a PR-number rule, already written down twice: at authoring time the branch is
unmerged and `gh` may be unauthenticated, so the number *cannot be read* (`docs/decisions/0094…:89`,
`0095…:33,47`) — which is exactly why 0119/0120 reach for content citations.

### F7 — Repo-wide context: the card's scope is 6% of the population

Whole tracked tree, locks excluded, discriminator = `git cat-file -e "$h^{commit}"`:

| | Citations | Distinct hashes |
|---|---|---|
| OFF-main (resolves, not an ancestor of `main`) | **365** | **158** |
| — of which `docs/` | 318 | |
| — of which `src/` | **23** | 13 |
| — of which `scripts/` | 19 · `src-tauri/` 5 | |
| On-main (reachable — compliant) | 437 | 117 |

**`docs/features/improvement-correctness-seams-closeout.md` alone holds 120 of the 318.**

Applying the definitive `gh api` server test to all 67 locally-ref-less hashes repo-wide: **44 are on the
server, 23 are truly gone.** **47 citations point at the 23 truly-gone hashes** — 22 in `docs/decisions`,
12 in `src`, 6 in `docs/reviews`, 6 in `docs/features`, 1 in `src-tauri`. So the `src/` sweep fixes 12 of
47 genuinely-unrecoverable citations; the other 35 are in `docs/`, out of this card's scope.

`docs/agents/repo-gotchas.md`'s own recorded figures (52 tokens / 17 unreachable / 10 resolve nowhere)
are stale, and the file *expects* that — it instructs re-measuring with `{7,8}` because `{7}` is blind to
the 8-hex form `git rev-parse --short` emits in this repo (verified: `git rev-parse --short HEAD` →
`4fa1a9f3`).

### F8 — The five `src-tauri/` citations the card never measured

Outside the card's scope, but inside the same rule, so they belong in the record:

| Site | Hash | Refs | Server |
|---|---|---|---|
| `src-tauri/src/commands/files/completion.rs:436` | `560f610` | 0 | **422 — gone** (same dead hash as 5 `src/` sites) |
| `src-tauri/src/storage/db/tests/advise_outcome.rs:16` | `f5de1834` | 1 | on server |
| `src-tauri/src/test_support.rs:213` | `5e3cfc6` | 1 | on server |
| `src-tauri/tests/ipc.rs:14` | `5d87ecf` | 2 | on server |
| `src-tauri/tests/permission_gate_db.rs:8` | `27e367cd` | 2 | on server |

Unclassified for load-bearingness. One is a citation of a **truly dead** hash, so a complete sweep of the
rule cannot stop at the `src/` boundary.

### F9 — CI guard: feasible, but recommend against it

The card assumed a naive gate was a non-starter (72 raw regex hits vs 24 real citations). **That premise
is obsolete** — the discriminator is not a regex at all, it is `git cat-file -e "$h^{commit}"`, which
annihilates every false-positive class for free: palette alpha hexes (`6e6a861a`), decimal cost fixtures
(`00001243`), the LCG constant `1664525`, and `src-tauri/src/test_support.rs:422`'s `"a3f9c10", // seven
chars` counter-example all fail to resolve as commit objects.

**But a guard has a flaw the card did not anticipate: its verdict is clone-dependent.** A fresh clone
reports strictly more violations than this one, because the 8 server-only hashes resolve here and not
there. Reproducing a red requires the `refs/pull/*` fetch incantation, which is not in the fetch refspec
and which CI would have to run deliberately.

Combined with `AGENTS.md:316-320` — which refuses a gate on a prose rule because *"a gate that always
fails is worse than no gate, because it trains the next agent to wave the check off as broken noise and
skip it"* — and with the fact that **zero** of the eight existing `scripts/*.test.sh` guards reads `docs/`
for content (the only doc-reading test in the repo is `src/lib/subagentSheetLayout.test.ts`, and it reads
bracketed Tailwind classes, not provenance):

> **Recommendation: no guard now.** Make the citation rule *explicit about code comments* instead — that
> is where 100% of the `src/` damage is, and it is a scope decision F6 already forces. Revisit a guard
> only if a second sweep finds new orphan hashes after the rule is unambiguous.

---

## The full per-site table (all 23)

Class **A** = stranded reader · **B** = self-contained, claim survives the object · **C** = decorative
dating/credit anchor, nothing lost · **D** = undecidable.

| Site | Hash | Cls | Why |
|---|---|---|---|
| `ChatStreamDirectoryCompletion.test.tsx:1154` | `2562452` | C | Rule, consequence and reversal all inline (*"that token's `dirPrefix` becomes `/home/u/Library/` … cannot be descended into by clicking AT ALL"*); the test reproduces both sides |
| `…test.tsx:1308` | `560f610` | C | *"pinned below, in those terms"* — the durable anchor is the test, not the hash |
| `…test.tsx:1343` | `560f610` | C | *"`560f610` made Enter wait for an in-flight directory read"* — behaviour restated |
| `…test.tsx:1369` | `560f610` | C | *"the pre-`560f610` behaviour restored"* — pure "pre-X" marker |
| `ChatStream.tsx:459` | `560f610` | C | *"since `560f610` — briefly marks the listing pending, which holds Enter for that one round trip"* — full mechanism inline |
| `CodemodeCard.test.tsx:40` | `0966c4c0` | C | Anchored on a named test + `Bridge::emit_live`; the hash only credits the landing. (Backsee gap 2 — the named test lives in `fulcrum` now) |
| `useMentionPicker.ts:275` | `86afd0d` | **B** | *"`86afd0d` deleted that pin outright (a rename of an unrelated local made the whole file fail to LOAD, and every mutation it caught was also caught by a component test)"* — a paraphrase of the body's own measurements. **The card's model case, confirmed.** |
| `attention.test.ts:984` | `4a6dd8d` | C | Mechanism stated (*"`spent` stayed a SINGLE trigger: R2 wrote `spent = armed`, so retiring the second announced pause ERASED the first"*) + *"These tests are that trace"* + the object is empty-bodied |
| `attention.test.ts:1020` | `4a6dd8d` | C | *"(4a6dd8d's fix, which this change must not undo)"* — rule stated, assertion three lines below |
| `paletteCompleteness.test.ts:1712` | `73d667fd` | C | `OLD_SURFACE_PATTERN` (:1718-1719) is the loop's regex **byte-for-byte**, and the three floors are re-listed at :1811-1860. **The card's "decorative" call, confirmed.** |
| `skills.test.ts:1037` | `2562452` | C | Defect described; the reversal is also recorded in reachable `docs/decisions/0035-…:31` |
| `skills.ts:482` | `2562452` | **A** | See A1 |
| `skills.ts:490` | `560f610` | C | Dating; mechanism + the two pinning tests named in the same block |
| `taskPrompt.test.ts:237` | `3ebab9e2` | **B** | The deleted assertion is quoted as code (*"compared `indexOf("<skill")` to `indexOf("<task ")`"*), and a compliant anchor sits in the same sentence: *"THE SURVIVING ORDERING PIN (issue #179 re-pin)"* |
| `taskPrompt.ts:55` | `3ebab9e2` | **B** | Substance quoted verbatim + *"Do not re-create the deleted assertion."* — the instruction stands without the object |
| `tauriBoundary.test.ts:35` | `9fa594e` | C | *"(D1, shipped `9fa594e`→`c4c10a0`)"* — a completion credit; the split is independently established by the file's own pure-barrel guard (:345) |
| `tauriBoundary.test.ts:35` | `c4c10a0` | C | Same clause, other end of the range; the tree is the surviving evidence |
| `tauriBoundary.test.ts:36` | `bc77cb8` | C | *"own the event names (B2, shipped `bc77cb8`)"* — pinned by `src/lib/ipc/events.ts` + its test |
| `toolDetailsRegistry.test.ts:141` | `db4f4ca` | B→A | Change quoted to arm level, but *"the **whole** difference"* is an exhaustiveness claim on an unreachable tree that has left the repo. **Unresolved — see the contradictions.** |
| `toolDetailsRegistry.test.ts:217` | `29b16df` | **A** | See A4 |
| `toolDetailsRegistry.test.ts:47` | `29b16df` | **A** | See A3 |
| `toolDetailsRegistry.test.ts:60` | `1483d94` | **A** | See A2 |
| `toolDetailsRegistry.test.ts:60` | `db4f4ca` | C | *"after task06's `db4f4ca` rewrite"* — a sequencing clause, described separately at :141 |

**Tally: A=4, B=4, C=15, D=0.**

**Dedupe units** (what one edit must cover): `560f610` spans **3 files** (5 sites) · `2562452` spans **3
files** (3 sites) · `3ebab9e2` spans **2 files** (2 sites, mirrored prose) · `9fa594e`+`c4c10a0` share **one
line** · `4a6dd8d`, `29b16df`, `db4f4ca` are 2 sites in 1 file each · the rest are single-site. Two
couplings a per-file plan breaks: `skills.ts` cites **two** orphans in one sentence-group, and
`toolDetailsRegistry.test.ts:60` carries an A and a C **in the same sentence**.

---

## Evidence

**Primary instruments** (re-runnable; run from the repo root):

```bash
# the 13 in src/ (bc77cb8 is the 13th)
grep -rEoh '\b[0-9a-f]{7,8}\b' src/ | sort -u | while read h; do
  git rev-parse --verify -q "${h}^{commit}" >/dev/null 2>&1 || continue
  git merge-base --is-ancestor "$h" main 2>/dev/null || echo "ORPHAN $h"
done

# DEFINITIVE server test (git fetch <sha> is vacuous — see F1)
gh api "repos/archimedes-codes/archimedes/commits/<full-sha>" --jq '.commit.message'

# is the object held by any ref at all?
git for-each-ref --contains <h> --format='%(refname)'

# is the auto-gc armed right now?
git maintenance is-needed --auto; echo $?
git reflog expire --expire=90.days.ago --expire-unreachable=30.days.ago --dry-run --verbose --single-worktree HEAD

# is a message already durable in a main-reachable squash?
git log -1 --format=%b <orphan> | grep . | while read -r L; do
  git log -1 --format=%B <squash> | grep -qF -- "$L" || echo "MISSING: $L"; done
```

**Credibility.** Local-code claims cite `repo:path:line` at `4fa1a9f3`. Reachability claims are direct
measurement. Server claims are `gh api` responses (422 bodies quoted in F1). Git semantics cite
`git-gc(1)`, `git-prune(1)`, `git-reflog(1)`, `git-maintenance(1)` and `git-fetch(1)` behaviour observed
under `GIT_TRACE=1`. Classification is judgement applied to quoted prose — every row quotes its basis so
a reviewer can disagree with the row, not the data.

**Squash-commit re-point candidates** (all verified `merge-base --is-ancestor … main`):

| Orphan | Squash | Carries a PR number? | Existing citations in tree |
|---|---|---|---|
| `0966c4c0` | `cb28abd0` *"…codemode… (issue #145) (#151)"* | **yes** | 1 |
| `9fa594e` `c4c10a0` `bc77cb8` | `371e6dc5` *"…component-extraction program (Phases A–D)…"* | no | **0** |
| `db4f4ca` | `47432a38` *"Correctness seams from the 2026-10-30 audit…"* | no | 14 |
| `2562452` `560f610` `86afd0d` | `c02ae689` *"…complete `?` into any directory… (ADR 0035)"* | no | 2 |
| `73d667fd` | `ffd79a9b` *"…five new Palettes, and the default Palette renamed…"* | no | **0** |
| `4a6dd8d` | `c9f91f2d` *"feat: OS attention alerts when a run needs you"* | no | **0** |
| `3ebab9e2` | `9b9bbe7b` *"…a Task card opens a Session… (#178)"* | **yes** | 2 |

## Unresolved Contradictions

1. **`toolDetailsRegistry.test.ts:141` — B or A?** Called B because the `db4f4ca` change is quoted to arm
   level; but *"the **whole** difference"* is an exhaustiveness claim whose only evidence is a diff at an
   unreachable HEAD, against a tree that has **left this repo** (`details: Some(json` → 0 hits in
   `src-tauri/`, 17 in the `fulcrum` sibling). Hinges on whether the sibling counts as a version of
   record — `AGENTS.md:335-345` says the build never consumes it and *"the engine's own tests are not
   runnable from here at all."* If that means "not a record", this row is A and the A count is 5.
2. **Is provenance load-bearing when the list is *deliberately* not re-derivable?** The same block says
   *"It is deliberately NOT re-derived at implementation time"*, which cuts toward C. Kept at A because the
   prose asserts a measurement about a tree nobody can open **and** points at a doc that is gitignored and
   absent. A human call on author intent.
3. **Does the `gh api` test over-count "gone"?** `2c164287` resolves via `gh api` yet is reachable from no
   local ref and no advertised server ref, and PR #190 404s. So the local-ref containment test
   over-counts dead objects, and F7's 44/23 split is conservative. **Does not affect the `src/` five**,
   which 422 directly.
4. **`CodemodeCard.test.tsx:40` — C or B?** Depends on whether
   `promise_all_batches_nested_calls_in_completion_order` counts as a live anchor: it exists only in the
   `fulcrum` sibling, and the sentence's own path claim (*"covered in `src-tauri`'s
   `loop/tests/codemode.rs`"*) is stale in this repo — the engine moved out at `eb8ac18b`.
5. **`ChatStreamDirectoryCompletion.test.tsx:1154` / `skills.test.ts:1037` — C or B?** Called C because
   reachable `docs/decisions/0035-…:31` independently records the reversal. If the ADR is downstream of
   these comments rather than independent, both move to B.

## Gaps

1. **Does "durable prose" include source-code comments?** No statement in the corpus extends or narrows
   the rule to `.ts`/`.rs` doc-comments, yet `src/` has 23 orphan citations and `src-tauri/` 5. **This is
   the one question that must be answered before any sweep, and it is a human decision, not a
   measurement.** It decides whether this card is a *fix* or a *scope expansion*.
2. **Are the squash targets the right ones?** `c02ae689`, `ffd79a9b`, `c9f91f2d` carry **no PR number**
   (landed without a PR), so a reader cannot reach GitHub from them — and `371e6dc5`, `ffd79a9b`,
   `c9f91f2d` have **0 citations in the tracked tree today**, so they are unproven targets. Choosing among
   squash-hash / PR-number / content-citation is the planning session's call, informed by F6's prevalence
   table.
3. **`src-tauri/`'s 5 citations are unclassified** (F8). One cites a truly-dead hash. A complete sweep of
   the rule cannot stop at the `src/` boundary.
4. **`docs/` is counted, not classified.** 318 OFF-main citations, one file holding 120, 35 citations of
   truly-gone hashes. No load-bearingness read has been taken there.
5. **Whether `git gc` at git 2.56 defaults really runs `reflog expire`** rests on `git-gc(1)`'s prose
   (*"all other housekeeping tasks (e.g. rerere, working trees, reflog…)"*), not observation — verifying
   it requires letting gc run, which is out of bounds here. If gc does *not* expire reflogs outside the
   `--auto` thresholds, the four past-expiry hashes get more than one gc cycle of grace.
6. **Why auto-maintenance is armed but empirically inert** is untested: `is-needed` exits 0, and every
   porcelain fetch spawns `git maintenance run --auto --detach`, yet pack mtimes and loose counts are
   unchanged and no `.git/gc.log` exists. This is the single biggest uncertainty in F5's urgency call.
7. **`.git/objects/a7/tmp_obj_pQkWt0`** (918 bytes, 2026-11-27, flagged `garbage` by `count-objects`) was
   not decoded — whether it belongs to an interrupted repack touching these objects is unknown.
8. **Whether the 145 unresolvable `docs/` hashes are squash-orphans or truncations.** At least some are
   truncation: `docs/features/mcp-known-gaps.md:4` cites `a9b2347` and `d2cb1fa` as its own branch's
   commits — 7-hex forms of what are likely 8-hex objects.

## Side finding: the same rot class, live in `AGENTS.md`

`AGENTS.md:311` asserts *"`0086` is used by two files — pre-existing"*, and
`docs/decisions/0086-…:15` asserts the directory's *"only collision"*. **Both are false at
`4fa1a9f3`:**

```
$ ls docs/decisions/ | grep -oE '^[0-9]{4}' | sort | uniq -d
0086
0121
```

`0121-a-search-provider-is-host-tool-territory-…md` and `0121-periodic-update-checks-and-github-release-notes.md`
are both tracked and both `status: accepted`; nothing records which owns the number. This is the exact
failure this card is about — *a durable doc carrying a count that rotted* — and the corpus already names
the remedy (`docs/decisions/0086-…:70`): *"a working-tree count written into a durable document is a claim
about a moment, and it needs either the moment named (a ref, not just a date) or no number at all."* Worth
its own card; `AGENTS.md`'s ADR-number gate depends on the collision set being what it says it is.

## Next step

The card's `Done-when` is now sharper than when it was written. Planning from this report should:

1. **Resolve gap 1 first** — decide whether the citation rule governs code comments. Everything else is
   downstream of it.
2. Sweep the **4 class-A sites** with the adopted policy: re-point to squash/PR; quote only the
   object-only numbers in F3's table. `skills.ts:482` is not a special case, it is one of four.
3. **Name the fix's unit as per-hash, not per-file** — `560f610` and `2562452` each span 3 files, and
   `toolDetailsRegistry.test.ts:60` mixes an A and a C in one sentence.
4. Take the **F3 salvage numbers before the next `git gc`** — four of the five are already past
   reflog-expiry age and auto-maintenance is armed.
5. Include **`src-tauri/`'s 5 sites** (gap 3), or say explicitly why the rule stops at `src/`.
6. Leave the class-C 15 alone or sweep them as a second, mechanical pass — they lose nothing if untouched,
   and a reviewer can verify each row against its quoted prose.

## Salvage: the five messages no server can serve (committed 2026-12-01)

These five commits return **422 "No commit found"** from
`gh api repos/archimedes-codes/archimedes/commits/<full-sha>`, are held by no ref local or remote, and
survive in the primary checkout's `.git/logs/HEAD` at ages 52/52/52/49/19 days against a
`gc.reflogExpireUnreachable` default of 30 days. Their text is committed here so the claims that cite them
outlive the objects. Recovered with `git log -1 --format='%B' <full-sha>`.

### `256245265a0dbbfbac11ad51e1092a0e6531aaa8` — fix: derive the completion directory from the path part, not the whole token

dirPrefix — the catalog's CACHE KEY and therefore the ONE directory the
renderer reads — was "the remainder up to its last /". The out-of-Space token
admits spaces, so prose typed after the path is absorbed into the remainder, and
a / inside that prose is not a separator: ?~/notes/ see src/x issued a real read
for "~/notes/ see src/", a directory that exists only because the sentence did.
dirPartOfOutsideQuery now cuts at the last / BEFORE THE FIRST SPACE, so the read
is the directory the token actually names. It lives in skills.ts beside
isOutsideSpaceQuery because it is grammar knowledge, not rendering.

The SEGMENT is deliberately left derived from the whole remainder. Truncating it
too would silently rewrite ADR 0035's accepted cost (the absorbed tail lands
inside the segment, the matcher is a subsequence test over it, the directory's
contents decide), which the absorbed-prose test pins.

READ THE COST BEFORE MERGING THIS — it is not cosmetic, and it is pinned so it
cannot be missed. The same cut lands inside a directory NAME that legitimately
contains a space, which is the case the spaces were admitted FOR:
?~/Library/Application Support/Font Book now reads ~/Library/ instead of
~/Library/Application Support/. That is not just a mistyped hand-typed path
either — a DIRECTORY row inserts its absolute path verbatim, so clicking
"Application Support" leaves a token naming ~/Library/Application Support/ while
the rows come from ~/Library/. A spaced directory becomes undescentable.

Both readings are the SAME string shape ("space, then text containing a /"), so
no frontend rule separates them; only a filesystem probe could, and that is a
different feature. Fixing this properly means deciding which one the app prefers
per platform, or probing. Three tests carry the decision: two unit cases on the
derivation, and the pair in ChatStream.test.tsx that pins the read that comes out
of it — one pinning that trailing prose fetches only the named directory, one
pinning the spaced-name cost with a comment saying it is a cost and not an
endorsement. Reverting to remainder.slice(0, remainder.lastIndexOf("/") + 1)
restores the old behaviour and reddens exactly those.

MUTATION-CHECKED: restoring the whole-remainder derivation reddens 4 tests (the
2 unit cases and the 2 component cases) and nothing else.

### `560f6105b1c2ccc45bee660af8168123542e6a94` — fix: hold Enter still while an out-of-Space descent's rows are in flight

Selecting a DIRECTORY row points dirPrefix at a directory whose rows are one
IPC round trip away, so the picker has ZERO rows for that window — and
ComposerRow's Enter intercept is gated on filtered.length > 0 (the shape of
ADR 0033's rule that a picker is never a gate). The natural
"Enter to descend, Enter to pick" therefore fell through to sendPrompt and
delivered "?/home/u/.config/htop/" — sigil, absolute path, trailing slash —
to the model. Measured before the fix: sendPrompt("s1",
"?/home/u/.config/htop/"). It was also PERMANENT for a directory that cannot
be read, since a failed fetch degrades to the empty value and the rows never
arrive.

useCompletionDir now returns { dir, pending }. pending is true ONLY while a
fetch for the CURRENT non-null dirPrefix has not settled: false for null,
false for a settled cache hit, false after a resolve, and false after a
REJECT — rejection is a settlement, which is the clause that turns "blank
because unreadable" into a directory where Enter is dead forever if you get
it wrong. Derived from the fetch settling; no timer is involved, and there is
no timer to remove.

ComposerRow swallows Enter only when the open token is an out-of-Space one,
pending is true, and there is no row to insert. ADR 0033's rule is NOT
widened: a relative ?query and a stray ? in prose have no dirPrefix, so the
flag is false there and Enter still sends with zero rows — pinned, including
against a pending flag that counted the null-key fetch or that ignored which
token the caret is on.

The hook's return shape changed, so useCompletionDir's five existing tests
were updated deliberately: the identity assertions now read through .dir, and
the guarantee they defend (the empty payload is ONE module constant) is
unchanged and still mutation-checked.

ADR 0035 reasoned about this window only as a STALENESS question — "blank is
better than stale and insertable". The missing half is the INPUT half:
blankness is also what removes the Enter intercept, because the intercept is
gated on the row count. Both halves are true, so the blankness stays (it is
still the right answer for stale rows) and Enter is held for the one round
trip it takes to tell the two cases apart. Flagging for the docs agent.

### `86afd0d84ce217821e61af5e8d7849e5f3f7c2ee` — test: pin the picker's two filters by driving the picker, not its source text

skills.test.ts read ChatStream.tsx with readFileSync, lifted the picker's
.filter(...) predicates out with a hand-rolled paren balancer, and ran them
through new Function. Measured blast radius of behaviour-preserving edits to
ChatStream.tsx: renaming the local `hits` variable throws at module scope so
the whole 119-test file loads zero tests; extracting the predicate to a named
function reddens 2; renaming the arrow parameter reddens 2; adding a comment
containing an un-backticked fuzzyMatch( reddens 1 (the assertion counted
occurrences in raw source text). Unique detection value: none — every mutation
it caught was caught elsewhere too.

The guarantee it existed to defend is a behaviour, so it is pinned where the
filters are observable: a new group at the bottom of ChatStream.test.tsx drives
the real picker for all four prefixes. The Mention side must refuse the
subsequence-only needle sm against a fixture named skill-manager; both `?`
arms — the Space Listing AND out-of-Space Directory completion, which are two
separate predicates over two different shapes — must accept it.

The fixture is the load-bearing part and it needed two needles, not one: a
substring hit is ALWAYS also a subsequence hit, so no single name can be a
control for both filters under the same needle. `deploy` (needle dep) is a hit
under BOTH, so every negative assertion first watches the control row appear
on the same prefix and only then swaps the needle — otherwise "no rows for sm"
is indistinguishable from "the catalog never loaded", which is how a filter pin
goes green while testing nothing. Case-insensitivity is probed from the CATALOG
side (a row named Deploy), because the Mention grammar forms no token for an
uppercase needle at all.

MUTATION-CHECKED both directions, which is the point: flipping the Mention
predicate to fuzzyMatch reddens exactly ONE test in the whole suite (the new
one) and leaves 1461 green; flipping the out-of-Space completion predicate to
substring reddens the completion half. The deleted pin's comment claimed the
component suite stayed green under that first mutation — true of the fixtures
that existed then, false of these, which is the claim this commit replaces.

Dropped, and stated rather than silently lost: the raw-source assertion that
counted fuzzyMatch( call sites and required both to sit between the `?` branch
and the Mention filter. That is a claim about the shape of one file, not about
behaviour, and it cannot be expressed as one — what it guarded ("the Mention
side has none") is guarded by the substring test above.

### `4a6dd8dcce21d610c54be12673f01e30d4591069` — fix: an announced pause must not mute the pause underneath it

note: this object has an EMPTY body, subject only, which is why no quote is possible for it

### `73d667fda4188bebbf4670c864f31a982bc8a5d6` — refactor(themes): rename the default Palette from zai to default

The default Palette was named `zai` in three places at once — the persisted
`AppPalette` value, the `AppTheme` mode strings, and the CSS classes — and
`zai` is also the id of a live model provider. This takes the branding out of
the theme naming and leaves the provider catalog alone.

  AppTheme     "zai-light" | "zai-dark"   ->  "default-light" | "default-dark"
  AppPalette   "zai" | "dracula"          ->  "default" | "dracula"
  classes      .theme-zai-light/-dark     ->  .theme-default-light/-dark
               .theme-dracula             ->  .theme-dracula-dark

Class naming is now uniform (`theme-<palette>-<mode>`); none of these names is
persisted, so there is no compatibility cost. ADR 0027's "at most one .theme-*
class" invariant is preserved.

No alias for the stored value. A `settings.json` still holding the old value is
unrecognised, which is safe rather than broken: `resolveTheme` branches on
`palette === "dracula"` and on nothing else, so any other value resolves by mode
exactly as `null` does and the Default palette renders; `closedSelectValue`
renders the Default label for it rather than blanking the picker, and re-saves
nothing. `settings.test.ts` pins the resolver over a list of out-of-vocabulary
values rather than one fixture, so a future third arm of the resolver cannot
pass unnoticed.

Two fixes this rename forced, both latent rather than specific to it:

- The Palette picker's save handler read
  `value === "zai" ? null : "dracula"`, which would have written `"dracula"` for
  a THIRD palette's selection — correct while the vocabulary was two, a silent
  mis-save the moment it is three. It now passes the chosen value through.
- "Dracula is dark-only" was true of the only alternative Palette and so read as
  a rule about palettes. Whether a Palette follows the Theme mode is the
  Palette's own property; the row description and the CONTEXT.md glossary now
  say so, which is what the five Palettes added after this rely on.

Docs: ADR 0027 gains an appended amendment (the original text and its
"Figures, corrected" table are untouched — 49 insertions, 0 deletions), and the
stale Dracula declaration counts are corrected to what the live gate asserts:
120 = 89 structural + 25 descriptors + 6 ramp, inheriting 54 of 168 (the docs
and `dracula.css` both said 115 / 59). Every quantitative claim is cited by
content, never by line.

Not renamed, deliberately: `src-tauri/**` holds the Z.AI provider catalog
(`id: "zai"`, `id: "zai-api"`, the `api.z.ai` URLs) and is byte-identical on this
branch; `cargo test` is green at 969/0 across 40 targets, and its 13-line
`zai|z\.ai` set is unchanged. The frontend's 6 provider-fixture lines survive.

Gates: pnpm test 180 files / 3824 passed / 1 skipped, pnpm build clean, cargo
test 969 passed / 0 failed, cargo fmt and clippy clean. `grep -rni zai src`
returns only the 2 provider `id:` lines.

The other eight orphans are on the server via `refs/pull/*/head` and need no salvage; their subjects are:
`0966c4c0` feat(harness): give ToolCtx an event sink and make tool_execution_update live (B1) ·
`1483d94` Merge task07 into feature/improvement-correctness-seams (a merge commit, empty body) ·
`29b16df` Merge task04 into feature/improvement-correctness-seams (a merge commit, empty body) ·
`3ebab9e2` fix(tasks): a launch sends the $skill token instead of inlining the whole SKILL.md ·
`9fa594e` test(fe): guard the lib/tauri barrel before splitting it (D1) ·
`bc77cb8` refactor(fe): one owner for IPC event names and interactive-event discriminants ·
`c4c10a0` refactor(fe): move the 11 listen* wrappers to tauri/events.ts; lib/tauri.ts is now a pure barrel (D1) ·
`db4f4ca` fix(agent): the elevated path latches the completion fact; group kills use the latched pid.

## Salvage, second pass: the 19 the first pass missed (committed 2026-12-02)

The section above covers **5** objects. **Only 2 of those 5 — `560f610…` and `4a6dd8d…` — are in
today's cited-and-gone population of 21.** The other 3 (`2562452…`, `86afd0d…`, `73d667f…`) are
server-gone (re-tested at this HEAD: all three return `422`) but carry **zero sites in the 325-site
census**. Their only remaining appearances anywhere in the tree are ADR 0125's §6 removal table and
this salvage record itself — and an appearance in the record that *names* a removed object is naming
it, not citing it as evidence, which is exactly the distinction ADR 0125 draws for its own §6 table.
They are therefore **not** in the 21. This pass covers the remaining **19**: every object the census
flags as off-`main` that the server will not return and whose text was not already committed above.

**The instrument is per-object, and the verdict is branched on exit status, never on captured
output** — `gh api` writes the error body to stdout, so a test on captured output reads a `422` as a
hit:

    gh api "repos/archimedes-codes/archimedes/commits/<full-sha>" --jq .sha >/dev/null 2>&1 || echo GONE

**What this run measured** (these are this branch's numbers, re-derived rather than copied):

| Measurement | Result |
|---|---|
| Census at this HEAD (canonical instrument, tracked files only) | **323 sites / 141 tokens** |
| Those 141 tokens through the instrument | **19 GONE**, 121 present |
| Of the 19, already salvaged above | **0** — all 19 were unsalvaged |
| Full cited-and-gone population | **21** = these 19 + `560f610…` + `4a6dd8d…`, whose 2 sites this branch's cherry-pick removed. Re-measured at `92822352` the stratum is **21 objects / 35 sites**; at this HEAD **19 / 33** |
| Objects failing `git cat-file -e "<sha>^{commit}"` here | **0 — none lost.** All 19 were readable and are quoted in full |

The card's **21 gone / 19 unsalvaged** reproduces exactly, and both `560f610…` and `4a6dd8d…` were
re-tested and still return `422`.

**None of this is recoverable from the server.** All 19 return `422 "No commit found"`, and the server
is the only source outside this machine; nothing on this branch pushes them. When the local object
goes, the only copy of the text below is this file. That is why the quote comes first and the hash is
allowed to die afterwards — ADR 0125 §3, and the ordering is not stylistic.

**Who is holding them, measured here** (this is a linked worktree sharing the primary checkout's
object store, so reading them from here is the same read):

- **17 of the 19** appear in the primary checkout's `.git/logs/HEAD` reflog, and for 16 of those the
  reflog is the ONLY holder (`git for-each-ref --contains` is empty for all but `bf952ce5…`). Against
  an unset `gc.reflogExpireUnreachable` (default **30 days**) that is a countdown, not a keeper.
- **`3ce1319b…` and `d3d6d090…` have no holder at all** — loose, in no ref, in no reflog. Measured:
  neither appears in `.git/logs/HEAD`, and `git for-each-ref --contains` returns nothing for either.
  `3ce1319b…`'s loose-object mtime is **33 days**, already past `gc.pruneExpire`'s default
  `2.weeks.ago`.
- **`bf952ce5…`** is additionally held by the local branch `refs/heads/docs/durable-sessions-decisions`.
  Safe from gc today, lost the moment someone deletes that stale branch — so it is salvaged here too,
  and its entry says so.
- **11 of the 19 are loose**, so `git prune` can reach them; the other 8 sit in packs, and
  `git prune` alone spares those 8 until a repack moves them out. Of the 11 loose, 10 are already past
  `gc.pruneExpire`'s default `2.weeks.ago` — only `d3d6d090…` (5 days) is not.
- Which deadline actually binds depends on the holder, because `git prune` runs
  `git fsck --unreachable`, and `git fsck` takes **all reflogs as heads** unless `--no-reflogs` is
  given. The **2 objects with no holder at all** are therefore eligible for `git prune` on
  `pruneExpire` alone (default **2 weeks**), while the **16 held only by the reflog** are protected by
  it until `gc.reflogExpireUnreachable` drops those entries at 30 days. So `3ce1319b…` (33 days, no
  holder) is **eligible for `git prune` right now**, and `d3d6d090…` (5 days, no holder) becomes
  eligible in about 9 days.
- **5 of the 19 are already past the 30-day reflog mark** by loose-object mtime: `9202099…` and
  `ffab12d…` at 35 days, `3ce1319b…`, `8d5da2b…` and `c43b752…` at 33.
- Auto-maintenance is armed: `git count-objects -v` reports **16,223** loose objects against a
  `gc.auto` default of **6700**, with `gc.reflogExpireUnreachable` and `gc.pruneExpire` both unset.

One of the 19 carries more weight than the rest: **`9202099…` is cited at
`docs/features/subagent-sessions.md:202`**, and that file is the only `docs/` file a test actually
reads — `src/lib/subagentSheetLayout.test.ts:75` lists it in `PROSE` and line 235 does
`readFileSync(PROSE[0], "utf8")`, with a comment saying the read "deliberately has no tolerance for a
missing file". Other docs files get *mentioned* in test comments; this one gets read. Losing the
object takes the evidence out from under a citation that sits inside a test's scan path.

Recovered with `git log -1 --format='%B' <full-sha>`. Where an object's body is empty the entry says
so rather than quoting nothing, as in the section above.

### `7ef766d76d5738a6236b4b9710c8f67a476a20ee` — refactor(side-pane): the Side pane is permanent — sidePaneState, ChecklistRail and ADR 0042's auto-open all retired

Task 4 of docs/roadmap/permanent-sidebars.md. `sidePaneState` (+ its test) and
`ChecklistRail` (+ its test) are deleted; `SidePane` reads no collapsed flag and
holds no auto-open, so the pane's width is the dragged value and nothing else.

`SidePane.tsx`:
- the auto-open `useEffect`, `prevVisibleRef` / `prevSessionIdRef` /
  `prevHydratedRef`, and the `visible` / `hydrated` derivations that only fed
  them are gone, with the full orphan chain: `boardCount`
  (`useBoardOpenCount` — its one use was `visible = boardCount > 0`),
  `mainTodoItems` (`useMainChecklistItems`) and `boards` (`useChecklists`),
  whose one use was the rail. `activeMessages` STAYS — it feeds
  `firstUserMessage`, hence the session title. The `useChecklists` import goes
  entirely; the pane now derives no board data at all, because `ChecklistPanel`
  has always gated its own section.
- `style={{ width }}`, the drag handle renders unconditionally, the scroller's
  `invisible` and the `{collapsed && <ChecklistRail/>}` block are deleted.
  `WIDTH_KEY`, `initialWidth`, `clampWidth`, the pointer capture and the
  `mouseup`-only flush are untouched — the width never depended on the flag.
- ADR 0042's 2026-10-13 amendment records an ACCEPTED RESIDUAL: a FAILED
  `loadHistory` leaves the session permanently un-hydrated, which suppresses
  every open edge forever, and it asks whoever takes it to write a
  `src/store/sessions.ts` case. That residual DIES with the effect — there are
  no edges left to suppress — so the debt is CANCELLED, not inherited, and the
  `sessions.ts` case is no longer owed. (Recording it here; the ADR text itself
  is Task 5's.)

`SessionConfigBlock` loses the `collapsed` prop outright rather than making it
optional: its only meaning was the `invisible`-while-collapsed rule, and an
optional prop no caller can meaningfully set is a second thing to keep in sync.
All THREE call sites went in this task or `tsc` fails with TS2322 (which
`vitest list` cannot see, since listing does not type-check): `SidePane`,
`NewTaskDialog` (the modal's own copy of the block, `sessionId` kept — nothing
else there changed), and all six renders in `SessionConfigBlock.test.tsx`, where
no assertion, title or case moved.

`SidePane.test.tsx`: 23 it-blocks deleted — the instrument
(`/tmp/audit.mjs … setSidePaneCollapsed`, body-scanning rather than title
grep) printed exactly the 23 the plan names, including the loop-generated
`holds NO collapse toggle while ${state}` (which calls the setter with a
`state === "collapsed"` expression and so escapes a `true`-only regex) and the
`SIDE_PANE_RAIL >= 24 + 8 + 8` arithmetic case. Printed lines 61 → 39; runtime
62 → 39, the 23rd block being a 2-state loop (1 printed line, 2 tests). Plus
one NEW case, `the frame renders at the dragged width and holds no collapse
control` — both of its legs proven non-vacuous by mutation (width 40 → red;
handle class removed → red). `liveSessions` and the `entry` fixture went with
their only callers, and the `main2`/`sub2` dismissals stay with a comment
saying why.

Test infra: `resetModuleFlags` holds ONE flag now (`setNewSpaceDialogOpen(false)`).
Its "~48 test files reset by hand" claim was re-measured, not copied: 8 files
reference `resetModuleFlags` and 4 more reset the same dialog flag by hand, so
the docblock says both numbers and notes that the ~48 counted the hand-written
PANE resets. `fixtures.test.ts` rewrites the flag case to the dialog and DELETES
the pane-persistence case — persistence is no longer a property of any module
flag. Seven ChatStream/hook test files lose their hand-written setter line and
import, keeping `localStorage.clear()`.

`App.test.tsx` needed only the flag reset, as planned. Its `right-pane-toggle`
hits are Task 1's deliberate ABSENCE assertions (`queryByTestId(...)` →
`toBeNull()`), which Task 1's own acceptance criteria require — so the plan's
body-grep precondition is over-broad, not unmet: `getSidePaneCollapsed` is at
zero hits and the gate-host cases are intact.

Prose: `ChatStream.tsx`, `useHasPendingRequest.ts` (the dot's meaning and why
the hook is shared anyway), `SubagentModals.tsx` (three passages, including the
pointer-events rule that cited two now-deleted rails), `UpdateSection.tsx`,
`newSpaceDialogState.ts` + its test's storage comment, and
`SessionStatusMark.tsx` — eight passages re-worded to the two LIVE callers
(`SpacesList` 16px, `SpaceTabs` 14px; 10px has no production caller, but the
component, the `size` parameter and the stroke compensation all stay because
they serve the 14px tab). Two deviations worth naming:
- `ChecklistPanel.tsx` is NOT on the plan's prose list, but four of its comments
  described the frame's auto-open as still live, which this commit makes false.
  Comments only, no behaviour change.
- `SessionStatusMark.test.tsx` (4 rail-titled cases) and `useSessionStatus.test.ts`
  (all 12, via two `describe` titles) were re-worded, not trimmed: 11 and 12
  printed cases before and after, verified. `useSessionStatus.test.ts`'s `rail()`
  helper is now `batch()` — it read `useSessionStatuses`, which `SpaceTabs`
  still calls.

Reconciliation by NAME, not total: `npx vitest list | sort` 3238 → 3200 printed
lines. Every one of the 56 vanished names is accounted for — ChecklistRail 11,
sidePaneState 4, SidePane 23, fixtures 2, and 16 that reappeared with a re-worded
title (SessionStatusMark 4, useSessionStatus 12, fixtures 1, plus the 1 new
SidePane case as an addition). No name vanished unexplained.

Validation: `pnpm test` green (174 files, 3530 passed, 1 skipped); `pnpm build`
green; `grep -rn 'sidePaneState\|ChecklistRail\|SIDE_PANE_RAIL' src/` empty;
`useEffect` in `SidePane.tsx` is the drag effect alone. Rust is untouched
(`git status` shows no `src-tauri` change) and the three cargo gates are green
as a no-op: `cargo test` 595+ passed, `cargo clippy --all-targets` 0 warnings
after a forced re-check, `cargo fmt --all -- --check` clean.

### `541722462f096a10031c292d5d2c460dfad08e56` — fix: code-block padding, header legibility, and the contrast holes the spec audit exposed

FIX 1 — the highlighted code body had no padding. `CodeBlock` kept its body
classes in two literals and they drifted: the fallback `<pre>` carried `p-3`
and the highlighted `<div>` did not, so every real fence sat flush against the
panel edge while the rare fallback was inset — the opposite of what the
component's own comment promises. Shiki emits no padding and no rule pads
`pre`/`.shiki`/`code`, so the class was the entire inset. Both branches now
share one `CODE_BODY_CLASS`, and the test asserts the two class lists are
EQUAL (asserting `bg-card` is absent cannot see the padding axis).

FIX 2 — 7 of the 25 file descriptors fell below the 3:1 non-text floor on the
code-block header, because the header rode `bg-card` (`#424450` under Dracula):
file-ts/file-py 2.50, file-html 2.55, file-sass/file-graphql 2.57, file-java
2.62, file-php 2.63. The hues are identity colours we do not re-hue, so the
surface moves: the header is `bg-panel` (worst 3.06), which also restores
parity with `FileChip`, whose transcript row carries no background at all.
`fileIconContrast.test.ts` now grades a per-palette SURFACE table (rendered:
page + panel; forbidden: card + selection) with the sub-3:1 failures pinned as
an exact set, so the hole cannot recur in either direction.

FIX 3 — `--color-destructive` is overwhelmingly TEXT (27 uses against 6 fills)
and the error copy lives on the floating surfaces, not the page: 3.75 on
`#343746` for `#ff5555`. It takes the spec's AnsiBrightRed `#ff6e6e`, the same
move `diff-removed` already makes. Its dark ink IMPROVES (4.53 -> 5.23), the
opposite of the predicted regression. Measured and documented per surface; the
gate states 4.3 on the floating band because no spec-published red reaches 4.5
there, and fails if the value ever clears 4.5 so the exemption cannot rot.

FIX 4 — the Dracula thinking ramp printed a status hex at all five levels
(low == interaction-ask-foreground, medium == success/diff-added,
high == caution, xhigh == warning, max == destructive), which is the one thing
the family's rationale forbids. Re-hued to the spec's ANSI BRIGHTS:
low #a4ffff, medium #69ff94, high #ffffa5, xhigh #ff92df, max #ff5555.
DEVIATION: xhigh is AnsiBrightMagenta, not the proposed Orange #ffb86c, which
is `--color-warning`'s own value and would have re-created the collision being
removed. `themeTokens.test.ts` now measures collisions against every
UI-meaningful token and its allow-list is EMPTY (it shipped with four entries
that enshrined the bug); the collision detector is proven non-vacuous and a
stale exemption fails.

FIX 5 — `--color-foreground-subtlest` had two jobs needing opposite values: 88
text call sites (not "never body text") at 2.05-3.36, and the context bar's
TRACK, where it is the only thing separating the bands. The roles are split:
the text token is Foreground at 55% (5.12 page / 4.57 panel), and a new
`--color-context-track` is the bar. Measured over every candidate surface under
"must be visible against the well, then maximise the worst band", Dracula takes
`#343746` (worst band 4.33, up from 1.73). Aliased back to `foreground-subtlest`
in all four non-Dracula blocks, so zai renders byte-identically; `SidePane`'s
splitter, the other fill consumer, also improves (1.74 -> 2.37).

FIX 6 — `secondary`/`tag`/`card-selected` (`#44475a`, L 0.0647) were lighter
than `card` (`#424450`, L 0.0587), so a badge inside a dropdown separated from
its own float by 1.06. `secondary`/`tag`/`tooltip-tag` move to the raised step;
`card-selected` KEEPS Selection, asserted as a state above every resting
surface rather than as a rung. The ladder test now walks the full surface set as
ordered groups with pinned plateaus, replacing the five-token chain that let the
inversion through, and `#44475a` is pinned to exactly two carriers.

FIX 7 — the label was lowercased but `codeToHtml` got the RAW lang, so
```TypeScript and ```JSON threw inside Shiki, were swallowed by the catch, and
rendered unhighlighted behind a confidently lowercased header. Both now derive
from one normalised value.

Gates: Dracula is 115 declarations (84 structural + 25 descriptors + 6 ramp),
zai dark 168, the off-spec allow-list is still exactly 24, and the new token's
var() target resolves in every block. 1123 frontend tests / 66 files, build
clean, 600 Rust tests, fmt clean, clippy 0 on 1.95 and 1.99.

### `c69f08f8841f7b2c156c54f7ce48f2de09072a8d` — refactor(sidebar): the session list is permanent — leftPaneState and SessionRail deleted

Task 3 of docs/roadmap/permanent-sidebars.md. The left pane's collapse is
retired: `leftPaneState` (+ its test) and `SessionRail` (+ its test) are gone,
and `SpacesList` reads no collapsed flag at all.

`LEFT_PANE_WIDTH = 260` MOVED rather than died — it now lives in (and is
exported by) `src/components/SpacesList.tsx`, the pane that wears the width, and
`App.tsx` imports it from there. `tsc` accepted that direction, so
`src/lib/layout.ts` was not needed. Deleting the constant would have given the
logo segment an `undefined` width and broken the `tabs start 1px right of the
sidebar's right edge` pin for a confusing reason.

`SpacesList.tsx`:
- the `useSyncExternalStore` read, the `railActions: SessionRailAction[]` strip,
  the `{collapsed && <SessionRail …/>}` block and the content wrapper's
  `collapsed && "invisible"` are deleted; the frame is `width: LEFT_PANE_WIDTH`.
  The `invisible` class existed only because clipping let content paint into the
  40px sliver one character per line — nothing clips now. The wrapper element
  stays, because the `flex-1` scroller inside a `flex-1` column needs it.
- `statuses` / `useSessionStatuses` are deleted (their only consumer was the
  rail's `status:` prop; the hook itself survives for `SpaceTabs`).
- `railIds` SURVIVES as `rowIds`. Its name said "rail" but it is
  `activeView.sessionIds`, and the single-construction rule that justified it
  still holds the drag and the rows in positional agreement — only the rail is
  gone. Its comment block now says that instead of quoting the rail's
  "Nth mark is the Nth row" contract.

`SpacesList.test.tsx`: 15 it-blocks deleted (76 → 61 runtime blocks, verified
with the body-scanning instrument rather than a title grep, which both
over-names — `the Archived section is collapsed by default` is the Archived
section — and under-counts the 2-state `for` loop). Two KEEPS handled by their
assertions: `shows the IDLE mark in the EXPANDED list too` keeps its case with
the rail parenthetical dropped, and the `holds NO collapse toggle and NO gear`
loop is UN-LOOPED rather than deleted — its "no gear, no toggle, no footer
strip" absence assertions are still true and worth pinning once.

`SpacesList.agents.test.tsx`: `the_collapsed_rails_Agents_icon_…` is deleted
(18 cases). The two portal cases keep their assertions and drop the
`setLeftPaneCollapsed(true)` setup; the structural case loses its
`invisible`-class leg rather than faking a clip — see the note below.

`src/test/resetStores.ts` and `src/test/fixtures.test.ts` lose ONLY their
left-pane half (the right-pane half is Task 4's), because ~8 test files import
`resetStores` and a left-behind import would fail all of them at import time —
the split is by module, not by file, and it is what keeps every intermediate
commit green.

Prose sweep: `newSpaceDialogState.ts` (all five top-docblock mentions, including
the one naming the deleted `SessionRailAction` type), its test file's localStorage
comment, `resetStores.ts`'s `INITIAL_*` docblock, `SessionStatusMark.tsx` (the
call-site list, now the two live callers), `SessionListRow.tsx` and
`SpaceTabs.tsx` (the "same component the rail draws" pair). Task 4's files
(`sidePaneState.ts`, `SidePane.tsx`, `ChecklistRail.tsx`, `ChatStream.tsx`,
`UpdateSection.tsx`, `SubagentModals.tsx`) are untouched, so the zero-hit
full-text sweep stays Task 5's gate.

Two deviations worth naming:
- `ChromeControls.test.tsx` needed NO change: at this HEAD it holds no
  left-module import (Task 1 removed the cases and the import together).
- The structural portal case does NOT keep a clip by narrowing the region. The
  claim that survives is "the dialog mounts beside the content region, not
  inside it", and the probe's containment assertion pins that on its own —
  measured by moving the `{agentsOpen && settings && …}` mount inside the
  region, which turns the case red. A fixed narrow width would have pinned
  nothing jsdom could read, so the `visibility` leg is deleted, not faked.

Validation: `npx vitest run` green on SpacesList (61), SpacesList.agents (18),
App (50), fixtures (26); `pnpm build` green; `pnpm test` green (176 files,
3569 passed). `grep -rn 'from ".*leftPaneState"' src/` is empty;
`SessionRail` remains only in `SubagentModals.tsx` prose.

### `92020998a7eedaeeba5fcdf518f861b117428866` — test: a child that was never priced no longer reports $0.00 (#107)

CONTEXT.md's Session cost entry says None and Some(0.0) "are never collapsed
into one number, which is why the field is an Option and not a float". The
subagent path collapsed it on four surfaces at once: SubagentMetrics.cost was an
f64, the two hand-offs unwrapped the capture, the TS declaration admitted no
absent spelling, and the card gated on `row.cost > 0`.

`cost` becomes Option<f64> and the wire spells absence as present-and-null, the
same spelling SessionInfo.costUsd already uses. The capture needed no repair --
it already returned Option<f64> and its `>= 0.0` filter was already written to
keep a real zero. The preflight sites become None rather than 0.0: a child that
never started reported nothing, which is a different fact from a call that
reported a genuine zero.

The roll-up gate becomes the frame-existence rule the cost channel already
enforces, so a real-zero child now contributes a parent-keyed frame. It is
`if let Some(..)`, NOT the `let .. else { return }` the plan specified:
finish_subagent continues past that block into the reaping flag, reap_worker and
the parent's SubagentResult answer, so an early return skipped the child's
teardown and never replied to the parent. The plan's shape was wrong and the
emitter it was copied from is a leaf function; the rule is identical, the scope
is not.

The card's precedence rule is now explicit, because the four sources it reads
have different nullability and `??` treats the interactive store's meaningful
null as nullish: a LIVE entry reporting "nothing this run" is a report and stops
the row rather than falling through to a stale closed-child figure. That was a
genuine red-to-green fix, not a regression guard -- the old chain fell through
and printed a figure the live session had disowned.

moneyOf is shared from SessionCostLine rather than copied, so absent-versus-zero
has one implementation instead of two that can drift.

Two tests that pinned the collapse were edited deliberately, not incidentally:
the wire-shape pin asserted cost was "a number, never null", which is the
contract being replaced. A new manager e2e drives a real-zero child through a
fresh fake_worker fixture and checks the child's frame and the parent's frame are
the two distinct frames, not one counted twice.

Gate: Rust 1577/0/4, clippy 0, fmt clean, mingw clean, frontend 153/3240, clean.

### `2e63869d69a6fc63f126ea55670a969bb26125a7` — feat: prune only VCS directories from the ? listing

`is_skipped_dir` pruned every dot-directory, which was the app overriding
the repository on the exact axis ADR 0034 assigns to the repository: this
repo's own tracked `.github/workflows/ci.yml` was not completable. Narrow
the rule to the VCS metadata directories only — `.git`, `.hg`, `.svn` —
now named in `PRUNED_VCS_DIRS`, whose comment states why the list stops
there (`node_modules` / `dist` / `target` / `.venv` are precisely what the
repo's own ignore rules exist to decide, and an app-side list would
recreate the defect ADR 0034 removed) and why these three are the one
thing no ignore file is asked to protect (`git` cannot ignore its own
`.git/`, so `.gitignore` never excludes it).

Still pruned at any depth > 0, so a nested / submodule `.git` stays out —
now pinned on its own by
`collect_files_never_lists_a_nested_git_directory`, since that was the
case the blanket rule covered for free. Still never pruned at depth 0, and
`collect_files_keeps_a_dot_named_root` gains a `.git`-named root case:
under the narrow rule its `.dotfiles` fixture alone no longer
discriminates the depth guard.

The prune stays DIRECTORIES ONLY, pinned by
`collect_files_lists_a_file_named_git_because_the_prune_is_directories_only`
so a submodule's gitfile being offered is a decision rather than an
accident of `filter_entry`.

`collect_files_prunes_dot_directories` becomes
`collect_files_prunes_vcs_directories_and_lists_other_dot_directories`;
the accepted cost of the position — a dot-tree nobody ignored can consume
the entry cap and crowd out real source — is pinned as a decision, not
left as a surprise, by
`collect_files_lets_a_non_ignored_dot_directory_eat_the_cap`.

No behaviour change in `exec_find`: only its cross-reference comment,
which claimed the picker prunes every dot-directory, is refreshed to the
current divergence.

Verified against the real repo (throwaway probe, since deleted): the
listing of the repo root goes 423 -> 426 entries, matching
`git ls-files | wc -l` exactly, the new dot entries are the three tracked
dot-directory files plus the root `.gitignore`, no entry contains
`.git/`, and the listing is nowhere near the 5,000 cap.

Gate: 760 Rust tests green (was 754), clippy --all-targets 0 warnings,
fmt clean.

### `a540e23f2a2e0276eadae320030c7bb50eb12e6c` — fix: refuse rows whose name the token grammar cannot hold

A file or directory NAME can contain bytes the composer's `?` token cannot carry,
and both failures end in the user being harmed by a row the picker offered:

  * a `?` — descending into `we?ird` leaves the token `?/home/u/we?ird/`, which
    `FILE_ABSOLUTE_TOKEN_RE` (`[^\n?]*`) does not match at all, so the picker dies
    mid-descent and Enter SENDS the raw `?…` text to the model: the sigil the
    design promises is consumed;
  * a newline — `splitMentionBlocks` parses `x\n\n<agent name="spoof">\nB\n</agent>`
    as a real block, so a file merely completed into the draft renders a forged
    subagent chip in the transcript.

One shared helper, `name_is_completable`, applied through the SAME `filter_entry`
in BOTH walks: a row the picker cannot insert is not a completable row in either
mode. In the recursive Space walk the rule has to bite at directory level too,
because those rows are RELATIVE paths and a poisoned ancestor poisons a clean
child (`we?ird/inner.md` is no more insertable than `we?ird`), so the helper
prunes the subtree rather than skipping one row.

The helper's doc comment is emphatic that this is REPRESENTABILITY, not
visibility: it consults no convention, no name, and no project policy, and it is
NOT a re-run of the `PICKER_SKIP_DIRS` skip-list ADR 0034 deleted. `collect_files`'
doc comment said "NOTHING is skipped by name" and now says which two rules remain.
The queried directory's own name is still never a prune decision, the same rule
that lists `.git` when it is named directly.

Tests: 5 new, covering both walks, both bytes (the newline fixture created with a
real newline byte, `cfg(unix)` because Windows refuses it), each asserting that
EVERY other row in the same fixture IS offered so a too-broad filter cannot pass,
plus a charset table pinning that exactly `?` and a newline are refused — a
backslash, a space, a tab, a CR and non-ASCII names stay admitted.
Mutation-checked: dropping the filter from `collect_files` alone reddens 3, from
`completion_dir` alone reddens 2, widening it to reject `\` reddens the table,
and dropping the newline half reddens 5. No pre-existing test needed rewriting.

### `3ce1319baf1bd1eea4c9d096d16b076472a29383` — fix(permissions): a path-tool pattern map announces itself unsupported (#124)

Held by NOTHING — this is the object with no holder at all: loose, in no ref, in
no reflog (verified: absent from `.git/logs/HEAD`, and `git for-each-ref --contains`
returns nothing), with a loose-object mtime of 33 days, already past
`gc.pruneExpire`'s default `2.weeks.ago`. This quote is the only surviving copy.

A `permission:` pattern map on a path-taking tool (`edit:` / `read:` / `write:`
/ `find:` / `grep:` / `ls:` / `read_skill:` / `ask:` / `web_search:` /
`fetch_content:`) parsed into a real ruleset, rendered in the Agents modal as
rules, refused nothing at the gate — and said nothing. The guard that announces
an unenforced pattern object was bash-only, so the path-tool case was silent.

ANNOUNCE, do not ENFORCE (owner decision; ADR 0084's refusal of a second matcher
stands, and the definition layer stays path-free per ADR 0081 / ADR 0029's
one-canonicalizer rule). The guard now picks a REASON per tool:

  bash per-pattern            -> BashPatternRules   (unchanged)
  the ten path-taking tools   -> PathPatternRules   (new variant)
  ToolKey::Unrecognized(_)    -> nothing

`Unrecognized` is excluded on purpose: a key like `glob:` / `task:` / `lsp:` has
no known path semantics here, so claiming "path patterns unenforced" about it
would announce a falsehood. The exclusion lives as the `match`'s `None` arm, so
`an_unrecognised_tool_key_is_retained_and_announced_not_dropped` keeps its exact
three-note vec.

Verdicts are untouched: a per-pattern ruleset still has no `catch_all_action()`,
so the gate answers `AsSelf` for it exactly as before — only the notes change.
`gate.rs` is doc-comment only. No frontend change: `describeNote`'s fallback
renders the new value as `unsupported matcher: pathPatternRules`.

Anti-silence bar: `a_path_tool_pattern_map_announces_itself_unsupported`
(policy_gate.rs) was measured RED against the bash-only guard (notes == []) and
GREEN after the widening. Break sites updated per the plan's 13-site inventory
(ten definition_permission.rs — via a `block_announcing` helper replacing
`block()`'s unconditional empty-note assert for per-pattern fixtures — and three
agents.rs). No assertion weakened; `frontmatter_notes_serialize_as_a_tagged_object_per_note`
untouched.

Co-Authored-By: Claude Opus 4.6 <noreply@anthropic.com>

### `a2046f819f3c441dbd99cd9d2ef65c558413bc84` — refactor(chrome): retire the pane collapse toggles — the app-control cluster is the gear

Both pane collapse toggles are deleted from `ChromeControls`, which makes the
two collapsed flags permanently `false` while every module and reader still
compiles — the lever that turns the rest of `permanent-sidebars.md` into a
sequence of deletions instead of one big-bang commit.

- `ChromeControls`: the two toggle `<Button>`s, both `useSyncExternalStore`
  reads, both `bg-warning` pending dots (D4: its meaning was "something needs
  you BEHIND the hidden pane") and the `leftPaneState` / `sidePaneState` /
  `useHasPendingRequest` / `useSyncExternalStore` imports are gone. `tsc` runs
  with `noUnusedLocals: true` over `include: ["src"]`, so the orphaned react
  import would be a TS6133 build failure, not a lint warning. The component
  name and the `chrome-controls` testid stay — `CONTEXT.md` calls this slot the
  chrome controls and a one-button cluster in the same slot is still the
  cluster.
- `App`: the `sidebarCollapsed` read goes and the chrome bar's logo segment is
  the constant `LEFT_PANE_WIDTH` (`LEFT_PANE_WIDTH` itself stays — Task 3
  relocates it). The settings arm's `flex-1` segment and no-tabs behaviour is
  D6, untouched.
- Tests: `ChromeControls.test.tsx` keeps the grammar/glyph/callback pins
  narrowed to one button and gains `holds no pending dot even with a pending
  prompt` (seeded through `useInteractive`, and the `.bg-warning` selector
  proven to reach a dot while one still rendered). `App.test.tsx` loses the
  three toggle/segment cases, inverts the cluster case to assert the toggles'
  ABSENCE by their testids, narrows the settings-view case to the D6 half, and
  the two gate-host cases lose their collapse setup — the fact they pin is that
  `SubagentModals` lives at the `App` root, outside the pane. Both module
  imports narrow to the two setters the `beforeEach` still calls.

`pnpm test` (178 files) and `pnpm build` are green; `leftPaneState.ts` and
`sidePaneState.ts` survive for Tasks 3–4.

### `ffab12dd18802185f824f765c9faa85c10a13ec1` — docs: the durable docs stop claiming what the code stopped doing (#110)

Three stale claims, each verified against the tree before being corrected, and
each corrected by appending rather than rewriting a shipped decision.

ADR 0046's last Consequences bullet said cost_update was self-emitted by the
removed pi extension suite and that only todos_update is pushed. That has been
false since 405be65 (2026-10-27) landed the native emitter; the commit is named
rather than a relative interval, because an interval in a durable doc is
falsifiable the day after it is written. The bullet's other half -- the
cache-token seam staying dormant -- is still true and now load-bearing for a
different reason, so the amendment keeps it.

ADR 0030 gains an amendment DEFINING Deviation 2, 3 and 4. Eight files carry
thirteen live citations to a numbering no durable document ever defined, so the
citations were dangling by construction, not by drift. The issue counted 3 + 5;
Deviation 2 is cited at four further sites, and one sandbox.rs citation breaks
across a line, which is why a 'Deviation [0-9]' grep prints twelve where the
sweep must find thirteen.

CONTEXT.md: the Session cost entry named the x-litellm-response-cost header --
the rejected design, which commits before a stream ends in an app that always
streams -- and is corrected to the usage object the parser already reads,
naming the reading order rather than one field. The Lenient deny-list entry
over-claimed by one clause; ADR 0081 already proposed the exact scope, so it is
appended rather than invented.

The 8+ source citations are untouched: a later commit rewrites them against the
definitions this amendment creates.

### `7370b29d90e55c6becac96ba60a844c62557609f` — feat(layout): the Session list renders in all three views — hoisted out of the view ternary

`SpacesList` sat in the view ternary's `else` arm, and that placement — not any
component logic — is what hid the left pane on Settings and on the board. Move it
to immediately inside `SpaceCwdProvider`, above the ternary, so it mounts on the
workspace, Settings AND the board (spec D2). The workspace arm keeps `ChatStream`,
`SidePane` and `SubagentDetailHost`; `SidePane` stays workspace-only (D7) and
`SubagentModals` keeps `sheetMounted={view === "workspace"}`.

The comment block records the two accepted facts: the pane's `fixed` Radix
dialogs (`SkillsDialog` / `AgentsDialog` / `DeleteSessionDialog`) are now
reachable from Settings — the point of the hoist, not a leak — and the Settings
view now spends 260 + 268 = 528px of the default 800px window on navigation,
leaving 272px for section content. No `min_inner_size` exists in
`tauri.conf.json` and no `set_min_inner_size` in `src-tauri/src/`; a minimum
window size is a separate decision (frameless-window implications on
Windows/Linux) and is deliberately not taken here.

Tests: three new cases (Session list on Settings, a row click switching the
Session while Settings stays open per D8, Session list on the board). Four
pre-existing cases asserted the pane's ABSENCE outside the workspace and are
inverted to presence — they keyed on the `Sessions` text, not on any
"settings view" phrase.

### `ebbe8ed983127386b24f39ef7795b4e555e0d6e3` — feat: run `subagent` tool calls in one assistant message concurrently

The model's tool loop executed tool calls strictly sequentially
(`for tc in &tool_calls { ... .await }`), so N `subagent` calls ran
one-at-a-time — N× the wall-clock of a single subagent. The subagent
fan-out is the long-running part of a turn, so this serialized the
slowest work in the app (the user-visible symptom: subagents "not
running more than one at a time").

Batch the `subagent`/`dispatch_subagent` calls via `join_all` (they run
concurrently — `dispatch_subagent` is now `&self`: its body only reads
state, delegating to the `SubagentDispatcher` seam); the other tools
(`bash`/`edit`/`write` — the interactive-permission-gated mutating
triple) still run sequentially. Results are appended in the original
`tool_calls` order, so the transcript is unchanged. Cancellation is
preserved: a cancelled turn skips the batch (Phase 1) and the in-flight
`select!` cancels the subagents; a Stop is still honored between calls.

TDD: a `ConcurrentCountingDispatcher` test double proves the new
behavior (max concurrent in-flight subagents ≥ 2; a sequential loop
peaks at 1). Full gate green: cargo test / clippy (0 warnings) / fmt /
pnpm test / build.

### `d3d6d0909620c24f3cc59eab316317e7773e9f0b` — docs(research): the host-tool seam takes data but nothing supplies it

Held by NOTHING — the second object with no holder: loose, in no ref, in no
reflog (verified: absent from `.git/logs/HEAD`, `git for-each-ref --contains`
returns nothing). Its mtime is 5 days, so `gc.pruneExpire`'s default
`2.weeks.ago` has not reached it yet, but nothing keeps it alive either. This
quote is the only surviving copy.

Six-angle research on card tsk_0e965353 (the extensibility gap ADR 0102 /
issue #183 §5 placed out of scope). Findings: the seam is name-agnostic at
18 of 20 sites and the only closed door is one 7-arm match; MCP already IS
the registration mechanism for external-capability tools; the market
converged on the external server and on 'a spec is a wire format, not an
extension mechanism'; the script tier's ceiling is 'the Worker is lost'.

Also records a NEW live defect: subagent_flow.rs's []-means-ALL expansion
is a FOURTH tool_specs() read site, so a default-config Session's child
gets 17 engine names and zero of the seven board verbs, while a
restrictive parent that names a host verb passes it down.

Co-Authored-By: Fulcrum <noreply@archimedes.dev>

### `8d5da2b51f6805d4772c9394200f94a5d67e5bdf` — fix: correct the rpm files-map direction, the permissions doc, and the TS note union

Review findings on the wave-1 merge:
- tauri.conf.json: bundle.linux.rpm.files is keyed by IN-PACKAGE DESTINATION and
  valued by on-disk SOURCE (tauri-bundler rpm.rs:215 destructures
  (rpm_path, src_path)); the shipped pair was reversed, which fails the rpm
  release build and no local gate or CI step can see. ADR 0085 said the reverse.
- permissions-model.md: the durable page still claimed path-tool pattern maps
  are un-announced, which #124 just made false.
- types.ts/AgentsDialog: AgentUnsupportedReason missed pathPatternRules.
- tool_specs.rs: drop the internal issue reference from model-facing prompt text.

### `77fb1bea0a2cf8ab9ca5be37a7c631caf832fdbc` — feat(worker): the Worker process — protocol + run_worker + crash logging (ADR 0025)

note: this object has an EMPTY body, subject only, which is why no quote is possible for it

### `6b8b613d73d1e0d2ff3bfaec49262ecd38ec6567` — fix: the set of announced pauses, so one alert per pause holds for every pause

note: this object has an EMPTY body, subject only, which is why no quote is possible for it

### `cc475d5a2d053e2cdb305afc5ddc34944586dbf0` — fix: the Dracula sidebar shares the window chrome's plane, not a recessed one

note: this object has an EMPTY body, subject only, which is why no quote is possible for it

### `82662b1e92eb4269d4fc226864fa757f791de23e` — test: make the palette's stated invariants actually falsifiable

note: this object has an EMPTY body, subject only, which is why no quote is possible for it

### `c43b75273587f352ab13208d924fbc723b7ece50` — docs: stage the backlog-79-122-124-28 follow-ups before ship

note: this object has an EMPTY body, subject only, which is why no quote is possible for it

### `bf952ce5c489f12dbbdb21485de2a6750119e68e` — docs: the Supervisor is a role — durable sessions, Hosts, and copy-never-delete migration

Held by the local branch `refs/heads/docs/durable-sessions-decisions` — the only
one of the 19 with a ref. That makes it safe from gc today and lost the moment
someone deletes that stale branch, so it is salvaged here for the same reason as
the other 18, not because it is in immediate danger.

ADRs 0092 and 0093 plus the CONTEXT.md terms they depend on, from the design
conversation about a Settings toggle for running fulcrum locally.

0092 makes Supervisor a ROLE a Host fills rather than an identity with the
Client process, which is what lets a Session outlive the desktop. It scopes
'sole SQLite writer' per database and records that ADR 0022's 'never an
external agent process' rule is about the harness count, not the supervisor.
0093 decides migration is an idempotent copy that never deletes -- the
deliberate inversion of ADR 0022, whose migration deleted rows and could not
be undone -- and that spaces.trusted merges NARROWER, because taking 'trusted'
on conflict silently widens what tools may do without a prompt.

CONTEXT.md: adds Host and Durable session, amends Supervisor, and locks
'Detached session' to its existing sidebar meaning so the two new senses
(unwatched, orphan-safe spawn) cannot overload a word that already has a
Settings surface named after it.

This amends the T1-T15 program (fulcrum-harness spec 4/6) rather than forking
it; the loop's status file carries the details, including that Wave 9 (T9)
already shipped in the fulcrum repo as PR #2 and must not be re-implemented.

## Corrections recorded 2026-12-01 (this branch's own grounding, not the report's `4fa1a9f3` pass)

Six of the eight items below are corrections; items 7 and 8 are re-measurements that confirm the report. They
are recorded here rather than edited in place, so the report stays a faithful record of what its own run
measured.

1. **`371e6dc5` and `47432a38` DO carry PR numbers.** Their subjects end `…duplicate number (#80)` and
   `…3 of them false) (#137)`. Only `c02ae689`, `ffd79a9b`, `c9f91f2d` carry none.
2. **`2562452`'s "exact revert expression `remainder.slice(0, remainder.lastIndexOf("/") + 1)`" is not
   object-only** — that exact expression is live tracked code at `src/lib/skills.ts:502`, as the *surviving*
   derivation. The revert's expression is the same string; nothing is at risk here.
3. **`86afd0d`'s "the whole 119-test file loads zero tests" is not object-only** — durable at
   `src/components/ChatStreamDirectoryCompletion.test.tsx:1608`.
4. **`73d667fd`'s census equation `120 = 89 structural + 25 descriptors + 6 ramp` is not object-only** — it
   appears four times in tracked prose, once as a test title
   (`src/lib/paletteCompleteness.test.ts:1039`), and at `docs/decisions/0027-…:189`,
   `docs/decisions/0096-…:57`, `docs/features/palettes.md:95`.
5. **"Three of the eight citation-bearing files are baselined" is wrong twice over**: there are twelve
   citation-bearing files in `src/`, and **four** of the 17 are ledgered — the test ledger also holds
   `src-tauri/tests/ipc.rs` 1487. And there are **seven** `scripts/*.test.sh` harnesses, not eight.
6. **`c02ae689` does not carry `86afd0d`'s content.** Its stat touches `ChatStream.test.tsx` and
   `skills.test.ts` and no `ChatStreamDirectoryCompletion.test.tsx`, and its body has no `fuzzyMatch` /
   `substring` / `subsequence` text. The file holding 3 of the 4 `560f610` sites and the picker's-two-filters
   group arrived in `dd7ed4fb … (#135) (#142)`. A sweep that re-points all three hashes at `c02ae689` cites
   the wrong landing.
7. The `permission_gate_db.rs` citation was **re-checked and the original `:8` stands** — the sentence wraps
   `:6-8` and the hash token itself is on `:8`. Listed here because it was re-measured, not because it moved.
8. `src-tauri/src/fake_worker.rs` is now `src-tauri/src/bin/fake_worker.rs`.
