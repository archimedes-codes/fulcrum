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

- **Compatibility gate for the next session:** before choosing final command compatibility, probe the controlled-keyring sequence on the oldest supported RPM generation and on current RPM. `_keyring_lockpath` was required on the local RPM 6.1 host; older RPM versions may not recognize it. If the oldest supported version cannot isolate both keyring and locks without privileges, stop and return to design rather than silently weakening verification.
- **Planning next step:** write the spec and numbered implementation plan from this approved design, including the supported-version compatibility gate, behavioral matrix, dry-run assertions, unsafe-override tests, and disposable mutation proofs.
