#!/usr/bin/env bash
#
# install.sh — one command for a Linux user to install Fulcrum.
#
#   curl -fsSL https://raw.githubusercontent.com/archimedes-codes/fulcrum/main/scripts/install.sh | bash
#
# WHY THIS EXISTS, and why it is NOT a copy of archimedes' installer: the two
# apps publish DIFFERENT sets of assets, and the difference decides what this
# script can honestly do.
#
#   | detected            | what it does                          | root   | why            |
#   |---------------------|---------------------------------------|--------|----------------|
#   | deb (apt-get)       | `apt-get install ./x.deb`             | sudo   | deps resolve   |
#   | neither             | the AppImage into ~/.local/bin        | none   | no root needed |
#   | rpm (dnf/rpm)       | verify the pkg + key, then dnf + import | one sudo | see below   |
#   | macOS               | REFUSES — nothing is published        | —      | see below      |
#
# THE RPM BRANCH VERIFIES BEFORE IT INSTALLS, and the reason is a measured gap
# rather than a precaution. Fulcrum's published rpms carried a minisign `.sig`
# over the DOWNLOAD (which `tauri-plugin-updater` verifies) but **no OpenPGP
# signature over the package header**. MEASURED against the published v0.2.1
# asset, with the same query run on both apps' rpms:
#
#   fulcrum v0.2.1:   Header OpenPGP signature: NOTFOUND
#   archimedes:       Header OpenPGP V4 RSA/SHA256 signature, key ID 42bc78dd4db3549a
#
# That is survivable at INSTALL time and fatal at UPDATE time. Fedora 45 sets
# `%_pkgverify_level all` (verified on this host: `rpm --eval '%_pkgverify_level'`
# → `all`), so `rpm -U` refuses a package whose key it does not trust — and
# `rpm -U` is exactly what the updater runs (`tauri-plugin-updater` 2.14,
# `src/updater.rs`, `install_rpm` → `pkexec rpm -U`). An unsigned rpm installs
# perfectly and then fails every in-app update with no reason attached.
#
# The signing gap is now closed on the workflow side — `release.yml` sets
# `TAURI_SIGNING_RPM_KEY`, `tauri-bundler` signs the header with it, and
# `keys/fulcrum-rpm-key.asc` is committed — but an EMPTY secret sends the bundler
# down its `else` arm and produces an unsigned package anyway, and every release
# cut before this change is unsigned. So this branch does not assume: it
# downloads the rpm and the release key, validates the key's fingerprint, and
# verifies the package against that key in a fresh isolated keyring before
# installing — and refuses with the AppImage as the next step if verification
# cannot establish trust. `FULCRUM_FORCE=appimage` takes that next step
# directly; `FULCRUM_FORCE=rpm` bypasses package verification only (key
# validation still runs) and says what it costs.
#
# macOS refuses for a simpler reason: the bundle targets DO include `dmg`, but
# the macOS build step is gated on five Apple signing secrets and skips entirely
# when they are absent, so no `.dmg` has ever been published (v0.2.1 has four
# assets and none is a dmg). A script that offered to install a file that does
# not exist would fail at the download, after the user had read the plan.
#
# ⚠️ THIS SCRIPT IS NOT PIPED BLINDLY INTO A ROOT SHELL. It never runs
# `sudo sh -c "$(curl …)"`. Root is requested exactly once, for a named command,
# after the download; and `--dry-run` prints the plan without touching the
# system. A script you cannot read before it runs cannot be trusted with root.
#
# Verify the plan without installing anything:
#
#   curl -fsSL …/scripts/install.sh | bash -s -- --dry-run
#
# `--self-test` runs the platform matrix offline (no network, no sudo) — every
# stub is on a PATH that contains nothing from the host, so no case can reach a
# real package manager. `scripts/install.test.sh` wraps it and adds the two
# assertions the premise mode cannot make about itself.
set -euo pipefail

REPO="archimedes-codes/fulcrum"
VERSION="${FULCRUM_VERSION:-latest}"
BASE="https://github.com/$REPO/releases/download/$VERSION"
KEY_URL="https://raw.githubusercontent.com/$REPO/main/keys/fulcrum-rpm-key.asc"

# The fingerprint the committed key MUST have. Hard-coded on purpose: reading the
# expected value from the same place as the key would make the check tautological.
# It appears in THREE places and a rotation has to move all three —
# `keys/fulcrum-rpm-key.asc` (the file), this constant, and the two documents
# (`README.md`, `docs/agents/releasing.md`). Missing one makes every installer run
# refuse with "the downloaded key is NOT the release key": loud and correct, but
# wrong, and `docs/agents/releasing.md` carries the check.
EXPECTED_KEY_FP="6FD50559C91CE60F3EF724E2C0201B3ADBC3BF4C"

say()  { printf '%s\n' "$*"; }
run()  { if ((DRY_RUN)); then say "  [dry-run] $*"; else "$@"; fi; }
die()  { printf 'install: %s\n' "$*" >&2; exit 1; }

DRY_RUN=0
[[ "${1:-}" == "--dry-run" ]] && DRY_RUN=1

# The escape hatches for an rpm host whose release cannot be verified. `appimage`
# is the supported one — no signature gate, no root, updates in place. `rpm`
# bypasses package verification ONLY (key download and fingerprint validation
# still run) and prints what it costs, because "my host is broken and I know it"
# is a real position and refusing to serve it teaches nobody anything.
FORCE="${FULCRUM_FORCE:-}"

# ─────────────────────────────────────────────────────────────────────────────
# RESOLVE "latest" TO A REAL VERSION, because the asset NAMES contain one.
#
# `releases/latest/download/Fulcrum-latest-1.x86_64.rpm` is not a URL that
# exists. So `latest` cannot be passed through to the filename; it has to be
# resolved first, and that costs one request — which is why `--dry-run` WITHOUT
# a pinned version still touches the network. Pin `FULCRUM_VERSION=vX.Y.Z` to
# dry-run fully offline; `scripts/install.test.sh` asserts exactly that.
#
# `tolower($0)` rather than IGNORECASE: mawk (Debian/Ubuntu's default awk) has no
# IGNORECASE. Lowercasing the whole line is portable across both awks.
# ─────────────────────────────────────────────────────────────────────────────
if [[ "$VERSION" == "latest" ]]; then
  RESOLVED="$(curl -fsSI https://github.com/$REPO/releases/latest 2>/dev/null \
    | tr -d '\r' | tr 'A-Z' 'a-z' | awk '/^location:/{n=split($2,a,"/"); print a[n]}' || true)"
  [[ -n "$RESOLVED" ]] || die "could not resolve the latest release — set FULCRUM_VERSION=vX.Y.Z explicitly"
  VERSION="$RESOLVED"
  BASE="https://github.com/$REPO/releases/download/$VERSION"
fi
# The asset filenames carry the version WITHOUT the leading `v`.
VER="${VERSION#v}"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# ─────────────────────────────────────────────────────────────────────────────
# WHAT ARE WE, AND WHAT DO WE HAVE?
#
# Detection is by ARCH and by PACKAGE MANAGER, not by distro name: a distro check
# is the wrong instrument, because the manager is what actually decides the
# command.
# ─────────────────────────────────────────────────────────────────────────────
ARCH="$(uname -m)"
OS="$(uname -s)"

if [[ "$OS" == "Darwin" ]]; then
  PLATFORM="macos"
elif [[ "$OS" == "Linux" ]]; then
  if command -v apt-get >/dev/null 2>&1; then PLATFORM="deb"
  elif command -v dnf >/dev/null 2>&1 || command -v rpm >/dev/null 2>&1; then PLATFORM="rpm"
  else PLATFORM="appimage"
  fi
else
  die "unsupported platform '$OS' — install manually from https://github.com/$REPO/releases"
fi

# The asset names carry the arch, and they are NOT symmetric: the deb and the
# AppImage are both `amd64`, so one arch string maps to one token here — but that
# is a fact about what is PUBLISHED, not a rule, and spelling it out means the
# day an arm64 build appears the mapping changes in one visible place.
#
# ⚠ THE TWO REFUSAL PLATFORMS ARE DISPATCHED **AFTER** THE FUNCTION DEFINITIONS
# BELOW, not here, and both facts are load-bearing:
#
#   * Order within the file. Bash defines a function when it EXECUTES the
#     `name() {…}` line, so a call placed above the definition is
#     `refuse_rpm: command not found`. MEASURED: that is what the first run of
#     this script printed.
#   * Order relative to the arch `case`. An rpm host on x86_64 matches no arm of
#     a case that lists only `deb` and `appimage`, so it would fall to the `*)`
#     arm and die with "no rpm build for x86_64" — a message about an ARCH when
#     the real reason is that the rpm is unsigned. MEASURED on this host (an rpm
#     host): wrong twice over, because it hides the AppImage next step AND it
#     would keep blaming the arch forever, including the day the rpm gets signed.
#
# So the dispatch sits just before the final `case`, where both functions exist
# and the arch mapping has already run for the platforms that need it.
case "$PLATFORM:$ARCH" in
  deb:x86_64)         ASSET_ARCH="amd64" ;;
  # ⚠ `appimage:x86_64` and not `appimage:*`. The AppImage this project publishes
  # is amd64 ONLY, and a wildcard would hand an aarch64 user an x86_64 binary that
  # exec_format refuses to run — a failure at launch, far from the install that
  # caused it. Refusing here names the real problem at the real moment.
  # MEASURED: the first version of this arm was `appimage:*)`, and the self-test's
  # aarch64 case passed the exit code while downloading an amd64 binary for an
  # aarch64 host — the exit code was right and the behaviour was wrong, which is
  # exactly why the case asserts the refusal message and not just the status.
  appimage:x86_64)    ASSET_ARCH="amd64" ;;
  macos:*)            ASSET_ARCH="universal" ;;
  # ⚠ THE COLON IS REQUIRED HERE. `rpm)` on its own would match the string
  # `rpm:x86_64` too, because bash's `case` patterns are unanchored globs — so a
  # bare `rpm)` arm silently swallows every rpm host. MEASURED: the arm was first
  # written `rpm)` and the host still died with "no rpm build for x86_64", because
  # the arm never matched at all. `rpm:x86_64)` matches the platform AND the arch,
  # so an aarch64 rpm host falls to the `*)` refusal instead of being handed an
  # x86_64 package.
  rpm:x86_64)         ASSET_ARCH="x86_64" ;;
  *) die "no $PLATFORM build for $ARCH — install manually from https://github.com/$REPO/releases" ;;
esac

say "Detected: $OS/$ARCH → $PLATFORM"

# ─────────────────────────────────────────────────────────────────────────────
fetch() { # fetch <asset-name> — echoes the local path on stdout
  local name="$1" dest="$TMP/$1"
  # ⚠ The progress line goes to STDERR. This function's stdout IS its return
  # value (`pkg="$(fetch …)"`), so a `say` here would be captured INTO the
  # filename — the bug archimedes' version hit, where the dry-run printed
  # `dnf install 'Downloading Fulcrum-latest…'` and would have failed after the
  # password prompt.
  printf 'Downloading %s …\n' "$name" >&2
  if ((DRY_RUN)); then printf '  [dry-run] curl -fsSL %s/%s\n' "$BASE" "$name" >&2; return 0; fi
  curl -fsSL --retry 3 --progress-bar -o "$dest" "$BASE/$name" ||
    die "could not download $name — is $VERSION released?"
  printf '%s\n' "$dest"
}

# ─────────────────────────────────────────────────────────────────────────────
# LINUX — deb: apt, and nothing else.
#
# No key step, because the .deb format carries no package signature by default:
# an `ar` archive of debian-binary + control.tar.gz + data.tar.gz, with no
# signature member. `dpkg -i` and `apt install ./x.deb` both have nothing to
# verify. `apt` rather than `dpkg -i` so dependencies resolve.
# ─────────────────────────────────────────────────────────────────────────────
install_deb() {
  local name="Fulcrum_${VER}_${ASSET_ARCH}.deb"
  local pkg; pkg="$(fetch "$name")"
  say "Installing (this needs your password) …"
  if ((DRY_RUN)); then say "  [dry-run] sudo apt-get install -y $name"
  else run sudo apt-get install -y "$pkg"; fi
  say ""
  say "Installed. No signing key is needed on this platform."
}

# ─────────────────────────────────────────────────────────────────────────────
# LINUX — AppImage: no root, ever.
# ─────────────────────────────────────────────────────────────────────────────
install_appimage() {
  local app; app="$(fetch "Fulcrum_${VER}_${ASSET_ARCH}.AppImage")"
  local bin="$HOME/.local/bin"
  run mkdir -p "$bin"
  run install -m 0755 "$app" "$bin/fulcrum"
  say ""
  say "Installed to $bin/fulcrum — no root needed."
  case ":$PATH:" in *":$bin:"*) ;; *) say "Note: $bin is not on your PATH." ;; esac
}

