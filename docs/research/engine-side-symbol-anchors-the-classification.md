---
status: current
last-verified: 2026-12-03
verified-by: >-
  One session, at the worktree
  /home/daniel/Coding/Fulcrum/archimedes-adr-symbol-anchors on branch
  feature/adr-symbol-anchor-sweep, HEAD 11109433ab61718bc505287d728e34a46b55bb12,
  against the pinned crate fulcrum-harness 0.12.1 read from src-tauri/Cargo.toml and
  the repo-root Cargo.lock and resolved to the single registry directory named by
  that pin. Every figure below was re-measured here by running the instrument in the
  section beneath it; no figure is carried from the plan, the task text, or an
  earlier rev. The six instrument proofs, the seven-token cross-check, the
  blind-spot scopes and the exempt-corpus exposure were all executed, not asserted.
  No web research.
  SECOND PASS (Task 6, the corpus close): §9 and §10 were measured with the same instrument at HEAD
  75d62aea7b6fb4d31a795cb731a781639ab36095 on the same branch and worktree — Task 1's instrument commit plus
  all four wave-2 fix commits — with the pin re-read there as the same fulcrum-harness 0.12.1. §1-§8 are Task
  1's pass at 11109433 and are NOT restated or adjusted by the second pass; §9 carries the pre/post pair so the
  two revs are never silently mixed. Two figures in §9 are taken a few commits later than 75d62aea, after this
  task's own AGENTS.md edits, and §9 says which ones.
task: tsk_45c753f4-aea0-4f49-9727-289ff8fc7b5e
---

# Engine-side symbol anchors in durable docs, classified: 2,633 anchors read, 652 of them point into the crate, and 139 of those are desktop-shaped defects

**The settled question.** ADR 0125 §2 ranks *the file + symbol + test name* first because "it is a
pointer into the tree the reader already has". The engine extraction broke that premise silently: the
pinned `fulcrum-harness` crate owns much of what used to live under `src-tauri/src/agent/`, so a durable
doc that cites `agent/harness/loop.rs` sends a reader to a file that is **not in this repository**. A dead
commit hash is visibly dead. A plausible-looking symbol reads as trustworthy, and nothing in the
validation bar reads `docs/` — no test and no CI step can catch it. The question this file settles is
therefore not "how many anchors are wrong" but **which anchors can a reader actually open**, and that is a
question two roots have to answer: this checkout, and the pinned crate.

**The answer, in one line each.** Of **2,633** path anchors read across the durable corpus, **652** name a
file that lives in the crate rather than here, and **139** of those 652 are spelled as a *desktop* path a
reader would try to open in this checkout and could not. Those 139, in 41 files, are the defect population.
The remaining 513 engine-side anchors are spelled as crate-relative references a reader can follow, or they
sit in a file whose basename exists in both trees and the classifier declines to guess — see
*The `BOTH` class* and *Known limitations*.

**Where this file stands now.** Every figure in §1–§8 is the **pre-fix baseline** Tasks 2–5 were handed, and it
is left exactly as those four tasks saw it. **§9 is the close of the sweep** — the same instrument at the post-
merge HEAD, the pre/post pair, the surviving sites with their reasons, and the residual stated both ways. §10
adds the three limitations the closing pass found by measuring. A reader who wants the current state reads §9
first and comes back to §3 for the baseline it is compared against.

**Authority read before classifying.** `docs/decisions/0125-*.md` in full — §2's four ranks, §3's
quote-then-strip rule and its corollary *"if you cannot quote the evidence, the sentence must lose the claim
too"*, §4's refusal of a CI guard with its revisit condition, §5's three instrument warnings, §7's warning
that *"a percentage quoted outside the directory pair that produced it is a number whose scope has been
silently widened"*, and its `## Amendment (2026-12-02)` with the 35-coordinate exemption this file's second
exception is modelled on. `docs/reviews/2026-10-04-codebase-improvement.md` line 3 as amended — the verified
**moved / mixed / still-present** split, which is the only prose in the repo that states where each engine
file went; it covers **that report's files only** and was not treated as a general map.
`docs/research/off-main-hash-citations-in-docs-the-classification.md` — PR #241's per-directory treatment,
its coordinate-exemption argument and its in-place-edit precedent, which this file's exemption list and the
ADR amendment's carve-out both follow.

---

## 1. The instrument, and the six proofs

The instrument answers one question per backticked source-path anchor: does it resolve **here**, in the
**pinned crate**, in **both**, or in **neither**? It is read-only, it writes no repo file, and it lives
**outside the repository** at `/home/daniel/.cache/agent-plans/adr-symbol-anchor-sweep/anchors.sh` — it is a
measuring device, not a deliverable, and it is deliberately not committed. Invoke it from the worktree root:

```sh
cd /home/daniel/Coding/Fulcrum/archimedes-adr-symbol-anchors \
  && bash /home/daniel/.cache/agent-plans/adr-symbol-anchor-sweep/anchors.sh [paths…]
```

Five defects were found by reviewers and fixed in that file. The six proofs below were **run**, at HEAD
`11109433`, and their output is what is recorded here — not a claim that they would pass.

| # | Proof | Result |
|---|---|---|
| 1 | **Determinism** — 6 runs over the default corpus | **PASS.** All six outputs `diff`-identical, not merely equal on the headline numbers. One engine-side value across the six runs: **652**. One gate total: **139**. |
| 2 | **Repo correctness, measured on the number** — a sentinel anchor moves the counters by exactly one | **PASS.** A scratch file `docs/agents/task1-sentinel-scratch.md` holding exactly one anchor, `` `agent/harness/loop.rs` ``: `anchors read` **2,633 → 2,634** (+1), gate **139 → 140** (+1), engine-side **652 → 653** (+1), and the scratch file appears in the gate listing with a count of 1. The report's `toplevel=` line named this worktree. The scratch file was deleted and a seventh run was byte-identical to run 1. |
| 3 | **Refusal** — a subdirectory is a different tree | **PASS.** Run from `docs/decisions/`: **exit 1**, `error: PWD (…) is not the worktree toplevel (…)`, plus the line *"measuring a different tree than you are editing makes every number here worthless"*. |
| 4 | **Per-file invocation** — the shape a fixer uses | **PASS.** `docs/decisions/0030-file-access-policy.md` alone: `anchors read` **21**, gate **5**, engine-side 19, class split 11 `CRATE` / 8 `CRATE_BASENAME` / 1 `DESKTOP` / 1 `BOTH`. A single-file operand reads non-zero anchors, which is what `-H` buys. |
| 5 | **Zero-anchor refusal** — a blind instrument is not a clean corpus | **PASS.** A file with backticked content but no source-path anchor (a directory token, a token containing a space, a glob): **exit 1**, `error: the walk read ZERO anchors. That is a blind instrument, not a clean corpus`. |
| 6 | **Cross-check against verified prose** — file tokens only | **PASS**, all seven. See the table below. |

**Proof 6, the seven file tokens.** Each token was written alone into a scratch file and measured, so the
class block named exactly one class per run. The classes come from
`docs/reviews/2026-10-04-codebase-improvement.md`'s amended caveat, and the filesystem facts were read
directly from the pinned crate before the instrument was consulted, so a disagreement would have been the
instrument's error and not the prose's.

| Token | Expected | Instrument said | Gate |
|---|---|---|---|
| `agent/harness/store.rs` | `BOTH` — desktop keeps it | `BOTH` | 0 |
| `agent/harness/mod.rs` | `BOTH` — the re-export shell stays | `BOTH` | 0 |
| `agent/session/mod.rs` | `BOTH` — never left | `BOTH` | 0 |
| `agent/harness/loop.rs` | crate-side, `DESKTOP-SHAPED` | `CRATE_BASENAME` | **1** |
| `agent/subagent.rs` | crate-side, `DESKTOP-SHAPED` | `CRATE_BASENAME` | **1** |
| `agent/permission.rs` | crate-side, `DESKTOP-SHAPED` | `CRATE_BASENAME` | **1** |
| `agent/worker/manager.rs` | crate-side, `DESKTOP-SHAPED` | `CRATE_BASENAME` | **1** |

**No directory token was asserted.** The extractor requires a trailing `.rs` / `.ts` / `.tsx`, so
`harness/provider/`, `interactive/` and `worker/manager/` — all three named in the caveat as the crate-side
re-homing targets — are **not classified at all**. That is limitation (b) below, not a bug to be hunted.

**A seventh, supplementary proof: the end-anchored suffix strip is load-bearing.** Defect 5 was that the
suffix strip was `${tok%%:*}`, which truncates a **rev-prefixed** path at its *first* colon. Reintroducing
that one expression in a throwaway copy of the script (the canonical file untouched) moves engine-side
**652 → 649**, gate **139 → 138**, and `NOWHERE` **222 → 225** — exactly the three tokens the header records,
all of them the single `origin/main:`-prefixed anchor in `docs/agents/flake-registry.md`, which the broken
strip collapses to `origin/main`, matches against neither tree, and files as Tier C `NOWHERE` instead of the
gate site it is.

**How the blind-spot figures in §6 were measured without touching the instrument.** Four throwaway variants
were written to `/tmp` and the canonical script was never edited. Variants A, C and D changed only the
report stage — A copied the classification rows to a path given by `$DUMP`, C added a column recording
whether the token resolves at its **full** path under the crate root, D added one recording the desktop
resolution mode (`exact` / `basename`) — and each was **verified semantically identical** by diffing its
report against the canonical run before any number was taken from it. Variant B deleted the desktop
basename fallback. Variant E reintroduced defect 5. Every figure attributed to a variant in this file was
cross-checked against the canonical run's own totals (the class block sums to `anchors read`, 2,633).

### The instrument, verbatim

**A note on the block below: it is code, not prose.** It is reproduced here verbatim as the durable copy and
the source of truth for every figure in this file — but it is a shell program, and its comments and rule
branches quote real path tokens (`agent/harness/loop.rs` in the header, `src/agent/worker/manager.rs`,
`src/provider_types.rs`, `fulcrum:src/harness/loop.rs`, the `origin/main:` transport path) because those
strings *are* the logic being pinned down. Any run that includes `docs/research/` therefore reads a handful of
extra anchors out of this block — measured at **7 read, 4 of them desktop-shaped**, including one dead path in
the header's own comment — and **those anchors are excluded** under *Out-of-scope*'s `docs/reviews/` +
`docs/research/` exclusion, on the same ground as the dated artefacts there. To re-run it, copy from
`/home/daniel/.cache/agent-plans/adr-symbol-anchor-sweep/anchors.sh` rather than de-fencing this page: the
canonical file is the one the six proofs above were run against, and its SHA-256 at the time this block was
pasted is `824c026242b4edd72a45d4586bedd9557481d24a9463c2fc6514776d7e139993`.

