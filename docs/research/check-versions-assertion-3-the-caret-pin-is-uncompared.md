---
status: current
last-verified: 2026-12-16
verified-by: local measurement — 4 research angles + 11 independent re-measurements at `d0d621e`, incl. cargo/semver empirical probe
task: tsk_86888ca4-e384-4682-ab45-84a071e46673
---

# `check-versions.sh` assertion 3: the caret gap, and why "compare on `major.minor`" is the wrong fix

## Executive Summary

The card is right about the gap and it reproduces exactly. Assertion 3 of
`scripts/check-versions.sh` judges **only exact `=` pins**; every other requirement form is
rewritten to `*` by `pin_of` and then skipped by a bare `continue`. Measured at `d0d621e`:
`^0.13.0` and `^0.13.12` against a lock resolving `0.12.12` — different **major** *and*
different **minor** — both print `versions match` and exit 0.

The card's two candidate fixes are the interesting part, and the answer is neither as
stated:

1. **Option 1 (`major.minor`) is strictly weaker than cargo itself.** Measured against the
   `semver` crate at 1.0.28: for a `0.x` version, `^0.12.13` means `>=0.12.13, <0.13.0` — it
   pins the **patch floor** as well as the minor. A `major.minor` comparison would accept
   `0.12.0` against a `^0.12.13` requirement, which cargo refuses. It is a *lenient invention*,
   not cargo's rule, and it is lenient in exactly the direction that matters here.
2. **Option 2 (refuse non-`=`) is right in verdict, but the literal implementation misdiagnoses.**
   If `pin_of` still normalises the caret to `*`, the refusal reads `requires "*" but only an
   exact pin is comparable` — an operator is told an unknown form was requested when a caret was.
   The refusal must see the real form, which means `pin_of` has to change too.

Three findings the card did not have, all measured:

- **Fixture 11h asserts a state cargo can never produce.** Its comment says `^` is applied to
  *one* pin; its `sed` rewrites **all six**. More importantly, `^0.12.13` over a lock at
  `0.12.12` is unsatisfiable — the floor is not met — so 11h is green on a tree that cannot
  exist, and its exit-0 assertion has no real-world referent.
- **`==0.12.12` (legal cargo exact syntax) produces a FALSE REFUSAL on a healthy tree.**
  Measured exit 1 with the manifest and lock agreeing.
- **The false sentence at `scripts/check-versions.sh:648-650` survived the pass written to
  remove it.** It is the same defect class the file's own header warns about, one paragraph
  above its own correction.

The gap is **latent, not active**: all six pins are `=0.12.12` and all six are compared exactly
today. And **no ADR sanctions it** — the only record is a scope note inside two shell scripts.
So the shape of the fix is open.

---

## Findings

### Q1. Does the gap reproduce? Yes — every claim in the card, measured

Fixture: three app files at `1.2.3`, a lock resolving all six harness crates at `0.12.12`, and
**one** pin of six varied. Command: `bash scripts/check-versions.sh <fixture>`.