# ─────────────────────────────────────────────────────────────────────────────
# LINUX — rpm: verify the package against the release key in an isolated
# keyring, then install it under one sudo.
#
# The branch grew from a refusal because the signing gap closed: the release
# workflow now sets `TAURI_SIGNING_RPM_KEY`, `tauri-bundler` signs the rpm
# HEADER with it, and `keys/fulcrum-rpm-key.asc` is committed. What it does
# NOT do is assume the secret is set — an empty `TAURI_SIGNING_RPM_KEY` sends
# the bundler down its `else` arm and produces an UNSIGNED package, and every
# release cut before this change is unsigned too (v0.2.1 measured: an unsigned
# header).
#
# So the branch VERIFIES rather than asks: it downloads the package and the
# release key once each, validates the key's fingerprint against the hard-coded
# EXPECTED_KEY_FP, imports ONLY that key into a FRESH filesystem keyring under
# $TMP with isolated keyring/lock paths, and verifies exactly one package with
# nonverbose `rpmkeys -K` under an explicit signature policy. Success requires
# BOTH exit status 0 AND a positive nonverbose summary (`signatures ... OK`).
# The old `rpm -Kv` regex is gone: it accepted signature-shaped output
# regardless of NOKEY/BAD/wrong-key and a discarded exit status, and it never
# bound the signature to the validated key. The full measured compatibility
# gate (measured on RPM 4.20, 6.0 and 6.1; later major versions are accepted
# by the compatibility probe but have not been measured; the version-selected
# macro definitions) is recorded
# in docs/research/rpm-signature-verification-design.md.
#
# ORDER MATTERS: probe compatibility before downloading, download the package
# and key once each, validate the KEY before importing it, verify the
# PACKAGE before installing it. Both are trust decisions, and neither is
# served by reading the expected value from the same download that produced
# the thing being checked.
# ─────────────────────────────────────────────────────────────────────────────
# rpm_verify_ok <captured-output> — the ONE positive-proof predicate for a
# nonverbose `rpmkeys -K` summary. Requires a SINGLE summary line whose content
# after the last `: ` is whitespace-separated tokens that END with the exact
# token `OK`, CONTAIN the exact lowercase token `signatures`, and contain NO
# `NOT` token. Empty output, multiple summary lines, `OK` alone, `digests OK`
# (no signature class), `SIGNATURES NOT OK`, `digests signatures NOT OK`,
# contradictory lines, and unrecognized output all refuse. Exit status 0 is a
# SEPARATE condition checked by the caller — output alone never proves trust.
rpm_verify_ok() {
  local out="$1"
  [[ -n "$out" ]] || return 1
  # Exactly one line: no embedded newline.
  [[ "$out" != *$'\n'* ]] || return 1
  # Content after the last ": " must be the token list.
  local summary="${out##*: }"
  [[ "$summary" != "$out" ]] || return 1
  # Tokenize on whitespace with `read -r -a` — an unquoted array expansion
  # (`toks=($summary)`) is glob-prone: a token like `*` or `?` in the output
  # would expand against the caller's cwd before the token checks run.
  local -a toks=()
  read -r -a toks <<<"$summary"
  ((${#toks[@]} > 0)) || return 1
  [[ "${toks[-1]}" == "OK" ]] || return 1
  local t has_sig=0
  for t in "${toks[@]}"; do
    [[ "$t" == "NOT" ]] && return 1
    [[ "$t" == "signatures" ]] && has_sig=1
  done
  (( has_sig == 1 )) || return 1
  return 0
}

# rpm_verify_not_ok <captured-output> — the strict NEGATIVE-summary predicate.
# Requires a SINGLE line whose content after the last `: ` is whitespace tokens
# whose FINAL THREE tokens are exactly `SIGNATURES`, `NOT`, `OK`. The phrase
# must be the verdict, not embedded prose: `<pkg>: digests SIGNATURES NOT OK
# unexpected` has the right words but an unrecognizable verdict and is NOT a
# recognized negative summary. Multiple lines and output with no `: ` separator
# refuse. Used to reserve the unsigned/bad/wrong-key diagnostic for a
# RECOGNIZED negative verdict — empty, garbage, or contradictory output prints
# only the execution/no-recognizable-summary diagnostic instead.
rpm_verify_not_ok() {
  local out="$1"
  [[ -n "$out" ]] || return 1
  # Exactly one line: no embedded newline.
  [[ "$out" != *$'\n'* ]] || return 1
  # Content after the last ": " must be the token list.
  local summary="${out##*: }"
  [[ "$summary" != "$out" ]] || return 1
  local -a toks=()
  read -r -a toks <<<"$summary"
  (( ${#toks[@]} >= 3 )) || return 1
  # The final three tokens must be exactly SIGNATURES, NOT, OK — nothing may
  # follow them, and the uppercase spelling is RPM's negative verdict form.
  [[ "${toks[-3]}" == "SIGNATURES" ]] || return 1
  [[ "${toks[-2]}" == "NOT" ]] || return 1
  [[ "${toks[-1]}" == "OK" ]] || return 1
  return 0
}

install_rpm() {
  local name="Fulcrum-${VER}-1.${ASSET_ARCH}.rpm"
  local key="$TMP/fulcrum-rpm-key.asc"

  # ── Pinned dry-run is PLAN-ONLY, at the very start ─────────────────────────
  #
  # Before calling `fetch` or creating any path: print the planned operations
  # — then return successfully. NO curl, rpmkeys, GPG, keyring operation,
  # privileged command, or mutation runs. This replaces the old behavior where
  # dry-run still invoked `rpm -Kv` against an empty `$pkg` and printed a check
  # message without interpreting anything.
  #
  # The plan MUST MATCH THE REAL PATH. Under FULCRUM_FORCE=rpm the real path
  # skips the compatibility probes, the controlled keyring import, and the
  # controlled verification entirely (package verification is bypassed), so the
  # forced dry-run must NOT print them — printing a step the real run would
  # never perform is a false plan. It prints the package/key downloads, the
  # key fingerprint validation (which the forced path DOES run), the warned
  # package-verification bypass, and the final positional-args privileged
  # command. A normal dry-run retains every planned step.
  if (( DRY_RUN )); then
    say "  [dry-run] curl -fsSL $BASE/$name -o <package>"
    say "  [dry-run] curl -fsSL $KEY_URL -o <release key>"
    if [[ "$FORCE" == "rpm" ]]; then
      # Forced: the real path skips the compatibility probes, the controlled
      # keyring import, and the controlled verification. Print only what the
      # forced path actually does.
      say "  [dry-run] verify the key fingerprint is $EXPECTED_KEY_FP"
      say "  [dry-run] WARNING: FULCRUM_FORCE=rpm bypasses RPM package verification"
      say "  [dry-run] sudo sh -c 'rpmkeys --import \"\$1\" && dnf install -y \"\$2\"' sh <key> <package>"
    else
      # Normal: the full verify-then-install plan.
      say "  [dry-run] rpm -E '%{rpmversion}' and rpm -E '%{_keyring_lockpath}' (compatibility probes)"
      say "  [dry-run] rpmkeys --import <key> into a fresh isolated keyring under \$TMP"
      say "  [dry-run] rpmkeys -K <package> with isolated keyring and --define '_pkgverify_level signature'"
      say "  [dry-run] verify the key fingerprint is $EXPECTED_KEY_FP"
      say "  [dry-run] sudo sh -c 'rpmkeys --import \"\$1\" && dnf install -y \"\$2\"' sh <key> <package>"
    fi
    return 0
  fi

  # ── Compatibility probes BEFORE any download ───────────────────────────────
  #
  # A normal real install fails closed when verification is unavailable. Require
  # BOTH `rpm` and `rpmkeys` on PATH; if either is missing, refuse with a
  # verification/setup diagnostic (never set signed=yes because a tool is
  # missing). Under FULCRUM_FORCE=rpm these package-verification probes are
  # skipped along with the controlled import/verification — key download and
  # fingerprint validation still run.
  if [[ "$FORCE" != "rpm" ]]; then
    if ! command -v rpm >/dev/null 2>&1 || ! command -v rpmkeys >/dev/null 2>&1; then
      say ""
      say "This host cannot verify the package: 'rpm' and 'rpmkeys' are both"
      say "required for controlled signature verification, and one or both are"
      say "missing from PATH."
      say ""
      say "  Install the AppImage instead (no root, no key, updates in place):"
      say ""
      say "    curl -fsSL https://raw.githubusercontent.com/$REPO/main/scripts/install.sh | FULCRUM_FORCE=appimage bash"
      say ""
      exit 1
    fi

    # Probe the RPM version and the lock-path macro with EXPLICIT status
    # capture — never `|| true`. The version must parse as a dotted numeric
    # version with at least major.minor and zero or more additional .numeric
    # components (`^[0-9]+\.[0-9]+(\.[0-9]+)*$`): RPM releases record
    # four-component versions such as 4.19.1.1 and 4.16.1.3, so a shape that
    # stops at three components would refuse them as MALFORMED rather than
    # judging them on the measured policy. Only major/minor are compared
    # against the policy (major > 4, or major 4 with minor >= 20); the
    # additional components are accepted but do not influence the decision.
    # Malformed output and a nonzero probe exit are refused with the
    # malformed-probe diagnostic; a well-formed numeric version below 4.20 is
    # refused with the numeric-unsupported diagnostic — the two never share
    # a message. RPM 4.14 and earlier cannot isolate the filesystem keyring
    # (measured, see the design doc).
    local rpmver="" lockpath="" probe_rc=0
    rpmver="$(rpm -E '%{rpmversion}' 2>/dev/null)" || probe_rc=$?
    if (( probe_rc != 0 )) || [[ ! "$rpmver" =~ ^[0-9]+\.[0-9]+(\.[0-9]+)*$ ]]; then
      die "unsupported RPM version for controlled signature verification (probe returned '${rpmver:-none}', exit $probe_rc; expected a dotted numeric version like 4.20.1 or 6.1.0) — install the AppImage instead (FULCRUM_FORCE=appimage)"
    fi
    local maj="${rpmver%%.*}" rest min
    rest="${rpmver#*.}"
    min="${rest%%.*}"
    if (( maj < 4 )) || { (( maj == 4 )) && (( min < 20 )); }; then
      die "unsupported RPM version $rpmver for controlled signature verification (measured on RPM 4.20, 6.0 and 6.1; later major versions are accepted by the probe but not measured) — install the AppImage instead (FULCRUM_FORCE=appimage)"
    fi
    # The lock macro is defined only when the expansion does NOT contain the
    # literal `%{`. An undefined macro expands to the literal
    # `%{_keyring_lockpath}` and `rpm -E` still exits 0 — the expanded output,
    # not the status, is the deciding input. `rpmkeys --eval` is NOT used: on
    # RPM 6.1 it exits 1 with 'no arguments given' even when the macro is
    # defined.
    lockpath="$(rpm -E '%{_keyring_lockpath}' 2>/dev/null)" || probe_rc=$?
    if (( probe_rc != 0 )); then
      die "could not probe RPM compatibility (rpm -E '%{_keyring_lockpath}' exited $probe_rc) — install the AppImage instead (FULCRUM_FORCE=appimage)"
    fi

    # Version-selected controlled definitions, per the measured compatibility
    # gate in docs/research/rpm-signature-verification-design.md:
    #   RPM 6.1+  : _keyring, _keyringpath, _keyring_lockpath, _rpmlock_path
    #   RPM 4.20/6.0: _keyring, _keyringpath, _rpmlock_path (no _keyring_lockpath;
    #                 those versions do not define it)
    local -a ctrl_defs=(
      --define "_keyring fs"
      --define "_keyringpath $TMP/fulcrum-keyring"
      --define "_rpmlock_path $TMP/fulcrum-rpm.lock"
    )
    if [[ "$lockpath" != *'%{'* ]]; then
      ctrl_defs+=(--define "_keyring_lockpath $TMP/fulcrum-keyring.lock")
    fi

    # Fresh controlled paths under $TMP. The keyring directory is pre-created:
    # measured on RPM 4.20.1 the controlled import does NOT create a missing
    # keyring directory (it fails with 'No such file or directory'), while on
    # 6.x it creates it — a pre-existing empty directory is harmless on both.
    mkdir -p "$TMP/fulcrum-keyring"
  fi

  # ── Download the package and the key exactly once each ─────────────────────
  local pkg; pkg="$(fetch "$name")"

  # ONE key request, immediately before the fingerprint check. The previous
  # shape requested KEY_URL twice on every successful real install; consolidating
  # to one request is what makes "exactly one request" testable. A fetch failure
  # is NOT the fingerprint refusal — only a key that WAS downloaded and hashes to
  # something else is refused below.
  say "Fetching the release signing key …"
  curl -fsSL --retry 3 -o "$key" "$KEY_URL" ||
    die "could not download the release signing key from $KEY_URL"

  # VERIFY BEFORE TRUSTING. The key is public, so its authenticity comes from
  # the fingerprint matching EXPECTED_KEY_FP, a constant that did not come from
  # the same download. Explicit status capture, never `|| true`: under
  # `set -euo pipefail` a bare assignment aborts before any diagnostic runs, and
  # `local` masks the status. The awk program DRAINS the producer (an early
  # exit can turn a valid key into a false SIGPIPE refusal under pipefail) and
  # records the primary key's fingerprint AND counts primary keys.
  #
  # ⚠ SINGLE-LINE DELIMITER ENCODING: the awk emits ONE line,
  # `pub_count|fingerprint` (e.g. `1|6FD5…`), not two lines. The previous
  # two-line shape went through command substitution, which strips trailing
  # newlines — so a `pub` record with NO following `fpr` printed `1\n\n`, the
  # substitution collapsed it to `1`, and the split below read `pub_count=1`
  # with an empty fingerprint that then compared unequal to EXPECTED_KEY_FP
  # and fell through to the WRONG-fingerprint diagnostic instead of the
  # invalid-key one. The delimiter encoding cannot lose the empty second
  # field: `pub_count|fpr` always carries both fields, and the caller checks
  # the delimiter is present before splitting. The fpr is associated with the
  # PRIMARY key only: an `fpr` record that follows a `sub` record (a subkey
  # fingerprint) is ignored, because a primary key with no primary fpr has no
  # parsed identity — subkey material must never stand in for it.
  #
  # ⚠ EXPECTED-KEY BINDING: a key FILE can carry SEVERAL primary keys (a
  # combined keyring export), each with its own primary `pub` record and its
  # own `fpr` fingerprint, plus `sub` records with their own `fpr`s. The
  # installer imports the WHOLE key file with `rpmkeys --import`, so taking the
  # FIRST `fpr` fingerprint would validate only the first key while the import
  # carries every key in the file — a second, unvalidated primary key would be
  # trusted into the isolated keyring and the host keyring. The guard therefore
  # requires EXACTLY ONE primary key (`pub` record): subkey `fpr` records are
  # allowed (they belong to the one primary key), but a second `pub` record is
  # a refusal BEFORE any controlled import. The invalid-key diagnostic (no
  # parseable identity) and the wrong-fingerprint diagnostic (a parsed identity
  # that differs from EXPECTED_KEY_FP) stay distinct: a multi-primary key
  # file HAS a parseable identity, so it is refused as "not exactly one
  # primary key", never as invalid or wrong.
  local fp="" pub_count=0 gpg_rc=0 parsed=""
  parsed="$(gpg --show-keys --with-colons "$key" 2>/dev/null | awk -F: '
    /^pub/ { pubs++; primary=1; next }
    /^sub/ { primary=0; next }
    /^fpr/ { if (primary && !seen) { fp = $10; seen = 1 } }
    END {
      printf "%d|%s\n", pubs + 0, (seen ? fp : "")
    }
  ')" || gpg_rc=$?
  # The awk prints exactly one line: `pub_count|fingerprint`. Split on the
  # delimiter ONLY when it is present — a missing delimiter means the
  # producer did not emit the expected record (empty output, a truncated
  # line), which is the invalid-key class, never a wrong fingerprint.
  if [[ "$parsed" == *'|'* ]]; then
    pub_count="${parsed%%|*}"
    fp="${parsed#*|}"
  else
    pub_count=0
    fp=""
  fi
  if (( gpg_rc != 0 )) || [[ -z "$fp" ]] || [[ "$pub_count" == "0" ]]; then
    # INVALID KEY, not a wrong fingerprint: gpg failed, printed no primary
    # `fpr` record, printed no primary-key record, or the record carried no
    # delimiter — there is no parsed primary identity to compare.
    die "could not validate the downloaded release signing key (gpg exit $gpg_rc, parsed fingerprint: ${fp:-none})"
  fi
  if [[ "$pub_count" != "1" ]]; then
    # MULTIPLE PRIMARY KEYS: the key file parses fine and HAS a fingerprint,
    # but it carries more than one primary key, and `rpmkeys --import` would
    # import ALL of them. Refuse before any controlled import.
    die "the downloaded key file contains $pub_count primary keys; expected exactly one — refusing to import it"
  fi
  [[ "$fp" == "$EXPECTED_KEY_FP" ]] ||
    die "the downloaded key is NOT the release key (got $fp, want $EXPECTED_KEY_FP) — refusing to import it"
  say "Key fingerprint verified: $fp"

  # ── The warned force override: package verification ONLY ───────────────────
  #
  # FULCRUM_FORCE=rpm bypasses ONLY package verification. Key download, GPG
  # validation, and the EXPECTED_KEY_FP comparison above are MANDATORY and have
  # already run — this branch is reached only after they succeed. It skips the
  # compatibility probes, controlled keyring creation/import, and controlled
  # verification entirely, and goes directly to the single privileged
  # operation. It never claims package verification succeeded.
  if [[ "$FORCE" == "rpm" ]]; then
    say ""
    say "WARNING: FULCRUM_FORCE=rpm bypasses RPM package verification; package authenticity was not established and in-app updates may fail."
  else
    # ── Controlled keyring import (unprivileged) ─────────────────────────────
    # Import ONLY the fingerprint-validated release key into the fresh
    # filesystem keyring with the version-selected isolated definitions. A
    # missing executable or a nonzero import is the setup refusal. Status is
    # captured explicitly — never `|| true`.
    local import_rc=0
    rpmkeys "${ctrl_defs[@]}" --import "$key" >/dev/null 2>&1 || import_rc=$?
    if (( import_rc != 0 )); then
      say ""
      say "Could not set up controlled signature verification: the isolated"
      say "keyring import failed (rpmkeys exit $import_rc)."
      say ""
      say "  Install the AppImage instead (no root, no key, updates in place):"
      say ""
      say "    curl -fsSL https://raw.githubusercontent.com/$REPO/main/scripts/install.sh | FULCRUM_FORCE=appimage bash"
      say ""
      exit 1
    fi

    # ── Controlled verification of exactly one package ───────────────────────
    # Nonverbose `rpmkeys -K` with the same controlled definitions plus an
    # explicit signature policy, LC_ALL=C so RPM's summary tokens are not
    # localized. No --nosignature, --nodigest, --verbose, or disabling flags.
    # Capture status and output WITHOUT discarding the execution status.
    #
    # ⚠ DIAGNOSTIC PRECISION: the unsigned/bad/wrong-key wording is reserved
    # for a RECOGNIZED NEGATIVE summary — nonverbose output whose final tokens
    # are exactly `SIGNATURES NOT OK`. For empty output or unrecognized
    # output, print ONLY the execution/verification failure: claiming the
    # package is unsigned when rpmkeys could not even produce a summary is a
    # false negative. Useful stderr is preserved in the diagnostic (safely
    # quoted, never eval'd).
    local verify_rc=0 verify_out="" verify_err=""
    verify_out="$(LC_ALL=C rpmkeys "${ctrl_defs[@]}" --define "_pkgverify_level signature" -K "$pkg" 2>"$TMP/verify-stderr")" || verify_rc=$?
    verify_err="$(cat "$TMP/verify-stderr" 2>/dev/null)"
    if (( verify_rc != 0 )); then
      # Distinguish three refusal classes:
      #   1. rpmkeys exited nonzero DESPITE a positive summary — a contradiction,
      #      always a refusal.
      #   2. rpmkeys produced a RECOGNIZED NEGATIVE summary (final tokens
      #      `SIGNATURES NOT OK`) — the package is unsigned, badly signed, or
      #      signed by an unexpected key.
      #   3. Empty or unrecognized output — rpmkeys failed to produce a
      #      verdict; print ONLY the execution failure, never claim unsigned.
      if [[ -n "$verify_out" ]] && rpm_verify_ok "$verify_out"; then
        say ""
        say "Package verification FAILED: rpmkeys exited $verify_rc despite a positive summary."
        say "Refusing to install an unverified package."
      elif [[ -n "$verify_out" ]] && rpm_verify_not_ok "$verify_out"; then
        say ""
        say "Could not verify the package signature (rpmkeys exit $verify_rc)."
        say "The package is unsigned, badly signed, or signed by an unexpected key."
      else
        say ""
        say "Could not verify the package signature: rpmkeys exited $verify_rc"
        say "and produced no recognizable verification summary."
        if [[ -n "$verify_err" ]]; then
          say "rpmkeys stderr: $verify_err"
        fi
      fi
      say ""
      say "  Install the AppImage instead (no root, no key, updates in place):"
      say ""
      say "    curl -fsSL https://raw.githubusercontent.com/$REPO/main/scripts/install.sh | FULCRUM_FORCE=appimage bash"
      say ""
      exit 1
    fi
    if ! rpm_verify_ok "$verify_out"; then
      # Exit 0 but empty, malformed, contradictory, digest-only, or
      # unrecognized output: refuse. Do not claim either signed or unsigned.
      say ""
      say "Could not verify the package signature: rpmkeys exited 0 but its"
      say "summary was not a positive 'signatures … OK' result."
      say ""
      say "  Install the AppImage instead (no root, no key, updates in place):"
      say ""
      say "    curl -fsSL https://raw.githubusercontent.com/$REPO/main/scripts/install.sh | FULCRUM_FORCE=appimage bash"
      say ""
      exit 1
    fi
    say "Package signature verified against the release key in an isolated keyring."
  fi

  say "Installing (this needs your password once) …"
  # ONE sudo for both privileged commands: dnf and rpmkeys are two, and asking
  # twice is two password prompts for one install — the exact friction this
  # script exists to remove. This is the single final privileged operation;
  # controlled rpmkeys operations above were unprivileged.
  #
  # ⚠ PRIVILEGED SHELL INTERPOLATION: the key and package paths are passed as
  # POSITIONAL ARGUMENTS to `sh -c`, never interpolated into the command
  # string. The old form — `sudo sh -c "rpmkeys --import '$key' && dnf
  # install -y '$pkg'"` — would evaluate any shell metacharacters in `$key`
  # or `$pkg` as shell source inside the privileged shell. `$pkg` is derived
  # from `FULCRUM_VERSION`, which is attacker-controllable in principle; a
  # version like `v0.2.1'; rm -rf ~; echo '` would inject commands into the
  # root shell. Positional arguments are data, not source: `sh -c 'cmd' sh
  # "$1" "$2"` binds `$1`/`$2` to the literal strings, so the command string
  # is CONSTANT and the paths are separate argv entries.
  run sudo sh -c 'rpmkeys --import "$1" && dnf install -y "$2"' sh "$key" "$pkg"
  say ""
  if [[ "$FORCE" == "rpm" ]]; then
    say "Installed with package verification bypassed (FULCRUM_FORCE=rpm)."
  else
    say "Installed. The in-app updater will now work — the release key is trusted."
  fi
}

# ─────────────────────────────────────────────────────────────────────────────
# The forced install for a host whose release is unsigned, or whose rpm is
# otherwise unusable. `FULCRUM_FORCE=appimage` is the supported escape: the
# AppImage has no signature gate, so it installs and updates today.
# `FULCRUM_FORCE=rpm` installs anyway and says plainly what it costs.
# ─────────────────────────────────────────────────────────────────────────────
force_appimage() {
  say "FULCRUM_FORCE=appimage — installing the AppImage instead."
  PLATFORM="appimage"
  ASSET_ARCH="amd64"
  install_appimage
}

# ─────────────────────────────────────────────────────────────────────────────
# macOS: REFUSED — nothing is published.
#
# `bundle.targets` includes `dmg`, so the build WOULD produce one, but the macOS
# build step is gated on five Apple signing secrets and skips entirely when they
# are absent. No `.dmg` has ever been published. Offering to install a file that
# does not exist would fail at the download, after the user read the plan.
# ─────────────────────────────────────────────────────────────────────────────
refuse_macos() {
  say ""
  say "No macOS build is published yet — there is no .dmg to install."
  say ""
  say "  The bundle targets include 'dmg', but the release's macOS leg is gated"
  say "  on Apple signing secrets and skips when they are absent, so every"
  say "  published release so far carries Windows and Linux assets only."
  say "  Build it yourself for now:"
  say ""
  say "    pnpm install && cargo tauri build   # see 'Build from Source' in the README"
  say ""
  say "  A .dmg appearing on a release is what turns this branch into a real one;"
  say "  scripts/install.sh --self-test pins the refusal, so that day is loud."
  exit 1
}

# ─────────────────────────────────────────────────────────────────────────────
# --self-test: the premise mode.
#
# A GREEN GUARD PROVES NOTHING. This stubs `uname` and the package managers and
# re-invokes THIS script for real — never a hand-rolled copy of the logic, which
# would test the copy — asserting the exit code and a substring each platform
# needs. The two refusals are the cases with teeth: a branch that quietly started
# offering an rpm or a dmg would have to redden here.
#
# NO NETWORK AND NO SUDO: `curl`, `sudo`, `install` and `hdiutil` are stubbed
# recorders on a PATH containing nothing from the host, so no case can reach a
# real package manager. The manager list is a WHITELIST — a stub dir that merely
# omitted `apt-get` would inherit the host's `dnf`, and the AppImage case would
# then pass for the wrong reason.
#
# What this mode does NOT prove, and why the sibling exists: a recorder answers
# 0, so a dry-run that started downloading would pass a case checking only an
# exit code. `scripts/install.test.sh` stubs `curl` to FAIL and asserts the
# script never reaches it.
if [[ "${1:-}" == "--self-test" ]]; then
  st_root="$(mktemp -d)"
  # ⚠ BOTH directories. The earlier trap at the top of the script removes only
  # "$TMP"; replacing it here with a "$st_root"-only trap left that independent
  # directory behind on every self-test run. The trap must clean up BOTH, or
  # every run leaks a temp dir that the census guard would have to observe.
  trap 'rm -rf "$TMP" "$st_root"' EXIT

  st_fail=0
  # Monotonic per-case identity for the key-flow helpers. `$RANDOM` was the
  # previous identity source and is deliberately NOT used for log identity:
  # it is not reproducible, so a failure could not be tied to a recorded log
  # afterwards. Every key case gets the next number, its stub directory and
  # its tagged log both carry it, and the log is truncated before the case
  # runs so records can never leak from one case into the next.
  st_key_n=0
  # st_log_dump <log> — print a case's tagged operation log into a FAILURE
  # diagnostic BEFORE the case's cleanup removes it. Without this the log
  # counts that support an assertion are invisible when the assertion fires.
  st_log_dump() {
    if [[ -s "$1" ]]; then
      printf '%s\n' '--- per-case operation log ---'
      cat "$1"
      printf '%s\n' '--- end of log ---'
    else
      printf '%s\n' '--- per-case operation log: (empty) ---'
    fi
  }
  # st_count <log> <tag> — zero-match-safe count of tagged records.
  st_count() { grep -c "^$2 " "$1" 2>/dev/null || true; }
  # st_order <log> <tag>... — the tagged records must appear in exactly this
  # order, judged on the FIRST occurrence of each tag. Used to pin
  # KEY_CURL → GPG → SUDO/MUTATED on the verified path: validation must happen
  # after the download and before the one privileged operation.
  st_order() {
    local log="$1"; shift
    local prev=0 line tag
    for tag in "$@"; do
      line="$(grep -n "^$tag " "$log" 2>/dev/null || true)"
      line="${line%%:*}"
      if [[ -z "$line" ]]; then
        printf 'st_order: no %s record in %s\n' "$tag" "$log" >&2
        return 1
      fi
      if (( line <= prev )); then
        printf 'st_order: %s record out of order in %s\n' "$tag" "$log" >&2
        return 1
      fi
      prev="$line"
    done
    return 0
  }
  # st_case <label> <want-exit> <arch> <os> <managers-present> <needle>
  st_case() {
    local label="$1" want="$2" arch="$3" os="$4" present="$5" needle="$6" case_env="${7:-}"
    local case_bin="$st_root/bin-$RANDOM"
    rm -rf "$case_bin"; mkdir -p "$case_bin"

    cat >"$case_bin/uname" <<EOF
#!/usr/bin/env bash
case "\$1" in -m) echo "$arch" ;; -s) echo "$os" ;; esac
EOF
    local m
    for m in apt-get dnf rpm; do
      case " $present " in *" $m "*) printf '#!/usr/bin/env bash\nexit 0\n' >"$case_bin/$m" ;; esac
    done
    cat >"$case_bin/curl" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"${STUB_LOG:-/dev/null}"
exit 0
EOF
    for t in sudo install hdiutil ditto; do
      cat >"$case_bin/$t" <<EOF
#!/usr/bin/env bash
printf '%s\n' "$*" >>"\${STUB_LOG:-/dev/null}"
exit 0
EOF
    done
    # `rpm` gets a stub that ANSWERS the two compatibility probes (`-E
    # '%{rpmversion}'` and `-E '%{_keyring_lockpath}'`) and records them as
    # CONTROL_PROBE, because a real rpm run now probes compatibility before
    # downloading. A recorder's empty output would make the version probe
    # unparseable and drive every real rpm case into the compatibility
    # refusal. The stub never answers -Kv: that verb is gone.
    #
    # ⚠ IT IS WRITTEN ONLY WHEN THE CASE ASKS FOR `rpm`, AND THAT GATE IS NOT
    # OPTIONAL. Presence of `rpm` on PATH is what PLATFORM DETECTION reads, so an
    # unconditional stub would turn every case into an rpm host: the AppImage and
    # aarch64 cases would silently change branch, and their needles would fail for
    # a reason that has nothing to do with what they assert. MEASURED — six cases
    # reddened at once the first time this was written outside the whitelist.
    case " $present " in
      *" rpm "* | *" dnf "*)
        cat >"$case_bin/rpm" <<'EOF'
#!/usr/bin/env bash
printf 'CONTROL_PROBE %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
case "${1:-}" in
  -E)
    macro="${2:-}"
    case "$macro" in
      '%{rpmversion}') printf '%s\n' "${STUB_RPM_VERSION:-6.1.0}" ;;
      '%{_keyring_lockpath}')
        if [[ "${STUB_KEYRING_LOCKPATH:-defined}" == defined ]]; then
          printf '/controlled/fulcrum-keyring.lock\n'
        else
          printf '%%{_keyring_lockpath}\n'
        fi
        ;;
      *) printf '%%%s\n' "$macro" ;;
    esac
    exit 0
    ;;
