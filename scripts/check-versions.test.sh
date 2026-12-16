#!/usr/bin/env bash
# Tests for scripts/check-versions.sh.
#
# The version lives in three files (package.json, src-tauri/Cargo.toml,
# src-tauri/tauri.conf.json) and nothing in the build ties them together, so a
# bump that misses one ships a stale value in silence. The fixtures here are the
# minimal shape check-versions.sh reads — a real Cargo.toml or tauri.conf.json
# would only add coupling to fields the check ignores.
#
# Plain bash, not vitest: these are shell scripts, and green is the same bar
# `bash scripts/check-versions.test.sh` has to clear in CI.
set -euo pipefail

test_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
check_script="$test_dir/check-versions.sh"
repo_root="$(cd "$test_dir/.." && pwd)"

# Fail loudly rather than letting every case die with 126: a missing script
# under test is a different bug from a wrong exit code, and it is the first
# thing a TDD run needs to be told.
if [[ ! -f "$check_script" ]]; then
  echo "FATAL: $check_script does not exist — implement it before running these tests." >&2
  exit 1
fi

failures=0

# One temp root for the whole run, removed on EXIT. Deliberately a plain
# variable and not a list appended to inside a function: `roots+=("$(mktemp -d)")`
# records into the command substitution's subshell only, so the trap would clean
# nothing and leave a directory behind per case.
tmp_root="$(mktemp -d)"
trap 'rm -rf "$tmp_root"' EXIT

# A 64-hex string, the shape cargo writes for a checksum. The value is inert —
# nothing in these fixtures verifies it — but the FIELD is load-bearing: it is
# what makes a block look like a registry block rather than a path dep.
FIXTURE_CHECKSUM="0000000000000000000000000000000000000000000000000000000000000000"

# A fixture tree per case, so "missing tauri.conf.json" is a fixture shape
# rather than a mutation of a shared one.
make_fixture() {
  local root="$1" pkg_version="$2" cargo_version="$3" conf_version="$4"
  mkdir -p "$root/src-tauri"
  printf '{ "name": "fixture", "version": "%s" }\n' "$pkg_version" >"$root/package.json"
  printf '[package]\nname = "fixture"\nversion = "%s"\n' "$cargo_version" >"$root/src-tauri/Cargo.toml"
  printf '{ "productName": "fixture", "version": "%s" }\n' "$conf_version" >"$root/src-tauri/tauri.conf.json"
}

