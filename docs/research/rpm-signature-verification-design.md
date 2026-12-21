---
status: current
last-verified: 2026-12-21
verified-by: approved design discussion plus local installer inspection, RPM source/tests, and a non-privileged RPM 6.1 controlled-keyring probe
task: tsk_72bc0b2b-e08a-4a34-96f9-4f4d95afb79e
---

# Controlled RPM verification design

## Settled terminology

- **Package verification:** cryptographic verification of the downloaded RPM using the release public key in an isolated temporary keyring. Success requires both `rpmkeys -K` exit status 0 and nonverbose stdout that positively reports signature verification with final `OK`.
- **Key identity validation:** the existing download of `keys/fulcrum-rpm-key.asc`, GPG parsing, and comparison of its primary fingerprint with the independent `EXPECTED_KEY_FP` constant.
- **Controlled keyring:** a fresh filesystem keyring and lock paths inside the installer's temporary directory. It contains only the fingerprint-validated release key and must not inherit host keys.
- **Normal RPM install:** the default path, which fails closed when package verification cannot establish success.
- **Unsafe RPM override:** the explicitly requested `FULCRUM_FORCE=rpm` path, which bypasses only package verification and emits a prominent warning. It does not bypass key download or key identity validation.
- **Pinned dry-run:** `FULCRUM_VERSION` is set and `--dry-run` is the first argument. It prints the intended operations without downloads, keyring creation/import/verification, GPG parsing, privileged commands, or other system mutations.

## Approved approach

Replace the current signature-shaped-line check in `install_rpm` with this real-run sequence:

1. Download the RPM and the release public key using the existing helpers and one key request.
2. Parse the key and require its primary fingerprint to equal `EXPECTED_KEY_FP`. Preserve the existing distinct download, invalid-key, and wrong-fingerprint failures.
3. Create a fresh controlled filesystem keyring under `$TMP`, with isolated `_keyring`, `_keyringpath`, `_keyring_lockpath`, and `_rpmlock_path` values. Import only the validated key into that keyring.
4. Verify exactly one downloaded RPM using nonverbose `rpmkeys -K` with `--define '_pkgverify_level signature'`, the controlled keyring definitions, and no options that disable signature checking.
5. Require exit status 0 **and** nonverbose stdout containing lowercase `signatures` and final `OK`. Empty output, unrecognized output, `SIGNATURES NOT OK`, missing signature class, nonzero status, or any execution error is a refusal. Do not parse verbose troubleshooting output to determine trust.
6. Only after package verification succeeds, perform the existing single privileged `rpmkeys --import` plus `dnf install` operation against the host keyring/package manager.

The controlled import and verification run unprivileged. The later host keyring import remains privileged and is separate from controlled verification.

### Observed command shape

The successful non-privileged probe on RPM 6.1.0 used the equivalent of:

```bash
rpmkeys \
  --define "_keyring fs" \
  --define "_keyringpath $TMP/fulcrum-keyring" \
  --define "_keyring_lockpath $TMP/fulcrum-keyring.lock" \
  --define "_rpmlock_path $TMP/fulcrum-rpm.lock" \
  --import "$key"

rpmkeys \
  --define "_keyring fs" \
  --define "_keyringpath $TMP/fulcrum-keyring" \
  --define "_keyring_lockpath $TMP/fulcrum-keyring.lock" \
  --define "_rpmlock_path $TMP/fulcrum-rpm.lock" \
  --define "_pkgverify_level signature" \
  -K "$pkg"
```

With the published `Fulcrum-0.2.2-1.x86_64.rpm` and release key, import/list/verification succeeded and nonverbose output was:

```text
<package>: digests signatures OK
```

Malformed input failed. This probe proves the command shape on RPM 6.1.0 only; implementation must include explicit compatibility checks for the supported RPM generations rather than assuming every RPM version has identical macro behavior.

## Failure and override contract

| Condition | Normal real RPM install | `FULCRUM_FORCE=rpm` real install |
|---|---|---|
| `rpmkeys` unavailable | Refuse before controlled import/verification or privileged install | Warn and bypass package verification only |
| Controlled keyring import fails | Refuse with verification/setup diagnostic | Warn and bypass package verification only |
| Verification command exits nonzero, including with signature-looking output | Refuse with execution/verification diagnostic | Warn and bypass package verification only |
| Verification output is empty, malformed, contradictory, or unrecognized | Refuse; do not claim either signed or unsigned | Warn and bypass package verification only |
| Package has no usable signature | Refuse with AppImage alternative | Warn and bypass package verification only |
| Signature is bad, untrusted, or from another key | Refuse | Warn and bypass package verification only |
| Controlled verification succeeds | Continue to host key import/install | Same successful path; no unsafe override needed |
| Key download fails | Refuse | Refuse; force does not bypass key acquisition |
| Key is invalid or fingerprint differs | Refuse | Refuse; force does not bypass key identity validation |