esac
exit 0
EOF
        ;;
    esac
    for t in bash mktemp find awk tr sed cat dirname basename rm mkdir printf chmod rmdir env; do
      local p
      p="$(command -v "$t" 2>/dev/null || true)"
      [[ -n "$p" ]] && ln -sf "$p" "$case_bin/$t"
    done
    # Every stub above was written by a redirect, which does NOT set the execute
    # bit: without this the case fails with 126 "Permission denied" for a reason
    # that has nothing to do with the script under test.
    chmod +x "$case_bin"/* 2>/dev/null || true

    local out got=0
    # `env` with the case's own assignments, so a case can set FULCRUM_FORCE
    # without the harness leaking one case's value into the next.
    out="$(env STUB_LOG="$st_root/log" PATH="$case_bin" FULCRUM_VERSION="$STUB_VERSION" \
      ${case_env:+$case_env} bash "$0" --dry-run 2>&1)" || got=$?
    rm -rf "$case_bin"

    if [[ "$got" != "$want" ]]; then
      printf 'FAIL %s (wanted exit %s, got %s)\n%s\n' "$label" "$want" "$got" "$out"
      st_fail=$((st_fail + 1)); return
    fi
    if [[ -n "$needle" ]] && [[ "$out" != *"$needle"* ]]; then
      printf 'FAIL %s (exit %s was right, but output lacked %q)\n%s\n' \
        "$label" "$want" "$needle" "$out"
      st_fail=$((st_fail + 1)); return
    fi
    printf 'ok   %s\n' "$label"
  }

  # st_real_case <label> <want-exit> <arch> <needle> <managers> <env>
  # Same shape as st_case but WITHOUT --dry-run, for the branches a dry-run
  # deliberately does not reach. The stub set is the full key-flow set: `rpm`
  # answers the compatibility probes, `rpmkeys` answers controlled
  # import/verification from STUB_VERIFY_MODE, `curl`/`gpg`/`sudo` record
  # tagged operations. STUB_VERIFY_MODE=fail makes the controlled verification
  # fail so the case pins the real-run refusal branch.
  st_real_case() {
    local label="$1" want="$2" arch="$3" needle="$4" present="$5" case_env="${6:-}"
    local case_bin="$st_root/binr-$RANDOM"
    rm -rf "$case_bin"; mkdir -p "$case_bin"
    cat >"$case_bin/uname" <<EOF
#!/usr/bin/env bash
case "\$1" in -m) echo "$arch" ;; -s) echo Linux ;; esac
EOF
    local m
    for m in apt-get dnf rpm; do
      case " $present " in *" $m "*) printf '#!/usr/bin/env bash\nexit 0\n' >"$case_bin/$m" ;; esac
    done
    case " $present " in
      *" rpm "* | *" dnf "*)
        cat >"$case_bin/rpm" <<'EOF'
#!/usr/bin/env bash
printf 'CONTROL_PROBE %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
case "${1:-}" in
  -E)
    macro="${2:-}"
    case "$macro" in
      '%{rpmversion}') printf '%s\n' "${STUB_RPM_VERSION:-6.1.0}" ;;
      '%{_keyring_lockpath}')
        if [[ "${STUB_KEYRING_LOCKPATH:-defined}" == defined ]]; then
          printf '/controlled/fulcrum-keyring.lock\n'
        else
          printf '%%{_keyring_lockpath}\n'
        fi
        ;;
      *) printf '%%%s\n' "$macro" ;;
    esac
    exit 0
    ;;
esac
exit 0
EOF
        cat >"$case_bin/rpmkeys" <<'EOF'
#!/usr/bin/env bash
printf 'CONTROL_RPMKEYS %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
mode=""; pkg=""
while (( $# > 0 )); do
  case "$1" in
    --define) shift 2 ;;
    --import) mode=import; shift ;;
    --list)   mode=list; shift ;;
    -K|--checksig) mode=verify; shift ;;
    -E|--eval) mode=eval; shift ;;
    *) if [[ "$mode" == verify && -z "$pkg" ]]; then pkg="$1"; fi; shift ;;
  esac
done
case "$mode" in
  import) printf 'CONTROL_IMPORT %s\n' "$*" >>"${STUB_LOG:-/dev/null}"; exit 0 ;;
  verify)
    printf 'CONTROL_VERIFY %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
    if [[ "${STUB_VERIFY_MODE:-ok}" == fail ]]; then
      printf '%s: digests SIGNATURES NOT OK\n' "$pkg"; exit 1
    fi
    printf '%s: digests signatures OK\n' "$pkg"; exit 0 ;;
  *) exit 0 ;;
esac
EOF
        ;;
    esac
    cat >"$case_bin/curl" <<'EOF'
#!/usr/bin/env bash
printf 'CURL %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
# A real run downloads, so the stub has to SUCCEED and leave a file for the
# controlled verification to read — exiting non-zero here would make `fetch`
# die first and the refusal branch would never be reached.
# The file is NOT a real rpm, which is fine: the stub `rpmkeys` answers the
# verification from STUB_VERIFY_MODE rather than from the bytes, and the point
# of the case is the branch, not the parsing.
prev=""
for arg in "$@"; do
  case "$prev" in
    -o) printf 'stub payload\n' >"$arg" ;;
  esac
  prev="$arg"
done
exit 0
EOF
    cat >"$case_bin/gpg" <<'EOF'
#!/usr/bin/env bash
printf 'GPG %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
key=""
for arg in "$@"; do key="$arg"; done
[[ -z "$key" || ! -s "$key" ]] && exit 0
# Emit a primary-key record (`pub`) AND its fingerprint (`fpr`): the
# installer's awk counts `pub` records and requires exactly one, so a stub
# that prints only `fpr` would now be refused as "0 primary keys".
printf 'pub:u:2048:1:STUBKEYID:0:0::u:::scESC::+\n'
printf 'fpr:::::::::%s:\n' "${STUB_EXPECTED_FP:-}"
exit 0
EOF
    for t in sudo install hdiutil ditto; do
      cat >"$case_bin/$t" <<EOF
#!/usr/bin/env bash
printf 'MUTATED %s\n' "\$*" >>"\${STUB_LOG:-/dev/null}"
exit 0
EOF
    done
    for t in bash mktemp find awk tr sed cat dirname basename rm mkdir printf chmod rmdir env grep; do
      local p
      p="$(command -v "$t" 2>/dev/null || true)"
      [[ -n "$p" ]] && ln -sf "$p" "$case_bin/$t"
    done
    chmod +x "$case_bin"/* 2>/dev/null || true

    local out got=0
    out="$(env STUB_LOG="$st_root/log" PATH="$case_bin" FULCRUM_VERSION="$STUB_VERSION" \
      STUB_EXPECTED_FP="$EXPECTED_KEY_FP" \
      ${case_env:+$case_env} bash "$0" 2>&1)" || got=$?
    rm -rf "$case_bin"
    if [[ "$got" != "$want" ]]; then
      printf 'FAIL %s (wanted exit %s, got %s)\n%s\n' "$label" "$want" "$got" "$out"
      st_fail=$((st_fail + 1)); return
    fi
    if [[ -n "$needle" ]] && [[ "$out" != *"$needle"* ]]; then
      printf 'FAIL %s (exit %s was right, but output lacked %q)\n%s\n' "$label" "$want" "$needle" "$out"
      st_fail=$((st_fail + 1)); return
    fi
    printf 'ok   %s\n' "$label"
  }

  # st_key_write_stubs <case_bin> <arch> <managers-present>
  # Writes the stub PATH shared by every key-flow case. The heredocs stay
  # QUOTED ('EOF') so the stub's own $@, $prev, $arg and STUB_LOG expressions
  # are not expanded at write time; case-specific values arrive through the
  # env invocation instead (STUB_KEY_URL, STUB_KEY_FIXTURE, STUB_EXPECTED_FP,
  # STUB_KEY_CURL_FAIL, STUB_GPG_FAIL, STUB_RPM_VERSION,
  # STUB_KEYRING_LOCKPATH, STUB_VERIFY_MODE, STUB_IMPORT_FAIL,
  # STUB_NO_RPMKEYS, STUB_NO_RPM).
  st_key_write_stubs() {
    local case_bin="$1" arch="$2" present="$3"
    rm -rf "$case_bin"; mkdir -p "$case_bin"
    cat >"$case_bin/uname" <<EOF
#!/usr/bin/env bash
case "\$1" in -m) echo "$arch" ;; -s) echo Linux ;; esac
EOF
    local m
    for m in apt-get dnf rpm; do
      case " $present " in *" $m "*) printf '#!/usr/bin/env bash\nexit 0\n' >"$case_bin/$m" ;; esac
    done
    # `rpm` ANSWERS the two compatibility probes (`-E '%{rpmversion}'` and
    # `-E '%{_keyring_lockpath}'`) and records every invocation as
    # CONTROL_PROBE. It never answers -Kv: that verb is gone from the
    # installer. The lock-macro answer returns the literal `%{_keyring_lockpath}`
    # when STUB_KEYRING_LOCKPATH=undefined, exactly as a real RPM does for an
    # undefined macro. Gated on the whitelist so STUB_NO_RPM=1 cannot pass
    # because another stub answered.
    if [[ "${STUB_NO_RPM:-0}" != 1 ]]; then
      cat >"$case_bin/rpm" <<'EOF'
#!/usr/bin/env bash
printf 'CONTROL_PROBE %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
case "${1:-}" in
  -E)
    macro="${2:-}"
    case "$macro" in
      '%{rpmversion}') printf '%s\n' "${STUB_RPM_VERSION:-6.1.0}" ;;
      '%{_keyring_lockpath}')
        if [[ "${STUB_KEYRING_LOCKPATH:-defined}" == defined ]]; then
          printf '/controlled/fulcrum-keyring.lock\n'
        else
          printf '%%{_keyring_lockpath}\n'
        fi
        ;;
      *) printf '%%%s\n' "$macro" ;;
    esac
    exit 0
    ;;
esac
exit 0
EOF
    fi
    # `rpmkeys` parses --define option/value pairs and recognizes --import,
    # optional --list, -K/--checksig, and -E/--eval. It records CONTROL_IMPORT
    # for imports and CONTROL_VERIFY for -K checks, and derives its
    # verification answer from STUB_VERIFY_MODE rather than from constants.
    # It never delegates to a host executable. Gated on the whitelist so
    # STUB_NO_RPMKEYS=1 cannot pass because another stub answered.
    if [[ "${STUB_NO_RPMKEYS:-0}" != 1 ]]; then
      cat >"$case_bin/rpmkeys" <<'EOF'
#!/usr/bin/env bash
printf 'CONTROL_RPMKEYS %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
defs=()
mode=""
pkg=""
while (( $# > 0 )); do
  case "$1" in
    --define) defs+=("$2"); shift 2 ;;
    --import) mode=import; shift ;;
    --list)   mode=list; shift ;;
    -K|--checksig) mode=verify; shift ;;
    -E|--eval) mode=eval; shift ;;
    *) if [[ "$mode" == verify && -z "$pkg" ]]; then pkg="$1"; fi; shift ;;
  esac
done
for d in "${defs[@]}"; do
  printf 'CONTROL_DEFINE %s\n' "$d" >>"${STUB_LOG:-/dev/null}"
done
case "$mode" in
  import)
    printf 'CONTROL_IMPORT %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
    if [[ "${STUB_IMPORT_FAIL:-0}" == 1 ]]; then
      printf 'error: stubbed import failure\n' >&2
      exit 1
    fi
    exit 0
    ;;
  verify)
    printf 'CONTROL_VERIFY %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
    case "${STUB_VERIFY_MODE:-ok}" in
      ok)           printf '%s: digests signatures OK\n' "$pkg"; exit 0 ;;
      fail)         printf '%s: digests SIGNATURES NOT OK\n' "$pkg"; exit 1 ;;
      empty)        exit 0 ;;
      garbage)      printf 'something entirely unexpected\n'; exit 0 ;;
      digest-only)  printf '%s: digests OK\n' "$pkg"; exit 0 ;;
      not-ok)       printf '%s: digests SIGNATURES NOT OK\n' "$pkg"; exit 0 ;;
      contradictory) printf '%s: digests signatures OK\n%s: digests signatures NOT OK\n' "$pkg" "$pkg"; exit 0 ;;
      wrong-key)    printf '%s: digests SIGNATURES NOT OK\n' "$pkg"; exit 1 ;;
      nonzero-empty) exit 1 ;;
      nonzero-garbage) printf 'something entirely unexpected\n'; exit 1 ;;
      nonzero-embedded-not-ok) printf '%s: digests SIGNATURES NOT OK unexpected\n' "$pkg"; exit 1 ;;
      *)            printf 'unknown STUB_VERIFY_MODE\n' >&2; exit 2 ;;
    esac
    ;;
  list) exit 0 ;;
  eval) exit 1 ;;
esac
exit 0
EOF
    fi
    # `curl`: the KEY request is recognized by its FINAL URL argument — exactly
    # STUB_KEY_URL — never by the key filename, which also appears in the `-o`
    # destination. Package downloads are logged separately as PKG_CURL and are
    # NOT counted as key requests.
    cat >"$case_bin/curl" <<'EOF'
#!/usr/bin/env bash
url="${@: -1}"
if [[ -n "${STUB_KEY_URL:-}" && "$url" == "$STUB_KEY_URL" ]]; then
  printf 'KEY_CURL %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
  if [[ "${STUB_KEY_CURL_FAIL:-0}" == 1 ]]; then
    printf 'curl: (6) could not resolve host (stubbed)\n' >&2
    exit 6
  fi
  dest="" prev=""
  for arg in "$@"; do
    [[ "$prev" == "-o" ]] && dest="$arg"
    prev="$arg"
  done
  # The downloaded key's CONTENT is the case's fixture token; the stub `gpg`
  # below derives its fingerprint from these bytes.
  [[ -n "$dest" ]] && printf '%s\n' "${STUB_KEY_FIXTURE:-}" >"$dest"
  exit 0
fi
printf 'PKG_CURL %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
dest="" prev=""
for arg in "$@"; do
  [[ "$prev" == "-o" ]] && dest="$arg"
  prev="$arg"
done
[[ -n "$dest" ]] && printf 'stub payload\n' >"$dest"
exit 0
EOF
    # `gpg`: derives its answer from the named key file. A MISSING or EMPTY
    # file prints no fpr record at all (validation refusal); STUB_GPG_FAIL=1
    # simulates a parse failure (exit 2); otherwise the fixture token selects
    # the fingerprint. The EXPECTED fingerprint comes from the environment,
    # not from a constant duplicated in this stub.
    cat >"$case_bin/gpg" <<'EOF'
#!/usr/bin/env bash
printf 'GPG %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
key=""
for arg in "$@"; do key="$arg"; done
if [[ -z "$key" || ! -s "$key" ]]; then
  exit 0
fi
if [[ "${STUB_GPG_FAIL:-0}" == 1 ]]; then
  printf 'gpg: stubbed parse failure\n' >&2
  exit 2
fi
content="$(cat "$key")"
case "$content" in
  *EXPECTED*)
    printf 'pub:u:2048:1:STUBKEYID:0:0::u:::scESC::+\n'
    printf 'fpr:::::::::%s:\n' "${STUB_EXPECTED_FP:-}" ;;
  *WRONG*)
    printf 'pub:u:2048:1:STUBKEYID:0:0::u:::scESC::+\n'
    printf 'fpr:::::::::0000000000000000000000000000000000000000:\n' ;;
  *TWO-PRIMARY*)
    # A key file carrying TWO primary keys: the first fpr is EXPECTED (so a
    # first-fpr-only parser would accept it), the second primary key is a
    # different, unvalidated key. The single-primary-key guard must refuse.
    printf 'pub:u:2048:1:FIRSTKEY:0:0::u:::scESC::+\n'
    printf 'fpr:::::::::%s:\n' "${STUB_EXPECTED_FP:-}"
    printf 'sub:u:2048:1:SUBKEY1:0:0::::::+\n'
    printf 'fpr:::::::::1111111111111111111111111111111111111111:\n'
    printf 'pub:u:2048:1:SECONDKEY:0:0::u:::scESC::+\n'
    printf 'fpr:::::::::2222222222222222222222222222222222222222:\n'
    printf 'sub:u:2048:1:SUBKEY2:0:0::::::+\n'
    printf 'fpr:::::::::3333333333333333333333333333333333333333:\n' ;;
  *PUB-NO-FPR*)
    # A key file with a PRIMARY `pub` record but NO primary `fpr` — only a
    # subkey `fpr` follows. The old two-line parser collapsed `1\n\n` through
    # command substitution into `1`, read pub_count=1 with an empty fingerprint,
    # and fell through to the WRONG-fingerprint diagnostic. The single-line
    # delimiter encoding must instead refuse as INVALID with
    # `parsed fingerprint: none`. The subkey fpr must NOT stand in for the
    # missing primary fpr.
    printf 'pub:u:2048:1:STUBKEYID:0:0::u:::scESC::+\n'
    printf 'sub:u:2048:1:SUBKEY1:0:0::::::+\n'
    printf 'fpr:::::::::1111111111111111111111111111111111111111:\n' ;;
  *)          : ;;  # unparseable material: no pub/fpr records
esac
exit 0
EOF
    # `sudo` records the ONE privileged operation and its mutation; it never
    # executes a host command. Two records for one operation: SUDO is the
    # invocation, MUTATED is the side effect every refusal case must forbid.
    cat >"$case_bin/sudo" <<'EOF'
#!/usr/bin/env bash
printf 'SUDO %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
printf 'MUTATED %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
exit 0
EOF
    for t in install hdiutil ditto; do
      cat >"$case_bin/$t" <<'EOF'
#!/usr/bin/env bash
printf 'MUTATED %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
exit 0
EOF
    done
    for t in bash mktemp find awk tr sed cat dirname basename rm mkdir printf chmod rmdir env grep; do
      local p
      p="$(command -v "$t" 2>/dev/null || true)"
      [[ -n "$p" ]] && ln -sf "$p" "$case_bin/$t"
    done
    # Stubs written by redirection do not get the execute bit: without this the
    # case fails with 126 "Permission denied" for a reason unrelated to the
    # script under test.
    chmod +x "$case_bin"/* 2>/dev/null || true
  }

  # st_key_case: a real (non-dry-run) rpm run whose KEY download and `gpg`
  # outcome are both driven by the CASE, not by constants baked into a stub.
  #
  #   st_key_case <label> <want-exit> <arch> <mode> <needle> <forbid> [env...]
  #
  #   mode=download-fail  the sole KEY_URL request fails (STUB_KEY_CURL_FAIL=1)
  #   mode=invalid        the key downloads, but its content is unparseable
  #   mode=gpg-fail       the key downloads, and gpg itself fails to parse it
  #   mode=wrong-key      the key downloads and parses to a DIFFERENT fingerprint
  #   mode=two-primary    the key downloads and parses to TWO primary keys
  #                       (the first fpr is EXPECTED, so a first-fpr-only
  #                       parser would accept it); the guard must refuse
  #
  # Every case gets a monotonic number (st_key_n), a stub directory and a
  # per-case log under st_root OUTSIDE the stub directory, truncated before the
  # run — never $RANDOM, so a failure can be tied to its recorded log. The
  # stubs record tagged operations (CONTROL_PROBE, CONTROL_IMPORT,
  # CONTROL_VERIFY, KEY_CURL, PKG_CURL, GPG, SUDO, MUTATED) and DERIVE their
  # answers from the downloaded file: a missing or empty key file produces no
  # fingerprint, so an absent download can never again satisfy a wrong-key
  # refusal. That closes the hole MEASURED in
  # docs/research/installer-key-download-consolidation.md, where a constant-
  # answer `gpg` stub stayed green while the download was absent.
  st_key_case() {
    local label="$1" want="$2" arch="$3" mode="$4" needle="$5" forbid="$6"
    local extra=()
    if (( $# > 6 )); then extra=("${@:7}"); fi
    st_key_n=$((st_key_n + 1))
    local case_bin="$st_root/key-$st_key_n-bin"
    local log="$st_root/key-$st_key_n.log"
    : >"$log"
    local key_fail=0 gpg_fail=0 fixture=""
    case "$mode" in
      download-fail) key_fail=1; fixture="WRONG" ;;
      invalid)       fixture="INVALID" ;;
      gpg-fail)      gpg_fail=1; fixture="WRONG" ;;
      wrong-key)     fixture="WRONG" ;;
      two-primary)   fixture="TWO-PRIMARY" ;;
      pub-no-fpr)    fixture="PUB-NO-FPR" ;;
      *)
        printf 'FAIL %s (unknown key case mode %q)\n' "$label" "$mode"
        st_fail=$((st_fail + 1)); return
        ;;
    esac
    st_key_write_stubs "$case_bin" "$arch" "rpm"
    chmod +x "$case_bin"/* 2>/dev/null || true

    local out got=0
    out="$(env STUB_LOG="$log" PATH="$case_bin" FULCRUM_VERSION="$STUB_VERSION" \
      STUB_KEY_URL="$KEY_URL" STUB_EXPECTED_FP="$EXPECTED_KEY_FP" \
      STUB_KEY_FIXTURE="$fixture" STUB_KEY_CURL_FAIL="$key_fail" STUB_GPG_FAIL="$gpg_fail" \
      ${extra[@]+"${extra[@]}"} bash "$0" 2>&1)" || got=$?
    rm -rf "$case_bin"

    # The refusal classes must not share a message: each mode forbids the
    # diagnostics of the others, plus any case-specific forbidden needle.
    local -a forbidden=()
    case "$mode" in
      download-fail) forbidden=("NOT the release key" "could not validate the downloaded release signing key") ;;
      invalid|gpg-fail|pub-no-fpr) forbidden=("NOT the release key" "could not download the release signing key") ;;
      wrong-key) forbidden=("could not validate the downloaded release signing key" "could not download the release signing key") ;;
      two-primary) forbidden=("NOT the release key" "could not validate the downloaded release signing key" "could not download the release signing key") ;;
    esac
    [[ -n "$forbid" ]] && forbidden+=("$forbid")

    local fail_msg="" f
    if [[ "$got" != "$want" ]]; then
      fail_msg="wanted exit $want, got $got"
    elif [[ -n "$needle" ]] && [[ "$out" != *"$needle"* ]]; then
      fail_msg="output lacked $needle"
    else
      for f in "${forbidden[@]}"; do
        if [[ "$out" == *"$f"* ]]; then
          fail_msg="output contained the forbidden $f"
          break
        fi
      done
    fi

    # Exact operation counts from the per-case log, zero-match-safe. Every
    # real key-flow case attempts exactly ONE key request, including the sole
    # failed one; only cases that reach validation record a GPG record; a
    # refusal never records SUDO or MUTATED. A refusal also never records a
    # controlled import or verification — the key identity is validated BEFORE
    # the controlled keyring is touched.
    local key_curl gpg_n sudo_n mut_n ctrl_import ctrl_verify
    key_curl="$(st_count "$log" KEY_CURL)"
    gpg_n="$(st_count "$log" GPG)"
    sudo_n="$(st_count "$log" SUDO)"
    mut_n="$(st_count "$log" MUTATED)"
    ctrl_import="$(st_count "$log" CONTROL_IMPORT)"
    ctrl_verify="$(st_count "$log" CONTROL_VERIFY)"
    if [[ -z "$fail_msg" ]]; then
      if [[ "$key_curl" != 1 ]]; then
        fail_msg="expected exactly 1 KEY_CURL record, got $key_curl"
      elif [[ "$mode" == download-fail && "$gpg_n" != 0 ]]; then
        fail_msg="a failed download must not reach gpg (GPG records: $gpg_n)"
      elif [[ "$mode" != download-fail && "$gpg_n" != 1 ]]; then
        fail_msg="expected exactly 1 GPG record, got $gpg_n"
      elif [[ "$sudo_n" != 0 || "$mut_n" != 0 ]]; then
        fail_msg="a refusal must not mutate (SUDO records: $sudo_n, MUTATED records: $mut_n)"
      elif [[ "$ctrl_import" != 0 || "$ctrl_verify" != 0 ]]; then
        fail_msg="a key refusal must not reach the controlled keyring (CONTROL_IMPORT: $ctrl_import, CONTROL_VERIFY: $ctrl_verify)"
      fi
    fi
    if [[ -n "$fail_msg" ]]; then
      # Print the per-case log BEFORE cleanup so the counts that support an
      # assertion are inspectable.
      printf 'FAIL %s (%s)\n%s\n' "$label" "$fail_msg" "$out"
      st_log_dump "$log"
      st_fail=$((st_fail + 1)); return
    fi
    printf 'ok   %s\n' "$label"
  }

  # st_key_fetch_case: a real run whose `gpg` stub DERIVES its answer from the
  # file the script downloaded — the VERIFIED-success path of the key flow.
  # The shared stub writer writes the EXPECTED fixture token into the key
  # file, and the stub `gpg` reports the expected fingerprint only when that
  # file exists and is non-empty. A missing download therefore reddens this
  # case (no fpr record → validation refusal) instead of passing silently —
  # the exact shape of the bug that shipped. Unlike a constant-answer `gpg`
  # stub, this one cannot be satisfied by an absent input.
  #
  #   st_key_fetch_case <label> <arch> <needle> [extra-env...]
  #
  # Assertions beyond the exit code and needle: exactly ONE key request, the
  # ordered sequence KEY_CURL → GPG → SUDO → MUTATED (validation after the
  # download, before the one privileged operation), exactly one SUDO record
  # and exactly one MUTATED record for that single operation — two counts for
  # one privileged invocation, not alternative spellings of one record.
  # Under FULCRUM_FORCE=rpm the controlled import/verification are skipped, so
  # the ordering assertion is KEY_CURL → GPG → SUDO → MUTATED only, and the
  # warned bypass must appear before the privileged operation.
  st_key_fetch_case() {
    local label="$1" arch="$2" needle="$3"
    local extra=()
    if (( $# > 3 )); then extra=("${@:4}"); fi
    st_key_n=$((st_key_n + 1))
    local case_bin="$st_root/key-$st_key_n-bin"
    local log="$st_root/key-$st_key_n.log"
    : >"$log"
    st_key_write_stubs "$case_bin" "$arch" "rpm"
    chmod +x "$case_bin"/* 2>/dev/null || true

    local forced=0
    for e in "${extra[@]+"${extra[@]}"}"; do
      [[ "$e" == "FULCRUM_FORCE=rpm" ]] && forced=1
    done

    local out got=0
    out="$(env STUB_LOG="$log" PATH="$case_bin" FULCRUM_VERSION="$STUB_VERSION" \
      STUB_KEY_URL="$KEY_URL" STUB_EXPECTED_FP="$EXPECTED_KEY_FP" \
      STUB_KEY_FIXTURE="EXPECTED" STUB_KEY_CURL_FAIL=0 STUB_GPG_FAIL=0 \
      ${extra[@]+"${extra[@]}"} bash "$0" 2>&1)" || got=$?
    rm -rf "$case_bin"

    local fail_msg=""
    if [[ "$got" != 0 ]]; then
      fail_msg="wanted exit 0, got $got"
    elif [[ "$out" != *"$needle"* ]]; then
      fail_msg="output lacked $needle"
    elif [[ "$out" == *"NOT the release key"* || "$out" == *"could not validate the downloaded release signing key"* || "$out" == *"could not download the release signing key"* ]]; then
      fail_msg="a verified key must not produce a refusal diagnostic"
    fi

    # Exact counts and ordering from the per-case log.
    local key_curl gpg_n sudo_n mut_n
    key_curl="$(st_count "$log" KEY_CURL)"
    gpg_n="$(st_count "$log" GPG)"
    sudo_n="$(st_count "$log" SUDO)"
    mut_n="$(st_count "$log" MUTATED)"
    if [[ -z "$fail_msg" ]]; then
      if [[ "$key_curl" != 1 ]]; then
        fail_msg="expected exactly 1 KEY_CURL record, got $key_curl"
      elif [[ "$gpg_n" != 1 ]]; then
        fail_msg="expected exactly 1 GPG record, got $gpg_n"
      elif [[ "$sudo_n" != 1 || "$mut_n" != 1 ]]; then
        fail_msg="expected exactly one privileged operation (SUDO records: $sudo_n, MUTATED records: $mut_n)"
      elif (( forced )); then
        # Forced: package verification is bypassed, so no CONTROL_IMPORT or
        # CONTROL_VERIFY may appear, and the warning must precede SUDO.
        if st_count "$log" CONTROL_IMPORT | grep -q '^[1-9]'; then
          fail_msg="a forced run must skip the controlled keyring import"
        elif st_count "$log" CONTROL_VERIFY | grep -q '^[1-9]'; then
          fail_msg="a forced run must skip the controlled verification"
        elif [[ "$out" != *"WARNING: FULCRUM_FORCE=rpm bypasses RPM package verification"* ]]; then
          fail_msg="a forced run must print the warned bypass"
        elif [[ "$out" == *"Package signature verified"* ]]; then
          fail_msg="a forced run must not claim the package was verified"
        elif ! st_order "$log" KEY_CURL GPG SUDO MUTATED; then
          fail_msg="operations out of order (want KEY_CURL → GPG → SUDO → MUTATED)"
        fi
      elif ! st_order "$log" KEY_CURL GPG CONTROL_IMPORT CONTROL_VERIFY SUDO MUTATED; then
        fail_msg="operations out of order (want KEY_CURL → GPG → CONTROL_IMPORT → CONTROL_VERIFY → SUDO → MUTATED)"
      fi
    fi
    if [[ -n "$fail_msg" ]]; then
      # Print the per-case log BEFORE cleanup so the counts and ordering
      # behind this assertion are inspectable.
      printf 'FAIL %s (%s)\n%s\n' "$label" "$fail_msg" "$out"
      st_log_dump "$log"
      st_fail=$((st_fail + 1)); return
    fi
    printf 'ok   %s\n' "$label"
  }

  # A version that is definitely released, so no case needs the network.
  STUB_VERSION="${STUB_VERSION:-v0.2.1}"

  printf 'install.sh --self-test (platform stubs, no network, no sudo)\n'

  # 0. The premise: the host's own platform still plans cleanly. Without this,
  #    every case below could pass because the script died early for another reason.
  st_case "the host platform plans a version" 0 "$(uname -m)" "$(uname -s)" \
    "$(command -v apt-get >/dev/null 2>&1 && echo apt-get)$(command -v dnf >/dev/null 2>&1 && echo ' dnf')$(command -v rpm >/dev/null 2>&1 && echo rpm)" \
    "Detected:"

  # 1. deb: apt, no key import, no root beyond the one sudo.
  st_case "deb host plans apt and imports no key" 0 "x86_64" "Linux" "apt-get" \
    "No signing key is needed"

  # 2. rpm: the branch that installs. In --dry-run it must PLAN the whole shape —
  #    the package/key downloads, the compatibility probes, the controlled
  #    keyring import and verification, the key fingerprint, and ONE sudo —
  #    and it must not mutate anything or touch the network.
  st_case "an rpm host plans dnf + the key import under one sudo" 0 "x86_64" "Linux" "dnf" \
    "sudo"
  st_case "the rpm plan is plan-only: controlled verification, not rpm -Kv" 0 "x86_64" "Linux" "dnf" \
    "rpmkeys -K"
  st_case "the rpm plan verifies the key fingerprint before importing" 0 "x86_64" "Linux" "dnf" \
    "$EXPECTED_KEY_FP"
  st_case "the rpm plan names the x86_64 rpm asset" 0 "x86_64" "Linux" "dnf" \
    "Fulcrum-0.2.1-1.x86_64.rpm"

  # 2a. THE REFUSAL, which --dry-run cannot show: a real run whose controlled
  #     verification cannot establish trust stops before any privileged
  #     operation. This case runs WITHOUT --dry-run with the stub `rpmkeys`
  #     reporting a failed verification, so it exercises the branch the plan
  #     only describes. It cannot reach the network or sudo: the refusal
  #     happens before both, and `curl`/`sudo` in the stub dir record rather
  #     than act.
  st_real_case "a failed controlled verification makes a REAL run refuse" 1 "x86_64" \
    "Could not verify the package signature" "rpm" "STUB_VERIFY_MODE=fail"

  # 2a'. THE KEY CHECK, on a real run: a package that IS signed, and the key
  #      downloads and parses successfully — but to a DIFFERENT fingerprint
  #      than the hard-coded EXPECTED_KEY_FP. This is the wrong-key refusal,
  #      which must stay DISTINCT from the download failure and from the
  #      invalid-key refusal: the key was obtained and readable, and it is not
  #      the release key. The stub `gpg` derives its answer from the downloaded
  #      file's fixture token (WRONG), so a missing download produces no
  #      fingerprint at all and this case reddens for the validation reason
  #      instead of passing on a constant. Its forbidden needle is the
  #      canonical VALIDATION phrase, so a refusal that blames an unreadable
  #      key cannot satisfy this case either.
  st_key_case "a key whose fingerprint does not match is refused" 1 "x86_64" \
    wrong-key "the downloaded key is NOT the release key" \
    "could not validate the downloaded release signing key"

  # 2a'''. THE VERIFIED LINE IS PRINTED ONLY AFTER REAL VERIFICATION. The old
  #        code printed `Package signature verified: <regex-scraped line>`
  #        before the key check, even on a refusal — MEASURED on the published
  #        v0.2.2 rpm, a regex-scraped fragment with an empty value. The new
  #        success line is printed only after controlled import AND a positive
  #        `rpm_verify_ok` summary, so a wrong-key refusal must NOT print it.
  st_key_case "a wrong-key refusal never claims the package was verified" 1 "x86_64" \
    wrong-key "NOT the release key" "Package signature verified against the release key"

  # 2a''''' EXPECTED-KEY BINDING: a key FILE can carry SEVERAL primary keys.
  #         `rpmkeys --import` imports the WHOLE file, so taking only the
  #         FIRST fpr fingerprint would validate the first key while the
  #         import carries every key in the file. This case's fixture has
  #         TWO primary keys — the first fpr is EXPECTED (so a first-fpr-only
  #         parser would accept it), the second is a different, unvalidated
  #         key. The single-primary-key guard must refuse BEFORE any
  #         controlled import, and the refusal must assert zero
  #         CONTROL_IMPORT/CONTROL_VERIFY/SUDO/MUTATED records.
  st_key_case "a key file with two primary keys is refused before import" 1 "x86_64" \
    two-primary "contains 2 primary keys" "Package signature verified against the release key"

  # 2a''. THE DOWNLOAD, which is the bug this case exists for. The sole key
  #       request fails, so the run must stop with the canonical DOWNLOAD
  #       diagnostic — and must NOT print either refusal: no fingerprint check
  #       ever ran, and no key was obtained. The helper asserts exactly one
  #       KEY_CURL record, zero GPG records, and zero SUDO/MUTATED records.
  st_key_case "a key that cannot be DOWNLOADED is refused for that, not as a wrong key" 1 "x86_64" \
    download-fail "could not download the release signing key" "refusing to import it"

  # 2a''''. THE DOWNLOADED KEY IS INVALID. The request succeeds, but the key
  #       material is unparseable (or `gpg` itself fails), so there is no
  #       fingerprint to compare: this is the canonical VALIDATION refusal, and
  #       it must NOT claim a wrong fingerprint. Two modes cover both shapes —
  #       invalid material, and a simulated gpg parse failure.
  st_key_case "a downloaded key that cannot be parsed is refused as invalid, not as a wrong key" 1 "x86_64" \
    invalid "could not validate the downloaded release signing key" "NOT the release key"
  st_key_case "a gpg parse failure on the downloaded key is a validation refusal, not a wrong key" 1 "x86_64" \
    gpg-fail "could not validate the downloaded release signing key" "NOT the release key"

  # ⚠ PUB-WITHOUT-PRIMARY-FPR: a key file with a `pub` record but NO primary
  # `fpr` — only a subkey `fpr` follows. The old two-line awk parser printed
  # `1\n\n` (count, then empty fpr), command substitution stripped the trailing
  # newlines to `1`, and the split read pub_count=1 with an EMPTY fingerprint —
  # which then compared unequal to EXPECTED_KEY_FP and fell through to the
  # WRONG-fingerprint diagnostic. The single-line `pub_count|fpr` delimiter
  # encoding must instead refuse as INVALID with `parsed fingerprint: none`.
  # The subkey fpr must NOT stand in for the missing primary fpr. The helper
  # asserts zero CONTROL_IMPORT/CONTROL_VERIFY/SUDO/MUTATED records.
  st_key_case "a key with a pub but no primary fpr is refused as invalid with fingerprint: none" 1 "x86_64" \
    pub-no-fpr "could not validate the downloaded release signing key (gpg exit 0, parsed fingerprint: none)" \
    "NOT the release key"
  # …and the fingerprint refusal must STILL fire when the key downloads fine and
  # parses to a different fingerprint. That is the wrong-key case above; these
  # together are what make "one refusal, two spellings" impossible to reintroduce.

  # 2a'''''. THE KEY IS ACTUALLY DOWNLOADED AND VERIFIED. `install_rpm` names
  #         `$key` and reads it with `gpg`; if the `curl` that fills it goes
  #         missing the fingerprint check runs against nothing and refuses
  #         EVERY install — MEASURED on the v0.2.2 release run, where all 52
  #         cases stayed green because the old `gpg` stub answered a constant.
  #         This case's stub derives its answer from the file the script was
  #         supposed to write, and additionally pins the exact request count
  #         and the KEY_CURL → GPG → SUDO → MUTATED ordering: one key request,
  #         validation after it, one privileged operation after validation.
  st_key_fetch_case "the release key is downloaded, verified, then imported once" "x86_64" \
    "Key fingerprint verified"
  st_key_fetch_case "the verified install verifies in the isolated keyring before one sudo" "x86_64" \
    "Package signature verified against the release key in an isolated keyring"

  # 2b. The escape hatches. `appimage` re-points the platform; an unknown value is
  #     refused rather than ignored, because a typo'd FORCE that silently did
  #     nothing would install the thing the user was trying to avoid.
  st_case "FULCRUM_FORCE=appimage installs the AppImage on an rpm host" 0 "x86_64" "Linux" "dnf" \
    "no root needed" "FULCRUM_FORCE=appimage"
  st_case "FULCRUM_FORCE=rpm still plans the rpm install" 0 "x86_64" "Linux" "dnf" \
    "sudo" "FULCRUM_FORCE=rpm"
  st_case "an unknown FULCRUM_FORCE is refused" 1 "x86_64" "Linux" "dnf" \
    "is not understood" "FULCRUM_FORCE=nonsense"

  # 2c. THE FORCE OVERRIDE ON A REAL RUN. `FULCRUM_FORCE=rpm` bypasses ONLY
  #     package verification: key download, GPG validation, and the fingerprint
  #     comparison still run and still refuse. The warned bypass prints its
  #     warning before the one privileged operation, performs exactly one
  #     installer operation (no duplicate dispatch), and never claims the
  #     package was verified. The key-refusal cases below run under BOTH the
  #     normal and the forced environment for the same reason.
  st_key_fetch_case "FULCRUM_FORCE=rpm warns and installs once without verifying" "x86_64" \
    "WARNING: FULCRUM_FORCE=rpm bypasses RPM package verification" "FULCRUM_FORCE=rpm"
  st_key_case "FULCRUM_FORCE=rpm still refuses a key that cannot be DOWNLOADED" 1 "x86_64" \
    download-fail "could not download the release signing key" "WARNING: FULCRUM_FORCE=rpm" "FULCRUM_FORCE=rpm"
  st_key_case "FULCRUM_FORCE=rpm still refuses an INVALID key" 1 "x86_64" \
    invalid "could not validate the downloaded release signing key" "WARNING: FULCRUM_FORCE=rpm" "FULCRUM_FORCE=rpm"
  st_key_case "FULCRUM_FORCE=rpm still refuses a gpg parse failure" 1 "x86_64" \
    gpg-fail "could not validate the downloaded release signing key" "WARNING: FULCRUM_FORCE=rpm" "FULCRUM_FORCE=rpm"
  st_key_case "FULCRUM_FORCE=rpm still refuses a WRONG fingerprint" 1 "x86_64" \
    wrong-key "the downloaded key is NOT the release key" "WARNING: FULCRUM_FORCE=rpm" "FULCRUM_FORCE=rpm"

  # 2d. THE COMPATIBILITY BOUNDARY AND THE CONTROLLED VERIFICATION MATRIX.
  #     Every case below runs a real (non-dry-run) rpm install against stub
  #     `rpm`/`rpmkeys` executables that record CONTROL_PROBE, CONTROL_IMPORT,
  #     CONTROL_VERIFY, KEY_CURL, PKG_CURL, GPG, SUDO and MUTATED separately
  #     from the privileged records. The stubs never delegate to host
  #     executables.
  #
  #   st_ctrl_case <label> <want-exit> <needle> <forbid> [env...]
  #
  # Controls (all optional, defaults shown):
  #   STUB_RPM_VERSION=6.1.0        answered by the stub `rpm -E '%{rpmversion}'`
  #   STUB_KEYRING_LOCKPATH=defined answered by `rpm -E '%{_keyring_lockpath}'`
  #                                 (`undefined` returns the literal macro)
  #   STUB_VERIFY_MODE=ok           controlled verification outcome:
  #                                 ok | fail | empty | garbage | digest-only |
  #                                 not-ok | contradictory | wrong-key
  #   STUB_IMPORT_FAIL=1            controlled import exits nonzero
  #   STUB_NO_RPMKEYS=1             whitelist: no rpmkeys stub is written
  #   STUB_NO_RPM=1                 whitelist: no rpm stub is written
  st_ctrl_case() {
    local label="$1" want="$2" needle="$3" forbid="$4"
    local extra=()
    if (( $# > 4 )); then extra=("${@:5}"); fi
    st_key_n=$((st_key_n + 1))
    local case_bin="$st_root/ctrl-$st_key_n-bin"
    local log="$st_root/ctrl-$st_key_n.log"
    : >"$log"
    rm -rf "$case_bin"; mkdir -p "$case_bin"

    cat >"$case_bin/uname" <<EOF
#!/usr/bin/env bash
case "\$1" in -m) echo x86_64 ;; -s) echo Linux ;; esac
EOF
    # Platform detection whitelist: dnf present, apt-get absent. `rpm` is written
    # separately below ONLY when the case allows it, so STUB_NO_RPM=1 cannot
    # pass because another stub answered. dnf stays present in every ctrl case:
    # platform detection selects rpm via dnf OR rpm, and the missing-tool cases
    # need dnf present AND rpm/rpmkeys absent.
    printf '#!/usr/bin/env bash\nexit 0\n' >"$case_bin/dnf"

    # The `rpm` stub answers the two compatibility probes and records every
    # invocation as CONTROL_PROBE. It never answers -Kv (that verb is gone).
    # STUB_NO_RPM=1 is read at CASE WRITE time from the case's extra env, so
    # the whitelist control actually removes the stub.
    local no_rpm=0 no_rpmkeys=0 e
    for e in ${extra[@]+"${extra[@]}"}; do
      [[ "$e" == "STUB_NO_RPM=1" ]] && no_rpm=1
      [[ "$e" == "STUB_NO_RPMKEYS=1" ]] && no_rpmkeys=1
    done
    if (( no_rpm == 0 )); then
      cat >"$case_bin/rpm" <<'EOF'
#!/usr/bin/env bash
printf 'CONTROL_PROBE %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
case "${1:-}" in
  -E)
    macro="${2:-}"
    case "$macro" in
      '%{rpmversion}') printf '%s\n' "${STUB_RPM_VERSION:-6.1.0}" ;;
      '%{_keyring_lockpath}')
        if [[ "${STUB_KEYRING_LOCKPATH:-defined}" == defined ]]; then
          printf '/controlled/fulcrum-keyring.lock\n'
        else
          printf '%%{_keyring_lockpath}\n'
        fi
        ;;
      *) printf '%%%s\n' "$macro" ;;
    esac
    exit 0
    ;;
esac
exit 0
EOF
    fi

    # The `rpmkeys` stub parses --define option/value pairs and recognizes
    # --import, --list, -K/--checksig, and -E/--eval. It records CONTROL_IMPORT
    # for imports and CONTROL_VERIFY for -K checks, and derives its verification
    # answer from STUB_VERIFY_MODE rather than from constants. It never
    # delegates to a host executable. STUB_NO_RPMKEYS=1 is read at CASE WRITE
    # time from the case's extra env, so the whitelist control actually
    # removes the stub.
    if (( no_rpmkeys == 0 )); then
      cat >"$case_bin/rpmkeys" <<'EOF'
#!/usr/bin/env bash
printf 'CONTROL_RPMKEYS %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
defs=()
mode=""
pkg=""
while (( $# > 0 )); do
  case "$1" in
    --define) defs+=("$2"); shift 2 ;;
    --import) mode=import; shift ;;
    --list)   mode=list; shift ;;
    -K|--checksig) mode=verify; shift ;;
    -E|--eval) mode=eval; shift ;;
    *) if [[ "$mode" == verify && -z "$pkg" ]]; then pkg="$1"; fi; shift ;;
  esac
done
# Record the selected definitions separately so cases can assert the exact
# lock-path set that was chosen for the probed RPM version.
for d in "${defs[@]}"; do
  printf 'CONTROL_DEFINE %s\n' "$d" >>"${STUB_LOG:-/dev/null}"
done
case "$mode" in
  import)
    printf 'CONTROL_IMPORT %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
    if [[ "${STUB_IMPORT_FAIL:-0}" == 1 ]]; then
      printf 'error: stubbed import failure\n' >&2
      exit 1
    fi
    exit 0
    ;;
  verify)
    printf 'CONTROL_VERIFY %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
    case "${STUB_VERIFY_MODE:-ok}" in
      ok)           printf '%s: digests signatures OK\n' "$pkg"; exit 0 ;;
      fail)         printf '%s: digests SIGNATURES NOT OK\n' "$pkg"; exit 1 ;;
      empty)        exit 0 ;;
      garbage)      printf 'something entirely unexpected\n'; exit 0 ;;
      digest-only)  printf '%s: digests OK\n' "$pkg"; exit 0 ;;
      not-ok)       printf '%s: digests SIGNATURES NOT OK\n' "$pkg"; exit 0 ;;
      contradictory) printf '%s: digests signatures OK\n%s: digests signatures NOT OK\n' "$pkg" "$pkg"; exit 0 ;;
      wrong-key)    printf '%s: digests SIGNATURES NOT OK\n' "$pkg"; exit 1 ;;
      nonzero-empty) exit 1 ;;
      nonzero-garbage) printf 'something entirely unexpected\n'; exit 1 ;;
      nonzero-embedded-not-ok) printf '%s: digests SIGNATURES NOT OK unexpected\n' "$pkg"; exit 1 ;;
      *)            printf 'unknown STUB_VERIFY_MODE\n' >&2; exit 2 ;;
    esac
    ;;
  list) exit 0 ;;
  eval) exit 1 ;;
esac
exit 0
EOF
    fi

    # `curl`: the KEY request is recognized by its FINAL URL argument — exactly
    # STUB_KEY_URL. Package downloads are logged separately as PKG_CURL and are
    # NOT counted as key requests. The downloaded key's CONTENT is the case's
    # fixture token; the stub `gpg` below derives its fingerprint from these
    # bytes, so an absent download can never satisfy a wrong-key refusal.
    cat >"$case_bin/curl" <<'EOF'
#!/usr/bin/env bash
url="${@: -1}"
if [[ -n "${STUB_KEY_URL:-}" && "$url" == "$STUB_KEY_URL" ]]; then
  printf 'KEY_CURL %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
  if [[ "${STUB_KEY_CURL_FAIL:-0}" == 1 ]]; then
    printf 'curl: (6) could not resolve host (stubbed)\n' >&2
    exit 6
  fi
  dest="" prev=""
  for arg in "$@"; do
    [[ "$prev" == "-o" ]] && dest="$arg"
    prev="$arg"
  done
  [[ -n "$dest" ]] && printf '%s\n' "${STUB_KEY_FIXTURE:-}" >"$dest"
  exit 0
fi
printf 'PKG_CURL %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
dest="" prev=""
for arg in "$@"; do
  [[ "$prev" == "-o" ]] && dest="$arg"
  prev="$arg"
done
[[ -n "$dest" ]] && printf 'stub payload\n' >"$dest"
exit 0
EOF
    # `gpg`: derives its answer from the named key file. A MISSING or EMPTY
    # file prints no fpr record (validation refusal); STUB_GPG_FAIL=1 simulates
    # a parse failure (exit 2); otherwise the fixture token selects the
    # fingerprint. The EXPECTED fingerprint comes from the environment.
    cat >"$case_bin/gpg" <<'EOF'
#!/usr/bin/env bash
printf 'GPG %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
key=""
for arg in "$@"; do key="$arg"; done
if [[ -z "$key" || ! -s "$key" ]]; then
  exit 0
fi
if [[ "${STUB_GPG_FAIL:-0}" == 1 ]]; then
  printf 'gpg: stubbed parse failure\n' >&2
  exit 2
fi
content="$(cat "$key")"
case "$content" in
  *EXPECTED*)
    printf 'pub:u:2048:1:STUBKEYID:0:0::u:::scESC::+\n'
    printf 'fpr:::::::::%s:\n' "${STUB_EXPECTED_FP:-}" ;;
  *WRONG*)
    printf 'pub:u:2048:1:STUBKEYID:0:0::u:::scESC::+\n'
    printf 'fpr:::::::::0000000000000000000000000000000000000000:\n' ;;
  *TWO-PRIMARY*)
    # A key file carrying TWO primary keys: the first fpr is EXPECTED (so a
    # first-fpr-only parser would accept it), the second primary key is a
    # different, unvalidated key. The single-primary-key guard must refuse.
    printf 'pub:u:2048:1:FIRSTKEY:0:0::u:::scESC::+\n'
    printf 'fpr:::::::::%s:\n' "${STUB_EXPECTED_FP:-}"
    printf 'sub:u:2048:1:SUBKEY1:0:0::::::+\n'
    printf 'fpr:::::::::1111111111111111111111111111111111111111:\n'
    printf 'pub:u:2048:1:SECONDKEY:0:0::u:::scESC::+\n'
    printf 'fpr:::::::::2222222222222222222222222222222222222222:\n'
    printf 'sub:u:2048:1:SUBKEY2:0:0::::::+\n'
    printf 'fpr:::::::::3333333333333333333333333333333333333333:\n' ;;
  *PUB-NO-FPR*)
    # A key file with a PRIMARY `pub` record but NO primary `fpr` — only a
    # subkey `fpr` follows. The old two-line parser collapsed `1\n\n` through
    # command substitution into `1`, read pub_count=1 with an empty fingerprint,
    # and fell through to the WRONG-fingerprint diagnostic. The single-line
    # delimiter encoding must instead refuse as INVALID with
    # `parsed fingerprint: none`. The subkey fpr must NOT stand in for the
    # missing primary fpr.
    printf 'pub:u:2048:1:STUBKEYID:0:0::u:::scESC::+\n'
    printf 'sub:u:2048:1:SUBKEY1:0:0::::::+\n'
    printf 'fpr:::::::::1111111111111111111111111111111111111111:\n' ;;
  *)          : ;;  # unparseable material: no pub/fpr records
esac
exit 0
EOF
    # `sudo` records the ONE privileged operation and its mutation; it never
    # executes a host command. Two records for one operation: SUDO is the
    # invocation, MUTATED is the side effect every refusal case must forbid.
    cat >"$case_bin/sudo" <<'EOF'
#!/usr/bin/env bash
printf 'SUDO %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
printf 'MUTATED %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
exit 0
EOF
    for t in install hdiutil ditto; do
      cat >"$case_bin/$t" <<'EOF'
#!/usr/bin/env bash
printf 'MUTATED %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
exit 0
EOF
    done
    for t in bash mktemp find awk tr sed cat dirname basename rm mkdir printf chmod rmdir env grep; do
      local p
      p="$(command -v "$t" 2>/dev/null || true)"
      [[ -n "$p" ]] && ln -sf "$p" "$case_bin/$t"
    done
    chmod +x "$case_bin"/* 2>/dev/null || true

    local out got=0
    out="$(env STUB_LOG="$log" PATH="$case_bin" FULCRUM_VERSION="$STUB_VERSION" \
      STUB_KEY_URL="$KEY_URL" STUB_EXPECTED_FP="$EXPECTED_KEY_FP" \
      STUB_KEY_FIXTURE="EXPECTED" STUB_KEY_CURL_FAIL=0 STUB_GPG_FAIL=0 \
      ${extra[@]+"${extra[@]}"} bash "$0" 2>&1)" || got=$?
    rm -rf "$case_bin"

    local fail_msg="" f
    if [[ "$got" != "$want" ]]; then
      fail_msg="wanted exit $want, got $got"
    elif [[ -n "$needle" ]] && [[ "$out" != *"$needle"* ]]; then
      fail_msg="output lacked $needle"
    elif [[ -n "$forbid" ]] && [[ "$out" == *"$forbid"* ]]; then
      fail_msg="output contained the forbidden $forbid"
    fi

    # Every refusal must record zero SUDO/MUTATED; a success must record
    # exactly one of each. Counts are zero-match-safe.
    local sudo_n mut_n
    sudo_n="$(st_count "$log" SUDO)"
    mut_n="$(st_count "$log" MUTATED)"
    if [[ -z "$fail_msg" ]]; then
      if [[ "$want" == 0 ]]; then
        if [[ "$sudo_n" != 1 || "$mut_n" != 1 ]]; then
          fail_msg="a success must perform exactly one privileged operation (SUDO: $sudo_n, MUTATED: $mut_n)"
        fi
      else
        if [[ "$sudo_n" != 0 || "$mut_n" != 0 ]]; then
          fail_msg="a refusal must not mutate (SUDO: $sudo_n, MUTATED: $mut_n)"
        fi
      fi
    fi
    if [[ -n "$fail_msg" ]]; then
      printf 'FAIL %s (%s)\n%s\n' "$label" "$fail_msg" "$out"
      st_log_dump "$log"
      st_fail=$((st_fail + 1)); return
    fi
    printf 'ok   %s\n' "$label"
  }

  # st_ctrl_defs_case <label> <env1> <env2> <lockpath:present|absent> <macro>
  # Runs a real rpm install with the given environment and asserts on the
  # CONTROL_DEFINE records in the per-case log. This is the NON-VACUOUS
  # version-selection test: it inspects the log, not just the exit code.
  #
  #   lockpath=present  the named macro MUST appear as a CONTROL_DEFINE with
  #                     an isolated $TMP path (RPM 6.1 selects it)
  #   lockpath=absent   the named macro MUST NOT appear in any CONTROL_DEFINE
  #                     (RPM 4.20/6.0 do not define it)
  #
  # In ALL cases the common isolated definitions (_keyring fs, _keyringpath,
  # _rpmlock_path) and the _pkgverify_level signature policy MUST be present.
  st_ctrl_defs_case() {
    local label="$1" env1="$2" env2="$3" lockpath_want="$4" macro="$5"
    st_key_n=$((st_key_n + 1))
    local case_bin="$st_root/defs-$st_key_n-bin"
    local log="$st_root/defs-$st_key_n.log"
    : >"$log"
    rm -rf "$case_bin"; mkdir -p "$case_bin"

    cat >"$case_bin/uname" <<'EOF'
#!/usr/bin/env bash
case "$1" in -m) echo x86_64 ;; -s) echo Linux ;; esac
EOF
    printf '#!/usr/bin/env bash\nexit 0\n' >"$case_bin/dnf"

    cat >"$case_bin/rpm" <<'EOF'
#!/usr/bin/env bash
printf 'CONTROL_PROBE %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
case "${1:-}" in
  -E)
    macro="${2:-}"
    case "$macro" in
      '%{rpmversion}') printf '%s\n' "${STUB_RPM_VERSION:-6.1.0}" ;;
      '%{_keyring_lockpath}')
        if [[ "${STUB_KEYRING_LOCKPATH:-defined}" == defined ]]; then
          printf '/controlled/fulcrum-keyring.lock\n'
        else
          printf '%%{_keyring_lockpath}\n'
        fi
        ;;
      *) printf '%%%s\n' "$macro" ;;
    esac
    exit 0
    ;;
esac
exit 0
EOF

    cat >"$case_bin/rpmkeys" <<'EOF'
#!/usr/bin/env bash
printf 'CONTROL_RPMKEYS %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
defs=(); mode=""; pkg=""
while (( $# > 0 )); do
  case "$1" in
    --define) defs+=("$2"); shift 2 ;;
    --import) mode=import; shift ;;
    --list)   mode=list; shift ;;
    -K|--checksig) mode=verify; shift ;;
    -E|--eval) mode=eval; shift ;;
    *) if [[ "$mode" == verify && -z "$pkg" ]]; then pkg="$1"; fi; shift ;;
  esac
done
for d in "${defs[@]}"; do
  printf 'CONTROL_DEFINE %s\n' "$d" >>"${STUB_LOG:-/dev/null}"
done
case "$mode" in
  import) printf 'CONTROL_IMPORT %s\n' "$*" >>"${STUB_LOG:-/dev/null}"; exit 0 ;;
  verify)
    printf 'CONTROL_VERIFY %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
    printf '%s: digests signatures OK\n' "$pkg"; exit 0 ;;
  *) exit 0 ;;
esac
exit 0
EOF

    cat >"$case_bin/curl" <<'EOF'
#!/usr/bin/env bash
url="${@: -1}"
if [[ -n "${STUB_KEY_URL:-}" && "$url" == "$STUB_KEY_URL" ]]; then
  printf 'KEY_CURL %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
  dest="" prev=""
  for arg in "$@"; do [[ "$prev" == "-o" ]] && dest="$arg"; prev="$arg"; done
  [[ -n "$dest" ]] && printf 'EXPECTED\n' >"$dest"
  exit 0
fi
printf 'PKG_CURL %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
dest="" prev=""
for arg in "$@"; do [[ "$prev" == "-o" ]] && dest="$arg"; prev="$arg"; done
[[ -n "$dest" ]] && printf 'stub payload\n' >"$dest"
exit 0
EOF

    cat >"$case_bin/gpg" <<'EOF'
#!/usr/bin/env bash
printf 'GPG %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
key=""
for arg in "$@"; do key="$arg"; done
[[ -z "$key" || ! -s "$key" ]] && exit 0
printf 'pub:u:2048:1:STUBKEYID:0:0::u:::scESC::+\n'
printf 'fpr:::::::::%s:\n' "${STUB_EXPECTED_FP:-}"
exit 0
EOF

    cat >"$case_bin/sudo" <<'EOF'
#!/usr/bin/env bash
printf 'SUDO %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
printf 'MUTATED %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
exit 0
EOF
    for t in install hdiutil ditto; do
      cat >"$case_bin/$t" <<'EOF'
#!/usr/bin/env bash
printf 'MUTATED %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
exit 0
EOF
    done
    for t in bash mktemp find awk tr sed cat dirname basename rm mkdir printf chmod rmdir env grep; do
      local p
      p="$(command -v "$t" 2>/dev/null || true)"
      [[ -n "$p" ]] && ln -sf "$p" "$case_bin/$t"
    done
    chmod +x "$case_bin"/* 2>/dev/null || true

    local out got=0
    out="$(env STUB_LOG="$log" PATH="$case_bin" FULCRUM_VERSION="$STUB_VERSION" \
      STUB_KEY_URL="$KEY_URL" STUB_EXPECTED_FP="$EXPECTED_KEY_FP" \
      "$env1" "$env2" bash "$0" 2>&1)" || got=$?
    rm -rf "$case_bin"

    local fail_msg=""
    if [[ "$got" != 0 ]]; then
      fail_msg="wanted exit 0, got $got"
    fi

    # The lock-path macro assertion: present or absent, as the case requires.
    if [[ -z "$fail_msg" ]]; then
      if [[ "$lockpath_want" == "present" ]]; then
        if ! grep -q "^CONTROL_DEFINE ${macro} .*/fulcrum-keyring" "$log" 2>/dev/null; then
          fail_msg="expected CONTROL_DEFINE ${macro} with an isolated \$TMP path, but none was recorded"
        fi
      else
        if grep -q "^CONTROL_DEFINE ${macro} " "$log" 2>/dev/null; then
          fail_msg="CONTROL_DEFINE ${macro} must NOT be present for this RPM version, but was recorded"
        fi
      fi
    fi

    # Common isolated definitions must ALWAYS be present, regardless of version.
    if [[ -z "$fail_msg" ]]; then
      if ! grep -q '^CONTROL_DEFINE _keyring fs$' "$log" 2>/dev/null; then
        fail_msg="controlled definitions lack '_keyring fs'"
      elif ! grep -q '^CONTROL_DEFINE _keyringpath .*/fulcrum-keyring$' "$log" 2>/dev/null; then
        fail_msg="controlled definitions lack the isolated _keyringpath under \$TMP"
      elif ! grep -q '^CONTROL_DEFINE _rpmlock_path .*/fulcrum-rpm.lock$' "$log" 2>/dev/null; then
        fail_msg="controlled definitions lack the isolated _rpmlock_path under \$TMP"
      elif ! grep -q '^CONTROL_DEFINE _pkgverify_level signature$' "$log" 2>/dev/null; then
        fail_msg="controlled verification lacks --define _pkgverify_level signature"
      fi
    fi

    if [[ -n "$fail_msg" ]]; then
      printf 'FAIL %s (%s)\n%s\n' "$label" "$fail_msg" "$out"
      st_log_dump "$log"
      st_fail=$((st_fail + 1)); return
    fi
    printf 'ok   %s\n' "$label"
  }

  # Success on the default stub (RPM 6.1.0, lock macro defined): the controlled
  # sequence runs and exactly one privileged operation follows it.
  st_ctrl_case "a verified rpm installs under exactly one sudo" 0 \
    "Package signature verified against the release key in an isolated keyring" ""

  # Version-selected definitions: RPM 6.1+ selects _keyring_lockpath; RPM
  # 4.20/6.0 do not (the macro is undefined there). These cases assert the
  # exact CONTROL_DEFINE records the stub observed — the log assertions are
  # the point, not the exit code. A case that passes with empty needle/forbid
  # and never inspects the log is vacuous.
  st_ctrl_defs_case "RPM 6.1 selects the isolated _keyring_lockpath definition" \
    "STUB_RPM_VERSION=6.1.0" "STUB_KEYRING_LOCKPATH=defined" \
    "present" "_keyring_lockpath"
  st_ctrl_defs_case "RPM 4.20 does not select _keyring_lockpath" \
    "STUB_RPM_VERSION=4.20.1" "STUB_KEYRING_LOCKPATH=undefined" \
    "absent" "_keyring_lockpath"
  st_ctrl_defs_case "RPM 6.0 does not select _keyring_lockpath" \
    "STUB_RPM_VERSION=6.0.2" "STUB_KEYRING_LOCKPATH=undefined" \
    "absent" "_keyring_lockpath"

  # st_ctrl_defs_case <label> <env1> <env2> <lockpath:present|absent> <macro>
  # Runs a real rpm install and asserts on the CONTROL_DEFINE records in the
  # per-case log: the named macro must be present (with an isolated $TMP
  # path) or absent, AND the common isolated definitions (_keyring fs,
  # _keyringpath, _rpmlock_path) AND the _pkgverify_level signature policy
  # must always be present. This makes the version-selection test non-vacuous:
  # it inspects the log, not just the exit code.

  # The compatibility boundary: below 4.20 refuses BEFORE any download, with an
  # explicit diagnostic and zero privileged operations.
  st_ctrl_case "RPM 4.14 is refused as unsupported" 1 \
    "unsupported RPM version" "" "STUB_RPM_VERSION=4.14.3"
  st_ctrl_case "RPM 4.19 is refused as unsupported" 1 \
    "unsupported RPM version" "" "STUB_RPM_VERSION=4.19.1"
  st_ctrl_case "a malformed RPM version probe is refused" 1 \
    "unsupported RPM version" "" "STUB_RPM_VERSION=not-a-version"

  # ⚠ VERSION PARSER — dotted numeric versions with MORE than three components.
  # RPM releases record four-component versions (4.19.1.1 on fedora:40,
  # 4.16.1.3 on rockylinux:9/almalinux:9 — measured in the design doc). The
  # parser must accept the SHAPE (`major.minor` plus zero or more additional
  # `.numeric` components) and judge only major/minor against the policy:
  # these are well-formed numeric versions BELOW 4.20, so they must refuse with
  # the NUMERIC-UNSUPPORTED diagnostic — never the malformed-probe one.
  # The malformed case above (`not-a-version`) pins the other class.
  st_ctrl_case "RPM 4.19.1.1 (four components) is a numeric unsupported refusal, not malformed" 1 \
    "unsupported RPM version 4.19.1.1" "" "STUB_RPM_VERSION=4.19.1.1"
  st_ctrl_case "RPM 4.16.1.3 (four components) is a numeric unsupported refusal, not malformed" 1 \
    "unsupported RPM version 4.16.1.3" "" "STUB_RPM_VERSION=4.16.1.3"

  # A four-component numeric version ABOVE the boundary (6.1.0.1) must be
  # ACCEPTED by the parser and proceed — proving the parser uses major/minor
  # rather than rejecting the shape. The case asserts the full success path
  # (exit 0 and the verified-install message), not just that it got past the
  # version check.
  st_ctrl_case "RPM 6.1.0.1 (four components, above boundary) is accepted via major/minor" 0 \
    "Package signature verified against the release key in an isolated keyring" "" \
    "STUB_RPM_VERSION=6.1.0.1"

  # Missing tools fail closed: no rpmkeys, or no rpm, refuses with a
  # verification/setup diagnostic before any download or privileged operation.
  st_ctrl_case "a missing rpmkeys refuses verification" 1 \
    "required for controlled signature verification" "" "STUB_NO_RPMKEYS=1"
  st_ctrl_case "a missing rpm refuses verification" 1 \
    "required for controlled signature verification" "" "STUB_NO_RPM=1"

  # Controlled import failure is the setup refusal.
  st_ctrl_case "a failed controlled keyring import refuses" 1 \
    "keyring import failed" "" "STUB_IMPORT_FAIL=1"

  # Verification outcome matrix: every shape below must refuse with a semantic
  # diagnostic and zero SUDO/MUTATED records.
  st_ctrl_case "a nonzero verification status refuses" 1 \
    "Could not verify the package signature" "" "STUB_VERIFY_MODE=fail"
  st_ctrl_case "empty verification output with status 0 refuses" 1 \
    "summary was not a positive" "" "STUB_VERIFY_MODE=empty"
  st_ctrl_case "garbage verification output with status 0 refuses" 1 \
    "summary was not a positive" "" "STUB_VERIFY_MODE=garbage"
  st_ctrl_case "digest-only success refuses" 1 \
    "summary was not a positive" "" "STUB_VERIFY_MODE=digest-only"
  st_ctrl_case "SIGNATURES NOT OK with status 0 refuses" 1 \
    "summary was not a positive" "" "STUB_VERIFY_MODE=not-ok"
  st_ctrl_case "contradictory verification output refuses" 1 \
    "summary was not a positive" "" "STUB_VERIFY_MODE=contradictory"
  st_ctrl_case "a wrong-key signature refuses" 1 \
    "Could not verify the package signature" "" "STUB_VERIFY_MODE=wrong-key"

  # ⚠ FALSE-NEGATIVE DIAGNOSTIC: nonzero rpmkeys with EMPTY or GARBAGE stdout
  # must print ONLY the execution/verification failure, never the
  # unsigned/bad/wrong-key wording. The unsigned/bad/wrong-key diagnostic is
  # reserved for a RECOGNIZED NEGATIVE summary (final tokens `SIGNATURES
  # NOT OK`). These cases assert the forbidden diagnostic is absent and zero
  # privileged operations were performed.
  st_ctrl_case "nonzero with empty output prints only execution failure" 1 \
    "no recognizable verification summary" "unsigned, badly signed" "STUB_VERIFY_MODE=nonzero-empty"
  st_ctrl_case "nonzero with garbage output prints only execution failure" 1 \
    "no recognizable verification summary" "unsigned, badly signed" "STUB_VERIFY_MODE=nonzero-garbage"

  # ⚠ STRICT NEGATIVE PREDICATE: nonzero rpmkeys with output that EMBEDS the
  # phrase `SIGNATURES NOT OK` but does not END with it (final tokens are
  # `SIGNATURES NOT OK unexpected`) is NOT a recognized negative summary.
  # The old substring match (`[[ "$verify_out" == *"SIGNATURES NOT OK"* ]]`)
  # would have printed the unsigned/bad/wrong-key diagnostic. The strict
  # `rpm_verify_not_ok` predicate requires the final three tokens to be
  # exactly `SIGNATURES NOT OK`, so this must print ONLY the
  # execution/no-recognizable-summary diagnostic.
  st_ctrl_case "nonzero with embedded 'SIGNATURES NOT OK unexpected' prints only execution failure" 1 \
    "no recognizable verification summary" "unsigned, badly signed" "STUB_VERIFY_MODE=nonzero-embedded-not-ok"

  # ⚠ PRIVILEGED SHELL INTERPOLATION: the final `sudo sh -c` must pass the
  # key and package as POSITIONAL ARGUMENTS, never interpolate them into the
  # command string. A malicious FULCRUM_VERSION like `v0.2.1'; rm -rf ~; echo '
  # would inject commands into the root shell if the old form were used.
  # This case asserts: (1) the command string is CONSTANT, (2) the paths are
  # separate argv entries, (3) exactly one sudo invocation with both
  # privileged operations. Uses stubs only — never real sudo/sh execution.
  st_sudo_argv_case() {
    local label="$1"
    st_key_n=$((st_key_n + 1))
    local case_bin="$st_root/sudoargv-$st_key_n-bin"
    local log="$st_root/sudoargv-$st_key_n.log"
    : >"$log"
    rm -rf "$case_bin"; mkdir -p "$case_bin"

    cat >"$case_bin/uname" <<'EOF'
#!/usr/bin/env bash
case "$1" in -m) echo x86_64 ;; -s) echo Linux ;; esac
EOF
    printf '#!/usr/bin/env bash\nexit 0\n' >"$case_bin/dnf"

    cat >"$case_bin/rpm" <<'EOF'
