#!/usr/bin/env bash
#
# Tests for scripts/install.sh — the one-command installer.
#
# WHY THIS FILE EXISTS AND NOT ONLY `install.sh --self-test`:
#
# The premise mode inside install.sh drives the REAL script under stubbed
# platforms, which is the right shape and the right place for the platform
# matrix — those cases need the script's own detection code, so a copy would test
# the copy. What it CANNOT assert about itself is the two things this file adds,
# and both are properties of the harness rather than of the script:
#
#   1. A stubbed `--dry-run` must make ZERO network requests. install.sh's own
#      cases stub `curl` as a silent recorder, and a recorder answers 0 — so a
#      dry-run that grew a real download would pass there while only an exit code
#      and a substring were checked. This file stubs `curl` as a FAILURE and
#      asserts the script never reaches it, which is the only way "dry-run
#      touches nothing" is a tested claim rather than a documented one.
#      (And it is a real property, not a hypothetical: an UNPINNED `--dry-run`
#      does make one request — the `/releases/latest` redirect lookup — because
#      the asset names carry the version. A pinned FULCRUM_VERSION makes none.)
#
#   2. The premise mode must actually RUN. A `--self-test` that exited 0 having
#      matched no case is the permanently-green instrument this repo keeps
#      recording, so case 8 counts the `ok` lines and refuses a zero.
#
# TWO MORE THINGS THIS FILE PINS THAT THE PREMISE MODE CANNOT, because both are
# mistakes this script made while being written and each was invisible from
# inside it:
#
#   3. The rpm refusal must name a WORKING asset. It builds its advice from a
#      literal `amd64`, not from `$ASSET_ARCH` — which is deliberately empty on
#      that branch — so the first version printed `Fulcrum_0.2.1_.AppImage`, a
#      404 in the middle of the one piece of advice the refusal exists to give.
#   4. An aarch64 host must be REFUSED, not handed the amd64 AppImage. A
#      wildcard arch arm passed the exit-code check while downloading a binary
#      the host cannot execute: the status was right and the behaviour was wrong.
#
# NO NETWORK, NO SUDO, NO REAL INSTALL. Every command that could mutate the
# machine is replaced by a recorder on PATH; the script under test never sees
# `/usr/bin` at all, so a regression cannot install a package from a test run.
#
# Plain bash, same convention as check-versions.test.sh and
# check-temp-dir-census.test.sh, and the same CI bar: this runs in CI alongside
# the Rust and frontend suites.
set -euo pipefail

test_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
install_script="$test_dir/install.sh"

if [[ ! -f "$install_script" ]]; then
  echo "FATAL: $install_script does not exist — implement it before running these tests." >&2
  exit 1
fi

failures=0
tmp_root="$(mktemp -d)"
trap 'rm -rf "$tmp_root"' EXIT

pass() { printf 'ok   %s\n' "$1"; }
fail() { printf 'FAIL %s\n' "$1"; failures=$((failures + 1)); }