A forced override must print a prominent warning before any privileged operation explaining that package authenticity was not established and that subsequent updates may fail. It must not print “Package signature verified” or “the release key is trusted” as though package verification occurred. Key fingerprint success may still be reported accurately.

`FULCRUM_FORCE=appimage` remains the supported non-RPM alternative. Existing force fall-through/duplicate-dispatch behavior is adjacent and should not be silently expanded into a redesign; if the implementation must touch it to make the override reliable, record that explicitly rather than hiding a second behavior change.

## Dry-run contract

For a pinned dry-run, print the planned package/key downloads, controlled keyring import, controlled verification, and final host install command. Do not execute any of them. In particular:

- no package or key HTTP request;
- no `rpmkeys` invocation;
- no GPG invocation;
- no creation/import/use of a persistent keyring outside normal temporary setup;
- no sudo/package-manager/AppImage mutation;
- no claim that signature verification or key fingerprint validation actually ran.

The existing unpinned `latest` resolution behavior remains unchanged and documented: it can make one network request even in dry-run. Tests for the no-network guarantee must pin `FULCRUM_VERSION`.

## Rejected alternatives

- **Keep the current regex:** rejected because it accepts signature-shaped output regardless of `BAD`, wrong key, or nonzero status, and does not bind the header signature to the validated release key.
- **Require only `rpm -Kv`/`rpmkeys -K` exit 0:** rejected because it rejects normal `NOKEY` pre-import states and can accept policy-dependent digest-only success. With the controlled keyring, exit status alone is also insufficient to reject a vacuous empty-output success in tests.
- **Strict verbose-output parser:** rejected because RPM describes verbose output as troubleshooting output and formats vary across versions.
- **Use host keyring verification:** rejected because host keyring contents and `%_pkgverify_level` policy make the result non-deterministic and cannot establish the expected-key binding.
- **Add minisign verification to the initial installer:** separate trust-model change, not included in this design.

## Boundaries and interfaces

- Primary production change: `install_rpm` in `scripts/install.sh` and its inner self-test helpers in the same file where needed.
- Existing `EXPECTED_KEY_FP`, key URL, package asset naming, one-key-request behavior, and final single privileged install shape remain intact.
- Tests use disposable PATH stubs and tagged operation logs. They must assert decisions and side effects, not only output substrings or exit statuses.
- No real privileged install, host key import, or host package-manager operation is part of automated tests.
- Adjacent composer/release-workflow fail-open paths are out of scope.
- Documentation changes are limited to statements made inaccurate by this design, such as dry-run wording and force override semantics.

## Open questions / next step

**RESOLVED — compatibility gate measured (Task 1, serial implementation session).** The controlled-keyring sequence was probed non-privileged, in disposable user-writable scratch directories and in disposable rootless podman containers; no host keyring, host package-manager operation, or privileged import was used. The compatibility boundary is: **measured on RPM 4.20, 6.0 and 6.1**. The version probe accepts any major > 4 (or major 4 with minor >= 20), so later major versions are accepted by the probe but have **not been measured** — they are not claimed as supported. RPM 4.14 and earlier are unsupported for this mechanism and must refuse with an explicit compatibility diagnostic.

### Measured macro availability (the version-selected definitions)