#!/usr/bin/env bash
printf 'CONTROL_PROBE %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
case "${1:-}" in
  -E)
    macro="${2:-}"
    case "$macro" in
      '%{rpmversion}') printf '%s\n' "${STUB_RPM_VERSION:-6.1.0}" ;;
      '%{_keyring_lockpath}')
        if [[ "${STUB_KEYRING_LOCKPATH:-defined}" == defined ]]; then
          printf '/controlled/fulcrum-keyring.lock\n'
        else
          printf '%%{_keyring_lockpath}\n'
        fi
        ;;
      *) printf '%%%s\n' "$macro" ;;
    esac
    exit 0
    ;;
esac
exit 0
EOF

    cat >"$case_bin/rpmkeys" <<'EOF'
#!/usr/bin/env bash
printf 'CONTROL_RPMKEYS %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
defs=(); mode=""; pkg=""
while (( $# > 0 )); do
  case "$1" in
    --define) defs+=("$2"); shift 2 ;;
    --import) mode=import; shift ;;
    --list)   mode=list; shift ;;
    -K|--checksig) mode=verify; shift ;;
    -E|--eval) mode=eval; shift ;;
    *) if [[ "$mode" == verify && -z "$pkg" ]]; then pkg="$1"; fi; shift ;;
  esac
