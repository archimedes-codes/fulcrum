---
status: current
last-verified: 2026-12-21
verified-by: local code/history research, disposable stub probes, official RPM source/docs/tests, and published-RPM checks
task: tsk_72bc0b2b-e08a-4a34-96f9-4f4d95afb79e
---

# RPM signature checks: fail closed when verification cannot establish trust

## Executive Summary

**Settled question:** what should `scripts/install.sh` do when the RPM header cannot be checked, and how should that behavior interact with `FULCRUM_FORCE` and `--dry-run`?

The reported defect is real and predates PR #83. On a real RPM install, a missing `rpm` executable sets `signed=yes` and proceeds without reading the package header. When `rpm` exists, `rpm -Kv` is run with stderr discarded and `|| true`; a nonzero status accompanied by signature-looking stdout is therefore accepted. The later public-key fingerprint check authenticates the key file, but does not bind that key to the RPM header signature. The current regex checks only for a signature-shaped line, not for `OK`, `NOKEY`, `BAD`, or the key identity.

The recommended default is **fail closed for real RPM installation**: inability to obtain or understand a verification result must not be treated as “signed.” However, simply requiring `rpm -Kv` to exit zero is not sufficient. RPM verification is policy- and keyring-dependent, and a correctly signed package with an unavailable key (`NOKEY`) is a normal pre-import state. A robust implementation should authenticate the expected public key first and then verify the package against an isolated keyring containing that key, or use another explicitly supported RPM mechanism with the same guarantees. Parsing verbose output alone remains fragile because RPM explicitly describes it as troubleshooting output and its format varies by version.

`FULCRUM_FORCE=appimage` is the documented non-RPM escape. The documented meaning of `FULCRUM_FORCE=rpm` is contradictory: comments and the refusal advice say it installs despite the signature state, but current code still refuses an unsigned real install. That product decision must be settled before implementation; the fail-closed default should not be silently redefined by this research.

Dry-run must remain non-mutating and must not claim that a real header check occurred when no package was downloaded. Tests must independently control RPM presence, exit status, stdout, package/key downloads, and privileged operations, and must prove each new assertion can fail by mutation.

## Findings

### 1. Current installer behavior

Local primary sources are at commit `cdea9c19fc51e154b2ec28850c0bb7d757444815` in `/home/daniel/Coding/Archimedes/fulcrum-rpm-signature-fail-open`.

- Platform detection selects `rpm` when `dnf` **or** `rpm` is present (`scripts/install.sh:126-132`). A `dnf`-only host therefore reaches `install_rpm` even though the header-checking executable is absent.
- `install_rpm` downloads the package before checking it (`scripts/install.sh:261-264`).
- If `rpm` is absent, the script prints that the signature could not be checked and sets `signed=yes` (`scripts/install.sh:281-288`). This is an explicit fail-open.
- If `rpm` exists, the script runs `rpm -Kv "$pkg" 2>/dev/null || true` (`scripts/install.sh:289-290`). The exit status is discarded and diagnostics are hidden.
- On a real run, any stdout line matching `Header (OpenPGP )?[A-Za-z0-9/ ]*signature, key (ID|fingerprint)` sets `signed=yes` (`scripts/install.sh:297-314`). The result token and key identity are not checked. Thus signature-looking output with `NOKEY`, `BAD`, or a failing `rpm` status can pass.
- Empty or unrecognized output currently leaves `signed=no` and causes a real-run refusal before key download or installation (`scripts/install.sh:318-335`). This is fail-closed for those inputs, but the diagnostic incorrectly asserts that the package has no signature rather than distinguishing an execution/parse failure.
- The release public key is downloaded and its primary fingerprint is compared with an independent hard-coded value (`scripts/install.sh:365-405`). This establishes the identity of the downloaded key, not that the RPM was signed by that key.
- The privileged operation imports the key and installs with `dnf` (`scripts/install.sh:408-425`). No subsequent header verification in this script binds the imported key to the package.

The header comments describe the intended goal as verifying the package and key before installation (`scripts/install.sh:18-41`, `scripts/install.sh:239-260`), and the README says the RPM branch checks the header signature first (`README.md:54-59`). The implementation does not fully deliver that guarantee.

`git blame` attributes the missing-RPM fail-open, discarded RPM status, and signature-line regex to `7f9e642` (the earlier RPM header-signing change). PR #83 commit `cdea9c1` changed the key-download flow and its tests, not these signature-gate lines. This supports the card’s statement that the behavior is pre-existing.

