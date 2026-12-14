#!/usr/bin/env bash
#
# Fail if any binary in `src-tauri/src/bin/` would be shipped in a release bundle.
#
# WHY THIS NEEDS A GUARD AT ALL, AND WHY IT IS NOT "CHECK THE BUNDLE".
# `tauri build` bundles EVERY Cargo bin target of the app package. `rust.rs`'s
# `get_binaries` reads the manifest's `[[bin]]` list AND then scans `src/bin/`,
# adding anything it finds there; the macOS bundler copies every returned entry
# into `Contents/MacOS`, the deb into `/usr/bin`, the NSIS installer likewise.
# So a test double that lives in `src/bin/` and is not explicitly gated is
# installed into every user's PATH. This is not hypothetical: on v0.16.0
# `dpkg-deb -c Fulcrum_0.16.0_amd64.deb` listed `usr/bin/fake_mcp_stdio` and
# `usr/bin/fake_worker` beside `usr/bin/archimedes`.
#
# The gate is `required-features = ["test-doubles"]` on an EXPLICIT `[[bin]]`
# entry, and the explicit entry is the part that is easy to lose. `get_binaries`
# re-adds a scanned `src/bin/` file UNLESS its name also lands in `disabled_bins`,
# and `disabled_bins` is populated ONLY while iterating the manifest's `[[bin]]`
# list (`matches_src_bin`). A file in `src/bin/` with no `[[bin]]` block is
# auto-discovered and therefore ALWAYS bundled, whatever features it looks like
# it needs. That is the regression this script refuses: someone adds a third
# fixture, sees two gated examples above it, and forgets that the gating lives in
# the manifest and not in the file.
#
# WHY A MANIFEST CHECK AND NOT A BUNDLE CHECK. Asking the real question — "did a
# fixture get into the artifact?" — means running `tauri build`, which is a
# multi-minute full-profile compile and cannot live in the fast `Shell scripts`
# job. The manifest check is the same invariant read one step earlier: the
# bundler's binary list is derived from this manifest, so a manifest that gates
# every `src/bin/` file cannot produce a bundle containing one. The proof of that
# derivation is in the header of `src-tauri/Cargo.toml`, and the `--self-test`
# fixtures below exercise the reader, not the bundler.
#
# THE ONE HONEST LIMIT. This reads the manifest, so it certifies the DECLARATION,
# not the bundle. If a future Tauri changes how `get_binaries` works, this stays
# green while the bundle regresses. The belt-and-braces counterpart is the
# "Assert no test double is in the bundle" step in release.yml's build job, which
# inspects the artifacts already on disk — and which is itself partial: it opens
# the `.deb` and walks the macOS `.app`, but cannot open the `.exe` or the `.rpm`
# without `7z`/`rpm2cpio`. So the two checks cover different gaps and neither is
# a substitute for the other: this one is platform-independent and reads the
# declaration, that one is platform-limited and reads the bytes. A loose-file
# `find` alone would have been worse than either, because on Linux and Windows the
# binaries live INSIDE the installer and such a find certifies a broken build.
#
# Usage: check-bundle-fixtures.sh [repo-root] [--self-test]
#   repo-root    the checkout to read (default: .)
#   --self-test  plant fixtures under a throwaway root and prove THIS guard —
#                re-invoked, never a second implementation — can still fail

set -euo pipefail

usage() { echo "usage: $(basename "$0") [repo-root] [--self-test]" >&2; }

root="."
self_test=0
for arg in "$@"; do
  case "$arg" in
    --self-test) self_test=1 ;;
    -h | --help) usage; exit 0 ;;
    -*) usage; printf 'error: unknown flag %s\n' "$arg" >&2; exit 2 ;;
    *) root="$arg" ;;
  esac
done

manifest="$root/src-tauri/Cargo.toml"
bin_dir="$root/src-tauri/src/bin"