done
for d in "${defs[@]}"; do
  printf 'CONTROL_DEFINE %s\n' "$d" >>"${STUB_LOG:-/dev/null}"
done
case "$mode" in
  import) printf 'CONTROL_IMPORT %s\n' "$*" >>"${STUB_LOG:-/dev/null}"; exit 0 ;;
  verify)
    printf 'CONTROL_VERIFY %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
    printf '%s: digests signatures OK\n' "$pkg"; exit 0 ;;
  *) exit 0 ;;
esac
exit 0
EOF

    cat >"$case_bin/curl" <<'EOF'
#!/usr/bin/env bash
url="${@: -1}"
if [[ -n "${STUB_KEY_URL:-}" && "$url" == "$STUB_KEY_URL" ]]; then
  printf 'KEY_CURL %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
  dest="" prev=""
  for arg in "$@"; do [[ "$prev" == "-o" ]] && dest="$arg"; prev="$arg"; done
  [[ -n "$dest" ]] && printf 'EXPECTED\n' >"$dest"
  exit 0
fi
printf 'PKG_CURL %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
dest="" prev=""
for arg in "$@"; do [[ "$prev" == "-o" ]] && dest="$arg"; prev="$arg"; done
[[ -n "$dest" ]] && printf 'stub payload\n' >"$dest"
exit 0
EOF

    cat >"$case_bin/gpg" <<'EOF'
