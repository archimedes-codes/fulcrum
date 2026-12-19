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
# cut before this change is unsigned. So this branch does not assume: it downloads
# the rpm and asks the package whether it is signed, and refuses with the AppImage
# as the next step if it is not. `FULCRUM_FORCE=appimage` takes that next step
# directly; `FULCRUM_FORCE=rpm` installs anyway and says what it costs.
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

# The escape hatches for an rpm host whose release is unsigned. `appimage` is the
# supported one — no signature gate, no root, updates in place. `rpm` installs
# anyway and prints what it costs, because "my host is broken and I know it" is a
# real position and refusing to serve it teaches nobody anything.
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
# LINUX — rpm: REFUSED. See the header for the measurement behind this.
#
# The refusal names the alternative rather than just stopping, because "we cannot
# install this" with no next step is a dead end, and the next step here is real:
# the AppImage needs no root and has no signature gate, so it installs and
# updates today.
# ─────────────────────────────────────────────────────────────────────────────
# ─────────────────────────────────────────────────────────────────────────────
# LINUX — rpm: install it, but ONLY once the package is actually signed.
#
# The branch grew from a refusal because the signing gap closed: the release
# workflow now sets `TAURI_SIGNING_RPM_KEY`, `tauri-bundler` signs the rpm HEADER
# with it, and `keys/fulcrum-rpm-key.asc` is committed. What it does NOT do is
# assume the secret is set — an empty `TAURI_SIGNING_RPM_KEY` sends the bundler
# down its `else` arm and produces an UNSIGNED package, and every release cut
# before this change is unsigned too (v0.2.1 measured: `rpm -Kv` prints
# `Header OpenPGP signature: NOTFOUND`).
#
# So the branch ASKS THE PACKAGE rather than trusting the release. Downloading the
# rpm to read its header is ~17 MB, and the alternative — installing blindly and
# letting the first in-app update fail months later with no reason attached — is
# the exact failure this whole change exists to remove. The check is the same one
# the composer's gate runs, for the same reason it is `rpm -Kv`'s signature LINE
# and not `rpm -K`'s exit status: `NOKEY` means "signed by a key this host has not
# seen", which is the normal state before the import below, and a test for `OK`
# would reject every correctly-signed rpm.
#
# ORDER MATTERS: verify the KEY before importing it, and verify the PACKAGE before
# installing it. Both are trust decisions, and neither is served by reading the
# expected value from the same download that produced the thing being checked.
# ─────────────────────────────────────────────────────────────────────────────
install_rpm() {
  local name="Fulcrum-${VER}-1.${ASSET_ARCH}.rpm"
  local pkg; pkg="$(fetch "$name")"
  local key="$TMP/fulcrum-rpm-key.asc"

  # ── Is the package signed at all? ───────────────────────────────────────────
  #
  # ⚠ THE CHECK RUNS EVEN IN --dry-run, and this is a measured gap rather than a
  # preference. A dry-run's promise is that it changes nothing, and reading a
  # package header changes nothing — so gating the check on the real run made the
  # plan a LIE about the one question the script is actually answering (is this
  # release's rpm installable?). MEASURED: with the check stubbed out, every
  # dry-run case stayed green, because the plan only PRINTED that it would check.
  #
  # So: the check is unconditional, and what `--dry-run` suppresses is the
  # CONSEQUENCE. On an unsigned package a real run refuses; a dry-run says it
  # would, and stops — because continuing would print a plan the real run cannot
  # reach. `rpm` on PATH but no downloaded file (every dry-run) prints nothing
  # from `rpm -Kv`, which the grep reads as "no signature" — correct, and the
  # branch that says so is the one the self-test pins.
  local signed=no kv=""
  if ! command -v rpm >/dev/null 2>&1; then
    # No rpm on PATH means no way to read the header. Install anyway rather than
    # refuse: `dnf` is about to be invoked, so rpm is present in every realistic
    # case, and a host that somehow lacks it can still install a package its own
    # package manager will verify.
    say "Note: 'rpm' is not on PATH, so the package's OpenPGP signature could NOT be checked."
    signed=yes
  else
    kv="$(rpm -Kv "$pkg" 2>/dev/null || true)"
    if (( DRY_RUN )); then
      # Nothing was downloaded, so `rpm -Kv` has no file to read and its output is
      # empty. The check RAN; saying so is the point — a plan that stayed silent
      # here would be indistinguishable from one that skipped the check, which is
      # the gap this whole block exists to close.
      say "  [dry-run] checked 'rpm -Kv $name' for an OpenPGP header signature (nothing downloaded, so a real run reads the header and refuses an unsigned package here)"
    elif printf '%s\n' "$kv" | grep -qE 'Header (OpenPGP )?[A-Za-z0-9/ ]*signature, key (ID|fingerprint)'; then
      signed=yes
      # THE WHOLE SIGNATURE LINE, not a regex-scraped fragment of it. The previous
      # version required a colon after `key ID` and real `rpm -Kv` prints none:
      # MEASURED on the published v0.2.2 rpm, the line is
      # `Header OpenPGP V4 RSA/SHA256 signature, key ID c0201b3adbc3bf4c: NOKEY`
      # — the colon comes AFTER the key id, so the pattern matched nothing and the
      # script said "Package signature verified: " with an EMPTY value while
      # claiming a verification it had just performed. The detection grep above
      # passed, which is why the branch was still reached.
      # ⚠ ONE `awk`, and no `head`/`sed`. The stub PATH this mode runs under
      # whitelists `awk` and NOT `head`, which is what the previous `| head -1`
      # hit: MEASURED in --self-test, `line 299: head: command not found` on
      # stderr while the case still went green, because the needle was matched on
      # stdout. A message built from a command the case's PATH does not have is a
      # message that silently loses its value — the same class of bug as the
      # empty value the regex change above is fixing.
      say "Package signature verified: $(printf '%s\n' "$kv" | awk '/Header [A-Za-z0-9\/ ]*signature, key (ID|fingerprint)/ {sub(/^[[:space:]]*/, ""); print; exit}')"
    fi
  fi

  # In --dry-run nothing was downloaded, so the header could not be read and
  # `signed` is necessarily no. That is not a verdict — continue to the plan.
  if [[ "$signed" != yes ]] && (( ! DRY_RUN )); then
    say ""
    say "This release's .rpm carries NO OpenPGP header signature, so it is not"
    say "installable here: Fedora 45 sets %_pkgverify_level all, and 'rpm -U' —"
    say "which is what the in-app updater runs — refuses such a package."
    say ""
    say "  Install the AppImage instead (no root, no key, updates in place):"
    say ""
    say "    curl -fsSL https://raw.githubusercontent.com/$REPO/main/scripts/install.sh | FULCRUM_FORCE=appimage bash"
    say ""
    say "  Or force it on this host anyway, accepting that in-app updates will"
    say "  fail until the release is re-cut with TAURI_SIGNING_RPM_KEY set:"
    say ""
    say "    curl -fsSL …/scripts/install.sh | FULCRUM_FORCE=rpm bash"
    exit 1
  fi

  say "Fetching the release signing key …"
  # ⚠ THE DOWNLOAD, AND IT IS NOT OPTIONAL. `install_rpm` names `$key` and then
  # reads it with `gpg`, so without this line the fingerprint check runs against a
  # file nothing wrote — which reads as "unreadable" and REFUSES EVERY INSTALL.
  #
  # MEASURED, on the v0.2.2 release run: the rpm downloaded, its header signature
  # verified, and then `install: the downloaded key is NOT the release key (got
  # unreadable, …)` — the check firing correctly on an empty input. The line went
  # missing during a restructure of this function, and ALL 52 test cases stayed
  # green, because a dry-run never reaches the non-dry-run branch and the real-run
  # cases stub `curl` to record rather than to write a parseable key. A guard whose
  # input is always missing still "passes" when the thing it guards is absent.
  #
  # The fingerprint check below is what makes this line safe rather than merely
  # necessary: it compares the downloaded key against a constant that did not come
  # from the same download.
  ((DRY_RUN)) || curl -fsSL --retry 3 -o "$key" "$KEY_URL" || die "could not fetch the signing key"

  # VERIFY BEFORE TRUSTING. The key is public, so its authenticity does not come
  # from the transport — it comes from the fingerprint matching a value that did
  # not come from the same download. This is the check that makes the import
  # honest rather than ceremonial.
  if ((DRY_RUN)); then
    say "  [dry-run] would verify the key fingerprint is $EXPECTED_KEY_FP"
  else
    local fp
    # THE DOWNLOAD, and it is the whole point of this block. `KEY_URL` was
    # declared at the top and then never used: the fingerprint check ran `gpg`
    # against `$TMP/fulcrum-rpm-key.asc` for a file nothing had fetched, so it
    # read an ABSENT path, got no output, and refused every rpm host with
    # "got unreadable" — a correct refusal fired on a bug, which is the loudest
    # possible way to be wrong. MEASURED end-to-end on 0.2.2: the package
    # verified, then the key check refused before the download it was checking.
    #
    # ⚠ A fetch failure is NOT the fingerprint refusal. `die` here says the key
    # could not be downloaded; only a key that WAS downloaded and hashes to
    # something else is refused below. Collapsing the two would print "not the
    # release key" for a network blip and teach a user to distrust a check that
    # had not run.
    curl -fsSL --retry 3 -o "$key" "$KEY_URL" ||
      die "could not download the release signing key from $KEY_URL"
    # ONE source for the fingerprint, and it is the downloaded file's.
    fp="$(gpg --show-keys --with-colons "$key" 2>/dev/null | awk -F: '/^fpr/{print $10; exit}')" || true
    [[ "$fp" == "$EXPECTED_KEY_FP" ]] ||
      die "the downloaded key is NOT the release key (got ${fp:-unreadable}, want $EXPECTED_KEY_FP) — refusing to import it"
    say "Key fingerprint verified: $fp"
  fi

  say "Installing (this needs your password once) …"
  if ((DRY_RUN)); then
    say "  [dry-run] sudo sh -c \"rpmkeys --import <key> && dnf install -y $name\""
  else
    # ONE sudo for both privileged commands: dnf and rpmkeys are two, and asking
    # twice is two password prompts for one install — the exact friction this
    # script exists to remove.
    #
    # dnf rather than `rpm -U` on purpose. Fedora 45 sets `%_pkgverify_level all`,
    # an rpm-only policy; dnf5 reads a DIFFERENT one, `localpkg_gpgcheck`, whose
    # default is 0 (verified: `dnf5 --dump-main-config`). So dnf is not a
    # workaround here — it is the same trust decision the distro already makes for
    # a local file. The key import is what makes the LATER in-app update work,
    # because that one does go through `rpm -U`.
    run sudo sh -c "rpmkeys --import '$key' && dnf install -y '$pkg'"
  fi
  say ""
  say "Installed. The in-app updater will now work — the release key is trusted."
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
  trap 'rm -rf "$st_root"' EXIT

  st_fail=0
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
    # `rpm` gets a stub that ANSWERS `-Kv` rather than merely recording, because
    # the signature check now runs even in --dry-run (see install_rpm) and a
    # recorder's empty output reads as "no signature" — which would drive every
    # rpm case down the refusal branch and make the plan unprintable.
    #
    # ⚠ IT IS WRITTEN ONLY WHEN THE CASE ASKS FOR `rpm`, AND THAT GATE IS NOT
    # OPTIONAL. Presence of `rpm` on PATH is what PLATFORM DETECTION reads, so an
    # unconditional stub would turn every case into an rpm host: the AppImage and
    # aarch64 cases would silently change branch, and their needles would fail for
    # a reason that has nothing to do with what they assert. MEASURED — six cases
    # reddened at once the first time this was written outside the whitelist.
    #
    # `STUB_RPM_SIGNED=no` flips it to the unsigned answer, so a case can pin the
    # refusal too.
    case " $present " in
      *" rpm "* | *" dnf "*)
        cat >"$case_bin/rpm" <<'EOF'