| RPM version | Environment | `rpm -E '%{rpmversion}'` | `rpm -E '%{_keyring_lockpath}'` | Selected definitions |
|---|---|---|---|---|
| 6.1.0 | local host (Fedora 45), user-writable scratch | `6.1.0` (rc 0) | `/usr/lib/sysimage/rpm/.keyring.lock` (rc 0, defined) | `_keyring fs`, `_keyringpath`, `_keyring_lockpath`, `_rpmlock_path` |
| 6.0.2 | `podman run --rm fedora:43` | `6.0.2` (rc 0) | `%{_keyring_lockpath}` (literal → undefined) | `_keyring fs`, `_keyringpath`, `_rpmlock_path` (no `_keyring_lockpath`) |
| 4.20.1 | `podman run --rm fedora:41` (also `fedora:42`, `debian:trixie` rpm 4.20.1+dfsg-3) | `4.20.1` (rc 0) | `%{_keyring_lockpath}` (literal → undefined) | `_keyring fs`, `_keyringpath`, `_rpmlock_path` (no `_keyring_lockpath`) |
| 4.19.1.1 | `podman run --rm fedora:40` | `4.19.1.1` (rc 0) | `%{_keyring_lockpath}` (literal → undefined) | **below boundary — refuse** (4.19 < 4.20) |
| 4.16.1.3 | `podman run --rm rockylinux:9`, `almalinux:9` | `4.16.1.3` | `%{_keyring_lockpath}` | **below boundary — refuse** |
| 4.14.3 | `podman run --rm opensuse/leap:15.6` | `%{rpmversion}` (literal → unparseable) | n/a | **below boundary — refuse**; also lacks `--list` and does not isolate the fs keyring (empty-keyring verify returned rc 0) |
| 4.11.3 | `podman run --rm centos:7` | n/a | n/a | **below boundary — refuse** |

The plan's probe rule is confirmed by measurement: an undefined macro expands to the literal `%{name}`, and `rpm -E` exits 0 for both defined and undefined macros on these versions, so the deciding input is the expanded output, not the exit status. `rpmkeys --eval '%{_keyring_lockpath}'` on local RPM 6.1.0 exits 1 with `rpmkeys: no arguments given` even though the macro is defined — confirming the plan's instruction not to use `rpmkeys --eval` for this decision.

### Measured controlled-keyring results (all non-privileged, disposable)

Positive cases (expected key imported into a fresh filesystem keyring, then `rpmkeys -K` with `--define '_pkgverify_level signature'`, nonverbose, `LC_ALL=C`):

| Target | Import rc | Verify rc | Nonverbose stdout | Keyring files created |
|---|---|---|---|---|
| RPM 6.1.0 (local) | 0 | 0 | `<pkg>: digests signatures OK` | `fulcrum-keyring/gpg-pubkey-6fd50559c91ce60f3ef724e2c0201b3adbc3bf4c.key`, `fulcrum-keyring.lock`, `fulcrum-rpm.lock` |
| RPM 6.0.2 (fedora:43) | 0 | 0 | `<pkg>: digests signatures OK` | same shape, no `.lock` for the keyring (lock macro undefined) |
| RPM 4.20.1 (fedora:41/42, debian:trixie) | 0 | 0 | `<pkg>: digests signatures OK` | `fulcrum-keyring/gpg-pubkey-dbc3bf4c-6b24600c.key`, `fulcrum-rpm.lock` |

Negative cases (same command shape, `rpmkeys -K` nonverbose with `_pkgverify_level signature`):

| Target | Scenario | Verify rc | Nonverbose stdout / stderr |
|---|---|---|---|
| 6.1.0, 6.0.2, 4.20.1 | wrong key imported (disposable probe key) | 1 | `<pkg>: digests SIGNATURES NOT OK` |
| 6.1.0, 6.0.2, 4.20.1 | empty controlled keyring (no import) | 1 | `<pkg>: digests SIGNATURES NOT OK` |
| 6.1.0, 6.0.2, 4.20.1 | unsigned package (published v0.2.1 asset) | 1 | `<pkg>: digests SIGNATURES NOT OK` |
| 6.1.0, 6.0.2, 4.20.1 | malformed/truncated input | 1 | stdout `<pkg>:` then stderr `error: … signature hdr blob(544): BAD, read returned 0` |
| 6.1.0 | no `_keyring_lockpath` define (host lock path default) | 1 | `<pkg>: digests SIGNATURES NOT OK` — host lock path interferes; the isolated lock path is required on 6.1+ |
| 4.14.3 (unsupported) | empty controlled keyring | **0** | `<pkg>: digests signatures OK` — **fails to isolate the fs keyring; falls back to rpmdb**. This is why 4.14 and earlier are refused rather than supported. |

### Isolation proof

- On RPM 4.20.1: key imported into controlled keyring A; verifying against a *different, empty* controlled keyring B refused (rc 1, `SIGNATURES NOT OK`); verifying against A succeeded (rc 0). The `_keyring fs` + `_keyringpath` definitions are honored and there is no rpmdb fallback on 4.20+.
- On RPM 6.1.0: the controlled keyring directory contains exactly the imported key file; `--list` with the controlled definitions lists only that key. The host keyring (`/usr/lib/sysimage/rpm/pubkeys/`) was not written to by any probe.
- On RPM 4.14.3 the same isolation attempt failed (empty-keyring verify returned rc 0), which is the measured reason the boundary excludes it.