# A missing manifest is NOT a clean run. `cargo metadata` would also fail, but a
# guard that reports "0 ungated binaries" because it found nothing to read is the
# permanently-green instrument this repo records repeatedly, so the premise is
# asserted before the verdict is computed.
if [[ ! -f "$manifest" ]]; then
  printf 'error: %s not found — cannot decide what the bundler will ship (exit 2, not 0: a failed search is not an empty one)\n' "$manifest" >&2
  exit 2
fi

# The fixture vocabulary: the feature name the gate must carry, and the names
# known to be test doubles today. The vocabulary is a floor, not a ceiling — the
# real rule below is "EVERY src/bin/ file must be gated", so a new fixture is
# caught by the general rule and this list only adds a named, clearer message.
GATE_FEATURE="test-doubles"

# --- the scan -----------------------------------------------------------------
#
# Every .rs file in src/bin/ is a candidate bin target (cargo auto-discovers
# them; the subdirectory form `src/bin/foo/main.rs` is also cargo-legal and is
# handled by taking the stem of the file or of its parent directory).
declare -a bin_names=()
if [[ -d "$bin_dir" ]]; then
  while IFS= read -r name; do
    [[ -n "$name" ]] && bin_names+=("$name")
  done < <(
    {
      find "$bin_dir" -maxdepth 1 -type f -name '*.rs' -printf '%f\n' 2>/dev/null | sed 's/\.rs$//'
      find "$bin_dir" -mindepth 2 -maxdepth 2 -type f -name 'main.rs' -printf '%h\n' 2>/dev/null | xargs -r -n1 basename
    } | LC_ALL=C sort -u
  )
fi

# The gate, read from the manifest. `awk` on the raw text rather than
# `cargo metadata`: the metadata JSON spells the key `required-features` and its
# ABSENCE is indistinguishable from an empty list in some cargo versions, and
# more importantly the metadata reader needs a working toolchain and a resolvable
# lockfile, which a fast CI guard should not depend on. The parse below is
# deliberately dumb — a `[[bin]]` block is from its own header to the next table
# header — because a clever parser is a parser that can silently match nothing.
gated_block_for() {
  awk -v want="$1" '
    function flush() { if (inblock && has_want) print buf }
    /^\[\[bin\]\][[:space:]]*$/ {
      # A `[[bin]]` header ALSO matches the /^\[/ table rule below, so the
      # previous block must be flushed HERE too. Without this line only the LAST
      # [[bin]] block in the manifest is ever returned and every earlier one
      # reads as "no declaration": measured with two gated bins declared, the
      # un-flushed version called the first one a shipping bug and the second
      # one fine, i.e. it was wrong about a correct manifest.
      flush()
      inblock = 1; buf = ""; has_want = 0
      next
    }
    /^\[/ {
      flush()
      inblock = 0; buf = ""; has_want = 0
      next
    }
    inblock {
      buf = buf "\n" $0
      if ($0 ~ /^[[:space:]]*name[[:space:]]*=[[:space:]]*"/ && index($0, "\"" want "\"") > 0) has_want = 1
    }
    END { flush() }
  ' "$manifest"
}

failures=0
declare -a ungated=()

# The main app binary must NOT be gated, and that is worth pinning: if someone
# puts `required-features` on the app itself, `tauri build` silently stops
# producing a bundle for it and the failure surfaces as a missing asset, not as
# a build error. `default-run` names the app bin.
#
# COMPUTED BEFORE THE SCAN BELOW, because the scan needs it: the main binary must
# be skipped there, and reading it after the loop made the first version skip
# nothing (the variable was still empty at loop time under `set -u`-adjacent
# ordering), so a project whose app bin lives in src/bin/ was told to gate the
# one binary that must ship.
#
# The quoting is done in awk, not in a nested sed inside a command substitution:
# a `"` inside `$( … )` is what made the first version of this line a bash syntax
# error (`unexpected token ( while looking for matching )`) at PARSE time, which
# means the guard exited 2 on every tree including a clean one. `default-run = "x"`
# → take what is between the first pair of double quotes after the `=`.
main_bin=""
while IFS= read -r line; do
  main_bin="$(awk -v l="$line" 'BEGIN {
    i = index(l, "="); if (i == 0) exit
    rest = substr(l, i + 1)
    q1 = index(rest, "\""); if (q1 == 0) exit
    rest2 = substr(rest, q1 + 1)
    q2 = index(rest2, "\""); if (q2 == 0) exit
    printf "%s", substr(rest2, 1, q2 - 1)
  }')"
  [[ -n "$main_bin" ]] && break