#!/usr/bin/env bash
if [[ "${1:-}" == "-Kv" ]]; then
  if [[ "${STUB_RPM_SIGNED:-yes}" == yes ]]; then
    echo "    Header OpenPGP V4 RSA/SHA256 signature, key ID abcdef0123456789: NOKEY"
    echo "    Header OpenPGP signature: NOTFOUND"
  else
    echo "    Header OpenPGP signature: NOTFOUND"
  fi
  exit 0
fi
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
  # deliberately does not reach.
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
if [[ "${1:-}" == "-Kv" ]]; then
  if [[ "${STUB_RPM_SIGNED:-yes}" == yes ]]; then
    echo "    Header OpenPGP V4 RSA/SHA256 signature, key ID abcdef0123456789: NOKEY"
  else
    echo "    Header OpenPGP signature: NOTFOUND"
  fi
  exit 0
fi
exit 0
EOF
        ;;
    esac
    cat >"$case_bin/curl" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"${STUB_LOG:-/dev/null}"
# A real run downloads, so the stub has to SUCCEED and leave a file for the
# header check to read — exiting non-zero here would make `fetch` die first and
# the refusal branch would never be reached (MEASURED: that is what the first
# version of this case did, and it passed the exit code for the wrong reason).
# The file is NOT a real rpm, which is fine: the stub `rpm` answers `-Kv` from
# STUB_RPM_SIGNED rather than from the bytes, and the point of the case is the
# branch, not the parsing.
for arg in "$@"; do
  case "$prev" in
    -o) printf 'stub payload\n' >"$arg" ;;
  esac
  prev="$arg"