| manifest requirement on `…-core` | exit | compared? |
|---|---|---|
| `=0.12.12` | 0 | yes — agreed |
| `=0.12.13` | **1** | yes — refused (11g's shape) |
| `^0.12.13` | 0 | **no** |
| `^0.13.0` | 0 | **no** — different major *and* minor |
| `^0.13.12` | 0 | **no** |
| `~1.2` | 0 | **no** |
| `>=1.0, <2.0` | 0 | **no** |
| `0.12.13` (bare) | 0 | yes, on `major.minor` — agreed |
| `0.13` (bare) | **1** | yes, on `major.minor` — refused |
| `==0.12.12` | **1** | **yes — and WRONG, see Q5** |

The mechanism, as written in the code and not inferred: `pin_of`'s last two tests are
`if (req ~ /^=/) return req` / `if (req !~ /^[0-9]/) return "*"`
(`scripts/check-versions.sh:376-378`). A `^` is not a digit, so it becomes `*`; assertion 3's
`*` arm is `continue` (`:677-694`, the `continue` at `:693`).

**The `else` branch is live, and only for bare requirements.** `0.12.13` and `0.13` above prove
it — the `major.minor` comparison is reachable, just not by a shape cargo writes for a caret.

### Q2. Cargo's own semantics decide the fix — and they argue against Option 1

Measured by compiling against `semver` 1.0.28 and calling `VersionReq::matches` (offline,
`cargo run --offline`), corroborated by the Cargo Book's *Version requirement syntax*:

```
requirement            0.12.12 0.12.13  0.13.0  0.13.12  1.0.0
=0.12.12                 YES      no      no      no      no
0.12.12                  YES     YES      no      no      no
^0.12.12                 YES     YES      no      no      no
^0.12.13                  no     YES      no      no      no
~0.12.12                 YES     YES      no      no      no
>=0.12.12, <0.13.0       YES     YES      no      no      no

^0.12.12 admits 0.12.99 = true      ^0.12.12 admits 0.11.0 = false
^0.12.12 admits 0.13.0  = false     ^1.2.3  admits 2.0.0 = false
```

Sources: Cargo Book, *Specifying Dependencies* → *Version requirement syntax*
(<https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#version-requirement-syntax>),
which gives `0.2.3 := >=0.2.3, <0.3.0` explicitly; plus the run above.

**Read that table as the decision it is.** Only `=` admits exactly one version. For a `0.x`
version a caret admits a range whose **lower bound is the patch you wrote**. So:

- A `major.minor` comparison would accept `0.12.0` against `^0.12.13`. Cargo refuses it.
- Option 1 is therefore **not** "what the comment claimed" — it is looser than cargo on the one
  axis the manifest's exact pins exist to control.
- `^0.12.13` over a lock at `0.12.12` is **unsatisfiable**, which is the basis of Q3.

### Q3. Fixture 11h asserts a state cargo cannot produce — and misdescribes itself

`scripts/check-versions.test.sh:452-460`. Two separate defects, both measured:

**(a) The comment and the code disagree.** The comment at `:454-455` says:

> `^` rather than `=` on **one pin only**, so the family still agrees on 0.12 …

Its `sed` is `s/"=0\.12\.12"/"^0.12.13"/` with no address, so it rewrites **all six** pins.
Counted: `pins changed: 6 of 6 (comment claims ONE)`.

**(b) The shape is unsatisfiable.** `^0.12.13` requires `>=0.12.13`; the lock resolves
`0.12.12`. Cargo cannot resolve that manifest, so 11h's exit-0 assertion describes a tree that
cannot exist. Its greenness is an artefact of nothing being compared — which its own comment at
`:434-443` already half-concedes ("11h is green because the caret pin is UNCOMPARABLE, not
because a lenient rule agreed with it"), but the unsatisfiability is one step further and is not
recorded anywhere.

**Consequence for the plan:** 11h cannot be "kept as the control" under any correct fix, because
there is no correct reading of what it controls. It must be **rebuilt** on a satisfiable shape —
`^0.12.12` against a lock at `0.12.12` (satisfiable, agrees) — and paired with a
**red-then-green** fixture: `^0.13.0` against a lock at `0.12.12`, asserting exit 1, which is
exit 0 today and so is the mutation-sensitive proof the caret path now works.

### Q4. Blast radius on the suite, measured

Method: copy `scripts/check-versions.sh` **and** `check-versions.test.sh` into a temp dir plus
the five files the guard reads (the test resolves the script under test as a *sibling* —
`check-versions.test.sh:14-16`, verified by planting a stub), then patch the copy. Baseline
reproduces the in-tree result exactly (54 assertions, 0 failures), which is the fidelity check.

| variant | exit | ok | FAIL | what reddens |
|---|---|---|---|---|
| baseline (`d0d621e`) | 0 | 54 | 0 | — |
| Option 1 — caret vs `major.minor` | 0 | 54 | 0 | **nothing** (but see Q2: it is the wrong rule) |
| Option 2 — refuse non-`=`, `pin_of` untouched | 1 | 52 | 2 | both 11h assertions; message says `requires "*"` |
| Option 2b — refuse non-`=`, `pin_of` passes the form | 1 | 52 | 2 | both 11h assertions; message names `^0.12.13` |
| Option C — cargo's own rule per operator | 1 | 51 | 3 | 11g's message + both 11h |

**Option 1 reddening nothing is the trap, not the reassurance.** It passes 54/0 *because* it is
too lenient to refuse anything 11h plants. A fix whose proof is "the suite stayed green" has
proved nothing about the gap — this is the AGENTS.md rule (*"a pin that passes on the broken thing
is worse than no pin"*) in its other direction.

Also measured, and a live footgun: an implementation of Option 1 that did not pre-declare its
`local` variables died with `cwr: unbound variable` under `set -euo pipefail` and reddened 11h
for a reason that **looks like a semantic verdict in CI logs**.

### Q5. Two defects the `*` collapse hides

**`==0.12.12` false-refuses a healthy tree.** `==` is legal cargo exact syntax. `pin_of` matches
`/^=/` and returns `==0.12.12`; assertion 3 strips exactly one `=` (`:733`) and compares
`=0.12.12` to `0.12.12` → mismatch → exit 1. Measured above. Any fix that reworks the operator
handling should handle `==` in the same edit or the false refusal survives it.

**`pin_of` takes the *first* quoted string on the line** (`:374`), which is the value only when
the key is unquoted. Measured:

| manifest form | `pin_of` returns |
|---|---|
| `…-core = "=0.12.12"` | `=0.12.12` ✓ |
| `"archimedes-codes-harness-x" = "=1.0"` (quoted key) | `*` — **it returned the KEY** |
| `… = { version = "1.0.0", features = [] }` | `1.0.0` ✓ |
| `… = { features = ["png"], version = "1.0.0" }` | `*` — order-sensitive |

On this tree none of those shapes exist (the six pins are the only harness requirements), so this
is future-risk, not a live bug. It matters because a caret rule layered on top inherits it.

### Q6. What the exact pins are *for* — and one citation that no longer resolves

`src-tauri/Cargo.toml:112-124` states the reason: the six sub-crates depend on each other by
`version` + `path`, so an exact requirement is a superset of the transitive caret and resolution
yields one version of each. It then self-identifies the load-bearing clause:

> `⚠ That last clause is INFERENCE FROM THE GRAPH, not a measurement`

Two measured problems with it as a *justification for refusing carets*:

- Its evidence citation is `crates/archimedes-codes-harness-worker/Cargo.toml:16-20`
  (`src-tauri/Cargo.toml:115`). **That path does not exist** — `crates/` was deleted by `350035d`
  (`git log --diff-filter=D` confirms). The claim is unverifiable from this repo.
- `Cargo.lock` records **no requirement text** for a registry package's dependencies. Measured:
  the harness packages list each other as bare names (`"archimedes-codes-harness-core",`) with no
  version and no operator. So the lock cannot corroborate the transitive-caret reasoning at all.

The invariant itself holds observably (6 blocks, one version each, all registry-sourced) — but the
*argument* for exact pins rests on an inference whose evidence is gone. That is worth knowing
before a refusal message leans on it as the reason.

### Q7. Nothing else blocks the fix

- **No decision record.** `grep -rn 'GAP, RECORDED' --include='*.md' .` → zero. `docs/decisions/`
  has three `check-versions` hits, none about pins; zero mention of a caret *requirement* anywhere
  in the ADR archive. The only record is a scope note inside the two scripts
  (`check-versions.sh:358-359`, `check-versions.test.sh:450-451`) — one commit's scope, not a
  standing acceptance. **No ADR is violated either way.**
- **The gap is latent.** All six pins are `=0.12.12` (`src-tauri/Cargo.toml:158-163`) and all six
  are compared exactly. Closing the gap changes no verdict on this tree.
- **CI wiring.** `ci.yml:598` runs the test suite; `ci.yml:717` runs the live check;
  `release.yml:69` runs it with `--tag`. All three in the ubuntu-only `scripts` job.
- **AGENTS.md:275 is false.** It claims *"every one of them runs `--self-test` before the live
  check in CI"*. Measured: `check-versions.sh --self-test` → `error: unknown argument`, exit 1.
  Four of eleven guards lack the flag entirely — `check-versions.sh` is the first one named in
  the AGENTS.md table. The suite proves the guard can fail by planting regressions instead, which
  is defensible but is not what AGENTS.md describes.

---

## Recommendation

**Refuse a non-`=` requirement on the engine family — with `pin_of` changed so the refusal names
the real form.** That is Option 2b, and the measurements point at it for three reasons:

1. Cargo's own semantics make `major.minor` the wrong granularity (Q2), so Option 1 would be
   inventing a rule looser than the tool it guards.
2. The manifest's stated convention is exact pins, and the guard's job is to make that
   convention load-bearing rather than aspirational.
3. It has zero blast radius on the real tree (Q7) — it cannot redden today's build.

The refusal message must carry the reason, which the card correctly insists on. Two constraints
from the measurements: it must **name the requirement as written** (not `*` — Q4), and it should
**not** lean on the transitive-caret argument as its stated reason, because that argument's
evidence citation is dead and its conclusion self-labelled as inference (Q6). The durable reason
is the one AGENTS.md already gives: the six pins are exact so resolution yields exactly one
version of each crate, and a caret is the shape that silently stops being checked.

Four things the plan must carry, each measured above:

- **Rebuild 11h**, don't keep it (Q3) — satisfiable shape, plus a red-then-green `^0.13.0` fixture.
- **Handle `==`** in the same edit or the false refusal survives (Q5).
- **Give the new fixture baseline SHAs**, per the standard `check-versions.test.sh:558-597` sets.
  Note the honest framing: a caret fixture is **sensitive to a fix that does not exist yet**
  (red on HEAD), which is a TDD-first claim, not a revert-sensitivity claim — the table must say so.
- **Delete `scripts/check-versions.sh:648-650`**, the surviving false sentence (Q7/Executive).

---

## Evidence

| Claim | Source |
|---|---|
| `pin_of` collapses every caret to `*` | `scripts/check-versions.sh:372-379`, read at HEAD |
| assertion 3's `*` arm is a bare `continue` | `scripts/check-versions.sh:677-694` |
| the false sentence survived the accuracy pass | `scripts/check-versions.sh:648-650`, verified present at `d0d621e` |
| caret forms all exit 0; `=0.12.13` and `==0.12.12` exit 1 | fixture runs above, this report |
| cargo's `^0.x.y` = `>=x.y.z, <x.(y+1).0` | `semver` 1.0.28 `VersionReq::matches`, run offline + Cargo Book |
| 11h rewrites six pins, claims one | `scripts/check-versions.test.sh:454-456`, counted |
| `31916a5`'s `pin_of` stripped the `=` | `git show 31916a5:scripts/check-versions.sh` → `return substr(req, 2)` |
| the exact-pin justification's citation is dead | `src-tauri/Cargo.toml:115`; `crates/` deleted by `350035d` |
| the lock carries no requirement text | `Cargo.lock` harness blocks — bare names, no version |
| AGENTS.md's `--self-test` claim is false | `AGENTS.md:275`; 4 of 11 guards lack the flag |
| no ADR sanctions the gap | `grep -rn 'GAP, RECORDED' --include='*.md'` → 0 |

**Credibility:** the cargo-semantics claims are the strongest — measured by executing the `semver`
crate, corroborated by the official Cargo Book. The guard-behaviour claims are all reproducible by
running the fixture table above. Angle 1's report that `\"?` inside a single-quoted awk word
truncates the shell word (`check-versions.sh:288-291`, `:363-367`) **did not reproduce** under
bash 5.x + gawk 5.4.1 — `\"` passes through verbatim, and the observable failure is a gawk
`warning: regexp escape sequence` on stderr. The *verdict* those comments reach (use the
bracket-expression form) is correct and should stand; the *reason* is unverified. Recorded per the
file's own header instruction rather than repeated.

## Unresolved Contradictions

None between sources. One internal contradiction inside the repo, resolved above: the comment at
`check-versions.test.sh:454` says one pin, the `sed` on the next line changes six.

## Gaps

- **Not measured: `mawk` / BSD awk portability.** `mawk` is absent from this box and CI only ever
  runs the script on ubuntu, so a gawk-only feature in a new `pin_of` rule would pass CI and could
  break a developer's machine. Any new awk must stay inside the subset the file already uses.
- **Not measured: whether `release.yml:69` is a required check.** Command and line confirmed, the
  ruleset wiring is not.
- **The dead citation at `src-tauri/Cargo.toml:115`** is a separate small defect, filed nowhere.
- **AGENTS.md:275's false `--self-test` claim** is a separate defect, filed nowhere.
- **`check-versions.test.sh:587` labels `a5f8309` "(this tree)"** — HEAD is `d0d621e`, and
  `a5f8309` is not an ancestor of it. The counts still hold (54 ok) but the label is stale.

**Next step:** plan the fix from this report — start with the refusal shape (Q2/Q4 → Option 2b),
then the 11h rebuild and the `==` case (Q3/Q5). The three sibling defects above are small enough
to fold into the same PR or file as backlog cards.