done < <(grep -E '^[[:space:]]*default-run[[:space:]]*=' "$manifest")


# The MAIN app binary is excluded from this scan: it must SHIP, so requiring it
# to be gated would contradict the check below, which refuses a gated main binary.
# Today the app bin is `src/main.rs` and never appears here, but a project that
# moved it into `src/bin/` would otherwise be told to gate the thing that must
# ship — and gating it is precisely the failure the other check exists to catch.
for name in ${bin_names[@]+"${bin_names[@]}"}; do
  if [[ -n "$main_bin" && "$name" == "$main_bin" ]]; then
    continue
  fi
  block="$(gated_block_for "$name")"
  if [[ -z "$block" ]]; then
    ungated+=("$name (no [[bin]] declaration in src-tauri/Cargo.toml — cargo auto-discovers it and tauri bundles it unconditionally)")
    continue
  fi
  if ! printf '%s' "$block" | grep -qE "required-features[[:space:]]*=[[:space:]]*\[[^]]*\"$GATE_FEATURE\""; then
    ungated+=("$name (declared, but without required-features = [\"$GATE_FEATURE\"])")
  fi
done

if [[ -n "$main_bin" ]]; then
  main_block="$(gated_block_for "$main_bin")"
  if [[ -n "$main_block" ]] && printf '%s' "$main_block" | grep -q "required-features"; then
    printf 'error: the app binary %s carries required-features — `tauri build` would skip the MAIN bundle\n' "$main_bin" >&2
    failures=$((failures + 1))
  fi
fi