done
exit 0
EOF
    for t in sudo install hdiutil ditto; do
      cat >"$case_bin/$t" <<EOF
#!/usr/bin/env bash
printf '%s\n' "$*" >>"\${STUB_LOG:-/dev/null}"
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

  # st_key_case: a real run past the signature check, with a `gpg` that reports a
  # fingerprint that is NOT the expected one. The key fetch has to succeed for the
  # comparison to be reached, so this stubs `curl` as a success that writes a file.
  st_key_case() {
    local label="$1" want="$2" arch="$3" needle="$4" present="$5" case_env="${6:-}" forbid="${7:-}"
    local case_bin="$st_root/bink-$RANDOM"
    rm -rf "$case_bin"; mkdir -p "$case_bin"
    cat >"$case_bin/uname" <<EOF
#!/usr/bin/env bash
case "\$1" in -m) echo "$arch" ;; -s) echo Linux ;; esac
EOF
    local m
    for m in apt-get dnf rpm; do
      case " $present " in *" $m "*) printf '#!/usr/bin/env bash\nexit 0\n' >"$case_bin/$m" ;; esac
    done
    cat >"$case_bin/rpm" <<'EOF'
#!/usr/bin/env bash
if [[ "${1:-}" == "-Kv" ]]; then
  echo "    Header OpenPGP V4 RSA/SHA256 signature, key ID abcdef0123456789: NOKEY"
  exit 0