### Operational findings recorded for the implementation

- On RPM 4.20.1 the controlled `rpmkeys --import` **does not create** the keyring directory: importing into a non-existent `_keyringpath` fails with `error: failed to import key: …/gpg-pubkey-….key: No such file or directory` (rc 1). On RPM 6.1.0/6.0.2 the import **does** create it. The implementation must therefore pre-create the keyring directory (`mkdir -p`) before the controlled import on all supported versions; a pre-existing empty directory is harmless on 6.x and required on 4.20.
- The keyring file name embeds the key's short id and creation time (`gpg-pubkey-dbc3bf4c-6b24600c.key` on 4.20 vs `gpg-pubkey-6fd50559c91ce60f3ef724e2c0201b3adbc3bf4c.key` on 6.x) — tests must not assert a specific file name, only that the controlled keyring directory was used and contains a key.
- Nonverbose output on all supported versions is a single line `<pkg>: digests signatures OK` (lowercase `signatures`, final token `OK`) on success, and `<pkg>: digests SIGNATURES NOT OK` (uppercase, contains `NOT`) on failure — matching the `rpm_verify_ok` predicate in the plan.

**Next step:** the numbered implementation plan (Task 1) proceeds on this measured boundary: refuse `< 4.20` with an explicit compatibility diagnostic; select `_keyring_lockpath` only when the `rpm -E '%{_keyring_lockpath}'` probe expands to a defined value (6.1+); otherwise use `_keyring`, `_keyringpath`, `_rpmlock_path` (4.20/6.0).

---

## Integrated verification results (Task 2)

**Date:** 2026-12-21
**Commit under test:** `d31521873fadaf07ff518da24496d7ae922891fa` (Task 1: `fix(install): verify RPM signatures with an isolated keyring`)
**Branch:** `bugfix/rpm-signature-fail-open`

All verification commands were run from the worktree root
(`/home/daniel/Coding/Archimedes/fulcrum-rpm-signature-fail-open`). No real
privileged operation, host key import, or host package installation was
performed. All tests used disposable PATH stubs.

### Command results

| Command | Result |
|---|---|
| `bash -n scripts/install.sh` | ✅ exit 0, syntax OK |
| `bash -n scripts/install.test.sh` | ✅ exit 0, syntax OK |
| `FULCRUM_VERSION=v0.2.1 bash scripts/install.sh --self-test` | ✅ exit 0, **44/44 cases passed** |
| `FULCRUM_VERSION=v0.2.1 bash scripts/install.test.sh` | ✅ exit 0, **all tests passed** (including `install.sh --self-test passes 44 cases`) |
| `git diff --check` | ✅ exit 0, no whitespace errors |

### Compatibility evidence confirmed

Task 1's compatibility gate is recorded in this document under
"Open questions / next step" (now "RESOLVED"). The measured probes confirm:

- **RPM 6.1.0** (local host): `_keyring_lockpath` is **defined** → selects all four
  definitions (`_keyring fs`, `_keyringpath`, `_keyring_lockpath`, `_rpmlock_path`).
- **RPM 6.0.2** (fedora:43 container): `_keyring_lockpath` is **undefined** (literal
  `%{_keyring_lockpath}`) → selects three definitions (no `_keyring_lockpath`).
- **RPM 4.20.1** (fedora:41/42, debian:trixie containers): `_keyring_lockpath` is
  **undefined** → selects three definitions (no `_keyring_lockpath`).
- **RPM 4.19 and below** (4.19.1.1, 4.16.1.3): **refused** with explicit
  compatibility diagnostic.
- **RPM 4.14 and earlier** (4.14.3, 4.11.3): **refused** — measured to fail isolation
  (empty-keyring verify returned rc 0, falling back to rpmdb).

The implementation's version-selected definitions match the measured macro
availability exactly. The inner self-test cases
`RPM 6.1 selects the isolated _keyring_lockpath definition`,
`RPM 4.20 does not select _keyring_lockpath`, and
`RPM 6.0 does not select _keyring_lockpath` all pass, proving the version
selection logic.

### Force operation counts confirmed

The inner self-test cases prove:

- `FULCRUM_FORCE=rpm warns and installs once without verifying` — exactly one
  `SUDO` record, exactly one `MUTATED` record, warning printed before the
  privileged operation, no `CONTROL_IMPORT`/`CONTROL_VERIFY` records, no claim
  of package verification.