# ---------------------------------------------------------------------------
# run_case <arch> <os> <managers-present> <env-assignments...> -- <args...>
#
# The manager list is a WHITELIST, not a blacklist, and that is load-bearing: a
# stub dir that merely omitted `apt-get` would inherit the HOST's `dnf`, and a
# case meant to exercise the AppImage fallback would silently exercise the rpm
# branch instead. Nothing from the host is on PATH.
# ---------------------------------------------------------------------------
case_n=0
run_case() {
  local arch="$1" os="$2" present="$3"
  shift 3
  local envs=()
  while [[ "${1:-}" != "--" ]]; do envs+=("$1"); shift; done
  shift # the --
  local args=("$@")

  case_n=$((case_n + 1))
  local cbin="$tmp_root/case-$case_n"
  local log="$tmp_root/case-$case_n.log"
  : >"$log"
  rm -rf "$cbin"; mkdir -p "$cbin"

  cat >"$cbin/uname" <<EOF
#!/usr/bin/env bash
case "\$1" in -m) echo "$arch" ;; -s) echo "$os" ;; esac
EOF
  local m
  for m in apt-get dnf rpm; do
    case " $present " in *" $m "*) printf '#!/usr/bin/env bash\nexit 0\n' >"$cbin/$m" ;; esac
  done
  # `rpm` ANSWERS the two compatibility probes (`-E '%{rpmversion}'` and
  # `-E '%{_keyring_lockpath}'`) when the case has any rpm-family manager,
  # because a real rpm run probes compatibility before downloading. A plain
  # recorder's empty output would make the version probe unparseable and drive
  # the case into the compatibility refusal. The stub never answers -Kv: that
  # verb is gone from the installer. Gated on the same whitelist for the same
  # reason install.sh's is: presence on PATH is what platform detection reads.
  case " $present " in
    *" rpm "* | *" dnf "*)
      cat >"$cbin/rpm" <<'EOF'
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

  # `curl` FAILS rather than records. This is the difference between this file
  # and install.sh's own premise mode, and the reason both exist.
  cat >"$cbin/curl" <<EOF
#!/usr/bin/env bash
printf 'CURL %s\n' "\$*" >>"$log"
printf 'curl: (7) refused by the test harness — install.sh --dry-run must not use the network\n' >&2
exit 7
EOF
  # `rpmkeys` and `gpg` are hermetic stubs so a real-run case can never reach
  # a host executable: rpmkeys records CONTROL_IMPORT/CONTROL_VERIFY and
  # answers from STUB_VERIFY_MODE; gpg records GPG and derives its fingerprint
  # from the downloaded key file. Neither delegates to the host.
  cat >"$cbin/rpmkeys" <<'EOF'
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
      *)            printf 'unknown STUB_VERIFY_MODE\n' >&2; exit 2 ;;
    esac
    ;;
  *) exit 0 ;;
esac
exit 0
EOF
  cat >"$cbin/gpg" <<'EOF'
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
  for t in sudo hdiutil ditto; do
    cat >"$cbin/$t" <<EOF
#!/usr/bin/env bash
printf 'MUTATED %s\n' "\$*" >>"$log"
exit 0
EOF
  done
  # `install` is a recorder that emits MUTATED, so an accidental real-run
  # AppImage case cannot mutate the host even if one is added later.
  cat >"$cbin/install" <<EOF
