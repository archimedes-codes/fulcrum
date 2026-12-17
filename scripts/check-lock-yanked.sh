#!/usr/bin/env bash
#
# Fail if `Cargo.lock` pins a version that crates.io has yanked.
#
# ─────────────────────────────────────────────────────────────────────────────
# WHY THIS EXISTS — A REAL RELEASE SHIPPED ONE
# ─────────────────────────────────────────────────────────────────────────────
# `v0.12.9` published with four yanked entries in its lock: `serde`,
# `serde_core` and `serde_derive` at 1.0.229 and `pin-project-lite` at 0.2.17.
# The tree had already fixed exactly this once — commit `64355eb` ("chore:
# un-yank the release lock") raised all four — and PR #56 moved them straight
# back down. That was not a decision: its branch was cut from `5d4e6d1`, which
# ALREADY CONTAINED `64355eb`, so the branch had the fix and then reverted it.
# Nothing in the repo could see it happen.
#
# WHY NO EXISTING GATE CAUGHT IT, MEASURED ON THIS CHECKOUT (not reasoned about).
# Each row below was run against the EXACT `Cargo.lock` that shipped `0.12.9`
# (the yanked versions with their correct checksums, taken verbatim from
# `a8646e7`) on a clean tree:
#
#   cargo check --locked ............ exit 0   MISSES IT
#   cargo metadata --locked ......... exit 0   MISSES IT
#   cargo package --list ............ exit 0   MISSES IT (no yank line at all)
#   cargo update --offline --workspace  exit 0   MISSES IT, rewrites 9 lines
#   cargo publish -p <the engine crate, in the repo that owns it> --dry-run ... REPORTS IT, exit 0
#
# So `--locked` in CI — the obvious hardening, and the one this repo was going to
# add for this reason — would NOT have caught it. `--locked` asserts the lock
# still matches the MANIFESTS; it does not re-validate a single third-party
# entry, and cargo will not re-resolve a lock it already has. The yanked state is
# reachable only by a hand-edit or a bad merge (cargo itself REFUSES to resolve
# to a yanked version — `cargo update --precise 1.0.229` says "version 1.0.229 is
# yanked" and exits 1), and once it is in the file, every build path trusts the
# recorded checksum and ships it.
#
# The ONE cargo path that reports it is `cargo publish`, and only as a WARNING on
# stderr — which is precisely the command that put `0.12.9` on crates.io, with
# the warning scrolling past in a successful publish. A guard cannot live there:
# publishing is a human act, not a CI step, and `release.yml` deliberately has no
# build stage.
#
# ─────────────────────────────────────────────────────────────────────────────
# WHAT THIS GUARD READS, AND WHY THE OBVIOUS SOURCE IS A TRAP
# ─────────────────────────────────────────────────────────────────────────────
# The natural source is the crates.io HTTP API (`/api/v1/crates/<name>`, which
# carries a `yanked` boolean per version). It is NOT used, for two reasons that
# are both disqualifying in CI:
#
#   1. It is a NETWORK dependency in a gate whose whole job is to be runnable
#      anywhere. A rate-limited or unreachable index must not be able to turn
#      this green — and, worse, must not turn it RED for a clean tree.
#   2. It makes the guard's verdict a function of the moment it ran. A version
#      yanked TODAY passes a guard run YESTERDAY. That is not a flaky check, it
#      is a check that answers a different question than the one asked.
#
# So the witness is cargo's OWN sparse index cache
# (`~/.cargo/registry/index/index.crates.io-*/.cache/<2>/<2>/<name>`), which
# records `"yanked": true|false` per version. Measured on this checkout: all 291
# third-party locked packages are answerable from it, offline, with no network
# call at all. It is the same data cargo resolves against.
#
# ⚠ A CACHE MISS IS A REFUSAL, NEVER A PASS. The cache only holds crates cargo
# has actually fetched, so a cold `CARGO_HOME`, a fresh CI runner before the
# cache step, or a package added to the graph since the last fetch will not have
# an entry. Reporting "not in cache" as clean would be the vacuous-green class
# this repo refuses everywhere else (`check-rquickjs-allocator.sh`'s `-p` form,
# `check-versions.sh`'s hardcoded member list, `childproc.rs`'s blind census
# root): a guard that cannot see the thing it polices would print green over a
# yanked lock and be trusted forever. So an unanswerable package exits 2 with
# its name printed, and the fix is to fetch (`cargo fetch`), not to ignore.
#
# ⚠ AND THE PARSE IS NOT A GREP. The cache file is a sparse-HTTP blob: an ETag
# line, then NUL-separated JSON records, one per version. `"yanked"` also appears
# as a substring nowhere else, but a naive `grep -o '"yanked":true'` across the
# raw bytes cannot tell WHICH VERSION a flag belongs to — and every crate in this
# graph has some yanked version somewhere in its history (this one had 291 clean
# entries alongside four yanked). The record is parsed per line, keyed on its own
# `vers` field, and only that record's flag is read.
#
# Usage: check-lock-yanked.sh [repo-root] [--self-test] [--verbose] [--index-dir DIR]
#   repo-root    the checkout whose Cargo.lock is read (default: .)
#   --index-dir  read the sparse index cache from DIR instead of $CARGO_HOME.
#                This is the seam the self-test plants a fixture index through:
#                it is the SAME matching logic re-invoked, never a second
#                implementation, which is the shape check-rquickjs-allocator.sh's
#                `--input` uses for the same reason.
#   --self-test  plant fixture locks and a fixture index, and prove THIS guard —
#                re-invoked — can still fail, that a crate with BOTH a yanked
#                and a clean version is judged on its own, and that a cache miss
#                is refused rather than passed
#   --verbose    list every checked package, not just the failures
#
# Exit codes: 0 no locked version is yanked; 1 at least one IS yanked;
# 2 the check could not be run honestly (no lock, no cargo index cache, or a
# locked package the cache cannot answer for) — refused, never passed.

