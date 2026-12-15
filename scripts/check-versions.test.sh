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
# A SECOND builder, deliberately, and not an extension of `make_fixture`: the
# 22 existing call sites are a three-file tree with no `[workspace]` table and no
# lockfile, and every one of them passes whatever this guard does. Adding lock
# fields to `make_fixture` would change the shape under those cases, and a case
# that changes shape while you add cases is a case you can no longer reason about.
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
# The six cases below are the whole reason this file grew a second fixture
# builder. Before the move to crates.io the family was seven `[workspace] members`
# vendored into the tree, and `make_fixture` writes no workspace and no lockfile,
# so all 22 call sites above passed whatever the guard did — this behaviour had
# ZERO coverage. Each case plants ONE regression and asserts the guard refuses it
# for that reason alone; a fixture that passes on the broken lock proves nothing,
# so each one was mutation-proved by breaking the assertion it covers and watching
# it redden (the matrix is in the commit message and the report).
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

if ((failures > 0)); then
  echo
  echo "$failures check(s) failed" >&2
  exit 1
fi

echo
echo "all checks passed"