# Vacuity floor. The tree has held test doubles in src/bin/ since the worker
# protocol landed, and an empty scan is therefore not a healthy reading: it means
# the directory moved, was renamed, or the find lost its pattern. A guard that
# prints "0 ungated" on an empty scan is the permanently-green instrument.
if (( ${#bin_names[@]} == 0 )); then
  printf 'error: no bin targets found under %s — the scan read nothing, so "all gated" would be vacuous (did src/bin move?)\n' "$bin_dir" >&2
  exit 2
fi

# `failures` is read here, and it was NOT read before: the main-binary check below
# increments it, so with only that check firing the guard printed `error:` on
# stderr and exited 0. A guard that reports a refusal it then ignores is the
# permanently-green instrument this repo keeps recording, and the --self-test
# case "gating the main app binary is refused" is what caught it.
if (( failures > 0 )); then
  exit 1
fi

if (( ${#ungated[@]} > 0 )); then
  printf 'error: %s bin target(s) would be shipped in every release bundle:\n' "${#ungated[@]}" >&2
  for entry in "${ungated[@]}"; do
    printf '  - %s\n' "$entry" >&2
  done
  printf '\nfix: add a [[bin]] block for each to src-tauri/Cargo.toml with\n       required-features = ["%s"]\n' "$GATE_FEATURE" >&2
  printf 'see the header of src-tauri/Cargo.toml for why the explicit block is required.\n' >&2
  exit 1
fi

printf 'all %s bin target(s) under src/bin/ are gated behind required-features = ["%s"]: %s\n' \
  "${#bin_names[@]}" "$GATE_FEATURE" "$(printf '%s ' ${bin_names[@]+"${bin_names[@]}"})"

# --- --self-test: the premise mode --------------------------------------------
#
# Plants fixtures under a throwaway root and re-invokes THIS script on them. The
# teeth, in order: an undeclared bin must be refused (the real regression), a
# declared-but-ungated bin must be refused, a gated set must pass, an empty scan
# must exit 2 rather than 0, and a missing manifest must exit 2.
if (( self_test )); then
  st_root="$(mktemp -d)"
  trap 'rm -rf "$st_root"' EXIT
  st_fail=0
  st_run() {
    local what="$1" want_status="$2"
    shift 2
    local got out
    got=0
    out="$("$0" "$@" 2>&1)" || got=$?
    if [[ "$got" == "$want_status" ]]; then
      printf 'ok   %s\n' "$what"
    else
      printf 'FAIL %s (wanted exit %s, got %s)\n%s\n' "$what" "$want_status" "$got" "$out"
      st_fail=1
    fi
  }
  st_manifest() {
    mkdir -p "$(dirname "$st_root/$1/src-tauri/Cargo.toml")"
    cat > "$st_root/$1/src-tauri/Cargo.toml"
  }
  st_bin() { mkdir -p "$st_root/$1/src-tauri/src/bin"; printf 'fn main() {}\n' > "$st_root/$1/src-tauri/src/bin/$2.rs"; }

  # 1. THE REAL REGRESSION: a fixture in src/bin/ with no [[bin]] block.
  st_manifest undeclared <<'TOML'
[package]
name = "app"
default-run = "app"
TOML
  st_bin undeclared app; st_bin undeclared fake_newcomer
  st_run "an auto-discovered bin with no [[bin]] block is refused" 1 "$st_root/undeclared"

  # 2. Declared but the gate is missing.
  st_manifest ungated <<'TOML'
[package]
name = "app"
default-run = "app"

[[bin]]
name = "fake_newcomer"
path = "src/bin/fake_newcomer.rs"
TOML
  st_bin ungated app; st_bin ungated fake_newcomer
  st_run "a declared bin without required-features is refused" 1 "$st_root/ungated"

  # 3. The gate present but naming a DIFFERENT feature does not count.
  st_manifest wrongfeature <<'TOML'
[package]
name = "app"
default-run = "app"

[[bin]]
name = "fake_newcomer"
path = "src/bin/fake_newcomer.rs"
required-features = ["something-else"]
TOML
  st_bin wrongfeature app; st_bin wrongfeature fake_newcomer
  st_run "required-features naming another feature is refused" 1 "$st_root/wrongfeature"

  # 4. The correct shape passes.
  st_manifest gated <<'TOML'
[package]
name = "app"
default-run = "app"

[[bin]]
name = "fake_newcomer"
path = "src/bin/fake_newcomer.rs"
required-features = ["test-doubles"]
TOML
  st_bin gated app; st_bin gated fake_newcomer
  st_run "a gated bin passes" 0 "$st_root/gated"

  # 5. Gating the MAIN binary is refused (it would drop the app from the bundle).
  st_manifest gatedmain <<'TOML'
[package]
name = "app"
default-run = "app"

[[bin]]
name = "app"
path = "src/main.rs"
required-features = ["test-doubles"]
TOML
  st_bin gatedmain app
  st_run "gating the main app binary is refused" 1 "$st_root/gatedmain"

  # 6. Empty scan is exit 2, not a green "all gated".
  mkdir -p "$st_root/emptybin/src-tauri/src/bin"
  printf '[package]\nname = "app"\n' > "$st_root/emptybin/src-tauri/Cargo.toml"
  st_run "an empty src/bin/ is exit 2, not a vacuous pass" 2 "$st_root/emptybin"

  # 7. A missing manifest is exit 2.
  mkdir -p "$st_root/nomanifest"
  st_run "a missing Cargo.toml is exit 2, not 0" 2 "$st_root/nomanifest"

  if (( st_fail )); then
    printf '\nself-test failed\n' >&2
    exit 1
  fi
  printf 'self-test: all checks passed\n'
fi