#!/usr/bin/env bash
printf 'GPG %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
key=""
for arg in "$@"; do key="$arg"; done
[[ -z "$key" || ! -s "$key" ]] && exit 0
printf 'pub:u:2048:1:STUBKEYID:0:0::u:::scESC::+\n'
printf 'fpr:::::::::%s:\n' "${STUB_EXPECTED_FP:-}"
exit 0
EOF

    # The `sudo` stub records each argv entry SEPARATELY so the case can
    # assert the command string is constant and paths are separate argv.
    cat >"$case_bin/sudo" <<'EOF'
#!/usr/bin/env bash
printf 'SUDO_ARGC %d\n' "$#" >>"${STUB_LOG:-/dev/null}"
i=1
for arg in "$@"; do
  printf 'SUDO_ARGV_%d %s\n' "$i" "$arg" >>"${STUB_LOG:-/dev/null}"
  i=$((i + 1))
done
printf 'SUDO %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
printf 'MUTATED %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
exit 0
EOF
    for t in install hdiutil ditto; do
      cat >"$case_bin/$t" <<'EOF'
#!/usr/bin/env bash
printf 'MUTATED %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
exit 0
EOF
    done
    for t in bash mktemp find awk tr sed cat dirname basename rm mkdir printf chmod rmdir env grep; do
      local p
      p="$(command -v "$t" 2>/dev/null || true)"
      [[ -n "$p" ]] && ln -sf "$p" "$case_bin/$t"
    done
    chmod +x "$case_bin"/* 2>/dev/null || true

    # A MALICIOUS version that would inject shell commands if interpolated.
    local malicious_version="v0.2.1'; touch /tmp/pwned-by-installer; echo '"
    local out got=0
    out="$(env STUB_LOG="$log" PATH="$case_bin" FULCRUM_VERSION="$malicious_version" \
      STUB_KEY_URL="$KEY_URL" STUB_EXPECTED_FP="$EXPECTED_KEY_FP" \
      bash "$0" 2>&1)" || got=$?
    rm -rf "$case_bin"

    local fail_msg=""
    if [[ "$got" != 0 ]]; then
      fail_msg="wanted exit 0, got $got"
    fi

    # The command string (argv[2] to sudo, i.e. the sh -c argument) must be
    # CONSTANT — it must not contain the malicious version or any path.
    if [[ -z "$fail_msg" ]]; then
      local cmd_string
      cmd_string="$(grep '^SUDO_ARGV_3 ' "$log" 2>/dev/null | sed 's/^SUDO_ARGV_3 //')"
      if [[ "$cmd_string" != *'rpmkeys --import "$1" && dnf install -y "$2"'* ]]; then
        fail_msg="the sh -c command string must be the constant 'rpmkeys --import \"\$1\" && dnf install -y \"\$2\"', got: $cmd_string"
      elif [[ "$cmd_string" == *"pwned"* ]] || [[ "$cmd_string" == *"rm -rf"* ]] || [[ "$cmd_string" == *"touch"* ]]; then
        fail_msg="the command string contains injected shell metacharacters: $cmd_string"
      fi
    fi

    # The paths must be separate argv entries (argv[4] and argv[5]).
    # ⚠ The package path legitimately CONTAINS the malicious version string
    #   (the filename is derived from FULCRUM_VERSION) — that is fine, because
    #   it is passed as a separate argv entry (data), not interpolated into
    #   the command string (source). The assertion is that the paths are
    #   separate argv entries, NOT that they don't contain metacharacters.
    if [[ -z "$fail_msg" ]]; then
      local key_arg pkg_arg
      key_arg="$(grep '^SUDO_ARGV_5 ' "$log" 2>/dev/null | sed 's/^SUDO_ARGV_5 //')"
      pkg_arg="$(grep '^SUDO_ARGV_6 ' "$log" 2>/dev/null | sed 's/^SUDO_ARGV_6 //')"
      if [[ "$key_arg" != *"fulcrum-rpm-key.asc"* ]]; then
        fail_msg="expected the key path as a separate argv entry, got: $key_arg"
      elif [[ "$pkg_arg" != *".rpm"* ]]; then
        fail_msg="expected the package path as a separate argv entry, got: $pkg_arg"
      fi
    fi

    # Exactly one sudo invocation.
    if [[ -z "$fail_msg" ]]; then
      local sudo_n
      sudo_n="$(st_count "$log" SUDO)"
      if [[ "$sudo_n" != 1 ]]; then
        fail_msg="expected exactly 1 sudo invocation, got $sudo_n"
      fi
    fi

    if [[ -n "$fail_msg" ]]; then
      printf 'FAIL %s (%s)\n%s\n' "$label" "$fail_msg" "$out"
      st_log_dump "$log"
      st_fail=$((st_fail + 1)); return
    fi
    printf 'ok   %s\n' "$label"
  }
  st_sudo_argv_case "the privileged command string is constant, paths are separate argv"

  # Ordering and isolation: on the success path the tagged records must appear
  # CONTROL_PROBE → PKG_CURL/KEY_CURL → GPG → CONTROL_IMPORT → CONTROL_VERIFY
  # → SUDO/MUTATED, with exactly one key request, exactly one controlled import,
  # exactly one controlled verification of exactly one package, and exactly one
  # privileged operation. The controlled definitions must contain the isolated
  # paths under $TMP and the signature policy, and no disabling flags.
  st_ctrl_order_case() {
    local label="$1"
    st_key_n=$((st_key_n + 1))
    local case_bin="$st_root/ord-$st_key_n-bin"
    local log="$st_root/ord-$st_key_n.log"
    : >"$log"
    # Write the same stub set as st_ctrl_case by invoking it in a mode that
    # only writes stubs: simplest is to replicate via a dry env run. Instead,
    # call st_ctrl_case's stub writer indirectly: run one success case with a
    # log we keep, then assert on it. We do this by temporarily pointing the
    # case at our own log through the STUB_LOG env override is not possible,
    # so we re-run the stub writer here directly.
    rm -rf "$case_bin"; mkdir -p "$case_bin"
    cat >"$case_bin/uname" <<'EOF'
#!/usr/bin/env bash
case "$1" in -m) echo x86_64 ;; -s) echo Linux ;; esac
EOF
    printf '#!/usr/bin/env bash\nexit 0\n' >"$case_bin/dnf"
    cat >"$case_bin/rpm" <<'EOF'
#!/usr/bin/env bash
printf 'CONTROL_PROBE %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
case "${1:-}" in
  -E)
    macro="${2:-}"
    case "$macro" in
      '%{rpmversion}') printf '%s\n' "${STUB_RPM_VERSION:-6.1.0}" ;;
      '%{_keyring_lockpath}')
        if [[ "${STUB_KEYRING_LOCKPATH:-defined}" == defined ]]; then
          printf '/controlled/fulcrum-keyring.lock\n'
        else
          printf '%%{_keyring_lockpath}\n'
        fi
        ;;
      *) printf '%%%s\n' "$macro" ;;
    esac
    exit 0
    ;;
esac
exit 0
EOF
    cat >"$case_bin/rpmkeys" <<'EOF'
#!/usr/bin/env bash
printf 'CONTROL_RPMKEYS %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
defs=(); mode=""; pkg=""
while (( $# > 0 )); do
  case "$1" in
    --define) defs+=("$2"); shift 2 ;;
    --import) mode=import; shift ;;
    --list)   mode=list; shift ;;
    -K|--checksig) mode=verify; shift ;;
    -E|--eval) mode=eval; shift ;;
    *) if [[ "$mode" == verify && -z "$pkg" ]]; then pkg="$1"; fi; shift ;;
  esac
done
for d in "${defs[@]}"; do
  printf 'CONTROL_DEFINE %s\n' "$d" >>"${STUB_LOG:-/dev/null}"
done
case "$mode" in
  import) printf 'CONTROL_IMPORT %s\n' "$*" >>"${STUB_LOG:-/dev/null}"; exit 0 ;;
  verify)
    printf 'CONTROL_VERIFY %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
    printf '%s: digests signatures OK\n' "$pkg"; exit 0 ;;
  *) exit 0 ;;
esac
EOF
    cat >"$case_bin/curl" <<'EOF'
#!/usr/bin/env bash
url="${@: -1}"
if [[ -n "${STUB_KEY_URL:-}" && "$url" == "$STUB_KEY_URL" ]]; then
  printf 'KEY_CURL %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
  dest="" prev=""
  for arg in "$@"; do [[ "$prev" == "-o" ]] && dest="$arg"; prev="$arg"; done
  [[ -n "$dest" ]] && printf 'EXPECTED\n' >"$dest"
  exit 0
fi
printf 'PKG_CURL %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
dest="" prev=""
for arg in "$@"; do [[ "$prev" == "-o" ]] && dest="$arg"; prev="$arg"; done
[[ -n "$dest" ]] && printf 'stub payload\n' >"$dest"
exit 0
EOF
    cat >"$case_bin/gpg" <<'EOF'
#!/usr/bin/env bash
printf 'GPG %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
key=""
for arg in "$@"; do key="$arg"; done
[[ -z "$key" || ! -s "$key" ]] && exit 0
# Emit a primary-key record (`pub`) AND its fingerprint (`fpr`): the
# installer's awk counts `pub` records and requires exactly one.
printf 'pub:u:2048:1:STUBKEYID:0:0::u:::scESC::+\n'
printf 'fpr:::::::::%s:\n' "${STUB_EXPECTED_FP:-}"
exit 0
EOF
    cat >"$case_bin/sudo" <<'EOF'
#!/usr/bin/env bash
printf 'SUDO %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
printf 'MUTATED %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
exit 0
EOF
    for t in install hdiutil ditto; do
      cat >"$case_bin/$t" <<'EOF'
#!/usr/bin/env bash
printf 'MUTATED %s\n' "$*" >>"${STUB_LOG:-/dev/null}"
exit 0
EOF
    done
    for t in bash mktemp find awk tr sed cat dirname basename rm mkdir printf chmod rmdir env grep; do
      local p
      p="$(command -v "$t" 2>/dev/null || true)"
      [[ -n "$p" ]] && ln -sf "$p" "$case_bin/$t"
    done
    chmod +x "$case_bin"/* 2>/dev/null || true

    local out got=0
    out="$(env STUB_LOG="$log" PATH="$case_bin" FULCRUM_VERSION="$STUB_VERSION" \
      STUB_KEY_URL="$KEY_URL" STUB_EXPECTED_FP="$EXPECTED_KEY_FP" \
      bash "$0" 2>&1)" || got=$?
    rm -rf "$case_bin"

    local fail_msg=""
    if [[ "$got" != 0 ]]; then
      fail_msg="wanted exit 0, got $got"
    elif ! st_order "$log" CONTROL_PROBE PKG_CURL KEY_CURL GPG CONTROL_IMPORT CONTROL_VERIFY SUDO MUTATED; then
      fail_msg="operations out of order (want CONTROL_PROBE → PKG_CURL/KEY_CURL → GPG → CONTROL_IMPORT → CONTROL_VERIFY → SUDO/MUTATED)"
    else
      # Exact counts: one key request, one import, one verify, one sudo/mutated.
      local kc pi cv sn mn
      kc="$(st_count "$log" KEY_CURL)"; pi="$(st_count "$log" CONTROL_IMPORT)"
      cv="$(st_count "$log" CONTROL_VERIFY)"; sn="$(st_count "$log" SUDO)"; mn="$(st_count "$log" MUTATED)"
      if [[ "$kc" != 1 ]]; then fail_msg="expected exactly 1 KEY_CURL, got $kc"
      elif [[ "$pi" != 1 ]]; then fail_msg="expected exactly 1 CONTROL_IMPORT, got $pi"
      elif [[ "$cv" != 1 ]]; then fail_msg="expected exactly 1 CONTROL_VERIFY, got $cv"
      elif [[ "$sn" != 1 || "$mn" != 1 ]]; then fail_msg="expected exactly one privileged operation (SUDO: $sn, MUTATED: $mn)"
      fi
    fi
    # Isolation: the controlled definitions must name the isolated paths under
    # $TMP and the signature policy, and must NOT contain disabling flags or
    # host keyring paths.
    if [[ -z "$fail_msg" ]]; then
      if ! grep -q '^CONTROL_DEFINE _keyring fs$' "$log"; then
        fail_msg="controlled definitions lack '_keyring fs'"
      elif ! grep -q '^CONTROL_DEFINE _keyringpath .*/fulcrum-keyring$' "$log"; then
        fail_msg="controlled definitions lack the isolated _keyringpath under \$TMP"
      elif ! grep -q '^CONTROL_DEFINE _rpmlock_path .*/fulcrum-rpm.lock$' "$log"; then
        fail_msg="controlled definitions lack the isolated _rpmlock_path under \$TMP"
      elif ! grep -q '^CONTROL_DEFINE _keyring_lockpath .*/fulcrum-keyring.lock$' "$log"; then
        fail_msg="RPM 6.1 case must select the isolated _keyring_lockpath"
      elif ! grep -q '^CONTROL_DEFINE _pkgverify_level signature$' "$log"; then
        fail_msg="controlled verification lacks --define _pkgverify_level signature"
      elif grep -qE '^CONTROL_(IMPORT|VERIFY) .*--nosignature|^CONTROL_(IMPORT|VERIFY) .*--nodigest|^CONTROL_(IMPORT|VERIFY) .*--verbose' "$log"; then
        fail_msg="controlled commands must not pass disabling or verbose flags"
      elif grep -qE '^CONTROL_(IMPORT|VERIFY) .*/usr/lib/sysimage/rpm' "$log"; then
        fail_msg="controlled commands must not use host keyring/lock paths"
      fi
    fi
    # Exactly one package argument on the verification command. The
    # CONTROL_RPMKEYS line carries the full argv; count the non-option
    # arguments that follow the -K verb.
    if [[ -z "$fail_msg" ]]; then
      local rk_line nargs
      rk_line="$(grep '^CONTROL_RPMKEYS ' "$log" | grep -- ' -K ' | head -1)"
      nargs="$(printf '%s\n' "$rk_line" | awk '{for(i=1;i<=NF;i++) if ($i=="-K") {c=0; for(j=i+1;j<=NF;j++) if ($j !~ /^--/) c++; print c; exit}}')"
      if [[ "$nargs" != 1 ]]; then
        fail_msg="controlled verification must name exactly one package, got '$nargs'"
      fi
    fi
    if [[ -n "$fail_msg" ]]; then
      printf 'FAIL %s (%s)\n%s\n' "$label" "$fail_msg" "$out"
      st_log_dump "$log"
      st_fail=$((st_fail + 1)); return
    fi
    printf 'ok   %s\n' "$label"
  }
  st_ctrl_order_case "the controlled sequence is ordered and isolated"

  # 3. No package manager at all → the AppImage, unrooted.
  st_case "no package manager falls back to the AppImage" 0 "x86_64" "Linux" "" \
    "no root needed"

  # 4. macOS: refused, because no .dmg exists.
  st_case "macOS is refused — no .dmg is published" 1 "arm64" "Darwin" "" \
    "No macOS build is published yet"

  # 5. The arch gate refuses rather than guesses.
  st_case "an aarch64 host with no build is refused" 1 "aarch64" "Linux" "" \
    "no appimage build for aarch64"

  # 6. An unsupported OS refuses.
  st_case "an unsupported OS refuses" 1 "x86_64" "FreeBSD" "" \
    "unsupported platform"

  if (( st_fail )); then
    printf '\nself-test: %s case(s) FAILED — install.sh cannot be trusted on a platform it was not run on\n' "$st_fail" >&2
    exit 1
  fi
  printf 'self-test: all cases behaved (every platform branch is exercised)\n'
  exit 0
