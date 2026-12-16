#!/usr/bin/env bash
#
# Fail if the app's version and the ENGINE FAMILY's version disagree.
#
# ─────────────────────────────────────────────────────────────────────────────
# WHAT THIS GUARD POLICES, AND WHY IT READS THE LOCKFILE
# ─────────────────────────────────────────────────────────────────────────────
#
# The app's version is written in three places — package.json,
# src-tauri/Cargo.toml, src-tauri/tauri.conf.json — and no build step ties them
# together, so a bump that misses one is invisible until a shipped bundle
# announces the old number. This check makes that PR fail instead.
#
# On a tag push there is a fourth version, and the three files agreeing with
# each other says nothing about it: tag `v0.1.1` over files that all say `0.1.0`
# publishes an updater manifest whose `version` every installed client rejects
# via `requireSignedVersion` — the device is told an update exists, downloads it,
# and refuses to install it, on every future check. `--tag` folds the tag into
# the same agreement.
#
# The engine family is a FIFTH subject, and it is read from `Cargo.lock` rather
# than from the root manifest's `[workspace] members`. It used to be enumerated
# as seven path-dep members vendored into the tree; those members are gone, the
# family is now six crates.io registry dependencies of `src-tauri`, and the lock
# is where cargo records what it actually resolved. The rule the guard keeps is the
# one it always had: the family resolves to ONE version, and the manifest's pins
# agree with it. See `check_engine_versions_agree` below for the field
# (`source`) that decides which blocks are judged, and why judging "every block
# named archimedes-*" would be red on a tree that is not broken.
#
# Usage: check-versions.sh [repo-root] [--tag vX.Y.Z]   (root default: .)
#
# ⚠ DURABLE LESSON FOR WHOEVER EDITS THE COMMENTS IN THIS FILE NEXT: three review
# rounds in a row have produced the same defect here — a comment naming the right
# VERDICT and the wrong MECHANISM. Round 1 said 11e reddened because "the caret
# comparison catches it by accident"; round 2 said the caret branch "extracts
# `want_major="^0"`"; both were false. On the tree those rounds reviewed,
# `pin_of` rewrote a caret to `*` before the branch test and the `*` arm skipped
# the comparison, so no caret ever reached that code — that rewriting is gone
# now, and the refusal arm in assertion 3 is what judges a caret instead. What
# survives the fix is the lesson: every verdict those comments reached was
# correct, and every mechanism they named was invented.
#
# So: DO NOT WRITE A SENTENCE ABOUT HOW THIS GUARD WORKS UNTIL YOU HAVE READ THE
# FUNCTION THAT DOES IT. If you cannot verify a mechanism by reading the code
# path, describe the OBSERVABLE BEHAVIOUR instead — "exits 0", "prints this",
# "is silent" — and leave the internals out. An observable claim can be checked
# by running the script on a fixture; an invented mechanism cannot be checked at
# all, and it is the kind of error that survives review because it sounds
# plausible and points at a real function name.

set -euo pipefail

usage() {
  echo "usage: $(basename "$0") [repo-root] [--tag vX.Y.Z]" >&2
}

tag=""
repo_root=""

# `--tag` is an OPTION, not a second positional: the CI call site is
# `check-versions.sh --tag "$GITHUB_REF_NAME"` run from the repo root, so the
# root keeps its default and the flag has to be recognisable in either order.
while [[ $# -gt 0 ]]; do
  case "$1" in
    -h | --help)
      usage
      exit 0
      ;;
    --tag)
      # A `--tag` with nothing after it must not degrade into "no tag was
      # requested" — the release job would pass while checking nothing.
      if [[ $# -lt 2 || -z "${2:-}" ]]; then
        echo "error: --tag requires a value (the git tag, e.g. v0.1.1)" >&2
        usage
        exit 1
      fi
      tag="$2"
      shift 2
      ;;
    --tag=*)
      tag="${1#--tag=}"
      if [[ -z "$tag" ]]; then
        echo "error: --tag requires a value (the git tag, e.g. v0.1.1)" >&2
        usage
        exit 1
      fi
      shift
      ;;
    -*)
      echo "error: unknown argument: $1" >&2
      usage
      exit 1
      ;;
    *)
      if [[ -n "$repo_root" ]]; then
        echo "error: unexpected argument: $1" >&2
        usage
        exit 1
      fi
      repo_root="$1"
      shift
      ;;
  esac
done

repo_root="${repo_root:-.}"

if [[ ! -d "$repo_root" ]]; then
  echo "error: repo root is not a directory: $repo_root" >&2
  usage
  exit 1
fi

# jq is preinstalled on the ubuntu runners and present on dev machines, but a
# bare "jq: command not found" from inside a command substitution reads like a
# broken manifest rather than a missing tool.
if ! command -v jq >/dev/null 2>&1; then
  echo "error: jq is required to read the JSON version fields (install it: apt-get install jq / brew install jq)" >&2
  exit 1
fi

pkg_file="package.json"
cargo_file="src-tauri/Cargo.toml"
conf_file="src-tauri/tauri.conf.json"