---

```bash
#!/usr/bin/env bash
# Durable-doc PATH-ANCHOR resolution instrument. READ-ONLY: writes no repo file.
# Answers one question per backticked source-path anchor: does it resolve in this
# checkout, in the PINNED fulcrum-harness crate, in both, or in neither?
#
# Why two roots: the engine extraction was PARTIAL, so a desktop-shaped path can be
# dead while a sibling in the same directory is live (agent/harness/loop.rs moved to
# the crate; agent/harness/store.rs never left). One root prints ~200 false positives.
#
# Why the version is read and never globbed: the registry holds many superseded
# versions, so `fulcrum-harness-*/` silently counts a version this build does not
# compile.
#
# FOUR DEFECTS THIS SCRIPT FIXED AFTER A REVIEWER MEASURED THEM. Do not reintroduce:
#  1. It used to `cd` to a HARD-CODED repo path, so a child running it from its own
#     worktree measured `main` instead of its edits. Now it resolves the toplevel from
#     $PWD and REFUSES if that is not where the caller started.
#  2. It used `printf '%s\n' "$INDEX" | grep -q …` under `set -o pipefail`. `grep -q`
#     exits at the first match and SIGPIPEs printf; pipefail then returns 141 and the
#     test reads FALSE even when the line matched. Measured: 51 matched / 149 missed in
#     200 iterations of the identical construct — the same class scripts/check-file-size.sh
#     documents at :525-533. Now every lookup greps a FILE, never a pipe from printf.
#  3. `grep -rno` prints no filename prefix for a single file operand, so a per-file
#     invocation read ZERO anchors and reported the corpus clean. Now -H is explicit.
#  4. `CRATE="$(ls -d …)"` CLOBBERED a caller-exported `CRATE` to empty when the pin's
#     artefact was not in the registry, so the escape hatch this script's own error
#     message prints (`export CRATE=/path/to/fulcrum-harness-<pin>/src`) could never
#     work — the reader set it, the script discarded it, and the same refusal printed
#     twice. Measured: exported CRATE + an unfetched pin -> empty; `${CRATE:-$(…)}`
#     -> honoured. A pin bump with the artefact not yet fetched is the normal trigger.
#     Verified the refusal still fires with NO CRATE supplied (exit 1), so the fix
#     cannot turn a blind run green.
#
# This list is NOT exhaustive: a fifth fix (an end-anchored line-suffix strip, where
# `${tok%%:*}` silently truncated a REV-PREFIXED path at its first colon) is documented
# inline at the classify loop, beside the code it protects.
#
# Usage: bash anchors.sh [doc-dir-or-file ...]      # default: the durable corpus
set -uo pipefail

TOP="$(git rev-parse --show-toplevel 2>/dev/null || true)"
if [ -z "$TOP" ]; then echo "error: not inside a git worktree (PWD=$PWD)." >&2; exit 1; fi
if [ "$(pwd -P)" != "$(cd "$TOP" && pwd -P)" ]; then
  echo "error: PWD ($(pwd -P)) is not the worktree toplevel ($TOP)." >&2
  echo "       cd to the worktree root first — measuring a different tree than you" >&2
  echo "       are editing makes every number here worthless." >&2
  exit 1
fi
cd "$TOP" || exit 1

DOCSET=("$@")
if [ ${#DOCSET[@]} -eq 0 ]; then
  DOCSET=(docs/decisions docs/features docs/agents AGENTS.md CONTEXT.md README.md)
fi

PIN="$(awk -F'"' '/^fulcrum-harness = /{print $2; exit}' src-tauri/Cargo.toml)"
# `${CRATE:-…}` and NOT a bare assignment: the error below tells the reader to
# `export CRATE=…` when the pin's artefact is not fetched, and a bare assignment
# CLOBBERS that export to empty before this test runs, so the documented escape
# hatch could never work and the reader would see the same refusal twice. A bare
# `CRATE=` here is the bug; `${CRATE:-…}` honours a caller-supplied path and falls
# back to the pin lookup. (`${VAR:-…}` is also `-u`-safe, which this script sets.)
CRATE="${CRATE:-$(ls -d "$HOME"/.cargo/registry/src/*/fulcrum-harness-"${PIN}"/src 2>/dev/null | head -1)}"
if [ -z "$CRATE" ] || [ ! -d "$CRATE" ]; then
  echo "error: pinned crate src not found (pin reads '$PIN')." >&2
  echo "       Run \`cargo fetch\`, or export CRATE=/path/to/fulcrum-harness-<pin>/src" >&2
  exit 1
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
RAW="$WORK/raw"; OUT="$WORK/out"; IDX_D="$WORK/idx_desktop"; IDX_C="$WORK/idx_crate"

# Indexes built ONCE, grepped as FILES (never through a pipe from printf — see above).
find "$TOP/src-tauri/src" "$TOP/src" "$TOP/src-tauri/tests" -type f \
  \( -name '*.rs' -o -name '*.ts' -o -name '*.tsx' \) 2>/dev/null | sed "s#^$TOP/##" | sort > "$IDX_D"
find "$CRATE" -type f -name '*.rs' 2>/dev/null | sed "s#^$CRATE/##" | sort > "$IDX_C"

# --- extract candidates -------------------------------------------------------
# Backticked, names a .rs/.ts/.tsx, optional :NN / :NN-NN suffix, no shell/glob/brace
# noise. The line-suffixed class is a SEPARATE population: matching only
# `\.(rs|ts|tsx)`$`` drops every `path.rs:96-98` anchor, which is where the drifted
# line numbers live. -H is mandatory (see header note 3).
grep -rnoHE '`[^`]+`' "${DOCSET[@]}" 2>/dev/null \
  | sed -E 's/^([^:]+):([0-9]+):`(.*)`$/\1\t\2\t\3/' \
  | grep -E $'\t[^\t]*\.(rs|ts|tsx)(:[0-9][0-9-]*)?$' \
  | grep -v ' ' \
  | grep -v '['"'"'()<>|*%{}$]' > "$RAW"

if [ ! -s "$RAW" ]; then
  echo "error: the walk read ZERO anchors. That is a blind instrument, not a clean" >&2
  echo "       corpus — check the paths you passed and your CWD before believing it." >&2
  exit 1
fi

# --- classify -----------------------------------------------------------------
while IFS=$'\t' read -r file line tok; do
  # Strip ONLY a trailing `:NN` / `:NN-NN` line suffix. The obvious `${tok%%:*}` is
  # WRONG here: it also truncates a REV-PREFIXED path at its first colon, so
  # `origin/main:src-tauri/src/agent/harness/provider/transport.rs` collapses to
  # `origin/main`, matches neither tree, and is silently filed as Tier C `NOWHERE`
  # instead of the gate site it is. Measured: 3 such tokens in the corpus.
  path="$(printf '%s' "$tok" | sed -E 's/:[0-9]+(-[0-9]+)?$//')"
  base="$(basename "$path")"
  rel="${path#src-tauri/src/}"
  rel="${rel#origin/main:src-tauri/src/}"; rel="${rel#origin/main:}"
  rel="${rel#fulcrum:src/}"; rel="${rel#fulcrum/src/}"; rel="${rel#fulcrum/}"
  rel="${rel#crates/fulcrum-core/}"; rel="${rel#fulcrum-core/}"
  rel="${rel#src/}"

  d=none; c=none
  # exact: the path itself, or the stripped path under a known root.
  for cand in "$path" "src-tauri/src/$rel" "src/$rel" "src-tauri/$rel"; do
    [ -f "$cand" ] && { d=exact; break; }
  done
  # basename relocation in the desktop index (grep the FILE, -q on a file is safe)
  [ "$d" = none ] && grep -qE "(^|/)$base\$" "$IDX_D" && d=basename
  if [ -f "$CRATE/$rel" ]; then c=exact; fi
  if [ "$c" = none ]; then
    grep -qE "(^|/)$base\$" "$IDX_C" && c=basename
  fi

  case "$d:$c" in
    exact:none)     cls=DESKTOP ;;
    none:exact)     cls=CRATE ;;
    none:basename)  cls=CRATE_BASENAME ;;
    none:none)      cls=NOWHERE ;;
    *)              cls=BOTH ;;
  esac

  # THE GATE. A desktop-shaped FILE-PATH anchor whose file is absent from this checkout
  # is a defect, full stop. The Rust re-export shims (agent/mod.rs, agent/harness/mod.rs,
  # agent/worker/mod.rs) rescue *module paths* written with `::`, NOT file paths written
  # with `/` and `.rs`: a reader who opens `agent/harness/loop.rs` finds nothing, and the
  # module spelling is `harness::r#loop` (a keyword), whose children `gate`/`turn` are
  # declared `mod gate;` PRIVATE in the crate — so even the compiler-side rescue does not
  # reach them. Do not re-add a basename-in-reexport exemption: it was measured to keep
  # 91 rows pointing at files that do not exist, and to mark 38 resolvable ones as defects.
  # A `src/`-rooted token is a CRATE-relative spelling, not a desktop claim: the
  # desktop's own `src/` holds ZERO .rs files (measured), while `src/` IS the crate's
  # source root. So `src/provider_types.rs` is a reader-openable path into the crate and
  # must NOT be counted as a defect. Consult that fact rather than the bare prefix — this
  # is not the rejected basename-in-reexport exemption: the token must resolve at its FULL
  # path under the crate root, and `src/agent/worker/manager.rs` (absent from both trees)
  # still lands in the gate.
  sub=craterelative
  case "$path" in
    src/*)
      if [ -f "$path" ]; then sub=DESKTOP-SHAPED
      elif [ -f "$CRATE/${path#src/}" ]; then sub=craterelative
      else sub=DESKTOP-SHAPED; fi ;;
    # A `fulcrum:`-prefixed token NAMES the engine repo, so it is a cross-repo reference
    # the reader can follow — the same class as a bare `src/`-rooted token, for the same
    # reason. `fulcrum:src/harness/loop.rs` resolves (measured at the pin) and is left.
    # `origin/main:` is DIFFERENT: it names a rev of THIS repo, so if the path is absent
    # at that rev the reference is genuinely dead and belongs in the gate (measured:
    # `origin/main:src-tauri/src/agent/harness/provider/transport.rs` is absent there).
    fulcrum:src/*)
      if [ -f "$CRATE/${path#fulcrum:src/}" ]; then sub=craterelative
      else sub=DESKTOP-SHAPED; fi ;;
    src-tauri/*|agent/*|crates/*|fulcrum*|origin/*) sub=DESKTOP-SHAPED ;;
  esac

  printf '%s\t%s\t%s\t%s\t%s\n' "$cls" "$sub" "$file" "$line" "$path" >> "$OUT"
done < "$RAW"

# --- report -------------------------------------------------------------------
echo "toplevel=$TOP"
echo "pin=$PIN"
echo "crate=$CRATE"
echo "corpus=${DOCSET[*]}"
echo "anchors read: $(wc -l < "$RAW")"
echo
echo "== class =="
cut -f1 "$OUT" | sort | uniq -c | sort -rn
echo
echo "== ENGINE-SIDE (CRATE + CRATE_BASENAME) =="
awk -F'\t' '$1=="CRATE"||$1=="CRATE_BASENAME"' "$OUT" | wc -l
echo "  distinct: $(awk -F'\t' '$1=="CRATE"||$1=="CRATE_BASENAME"{print $5}' "$OUT" | sort -u | wc -l)"
echo "  files:    $(awk -F'\t' '$1=="CRATE"||$1=="CRATE_BASENAME"{print $3}' "$OUT" | sort -u | wc -l)"
echo
echo "== THE GATE: desktop-shaped engine anchors (file absent here), per file =="
awk -F'\t' '($1=="CRATE"||$1=="CRATE_BASENAME") && $2=="DESKTOP-SHAPED"{print $3}' "$OUT" \
  | sort | uniq -c | sort -rn
echo "  total: $(awk -F'\t' '($1=="CRATE"||$1=="CRATE_BASENAME") && $2=="DESKTOP-SHAPED"' "$OUT" | wc -l)"
echo
echo "== per-file engine-side load (drives the task split) =="
awk -F'\t' '$1=="CRATE"||$1=="CRATE_BASENAME"{t[$3]++; if($2=="DESKTOP-SHAPED")g[$3]++}
     END{for(f in t) printf "%4d %4d %s\n", t[f], g[f]+0, f}' "$OUT" | sort -k3
```

---

## 2. The spelling rule

A token's **spelling** says which tree the author was pointing at. The rule reads the spelling, and it is
the whole discriminator — no module graph, no re-export chase, no basename guessing about *intent*.

**A token whose spelling claims the desktop (`src-tauri/…`, `agent/…`, `crates/…`, `origin/main:…`) whose
file is absent from this checkout is a defect — full stop, no exemption.**

Three apparent rescues were tested and two of them were rejected. Recording the measurements is the point;
an implementer who has not seen the numbers will reintroduce the first one.

**The module-reachability exemption: rejected, and it must not come back.** The tempting rescue is "the Rust
module still resolves here, so the anchor is fine" — `src-tauri/src/agent/harness/mod.rs` is a shell that
re-exports the crate's `harness`. It fails twice over. First, mechanically: the module's real name is
`harness::r#loop` — `loop` is a **keyword** — and its children are declared `mod gate; mod turn; mod emit;`
**privately**, with no `pub use`, so even the compiler cannot reach through the shim to the thing the prose
named. Second, measured: a first draft that granted a basename exemption for re-exported modules **kept 91
anchors pointing at files that do not exist** and **flagged 38 resolvable ones as defects**. It did not
resolve the ambiguity, it re-labelled it, in the direction that hides the bug. Rejected.

**A bare `src/`-rooted token is a crate-relative spelling, not a desktop claim — kept.** Measured: the
desktop's own `src/` holds **zero** `.rs` files, while `src/` **is** the crate's source root. So
`src/provider_types.rs` is a path a reader can open now, by pointing at the crate, and counting it as a
defect would be inventing one. The same holds for a **`fulcrum:`-prefixed** token, which names the engine
repo out loud. Crucially this is **not** the rejected exemption wearing a different hat: the token must
resolve at its **full path under the crate root**, with no basename matching involved, so a `src/`-rooted
token that resolves nowhere — `src/agent/worker/manager.rs` in `docs/decisions/0055-*.md` — still lands in
the gate, and the instrument confirms it (`CRATE_BASENAME` / `DESKTOP-SHAPED`). Applying this rule spared
**27** anchors — 25 spelled `src/…`, 2 spelled `fulcrum:…`, across 22 distinct tokens in 8 files, every one of
them resolving at its full path under the crate root — among them the coordinate in `docs/decisions/0123-*.md`
that names the crate, dates the version it was read at, and gives a path and line range that are valid **in
that dated version**: the best-formed anchor in the corpus, and the one a naive rule would have deleted.
(The plan carried this figure as 26 at its own base rev; re-measured here it is 27. Recorded as a deviation,
not silently reconciled.)

**`origin/main:` is different and stays in the gate.** It names a rev of *this* repository, not the crate.
The corpus holds one such anchor, in `docs/agents/flake-registry.md`, at
`src-tauri/src/agent/harness/provider/transport.rs` — and that file is absent at the current `origin/main`,
because it was deleted when the engine moved. The reference was honest the day it was written and is dead
today; honesty at authoring time is not reachability at reading time, which is the distinction ADR 0125 was
whole-file about.

**Name the crate, never the crate's version, in an anchor you write — and cite no crate-internal line
number.** This is the standing lesson of PR #241's follow-up commit `2cb914f3` (*"the 2026-10-04 caveat
over-claimed the engine extraction"*), whose entire content was removing a hard-coded crate version from
prose that rotted the moment `main` bumped the pin, and pointing the reader at `src-tauri/Cargo.toml`
instead so the number is read rather than remembered. **This rule governs new prose, not inherited text.**
It does not license rewriting a sentence that already names a version honestly — see the exemption list, and
see §3's carve-out, which licenses a path token and nothing else.

**The `BOTH` class is not a defect.** 1,001 occurrences have a same-named file in **both** trees —
`mod.rs`, `store.rs`, `errors.rs` — and resolve here, so they are left alone. See §4.

---

## 3. The measurement, at this HEAD

Re-measured at `11109433` on `feature/adr-symbol-anchor-sweep`, pin `fulcrum-harness` **0.12.1** (read from
`src-tauri/Cargo.toml`, confirmed against the repo-root `Cargo.lock`, resolved to the one registry directory
that pin names — the registry holds superseded versions and a glob would count a build this tree does not
compile).

**Corpus: three directories and three files** — `docs/decisions`, `docs/features`, `docs/agents`,
`AGENTS.md`, `CONTEXT.md`, `README.md`.

| Measure | Value |
|---|---:|
| Anchors read | **2,633** |
| `BOTH` — same-named file in both trees, resolves here | **1,001** |
| `DESKTOP` — resolves here, not in the crate | **758** |
| `CRATE_BASENAME` — in the crate by basename, not by path | **368** |
| `CRATE` — resolves at its full path in the crate | **284** |
| `NOWHERE` — resolves in neither tree | **222** |
| **Engine-side** (`CRATE` + `CRATE_BASENAME`) | **652** |
| Engine-side distinct tokens | **213** (87 `CRATE` + 126 `CRATE_BASENAME`) |
| Files holding at least one engine-side anchor | **78** |
| **The gate** — engine-side **and** desktop-shaped | **139** |
| Files with engine-side anchors but **gate 0** | **37** (the other 41 hold all 139) |

The class block sums to `anchors read` exactly (1,001 + 758 + 368 + 284 + 222 = 2,633), which is the check
that no anchor was dropped between extraction and classification.

**These are the figures with this task's own ADR 0125 append not yet in the tree** — they are the baseline
Tasks 2–5 were handed and the numbers every fixer's acceptance criterion is written against. The append is
this task's own contribution and it is measured separately, in §8: corpus-wide it moves these three totals to
**2,642 / 657 / 140**. The §3 table and the §8 delta are the same instrument run twice at two revs, and both
say so.

**Per-directory totals**, measured — and read them as the pair that produced them, because ADR 0125 §7 is
right that a number quoted outside the directory set that produced it has had its scope silently widened:

| Directory | Files with engine-side anchors | Engine-side | Gate sites |
|---|---:|---:|---:|
| `docs/features/` | 23 | 328 | **76** |
| `docs/decisions/` | 51 | 311 | **61** |
| `docs/agents/` | 3 | 10 | **1** |
| `CONTEXT.md` (repo root) | 1 | 3 | **1** |
| `AGENTS.md` | 0 | 0 | 0 |
| `README.md` | 0 | 0 | 0 |
| **Total** | **78** | **652** | **139** |

`README.md` reads **2** anchors (1 `BOTH`, 1 `DESKTOP`), and is a no-op. `AGENTS.md` reads **20** — 11 `BOTH`,
8 `DESKTOP`, 1 `NOWHERE` — and holds **0** gate sites. Both stay in the corpus anyway — a no-op that has been
*measured* is a different thing from a directory nobody looked at, which is the ambiguity ADR 0125's amendment
refuses to leave behind.

### The per-file table

Sorted by gate sites, then engine-side load. **78 rows. The engine-side column sums to 652 and the gate
column sums to 139** — the same two totals as the block above, and the check that the table is complete.

| File | Engine-side anchors | Gate sites |
|---|---:|---:|
| `docs/features/backlog-empty-content-and-permission-notes-known-gaps.md` | 34 | 20 |
| `docs/features/permissions-model.md` | 25 | 17 |
| `docs/decisions/0064-the-verbatim-windows-path-is-load-bearing-and-cannot-be-stripped-on-one-side.md` | 12 | 9 |
| `docs/features/codemode-transcript-contract.md` | 29 | 6 |
| `docs/decisions/0091-fulcrum-core-boundary-seams-with-the-desktop-owning-the-disk.md` | 9 | 6 |
| `docs/features/improvement-correctness-seams-closeout.md` | 27 | 5 |
| `docs/decisions/0030-file-access-policy.md` | 19 | 5 |
| `docs/features/improvement-boundary-residue-closeout.md` | 9 | 5 |
| `docs/decisions/0082-the-sessions-money-is-the-providers-per-call-figure-read-from-the-response-body.md` | 31 | 4 |
| `docs/decisions/0079-an-unknown-top-level-tool-parameter-rejects-the-call.md` | 24 | 4 |
| `docs/features/subagent-sessions.md` | 13 | 4 |
| `docs/features/task-board-known-gaps.md` | 8 | 4 |
| `docs/decisions/0024-multi-wire-providers.md` | 6 | 4 |
| `docs/decisions/0081-a-lenient-deny-list-entry-needs-a-lenient-compare-one-half-alone-is-a-silent-no-op.md` | 43 | 3 |
| `docs/features/mcp-known-gaps.md` | 41 | 3 |
| `docs/decisions/0089-rquickjs-is-the-codemode-sandbox-engine.md` | 5 | 3 |
| `docs/decisions/0040-one-attention-alert-at-a-time-with-an-oldest-question-first-ladder.md` | 3 | 3 |
| `docs/decisions/0046-input-tokens-is-cache-inclusive-at-the-parser-seam.md` | 3 | 3 |
| `docs/features/thinking-display.md` | 3 | 3 |
| `docs/decisions/0060-child-console-policy-owned-by-a-constructor.md` | 8 | 2 |
| `docs/features/codemode.md` | 7 | 2 |
| `docs/decisions/0088-session-titling-is-level-triggered-from-undroppable-supervisor-calls.md` | 6 | 2 |
| `docs/decisions/0063-ipc-errors-carry-a-kind-and-a-message.md` | 3 | 2 |
| `docs/features/issue-96-temp-dir-known-gaps.md` | 2 | 2 |
| `docs/features/transcript-diff-channel.md` | 2 | 2 |
| `docs/features/codemode-known-gaps.md` | 11 | 1 |
| `docs/decisions/0055-subagent-liveness-is-tool-boundaries-not-duration.md` | 9 | 1 |
| `CONTEXT.md` | 3 | 1 |
| `docs/agents/flake-registry.md` | 3 | 1 |
| `docs/decisions/0122-the-client-is-the-supervisor-the-engine-is-a-pure-core.md` | 3 | 1 |
| `docs/decisions/0037-supervisor-side-session-naming.md` | 2 | 1 |
| `docs/decisions/0066-agent-overrides-live-in-the-store-not-the-database.md` | 2 | 1 |
| `docs/decisions/0067-an-agent-override-never-speaks-by-being-empty.md` | 2 | 1 |
| `docs/features/window-state-render-webviews.md` | 2 | 1 |
| `docs/decisions/0025-sessions-in-worker-processes.md` | 1 | 1 |
| `docs/decisions/0034-the-file-listing-is-decided-by-the-repo.md` | 1 | 1 |
| `docs/decisions/0041-todo-boards-are-keyed-by-session-not-by-source.md` | 1 | 1 |
| `docs/decisions/0068-the-agents-modal-effective-config-is-resolved-by-the-dispatch-path-not-the-renderer.md` | 1 | 1 |
| `docs/decisions/0073-the-store-holds-a-history-window-and-session-state-is-not-derived-from-it.md` | 1 | 1 |
| `docs/decisions/0100-task-artifacts-are-rows-in-their-own-table-not-files-and-not-a-json-column.md` | 1 | 1 |
| `docs/features/image-attachments.md` | 1 | 1 |
| `docs/features/keenable-search-known-gaps.md` | 42 | 0 |
| `docs/decisions/0080-a-pipe-held-exit-0-bash-run-is-a-completion-latched-before-the-kill.md` | 20 | 0 |
| `docs/features/specstream-search-known-gaps.md` | 19 | 0 |
| `docs/features/litellm-provider-connections.md` | 17 | 0 |
| `docs/features/supervisor-log-diagnostics.md` | 14 | 0 |
| `docs/decisions/0121-a-search-provider-is-host-tool-territory-and-the-search-providers-seam-is-rejected.md` | 12 | 0 |
| `docs/decisions/0126-the-resolver-is-fed-the-composed-tool-surface-a-definition-can-narrow-to-a-host-tool.md` | 12 | 0 |
| `docs/decisions/0123-user-supplied-tool-code-is-declined-the-registered-tool-surface-is-mcp-and-data.md` | 10 | 0 |
| `docs/decisions/0087-per-provider-request-headers-are-resolved-at-provider-construction-time.md` | 7 | 0 |
| `docs/agents/repo-gotchas.md` | 6 | 0 |
| `docs/decisions/0117-a-frames-delivery-address-is-a-ui-scope-key-and-never-a-reply-address.md` | 6 | 0 |
| `docs/features/anthropic-output-ceiling-known-gaps.md` | 6 | 0 |
| `docs/features/honest-turn-outcome-surfaces-known-gaps.md` | 6 | 0 |
| `docs/decisions/0084-a-definition-permission-block-is-consulted-only-at-the-tail-of-row-4-and-can-only-narrow.md` | 5 | 0 |
| `docs/decisions/0102-the-tool-registry-is-the-engines-sole-dispatch-authority-and-host-tools-arrive-as-data.md` | 5 | 0 |
| `docs/features/malformed-tool-call-arguments.md` | 5 | 0 |
| `docs/features/provider-disposition-durability.md` | 5 | 0 |
| `docs/decisions/0083-the-self-modification-guard-is-an-ask-when-no-rule-matches.md` | 4 | 0 |
| `docs/decisions/0116-the-per-prompt-round-bound-is-deleted-and-the-refusal-run-is-the-only-turn-bound.md` | 4 | 0 |
| `docs/decisions/0108-a-length-stop-is-terminal-and-never-retried.md` | 3 | 0 |
| `docs/decisions/0022-native-harness-only.md` | 2 | 0 |
| `docs/decisions/0026-litellm-api-mode.md` | 2 | 0 |
| `docs/decisions/0036-model-hidden-skills.md` | 2 | 0 |
| `docs/decisions/0045-context-overflow-is-a-tier-recovered-in-the-turn.md` | 2 | 0 |
| `docs/decisions/0049-every-id-the-harness-mints-is-stamped-with-its-incarnation.md` | 2 | 0 |
| `docs/decisions/0054-the-system-message-fold-belongs-to-the-wire-not-the-transcript.md` | 2 | 0 |
| `docs/decisions/0069-the-prompt-queue-is-renderer-state-and-not-harness-state.md` | 2 | 0 |
| `docs/decisions/0077-compaction-continues-the-turn-and-shows-its-summary.md` | 2 | 0 |
| `docs/decisions/0092-task-tools-are-native-tools-over-a-taskstore-seam-not-an-mcp-server.md` | 2 | 0 |
| `docs/decisions/0110-a-naming-failure-is-logged-always-on-and-the-transcript-stays-opt-in.md` | 2 | 0 |
| `docs/decisions/0127-enabled-tools-gates-narrow-a-definition-can-only-choose-from-what-the-user-enabled.md` | 2 | 0 |
| `docs/agents/test-counts-and-splits.md` | 1 | 0 |
| `docs/decisions/0018-native-harness-mcp-tool.md` | 1 | 0 |
| `docs/decisions/0028-context-accounting-is-a-snapshot.md` | 1 | 0 |
| `docs/decisions/0029-skill-tools-read-by-name.md` | 1 | 0 |
| `docs/decisions/0090-tasks-are-sqlite-rows-per-space-with-no-foreign-key-to-spaces.md` | 1 | 0 |
| `docs/decisions/0113-a-split-production-unit-gets-a-mirror-test-tree-one-tests-child-per-production-child.md` | 1 | 0 |

Rows: **78**. Column sums: engine-side **652**, gate **139** — the same two totals as the block above.

### Deviations from the figures this task was handed

Every base figure the task text carried was re-measured at `11109433` and **all of them reproduced exactly**:
2,633 read; 1,001 / 758 / 368 / 284 / 222; 652 engine-side; 213 distinct; 78 files; gate 139; 37 files at gate
0. The pin's move from `0.12.0` to `0.12.1` changed nothing in the classification, which is what a
filesystem-and-crate instrument should do when only the crate's contents move. Three figures did not, and they
are recorded rather than reconciled away:

- **`DEVIATION: 26 → 27`** — the number of anchors the `src/`-rooted crate-relative rule spares. Measured here
  as 27 occurrences (25 `src/…`, 2 `fulcrum:…`), 22 distinct tokens, 8 files, all resolving at their full path
  under the crate root. §2 uses 27.
- **`DEVIATION: 31 / 19 / 18 → 37 / 24 / 18`** — the wide blind-spot scope. The task's three numbers mix two
  scopings: **31 occurrences / 19 tokens** is what remains after the narrow slice's 6 rows are removed, while
  **18 files** is the count for the *whole* newly-gated population, which is **37 / 24 / 18**. The narrow-slice
  rows are a subset of the wide ones, so the two cannot both be a "minus the narrow slice" figure at 18 files.
  Limitation (d) states all four scopings so the next reader does not have to re-derive which is which.
- **`DEVIATION: 4 gate sites in the fenced instrument` — confirmed, not a deviation.** Walking the script file
  itself reads 7 anchors and gates 4, exactly as the task said; the note in §8 records it because it makes a
  post-sweep gate total of 0 impossible.


## 4. The `BOTH` class, and the rule that goes with it

**`BOTH` means: a file with this basename exists in this checkout *and* in the crate.** 1,001 occurrences,
**1,001 of them left alone**. The rule is **leave it**, and the reason is the extraction's own shape: it was
partial, so the desktop genuinely kept `agent/harness/{mod.rs, store.rs, trust.rs}` and the whole of
`agent/session/`, while `harness/loop.rs` and friends moved. A bare `mod.rs` or `store.rs` therefore has a
real chance of meaning *this* tree, and when the token resolves here a reader who follows it arrives
somewhere. Fixing such an anchor to a crate-relative spelling would trade a pointer that opens a real file
for one that requires the reader to locate a registry directory — a downgrade dressed as a repair.

Three quarters of the class (752 of 1,001) is the *basename* route: the token's directory does not match
either tree but the filename exists in both. The residual 249 resolve more precisely — 117 exact in the
desktop and present in the crate, 103 basename in the desktop and exact in the crate, 29 exact in both. The
instrument does not adjudicate between those; it declines, and it says so by class rather than by silence.

## 5. The exemption list: dated crate-version coordinates

**These are not dead and must not be "fixed".** `~/.cargo/registry/src/…/fulcrum-harness-0.7.0/src/web/tools.rs`
is a **re-run address into an immutable published artefact**. A published crate version is a tree state that
cannot move; rewriting the number to today's pin would not make the anchor more true, it would make it a
claim about a tree the author never read. This is the same class as ADR 0125's **35 exempt re-run hash
coordinates**, and it is declared in the amendment as a **second narrow exception to §2**, not as a silent
filter — for the reason ADR 0125 gives for its own: an exemption enforced only by a filter is
indistinguishable from a blind spot.

**How the instrument handles them, precisely.** The extractor reads only a token that *ends* in `.rs` /
`.ts` / `.tsx`, so a coordinate written as a separate backticked field — `` `fulcrum-harness 0.8.0` `` — is
**never read as an anchor at all**: measured, **0** of the 2,633 anchors read carry a version inside the
token. The instrument is therefore not exempting these coordinates so much as not seeing them, and the
exemption exists to stop a *human* fixer from "tidying" them. Two exceptions prove the boundary: the
registry paths in `docs/features/task-board-known-gaps.md` *do* end in `.rs` and *are* read; they resolve
against the registry directory for that version and are **not** in the gate.

**Every coordinate site in the corpus — 19 sites across 12 files.** `version-named` = the prose names the
crate and its version; `registry-path` = the site gives a path into the registry for that version.

| File | Line | Shape | Version |
|---|---:|---|---|
| `docs/decisions/0093-the-per-session-todo-surface-is-renamed-to-checklist-and-the-tool-keeps-its-name.md` | 146 | registry-path | `0.1.0` |
| `docs/decisions/0109-a-title-request-sends-no-max-tokens.md` | 64 | registry-path | `0.3.2` |
| `docs/decisions/0116-the-per-prompt-round-bound-is-deleted-and-the-refusal-run-is-the-only-turn-bound.md` | 9 | version-named | `0.5.1` |
| `docs/decisions/0123-user-supplied-tool-code-is-declined-the-registered-tool-surface-is-mcp-and-data.md` | 33 | version-named | `0.8.0` |
| `docs/features/anthropic-output-ceiling-known-gaps.md` | 8 | registry-path | `0.3.2` |
| `docs/features/anthropic-output-ceiling-known-gaps.md` | 156 | version-named | `0.3.2` |
| `docs/features/honest-turn-outcome-surfaces-known-gaps.md` | 136 | version-named | `0.5.1` |
| `docs/features/keenable-search-known-gaps.md` | 7 | registry-path | `0.7.0` |
| `docs/features/keenable-search-known-gaps.md` | 415 | registry-path | `0.7.0` |
| `docs/features/malformed-tool-call-arguments.md` | 7 | version-named | `0.4.1` |
| `docs/features/malformed-tool-call-arguments.md` | 38 | version-named | `0.5.1` |
| `docs/features/malformed-tool-call-arguments.md` | 54 | version-named | `0.5.1` |
| `docs/features/malformed-tool-call-arguments.md` | 80 | version-named | `0.5.1` |
| `docs/features/provider-disposition-durability.md` | 56 | version-named | `0.5.1` |
| `docs/features/specstream-search-known-gaps.md` | 25 | registry-path | `0.10.0` |
| `docs/features/supervisor-log-diagnostics.md` | 18 | registry-path | `0.4.2` |
| `docs/features/supervisor-log-diagnostics.md` | 33 | version-named | `0.4.2` |
| `docs/features/supervisor-log-diagnostics.md` | 111 | version-named | `0.4.2` |
| `docs/features/task-board-known-gaps.md` | 5 | registry-path | `0.6.0` |

Nine distinct versions appear — `0.1.0`, `0.3.2`, `0.4.1`, `0.4.2`, `0.5.1`, `0.6.0`, `0.7.0`, `0.8.0`,
`0.10.0` — against the pin's `0.12.1`. A fixer touching any of these files leaves all of these alone.

## 6. Known limitations, stated as limitations

These are read as boundaries of the instrument, not as bugs it has. Each names its measured size where one
was measured.

**(a) The gate does not judge whether a *symbol* named beside a live path still exists there.** A path
anchor that resolves is passed, and the symbol sitting next to it — a function name, a test name, a struct —
is never looked up. ADR 0125 §2's rank 1 is *file + symbol + test name*; this instrument checks the file and
is silent on the rest. A fixer must therefore not read "gate 0 for this file" as "every anchor in this file
is right", and must not "fix" a symbol the instrument never examined. Symbol drift on a live path is a real
and separate population and it is not counted anywhere in this file.

**This limitation is not hypothetical — it is how a fix shipped by this very sweep can be wrong.**
`docs/features/task-board-known-gaps.md` cited `note: None` at the then-dead `agent/host_tools/exec.rs`; the
sweep re-anchored it to `src-tauri/src/agent/host_tools/exec/mod.rs`, a file that **exists**, so the token
left the gate and read as fixed. It was not: the only `note: None` in the desktop is in the sibling
`exec/board.rs` (inside `move_task`, verified), and `exec/mod.rs` holds none. The re-anchor moved a dead
pointer onto a live file that does not contain the thing — which is the card's own defect, *a plausible-looking
anchor that sends a reader to the wrong place*, reproduced by the fix rather than removed by it. The reason no
gate saw it is twofold: (a) the symbol is never looked up, and the file is a **desktop** path, so the
crate-side half of the instrument never consults it at all. The lesson for a fixer is narrower than "check
your work": **after re-anchoring, grep for the symbol inside the file you just named** — existence of the file
is not evidence the sentence is true. `docs/features/specstream-search-known-gaps.md` names the same
`exec/mod.rs` and is checked for the symbols it attributes to it (`with_board_deadline`, 3 hits — correct).

**(b) Directory tokens are not extracted.** The extractor needs a trailing `.rs` / `.ts` / `.tsx`, so
`harness/provider/`, `interactive/`, `worker/manager/` — three of the crate-side re-homing targets the
2026-10-04 caveat names explicitly — are invisible to it. A doc citing `agent/harness/provider/` as the
place to look is neither counted nor flagged. Do not assert these as classes; the proof table above asserts
**file** tokens only, precisely so nobody hunts a bug that is not there.

**(c) The index is built from the filesystem, so a tracked rename needs a commit before it shows.** The two
indexes come from `find`, not `git ls-files`. A file renamed and left uncommitted is measured as both its
old path (still on disk) and its new one. A fixer who renames source and re-measures before committing sees
a stale green. Commit first, then measure.

**(d) A bare-basename hit makes a token `BOTH` even when the author meant the crate — and here is the
measured size of that blind spot, at two scopes.** The classifier is **conservative and errs toward "leave
it"**, by design: it will not guess an intention it cannot read. The cost is a bounded set of tokens that
name a **directory absent from both trees** whose **basename happens to exist in both**, and which are
therefore filed `BOTH` and left.

*Narrow scope — where the token also resolves **exactly** under the crate root:* **6 occurrences, 5 distinct
tokens, 4 files.**

| File | Occurrences |
|---|---:|
| `docs/decisions/0064-the-verbatim-windows-path-is-load-bearing-and-cannot-be-stripped-on-one-side.md` | 2 |
| `docs/decisions/0068-the-agents-modal-effective-config-is-resolved-by-the-dispatch-path-not-the-renderer.md` | 1 |
| `docs/decisions/0091-fulcrum-core-boundary-seams-with-the-desktop-owning-the-disk.md` | 2 |
| `docs/agents/test-counts-and-splits.md` | 1 |

Tokens: `src-tauri/src/agents.rs` (×2), `src-tauri/src/skills.rs`, `crates/fulcrum-core/src/seams.rs`,
`crates/fulcrum-core/src/mcp/mod.rs`, `crates/fulcrum-core/src/worker/manager/tests/mod.rs`. Each names a
directory that exists in neither tree (`crates/fulcrum-core/` is the crate's pre-rename name;
`src-tauri/src/agents.rs` and `src-tauri/src/skills.rs` were never paths here) while its basename resolves
in both.

*Wide scope — dropping the desktop basename fallback for **all** desktop-shaped spellings:* the same
exercise, with no restriction to tokens that also resolve exactly under the crate root, moves **37
occurrences, 24 distinct tokens, across 18 files** into the gate — gate **139 → 176**, engine-side
**652 → 890**, and the class block to `BOTH` **146** / `NOWHERE` **839** (`CRATE_BASENAME` 368 → 503,
`CRATE` 284 → 387). Excluding the 6 narrow-scope rows by exact file+line+token leaves **31 / 19 / 16**;
excluding the narrow slice's 5 *tokens* wherever they appear leaves the same **31 / 19 / 16**. Both scopings
are recorded because the plan's figure mixed them: its **31 / 19** is the narrow-scope-excluded count and its
**18 files** is the full-scope count. The honest whole is **37 / 24 / 18**.

**This is a deliberately deferred defect class, bounded by the two numbers above, and the gate is not
widened.** Widening it mid-flight would change the acceptance criterion of every task after the fixers have
started, which is the one thing a shared instrument must never do to a running plan. If it is ever widened,
it is widened as its own change, with the new totals stated before anyone fixes to them.

**(e) Two further extractor boundaries, measured.** *31 tokens in the corpus are a bare extension* — `.rs`
alone — and all 31 land in `NOWHERE` / crate-relative, i.e. **0 in the gate**: conservative, and worth
knowing because it means the `NOWHERE` figure of 222 carries 31 tokens that are prose artifacts rather than
dead pointers. And a token whose path is *shorter* than a real one — a directory-relative fragment like
`ToolCallBlocks/QueuedSummaryContent.tsx` — is matched by basename and so is classified, correctly enough,
but it is not a path a reader can open from the repo root.

## 7. Exempt-corpus exposure: `docs/reviews/` + `docs/research/`

These two directories are **out of scope for the fixers** — they are dated artefacts, and ADR 0125's
2026-12-02 amendment established exactly that reasoning for the hash population: rewriting a dated record to
tidy a count falsifies the artefact. They are measured here so the exclusion is a measurement and not an
assumption, in the same spirit as that amendment's `docs/roadmap/` row.

The command, run at this HEAD from the worktree root:

```sh
bash /home/daniel/.cache/agent-plans/adr-symbol-anchor-sweep/anchors.sh docs/reviews docs/research
```

The result, **reported as a count of anchors and not of defects** — a gate site in a dated artefact is a
record of what was true on a day, not a bug:

| Measure | `docs/reviews/` + `docs/research/` |
|---|---:|
| Anchors read | **3,562** |
| `BOTH` | 1,690 |
| `DESKTOP` | 814 |
| `CRATE_BASENAME` | 464 |
| `NOWHERE` | 326 |
| `CRATE` | 268 |
| **Engine-side** | **732** |
| Engine-side distinct tokens | 251 |
| Files with engine-side anchors | 34 |
| **Desktop-shaped (the shape the gate counts)** | **101** |

The 101 sit in 13 files, led by `docs/reviews/2026-10-04-codebase-improvement.md` (21),
`docs/reviews/2026-10-19-codebase-improvement.md` (18) and `docs/reviews/2026-10-30-codebase-improvement.md`
(16). The three 2026-10 review files are the population the amended caveat at line 3 already governs — they
name the moved paths *because* they were written when the paths were live, and the caveat is the correction.
Their anchors stay. Anyone who later decides otherwise makes that a decision of its own, with this table as
its starting number.

**And this file is now part of that corpus, so the table above is a pre-record measurement.** It was taken
before `engine-side-symbol-anchors-the-classification.md` existed. Re-run with this file in the directory, the
same command reports **3,617 read / 757 engine-side / 117 desktop-shaped** — this file contributes **55 read /
25 engine-side / 16 desktop-shaped** of its own. Those 16 are not 16 defects and not 16 oversights; they are
this document doing its job:

- **4** are inside the fenced instrument — the code-not-prose block of §1, whose comments and rule branches
  must quote the paths they classify.
- **12** are prose quoting a dead path **in order to name it**: the proof table and the seven-token
  cross-check, which cannot state an expected class without writing the token; the `origin/main:` discussion;
  and §8, which has to quote the example to explain why a post-fix total is not zero.

Every one of the 16 is in the category *"quotes a dead path in order to name it"*, which is exactly the
exclusion §8 tells the verification task to apply. Both figures — the pre-record 101 and the self-inclusive
117 — are recorded, because the difference between them is this file's own footprint and a future reader
needs to be able to see it without re-deriving it.

For scale: this exempt pair reads **more anchors than the whole in-scope corpus** (3,562 against 2,633, or
3,617 against 2,642 counting this file) and holds **more engine-side anchors than the in-scope corpus does**
(732 against 652, or 757 against 657 counting this file). It holds **fewer** desktop-shaped anchors than the
in-scope gate — **101 against 139, i.e. 73 % of it** (117 against 140 on the self-inclusive pair) — so the
exemption's size argument rests on the anchors and engine-side figures and **not** on the gate class, and a
reader who took the 101 for "more than the gate" should correct that reading here rather than trust it. A
reader who folded the two directories into one total would report **6,195** anchors and **240** desktop-shaped
ones — **6,259** and **257** counting this file — and would then be chasing a population that was decided
against being chased, for a reason already written down. That is ADR 0125 §7's warning wearing a different
number.

## 8. Sequencing note for the verification task

**Two of this task's own deliverables contribute anchors to any run that reads them, and a post-fix
corpus-wide gate total of 0 is therefore not the expected result.**

1. **The ADR 0125 amendment** (`docs/decisions/`, **in scope**). An amendment that quotes the canonical dead
   path in order to name the rule about it is correct prose the instrument will still count. Measured, before
   and after the append: `docs/decisions/0125-*.md` alone read **38** anchors and held **0** gate sites at
   `11109433`; after the append it reads **47** anchors and holds **1** gate site — the desktop-shaped
   `agent/harness/loop.rs` quoted as the canonical instance of the defect the rule is about. Corpus-wide, the
   same append moves the numbers in §3 from **2,633 / 652 / 139** to **2,642 / 657 / 140**. So **the corpus
   baseline every fixer was handed is the §3 table, and the one extra gate site is this task's own, not a
   miss.** It is stated in this task's commit message for the same reason. The append also moves ADR 0125's
   own §7 hash census from **35 off-`main` + 4 reachable** to **40 + 7**; that is the amendment naming the
   three objects it discusses, and it is recorded inside the amendment itself.
2. **This file** (`docs/research/`, **out of scope**). Two distinct contributions, and they are different
   kinds of thing.
   - **The fenced instrument** is **code, not prose**: it quotes `agent/harness/loop.rs`,
     `src/agent/worker/manager.rs`, `src/provider_types.rs`, `fulcrum:src/harness/loop.rs` and the
     `origin/main:` transport path in its own comments and rule branches, because those strings *are* the
     logic. Walking the script file itself reads **7 anchors, 4 of them desktop-shaped** (the `origin/main:`
     path appears twice — once in a comment, once in the live rule); the same 4 appear inside the fenced block
     at lines 209, 243, 253 and 266 of this file.
   - **This document's own prose** adds **12** more, and it adds them because a classification record cannot
     name a defect without writing the token down: the proof table and the seven-token cross-check, the
     `origin/main:` discussion, and this section. **This file in total reads 55 anchors, 25 engine-side, 16
     desktop-shaped** — 4 code + 12 prose, all 16 in the *"quotes a dead path in order to name it"* category.

**The figure the verification task must report is therefore two figures, not one:** the corpus-wide gate
total, and that same total **excluding anchors that quote a dead path in order to name it**. Concretely, at
this HEAD, with this task's deliverables in the tree:

| Population | Raw gate total | Of which "quotes a dead path to name it" | Expected after a complete fix |
|---|---:|---:|---:|
| In-scope corpus (`docs/decisions`, `docs/features`, `docs/agents`, `AGENTS.md`, `CONTEXT.md`, `README.md`) | **140** | 1 — the amendment's quoted example | **1**, not 0 |
| Exempt pair (`docs/reviews`, `docs/research`), this file included | **117** | 16 — all of this file's own | **101**, unchanged |

A fully-fixed in-scope corpus therefore reads **1 gate site**, not 0. **A report of "0" means the run
excluded the amendment and did not say so; a report of "140" means nothing was fixed; a report of both columns
is the only honest result.** The exempt pair is not expected to move at all, and if it drops, something
rewrote a dated artefact.

## Out-of-scope

- **`docs/reviews/` and `docs/research/`** — dated artefacts, per §7, on ADR 0125's 2026-12-02 reasoning.
  This file's own fenced instrument falls inside this exclusion, including the dead path in its header
  comments.
- **`docs/roadmap/`** — gitignored; a fresh clone cannot see it, sweep it, or measure having swept it. The
  reasoning is ADR 0125's 2026-12-02 amendment's, and it is a measurement, not a judgement.
- **Symbols beside live paths** — limitation (a). Not a scope decision, a boundary.
- **A CI guard** — refused. ADR 0125 §4 declines one for hash citations on grounds that transfer verbatim
  here, and adds a revisit condition: build one only if a second sweep finds new dead anchors *after* the
  rule is unambiguous. This file and the amendment are that disambiguation. Nothing under `scripts/` or
  `.github/` is added by this task, and the gate here is a **manual instrument run**, not a check that can
  redden a build.

## What the fixers get from this file

The **139** gate sites in **41** files, listed per file in §3 with the engine-side load of the other 37 files
so a fixer can see what it is *not* asked to touch; the spelling rule in §2 with the two rejected rescues
and their measured failure counts; the exemption list in §5 with every site named; and the `BOTH` rule in §4.
The instrument is the arbiter and it is re-runnable in one command. Where this file's prose and a re-run
disagree, **the re-run is right at the rev it was taken and this file is stale** — that is what
`last-verified:` is for, and it is why every figure here names the HEAD it was measured at.

## 9. Post-fix residual, measured at the close of the sweep

**Re-measured at `75d62aea`** on `feature/adr-symbol-anchor-sweep` — Task 1's instrument commit plus all four
wave-2 fix commits (`1166c1d7` slice A, `440b5f9f` current-context docs, `5243948c` slice B, `44124191`
features/agents/glossary), merged as merge commits — with the pin read again at this HEAD from
`src-tauri/Cargo.toml` and confirmed against the repo-root `Cargo.lock`: `fulcrum-harness` **0.12.1**, the same
pin §3 was measured against, so every figure below is comparable to §3 without a normalization step. The
command is the §1 one, unchanged, with no arguments:

```sh
bash /home/daniel/.cache/agent-plans/adr-symbol-anchor-sweep/anchors.sh
```

### The two tables, side by side

| Measure | §3 pre-fix (at `11109433`) | Here, post-fix (at `75d62aea`) |
|---|---:|---:|
| Anchors read | 2,633 → **2,642** with §1's own append | **2,787** |
| `BOTH` | 1,001 | **1,038** |
| `DESKTOP` | 758 → 761 | **774** |
| `CRATE` — resolves at its full path in the crate | 284 | **487** |
| `CRATE_BASENAME` — in the crate by basename only | 368 | **256** |
| `NOWHERE` | 222 | **232** |
| **Engine-side** | 652 → **657** with the append | **743** |
| Engine-side distinct tokens | 213 | **213** |
| Files with engine-side anchors | 78 | **77** |
| **The gate** | 139 → **140** with the append | **17** |
| Files with engine-side anchors but gate 0 | 37 | **68** |

The class block still sums to `anchors read` exactly (1,038 + 774 + 487 + 256 + 232 = 2,787), which is the same
completeness check §3 ran. The post-fix column is taken **after** this task's `AGENTS.md` edits landed, which is
why it reads 2,787 where the same command reads 2,785 with `AGENTS.md` at its pre-task text — the +2 are the two
`src/lib.rs` tokens §10(f) explains, both `BOTH`, both gate 0. **`CRATE` rose 284 → 487 while
`CRATE_BASENAME` fell 368 → 256, and that swap is the third visible sign the fix worked**: a re-anchor spells
the crate path in full, so the token stops being a basename guess and starts resolving at its own address.

**Engine-side went UP by 91 (652 → 743) while the gate fell by 122 (139 → 17, or 123 against the 140 that
includes Task 1's own append), and both directions are the fix working.** A re-anchor
that replaces a desktop spelling with a crate-relative one (`fulcrum:src/…`, `src/…`) moves an anchor *into*
the engine-side population — it now resolves, in the crate, at its full path — while removing it from the gate.
A gate site becoming engine-side is the intended outcome; the gate is the defect count, engine-side is not.

**Per directory** (the same pair-that-produced-it warning §3 carries applies verbatim to these four rows):

| Directory | Files (pre → post) | Engine-side (pre → post) | Gate (pre → post) |
|---|---:|---:|---:|
| `docs/decisions/` | 51 → 50 | 311 → 400 | **61 → 14** |
| `docs/features/` | 23 → 23 | 328 → 330 | **76 → 3** |
| `docs/agents/` | 3 → 3 | 10 → 10 | **1 → 0** |
| `CONTEXT.md` | 1 → 1 | 3 → 3 | **1 → 0** |
| `AGENTS.md` | 0 → 0 | 0 → 0 | **0 → 0** |
| `README.md` | 0 → 0 | 0 → 0 | **0 → 0** |
| **Total** | **78 → 77** | **652 → 743** | **139 → 17** |

**How the 122 went.** 31 files were cleared to gate 0 outright and 2 files (`0034`, `0100`, one site each) left
the engine-side population altogether — 119 sites — and the 9 files that still carry sites netted −3: within
them the fixes removed **8** sites and the amendments **minted 5**. That −3 is the honest headline of the
recipe, so it is spelled out: the recipe's own step 7 requires the corrected clause to be quoted **verbatim**,
and a verbatim quote of a clause that cited a moved path is itself a desktop-shaped anchor. Four files carry
exactly that shape — one inherited body site plus one amendment quote each (`0066`, `0068`, `0122`,
`issue-96-temp-dir-known-gaps`), and `0125`'s single site is Task 1's own quoted example, already predicted in
§8. A recipe that demands the evidence be quoted before it is corrected *mints gate sites by design*, and the
count that closes the corpus is the one with those quotes named, not a total of zero.

### The 17 survivors, every one with its reason

| File:line | Token | Why it is here |
|---|---|---|
| `0091…:39` | `crates/fulcrum-core/src/worker_types.rs` | Inherited shipped body text, byte-identical to `main`. Protected by this ADR's own 2026-11-09 amendment (lines 139–142: *"deliberately left alone… fulcrum's own rename commit preserved all 22"*) and re-adjudicated by its 2026-12-03 amendment at 189–197. |
| `0091…:41` | `src-tauri/src/agent/worker/core.rs` | Inherited shipped body text. The only survivor of the four that is **not** a `crates/…` token, and therefore the only one needing its own ruling — it has one, in the same file at 198–202: *"left standing for the other reason: it is shipped text whose location claim this amendment retires above, and `docs/decisions/` is append-only."* |
| `0091…:50` | `crates/fulcrum-core/src/harness/loop.rs` | As `:39` — decided class, same two amendments. |
| `0091…:88` | `crates/fulcrum-core/src/boundary_pins.rs` | As `:39` — decided class, same two amendments. |
| `0060…:32` | `agent/childproc.rs` | Inherited shipped text, byte-identical to `main`, inside the 2026-10-23 amendment. Its own sentence already satisfies the new `AGENTS.md` rule: it says these addresses *"are as-authored and are no longer paths in this checkout"* and gives the crate's current `src/childproc.rs` beside it. |
| `0060…:34` | `agent/tools/exec/tests/bash.rs` | As `:32` — same sentence, same ruling, crate address (`src/tools/exec/tests/bash.rs`) named in the same breath. |
| `0066…:13` | `src-tauri/src/agent/harness/launch.rs` | Inherited append-only original. Its mechanism claim is retired by this ADR's 2026-12-02 amendment below it, which quotes the clause verbatim (that quote is `:51`). |
| `0066…:51` | `src-tauri/src/agent/harness/launch.rs` | **Verbatim blockquote** of the clause that amendment corrects — recipe step 7. |
| `0068…:24` | `agent/harness/dispatch.rs` | Inherited append-only original, retired by this ADR's 2026-12-02 amendment. |
| `0068…:42` | `agent/harness/dispatch.rs` | **Verbatim blockquote** of that clause — recipe step 7. |
| `0081…:249` | `agent/tools/sandbox.rs` | **Verbatim quotation of another document's sentence** inside the follow-up table (0064's *"What is genuinely unaffected"* wording). Adjudicated in this same file at 555–563, which states the instrument counts it and that the count is *"expected and correct"*, and which deliberately drops its own backticks so the file's total stays at this one site. 0064 has since been re-anchored at its source. |
| `0122…:101` | `fulcrum/src/config_types.rs` | Inherited shipped *Evidence* paragraph, byte-identical to `main`. Adjudicated in-file at 137–145: the address is dead as an address — lines 181–189 of that crate file now hold `AgentOverrideFields`, verified at the pin — while the file still records the reason as a `## MOVED OUT` section. Substance survives, tense does not. |
| `0122…:133` | `fulcrum/src/config_types.rs` | **Verbatim blockquote** of that Evidence paragraph ("The Evidence paragraph, quoted:"). |
| `0125…:577` | `agent/harness/loop.rs` | **Quoted as the example by Task 1's own amendment** — the canonical instance of the defect the rule is about, predicted in §8 as the one site a complete fix leaves behind. |
| `issue-96…:175` | `agent/launch.rs` | Inherited §8 bullet, byte-identical to `main`, left standing by this file's 2026-12-04 amendment. |
| `issue-96…:321` | `agent/launch.rs` | **Verbatim quote** («…»-delimited) of that bullet — the amendment states it is kept *"backticks and all, because a quotation that has been tidied is no longer evidence"*. |
| `subagent-sessions.md:5` | `src-tauri/src/agent/worker/manager.rs` | Inherited front-matter `verified-by:`. The token is the subject of the sentence that carries it: that sentence asserts the path is gone from the body, that the body greps **0** for it (re-verified here: body occurrences **0**, whole file **1**), and that this single occurrence *"is this assertion quoting the very path it scopes itself to, NOT a regression"*. |

**Nothing here is a genuine miss, so nothing was fixed under this step.** Every one of the 17 was tested against
the three classes the plan admits — inherited append-only original, verbatim quote of the clause an amendment
corrects, dated historical coordinate — and each was found in one, with the adjudication written *in the file
that carries it* in 15 of the 17 cases (the two `subagent-sessions` and `0125` sites are adjudicated by their
own sentences and by §8 respectively). Two partitions of the same 17 are worth keeping apart, because they are
not the same cut. **By provenance: 12 sites are byte-identical lines inherited from `main`** — verified
programmatically against `git show main:<file>`, not by eye — **and 5 are text this branch's own amendments
minted** (`0066:51`, `0068:42`, `0122:133`, `0125:577`, `issue-96:321`). **By purpose: 7 exist only to name a
dead path** — those same 5, plus `0081:249` and `subagent-sessions:5`, which are inherited lines that are also
quotations. The two sets overlap on exactly those two, so 12 + 7 − 2 = **17**, and the residual table below
subtracts the purpose-cut, not the provenance-cut.

### The residual, both ways

| Population | Count |
|---|---:|
| **Raw gate total, in-scope corpus** | **17** |
| Of which quote a dead path in order to name it (the 7 above) | 7 |
| **Gate total excluding those** | **10** |
| Of which are append-only originals a dated amendment retires below them | 10 |
| **Actionable residual** | **0** |

**The criterion is the middle figure, 10, not the raw 17** — a site whose token exists only so the sentence can
name the dead string is correct prose that cannot be written any other way, and counting it as a defect would
grade the fix down for obeying the recipe. The 10 that remain are not defects either: each is the shipped
original whose claim a dated amendment corrects underneath it, which is the append-only rule doing what it was
instituted to do. **A report of 0 here means the run excluded the quotes and did not say so; a report of 17
means nothing was fixed; the honest pair is 17 and 10, with the 17 itemised.**

### Exempt-corpus exposure, re-measured at this HEAD

Same invocation shape as §7, so the two numbers are comparable — this is the only difference between them and
the figures above:

```sh
bash /home/daniel/.cache/agent-plans/adr-symbol-anchor-sweep/anchors.sh docs/reviews docs/research
```

| Measure | §7 pre-record (before this file existed) | §7 self-inclusive (Task 1, at `11109433`) | **Here, before §9 landed** | **Here, with §9 + §10 in the tree** |
|---|---:|---:|---:|---:|
| Anchors read | 3,562 | 3,617 | **3,617** | **3,665** |
| `BOTH` | 1,690 | — | **1,707** | **1,720** |
| `DESKTOP` | 814 | — | **814** | **814** |
| `CRATE_BASENAME` | 464 | — | **481** | **494** |
| `CRATE` | 268 | — | **276** | **289** |
| `NOWHERE` | 326 | — | **339** | **348** |
| **Engine-side** | **732** | 757 | **757** | **783** |
| Engine-side distinct tokens | 251 | — | **256** | **263** |
| Files with engine-side anchors | 34 | — | **35** | **35** |
| **Desktop-shaped (the gate shape)** | **101** | **117** | **117** | **135** |

**Task 1's self-inclusive figure reproduces exactly — 3,617 / 757 / 117 — and this file's own contribution was
still the 55 / 25 / 16 §7 recorded: 4 inside the fenced instrument and 12 prose sites quoting a dead path to
name it.** The class-level rows move a little between the pre-record column and that one (`BOTH` +17,
`NOWHERE` +13, `CRATE_BASENAME` +17) because the pinned crate is one release further along than the tree §7's
class rows were read against, and the gate total does not move at all — which is the point: **the exempt pair
did not move under the four-wave branch.** The 117 sit in 14 files, led by the three 2026-10 review reports
(21 / 18 / 16) and this file (16). The last column is this task's own §9 and §10, and it is the only column
that moved — see the note under the table.

**State the scope decision plainly: the exemption is a scope decision, not a claim that the corpus is small.**
The exempt pair reads **3,617** anchors against the in-scope corpus's **2,787** — 30 % more anchors than
everything the sweep was pointed at — and holds **117** desktop-shaped anchors against the in-scope gate's
**17**, i.e. **seven times** the defect population the entire four-wave branch was built to close (eight times
on the self-referential 135 in the last column). Anyone who
read "17 remaining" as "the problem is nearly over" has folded the two directory pairs into one number, which
is ADR 0125 §7's silently-widened scope wearing this branch's own figures. The reason for the exemption is
§7's, unchanged: these are dated artefacts, and rewriting one to tidy a count falsifies the artefact.

**And this section adds to that number, by design — read the 117 as a floor, not a target, and here is the
measured cost of the section that says so.** §9's survivor table names all 17 dead tokens in backticks, because
a survivor list that paraphrased its own tokens could not be checked against the instrument's output. Re-run
after this section landed, the same command reads **3,665 / 783 / 135** — this file alone now reads **103
anchors, 51 engine-side, 34 gate sites**, i.e. the 55 / 25 / 16 §7 recorded plus **+48 / +26 / +18** from §9 and
§10. **The in-scope corpus is untouched by any of it — 2,787 / 743 / 17 before and after, because this file
lives in the exempt pair.** So the two figures a reader should quote are different things and the record keeps
them apart: the **criterion** is the in-scope pair (17 raw / 10 excluding the quotes), and the exempt pair's
135 is this document and thirteen dated reports naming paths they are not being asked to fix. §8 warned that a
later reader must not read 117 as a regression against 101; the warning generalises — **any figure taken from
`docs/research/` moves when the record naming the dead paths is extended, and that is the record working.** If
this file's own footprint ever needs to stop growing, the fix is to drop the backticks from the survivor table
the way `0081` and `0091` did in their own amendments, not to stop naming the paths.

## 10. Three limitations this task found by measuring, not by reading

The letters continue §6's list, so a reference to (f), (g) or (h) reads alongside (a)–(e) and not instead of it.

**(f) A `BOTH` classification can be produced by two files, neither of which is the one the sentence means.**
`AGENTS.md` cited the `tauri-build` `cargo:warning=` site as `src/lib.rs:939-941`. The instrument reads that
token `BOTH` and gates it **0**, and both of its reasons are accidental: `src-tauri/src/lib.rs` exists, so the
`src-tauri/src/$rel` candidate in the desktop loop fires, and the pinned crate's `src/lib.rs` exists, so the
crate side fires too. The sentence's actual referent is in **neither** tree — it is `tauri-build`'s own
`src/lib.rs:939-941`, in the cargo registry, where `should_static_link_vc_runtime` prints exactly that warning
at 941 (verified at the pinned `tauri-build` 2.7.2). The two files that rescued the token are both wrong
targets: `src-tauri/src/lib.rs:939` is the closing `);` of an unrelated magic-link test
(`the_magic_link_resolves_from_inside_a_running_process`, which asserts `/proc/self/exe` resolves; the key-focus
cluster in that file begins three lines later, at the `// ── The platform gate` rule),
and the crate's `src/lib.rs` is 299 lines long and has no line 939 at all. So the shape to record is **a
desktop-intended token can be rescued by a crate basename in a different directory — and the token can then be
about a third tree entirely, which no two-root instrument can see.** The token is now spelled
`tauri-build/src/lib.rs:939-941` with an explicit "NOT a path inside this repo", which is honest prose although
it still classifies `BOTH` by the same fallback (the crate index holds `…/tauri-build-2.7.2/src/lib.rs` under no
path, but `src-tauri/src/lib.rs` still fires the desktop basename, and the version-prefixed spelling is the
reader's instruction about which tree to open). Measured cost of the disambiguation: `AGENTS.md` reads **20 →
22** anchors and `BOTH` **11 → 13**, gate **0 → 0**. The same fallback fires on `src/config.rs`
(`docs/decisions/0038…:140`), where `src-tauri/src/config.rs` exists and the crate's `src/config.rs` does not —
that one is a genuine desktop file and needs nothing, which is the point of the row: the fallback is
indistinguishable from a correct hit without reading the sentence. (`src/config.rs` lands `BOTH` /
`DESKTOP-SHAPED` — the desktop hit is exact at `src-tauri/src/config.rs` and the crate hit is a basename match on
`mcp/config.rs` / `web/config.rs`, since the crate has no `config.rs` at its root — and `BOTH` is never gated, so
it is correct by accident in the opposite direction from `src/lib.rs`. Both rows are why the rule in `AGENTS.md`
asks for the tree in the sentence rather than trusting a resolution.)

**(g) `NOWHERE` is a real population and it is bigger than the gate — 232 anchors, 82 distinct tokens, 63
files.** The instrument reports it and the sweep never touched it, by scope: `NOWHERE` means the token resolves
in neither root, so it is not an engine-misattribution and not this branch's defect class. It is not nothing.
Measured composition of the 232, by distinct token: **50** anchors are the `storage/db.rs` family
(`storage/db.rs` ×29, bare `db.rs` ×21 — the file was split into `storage/db/` by the ADR 0113 mirror-test
work and the docs kept citing the pre-split path), **37** are frontend files that no longer exist (18 distinct,
`src/lib/errors.ts` ×12 the largest, verified deleted at `de88a2d8`), **37** are bare-extension prose artifacts
(`.rs`, `.ts`, `.tsx`, `.test.tsx`, `.d.ts` — §6(e)'s class, already known), **34** are upstream-dependency
paths that were never in this repo (`tao-0.37.1/…`, `tauri-2.12.2/…`, `dirs-6.0.0/…`), and the remainder is a
long tail of one- and two-occurrence tokens. A further **21** anchors are bare basenames that canonicalize to
no single file, so they cannot be counted as files at all without a human reading the sentence. The follow-up
card carries this population; it is a **different root cause** — files deleted or renamed inside this repo, not
files that moved into the pinned crate — and ADR 0125 §7's warning is exactly why it is not folded into the
figures above: *"a percentage quoted outside the directory pair that produced it is a number whose scope has
been silently widened."*

**(h) The gate's shape test is prefix-driven, so a token with *no* recognised prefix escapes by the default
branch rather than by a decision.** The classifier's `case` names the desktop-shaped spellings — `src-tauri/…`,
`agent/…`, `crates/…`, `fulcrum*`, `origin/*` — and treats `src/…` and `fulcrum:src/…` as crate-relative
*after consulting the filesystem*; anything else falls through to the permissive default and is never gated.
Measured at this HEAD, the population sitting in that fallthrough is **592 anchors, 131 distinct tokens, 70
files** — of which **326 anchors / 77 tokens** are multi-segment crate-module spellings (`worker/core.rs` ×28,
`harness/loop.rs` ×23, `harness/launch.rs` ×17, `web/tools.rs`, `mcp/http.rs`, …) and **266 anchors / 54
tokens** are bare basenames. **This is not a defect population and it is not being claimed as one.** A token
like `harness/loop.rs` is not a desktop spelling — the desktop path was `agent/harness/loop.rs`, which *is*
gated — and it does resolve inside the pinned crate, so the reader who follows it finds the file; what they
cannot do is open it from the repo root, which is the same property §6(b) records for directory tokens. What is
worth writing down is the *mechanism*: those 326 escape because no `case` branch named their prefix, not
because anyone ruled on them, and the difference matters only if the gate is ever widened. Treating every
unprefixed multi-segment token as desktop-shaped would move the gate **17 → 343** at this HEAD and would have
moved every fixer's acceptance criterion after they had already worked to it — which is exactly the posture §6(d)
takes toward the `BOTH` blind spot, and for the same reason: **a shared instrument does not change its own
acceptance criterion mid-plan.** If it is ever widened it is widened as its own change with the new totals
stated first. `AGENTS.md`'s new rule pushes new prose the other way anyway — it tells an author to name the tree
in the same sentence, and the two spellings that do that (`src/…`, `fulcrum:src/…`) are the ones the classifier
already resolves against the filesystem.

## 11. Post-ship review corrections (2026-12-03)

Five defects found by re-measuring this branch's own output after the six tasks closed — two passes of review,
three in the first round and two arithmetic findings in the second. All five are prose this branch wrote, so
none is shipped text and no append-only rule or ADR 0125 carve-out applies.

| Site | What was wrong | Verified truth |
|---|---|---|
| `AGENTS.md` + §10(f) | Called `src-tauri/src/lib.rs:939` *"the closing brace of an unrelated key-focus test"* | 939 is the `);` closing an `assert!` inside `the_magic_link_resolves_from_inside_a_running_process` (a `/proc/self/exe` test, `#[cfg(target_os = "linux")]`); the brace is 940 and the key-focus cluster starts at 942 |
| `task-board-known-gaps.md` | This sweep re-anchored `note: None` to `exec/mod.rs`, a file that exists but does not contain it | The only desktop `note: None` is `exec/board.rs:254`, inside `move_task` (§6(a) carries the shape) |
| The instrument + its fenced copy | `CRATE="$(…)"` clobbered a caller-exported `CRATE`, so the script's own `export CRATE=…` advice could never work | `${CRATE:-$(…)}`; verified both that an exported path now survives an unfetched pin and that the exit-1 refusal still fires with nothing supplied |
| `0030-file-access-policy.md` (heading + body) | Transposed the shipped pair as **13 numbered / 12 bare-word**, then asserted the relationship between the two figures had *"inverted"*, and that *"none of them is the site the sentence names"* | The shipped text says **12 numbered / 13 bare-word** (and repeats it verbatim in the blockquote). 12 < 13 and the new 25 < 30, so the direction is unchanged — the gap **widened** from one line to five. And `tools/sandbox.rs` **is** still one of the four line-broken sites, which the very next paragraph already said correctly |
| §7 "For scale" | Two sums were wrong (4,667 and 4,681) and the paragraph claimed the exempt pair holds **more** desktop-shaped anchors than the in-scope gate while quoting 101 against 139 — its own "73 %" refutes the comparison | 3,562 + 2,633 = **6,195**; 3,617 + 2,642 = **6,259**. The exempt pair holds **fewer** desktop-shaped anchors (101 < 139); the defensible size claim is the **engine-side** one, 732 against 652 (757 against 657 self-inclusive), which is what the paragraph now argues |

The instrument row is recorded separately because **the instrument and its fenced copy in this file are kept
byte-identical** — that is what "verbatim" claims here — so a fix to one is a fix to both, and the equivalence
was re-checked by string comparison after the edit, not assumed. The instrument's figures are unchanged by any
of the five edits: 2,787 anchors read on the pre-merge tree (2,823 after merging `origin/main`, the difference
being PR #243's own prose), gate 17, `AGENTS.md` 22 anchors / gate 0.

The first two share a mechanism worth naming, because it is the card's own subject: a line was verified and
the **thing around the line** was not. 939 was looked at, its enclosing test was not. `exec/mod.rs` was
test-`-f`'d for existence, its contents were not. Both produce an anchor that is *plausible and wrong*, which
ADR 0125's amendment argues is worse than one that is visibly dead.

The last two share a different mechanism, and it is the same failure one level up: a **figure was transcribed
instead of derived**. 13/12 was the shipped pair read back in the wrong column, and the word "inverted" was
then chosen to fit the transposed pair — a conclusion reverse-engineered from a bad number rather than read off
the tree, which is why it collided with the paragraph three lines below it that had re-derived the sites
correctly. The two sums were written as prose numerals and never added. Both were caught by a reviewer doing
arithmetic, not by an instrument, and nothing in the bar can catch their like: **no test reads `docs/`, and a
sum inside a sentence is not a path anchor**, so it is invisible to the instrument that exists. The mitigation
for this class is not a better instrument — it is that any figure written into durable prose is produced by a
command that is printed beside it, which is the rule §7 already states and which these two rows broke about
themselves.