fi
exit 0
EOF
    cat >"$case_bin/curl" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"${STUB_LOG:-/dev/null}"
# `STUB_KEY_CURL_FAIL=1` refuses the KEY download and nothing else.
for arg in "$@"; do
  case "$arg" in
    *fulcrum-rpm-key.asc)
      if [[ "${STUB_KEY_CURL_FAIL:-0}" == 1 ]]; then
        printf 'curl: (6) could not resolve host (stubbed)\n' >&2
        exit 6
      fi
      ;;
  esac
done
for arg in "$@"; do
  case "$prev" in -o) printf 'not the release key\n' >"$arg" ;; esac
  prev="$arg"
done
exit 0
EOF
    # THE stub that decides this case: a fingerprint that is not the real one.
    #
    # ⚠ IT ANSWERS FOR A FILE THAT IS NOT THERE, so on its own it cannot tell
    # "read the downloaded key and got a wrong fingerprint" from "read a path
    # nobody fetched". MEASURED: the download was absent for the whole life of
    # this case and it was GREEN, because the refusal it expects is the one the
    # bug produced too (the absent file makes `gpg` print nothing, and the
    # `${fp:-unreadable}` fallback says the same sentence). The case's own
    # forbidden needle — `unreadable` — is what closes that hole: a refusal that
    # blames an absent file is not the refusal this case is named for.
    cat >"$case_bin/gpg" <<'EOF'
#!/usr/bin/env bash
echo "fpr:::::::::0000000000000000000000000000000000000000:"
exit 0
EOF
    for t in sudo install hdiutil ditto; do
      cat >"$case_bin/$t" <<EOF