### 2. Reproduced behavior with disposable stubs

Read-only source inspection was supplemented by disposable PATH stubs. The installer and stubbed downloads were run without real package-manager or privileged operations. Each probe recorded package/key requests, RPM invocations, GPG invocations, and sudo/mutation calls.

| Probe | Observed result |
|---|---|
| `dnf` present, no `rpm` executable | Exit 0; both downloads and the sudo stub were reached. The script printed the missing-RPM warning and continued. |
| `rpm -Kv` exits 42 but prints a `...signature, key ID ...: NOKEY` line | Exit 0; the signature-looking line was accepted and the sudo stub was reached despite status 42. |
| `rpm -Kv` exits 42 with empty output | Exit 1 before key download/sudo; output incorrectly says the RPM carries no signature. |
| `rpm -Kv` exits 0 with unrecognized output | Exit 1 before key download/sudo; same unsigned-package diagnostic. |
| `rpm -Kv` exits 0 with a valid-looking `NOKEY` line | Exit 0; key download and sudo stub were reached. |

These probes establish the current control flow; they do not execute a real installation.

### 3. Force and dry-run behavior

- `FULCRUM_FORCE=appimage` bypasses `install_rpm` and selects the AppImage path (`scripts/install.sh:428-439`, `scripts/install.sh:1114-1115`). This is the supported alternative documented in `README.md:54-59` and `docs/agents/releasing.md:560-563`.
- `FULCRUM_FORCE=rpm` prints “installing despite the signature state” and calls the same gated `install_rpm` function (`scripts/install.sh:1116-1119`). The refusal at `scripts/install.sh:320-335` has no `FORCE` exception. A disposable real-run probe with an unsigned RPM therefore exited 1 before key/sudo operations, contrary to the header comment’s “installs anyway” wording.
- Both force branches fall through to the final platform dispatch without an exit (`scripts/install.sh:1114-1129`). Disposable probes observed two AppImage installs for `FULCRUM_FORCE=appimage`, and two RPM plans for `FULCRUM_FORCE=rpm` in dry-run. This is adjacent behavior, not a reason to expand this card silently; any implementation that touches dispatch should account for it.
- Dry-run suppresses package/key downloads, key parsing, real refusals, and privileged commands through `fetch`, `run`, and the explicit dry-run branches (`scripts/install.sh:79`, `scripts/install.sh:184-195`, `scripts/install.sh:290-296`, `scripts/install.sh:362-364`, `scripts/install.sh:408-422`).
- Dry-run still invokes `rpm -Kv` when `rpm` exists, against a path for which no package was downloaded. It then prints a check message without interpreting the result (`scripts/install.sh:290-296`). A pinned dry-run should remain side-effect-free, but its messages must not claim that a real header verification succeeded.
- An unpinned dry-run may resolve `latest` over the network before dry-run handling (`scripts/install.sh:91-109`). That existing behavior is separate from the RPM signature defect.

### 4. RPM semantics: why “require exit 0” is not enough

Official RPM sources establish that digest integrity, signature validity, and key availability/trust are distinct:

- `rpm -K`/`rpmkeys --checksig` verifies package digests and signatures. Current `rpmkeys(8)` documents `%_pkgverify_level`, `%_pkgverify_flags`, and keyring configuration as inputs to the result ([rpmkeys(8), commit `b87011b`](https://github.com/rpm-software-management/rpm/blob/b87011b8945fa7a323a48a3717598b1b28595357/docs/man/rpmkeys.8.scd)).
- Current verbose output is explicitly for troubleshooting. The manual says the per-class and final conclusions are not printed in verbose mode and “One should not attempt to calculate the final result from this output” (same source, `TROUBLESHOOTING`). Result tokens include `OK`, `NOKEY`, `NOTTRUSTED`, `NOTFOUND`, and `BAD`.
- RPM’s own tests show a signed package returning `NOKEY` before the public key is imported and `OK` after import ([`tests/rpmsigdig.at`, RPM 4.14 commit `da3720f`](https://github.com/rpm-software-management/rpm/blob/da3720f62e57648fb1dc2a632744d38866139971/tests/rpmsigdig.at)).
- RPM’s verification-policy tests show that unsigned packages can return zero under digest-only or disabled verification, while signature-requiring policies return nonzero ([`tests/rpmvfylevel.at`, RPM 6.0.2 commit `a7f89af`](https://github.com/rpm-software-management/rpm/blob/a7f89afb57a98f6419d0eff35ca792198293b682/tests/rpmvfylevel.at)).
- Upstream defaults differ across releases: examined RPM 4.15–4.20 macros default to `%_pkgverify_level digest`, while RPM 6.x defaults to `all` (for example [`macros.in` at RPM 4.19.1](https://github.com/rpm-software-management/rpm/blob/98b301ebb44fb5cabb56fc24bc3aaa437c47c038/macros.in) and [`macros.in` at RPM 6.0.2](https://github.com/rpm-software-management/rpm/blob/a7f89afb57a98f6419d0eff35ca792198293b682/macros.in)). Distribution/vendor macros can also affect the effective policy.
- RPM 4.x verbose output commonly uses forms such as `Header V4 RSA/SHA256 Signature, key ID ...: NOKEY`; newer RPM can use `Header OpenPGP ... signature, key fingerprint ...: OK`. The current regex is not a stable cross-version trust protocol.

A local non-privileged check on Fedora 45/RPM 6.1.0 downloaded the published `Fulcrum-0.2.2-1.x86_64.rpm` and observed:

```text
rpm -Kv exit=0
Header OpenPGP V4 RSA/SHA256 signature, key fingerprint: 6fd50559c91ce60f3ef724e2c0201b3adbc3bf4c: OK
Header SHA256 digest: OK
Payload SHA256 digest: OK
```

The same asset returned `digests signatures OK` with `rpm -K` and exit 0. This confirms the current host/keyring can verify that asset, but does **not** prove behavior on every supported distribution or with an unimported key. Attempts to isolate the keyring with simple `_keyringpath` overrides still used the host rpmdb on this host, so isolated-keyring behavior must be tested rather than assumed. The attempted download of `Fulcrum-0.12.10-1.x86_64.rpm` returned 404 and is not used as evidence.

### 5. Trust-boundary implication

The releasing documentation distinguishes minisign over the downloaded payload from OpenPGP over the RPM header (`docs/agents/releasing.md:453-478`). The initial installer downloads the RPM directly and does not verify the minisign `.sig`; its header check and subsequent key import are therefore the relevant local gates (`scripts/install.sh:184-195`, `scripts/install.sh:261-425`).

Current code establishes three separate facts, not one end-to-end authenticity proof:

1. a signature-shaped line exists in verbose output;
2. the downloaded public key has the expected fingerprint;
3. the privileged command imports that key and asks `dnf` to install.

It does not establish that the header signature was made by the expected key, nor that its cryptographic verification passed. The phrase “Package signature verified” at `scripts/install.sh:314` is consequently stronger than the actual check.

### 6. Existing tests and coverage gaps

Both baseline suites passed on the unmodified worktree:

```text
FULCRUM_VERSION=v0.2.1 bash scripts/install.sh --self-test  -> exit 0, 20 ok cases
FULCRUM_VERSION=v0.2.1 bash scripts/install.test.sh         -> exit 0
```

CI invokes both commands (`.github/workflows/ci.yml:617-621`). The green baseline does not cover the reported defect:

- The outer RPM stub always answers `-Kv` and exits 0 (`scripts/install.test.sh:99-114`). There is no missing-`rpm` case on a `dnf`-only host and no nonzero-status control.
- The inner real-run unsigned case exercises only the specific `NOTFOUND` output (`scripts/install.sh:1014-1015`).
- Existing force cases are dry-run only (`scripts/install.test.sh:229-236`, `scripts/install.sh:1077-1082`), so they cannot detect the real `FULCRUM_FORCE=rpm` refusal contradiction.
- Dry-run output assertions such as “the plan checks the package header signature” can be satisfied by printed text even if the actual RPM invocation is removed (`scripts/install.test.sh:209-223`).
- The inner key-flow helpers already provide a useful pattern: tagged request logs, exact operation counts/order, and file-dependent key fixtures (`scripts/install.sh:706-980`). New signature cases should use the same non-vacuous style rather than adding more output-substring-only cases.

The earlier report `docs/research/installer-key-download-consolidation.md` explicitly lists the no-RPM fail-open and real forced-install behavior as coverage gaps and says they were out of scope for the focused key-download fix (`:192-197`). This card is the appropriate place to investigate them now.

### 7. Recommended failure contract

For a **normal, real RPM install**, the recommended contract is:

| Condition | Required outcome |
|---|---|
| `rpm` or another supported verification executable is unavailable | Refuse before key import or package installation; offer the AppImage alternative. Never set `signed=yes` merely because verification was unavailable. |
| Verification executable exits nonzero because it could not read/parse the package or otherwise failed | Refuse with an execution/verification diagnostic distinct from “unsigned”; preserve useful stderr in the diagnostic or log. No key import or privileged install. |
| Verification completes but output is empty, malformed, contradictory, or unrecognized | Refuse; do not infer either “signed” or “unsigned” from unrecognized output. |
| Package is unsigned / required header signature is absent | Refuse with the existing AppImage alternative. |
| Signature is `BAD`, `NOTTRUSTED` without a usable alternative, or signed by the wrong key | Refuse. |
| Signature is present but `NOKEY` because the expected key is not yet in the verification keyring | Do **not** reject merely because the host keyring lacks the key. Validate the expected public key and verify against a controlled keyring, or use an explicitly supported equivalent. |
| Expected key fingerprint matches and controlled verification succeeds | Proceed to the existing key-import/install flow exactly once. |

The implementation must distinguish **“could not verify”** from **“verified absent/bad”** in user-facing diagnostics. A single generic unsigned message would hide operational failures just as the current missing-RPM branch hides them.

### 8. Design options and trade-offs

**A. Remove `signed=yes` for missing RPM and capture RPM status, while retaining the current regex.**

This is the smallest change and closes the two specifically reported fail-open paths, but it leaves the broader trust problem: signature-looking `BAD`/wrong-key output can still pass, and verbose parsing remains version-dependent. It is suitable only if the card is deliberately narrowed to error handling, not if the goal is end-to-end package authentication.

**B. Require `rpm -Kv` exit 0.**

Rejected as a general fix. It rejects valid `NOKEY` pre-import states and can still accept digest-only success under host policy. It also discards the useful distinction between an unavailable key and a bad signature.

**C. Parse verbose output with a strict status/output state machine.**

Potentially workable for a narrowly supported RPM version set, but fragile. RPM calls verbose output troubleshooting output, formats differ across releases, and key IDs/fingerprints are not consistently available before key import. If chosen, it needs an explicit supported-version matrix and tests for every accepted/rejected result token; it should not be presented as a portable cryptographic API.

**D. Validate the expected key, import it into an isolated temporary keyring, then verify with explicit signature policy.**

Recommended direction for further design. This uses RPM’s verification engine rather than custom output parsing, binds the package to the already-authenticated expected key, and naturally handles the host’s missing-key state. It requires proof that the isolated keyring cannot inherit host keys and that the chosen backend/options work on the supported RPM versions. The subsequent real key import into the host keyring remains a separate privileged operation.

**E. Verify the minisign payload in the initial installer before RPM installation.**

This could provide an independent payload-authenticity layer, but it is a larger trust-model change and does not by itself prove the RPM header signature. It should be considered separately, not folded into this focused investigation without a new approved scope.

### 9. Behavioral test matrix and mutation proof

The eventual implementation needs real-run cases with independently controlled stubs and operation logs:

| Axis | Cases |
|---|---|
| Tool availability | `rpm` present; `dnf` present but `rpm` absent; supported alternative verification tool absent |
| Execution | exit 0; nonzero with empty output; nonzero with signature-looking output; stderr-only failure; non-RPM/malformed input |
| Output | valid `NOKEY`; valid `OK` with expected key; `BAD`; `NOTFOUND`; wrong key ID/fingerprint; empty/garbage/contradictory output |
| Key flow | expected fingerprint; wrong fingerprint; invalid key; key download failure |
| Force | normal RPM; `FULCRUM_FORCE=appimage`; explicitly decided `FULCRUM_FORCE=rpm`; unknown value; non-RPM platform |
| Dry-run | pinned version with RPM present/absent and each stub outcome; assert no downloads, key parsing, or privileged mutations and truthful plan messages |

Each refusal case should assert the semantic diagnostic class **and** zero key-import/package-install side effects. Success cases should assert exact operation counts and ordering, including exactly one final privileged operation. Dry-run assertions must observe stub calls, not just printed plan strings.

Mutation proof should use disposable copies, with a healthy unmodified control and one targeted mutation at a time:

- restore `signed=yes` on missing RPM → the missing-RPM refusal/no-side-effect case must fail;
- restore `|| true` or ignore a nonzero status when signature-looking output exists → the nonzero-with-signature case must fail;
- make the signature parser accept `BAD` or an empty result → the corresponding case must fail;
- bypass controlled verification or import into the host keyring too early → the key-binding/isolation case must fail;
- remove the dry-run suppression → no-network/no-mutation assertions must fail for the intended reason;
- change force dispatch → the explicitly selected force contract must fail.

Record the mutant, the exact case that reddened, and its observed log. A mutation that merely breaks an unrelated test is not proof.

## Evidence

### Local primary sources

- `scripts/install.sh:18-41` — intended RPM trust behavior and force documentation.
- `scripts/install.sh:126-132` — platform detection.
- `scripts/install.sh:184-195` — package fetch and dry-run behavior.
- `scripts/install.sh:261-335` — package download, missing-RPM fail-open, discarded RPM status, signature regex, and refusal.
- `scripts/install.sh:365-425` — key download/fingerprint validation and privileged install.
- `scripts/install.sh:428-439`, `scripts/install.sh:1114-1129` — force handling and fall-through dispatch.
- `scripts/install.test.sh:72-178` — outer PATH stubs, recorders, and assertions.
- `scripts/install.test.sh:186-287` — dry-run/force cases and self-test premise.
- `scripts/install.sh:484-980` — inner self-test and key-flow helpers.
- `docs/agents/releasing.md:453-563` — minisign/OpenPGP trust model, key fingerprint, and install-time gate.
- `README.md:54-95` — user-facing installer and manual key-import instructions.
- `docs/research/installer-key-download-consolidation.md:192-197` — prior scope and known coverage gaps.
- `.github/workflows/ci.yml:617-621` — installer test commands.

### External primary sources

- [RPM `rpmkeys(8)`, commit `b87011b8945fa7a323a48a3717598b1b28595357`](https://github.com/rpm-software-management/rpm/blob/b87011b8945fa7a323a48a3717598b1b28595357/docs/man/rpmkeys.8.scd) — verification policy, verbose-output warning, result tokens, and exit status.
- [RPM `tests/rpmsigdig.at`, commit `da3720f62e57648fb1dc2a632744d38866139971`](https://github.com/rpm-software-management/rpm/blob/da3720f62e57648fb1dc2a632744d38866139971/tests/rpmsigdig.at) — signed/unsigned, `NOKEY`, `OK`, and corrupted-signature cases.
- [RPM `tests/rpmvfylevel.at`, commit `a7f89afb57a98f6419d0eff35ca792198293b682`](https://github.com/rpm-software-management/rpm/blob/a7f89afb57a98f6419d0eff35ca792198293b682/tests/rpmvfylevel.at) — policy-dependent verification results.
- [RPM `macros.in`, RPM 4.19.1](https://github.com/rpm-software-management/rpm/blob/98b301ebb44fb5cabb56fc24bc3aaa437c47c038/macros.in) and [RPM 6.0.2](https://github.com/rpm-software-management/rpm/blob/a7f89afb57a98f6419d0eff35ca792198293b682/macros.in) — historical default-policy differences.
- [Fedora: Enforcing signature checking by default](https://fedoraproject.org/wiki/Changes/Enforcing_signature_checking_by_default) — distribution policy context.

## Unresolved Contradictions

1. **Force semantics:** `scripts/install.sh:40-41`, `:85-88`, and `:428-432` say `FULCRUM_FORCE=rpm` installs anyway, while the actual gate refuses an unsigned real install. The research does not choose a new override policy.
2. **Trust claim versus implementation:** comments and README describe header verification, but the current regex establishes signature presence only. The desired end-to-end guarantee needs to be explicit before selecting between strict parsing and controlled-keyring verification.
3. **Dry-run wording:** the script says it checks the header even though no package was downloaded and the result is ignored. The desired plan semantics need to be preserved without making a false verification claim.
4. **Adjacent fail-open paths:** `scripts/compose-updater-manifest.sh:695-739` also warns and continues when `rpm` is absent. This is release-manifest behavior, not part of the installer runtime path, and is outside this card unless a separate scope is approved.

## Gaps

- No supported-distribution/RPM-version compatibility matrix exists in this investigation. Before implementation, define which RPM versions/backends must work and test the chosen verification mechanism against them.
- Isolated-keyring behavior could not be established with a simple `_keyringpath` override on the local RPM 6.1 host; a real temporary-keyring probe is required before recommending that mechanism as implemented behavior.
- The product owner must decide whether `FULCRUM_FORCE=rpm` should intentionally bypass signature refusal, and whether that override should be restricted to a clearly documented unsafe path.
- No real privileged installation, real key import, or real `dnf` operation was performed. Published-RPM checks were read-only and non-privileged.
- **Next step:** after the force/trust contract is decided, plan the focused installer fix from this report, beginning with the controlled-verification design and the behavioral/mutation matrix above. Do not fold it into PR #82 or PR #83 without a new approved scope.