fi

# ─────────────────────────────────────────────────────────────────────────────
# `FULCRUM_FORCE` is resolved HERE, after every function is defined and before the
# dispatch: `force_appimage` re-points `$PLATFORM` and re-runs the install, so it
# has to run as a branch of the dispatch rather than being folded into the detection
# block above (which runs before the functions exist — see the note at the arch
# `case` about a call placed above its definition).
#
# ONE explicit if/elif/else dispatch: a force branch calls its installer EXACTLY
# ONCE and does not fall through to the platform `case` below. The previous
# shape let both force branches fall through, so `FULCRUM_FORCE=appimage`
# installed the AppImage TWICE and `FULCRUM_FORCE=rpm` planned the rpm install
# twice. The `FULCRUM_FORCE=rpm` preamble lives only in this top-level force
# branch; the detailed warned bypass lives inside `install_rpm`, so warnings are
# not duplicated. Unknown nonempty force values still refuse.
# ─────────────────────────────────────────────────────────────────────────────
if [[ "$FORCE" == "appimage" ]]; then
  force_appimage
elif [[ "$FORCE" == "rpm" && "$PLATFORM" == "rpm" ]]; then
  say "FULCRUM_FORCE=rpm — installing despite the signature state. In-app updates"
  say "will fail on this host until the release is re-cut with TAURI_SIGNING_RPM_KEY set."
  install_rpm
elif [[ -n "$FORCE" ]]; then
  die "FULCRUM_FORCE='$FORCE' is not understood — use 'appimage' or 'rpm'"
else
  case "$PLATFORM" in
    deb)      install_deb ;;
    appimage) install_appimage ;;
    rpm)      install_rpm ;;
    macos)    refuse_macos ;;
  esac
fi

((DRY_RUN)) || say ""
((DRY_RUN)) || say "Done. Open Fulcrum from your applications menu."