set -euo pipefail

usage() {
  cat >&2 <<'USAGE'
usage: check-lock-yanked.sh [repo-root] [--self-test] [--verbose] [--index-dir DIR]
USAGE
}

die() {
  printf 'error: %s\n' "$1" >&2
  exit "${2:-1}"
}

repo_root=""
self_test=false
verbose=false
index_override=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    -h | --help)
      usage
      exit 0
      ;;
    --self-test)
      self_test=true
      shift
      ;;
    --index-dir)
      if [[ $# -lt 2 || -z "${2:-}" ]]; then
        usage
        die "--index-dir requires a value (a sparse index cache directory)"
      fi
      index_override="$2"
      shift 2
      ;;
    --index-dir=*)
      index_override="${1#--index-dir=}"
      if [[ -z "$index_override" ]]; then
        usage
        die "--index-dir requires a value (a sparse index cache directory)"
      fi
      shift
      ;;
    --verbose | -v)
      verbose=true
      shift
      ;;
    -*)
      usage
      die "unknown argument: $1"
      ;;
    *)
      if [[ -n "$repo_root" ]]; then
        usage
        die "unexpected argument: $1"
      fi
      repo_root="$1"
      shift
      ;;
  esac
done

repo_root="${repo_root:-.}"

if [[ ! -d "$repo_root" ]]; then
  die "repo root is not a directory: $repo_root" 2
fi

lock="$repo_root/Cargo.lock"
if [[ ! -f "$lock" ]]; then
  die "no Cargo.lock at $lock — refusing to certify a lock this could not read" 2
fi

# --- the index cache ---------------------------------------------------------