# ── The lockfile fixture builder ─────────────────────────────────────────────
#
# A SECOND builder, deliberately, and not an extension of `make_fixture`: its
# 8 call sites are a three-file tree with no `[workspace]` table and no lockfile,
# and every one of them passes whatever this guard does — which is a
# claim about `make_fixture`'s sites ONLY, not about this builder's. The
# `make_lock_fixture` call sites are the ones that exercise the guard; that is
# what this builder exists for. Adding lock fields to `make_fixture` would change
# the shape under those cases, and a case that changes shape while you add cases
# is a case you can no longer reason about.
#
# The shape mirrors what cargo actually writes: a `version = 4` header, one
# `[[package]]` block per package, `name` then `version` then — for a REGISTRY
# package only — `source` and `checksum`. A block with no `source` is a path dep,
# which is the same discriminator `check-versions.sh`'s scanner keys on and the
# one `check-lock-yanked.sh:263-282` keys on. The checksum is a 64-hex string
# because that is the shape cargo writes and a guard that parsed the field would
# be exercised on the format rather than on a convenience variant.
#
# Args: <root> <version of the three app files> <harness version> [<extra lock
# blocks, appended verbatim>]. The manifest it writes carries the six `=X` pins,
# which is the shape `src-tauri/Cargo.toml:158-163` has after the move to
# crates.io — assertion 3 needs the manifest to have pins to compare.
make_lock_fixture() {
  local root="$1" app_version="$2" harness_version="$3"
  shift 3 || true
  mkdir -p "$root/src-tauri"
  printf '{ "name": "fixture", "version": "%s" }\n' "$app_version" >"$root/package.json"
  printf '[package]\nname = "fixture"\nversion = "%s"\n\n[dependencies]\n' "$app_version" >"$root/src-tauri/Cargo.toml"
  local crate
  for crate in core web coding codemode mcp worker; do
    printf 'archimedes-codes-harness-%s = "=%s"\n' "$crate" "$harness_version" >>"$root/src-tauri/Cargo.toml"
  done
  printf '{ "productName": "fixture", "version": "%s" }\n' "$app_version" >"$root/src-tauri/tauri.conf.json"

  {
    printf 'version = 4\n\n'
    # The app's own block, listing the six pins the way cargo writes a resolved
    # dependency: `"name version (source)"`. This is what makes the six packages
    # "resolved to" something, which is the test assertion 1 judges on.
    printf '[[package]]\nname = "fixture"\nversion = "%s"\ndependencies = [\n' "$app_version"
    for crate in codemode coding core mcp web worker; do
      printf ' "archimedes-codes-harness-%s %s (registry+https://github.com/rust-lang/crates.io-index)",\n' "$crate" "$harness_version"
    done
    printf ']\n\n'
    for crate in core web coding codemode mcp worker; do
      printf '[[package]]\nname = "archimedes-codes-harness-%s"\nversion = "%s"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\nchecksum = "%s"\n\n' \
        "$crate" "$harness_version" "$FIXTURE_CHECKSUM"
    done
    # Any extra blocks the case needs, appended verbatim.
    if (( $# > 0 )); then printf '%b' "$1"; fi
  } >"$root/Cargo.lock"
}

# Rewrites ONE harness block's version in an existing lock, and leaves the
# manifest alone. Used by the case that exercises assertion 2 (version agreement)
# on its own: a drifted block with the manifest still pinning the agreed version
# is refused by assertion 2, and by nothing else.
#
# ⚠ A drift planted WITHOUT this leaves the manifest pinning the version the lock
# no longer resolves, so assertion 3 (manifest↔lock) refuses it first and
# assertion 2 is never reached. The fixture would still exit 1 — for a different
# reason than its name claims, which is the same trap as a fixture that passes on
# the broken thing. Mutation M2 below is what proves the difference: with
# assertion 2 removed, a fixture planted this way stays green.
drift_lock_version() {
  local lock="$1" crate="$2" version="$3"
  awk -v crate="$crate" -v version="$version" '
    BEGIN { in_block = 0; seen_version = 0 }
    /^\[\[package\]\]/ { in_block = 0; seen_version = 0 }
    /^name = / { in_block = ($0 == "name = \"" crate "\"") }
    in_block && !seen_version && /^version = / {
      print "version = \"" version "\""
      seen_version = 1
      next
    }
    { print }
  ' "$lock" >"$lock.tmp" && mv "$lock.tmp" "$lock"
}

# Runs the script under test, capturing exit status and merged output. The
# `|| status=$?` is what keeps `set -e` from aborting the driver on the exits
# this test is asserting.
run_check() {
  status=0
  output="$("$check_script" "$@" 2>&1)" || status=$?
}

assert_eq() {
  local what="$1" expected="$2" actual="$3"
  if [[ "$expected" == "$actual" ]]; then
    echo "ok   $what"
  else
    echo "FAIL $what"
    echo "       expected: $expected"
    echo "       actual:   $actual"
    failures=$((failures + 1))
  fi
}

assert_contains() {
  local what="$1" needle="$2" haystack="$3"
  if [[ "$haystack" == *"$needle"* ]]; then
    echo "ok   $what"
  else
    echo "FAIL $what"
    echo "       expected to contain: $needle"
    echo "       actual output:       $haystack"
    failures=$((failures + 1))
  fi
}

# 1. All three agree -> success, and the agreed version is reported.
root="$tmp_root/all-match"
make_fixture "$root" "1.2.3" "1.2.3" "1.2.3"
run_check "$root"
assert_eq "matching versions exit 0" "0" "$status"
assert_contains "matching versions report the version" "versions match: 1.2.3" "$output"

# 2. package.json is the odd one out — and its value has to be visible, since
#    naming the disagreeing file is the whole point of the failure message.
root="$tmp_root/package-json-drifts"
make_fixture "$root" "9.9.9" "1.2.3" "1.2.3"
run_check "$root"
assert_eq "package.json mismatch exits 1" "1" "$status"
assert_contains "package.json mismatch names its value" "9.9.9" "$output"

# 3. tauri.conf.json drifts — the file the release skill's version table does
#    not know about, so the case this check exists for.
root="$tmp_root/tauri-conf-drifts"
make_fixture "$root" "1.2.3" "1.2.3" "0.1.0"
run_check "$root"
assert_eq "tauri.conf.json mismatch exits 1" "1" "$status"
assert_contains "tauri.conf.json mismatch names the file" "src-tauri/tauri.conf.json" "$output"

# 4. tauri.conf.json absent entirely — a missing file must be reported as
#    itself, not as a mismatch against an empty string.
root="$tmp_root/tauri-conf-missing"
make_fixture "$root" "1.2.3" "1.2.3" "1.2.3"
rm "$root/src-tauri/tauri.conf.json"
run_check "$root"
assert_eq "missing tauri.conf.json exits 1" "1" "$status"
assert_contains "missing tauri.conf.json names the file" "src-tauri/tauri.conf.json" "$output"

# 5. The real tree — the assertion CI actually depends on. The repo root comes
#    from this script's own location, so the case holds from any CWD (the
#    no-argument default the ci.yml step relies on is exercised there).
run_check "$repo_root"
assert_eq "the real tree's three versions agree" "0" "$status"

# 6. --tag: the three files can agree on a version the TAG contradicts, and
#    create-release would then publish a manifest whose `version` the installed
#    clients' `requireSignedVersion` check rejects — every device is told "update
#    available", downloads it, and refuses to install it, forever. So the tag has
#    to be part of the agreement, not merely consistent with itself.
root="$tmp_root/tag-matches"
make_fixture "$root" "1.2.3" "1.2.3" "1.2.3"
run_check "$root" --tag v1.2.3
assert_eq "--tag matching the agreed version exits 0" "0" "$status"
assert_contains "--tag matching still reports the match" "versions match: 1.2.3" "$output"

# --tag first, repo root after: the release.yml call site is
# `check-versions.sh --tag "$GITHUB_REF_NAME"` from the repo root, so neither
# order may be the only one that parses.
run_check --tag v1.2.3 "$root"
assert_eq "--tag before the repo root exits 0" "0" "$status"

# 7. v0.1.1 over files that agree on 0.1.0 — the stranding case itself. Both
#    values have to be in the message: "which is wrong" is the only question an
#    operator reading a failed release can answer from the log.
root="$tmp_root/tag-mismatches"
make_fixture "$root" "0.1.0" "0.1.0" "0.1.0"
run_check "$root" --tag v0.1.1
assert_eq "--tag disagreeing with the files exits 1" "1" "$status"
assert_contains "the tag mismatch names the tag's version" "0.1.1" "$output"
assert_contains "the tag mismatch names the files' version" "0.1.0" "$output"
assert_contains "the tag mismatch names the tag itself" "v0.1.1" "$output"

# 8. A tag with no `v` is either a bad argument or a bad tag; both need saying.
run_check "$root" --tag 0.1.0
assert_eq "--tag without the v prefix exits 1" "1" "$status"
assert_contains "the v-less tag says what it expected" "v" "$output"

# 9. `--tag` with nothing after it must not be read as "no tag was asked for" —
#    that would let create-release pass while checking nothing at all.
run_check "$root" --tag
assert_eq "--tag with no value exits 1" "1" "$status"
assert_contains "the valueless --tag names the flag" "--tag" "$output"

root="$tmp_root/tag-empty-value"
make_fixture "$root" "1.2.3" "1.2.3" "1.2.3"
run_check "$root" --tag ""
assert_eq "--tag with an empty value exits 1" "1" "$status"

# 10. No --tag at all keeps the old behaviour exactly: the PR-side ci.yml job
#     runs this on branches with no tag, and must not start demanding one.
root="$tmp_root/tag-absent"
make_fixture "$root" "1.2.3" "1.2.3" "0.1.0"
run_check "$root"
assert_eq "a missing --tag leaves the three-file check alone" "1" "$status"

# ── 11. The engine family, read from the LOCKFILE ────────────────────────────
#
# The thirteen cases below — 11a to 11j, plus `caret-major-refused`,
# `double-eq-exact-agrees` and `quoted-key-exact-agrees` — are the whole reason
# this file grew a second fixture builder. Before the move to crates.io the family
# was seven `[workspace] members`
# vendored into the tree, and `make_fixture` writes no workspace and no lockfile,
# so all 8 `make_fixture` sites above passed whatever the guard did — this
# behaviour had ZERO coverage. The counts split, and the split matters: 8
# `make_fixture` sites sit above this paragraph and 13 `make_lock_fixture` sites
# sit below it, 8 + 13 = 21 fixtures in the file, and only the second group
# exercises the engine family at all. Each case plants ONE regression and asserts
# the guard refuses it for that reason alone; a fixture that passes on the broken
# lock proves nothing, so each one was mutation-proved by breaking the assertion
# it covers and watching it redden (the matrix is in the commit message and the
# report).
#
# The fixtures are the POST-removal shape: the vendored tree is gone, so the six
# sub-crates exist only as registry blocks. A mid-chain tree — where the vendored
# tree is still a workspace member and the lock therefore also carries seven
# source-less path blocks — is green on those path blocks BY DESIGN: a block
# nothing resolves to is a stale entry the removal deletes, not a regression, and
# the guard prints it rather than judging it. Case 11d is the case that catches
# the regression those blocks would represent once something resolves to them.

# 11a. All six agree, all six are registry packages -> success. This is the
#      fixture every other case is a mutation OF, so a guard that could not pass
#      the healthy lock would make the five failures below meaningless.
root="$tmp_root/harness-agrees"
make_lock_fixture "$root" "1.2.3" "0.12.12"
run_check "$root"
assert_eq "an agreeing six-crate harness family exits 0" "0" "$status"
assert_contains "an agreeing family still reports the app version" "versions match: 1.2.3" "$output"
# THE NEGATIVE HALF OF A HEALTHY TREE. Both requirement-string needles in this
# section are asserted on a REFUSAL fixture (the two caret cases), so nothing so
# far said that a healthy tree emits no refusal AT ALL. The needle is the
# exact-form refusal's own header — emitted at exactly ONE place in
# `check-versions.sh`, inside the `nonexact` arm, so a tree that prints it has a
# manifest pin that is not `=`-prefixed. On this fixture the whole output is
# `versions match: 1.2.3` (measured), so the needle is absent by one line.
# Inline `if [[ … ]]` and not a helper: this file has no negative-assert helper,
# and this is the third negative check in it — the other two are under
# `quoted-key-exact-agrees` and `harness-unresolved-harness-block`.
if [[ "$output" == *"does not pin the engine family exactly"* ]]; then
  echo "FAIL the healthy tree emits no exact-form refusal"
  echo "       actual output: $output"
  failures=$((failures + 1))
else
  echo "ok   the healthy tree emits no exact-form refusal"
fi

# 11b. Two versions in one family -> exit 1, naming BOTH numbers. This is the
#      original failure mode the guard was written for, preserved across the move:
#      the engine used to be path deps, where a disagreement resolves by PATH and
#      nothing in the build catches it.
root="$tmp_root/harness-drifts"
make_lock_fixture "$root" "1.2.3" "0.12.12"
# One block moved to a different version, the way a hand-edited lock or a
# `cargo update -p` on one crate would leave it. The manifest keeps pinning
# 0.12.12, so the disagreement is the LOCK's own and assertion 2 is what refuses
# it — see the ⚠ on `drift_lock_version` for why the drift has to be planted this
# way rather than by moving the manifest too.
drift_lock_version "$root/Cargo.lock" "archimedes-codes-harness-mcp" "0.11.0"
run_check "$root"
assert_eq "a harness family that disagrees exits 1" "1" "$status"
assert_contains "the disagreement names the drifted package" "archimedes-codes-harness-mcp" "$output"
assert_contains "the disagreement names the drifted version" "0.11.0" "$output"
assert_contains "the disagreement names the family version" "0.12.12" "$output"

# 11c. Five packages instead of six -> exit 1. A count floor below the six the
#      manifest pins is a refusal, never a pass: the shape a lock takes when a
#      crate drops out of the graph, and the shape a vacuous pass takes when the
#      scanner stops finding anything.
root="$tmp_root/harness-five"
make_lock_fixture "$root" "1.2.3" "0.12.12"
# Drop the worker block AND its resolved-dependency entry, so the manifest still
# asks for six and the lock resolves five — the drift a lost package leaves.
awk 'BEGIN { skip = 0 }
  /^name = "archimedes-codes-harness-worker"$/ { skip = 1 }
  skip && /^checksum = / { skip = 0; next }
  skip { next }
  /archimedes-codes-harness-worker / { next }
  { print }
' "$root/Cargo.lock" >"$root/Cargo.lock.tmp" && mv "$root/Cargo.lock.tmp" "$root/Cargo.lock"
run_check "$root"
assert_eq "a five-crate harness family exits 1" "1" "$status"
assert_contains "the count floor says how many it found" "5" "$output"
assert_contains "the count floor names the floor" "6" "$output"

# 11d. A resolved harness package with NO `source` line -> exit 1. This is the
#      path-dep regression: the app's manifest pins the crate from the registry,
#      and the lock says cargo resolved it from the tree instead. It is the same
#      field `check-lock-yanked.sh` keys on, and it is the half of assertion 1
#      that stops the guard passing over a tree that silently reverted.
#
#      ⚠ The regression is planted in the form the assertion actually detects:
#      the package is one something RESOLVES TO (the app block still lists it), so
#      it is judged, and a judged package with no `source` is a refusal. A
#      source-less block that nothing resolves to is NOT this case — that is a
#      stale entry the removal deletes, and the guard prints it as a note rather
#      than reddening on it. Weakening assertion 1 to "source-less blocks pass"
#      would make this fixture green on the broken lock, which is why the
#      mutation proof for it is not optional.
root="$tmp_root/harness-path-dep"
make_lock_fixture "$root" "1.2.3" "0.12.12"
awk 'BEGIN { strip = 0 }
  /^name = "archimedes-codes-harness-core"$/ { strip = 1 }
  strip && /^source = / { strip = 0; next }
  strip && /^checksum = / { next }
  { print }
' "$root/Cargo.lock" >"$root/Cargo.lock.tmp" && mv "$root/Cargo.lock.tmp" "$root/Cargo.lock"
run_check "$root"
assert_eq "a resolved harness package with no source exits 1" "1" "$status"
assert_contains "the path-dep case names the package" "archimedes-codes-harness-core" "$output"
assert_contains "the path-dep case says what is missing" "source" "$output"

# 11e. The manifest pins one version and the lock resolves another -> exit 1.
#      Teeth the guard never had: the manifest states the version the app is BUILT
#      against and the lock states the one cargo RESOLVES, and nothing else in the
#      repo compares them. Both values are named, because on a failed release the
#      operator only question is which side to fix.
root="$tmp_root/harness-pin-drifts"
make_lock_fixture "$root" "1.2.3" "0.12.12"
# The manifest moves to a pin the lock does not honour, and the LOCK keeps
# resolving the version it always did. Moving only the manifest is what makes
# this assertion 3's case and not assertion 2's: a lock that drifted too would be
# refused by the version-agreement check first and this case would prove nothing
# about the pin comparison. Mutation M4 below is the proof.
sed 's/"=0\.12\.12"/"=0.13.0"/' "$root/src-tauri/Cargo.toml" >"$root/src-tauri/Cargo.toml.tmp" &&
  mv "$root/src-tauri/Cargo.toml.tmp" "$root/src-tauri/Cargo.toml"
run_check "$root"
assert_eq "a manifest pin the lock does not honour exits 1" "1" "$status"
assert_contains "the pin drift names the manifest" "src-tauri/Cargo.toml" "$output"
assert_contains "the pin drift names the pin" "0.13.0" "$output"
assert_contains "the pin drift names the resolved version" "0.12.12" "$output"

# 11f. The lock resolves to the unsuffixed UMBRELLA -> exit 1. The umbrella is a
#      re-export layer, and the state this catches is a compat shim left in the
#      manifest: measured, an alternative that kept one left the umbrella in the
#      lock with 13 harness blocks, which is exactly the shape this refuses.
#
#      ⚠ Planted as a RESOLVED requirement, not as a bare block. A bare
#      unsuffixed block with nothing pointing at it is what a still-vendored
#      umbrella looks like in a mid-chain lock, and that is a stale entry, not the
#      regression — the guard notes it and moves on.
#      The regression is the app's own dependency list naming the umbrella, which
#      is what a shim would do.
root="$tmp_root/harness-umbrella"
make_lock_fixture "$root" "1.2.3" "0.12.12"
# The app's block resolves to the umbrella, and the umbrella block exists. The
# `awk` is used rather than `sed` for the substitution because the pattern carries
# `/` and `+`, both of which would have to be escaped in a `sed` address.
awk '
  /^ "archimedes-codes-harness-codemode 0\.12\.12 / {
    print " \"archimedes-codes-harness 0.12.12 (registry+https://github.com/rust-lang/crates.io-index)\","
    next
  }
  { print }
' "$root/Cargo.lock" >"$root/Cargo.lock.tmp" && mv "$root/Cargo.lock.tmp" "$root/Cargo.lock"
printf '[[package]]\nname = "archimedes-codes-harness"\nversion = "0.12.12"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\nchecksum = "%s"\n\n' "$FIXTURE_CHECKSUM" >>"$root/Cargo.lock"
run_check "$root"
assert_eq "a lock that resolves to the umbrella exits 1" "1" "$status"
assert_contains "the umbrella case names the umbrella" "archimedes-codes-harness" "$output"
assert_contains "the umbrella case says why" "UMBRELLA" "$output"

# 11g. An EXACT pin drifted by ONE PATCH -> exit 1. This is the case assertion 3
#      claims to cover and did not: its own comment says "an exact pin is compared
#      exactly; a requirement in any other form is compared on its major.minor",
#      but `pin_of` stripped the leading `=` before returning it, so
#      `[[ "$pin" == *=* ]]` was false for ALL SIX exact pins and every one of them
#      fell into the `else` branch (the major/minor comparison) and was compared on
#      `major.minor` only.
#      `=0.12.13` against a lock resolving `0.12.12` printed "versions match" and
#      exited 0. A guard whose stated contract was stronger than its
#      implementation, in the one direction the contract existed for.
#
#      ⚠ 11e CANNOT see this, and NOT for the reason this comment used to give. It
#      moves a pin to `=0.13.0` — a different MAJOR — which the major/minor branch
#      DOES catch, so 11e is green on `31916a5`'s script too and looks like it is
#      exercising the exact-pin rule. It is not. That is why this fixture exists
#      separately rather than as an edit to 11e: a patch-level move is the only
#      shape that tells the two branches apart. (Measured against `31916a5`:
#      11e exits 1 via `0.13 != 0.12`; 11g exits 0 because `0.12 == 0.12`.)
root="$tmp_root/harness-exact-pin-patch-drifts"
make_lock_fixture "$root" "1.2.3" "0.12.12"
sed 's/"=0\.12\.12"/"=0.12.13"/' "$root/src-tauri/Cargo.toml" >"$root/src-tauri/Cargo.toml.tmp" &&
  mv "$root/src-tauri/Cargo.toml.tmp" "$root/src-tauri/Cargo.toml"
run_check "$root"
assert_eq "an exact pin drifted by one patch exits 1" "1" "$status"
assert_contains "the patch drift names the manifest" "src-tauri/Cargo.toml" "$output"
assert_contains "the patch drift names the pinned version" "0.12.13" "$output"
assert_contains "the patch drift names the resolved version" "0.12.12" "$output"
assert_contains "the patch drift says an exact pin is compared exactly" "compared exactly" "$output"

# 11h. A CARET requirement on the engine family is REFUSED -> exit 1, on the
#      FORM of the requirement and not on any comparison. The lock resolves
#      0.12.12 and the manifest asks for `^0.12.12`, which the lock SATISFIES —
#      cargo could resolve that manifest. The guard refuses it anyway, because a
#      range admits several versions and so there is no single version for the
#      lock to agree with. That is the rule this fixture pins, and the
#      satisfiable shape is what makes it the stronger control: `^0.12.12` over a
#      lock at `0.12.12` is the one shape a future reader could mistake for
#      "cargo would accept this", so a refusal here is a refusal on form alone
#      and cannot be explained away as cargo disagreeing.
#
#      WHAT ITS PREDECESSOR ASSERTED, AND WHY IT WAS REBUILT. The old 11h asserted
#      the opposite — `a caret pin whose patch disagrees exits 0` — and that
#      assertion described a GAP, not a rule: nothing was compared, so the exit
#      was 0 because no code had an opinion. Its comment claimed the `^` went on
#      "one pin only"; its `sed` had no address and no `/g`, so it rewrote all six
#      (counted 6 of 6). And its shape was `^0.12.13` over a lock at `0.12.12`,
#      which is UNSATISFIABLE — the caret's floor is not met — so cargo could not
#      resolve that manifest at all and the fixture's verdict was unattributable
#      to any real tree. There was no correct reading of what it controlled, so
#      it is rebuilt rather than kept as a control.
#
#      ⚠ `exit 1` ALONE IS NOT THE DISCRIMINATOR HERE, AND NEITHER IS THE MANIFEST
#      PATH. With the exact-form refusal arm disabled, `^0.12.12` falls through to
#      the major/minor `else` arm at the foot of assertion 3's loop, and that arm
#      ALSO exits 1 and ALSO prints `src-tauri/Cargo.toml` and `0.12.12`. So a
#      fixture that asserted only "exits 1" and "names the manifest" would pass on
#      the broken thing. The two needles that prove the refusal arm ran are
#      `does not pin the engine family exactly` and `that is not an exact` —
#      nothing else in the script produces either string. Mutation-proofed:
#      turning the arm off reddens exactly those two of this block's six.
#
#      The third needle, `'"^0.12.12"'` (single-quoted, so the needle carries the
#      double quotes the script prints), pins a different defect: that the refusal
#      saw the requirement AS WRITTEN. A scanner that normalised a caret to `*`
#      would still exit 1 here and would still print the manifest path, so without
#      this needle the fixture could not tell the fix from the gap it replaced.
root="$tmp_root/harness-caret-refused"
make_lock_fixture "$root" "1.2.3" "0.12.12"
# Satisfiable caret: the lock resolves 0.12.12 and `^0.12.12` admits it.
sed 's/"=0\.12\.12"/"^0.12.12"/' "$root/src-tauri/Cargo.toml" >"$root/src-tauri/Cargo.toml.tmp" &&
  mv "$root/src-tauri/Cargo.toml.tmp" "$root/src-tauri/Cargo.toml"
run_check "$root"
assert_eq "a caret requirement on the engine family exits 1" "1" "$status"
assert_contains "the caret refusal names the manifest" "src-tauri/Cargo.toml" "$output"
assert_contains "the caret refusal names the requirement as written" '"^0.12.12"' "$output"
assert_contains "the caret refusal names the resolved version" "0.12.12" "$output"
assert_contains "the caret refusal states the exact-pin rule" "does not pin the engine family exactly" "$output"
assert_contains "the caret refusal names the per-pin reason" "that is not an exact" "$output"

# 11h-2. A caret on a DIFFERENT MAJOR is refused -> exit 1. This is the exact
#        shape the card measured as silently passing: `^0.13.0` against a lock
#        resolving `0.12.12` differs in major AND in minor, and before the
#        exact-form rule landed it printed `versions match: 1.2.3` and exited 0.
#
#        ⚠ THIS FIXTURE IS RED ON THE PRE-FIX TREE AND GREEN AFTER THE REFUSAL
#        LANDED — a forward claim, not a revert sensitivity. Re-derive the baseline
#        by content, not by hash: `git log --oneline -S 'does not pin the engine
#        family exactly' -- scripts/check-versions.sh` names the commit that added
#        the refusal, and its parent is the pre-fix tree. (ADR 0125 §2: a
#        branch-local hash is not a citation, and this file already carries three
#        unreachable ones.)
#
#        ⚠ AND THE SAME CAVEAT AS 11h APPLIES HARDER HERE. `exit 1` does not
#        prove the refusal arm: the `else` arm's major/minor comparison also exits
#        1 on this shape (`0.13 != 0.12`), and it also prints the manifest path.
#        The as-written needle `'"^0.13.0"'` is likewise not sufficient on its own
#        to prove the arm ran, because the `else` arm's message quotes the
#        requirement too. Only `does not pin the engine family exactly` and
#        `that is not an exact` are refusal-only, and those two are the proof.
root="$tmp_root/caret-major-refused"
make_lock_fixture "$root" "1.2.3" "0.12.12"
sed 's/"=0\.12\.12"/"^0.13.0"/' "$root/src-tauri/Cargo.toml" >"$root/src-tauri/Cargo.toml.tmp" &&
  mv "$root/src-tauri/Cargo.toml.tmp" "$root/src-tauri/Cargo.toml"
run_check "$root"
assert_eq "a caret on a different major exits 1" "1" "$status"
assert_contains "the different-major caret names the requirement as written" '"^0.13.0"' "$output"
assert_contains "the different-major caret states the exact-pin rule" "does not pin the engine family exactly" "$output"
assert_contains "the different-major caret names the per-pin reason" "that is not an exact" "$output"

# 11h-3. `==0.12.12` is legal cargo exact syntax and must AGREE with the lock ->
#        exit 0. This fixture is the proof for the strip fix in the exact arm and
#        NOT for the refusal arm: `==0.12.12` starts with `=`, so it takes the
#        exact arm either way, and measured, disabling the refusal arm leaves both
#        assertions below green. What it pins is the strip. Reverting only
#        `local want="${pin##*=}"` to `local want="${pin#=}"` reddens BOTH of them
#        (2 of 2, with the manifest and the lock in agreement): stripping exactly
#        one `=` left `=0.12.12` being compared against the lock's `0.12.12`, so a
#        perfectly healthy tree was false-refused.
root="$tmp_root/double-eq-exact-agrees"
make_lock_fixture "$root" "1.2.3" "0.12.12"
sed 's/"=0\.12\.12"/"==0.12.12"/' "$root/src-tauri/Cargo.toml" >"$root/src-tauri/Cargo.toml.tmp" &&
  mv "$root/src-tauri/Cargo.toml.tmp" "$root/src-tauri/Cargo.toml"
run_check "$root"
assert_eq "a double-equals exact pin agrees with the lock and exits 0" "0" "$status"
assert_contains "the double-equals pin reports the app version" "versions match: 1.2.3" "$output"

# 11h-4. A QUOTED-KEY manifest with exact pins is HEALTHY -> exit 0. This fixture
#        pins the value extraction in `pin_of`: a legal TOML quoted key must NOT be
#        read as the requirement. The extraction used to take the FIRST quoted
#        string on the line, which for `"archimedes-codes-harness-core" = "=0.12.12"`
#        is the KEY, so a perfectly healthy tree was refused with a message naming
#        the crate name as the requirement.
#
#        BASELINE, MEASURED — and it is NOT `main`. Measured by checking out each
#        baseline's `scripts/check-versions.sh` and running this fixture against it:
#          * `main` (`d0d621e`): exit 0, `versions match: 1.2.3` — GREEN. main has
#            no exact-form refusal at all, so the mis-extracted key never became a
#            refusal; the fixture cannot be a revert-sensitivity for main.
#          * `31916a5`, `5a5c9e2`, `a5f8309`: exit 0 each, same output — GREEN.
#            None of the three has the refusal string, so none reddens on this
#            shape either. (All three are unreachable from `main` and from `HEAD`;
#            they are quoted here only because the sensitivity table below names
#            them, and the honest reading of that table is that it says nothing
#            about this fixture.)
#          * `HEAD` at the time of writing (`d128e57`, the branch tip before this
#            fix): exit 1, six lines of `requires "archimedes-codes-harness-core"`
#            and friends — RED. The refusal arm added on this branch turned a
#            silently-skipped extraction into a false refusal, and THIS fixture is
#            what reddens there.
#        So the claim this fixture pins is branch-local: it is red on the branch tip
#        that introduced the exact-form refusal and green on every baseline above.
#
#        The two needles are the shape of a PASS, and `exit 0` alone would not be
#        enough: a fixture whose manifest pins nothing is also green, so
#        `versions match: 1.2.3` is what says the three app files still agree after
#        the `sed` rewrote the pins, and the quoted-key rewrite is counted below so
#        a `sed` that silently matched nothing cannot leave this fixture asserting
#        the unquoted shape it is named after.
root="$tmp_root/quoted-key-exact-agrees"
make_lock_fixture "$root" "1.2.3" "0.12.12"
# The quoted-key form of all six pins. No `/g` and no address beyond the line
# start, so every one of the six is rewritten — counted, not assumed.
sed 's/^archimedes-codes-harness-\(.*\) = "=0\.12\.12"/"archimedes-codes-harness-\1" = "=0.12.12"/' \
  "$root/src-tauri/Cargo.toml" >"$root/src-tauri/Cargo.toml.tmp" &&
  mv "$root/src-tauri/Cargo.toml.tmp" "$root/src-tauri/Cargo.toml"
quoted_keys="$(grep -c '^"archimedes-codes-harness-.*" = "=0\.12\.12"$' "$root/src-tauri/Cargo.toml")"
assert_eq "the quoted-key fixture really rewrote all six pins" "6" "$quoted_keys"
run_check "$root"
assert_eq "a quoted-key manifest with exact pins exits 0" "0" "$status"
assert_contains "the quoted-key manifest reports the app version" "versions match: 1.2.3" "$output"
# BY NAME: the false refusal named a CRATE NAME as the requirement. That string
# must not appear anywhere in the output of a healthy tree.
if [[ "$output" == *'requires "archimedes-codes-harness'* ]]; then
  echo "FAIL a quoted key is not read as the requirement"
  echo "       actual output: $output"
  failures=$((failures + 1))
else
  echo "ok   a quoted key is not read as the requirement"
fi

# 11h-5. A TRAILING `#` COMMENT CANNOT STAND IN FOR THE PIN. -> exit 1, naming
#        the version in the PIN. This is the review finding "Commented versions
#        can hide drift", and the shape it names is a pin that was bumped and the
#        old one left behind in a comment:
#        `archimedes-codes-harness-core = "=0.12.13" # previously "=0.12.12"`
#        against a lock resolving 0.12.12.
#
#        BASELINE, MEASURED — and here the regression is on THIS BRANCH, not on
#        `main`. Both baselines were run against this exact fixture:
#          * `main` (`d0d621e`): exit 1 — it reads the value with
#            `match(body, /"[^"]*"/)`, which stops at the closing quote and never
#            reaches the comment, so `=0.12.13` is what gets compared.
#          * The branch tip before the fix (`07523d0`): exit 0, `versions match:
#            1.2.3`. The comment's version was compared and the PIN's version
#            never was. `pin_of` left the comment on the line, and the
#            single-pass `gsub` that unwrapped quotes paired the value's opening
#            `"` with the FIRST `"` INSIDE THE COMMENT — so the value came back
#            `=0.12.13" # previously "=0.12.12`, and the strip cut it at the
#            comment's quote. A comment could therefore hide a patch-level pin
#            drift, which is the one thing assertion 3 exists to catch.
#        So this fixture is a REVERT SENSITIVITY in the ordinary direction: it is
#        red on the tree that shipped the gap and green after the comment is
#        stripped before the value is read. Re-derive the pre-fix tree by content:
#        `git log --oneline -S 'sub(/#./, "", req)' -- scripts/check-versions.sh`.
#
#        ⚠ WHAT THIS FIXTURE PINS, AND WHAT IT CANNOT. It pins the SHAPE: a
#        comment on an engine pin must not stand in for the pin. It does NOT pin
#        the ORDER of the comment strip inside `pin_of`, and that is worth saying
#        because the first draft of this block claimed it did. MEASURED: with the
#        scan in `pin_of` doing the unwrapping, moving `sub(/#.*/, "", req)` to
#        AFTER the unwrap, or deleting it outright, leaves this fixture GREEN —
#        the scan stops at the value's own closing quote and never reaches the
#        comment, so the comment cannot corrupt the value any more. The mutation
#        that reddens the OLD behaviour is the one that was actually there: the
#        single-pass `gsub` alternation that paired the value's opening `"` with
#        the FIRST `"` inside the comment. Restoring that gsub in place of the
#        scan reddens the single-quote fixture instead (11h-6), which is the
#        mutation with a proof of its own. So the honest claim for 11h-5 is the
#        shape and the baseline: it is RED on the tree that shipped the gap and
#        GREEN after, and no reordering of the strip can move it.
root="$tmp_root/commented-version-hides-drift"
make_lock_fixture "$root" "1.2.3" "0.12.12"
sed 's/^archimedes-codes-harness-core = "=0\.12\.12"$/archimedes-codes-harness-core = "=0.12.13" # previously "=0.12.12"/' \
  "$root/src-tauri/Cargo.toml" >"$root/src-tauri/Cargo.toml.tmp" &&
  mv "$root/src-tauri/Cargo.toml.tmp" "$root/src-tauri/Cargo.toml"
# Counted, not assumed: the rewrite has to have landed on the one crate named.
commented="$(grep -c '^archimedes-codes-harness-core = "=0\.12\.13" # previously "=0\.12\.12"$' "$root/src-tauri/Cargo.toml")"
assert_eq "the commented-pin fixture really planted the commented pin" "1" "$commented"
run_check "$root"
assert_eq "a commented pin that drifts from the lock exits 1" "1" "$status"
assert_contains "the commented-pin refusal says the manifest and the lock disagree" "disagree about the engine family" "$output"
assert_contains "the commented-pin refusal names the version in the PIN" "0.12.13" "$output"
assert_contains "the commented-pin refusal names the resolved version" "0.12.12" "$output"
assert_contains "the commented-pin refusal says an exact pin is compared exactly" "compared exactly" "$output"
# AND THE PIN IS QUOTED EXACTLY AS THE MANIFEST WROTE IT. This is the needle for
# the second review finding on the same function — "Errors add an equals sign".
# The value `pin_of` hands back is BOTH what the guard judges and what the
# disagreement message prints, so an exact form that gets normalised on the way
# out invents a requirement the author never wrote: measured, a manifest pinning
# `=0.12.13` was reported as `pins "==0.12.13"`, and an operator is then sent to
# go looking for a second `=` that is not there. The manifest line above writes
# ONE `=`, so the needle is that one `=` and the doubled form is the failure.
assert_contains "the commented-pin refusal quotes the pin as written" 'pins "=0.12.13"' "$output"
if [[ "$output" == *'pins "==0.12.13"'* ]]; then
  echo "FAIL the refusal does not invent an equals sign"
  echo "       actual output: $output"
  failures=$((failures + 1))
else
  echo "ok   the refusal does not invent an equals sign"
fi
# AND BY NAME, the other direction: the comment must not be what the guard read.
# The disagreement message quotes the pin as the guard judged it, so a value that
# still carries the comment's text is the broken shape.
if [[ "$output" == *'previously'* ]]; then
  echo "FAIL the comment is not read as part of the requirement"
  echo "       actual output: $output"
  failures=$((failures + 1))
else
  echo "ok   the comment is not read as part of the requirement"
fi

# 11h-6. A SINGLE-QUOTED exact pin is the same pin as a double-quoted one and must
#        AGREE with the lock -> exit 0. This is the review finding "Single-quoted
#        exact pins fail": TOML admits a single-quoted basic string and cargo
#        accepts it, so `archimedes-codes-harness-core = '=0.12.12'` is legal and
#        is the exact form.
#
#        BASELINE, MEASURED:
#          * `main` (`d0d621e`): exit 0 — its `pin_of` takes the QUOTED branch,
#            `match(body, /"[^"]*"/)`, and for a single-quoted value that match
#            finds no `"` at all, so it falls to the unquoted branch whose
#            `gsub` removes every space and comma and leaves bare `0.12.12`.
#          * The branch tip before the fix (`07523d0`): exit 1, REFUSED as not
#            exact, with the value reported as `" '=0.12.12'"` — the leading space
#            and BOTH quotes still attached. The unwrapping alternation named only
#            the double quote. A false refusal on a legal manifest is a CI failure
#            nobody earned, so this fixture is a REVERT SENSITIVITY in the other
#            direction: red on the tree that shipped it, green after single quotes
#            are unwrapped.
#
#        The needle here is the PASS shape, and `exit 0` alone would not be
#        enough — a manifest pinning nothing is also green. `versions match: 1.2.3`
#        says the three app files still agree after the rewrite, the rewrite is
#        COUNTED below so a `sed` that matched nothing cannot leave this fixture
#        asserting the double-quoted shape it is named after, and the BY-NAME check
#        is the one that would catch the false refusal coming back.
root="$tmp_root/single-quoted-exact-agrees"
make_lock_fixture "$root" "1.2.3" "0.12.12"
sed 's/^archimedes-codes-harness-core = "=0\.12\.12"$/archimedes-codes-harness-core = '"'"'=0.12.12'"'"'/' \
  "$root/src-tauri/Cargo.toml" >"$root/src-tauri/Cargo.toml.tmp" &&
  mv "$root/src-tauri/Cargo.toml.tmp" "$root/src-tauri/Cargo.toml"
single_quoted="$(grep -c "^archimedes-codes-harness-core = '=0\.12\.12'$" "$root/src-tauri/Cargo.toml")"
assert_eq "the single-quoted fixture really rewrote the core pin" "1" "$single_quoted"
run_check "$root"
assert_eq "a single-quoted exact pin agrees with the lock and exits 0" "0" "$status"
assert_contains "the single-quoted pin reports the app version" "versions match: 1.2.3" "$output"
if [[ "$output" == *"does not pin the engine family exactly"* ]]; then
  echo "FAIL a single-quoted exact pin is not refused on form"
  echo "       actual output: $output"
  failures=$((failures + 1))
else
  echo "ok   a single-quoted exact pin is not refused on form"
fi

# 11i. The UMBRELLA required ONLY in the manifest -> exit 1, with the UMBRELLA
#      message. Nit A. The refusal iterated the lock's resolved requirement lines
#      only, and a manifest-only requirement resolves to nothing — so a compat shim
#      declaring the umbrella in `src-tauri/Cargo.toml` fell through to assertion 3
#      and was reported as version disagreement: the right verdict for the wrong
#      reason, sending an operator chasing a compat-shim regression to a message
#      about versions. Measured against `31916a5`'s script (the commit BEFORE the
#      one that added this assertion's manifest-only branch) this shape exited 0
#      with only a "stale entry" note, because the lock's own block is what the
#      guard saw and nothing resolved to it. THREE assertions redden against that
#      baseline, and zero against `5a5c9e2` or `a5f8309` — see the sensitivity
#      table under case 11j.
#
#      ⚠ 11f is the resolved half of the same rule (the app's dependency list names
#      the umbrella, so a requirement line carries it). This is the manifest half,
#      and the two are not interchangeable: the shim that matters is the one written
#      in the manifest, which is where a compat shim gets written.
root="$tmp_root/harness-umbrella-manifest-only"
make_lock_fixture "$root" "1.2.3" "0.12.12"
# The shim: the umbrella named in the manifest ALONGSIDE the six sub-crates.
printf 'archimedes-codes-harness = "=0.12.12"\n' >>"$root/src-tauri/Cargo.toml"
# ...and the umbrella block in the lock, which NO app-block requirement resolves to.
printf '[[package]]\nname = "archimedes-codes-harness"\nversion = "0.12.12"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\nchecksum = "%s"\n\n' "$FIXTURE_CHECKSUM" >>"$root/Cargo.lock"
run_check "$root"
assert_eq "a manifest-only umbrella requirement exits 1" "1" "$status"
assert_contains "the manifest-only umbrella gets the UMBRELLA message" "UMBRELLA" "$output"
assert_contains "the manifest-only umbrella says it came from the manifest" "manifest-only" "$output"

# 11j. The app lock block OMITS one harness crate's dependency line, and its
#      standalone block still names the crate -> exit 0, and NO floor refusal. Nit
#      B, in the shape nit B actually describes: a `[[package]]` block carrying a
#      harness name that nothing in the app block resolves to. Measured on the
#      tree, this shape is green for the reason below, and the fixture's job is to
#      pin that reason rather than to assume it.
#
#      ⚠ THE MECHANISM IS THE MANIFEST'S NAMES, NOT THE RESOLVED REQUIREMENT'S.
#      Assertion 1 decides judged-vs-stale against `${req_names[@]}` PLUS
#      `${manifest_req_names[@]}`, so a crate the manifest still pins stays JUDGED
#      even when the lock's app block stops naming it — the count floor then still
#      sees six, and there is no floor refusal to misdiagnose. That half is correct
#      and is what this fixture proves.
#
#      ⚠⚠ THE SECOND HALF OF THIS PARAGRAPH WAS FALSE AND IS REMOVED. It used to
#      say the omission "DOES cost assertion 3: with no `req|` line, that crate's
#      lock version has nothing to be compared against and the manifest↔lock
#      comparison silently skips it", and drew the conclusion "a lock that drifted
#      `core` alone under a `=0.12.12` pin therefore exits 0 here". Measured, that
#      conclusion is wrong, and the sentence before it misreads the code:
#      assertion 3 resolves each manifest pin against `${judged[@]}` — the
#      `[[package]]` BLOCKS, by name — and never consults the app block's
#      `dependencies` list. So the omitted dependency line is IRRELEVANT to
#      assertion 3: `core` is still judged (via the manifest name), its block is
#      still in `${judged[@]}`, and the manifest pin is still compared against
#      that block's version. Isolated both ways: with the line omitted and `core`'s
#      block drifted to `0.13.0` under a `=0.12.12` pin, the guard exits 1; with
#      the line PRESENT and the same drift, it exits 1 identically, via assertion 2
#      ("the engine family does not agree on ONE version"). The omission changes
#      nothing assertion 3 or 2 can see.
#
#      So there is NO "recorded, not fixed" hole here, and the previous sentence
#      that justified recording one was the only justification there was. What the
#      omission DOES cost is narrower and real: `core` stops appearing in
#      `${req_names[@]}`, so assertion 1's "something resolves to it" evidence for
#      that crate now comes from the manifest alone rather than from both witnesses.
#      That is a weakening of assertion 1's evidence, not a silent skip in
#      assertion 3, and it is not a refusal this guard loses.
#
#      MUTATION-PROVED, and the mutation is the one this shape is about: with
#      assertion 1's judged loop narrowed to `${req_names[@]}` alone — the manifest
#      names dropped — this fixture goes RED with exit 1 and the count floor saying
#      "resolves 5 archimedes-codes-harness* package(s) … refusing to pass on a set
#      this small", which is precisely the misdiagnosis nit B names. It is NOT
#      sensitive to the `31916a5` pre-fix script either (measured: 11j is green on
#      `31916a5`, `5a5c9e2` and `a5f8309` alike — all three changes touched
#      assertion 3's pin comparison or the umbrella header, not assertion 1), so
#      its proof is this mutation and not any revert.
#
#      ⚠ WHAT IS UNTESTED HERE, SAID PLAINLY: nit B's original claim — that an
#      `--offline` / `--locked` lock produced a FLOOR-REFUSAL message that
#      misdiagnosed a healthy tree — has no fixture. No shape this guard can see
#      produces it: on a tree where the manifest still pins six, the manifest's own
#      names keep all six blocks judged and the floor never trips. The fixture above
#      pins the shape and the reason it is green; the floor-refusal misdiagnosis is
#      not reproduced anywhere.
#
#      The other shape this used to describe is NOT green, and the old fixture did
#      not build either: an app block that omits the line AND a standalone block
#      with no `source` exits 1, as a PATH dep, because the manifest name keeps the
#      source-less block judged and a judged block with no `source` is a refusal.
#      The old 11j built a third shape instead — the app block's dependency entry
#      rewritten to a BARE name — which is the app block's resolved-dependency list
#      and not a `[[package]]` block at all, so it never exercised the shape named
#      above and its "staying right is pinned rather than assumed" argument did not
#      apply to it.
#
# ─────────────────────────────────────────────────────────────────────────────
# FIXTURE SENSITIVITY, WITH THE BASELINE SHA NAMED — because "pre-fix" is
# ambiguous and the two readings INVERT the table.
#
# This file has three fixtures whose value is measured by running them against an
# OLDER `check-versions.sh`. There are two plausible baselines and they do not
# agree:
#
#   * `31916a5` — the commit before `5a5c9e2`, i.e. before the exact-pin fix and
#     before the umbrella manifest-only branch. Against THIS baseline the table
#     below is exactly right.
#   * `5a5c9e2` — the commit `a5f8309` re-reviews. It ALREADY CONTAINS BOTH FIXES,
#     so against this baseline nothing is sensitive and the table reads backwards.
#
# Every count below was measured by checking out that SHA's
# `scripts/check-versions.sh` and running these fixtures against it with the
# assertions in this file. "n failures" = n assertions in that case's block
# redden.
#
#   baseline `31916a5`:
#     11e  exit 1, 0 failures   (green — `0.13 != 0.12` is caught by the
#                               major/minor branch, so it proves nothing here)
#     11g  exit 0, 5 failures   SENSITIVE — this is the exact-pin fix's proof
#     11h  exit 0, 0 failures   control, green by design
#     11i  exit 0, 3 failures   SENSITIVE — the umbrella manifest-only branch
#     11j  exit 0, 0 failures   NOT sensitive to any revert (see below)
#
#   baseline `5a5c9e2`: 0 failures for all five. Both fixes are already in it,
#     so it is not a usable baseline for any of these claims.
#
#   baseline `a5f8309`: 0 failures for all five — the suite is green.
#
# So the accurate one-line statement is: 11g and 11i are sensitive to a revert of
# `5a5c9e2` (measured against `31916a5`: 5 and 3 failures, all in those two
# cases); 11h is a control and sensitive to nothing by design; 11j is NOT
# sensitive to either revert and is proved only by the mutation named above.
#
# 11j's mutation, restated with the same precision: narrowing assertion 1's judged
# loop to `${req_names[@]}` alone makes 11j go RED (exit 1, count floor "resolves
# 5 …"), and no baseline revert does. A mutation that reddens the fixture and a
# revert that does not are different claims, and only the first one is true here.

#   baseline: the tree BEFORE the exact-form refusal landed
#             (re-derive with: git log --oneline -S 'does not pin the engine family exactly'
#              -- scripts/check-versions.sh   # the commit listed ADDED the refusal;
#                                             # its parent is the pre-fix baseline)
#     11h                exit 0, 6 failures   RED — asserted the gap; the rebuilt block
#                                             inverts all six, so this is a forward change
#                                             and not a revert sensitivity
#     caret-major-refused  exit 0, 4 failures  RED — the TDD-first proof: "^0.13.0" over
#                                             0.12.12 printed "versions match" and exited 0
#     double-eq-exact-agrees  exit 1, 2 failures  RED — "==0.12.12" false-refused a
#                                             healthy tree
#
#   baseline: the branch tip BEFORE the two review findings were fixed
#             (`07523d0`, the tip this round started from — re-derive with
#              `git log --oneline -S 'sub(/#./, "", req)' -- scripts/check-versions.sh`,
#              whose parent is that baseline)
#     commented-version-hides-drift  exit 0, 0 failures  GREEN ON THE BASELINE TOO —
#                                             this fixture is NOT a revert sensitivity.
#                                             `07523d0` prints "versions match: 1.2.3"
#                                             and exits 0 on the shape, so the fixture
#                                             IS red there on the exit code and the
#                                             needles, but no reordering or removal of
#                                             the comment strip moves it: with the scan
#                                             in `pin_of` doing the unwrapping the
#                                             comment cannot corrupt the value at all.
#                                             Measured — deleting the strip or moving
#                                             it after the unwrap both leave this block
#                                             green. It pins the SHAPE, not the order.
#     single-quoted-exact-agrees  exit 1, 3 failures  RED — the single-quote unwrap is
#                                             what fixes it, and the mutation that
#                                             reddens it is the one that was there:
#                                             restoring the old double-quote-only gsub
#                                             in place of the scan reddens exactly this
#                                             block's 3 assertions and nothing else.
#
#   MUTATION PROOF, the three that are load-bearing, all measured on this tree:
#     * single-quote unwrap reverted to the old `gsub` alternation ->
#       77 ok / 3 FAIL, and the 3 are exactly `single-quoted-exact-agrees`'
#     * the exact `=` count normalised on the way out (put one `=` back on the
#       exact shape, so `=0.12.13` is reported as `==0.12.13`) ->
#       80 ok / 2 FAIL, and the 2 are exactly `commented-version-hides-drift`'s
#       quoted-pin needles. That is the mutation that proves the guard prints the
#       requirement as the author wrote it rather than a form of its own.
#     * the exact-form recognition reordered (strip the leading `=`s BEFORE
#       testing the shape, so the `=` is gone by the time the test runs) ->
#       64 ok / 16 FAIL across every fixture that pins an exact pin, including
#       the real tree. That is the mutation that proves the exact arm is live:
#       with it, a healthy tree is refused.
#
#   ⚠ THE THIRD MUTATION ABOVE IS A HISTORY NOTE, NOT SOMETHING YOU CAN RUN
#   AGAINST THIS FILE. It was measured while `pin_of` still carried a shape test
#   of its own; the test and the `sub(/^=+/, "", req)` that fed it are gone, so
#   there is no ordering left to reorder and the mutation cannot be planted.
#   Re-run the first two, which are both against live code:
#     * restore `gsub(/^[[:space:]]*"[[:space:]]*|"[[:space:]]*[,[:space:]]*$/,
#       "", req)` in place of the scan -> 3 FAIL, all in
#       `single-quoted-exact-agrees`
#     * put `if (req ~ /^==?[0-9]/) return "=" req` and
#       `sub(/^=+/, "", req)` back at the foot of `pin_of` -> 2 FAIL, both in
#       `commented-version-hides-drift`
#   What the exact arm being LIVE is proved by now is simpler and needs no
#   mutation at all: plant a non-exact pin on the real tree and watch the guard
#   redden. `archimedes-codes-harness-core = "^0.12.12"` in
#   `src-tauri/Cargo.toml` exits 1 with `does not pin the engine family exactly`
#   and names `^0.12.12`; a bare `0.12.12` at the SAME version the lock resolves
#   also exits 1, which is the shape that proves the rule is on FORM and not on
#   the comparison. `git checkout -- src-tauri/Cargo.toml` and it is green again.
#   And the two that are NOT load-bearing, recorded so the next reader does not
#   have to rediscover them: deleting the comment strip, and moving it after the
#   unwrap.
root="$tmp_root/harness-unresolved-harness-block"
make_lock_fixture "$root" "1.2.3" "0.12.12"
# Drop the app block's resolved-dependency line for `core` and leave `core`'s own
# block in the lock: the crate is now named by a block that nothing resolves to.
awk '/^ "archimedes-codes-harness-core / { next } { print }' \
  "$root/Cargo.lock" >"$root/Cargo.lock.tmp" && mv "$root/Cargo.lock.tmp" "$root/Cargo.lock"
run_check "$root"
assert_eq "an unresolved harness lock block on a healthy tree exits 0" "0" "$status"
assert_contains "the unresolved block does not turn into a floor refusal" "versions match: 1.2.3" "$output"
# BY NAME, not by exit code alone: the count floor's message is the refusal this
# shape was suspected of producing, and it is the one that must NOT appear.
if [[ "$output" == *"refusing to pass on a set this small"* ]]; then
  echo "FAIL the unresolved block prints no count-floor refusal"
  echo "       actual output: $output"
  failures=$((failures + 1))
else
  echo "ok   the unresolved block prints no count-floor refusal"
fi

if ((failures > 0)); then
  echo
  echo "$failures check(s) failed" >&2
  exit 1
fi

echo
echo "all checks passed"