#!/usr/bin/env bash
printf 'MUTATED %s\n' "\$*" >>"$log"
exit 0
EOF

  for t in bash mktemp find awk tr sed cat dirname basename rm mkdir printf \
           chmod rmdir env; do
    local p
    p="$(command -v "$t" 2>/dev/null || true)"
    [[ -n "$p" ]] && ln -sf "$p" "$cbin/$t"
  done

  chmod +x "$cbin"/* 2>/dev/null || true

  local out got=0
  out="$(env -u FULCRUM_VERSION "${envs[@]}" \
    PATH="$cbin" STUB_LOG="$log" \
    bash "$install_script" "${args[@]}" 2>&1)" || got=$?

  RUN_CASE_EXIT="$got"
  RUN_CASE_OUT="$out"
  RUN_CASE_LOG="$log"
}

expect_exit() { # <label> <want>
  if [[ "$RUN_CASE_EXIT" == "$2" ]]; then pass "$1 (exit $2)"
  else fail "$1 (wanted exit $2, got $RUN_CASE_EXIT)
$RUN_CASE_OUT"; fi
}
expect_has() { # <label> <needle>
  if [[ "$RUN_CASE_OUT" == *"$2"* ]]; then pass "$1"
  else fail "$1 (output lacked: $2)
$RUN_CASE_OUT"; fi
}
expect_lacks() { # <label> <forbidden>
  if [[ "$RUN_CASE_OUT" == *"$2"* ]]; then
    fail "$1 (output contained the forbidden: $2)
$RUN_CASE_OUT"
  else pass "$1"; fi
}
expect_no_network() { # <label>
  if grep -q '^CURL ' "$RUN_CASE_LOG" 2>/dev/null; then
    fail "$1
$(grep '^CURL ' "$RUN_CASE_LOG" | head -3)"
  else pass "$1"; fi
}
expect_no_mutation() { # <label>
  if grep -q '^MUTATED ' "$RUN_CASE_LOG" 2>/dev/null; then
    fail "$1
$(grep '^MUTATED ' "$RUN_CASE_LOG" | head -3)"
  else pass "$1"; fi
}

# A version that is definitely released, so no case depends on the network.
V=v0.2.1

printf 'install.sh tests (stubbed platforms, no network, no sudo)\n\n'

# --- 1. deb: the path that installs. ----------------------------------------
run_case x86_64 Linux "apt-get" "FULCRUM_VERSION=$V" -- --dry-run
expect_exit "deb host --dry-run exits 0" 0
expect_has "deb host --dry-run names the deb asset" "Fulcrum_${V#v}_amd64.deb"
expect_has "deb host --dry-run imports no key" "No signing key is needed"
expect_no_mutation "deb host --dry-run mutates nothing"
expect_no_network "deb host --dry-run makes no network request"

# --- 2. AppImage: the fallback, and it must not need root. -------------------
# Whitelisted empty on purpose: on a real Debian runner the presence of
# `apt-get` would take this down the deb branch and the case would pass for the
# wrong reason.
run_case x86_64 Linux "" "FULCRUM_VERSION=$V" -- --dry-run
expect_exit "a host with no package manager falls back to the AppImage" 0
expect_has "the fallback installs into ~/.local/bin" ".local/bin/fulcrum"
expect_has "the fallback needs no root" "no root needed"
expect_no_network "the AppImage fallback makes no network request"

# --- 3. rpm: the branch that installs, and it must VERIFY first. -------------
# Three things have to be true of the plan, and each is a failure mode on its own:
# it must verify the PACKAGE against the release key in an isolated keyring
# (an unsigned rpm installs fine and then fails every in-app update), it must
# check the KEY's fingerprint before importing it (otherwise the import is
# ceremonial), and it must ask for the password ONCE rather than once per
# privileged command. The dry-run is PLAN-ONLY: it prints the planned
# downloads, probes, controlled import/verification, fingerprint check, and
# the final sudo — and executes none of them.
run_case x86_64 Linux "dnf" "FULCRUM_VERSION=$V" -- --dry-run
expect_exit "an rpm host plans an install" 0
expect_has "the plan names the x86_64 rpm asset" "Fulcrum-${V#v}-1.x86_64.rpm"
expect_has "the plan is plan-only: controlled verification, not rpm -Kv" "rpmkeys -K"
expect_has "the plan verifies the key fingerprint before importing" "6FD50559C91CE60F3EF724E2C0201B3ADBC3BF4C"
expect_has "the plan asks for the password once" "sudo"
# ONE sudo, and the assertion is a COUNT rather than a substring: the combined
# `sudo sh -c "rpmkeys --import … && dnf install …"` IS the one-sudo shape, so a
# `expect_lacks` on that string would forbid the very thing being pinned.
sudo_count="$(printf '%s\n' "$RUN_CASE_OUT" | grep -c 'sudo' || true)"
if [[ "$sudo_count" == "1" ]]; then pass "the plan asks for the password exactly once"
else fail "the plan asks for the password exactly once (found $sudo_count 'sudo' mentions)
$RUN_CASE_OUT"; fi
expect_no_mutation "the rpm plan mutates nothing"
expect_no_network "the rpm plan makes no network request"

# --- 3b. The escape hatches. -------------------------------------------------
# `appimage` is the supported way off an unsigned rpm; an unknown value must be
# REFUSED rather than ignored, because a typo'd FORCE that silently did nothing
# would install the very thing the user was trying to avoid.
run_case x86_64 Linux "dnf" "FULCRUM_VERSION=$V" "FULCRUM_FORCE=appimage" -- --dry-run
expect_exit "FULCRUM_FORCE=appimage installs the AppImage on an rpm host" 0
expect_has "…and needs no root" "no root needed"
expect_lacks "…and does not touch dnf" "dnf install"

run_case x86_64 Linux "dnf" "FULCRUM_VERSION=$V" "FULCRUM_FORCE=rpm" -- --dry-run
expect_exit "FULCRUM_FORCE=rpm still plans the rpm install" 0
expect_has "…and says what it costs" "In-app updates"

run_case x86_64 Linux "dnf" "FULCRUM_VERSION=$V" "FULCRUM_FORCE=nonsense" -- --dry-run
expect_exit "an unknown FULCRUM_FORCE is refused" 1
expect_has "…and names the accepted values" "is not understood"

# --- 3c. Pinned dry-run is PLAN-ONLY: zero downloads, rpmkeys, GPG, keyring,
#         sudo, and mutation calls. The strongest proof is the stub logs, not
#         the printed plan text: curl FAILS here, so any download attempt
#         reddens the case, and the recorders assert no rpmkeys/GPG/sudo/MUTATED
#         record was written.
run_case x86_64 Linux "dnf" "FULCRUM_VERSION=$V" -- --dry-run
expect_exit "a pinned rpm --dry-run exits 0" 0
expect_no_network "a pinned rpm --dry-run makes no network request"
expect_no_mutation "a pinned rpm --dry-run mutates nothing"
if grep -qE '^(CONTROL_RPMKEYS|CONTROL_IMPORT|CONTROL_VERIFY|GPG) ' "$RUN_CASE_LOG" 2>/dev/null; then
  fail "a pinned rpm --dry-run never invokes rpmkeys or gpg
$(grep -E '^(CONTROL_RPMKEYS|CONTROL_IMPORT|CONTROL_VERIFY|GPG) ' "$RUN_CASE_LOG" | head -3)"
else
  pass "a pinned rpm --dry-run never invokes rpmkeys or gpg"
fi
if grep -q '^CURL ' "$RUN_CASE_LOG" 2>/dev/null; then
  fail "a pinned rpm --dry-run never downloads the package or key"
else
  pass "a pinned rpm --dry-run never downloads the package or key"
fi

# The forced dry-run is plan-only too: the warned bypass is printed as part of
# the plan, but no verification, download, or privileged operation runs.
# ⚠ FORCED DRY-RUN ACCURACY: the forced real path skips the compatibility
# probes, the controlled keyring import, and the controlled verification —
# so the forced dry-run must NOT print them either. It prints the package/key
# downloads, the fingerprint validation, the warned bypass, and the final
# privileged command. The old forced dry-run printed the full normal plan
# (probes, controlled import, controlled verification), which misdescribed
# what the forced path actually does.
run_case x86_64 Linux "dnf" "FULCRUM_VERSION=$V" "FULCRUM_FORCE=rpm" -- --dry-run
expect_exit "a forced pinned rpm --dry-run exits 0" 0
expect_no_network "a forced pinned rpm --dry-run makes no network request"
expect_no_mutation "a forced pinned rpm --dry-run mutates nothing"
if grep -qE '^(CONTROL_RPMKEYS|CONTROL_IMPORT|CONTROL_VERIFY|GPG) ' "$RUN_CASE_LOG" 2>/dev/null; then
  fail "a forced pinned rpm --dry-run never invokes rpmkeys or gpg
$(grep -E '^(CONTROL_RPMKEYS|CONTROL_IMPORT|CONTROL_VERIFY|GPG) ' "$RUN_CASE_LOG" | head -3)"
else
  pass "a forced pinned rpm --dry-run never invokes rpmkeys or gpg"
fi
# The forced plan must print the warned bypass and the fingerprint validation.
expect_has "a forced pinned rpm --dry-run prints the warned bypass" "WARNING: FULCRUM_FORCE=rpm bypasses RPM package verification"
expect_has "a forced pinned rpm --dry-run prints the fingerprint validation" "6FD50559C91CE60F3EF724E2C0201B3ADBC3BF4C"
# The forced plan must NOT print the steps the forced real path skips.
expect_lacks "a forced pinned rpm --dry-run omits the compatibility probes" "compatibility probes"
expect_lacks "a forced pinned rpm --dry-run omits the controlled keyring import" "fresh isolated keyring"
expect_lacks "a forced pinned rpm --dry-run omits the controlled verification" "rpmkeys -K <package>"

# --- 4. macOS: refused, because no .dmg is published. ------------------------
run_case arm64 Darwin "" "FULCRUM_VERSION=$V" -- --dry-run
expect_exit "macOS is refused — no .dmg exists" 1
expect_has "the macOS refusal says nothing is published" "No macOS build is published yet"
expect_lacks "the macOS refusal offers no dmg URL" "universal.dmg"
expect_no_network "the macOS refusal makes no network request"

# --- 5. THE ARCH GATE: refuse rather than hand over the wrong binary. --------
# `appimage:*` would match aarch64 and download an amd64 binary the host cannot
# execute — a failure at launch, far from the install that caused it. The exit
# code was RIGHT under that bug, which is why this case asserts the message.
run_case aarch64 Linux "" "FULCRUM_VERSION=$V" -- --dry-run
expect_exit "an aarch64 host is refused" 1
expect_has "the refusal names the arch" "no appimage build for aarch64"
expect_lacks "an aarch64 host is not handed an amd64 AppImage" "Fulcrum_${V#v}_amd64.AppImage"

run_case x86_64 FreeBSD "" "FULCRUM_VERSION=$V" -- --dry-run
expect_exit "an unsupported OS is refused" 1
expect_has "the refusal names the platform" "unsupported platform"

# --- 6. The dry-run flag never mutates, on the platform that installs. -------
# The strongest form: no recorder fired at all. `sudo` in particular must not be
# reached, because a dry-run that prompts for a password is the exact friction
# this script exists to remove.
run_case x86_64 Linux "apt-get" "FULCRUM_VERSION=$V" -- --dry-run
if grep -q 'sudo' "$RUN_CASE_LOG" 2>/dev/null; then
  fail "a deb --dry-run never reaches sudo"
else pass "a deb --dry-run never reaches sudo"; fi

# --- 7. An unpinned dry-run needs the network, and says so. ------------------
# Not a bug — the asset names carry the version, so there is nothing to print
# without resolving it — but it must be documented rather than surprising, and
# the refusal message has to name the escape hatch.
run_case x86_64 Linux "apt-get" -- --dry-run
expect_exit "an unpinned --dry-run fails when the network is refused" 1
expect_has "the message names the FULCRUM_VERSION escape hatch" "FULCRUM_VERSION"

# --- 8. The premise mode runs, PINNED. ---------------------------------------
# The self-test is invoked with a pinned FULCRUM_VERSION so no case can
# resolve `latest` over the network. The outer harness is where `curl` fails
# rather than records, so the pinned dry-run cases above are the proof of the
# no-network property — not the inner recorder-based self-test.
st_out="$(FULCRUM_VERSION="$V" "$install_script" --self-test 2>&1)" && st_rc=0 || st_rc=$?
st_ok="$(printf '%s\n' "$st_out" | grep -c '^ok  ' || true)"
if [[ "$st_rc" == 0 && "$st_ok" -ge 8 ]]; then
  pass "install.sh --self-test passes $st_ok cases"
else
  fail "install.sh --self-test (exit $st_rc, $st_ok ok-line(s); wanted exit 0 and >=8)
$st_out"
fi

printf '\n'
if (( failures )); then
  printf '%s test(s) FAILED\n' "$failures" >&2
  exit 1
fi
printf 'all install.sh tests passed\n'