# The sparse index cache root. `$CARGO_HOME` wins when set (it is what cargo
# itself honours), else the default. Globbed rather than named: the directory
# carries a hash of the index URL (`index.crates.io-1949cf8c6b5b557f`), which is
# cargo-internal and changes with the registry config — a hardcoded suffix would
# be a blind root the day that changes.
#
# ⚠ THE TRAILING `return 0` IS LOAD-BEARING, AND IT IS NOT COSMETIC. The loop's
# last command is `[[ -d "$d" ]] && printf …`, so when NOTHING matches the last
# command is a false `[[`, the function returns 1, and a function's status is
# its last command's. That status reaches the caller through
# `roots_text="$(index_cache_roots)"` — a TOP-LEVEL assignment, and `set -e`
# kills the shell on a failing top-level assignment BEFORE the
# `[[ -z "$roots_text" ]]` refusal below can run. Measured on this script: with a
# cold `CARGO_HOME` the whole program exited **1** with an **empty** stderr,
# printing neither its message nor reaching any code after the discovery.
#
# Two consequences, and the second is the one that reddened a CI run:
#
#   1. The documented exit 2 ("could not be run honestly") was unreachable on
#      exactly the input it exists for. Exit 1 means "a yanked version IS
#      locked", so a runner with no index cache was reported as having FOUND a
#      yanked pin — a false accusation, not merely a wrong code.
#   2. The self-test could not see it. Every other case passes `--index-dir`,
#      which sets `index_override` and bypasses this discovery entirely, so the
#      refusal path had ZERO coverage.
#
# WHY THIS BITES ON CI AND NOT HERE: a runner may ship a cargo config that
# REPLACES `crates-io` (Avrea does — `[source.crates-io] replace-with = "cache"`
# pointing at its own sparse registry), so cargo's index records no longer land
# under `index.crates.io-<hash>` and this glob finds nothing. The log says so on
# every download line — `Downloaded X (registry \`cache\`)`, not `crates-io`. A
# guard whose witness is a PATH inherits every assumption about how that path got
# there, and a runner swap is exactly the change that moves it while the diff
# stays clean.
#
# A `for` loop whose body is a compound command is also exempt from `set -e` on
# its own, which is why this died at the ASSIGNMENT rather than inside the loop.
index_cache_roots() {
  local home="${CARGO_HOME:-$HOME/.cargo}"
  local d
  # `*` and NOT `index.crates.io-*`: a registry that REPLACES crates.io writes its
  # cache under its OWN url hash, so the crates.io-named glob misses it while
  # `cargo fetch` happily succeeds — a runner ends up with a populated cache the
  # guard cannot see, and the fetch step and the guard disagree. Only a SPARSE
  # index has a `.cache` directory (a git index has `.git`), so this stays
  # specific to "whatever sparse registry cargo actually used".
  #
  # WHAT THAT ASSUMES: a pull-through mirror of crates.io carries the same
  # `yanked` flags, because it proxies the same index. The alternative — pin the
  # glob to crates.io and accept the guard cannot run on a replaced registry —
  # trades a real check for a vacuous green, the failure mode this repo refuses
  # everywhere else.
  for d in "$home"/registry/index/*/.cache; do
    [[ -d "$d" ]] && printf '%s\n' "$d"
  done
  return 0
}

cache_file_for() {
  local root="$1" name="$2" n
  # Lower-cased by hand, not with `${name,,}`: that is bash 4+ and
  # `macos-latest` runs bash 3.2 at /bin/bash, which is what `bash scripts/…`
  # in CI resolves to.
  n="$(printf '%s' "$name" | tr '[:upper:]' '[:lower:]')"
  # crates.io's sparse layout, by name length: 1 -> `1/<n>`, 2 -> `2/<n>`,
  # 3 -> `3/<first>/<n>`, else `<n[:2]>/<n[2:4]>/<n>`.
  local len=${#n} rel
  case "$len" in
    1) rel="1/$n" ;;
    2) rel="2/$n" ;;
    3) rel="3/${n:0:1}/$n" ;;
    *) rel="${n:0:2}/${n:2:2}/$n" ;;
  esac
  [[ -f "$root/$rel" ]] && printf '%s\n' "$root/$rel"
}

# Prints the `yanked` flag for ONE name+version from the cache: `true`, `false`,
# or nothing when the cache cannot answer. Reads the blob with `tr` so a NUL
# byte becomes a newline and each JSON record lands on its own line, then keys
# each record on its own `"vers"` — never a whole-file substring match, which
# cannot tell which version a flag belongs to.
read_yanked_flag() {
  local file="$1" name="$2" want="$3"
  # Lower-cased by hand: `${name,,}` is bash 4+ and `macos-latest` runs bash 3.2
  # at /bin/bash, which is what `bash scripts/…` in CI resolves to.
  local lower
  lower="$(printf '%s' "$name" | tr '[:upper:]' '[:lower:]')"
  tr '\0' '\n' <"$file" |
    LC_ALL=C awk -v name="$lower" -v want="$want" '
      {
        # Each record is one JSON object on one line. Pull `vers` and `yanked`
        # out of it and compare against the package we are asking about.
        if (match($0, /"name":"[^"]*"/)) {
          rec_name = substr($0, RSTART + 8, RLENGTH - 9)
        } else { rec_name = "" }
        if (match($0, /"vers":"[^"]*"/)) {
          rec_vers = substr($0, RSTART + 8, RLENGTH - 9)
        } else { next }
        if (rec_name != name || rec_vers != want) next
        if ($0 ~ /"yanked":true/)  { print "true";  exit }
        if ($0 ~ /"yanked":false/) { print "false"; exit }
        print "unknown"; exit
      }
    '
}

# --- the lock's package list -------------------------------------------------

# Emits `<name> <version>` for every `[[package]]` block, skipping the workspace's
# own members (they are not on any registry, so no cache entry can exist for them
# and asking would be a guaranteed false refusal). `awk` rather than a regex over
# the whole file because a lock is a flat list of blocks: a name/version pair has
# to be paired INSIDE one block or `serde`'s version can be read onto
# `serde_json`'s name.
# Emits `<name> <version>` for every `[[package]]` block that has a `source` line,
# i.e. every block that names a REGISTRY package.
#
# ⚠ THE DISCRIMINATOR IS `source`, NOT THE NAME, AND THAT IS THE WHOLE POINT.
# An earlier version skipped workspace members by comparing each block's name
# against the manifests' `[package] name`s. That is wrong in a way this repo's own
# layout makes reachable: the skip is keyed on a NAME, but two different packages
# can share one. A workspace member literally named `serde` — or any future member
# whose name collides with a crates.io package it also depends on — would make the
# name-based skip swallow the MEMBER's *registry* entry too, and the yanked version
# behind it would go unchecked.
#
# Measured on this checkout: the lock distinguishes the two cases without needing
# any manifest at all. Of its blocks, exactly ONE carries NO `source` line — `fulcrum`
# itself, the workspace's own package — and all 747 third-party blocks carry one,
# including the six `archimedes-codes-harness-*` engine crates that became registry
# dependencies when the vendored `crates/` tree was deleted. (Before that swap the
# numbers were the other way round: eight blocks without a `source`, the seven engine
# blocks plus `fulcrum`, because a path dep has no registry source to record.)
# `source` is therefore the field that actually means
# "this came from a registry", and keying on it removes the manifest read, the
# member list, and the collision, in one move.
#
# The lock is a flat list of blocks, so a name/version pair has to be paired INSIDE
# one block or `serde`'s version can be read onto `serde_json`'s name. `awk` rather
# than a regex over the whole file for that reason.
locked_packages() {
  awk '
    function flush() {
      if (name != "" && ver != "" && has_source) print name, ver
      name = ""; ver = ""; has_source = 0
    }
    /^[[:space:]]*\[\[package\]\]/ { flush(); next }
    /^[[:space:]]*\[/ { flush(); next }
    /^[[:space:]]*name[[:space:]]*=/ {
      if (match($0, /"[^"]*"/)) name = substr($0, RSTART + 1, RLENGTH - 2)
      next
    }
    /^[[:space:]]*version[[:space:]]*=/ {
      if (match($0, /"[^"]*"/)) ver = substr($0, RSTART + 1, RLENGTH - 2)
      next
    }
    /^[[:space:]]*source[[:space:]]*=/ { has_source = 1; next }
    END { flush() }
  ' "$lock"
}

# --- the check ---------------------------------------------------------------

# --- the self-test -----------------------------------------------------------
#
# The guard is re-invoked, never re-implemented: a second copy of the matching
# logic here would prove nothing about the shipped one. The fixture index is a
# real sparse-cache blob — NUL-separated JSON records, the shape cargo writes —
# so the parser is exercised on its actual input format rather than on a
# convenience format invented for the test.

self_test_root=""
self_test_failures=0

self_test_cleanup() {
  if [[ -n "$self_test_root" && -d "$self_test_root" ]]; then
    rm -rf -- "$self_test_root"
  fi
}

expect_exit() {
  local what="$1" want="$2"
  shift 2
  local got=0 output
  # `|| got=$?` and NOT `if ! output=$(...)`: under `if !`, the `!` inverts the
  # status so `$?` inside the branch is 0, and the harness would report
  # "expected 1, got 0" for a script that correctly exited 1 — a false FAIL that
  # looks like a broken guard rather than a broken test.
  output="$("$@" 2>&1)" || got=$?
  if [[ "$got" == "$want" ]]; then
    printf 'ok   %s (exit %s)\n' "$what" "$got"
  else
    printf 'FAIL %s\n' "$what"
    printf '       expected exit %s, got %s\n' "$want" "$got"
    printf '       output: %s\n' "${output:-<empty>}"
    self_test_failures=$((self_test_failures + 1))
  fi
}

# As `expect_exit`, but ALSO asserting the output carries `needle`. The exit code
# alone can be satisfied by the wrong reason, so a case that exists to prove a
# refusal RAN has to prove the refusal's own words came back too.
#
# `env -u CARGO_HOME` rather than a bare `CARGO_HOME= bash`, and the reason is
# that an EMPTY variable and an UNSET one are different here: the guard's
# discovery reads `${CARGO_HOME:-$HOME/.cargo}`, so `-u` makes the fixture honest
# about the shape it is pinning (a developer box and a CI runner both leave
# `CARGO_HOME` unset) rather than testing a third shape neither produces.
expect_output() {
  local what="$1" want="$2" needle="$3"
  shift 3
  local got=0 output
  # Same `|| got=$?` reasoning as `expect_exit` above: under `if !` the `!`
  # inverts the status and `$?` inside the branch is 0.
  output="$("$@" 2>&1)" || got=$?
  if [[ "$got" == "$want" && "$output" == *"$needle"* ]]; then
    printf 'ok   %s (exit %s, said %q)\n' "$what" "$got" "$needle"
    return 0
  fi
  printf 'FAIL %s\n' "$what"
  printf '       expected exit %s AND output containing %q\n' "$want" "$needle"
  printf '       got exit %s\n' "$got"
  printf '       output: %s\n' "${output:-<empty>}"
  self_test_failures=$((self_test_failures + 1))
  return 1
}

# Writes one sparse-index-cache blob for `name`, one JSON record per version.
# The ETag line and the NUL separator are cargo's own framing; a guard that
# parsed line-delimited JSON instead would find nothing here.
plant_index_record() {
  local root="$1" name="$2"
  shift 2
  local rel n="$name" len
  len=${#n}
  case "$len" in
    1) rel="1/$n" ;;
    2) rel="2/$n" ;;
    3) rel="3/${n:0:1}/$n" ;;
    *) rel="${n:0:2}/${n:2:2}/$n" ;;
  esac
  mkdir -p "$root/$(dirname "$rel")"
  # The two leading NULs are cargo's own framing (an empty first field before the
  # ETag line); copying them is what makes this blob byte-shape-identical to a
  # real one, so the parser is exercised on the format and not on a variant.
  printf '\0\0etag: "fixture"\0' >"$root/$rel"
  local vers yank
  for pair in "$@"; do
    vers="${pair%%:*}"
    yank="${pair##*:}"
    printf '{"name":"%s","vers":"%s","deps":[],"cksum":"0000000000000000000000000000000000000000000000000000000000000000","features":{},"yanked":%s,"pubtime":"2020-01-01T00:00:00Z"}\0' \
      "$name" "$vers" "$yank" >>"$root/$rel"
  done
}

# A minimal two-member workspace in this repo's shape, so the member-skip path is
# exercised rather than assumed.
plant_fixture_workspace() {
  local root="$1"
  mkdir -p "$root/daemon"
  cat >"$root/Cargo.toml" <<'FIXTURE'
[workspace]
resolver = "2"
members = ["daemon"]

[package]
name = "engine"
version = "9.9.9"
edition = "2021"

[dependencies]
somecrate = "1"
FIXTURE
  cat >"$root/daemon/Cargo.toml" <<'FIXTURE'
[package]
name = "daemon"
version = "9.9.9"
edition = "2021"
FIXTURE
}

run_self_test() {
  local script
  script="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/$(basename -- "${BASH_SOURCE[0]}")"

  self_test_root="$(mktemp -d)"
  trap self_test_cleanup EXIT

  local index="$self_test_root/index"

  # `somecrate` carries BOTH a yanked and a clean version. That is the shape the
  # whole guard turns on: every real crate has yanked versions in its history, so
  # a guard that could not tell WHICH version is locked would be permanently red.
  plant_index_record "$index" somecrate '1.0.0:false' '1.0.1:true'
  # A three-character name, to exercise the `3/<first>/<n>` layout branch.
  plant_index_record "$index" abc '2.0.0:true'
  # A two-character name, for the `2/<n>` branch.
  plant_index_record "$index" zz '3.0.0:false'

  # A lock that pins a YANKED version.
  local yanked_lock="$self_test_root/yanked"
  plant_fixture_workspace "$yanked_lock"
  cat >"$yanked_lock/Cargo.lock" <<'FIXTURE'
version = 4

[[package]]
name = "engine"
version = "9.9.9"

[[package]]
name = "daemon"
version = "9.9.9"

[[package]]
name = "somecrate"
version = "1.0.1"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "0000000000000000000000000000000000000000000000000000000000000000"
FIXTURE

  # The same lock, pinned at the CLEAN version. Byte-identical apart from one
  # digit, which is what makes it a pair rather than two unrelated fixtures.
  #
  # Written through a temp file rather than `sed -i`: GNU sed takes `-i EXPR
  # FILE`, BSD sed takes `-i SUFFIX EXPR FILE` and reads the EXPRESSION as the
  # backup suffix, so `sed -i 's/…/'` fails on macOS with
  # `sed: 1: "…": invalid command code f`. `sed … > tmp && mv` is the form that
  # means the same thing on both, and the self-test runs on the whole matrix.
  local clean_lock="$self_test_root/clean"
  cp -r "$yanked_lock" "$clean_lock"
  sed 's/^version = "1.0.1"$/version = "1.0.0"/' "$clean_lock/Cargo.lock" >"$clean_lock/Cargo.lock.tmp" &&
    mv "$clean_lock/Cargo.lock.tmp" "$clean_lock/Cargo.lock"

  # A lock naming a version the index has never heard of — the cache-miss case.
  local miss_lock="$self_test_root/miss"
  cp -r "$yanked_lock" "$miss_lock"
  sed 's/^version = "1.0.1"$/version = "7.7.7"/' "$miss_lock/Cargo.lock" >"$miss_lock/Cargo.lock.tmp" &&
    mv "$miss_lock/Cargo.lock.tmp" "$miss_lock/Cargo.lock"

  # The `3/<first>/<n>` and `2/<n>` layout branches, each on its own name. Based
  # on the CLEAN lock, so the only yanked entry in each is the one added here:
  # copied from the yanked lock instead, `somecrate` would dominate and both
  # cases would exit 1 for a reason the case name does not describe.
  local three_lock="$self_test_root/three-char" two_lock="$self_test_root/two-char"
  cp -r "$clean_lock" "$three_lock"; cp -r "$clean_lock" "$two_lock"
  printf '\n[[package]]\nname = "abc"\nversion = "2.0.0"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\nchecksum = "0"\n' >>"$three_lock/Cargo.lock"
  printf '\n[[package]]\nname = "zz"\nversion = "3.0.0"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\nchecksum = "0"\n' >>"$two_lock/Cargo.lock"

  # A lock with no third-party packages at all.
  local empty_lock="$self_test_root/empty"
  plant_fixture_workspace "$empty_lock"
  printf 'version = 4\n\n[[package]]\nname = "engine"\nversion = "9.9.9"\n\n[[package]]\nname = "daemon"\nversion = "9.9.9"\n' >"$empty_lock/Cargo.lock"

  # A lock whose member block has the SAME NAME as a registry package it also
  # depends on. This is the collision that a name-based member skip got wrong: the
  # member and the registry entry share a name, so skipping by name swallowed the
  # registry entry too and the yanked version went unchecked. The lock carries the
  # real discriminator — a member block has NO `source` line, a registry block
  # always does — so `locked_packages` keys on `source` and the collision is inert.
  local collide="$self_test_root/member-name-collides"
  plant_fixture_workspace "$collide"
  cat >"$collide/Cargo.toml" <<'FIXTURE'
[workspace]
resolver = "2"
members = ["daemon"]

[package]
name = "somecrate"
version = "9.9.9"
edition = "2021"
FIXTURE
  cat >"$collide/Cargo.lock" <<'FIXTURE'
version = 4

[[package]]
name = "somecrate"
version = "9.9.9"

[[package]]
name = "daemon"
version = "9.9.9"

[[package]]
name = "somecrate"
version = "1.0.1"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "0000000000000000000000000000000000000000000000000000000000000000"
FIXTURE

  expect_exit "a lock pinning a clean version passes" 0 \
    bash "$script" "$clean_lock" --index-dir "$index"
  expect_exit "a lock pinning a YANKED version fails" 1 \
    bash "$script" "$yanked_lock" --index-dir "$index"
  expect_exit "a version the index cannot answer is REFUSED, not passed" 2 \
    bash "$script" "$miss_lock" --index-dir "$index"
  expect_exit "a lock with no third-party packages is refused, not passed" 2 \
    bash "$script" "$empty_lock" --index-dir "$index"
  expect_exit "a missing Cargo.lock is refused, not passed" 2 \
    bash "$script" "$self_test_root/nope" --index-dir "$index"
  expect_exit "an --index-dir that does not exist is refused, not passed" 2 \
    bash "$script" "$clean_lock" --index-dir "$self_test_root/no-index"

  # The layout branches: `abc` (3 chars, `3/a/abc`) and `zz` (2 chars, `2/zz`)
  # both live at different cache paths, and both must actually be FOUND. A guard
  # that only handled the >=4-char form would refuse these — loudly, which is the
  # point of pinning them.
  expect_exit "a 3-char name's cache path is found and judged" 1 \
    bash "$script" "$three_lock" --index-dir "$index"
  expect_exit "a 2-char name's cache path is found and judged clean" 0 \
    bash "$script" "$two_lock" --index-dir "$index"

  # THE TRAP THIS GUARD EXISTS FOR, stated as a case. `serde`-shaped history: a
  # crate with a yanked version AND a clean one, where a whole-file substring
  # match cannot attribute the flag. The clean lock must pass DESPITE the crate
  # having a yanked version in the same blob.
  expect_exit "a crate with a yanked version in its history is not condemned for the clean pin" 0 \
    bash "$script" "$clean_lock" --index-dir "$index"

  # THE REPLACED-REGISTRY CASE. A CI runner may point cargo at a pull-through
  # mirror that REPLACES crates.io, and cargo then writes that index's cache under
  # its OWN url hash — not `index.crates.io-<hash>`. The guard's discovery used to
  # glob the crates.io name only, so `cargo fetch` exited 0 and populated a
  # directory the guard could not see, and the live check then refused a lock that
  # was perfectly answerable. Observed on both repos before this case existed.
  #
  # It plants a `CARGO_HOME` in the shape a replaced registry produces — a
  # directory whose name is NOT the crates.io one — and asserts the guard FINDS it.
  # `--index-dir` cannot express this: that flag replaces the discovery, which is
  # exactly the path under test.
  local mirror_home="$self_test_root/mirror-home"
  # Two things this fixture gets wrong easily, both of which cost a run to find:
  #
  #   1. The sparse layout is `<n[:2]>/<n[2:4]>/<FULL NAME>` — `somecrate` lands at
  #      `so/me/somecrate`, NOT `so/me/crate`. The first two path segments are a
  #      truncation; the FILENAME is the whole name. Verified against the helper's
  #      own output and against this box's real cache (`…/.cache/se/rd/serde`).
  #   2. The `.cargo` level. `index_cache_roots` resolves `${CARGO_HOME:-$HOME/.cargo}`,
  #      so planting at `$HOME/registry/…` is one level short and the guard reports
  #      "no cache found" — a failure that looks like a discovery bug and is a
  #      fixture bug.
  #
  # Written out rather than computed here because the fixture must not share code
  # with the parser it exercises.
  local mirror_blob="$mirror_home/.cargo/registry/index/cache.avrea.com-deadbeefdeadbeef/.cache/so/me/somecrate"
  mkdir -p "$(dirname "$mirror_blob")"
  printf '\0\0etag: "fixture"\0' >"$mirror_blob"
  printf '{"name":"somecrate","vers":"1.0.0","deps":[],"cksum":"0000000000000000000000000000000000000000000000000000000000000000","features":{},"yanked":false,"pubtime":"2020-01-01T00:00:00Z"}\0' \
    >>"$mirror_blob"
  # `somecrate 1.0.0` is clean in the fixture index, so a guard that DISCOVERS this
  # root exits 0; one that cannot see it exits 2 (unanswered). The two are
  # distinguishable, which is what makes this a real case rather than a smoke test.
  expect_exit "a replaced registry's cache directory is DISCOVERED, not missed" 0 \
    env -u CARGO_HOME HOME="$mirror_home" bash "$script" "$clean_lock"

  # THE COLD-REGISTRY CASE, stated as a case, and it is the one that reddened `main`.
  #
  # Every case above passes `--index-dir`, so `index_override` is set and the
  # `[[ -z "$roots_text" ]]` refusal below is never reached by ANY of them. This
  # case reaches it: no `--index-dir`, and a `CARGO_HOME` with no sparse index
  # cache in it.
  #
  # It pins the DOCUMENTED contract — exit 2 AND a message saying why — not just
  # the code. A bare exit is the defect this caught: `index_cache_roots`'s last
  # command is `[[ -d "$d" ]] && printf …`, which returns 1 when nothing matches,
  # and `roots_text="$(index_cache_roots)"` is a TOP-LEVEL assignment under
  # `set -e`, so the shell killed the script at that line and the refusal's own
  # message never printed. Exit 1 (meaning "a yanked version IS locked") with an
  # EMPTY stderr is the worst available answer to "why did this fail", and it is
  # what CI reported for six consecutive cases.
  #
  # `expect_output` rather than `expect_exit` because the exit code alone is
  # satisfiable by the bug: 1 != 2 would catch the code, but only the message
  # proves the refusal path RAN rather than something else happening to exit 2.
  expect_output "a cold CARGO_HOME is REFUSED with exit 2 and a reason, not a silent exit 1" 2 \
    "sparse index cache" \
    env -u CARGO_HOME HOME="$self_test_root/cold-home" bash "$script" "$clean_lock"

  # THE COLLISION CASE, stated as a case. A member named after a registry crate it
  # also depends on must NOT stop the registry entry from being checked. Before the
  # `source`-keyed rewrite this exited 2 ("no third-party packages") — a lock that
  # was perfectly checkable, refused forever, for a name collision.
  expect_exit "a member whose name collides with a registry crate is still checked" 1 \
    bash "$script" "$collide" --index-dir "$index"

  if ((self_test_failures > 0)); then
    printf '\nself-test: %s case(s) FAILED — the lock-yank guard cannot be trusted to fail\n' "$self_test_failures" >&2
    return 1
  fi
  printf '\nself-test: all cases behaved (the guard has teeth)\n'
  return 0
}

if [[ "$self_test" == true ]]; then
  run_self_test
  exit $?
fi

roots_text="$(index_cache_roots)"
if [[ -n "$index_override" ]]; then
  # An explicit `--index-dir` replaces the discovery, it does not add to it: a
  # fixture run must not be able to fall back to the REAL cache and answer from
  # it, which would make the fixture cases pass for the wrong reason.
  if [[ ! -d "$index_override" ]]; then
    die "index dir does not exist: $index_override" 2
  fi
  roots_text="$index_override"
fi
if [[ -z "$roots_text" ]]; then
  die "no cargo sparse index cache found under \${CARGO_HOME:-~/.cargo}/registry/index — refusing to report a yank status this cannot read. Run \`cargo fetch\` (or set CARGO_HOME) so the index is local." 2
fi

yanked_found=0
unanswered=0
checked=0

while read -r name version; do
  [[ -n "$name" ]] || continue
  checked=$((checked + 1))

  flag=""
  file=""
  while IFS= read -r root; do
    [[ -n "$root" ]] || continue
    cand="$(cache_file_for "$root" "$name" || true)"
    if [[ -n "$cand" ]]; then
      file="$cand"
      break
    fi
  done <<<"$roots_text"

  if [[ -n "$file" ]]; then
    flag="$(read_yanked_flag "$file" "$name" "$version" || true)"
  fi

  case "$flag" in
    true)
      printf 'yanked: %s %s\n' "$name" "$version"
      yanked_found=$((yanked_found + 1))
      ;;
    false)
      $verbose && printf 'ok      %s %s\n' "$name" "$version"
      ;;
    *)
      printf 'unanswered: %s %s (no index-cache record for this version)\n' "$name" "$version" >&2
      unanswered=$((unanswered + 1))
      ;;
  esac
done < <(locked_packages)

if ((checked == 0)); then
  die "the lock yielded no third-party packages to check — refusing to call that clean" 2
fi

if ((unanswered > 0)); then
  printf '\n' >&2
  die "$unanswered of $checked locked package(s) could not be answered from the cargo index cache; refusing to certify them. Run \`cargo fetch\` to populate the index, then re-run." 2
fi

if ((yanked_found > 0)); then
  printf '\n' >&2
  die "$yanked_found yanked version(s) in Cargo.lock. Fix with: cargo update --package <name> (see this repo's 64355eb for the shape of the commit)" 1
fi

printf 'lock is clean: %s third-party package(s) checked against the cargo index cache, none yanked\n' "$checked"
exit 0