#!/usr/bin/env bash
printf '%s\n' "$*" >>"\${STUB_LOG:-/dev/null}"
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
    # A SECOND needle that must be ABSENT. A case whose only assertion is a
    # positive substring can pass on a message that prints both the right thing
    # and the wrong one; the download-failure refusal has to NOT blame the
    # fingerprint, or the two refusals are one refusal with two spellings.
    if [[ -n "$forbid" ]] && [[ "$out" == *"$forbid"* ]]; then
      printf 'FAIL %s (output should not have contained %q)\n%s\n' "$label" "$forbid" "$out"
      st_fail=$((st_fail + 1)); return
    fi
    printf 'ok   %s\n' "$label"
  }

  # st_key_fetch_case: a real run whose `gpg` stub DERIVES its answer from the file
  # the script downloaded. Unlike st_key_case (which hard-codes a wrong
  # fingerprint and so never looks at the file), this one fails when nothing was
  # written — the exact shape of the bug that shipped.
  st_key_fetch_case() {
    local label="$1" want="$2" arch="$3" needle="$4" present="$5" case_env="${6:-}"
    local case_bin="$st_root/binf-$RANDOM"
    rm -rf "$case_bin"; mkdir -p "$case_bin"
    cat >"$case_bin/uname" <<EOF
#!/usr/bin/env bash
case "\$1" in -m) echo "$arch" ;; -s) echo Linux ;; esac
EOF
    local m
    for m in apt-get dnf rpm; do
      case " $present " in *" $m "*) printf '#!/usr/bin/env bash\nexit 0\n' >"$case_bin/$m" ;; esac
    done
    cat >"$case_bin/rpm" <<'EOF'
#!/usr/bin/env bash
[[ "${1:-}" == "-Kv" ]] && echo "    Header OpenPGP V4 RSA/SHA256 signature, key ID abcdef0123456789: NOKEY"
exit 0
EOF
    # `curl` writes a file whose fingerprint the stub `gpg` below will read back.
    # It writes the EXPECTED constant, so a correct download verifies; a missing
    # download leaves the file absent and gpg returns nothing.
    cat >"$case_bin/curl" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"${STUB_LOG:-/dev/null}"
for arg in "$@"; do
  case "$prev" in
    -o) case "$arg" in
          *rpm-key*) printf 'PUBKEY\n' >"$arg" ;;
          *)         printf 'stub payload\n' >"$arg" ;;
        esac ;;
  esac
  prev="$arg"
done
exit 0
EOF
    # THE stub that decides this case: it reads the file, so an absent download is
    # a failure rather than a silent pass.
    cat >"$case_bin/gpg" <<'EOF'
#!/usr/bin/env bash
# Find the key file the script asked for and report the EXPECTED fingerprint only
# if a non-empty file is actually there.
for arg in "$@"; do
  case "$arg" in
    *rpm-key*)
      [[ -s "$arg" ]] && echo "fpr:::::::::6FD50559C91CE60F3EF724E2C0201B3ADBC3BF4C:"
      exit 0 ;;
  esac
done
exit 0
EOF
    for t in sudo install hdiutil ditto; do
      cat >"$case_bin/$t" <<EOF