# Reads the version out of one file, in that file's own notation. A missing file
# or an empty extraction is reported as itself and returns 1 — a half-written
# manifest and a version disagreement need different fixes, so they must not
# collapse into the same message.
read_version() {
  local rel="$1"
  local abs="$repo_root/$rel"

  if [[ ! -f "$abs" ]]; then
    echo "error: version file is missing: $rel" >&2
    return 1
  fi

  local value
  if [[ "$rel" == "$cargo_file" ]]; then
    # Line-anchored, so the package's own `version` is the only thing that can
    # match — dependency versions are written `name = "…"`, never at line start.
    value="$(sed -n 's/^version = "\([^"]*\)".*/\1/p' "$abs" | head -n1 || true)"
  else
    # `jq -r` prints the string "null" for an absent key, and exit 0 doing it —
    # `// empty` keeps that literal out of the comparison, and a non-object or
    # unparseable file surfaces as "no version" rather than a bogus match.
    value="$(jq -r '.version // empty' "$abs" 2>/dev/null || true)"
  fi

  if [[ -z "$value" ]]; then
    echo "error: no version found in $rel" >&2
    return 1
  fi

  printf '%s\n' "$value"
}

if ! pkg_version="$(read_version "$pkg_file")"; then exit 1; fi
if ! cargo_version="$(read_version "$cargo_file")"; then exit 1; fi
if ! conf_version="$(read_version "$conf_file")"; then exit 1; fi

# ── The engine family must agree on ONE version ──────────────────────────────
#
# The engine family must resolve to ONE version. That is the job this check has
# always had, and it survives the move to crates.io. What changed is WHERE the
# family is read from.
#
# It used to enumerate `[workspace] members` from the root manifest and filter to
# `crates/*`. That enumeration had one subject and only one: the engine was seven
# path-dep members, and a path dependency resolves by PATH and never by version,
# so two members that disagreed still compiled, still passed every test, and
# still shipped. The drift was invisible until something read the numbers out
# loud.
#
# The engine now comes from crates.io as six registry dependencies of `src-tauri`
# (`src-tauri/Cargo.toml:158-163`, all `=0.12.12`), so the manifest member list
# is no longer the family — `crates/` is gone from the workspace and the members
# list holds one entry, `src-tauri`. The family is read from `Cargo.lock`, which
# is where cargo records what it actually RESOLVED: each `[[package]]` block
# carries the name, the version, and — the field that decides everything below —
# a `source =` line for a registry package and no `source` line for a path dep.
#
# ⚠ THE `source` TEST IS THE ANTI-REGRESSION HALF, AND IT IS THE SAME FIELD
# `check-lock-yanked.sh:263-282` keys on. A guard that counted harness blocks by
# NAME would pass over a tree that silently reverted to path deps: the names are
# identical either way, only `source` differs. Measured on this checkout, the
# lock distinguishes the two cases with no manifest read at all — every registry
# block carries `source`, every workspace member's own block does not.
#
# ⚠ WHICH BLOCKS ARE JUDGED, AND WHY THAT IS NOT "EVERY BLOCK NAMED
# archimedes-*". The lock can legitimately hold two blocks with one name at
# different origins: a workspace member's own block (no `source`) and the
# registry block cargo resolved for the same name. Mid-chain — the vendored tree
# still a workspace member — the lock carries BOTH for each of the six sub-crates
# plus the unsuffixed umbrella: 13 harness blocks, seven of them path deps the
# removal deletes. A rule of "every harness block must carry `source`" is red on
# that tree and green on nothing, so it is not the rule; neither the tree nor the
# guard is broken there.
#
# The rule that is correct at both ends: the guard judges the blocks that
# SOMETHING RESOLVES TO. Those are the ones whose absence, or whose path shape,
# would be the regression, and they are enumerable without guessing:
#
#   * every `archimedes-codes-harness*` REQUIREMENT in `src-tauri/Cargo.toml` —
#     the app's own six pins — and
#   * every `archimedes-codes-harness*` entry in a `dependencies` list of the
#     lock, which is how the engine's crates name each other, plus the
#     manifest-shaped requirement lines a workspace member's lock block carries.
#
# A block nothing resolves to is a stale lock entry the removal deletes, not a
# regression, so it is neither judged nor refused — but it is not SILENT either:
# its name is printed, so a reader can see what the guard chose not to judge and
# why. A block SOMETHING resolves to must exist, must be a
# registry block, and must carry one version the whole family shares.
#
# The app's OWN version (package.json / src-tauri / tauri.conf.json) is a
# SEPARATE line and is deliberately NOT compared to the engine's: the app is on
# its own first-release line (0.1.0) and the engine family carries its own
# numbering from when it was a published crate. Comparing them would force two
# unrelated version histories to move together.
#
# ⚠ THIS RUNS BEFORE THE THREE-FILE COMPARISON BELOW, ON PURPOSE. The engine
# refusal used to fire after it, which meant a tree with a broken engine family
# could still print `versions match: 0.1.0` and exit 0 — the guard would have
# been decoration on the one path CI cares about most. Firing first makes the
# engine family a gate on the whole check, which is what a release job needs:
# with `--tag` the tag comparison is the LAST thing that runs, so a family that
# cannot be resolved cannot be released at all.

# The family's name prefix, spelled once. The lock's dependency entries name a
# crate as `"name version (source)"`, so a token is split on every character
# that cannot appear in a crate name and the first token with this prefix is the
# crate; the token after it is the version cargo resolved, or `*` when the entry
# carried none.
HARNESS_PREFIX='archimedes-codes-harness'
HARNESS_FLOOR=6
HARNESS_MANIFEST='src-tauri/Cargo.toml'
HARNESS_UMBRALLA="$HARNESS_PREFIX"

# Emits `block|<name>|<version>|registry|<path>|<source>` for every `[[package]]`
# block that names a version and a package whose name starts with the prefix,
# and `req|<owner>|<dep>|<version>` for every `archimedes-codes-harness*`
# requirement found in a block — in its `dependencies` list, or, for a workspace
# member whose manifest lives in the same tree, as a dependency key on the block
# itself.
#
# A lock is a flat list of blocks, so name and version have to be paired INSIDE
# one block or `serde`'s version can be read onto `serde_json`'s name. That is
# the same reason `check-lock-yanked.sh:263-282` uses awk rather than a regex
# over the whole file, and this scanner is that idiom extended, not a second
# parser: same `flush()` on the block boundary, same `name` / `version` /
# `source` keying, same pair-inside-one-block rule.
#
# ⚠ The requirement rule deliberately reads a block's OWN `archimedes-* = "…"`
# key lines as well as its `dependencies = [` list. A workspace member's lock
# block records only what cargo resolved for it, never the manifest requirement
# that produced it — so without this the six pins in `src-tauri/Cargo.toml`
# would be invisible to the lock scan, and the manifest↔lock assertion would
# have nothing on the lock side to compare against. `src-tauri`'s block is read
# the same way, which is what makes the app's pins checkable without a second
# manifest parser over the lock.
harness_family_scan() {
  local lock="$1"
  [[ -f "$lock" ]] || return 1
  awk -v prefix="$HARNESS_PREFIX" '
    function flush() {
      if (name != "" && ver != "" && name ~ ("^" prefix)) {
        print "block|" name "|" ver "|" (has_source ? "registry" : "path") "|" path "|" src
      }
      if (in_deps) {
        for (i = 1; i <= nreq; i++) print "req|" reqowner "|" reqname[i] "|" reqver[i]
      }
      name = ""; ver = ""; has_source = 0; in_deps = 0; nreq = 0
      reqowner = ""; path = ""; src = ""
    }
    function add_req(d,    n, tok, i) {
      n = split(d, tok, /[^A-Za-z0-9_.+-]/)
      for (i = 1; i <= n; i++) {
        if (tok[i] ~ ("^" prefix)) {
          nreq++; reqname[nreq] = tok[i]; reqver[nreq] = (i < n ? tok[i + 1] : "*"); return
        }
      }
    }
    function add_req_line(line,    body) {
      # A manifest-shaped name/requirement line inside a lock block. The owner
      # is the block itself; the requirement is the first quoted string on the
      # line, which is cargo notation for a version requirement. The optional
      # quote around the key is a literal in a bracket expression, not an
      # escape: bash scans a single-quoted word for the closing quote only, so
      # a backslash-escaped quote anywhere in this program would end the word
      # early and the rest of it would be parsed as shell.
      reqowner = name
      body = line
      if (match(body, /^[[:space:]]*["]?/)) body = substr(body, RSTART + RLENGTH)
      if (match(body, /["]?[[:space:]]*=/)) body = substr(body, 1, RSTART - 1)
      if (body ~ ("^" prefix)) {
        nreq++
        reqname[nreq] = body
        reqver[nreq] = "*"
        if (match(line, /"[^"]*"/)) reqver[nreq] = substr(line, RSTART + 1, RLENGTH - 2)
      }
    }
    /^[[:space:]]*\[\[package\]\]/ { flush(); next }
    /^[[:space:]]*dependencies[[:space:]]*=[[:space:]]*\[/ { in_deps = 1; next }
    /^[[:space:]]*\[/ { flush(); next }
    in_deps { if (match($0, /"[^"]*"/)) add_req(substr($0, RSTART + 1, RLENGTH - 2)); next }
    /^[[:space:]]*name[[:space:]]*=/ { if (match($0, /"[^"]*"/)) name = substr($0, RSTART + 1, RLENGTH - 2); next }
    /^[[:space:]]*version[[:space:]]*=/ { if (match($0, /"[^"]*"/)) ver = substr($0, RSTART + 1, RLENGTH - 2); next }
    /^[[:space:]]*source[[:space:]]*=/ {
      has_source = 1
      if (match($0, /"[^"]*"/)) src = substr($0, RSTART + 1, RLENGTH - 2)
      next
    }
    # The `package` key cargo writes for a package resolved from PATH. Recorded
    # because it is the name a stale lock entry points at, and because it is the
    # only field that says WHERE a source-less block came from.
    /^[[:space:]]*package[[:space:]]*=/ {
      if (match($0, /"[^"]*"/)) path = substr($0, RSTART + 1, RLENGTH - 2)
      next
    }
    /^[[:space:]]*"?archimedes-codes-harness[-A-Za-z0-9_]*"?[[:space:]]*=/ { add_req_line($0); next }
    END { flush() }
  ' "$lock"
}

# Emits `pin|<name>|<requirement>` for every `archimedes-codes-harness*`
# requirement in a manifest dependency table, in the manifest's OWN notation.
# Nothing is rewritten to a stand-in any more, so the form that arrives at
# assertion 3 is the form the manifest actually wrote. There are TWO rules and
# they cover every input:
#
#   * `=X.Y.Z` / `==X.Y.Z` — an `=`, an optional second `=`, then a DIGIT — is
#     returned WHOLE, `=` included AND EXACTLY AS WRITTEN, so `==0.12.12` comes
#     back `==0.12.12` and not `=0.12.12`. Both are exact-pin syntax and both
#     are accepted as exact: assertion 3's exact arm strips EVERY leading `=`
#     before comparing, so `==0.12.12` is compared as `0.12.12` against the
#     lock and a healthy tree is not false-refused. The `=` count is NOT
#     normalised, and normalising it was measured to be a defect: the
#     DISAGREEMENT message quotes the pin, so a manifest pinning `=0.12.13`
#     against a lock at `0.12.12` would be reported as `pins "==0.12.13"` —
#     a requirement the author never wrote, sent to an operator to go and
#     find. `commented-version-hides-drift` names the needle that catches it.
#   * EVERYTHING ELSE is returned AS WRITTEN — a literal `*`, a caret, a tilde,
#     a bare `0.12.12`. That is what lets the refusal name the requirement
#     instead of a placeholder: measured on a fixture whose manifest
#     says `^0.12.12`, the guard prints `requires "^0.12.12"`, and it never
#     prints `requires "*"`. A TABLE VALUE is refused too but NOT as written, and
#     this covers a table of EITHER kind — `version` or `path`. The scan below
#     unwraps one quoted string at each END of the value only, so what comes back is
#     the RAW TEXT AFTER THE FIRST `=`: the leading space, the braces and any
#     trailing comma at the far end all stay. Measured, both shapes come back with
#     the space and the braces attached:
#     `core = { version = "=0.12.12" }` returns
#     ` { version = "=0.12.12" }`, and `core = { path = "../harness-core" }`
#     returns ` { path = "../harness-core" }`. Each is refused with the whole
#     table printed as the requirement, and both exit 0 on `main`, which has no
#     refusal at all. "A path" therefore does NOT belong in the as-written list
#     above: a `path` value is refused, just not as written.
#
# So `*` carries exactly ONE meaning here — the manifest wrote `*` — because
# nothing in this function rewrites anything: a literal `*` is the second rule's
# "returned as written", not the output of a test that recognised it, and `**` or
# `*/2.0` come back as `**` and `*/2.0`. Nothing downstream has to guess whether
# a `*` was requested or invented by this scanner. The two rules above add up to
# "= then an optional second `=` then a digit, or comes back as written", and
# note that `==0.12.12` satisfies the first rule but NOT a "starts with
# `=X.Y.Z`" reading of it — which is why the exact arm's strip is `##` and not
# `#`.
#
# THE `=` IS PART OF THE VALUE, AND IT IS NOT DECORATION. Assertion 3 decides
# what to do with a requirement by the form it arrives in: an `=`-prefixed pin is
# compared against the lock as an exact string, and anything not `=`-prefixed is
# refused for not being exact. The form is therefore the only thing in the record
# that says which happens, and this function must not normalise it away. It used
# to strip the leading `=`, which left every exact pin indistinguishable from a
# bare requirement and made a patch-level pin drift pass.
# `check-versions.test.sh` case 11g is the fixture that catches the stripping.
#
# WHAT CLOSED THE CARET GAP, AND WHAT TO READ INSTEAD. A caret requirement used to
# be unreachable here: this function returned `*` for it and assertion 3's `*` arm
# skipped the comparison, so `^99.0.0` against a lock at `0.12.12` printed
# "versions match" and exited 0. That is fixed. The refusal is an arm of assertion
# 3, above the `*` arm, and it reports the requirement as written — see
# `check_engine_versions_agree`. Fixtures: 11h (`^0.12.12` over a lock at
# `0.12.12`, refused on form even though the version would satisfy the lock) and
# `caret-major-refused` (`^0.13.0` over `0.12.12`, the shape that used to print
# "versions match"). This is the place a reader looks for the caret rule.
#
# The table test is written as a bracket-expression literal for the optional
# quote, never as `\"?`: inside the single-quoted awk program below, a
# backslash-escaped double quote ends the shell word early and the remainder of
# the program is parsed as shell. That is not a hypothetical — it cost an hour
# the first time, and the comment in `add_req_line` above is the same warning.
harness_manifest_pins() {
  local manifest="$1"
  [[ -f "$manifest" ]] || return 1
  awk -v prefix="$HARNESS_PREFIX" '
    function pin_of(line,    req, i, ch) {
      req = ""
      # Split on the FIRST `=` and take what follows, because a legal TOML QUOTED
      # KEY carries its own quoted string BEFORE the `=`: reading the first quoted
      # string on the line instead made `"archimedes-codes-harness-core" = "=0.12.12"`
      # return the KEY as the requirement, and the refusal then named a crate name.
      # The table test below admits a quoted key (`"?`), so both shapes are read.
      #
      # THEN THE VALUE IS CLEANED IN THREE STEPS: DROP THE COMMENT, UNWRAP ONE
      # QUOTE LAYER, THEN NORMALISE THE FORM.
      #
      # (1) THE `#` COMMENT IS DROPPED. It used to be left on the line, and that
      # was a hole in the one assertion this function feeds: measured, a manifest
      # reading `archimedes-codes-harness-core = "=0.12.13" # previously "=0.12.12"`
      # against a lock resolving 0.12.12 printed `versions match: 1.2.3` and
      # exited 0 — the version inside the comment was compared and the version in
      # the PIN never was. `main` refuses that same line (exit 1): its `pin_of`
      # takes the QUOTED branch, whose `match(body, /"[^"]*"/)` stops at the
      # closing quote and so never reaches the comment. So leaving the comment on
      # was a regression introduced on this branch, not a limit carried over from
      # `main`. `commented-version-hides-drift` in `check-versions.test.sh` pins
      # the shape.
      #
      # ⚠ WHAT MADE THE OLD BEHAVIOUR WRONG IS NOT THE ORDER OF THIS STEP, AND A
      # READER SHOULD NOT TAKE THE ORDER FOR LOAD-BEARING. It is that the unwrap
      # used to be a single-pass `gsub` over an alternation, which pairs the FIRST
      # `"` it sees with the opening quote on the value: for the fixture above the
      # value came back `=0.12.13" # previously "=0.12.12`, the quote inside the comment
      # stood in as the closing character, and the version in the pin was cut off
      # with it. MEASURED, with the scan in (2) below doing the unwrapping, moving
      # this line to after (2) — or deleting it and letting the trailing-strip
      # `sub` take the comment — leaves the value `=0.12.13` either way, because
      # the scan stops at the OWN closing quote on the value and never reaches the
      # comment. So the comment is dropped here for the reason the fix needs: the
      # comment is not part of the requirement, and a value with a comment on it
      # must read the same as the same value without one.
      #
      # (2) ONE QUOTE LAYER IS UNWRAPED, `"` OR A SINGLE QUOTE, BY AN EXPLICIT
      #     LEFT-TO-RIGHT SCAN AND NOT BY AN ALTERNATION PATTERN. Two reasons,
      #     both measured:
      #   * A single-quoted TOML string is legal and cargo accepts it, and the
      #     alternation it replaced only ever named the double quote. Measured, a
      #     manifest pinning `core` with a single-quoted `=0.12.12` against a lock
      #     at 0.12.12 was REFUSED as not-exact — the value came back with the
      #     leading space and BOTH quotes attached — while `main` exited 0. A
      #     false refusal on a legal manifest is a CI failure nobody earned, so
      #     `single-quoted-exact-agrees` pins the shape.
      #   * `length()` of a `substr()` of a region `match()` just reported is not
      #     trustworthy in gawk 5.4 (measured: a 2-byte region reported
      #     RLENGTH=2, and `length()` of a 1-char `substr()` of it returned 2),
      #     so an implementation that measures the quote run with `length()` and
      #     searches for its closing copy silently fails to strip it. The scan
      #     below compares ONE character at a time with `substr(req, i, 1)` and
      #     never measures a run, so it does not depend on that behaviour. It is
      #     the slower way round on purpose: the shape that works beats the shape
      #     that reads better.
      #     ⚠ AND THE SINGLE QUOTE IS WRITTEN `\047`, NOT LITERALLY, FOR A REASON
      #     THAT HAS NOTHING TO DO WITH AWK: this whole program is ONE single-
      #     quoted shell word, so a literal single quote ANYWHERE inside it — in a
      #     string literal, in a regex, or in a comment — ENDS THE WORD. The
      #     resulting parse error is not local either: it lands on whatever line
      #     follows, so the symptom points away from the cause. The existing
      #     `\"` in this program is the same constraint met the other way round,
      #     and the header comment above `harness_manifest_pins` warns about it
      #     for `\"?`. `\047` is the octal escape for the single quote and is safe
      #     in both grammars.
      #     The scan finds the FIRST quote after the leading whitespace and strips
      #     its closing copy, so a doubled quote is a limit of the strip and not a
      #     wrong exit: `""=0.12.12""` unwraps the OUTER pair and returns
      #     `=0.12.12"`. That is still `=`-prefixed, so assertion 3 takes the
      #     exact arm, strips the leading `=` and compares `0.12.12"` against the
      #     lock — a disagreement, not an acceptance, and the dangling quote is
      #     visible in the message rather than silently compared away.
      #
      # (3) RETURN THE VALUE UNMUTATED. This step removes nothing and tests
      #     nothing: the comment is already gone, one quote layer is already
      #     unwrapped, and the trailing comma and whitespace are already off. What
      #     is left IS the requirement, and it goes out as written — no character
      #     added or removed.
      #
      #     THE FORM TEST IS NOT HERE, AND IT IS NOT SUPPOSED TO BE. Deciding
      #     whether a pin is exact, assertion 3 decides it, and it does so with
      #     `[[ "$pin" != =* ]]`: a pin carrying a leading `=` takes the exact arm,
      #     which strips EVERY leading `=` and compares the rest as a string, and
      #     everything else takes the exact-FORM refusal. `pin_of` deliberately
      #     does not second-guess that, because the value it returns is what the
      #     guard JUDGES and what its messages PRINT, and a form decided here would
      #     be a form the operator never wrote.
      #
      #     ⚠ THE PREVIOUS DRAFT OF THIS COMMENT DESCRIBED A TEST THAT IS NOT IN
      #     THE CODE, and it is worth naming why rather than just deleting the
      #     sentence. An earlier draft normalised the exact form here — it tested
      #     the shape and put one `=` back — and a later review round was right
      #     that the test belonged nowhere: the value is printed, so a normalised
      #     form is a requirement the author did not write. Measured, a manifest
      #     pinning `=0.12.13` against a lock at `0.12.12` was reported as
      #     `pins "==0.12.13"` and an operator was sent to go looking for a second
      #     `=` that is not there. Both the test and the `sub(/^=+/, "", req)` that
      #     fed it are gone; this comment now describes the code that is here. The
      #     mutation that reddens the regression is recorded in
      #     `check-versions.test.sh` as "normalise the exact `=` count on the way
      #     out", which is a mutation you can actually run against this file.
      #
      #     There is deliberately NO branch for a bare digit either. A bare
      #     `0.12.12` is returned bare and the refusal names it, which is the same
      #     verdict as every other non-exact form and the one this guard exists to
      #     give.
      #
      # THE SHAPES THAT DO NOT GET NORMALISED, and why that is correct rather than
      # an oversight. The scan stops at the first non-space and only unwraps if a
      # quote is THERE, so an unquoted value keeps its leading space and a table
      # value keeps its braces:
      #   * `=0.12.12,` (unquoted) comes back ` =0.12.12` — the leading space is
      #     kept and the comma is not. Space-first means the `=` is not at index 1,
      #     so it is not `=`-prefixed and the exact-FORM refusal fires. `main`
      #     ACCEPTS this shape: its unquoted branch runs `sub(/^.*=/, "", req)`
      #     GREEDY and eats the `=` of the pin as well as the separator `=`, and
      #     its `gsub(/[][,[:space:]]/, "", req)` then removes every remaining
      #     space and comma, leaving BARE `0.12.12` — no `=` at all — which its
      #     bare-digit return hands to a major/minor comparison. Measured on
      #     `main` (`d0d621e`): exit 0, `versions match: 1.2.3`. Same fixture,
      #     opposite verdicts, and the verdict this branch reaches is the stricter
      #     of the two.
      #   * `{ version = "=0.12.12" }` and `{ path = "../harness-core" }` come back
      #     as written, braces and all. Neither is rescued: the whitespace before
      #     `{` means the `=` is not at index 1, so assertion 3 does not see a
      #     leading `=` and the table is refused on form. A path value is refused
      #     too, and neither is a thing cargo writes for a registry pin.
      if (match(line, /=/)) req = substr(line, RSTART + 1)
      else { req = line; sub(/^.*=/, "", req) }
      sub(/#.*/, "", req)
      i = 1
      while (i <= length(req)) {
        ch = substr(req, i, 1)
        if (ch != " " && ch != "\t") break
        i++
      }
      if (substr(req, i, 1) == "\"") {
        req = substr(req, i + 1)
        i = index(req, "\"")
        if (i > 0) req = substr(req, 1, i - 1)
      } else if (substr(req, i, 1) == "\047") {
        req = substr(req, i + 1)
        i = index(req, "\047")
        if (i > 0) req = substr(req, 1, i - 1)
      }
      sub(/[,[:space:]]*$/, "", req)
      return req
    }
    /^[[:space:]]*\[/ {
      header = $0
      sub(/^[[:space:]]*\[/, "", header); sub(/\][[:space:]]*$/, "", header)
      in_deps = (header == "dependencies" || header == "dev-dependencies" || header == "build-dependencies" || header ~ /\.dependencies$/)
      next
    }
    in_deps && $0 ~ ("^[[:space:]]*\"?" prefix "[-A-Za-z0-9_]*\"?[[:space:]]*=") {
      nm = $0
      sub(/^[[:space:]]*"?/, "", nm); sub(/"?[[:space:]]*=.*$/, "", nm)
      print "pin|" nm "|" pin_of($0)
    }
  ' "$manifest"
}

# The three assertions. Each one can fail on its own, and each failure names the
# packages it saw — "which side is wrong" is the only question an operator, or a
# failing release job, can answer from the log.
#
# ⚠ A MISSING `Cargo.lock` IS A REFUSAL, NEVER A PASS, once anything asks for the
# family. The lock is the guard only witness now that the member list is gone,
# and reporting "no harness packages, nothing to disagree on" over a manifest
# that pins six of them would be the vacuous-green class this repo refuses
# everywhere else. The pass-below is therefore keyed on BOTH witnesses being
# absent (no root manifest AND no lock), which is the shape this repo own test
# fixtures build.
check_engine_versions_agree() {
  local root_manifest="$repo_root/Cargo.toml"
  local lock="$repo_root/Cargo.lock"
  local manifest="$repo_root/$HARNESS_MANIFEST"

  local scan=""
  if [[ -f "$lock" ]]; then
    scan="$(harness_family_scan "$lock" || true)"
  fi

  # No root manifest AND no lock: nothing in this tree declares an engine at all
  # — this repo fixtures and a standalone `src-tauri` checkout. Say so and pass;
  # a refusal here would break `check-versions.test.sh`, whose fixtures are a
  # three-file tree with no workspace and no lock.
  if [[ ! -f "$root_manifest" && ! -f "$lock" ]]; then
    engine_member_count=0
    echo "note: no Cargo.toml and no Cargo.lock in $repo_root — no engine family to check" >&2
    return 0
  fi

  local -a blocks=() reqs=()
  local line
  while IFS= read -r line; do
    [[ -z "$line" ]] && continue
    case "$line" in
      block\|*) blocks+=("$line") ;;
      req\|*) reqs+=("$line") ;;
    esac
  done <<< "$scan"

  if (( ${#blocks[@]} == 0 )); then
    # The lock exists and names no harness package. If the app manifest still
    # asks for one, that is a lock that lost the family — a refusal. If nothing
    # asks either, this is a tree with no engine in it and the message above is
    # the honest answer.
    local want=0
    if [[ -f "$manifest" ]]; then
      local pins
      pins="$(harness_manifest_pins "$manifest" || true)"
      [[ -n "$pins" ]] && want=1
    fi
    if (( want )); then
      echo "error: $HARNESS_MANIFEST requires the engine family but Cargo.lock names no $HARNESS_PREFIX* package — refusing to pass on a lock that lost it" >&2
      return 1
    fi
    engine_member_count=0
    echo "note: Cargo.lock names no $HARNESS_PREFIX* package and no manifest requires one — no engine family to check" >&2
    return 0
  fi

  # ── 1. Presence + source ────────────────────────────────────────────────────
  #
  # The floor, then the registry test. Both are about the blocks that are JUDGED:
  # the ones something resolves to (see the ⚠ above).
  local -a judged=()
  local stale=()
  local name ver origin bpath bsrc
  local -a req_names=()
  for line in "${reqs[@]}"; do
    IFS='|' read -r _ _ rname _ <<< "$line"
    req_names+=("$rname")
  done
  local -a manifest_req_names=()
  if [[ -f "$manifest" ]]; then
    local pins pname
    while IFS='|' read -r _ pname _; do
      [[ -z "$pname" ]] && continue
      manifest_req_names+=("$pname")
    done <<< "$(harness_manifest_pins "$manifest" || true)"
  fi
  for line in "${blocks[@]}"; do
    IFS='|' read -r _ name ver origin bpath bsrc <<< "$line"
    local is_req=0
    local candidate
    for candidate in "${req_names[@]}" "${manifest_req_names[@]}"; do
      [[ "$candidate" == "$name" ]] && { is_req=1; break; }
    done
    if (( is_req )); then
      judged+=("$line")
    else
      stale+=("$line")
    fi
  done
  local s
  for s in "${stale[@]}"; do
    IFS='|' read -r _ sname sver sorigin _ _ <<< "$s"
    echo "note: Cargo.lock carries $sname $sver ($sorigin) with nothing resolving to it — a stale entry, not a resolved package" >&2
  done

  if (( ${#judged[@]} < HARNESS_FLOOR )); then
    {
      echo "error: Cargo.lock resolves ${#judged[@]} $HARNESS_PREFIX* package(s), but this repo depends on $HARNESS_FLOOR — refusing to pass on a set this small"
      local j
      for j in "${judged[@]}"; do
        IFS='|' read -r _ jname jver jorigin _ _ <<< "$j"
        printf '  resolved: %s %s (%s)\n' "$jname" "$jver" "$jorigin"
      done
      echo "  a harness package missing from this list is a path dep or an unreferenced block, not a resolved registry package"
    } >&2
    return 1
  fi

  local pathdeps=()
  for line in "${judged[@]}"; do
    IFS='|' read -r _ name ver origin bpath bsrc <<< "$line"
    if [[ "$origin" != registry ]]; then
      pathdeps+=("$name|$ver|$bpath|$bsrc")
    fi
  done
  if (( ${#pathdeps[@]} > 0 )); then
    {
      echo "error: $HARNESS_MANIFEST requires the engine family from the registry, but ${#pathdeps[@]} resolved package(s) have no 'source' line — they are PATH deps"
      local p
      for p in "${pathdeps[@]}"; do
        IFS='|' read -r pname pver ppath _ <<< "$p"
        if [[ -n "$ppath" ]]; then
          printf '  %s %s: resolved from the tree at %s\n' "$pname" "$pver" "$ppath"
        else
          printf '  %s %s: no "source" line and no "package" key — cargo resolved it from the workspace\n' "$pname" "$pver"
        fi
      done
      echo "  a path dependency resolves by PATH, so a version disagreement inside it is invisible to every build step"
      echo "  this is the regression the move to crates.io exists to prevent, and 'source' is the field that catches it"
    } >&2
    return 1
  fi

  # The umbrella. The rule is "absent from the lock once the vendored tree is
  # gone", and the state that rule exists to catch is a `src-tauri` requirement
  # RESOLVING TO the umbrella — a compat shim left in the manifest, which is what
  # put the umbrella back in the lock with 13 harness blocks. That is judged here.
  #
  # ⚠ The umbrella block may still EXIST while nothing resolves to it: mid-chain,
  # the unsuffixed umbrella is itself a workspace member, so its own block is in
  # the lock with no `source` and no requirement pointing at it. That is a stale
  # entry the removal deletes, not the regression, so it is reported rather than
  # refused. Once the vendored tree is gone the block is gone with it and the two
  # shapes are indistinguishable from the lock alone — which is the point: the
  # guard then judges the block itself, because there is no member block left to
  # excuse it.
  local -a umbrellas=()
  for line in "${blocks[@]}"; do
    IFS='|' read -r _ name ver origin bpath bsrc <<< "$line"
    [[ "$name" == "$HARNESS_UMBRALLA" ]] && umbrellas+=("$line")
  done
  if (( ${#umbrellas[@]} > 0 )); then
    local -a consuming=()
    for line in "${reqs[@]}"; do
      IFS='|' read -r _ rowner rname rver <<< "$line"
      [[ "$rname" == "$HARNESS_UMBRALLA" ]] && consuming+=("$rowner -> $HARNESS_UMBRALLA $rver")
    done
    # A requirement that lives ONLY in the manifest is NOT in `${reqs[@]}`: that
    # array is built from the lock's resolved requirement lines, and a
    # manifest-only requirement resolves to nothing. Iterating it alone meant a
    # compat shim declaring the umbrella in `src-tauri/Cargo.toml` never reached
    # this refusal and fell through to assertion 3's generic pin-drift text — the
    # right verdict for the wrong reason, sending an operator chasing a
    # compat-shim regression to a message about version agreement.
    #
    # ⚠ "ONLY" IS THE WHOLE CLAIM, SO THE MANIFEST ENTRY IS SKIPPED WHEN A RESOLVED
    # REQUIREMENT ALREADY CARRIES THE UMBRELLA. Both halves are reachable: 11f is
    # the resolved shape (the app's dependency list names the umbrella) and 11i is
    # the manifest-only one, and a shim can be BOTH — the manifest names it AND the
    # app lock block resolves to it. Iterating the manifest unconditionally printed
    # that one requirement TWICE, so the header's count read "2 resolved
    # requirement(s)" for a single one, and the second line's parenthetical then
    # contradicted the line printed directly above it ("so no resolved requirement
    # carries it", under a line that IS a resolved requirement). One requirement is
    # reported once, from the resolved set, which is the half that names what
    # resolved.
    local -a resolved_umbrella_names=()
    for line in "${reqs[@]}"; do
      IFS='|' read -r _ _ rname _ <<< "$line"
      [[ "$rname" == "$HARNESS_UMBRALLA" ]] && resolved_umbrella_names+=("$rname")
    done
    local n_resolved=${#consuming[@]}
    if [[ -f "$manifest" ]]; then
      local mpin mpname mskip
      while IFS='|' read -r _ mpname mpin; do
        [[ "$mpname" == "$HARNESS_UMBRALLA" ]] || continue
        mskip=0
        for candidate in ${resolved_umbrella_names[@]+"${resolved_umbrella_names[@]}"}; do
          [[ "$candidate" == "$HARNESS_UMBRALLA" ]] && { mskip=1; break; }
        done
        ((mskip)) && continue
        consuming+=("$HARNESS_MANIFEST declares $HARNESS_UMBRALLA \"$mpin\" (manifest-only, so no resolved requirement carries it)")
      done <<< "$(harness_manifest_pins "$manifest" || true)"
    fi
    if (( ${#consuming[@]} > 0 )); then
      {
        # Counted as ONE line per source, and the header says both, because the two
        # sources are not the same claim: a resolved requirement is what cargo
        # picked, a manifest declaration is what the app asked for. "N resolved
        # requirement(s) point at it" over-counted a manifest-only shim (11i's own
        # shape: nothing is resolved, so the count was 1 with nothing resolved).
        if ((n_resolved > 0)); then
          echo "error: the $HARNESS_PREFIX UMBRELLA is back — ${#consuming[@]} requirement(s) point at it ($n_resolved resolved in the lock)"
        else
          echo "error: the $HARNESS_PREFIX UMBRELLA is back — ${#consuming[@]} manifest declaration(s) name it, and the lock resolves NONE of them"
        fi
        local c
        for c in "${consuming[@]}"; do printf '  %s\n' "$c"; done
        echo "  the umbrella is a re-export layer: it lets an app name a module without knowing which crate owns it"
        echo "  depend on the six sub-crates directly, the way $HARNESS_MANIFEST does"
      } >&2
      return 1
    fi
    local u
    for u in "${umbrellas[@]}"; do
      IFS='|' read -r _ uname uver uorigin _ _ <<< "$u"
      echo "note: the lock still carries the $HARNESS_UMBRALLA umbrella block ($uname $uver, $uorigin) with nothing resolving to it — a stale entry, deleted with the vendored tree" >&2
    done
  fi

  # ── 2. Version agreement ────────────────────────────────────────────────────
  #
  # The original failure mode, preserved: every resolved package carries ONE
  # version, and a disagreement names the packages.
  local first_version=""
  local -a drift=()
  for line in "${judged[@]}"; do
    IFS='|' read -r _ name ver origin bpath bsrc <<< "$line"
    if [[ -z "$first_version" ]]; then
      first_version="$ver"
    elif [[ "$ver" != "$first_version" ]]; then
      drift+=("  $name: $ver (the rest of the family resolved to $first_version)")
    fi
  done
  if (( ${#drift[@]} > 0 )); then
    {
      echo "error: the engine family does not agree on ONE version"
      local d
      for d in "${drift[@]}"; do printf '%s\n' "$d"; done
      echo "  one version for the whole family is the rule: a crate compiled against another API is a link error at best and a silent miscompile at worst"
    } >&2
    return 1
  fi

  # ── 3. Manifest ↔ lock agreement ────────────────────────────────────────────
  #
  # Teeth this guard never had. The manifest requirement and the resolved version
  # are two statements about the same package and nothing else in the repo
  # compares them: a `cargo update` that moves a pin, or a hand-edited lock,
  # leaves the manifest claiming a version the build does not use.
  #
  # THE RULE IS A FORM RULE, AND IT HAS TWO ARMS. A requirement in the exact form
  # `=X.Y.Z` (or `==X.Y.Z`, which cargo accepts too) is compared against the lock
  # as an exact string. A requirement in ANY OTHER form is refused outright,
  # without being compared at all: a range admits several versions, so there is no
  # single version for the lock to agree with, and a caret is the shape a reader is
  # most likely to mistake for "something finer than exact". The refusal names the
  # requirement as the manifest wrote it.
  #
  # WHAT REPLACED THE CARET GAP. Before the exact-form rule landed this region
  # claimed that "a requirement in any OTHER form is compared on its major.minor".
  # Neither half of that was true. A caret never reached the major/minor
  # comparison — this function's `pin_of` returned `*` for it and the `*` arm
  # below skipped it — so a caret was not compared at all: measured on a fixture
  # whose manifest said `^0.13.0` against a lock resolving `0.12.12`, a different
  # major AND a different minor, the guard printed "versions match" and exited 0.
  # And the major/minor comparison itself was reachable only from a bare
  # requirement, which is not a form cargo writes for a caret pin. Both halves of
  # the sentence are now false by construction: see the `!= =*` arm below for the
  # rule that closed it, and `caret-major-refused` in `check-versions.test.sh` for
  # the fixture that pins the refusal.
  local -a mismatch=() nonexact=()
  if [[ -f "$manifest" ]]; then
    local pins
    pins="$(harness_manifest_pins "$manifest" || true)"
    local pname pin resolved
    while IFS='|' read -r _ pname pin; do
      [[ -z "$pname" ]] && continue
      resolved=""
      for line in "${judged[@]}"; do
        IFS='|' read -r _ jname jver _ _ _ <<< "$line"
        if [[ "$jname" == "$pname" ]]; then resolved="$jver"; break; fi
      done
      if [[ -z "$resolved" ]]; then
        mismatch+=("  $pname: $HARNESS_MANIFEST requires \"$pin\" but Cargo.lock resolves no such package")
        continue
      fi
      if [[ "$pin" != =* ]]; then
        nonexact+=("  $pname: $HARNESS_MANIFEST requires \"$pin\" and Cargo.lock resolves $resolved — that is not an exact (\"=X.Y.Z\") pin")
        continue
      fi
      if [[ "$pin" == \** ]]; then
        # ⚠ THIS ARM IS UNREACHABLE UNDER THE CURRENT ARM ORDERING, AND IT IS LEFT
        # IN PLACE DELIBERATELY. The `!= =*` refusal immediately above it catches a
        # literal `*` pin first and `continue`s, so nothing arrives here. Verified
        # BY HAND, NOT BY A FIXTURE IN THE SUITE: a tree whose manifest pins
        # `archimedes-codes-harness-core = "*"` (all six rewritten) against a lock
        # at `0.12.12` exits 1 with "does not pin the engine family exactly" and
        # names `"*"` as the requirement — the refusal's message, not this arm's —
        # and the same tree exits 0 on `main`. Nothing in
        # `check-versions.test.sh` builds that shape, so re-measure it before
        # trusting this sentence.
        #
        # This comment used to claim the arm was reached by two shapes — a path or
        # table value AND every caret — and that the second was the common case.
        # Both halves are false now. `pin_of` no longer rewrites a caret to `*` (it
        # returns the requirement as written), and a `*` pin is caught above.
        #
        # The arm stays because deleting it is out of scope for this change, and
        # because a reader who reorders the arms — refusal below this one, say —
        # will find it reachable again. Do not cite it as live behaviour.
        continue
      fi
      if [[ "$pin" == =* ]]; then
        # AN EXACT PIN IS COMPARED EXACTLY, AND THE FORM IS THE ONLY WAY TO KNOW.
        #
        # `pin_of` used to STRIP the leading `=` before returning, which left this
        # branch testing for a character the string no longer had: `[[ "$pin" == *=*
        # ]]` was false for all six exact pins, so every one of them fell through
        # to the `else` branch at the foot of this loop and was compared on
        # `major.minor` ONLY. Measured:
        # `=0.12.13` in the manifest against `0.12.12` in the lock printed
        # "versions match" and exited 0 on the script `31916a5` shipped — a
        # patch-level pin drift sailed through the one assertion whose whole job is
        # to catch a pin nobody bumped. The existing fixture could not see it, and
        # NOT for the reason this sentence used to name. It was not that 11e's
        # `=0.13.0` tripped any caret comparison: measured, a caret form against a
        # lock of another MAJOR (`^0.13.0` over `0.12.12`) printed "versions match"
        # and exited 0 on BOTH this script and `31916a5`'s — but NOT because of
        # anything the `else` branch does. The caret never reaches that branch:
        # `pin_of` turned `^0.13.0` into `*` (its "does it start with a digit?"
        # test), so the `*` arm above skipped the comparison before any major/minor
        # was extracted. The `want_major="^0"` explanation this comment used to
        # give describes code the caret never runs.
        #
        # And 11e was NOT reddened by the exact-string comparison either — that is
        # the second half of the wrong mechanism. Measured, 11e's shape (`=0.13.0`
        # against `0.12.12`) exits 1 on `31916a5`'s script too, via the `else`
        # branch's major/minor comparison: `0.13 != 0.12` is a MAJOR-level
        # disagreement and that branch does catch one. What 11e could never see is
        # a PATCH-level drift, which keeps the same M.m and differs only below the
        # point that branch looks at — so it stays green there and reddens only
        # once the `=` is kept and this arm compares the string. No caret-handling
        # code was involved on either side of that. `31916a5` is a hash quoted from
        # this comment's own history, not a citation: it is not reachable from
        # `main`, and every claim above was measured before the crates.io move.
        #
        # The `else` branch's major/minor comparison is now UNREACHABLE FOR EVERY
        # POSSIBLE OUTPUT OF THIS FUNCTION, by construction rather than by shape:
        # the `!= =*` refusal above catches everything not `=`-prefixed, so only an
        # `=`-prefixed pin reaches the pair of arms below it, and EVERY `=`-prefixed
        # pin takes this arm. Enumerated: `=0`, `=latest` and `==latest` all get
        # this arm's message; bare `0.12.13`, a caret, a tilde and `*` all get the
        # refusal. Nothing reaches `else`. It stays because deleting it is out of
        # scope for this change, NOT because leaving it is free — a reader who
        # reorders the arms will find it reachable again, and its comparison is now
        # the loosest rule in the function.
        #
        # The leading `=`s are KEPT, and `==0.12.12` — legal cargo exact syntax —
        # is accepted here alongside `=0.12.12`. The strip below removes EVERY
        # leading `=` (`##`, not `#`): stripping exactly one left `==0.12.12`
        # comparing `=0.12.12` against the lock's `0.12.12`, which false-refused a
        # healthy tree. `double-eq-exact-agrees` in `check-versions.test.sh` is
        # the fixture that pins it.
        local want="${pin##*=}"
        [[ "$resolved" == "$want" ]] || mismatch+=("  $pname: $HARNESS_MANIFEST pins \"$pin\" but Cargo.lock resolves $resolved — an exact (\"=\") pin is compared exactly, so a PATCH-level drift counts")
      else
        local want_major="${pin%%.*}"
        local want_rest="${pin#*.}"
        local want_minor="${want_rest%%.*}"
        local got_major="${resolved%%.*}"
        local got_rest="${resolved#*.}"
        local got_minor="${got_rest%%.*}"
        if [[ "$got_major" != "$want_major" || "$got_minor" != "$want_minor" ]]; then
          mismatch+=("  $pname: $HARNESS_MANIFEST requires \"$pin\" but Cargo.lock resolves $resolved")
        fi
      fi
    done <<< "$pins"
  fi
  if (( ${#mismatch[@]} > 0 )); then
    {
      echo "error: $HARNESS_MANIFEST and Cargo.lock disagree about the engine family"
      local m
      for m in "${mismatch[@]}"; do printf '%s\n' "$m"; done
      echo "  the manifest states the version the app is BUILT against; the lock states the one cargo RESOLVES"
      echo "  fix whichever is stale — a lock that drifted is \`cargo update -p <crate>\`, a manifest that drifted is a pin someone forgot to bump"
    } >&2
    return 1
  fi
  if (( ${#nonexact[@]} > 0 )); then
    # HISTORY FOR THE READER OF THE CODE, NOT OF THE FAILURE — this used to be a
    # fourth line of the message, and on a tree refusing a tilde, a bare pin or a
    # `*` the operator was handed a paragraph about a caret they do not have. It
    # belongs here: a caret is precisely the shape this guard used to skip
    # silently, because before the exact-form rule landed the comparison never ran
    # at all — measured, `^0.13.0` over a lock at `0.12.12` printed "versions
    # match" and exited 0 (re-measured on `main`, `d0d621e`: exit 0). That is why
    # the refusal is on FORM and not on a comparison.
    {
      echo "error: $HARNESS_MANIFEST does not pin the engine family exactly"
      local n
      for n in "${nonexact[@]}"; do printf '%s\n' "$n"; done
      echo "  every $HARNESS_PREFIX* requirement must be the exact form \"=X.Y.Z\": a range admits several versions, so there is no single one for the lock to agree with"
      echo "  fix it by pinning exactly (\"=X.Y.Z\" on each of the six) and then \`cargo update -p <crate>\` so the lock agrees"
    } >&2
    return 1
  fi

  engine_version="$first_version"
  engine_member_count="${#judged[@]}"
  return 0
}

engine_version=""
engine_member_count=0
if ! check_engine_versions_agree; then exit 1; fi


if [[ "$pkg_version" == "$cargo_version" && "$cargo_version" == "$conf_version" ]]; then
  agreed_version="$pkg_version"

  # The tag is the version the release ANNOUNCES; the files are the version the
  # bundle carries. Both are asserted here, in this order, so a `v`-less tag is
  # reported as the bad argument it is rather than as a version disagreement.
  if [[ -n "$tag" ]]; then
    if [[ ! "$tag" =~ ^v([0-9]+\.[0-9]+\.[0-9]+)$ ]]; then
      echo "error: --tag must be v followed by X.Y.Z (got: $tag)" >&2
      exit 1
    fi
    tag_version="${BASH_REMATCH[1]}"
    if [[ "$tag_version" != "$agreed_version" ]]; then
      # Both values, explicitly: on a failed release the operator's only question
      # is which side to fix — the tag, or the three files.
      {
        echo "error: the tag does not match the app's version"
        printf '  tag %s: %s\n' "$tag" "$tag_version"
        printf '  version files: %s\n' "$agreed_version"
        echo "  a tag that outruns the files publishes an update every client rejects (requireSignedVersion), so nothing installed would ever take it"
      } >&2
      exit 1
    fi
  fi

  printf 'versions match: %s\n' "$agreed_version"
  exit 0
fi

{
  echo "error: the three version fields disagree"
  printf '  %s: %s\n' "$pkg_file" "$pkg_version"
  printf '  %s: %s\n' "$cargo_file" "$cargo_version"
  printf '  %s: %s\n' "$conf_file" "$conf_version"
} >&2
exit 1