- `FULCRUM_FORCE=rpm still refuses a key that cannot be DOWNLOADED` (and the
  INVALID, gpg-fail, WRONG fingerprint variants) — force does **not** bypass
  key identity validation; all four key-refusal cases pass under
  `FULCRUM_FORCE=rpm`.
- The top-level `if`/`elif`/`else` dispatch ensures exactly one installer
  operation per forced branch (no duplicate dispatch).

### Dry-run zero-call proofs confirmed (outer suite)

The **outer** `scripts/install.test.sh` stubs `curl` to **fail** (exit 7) rather
than record, so any download attempt in a pinned dry-run reddens the case. The
outer pinned dry-run cases assert through stub logs:

- `a pinned rpm --dry-run makes no network request` — zero `CURL` records
- `a pinned rpm --dry-run mutates nothing` — zero `MUTATED` records
- `a pinned rpm --dry-run never invokes rpmkeys or gpg` — zero
  `CONTROL_RPMKEYS`/`CONTROL_IMPORT`/`CONTROL_VERIFY`/`GPG` records
- `a pinned rpm --dry-run never downloads the package or key` — zero `CURL` records
- The forced pinned dry-run variants (`FULCRUM_FORCE=rpm`) assert the same
  zero-call properties.

These outer cases are the no-network proof — the inner self-test uses
recorder-based `curl` stubs that answer 0 and cannot prove the no-network
property. The outer harness is the correct instrument for that claim.

### Outer `run_case` install recorder confirmed

`scripts/install.test.sh`'s `run_case` writes an `install` recorder into `$cbin`
that emits `MUTATED` to the case log (lines 181-186). The host-symlink loop
(`for t in bash mktemp find awk tr sed cat dirname basename rm mkdir printf
chmod rmdir env`) does **not** include `install`, `sudo`, `hdiutil`, or `ditto`
— those are all stub recorders. This prevents an accidental real-run AppImage
case from mutating the host even if one is added later.

### Unpinned latest-resolution network test preserved

Case 7 (`an unpinned --dry-run fails when the network is refused`) is preserved:
it runs `run_case x86_64 Linux "apt-get" -- --dry-run` **without**
`FULCRUM_VERSION`, so the script attempts the `/releases/latest` redirect
lookup. The outer `curl` stub fails it, and the case asserts the refusal message
names the `FULCRUM_VERSION` escape hatch. This documents that unpinned mode is
**not** offline — only pinned mode has the no-network guarantee.

### Disposable mutation checks

Three mutations were performed on disposable copies in `/tmp` (never on the
working tree):

| Mutation | Description | Result |
|---|---|---|
| **Mutation 1** | Injected a `curl` call into the pinned dry-run block of `install_rpm` | ✅ **4 test failures** — the outer no-network assertions (`the rpm plan makes no network request`, `a pinned rpm --dry-run makes no network request`, `a pinned rpm --dry-run never downloads the package or key`, `a forced pinned rpm --dry-run makes no network request`) all reddened for the intended reason |
| **Mutation 2** | Removed the `install` recorder from outer `run_case` | ✅ 0 failures — **expected**: no current outer test case performs a real-run AppImage install. The recorder is a preventive measure for future cases, not something current tests exercise. This is acceptable per the plan ("even if one is added later"). |
| **Mutation 3** | Injected an `rpmkeys -K` call into the pinned dry-run block of `install_rpm` | ✅ **2 test failures** — `a pinned rpm --dry-run never invokes rpmkeys or gpg` and `a forced pinned rpm --dry-run never invokes rpmkeys or gpg` both reddened for the intended reason |

Mutations 1 and 3 prove the outer pinned dry-run zero-call assertions can
fail. Mutation 2 confirms the `install` recorder is in place (its absence does
not redden current tests because no current case exercises a real-run
AppImage install — the recorder is defense-in-depth).

### Review-required corrections

**None required.** The integrated tree passes all verification commands, the
compatibility evidence matches the implementation, the force operation counts
are correct, the dry-run zero-call proofs are sound, the outer `install`
recorder is in place, and the unpinned network test is preserved. No edits to
`scripts/install.sh`, `scripts/install.test.sh`, `README.md`, or
`docs/agents/releasing.md` were needed in Task 2.

**Note on re-review:** The dispatch instructed that any correction require a
focused re-review. No correction was made, so no re-review was needed. (The
subagent roles were collapsed — this session performed both the implementation
verification and the self-review.)