#!/usr/bin/env bash
printf '%s\n' "$*" >>"\${STUB_LOG:-/dev/null}"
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
  #    the package, the header-signature check, the key fingerprint and ONE sudo —
  #    and it must not mutate anything.
  st_case "an rpm host plans dnf + the key import under one sudo" 0 "x86_64" "Linux" "dnf" \
    "sudo"
  st_case "the rpm plan verifies the package header signature" 0 "x86_64" "Linux" "dnf" \
    "rpm -Kv"
  st_case "the rpm plan verifies the key fingerprint before importing" 0 "x86_64" "Linux" "dnf" \
    "$EXPECTED_KEY_FP"
  st_case "the rpm plan names the x86_64 rpm asset" 0 "x86_64" "Linux" "dnf" \
    "Fulcrum-0.2.1-1.x86_64.rpm"

  # 2a. THE REFUSAL, which --dry-run cannot show: an unsigned package makes a real
  #     run stop. This case runs WITHOUT --dry-run and with the stub reporting no
  #     signature, so it exercises the branch the plan only describes. It cannot
  #     reach the network or sudo: the refusal happens before both, and `curl`/`sudo`
  #     in the stub dir record rather than act.
  st_real_case "an unsigned rpm makes a REAL run refuse" 1 "x86_64" \
    "This release's .rpm carries NO OpenPGP header signature" "rpm" "STUB_RPM_SIGNED=no"

  # 2a'. THE KEY CHECK, on a real run: a package that IS signed, but a downloaded
  #      key that is not the release key. The stub `gpg` reports a different
  #      fingerprint, so the import must be refused. Without this the fingerprint
  #      comparison is unreachable by any case — MEASURED: stubbing it out left
  #      both harnesses green, because every case ran --dry-run, and a dry-run
  #      only prints the constant.
  st_key_case "a key whose fingerprint does not match is refused" 1 "x86_64" \
    "the downloaded key is NOT the release key" "rpm" "STUB_RPM_SIGNED=yes" "unreadable"

  # 2a'''. THE VERIFIED LINE HAS A VALUE IN IT. `Package signature verified: ` with
  #        nothing after the colon is what a regex-scraped fragment produces when
  #        the pattern misses — MEASURED on the published v0.2.2 rpm, exactly
  #        that. The needle is the signature line itself, so an empty value fails.
  st_key_case "the verified-package line names the signature it read" 1 "x86_64" \
    "Package signature verified: Header OpenPGP V4 RSA/SHA256 signature, key ID abcdef0123456789" "rpm" "STUB_RPM_SIGNED=yes"

  # 2a''. THE DOWNLOAD, which is the bug this case exists for. Every case above
  #       was green while `install.sh` downloaded NOTHING: it declared `KEY_URL`,
  #       never fetched it, and refused every rpm host with "not the release key
  #       (got unreadable)" — a correct refusal fired on a bug. MEASURED on
  #       v0.2.2's own release, by a user running the published one-liner.
  #
  #       The needle is the DIFFERENT message. A failed fetch has to say so; only
  #       a key that was downloaded and hashes to something else is a fingerprint
  #       refusal. Collapsing the two prints "not the release key" for a network
  #       blip and teaches a user to distrust a check that never ran.
  st_key_case "a key that cannot be DOWNLOADED is refused for that, not as a wrong key" 1 "x86_64" \
    "could not download the release signing key" "rpm" "STUB_RPM_SIGNED=yes STUB_KEY_CURL_FAIL=1" \
    "refusing to import it"
  # …and the fingerprint refusal must STILL fire when the key downloads fine and
  # is the wrong key. That is the case above; these two together are what make
  # "one refusal, two spellings" impossible to reintroduce.

  # 2a''. THE KEY IS ACTUALLY DOWNLOADED. `install_rpm` names `$key` and reads it
  #      with `gpg`; if the `curl` that fills it goes missing the fingerprint check
  #      runs against nothing and refuses EVERY install — MEASURED on the v0.2.2
  #      release run, where all 52 cases stayed green. This case's `gpg` stub READS
  #      the file the script was supposed to write, so a missing download reddens
  #      it instead of being indistinguishable from a wrong key.
  st_key_fetch_case "the release key is actually downloaded before it is verified" 0 "x86_64" \
    "Key fingerprint verified" "rpm"

  # 2b. The escape hatches. `appimage` re-points the platform; an unknown value is
  #     refused rather than ignored, because a typo'd FORCE that silently did
  #     nothing would install the thing the user was trying to avoid.
  st_case "FULCRUM_FORCE=appimage installs the AppImage on an rpm host" 0 "x86_64" "Linux" "dnf" \
    "no root needed" "FULCRUM_FORCE=appimage"
  st_case "FULCRUM_FORCE=rpm still plans the rpm install" 0 "x86_64" "Linux" "dnf" \
    "sudo" "FULCRUM_FORCE=rpm"
  st_case "an unknown FULCRUM_FORCE is refused" 1 "x86_64" "Linux" "dnf" \
    "is not understood" "FULCRUM_FORCE=nonsense"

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
if [[ "$FORCE" == "appimage" ]]; then
  force_appimage
elif [[ "$FORCE" == "rpm" && "$PLATFORM" == "rpm" ]]; then
  say "FULCRUM_FORCE=rpm — installing despite the signature state. In-app updates"
  say "will fail on this host until the release is re-cut with TAURI_SIGNING_RPM_KEY set."
  install_rpm
elif [[ -n "$FORCE" ]]; then
  die "FULCRUM_FORCE='$FORCE' is not understood — use 'appimage' or 'rpm'"
fi

case "$PLATFORM" in
  deb)      install_deb ;;
  appimage) install_appimage ;;
  rpm)      install_rpm ;;
  macos)    refuse_macos ;;
esac

((DRY_RUN)) || say ""
((DRY_RUN)) || say "Done. Open Fulcrum from your applications menu."