---
status: current
last-verified: 2026-12-20
verified-by: local code/history research plus three independent read-only researcher investigations; live GitHub CI metadata
task: tsk_9adfdc21-6f73-4055-8a47-d17a61068c7e
---

# Installer key download: consolidate the fetch and test behavior, not prose

## Executive Summary

**Settled question:** why do the installer's two release-signing-key download paths produce different errors, and can one download path serve both missing-key and wrong-fingerprint cases without losing distinct refusals?

The failure is real and predates PR #82. `install_rpm` downloads `KEY_URL` twice on every successful real RPM install: once at `scripts/install.sh:353` and again at `scripts/install.sh:376-377`. The first failed download exits with `could not fetch the signing key`; the second path's expected `could not download the release signing key` is unreachable when that first download fails. The two commits (#78/`09815c2` and #76/`a6667e2`) independently added a fix for the same absent key file without reconciling them.

The test is substring-coupled to one of the two messages, but deleting or merely loosening that assertion would hide the production defect. The recommended direction is **one real key download followed by one fingerprint check**, with explicit behavioral tests for:

1. exactly one request to `KEY_URL` on a successful real install;
2. download failure → nonzero exit, a download-specific diagnostic, and no fingerprint refusal/import;
3. downloaded but unreadable/invalid key → nonzero exit and a key-validation refusal, not a transport error;
4. downloaded key with a different fingerprint → nonzero exit and the trust refusal;
5. dry-run → no key download and no privileged action.

The exact English sentence is not the security contract. A short stable semantic phrase can remain as a diagnostic anchor, but it must be backed by call logs and side-effect assertions. Consolidation should preserve the distinction between “I could not obtain the key” and “I obtained key material that failed validation.”

No production or test code was changed in this research session.

## Findings

### 1. Current control flow and root cause

- The key URL and independent expected fingerprint are defined at `scripts/install.sh:67` and `scripts/install.sh:69-76`. The fingerprint is deliberately hard-coded rather than read from the same source as the key.
- The RPM package has its own download helper at `scripts/install.sh:184-195`; this is separate from the duplicate key downloads.
- On a real RPM install, `install_rpm` fetches the package and establishes `key="$TMP/fulcrum-rpm-key.asc"` at `scripts/install.sh:262-264`.
- The first key request is `curl -fsSL --retry 3 -o "$key" "$KEY_URL" || die "could not fetch the signing key"` at `scripts/install.sh:353`. `die` exits 1 (`scripts/install.sh:80`).
- If that request succeeds, the non-dry-run branch performs the same request again at `scripts/install.sh:376-377`, with a different diagnostic.
- Only after the second request does the script extract and compare the fingerprint at `scripts/install.sh:379-382`.
- Dry-run takes the planning branch at `scripts/install.sh:359-360`; both real key requests are skipped.

Therefore:

| Situation | Current result |
|---|---|
| Real install, first key request fails | Exit 1 with `could not fetch the signing key`; second request is never reached |
| Real install, both key requests succeed | Key is downloaded twice, then fingerprint is checked once |
| Real install, first request succeeds and second fails | Exit 1 with the second download diagnostic |
| Dry-run | No key request; fingerprint value is printed as a plan |

This was reproduced locally, not inferred only from the source.

### 2. Historical cause: two fixes for the same defect

- #78/`09815c2` added the request inside the fingerprint-verification branch and the `could not download the release signing key` diagnostic. Its commit message documents the earlier missing-download/`got unreadable` failure.
- #76/`a6667e2` added the earlier request at line 353 and a different download diagnostic. Its commit message also documents the same missing-download defect and adds the file-dependent success case.
- `git blame` attributes the two requests to those separate commits. The second fix did not remove or reuse the first.
- The current installer blob contains both. The isolated PR checks for #76 and #78 tested different synthetic merge trees, which explains why each could pass while the combined tree failed.

### 3. Reproduction across revisions

Using disposable `git archive` copies, without modifying the worktree:

| Revision | `bash scripts/install.test.sh` |
|---|---|
| `5007349` | exit 0 |
| `2fedae7` | exit 1; same key-download self-test failure |
| `a19e9bc` (current `origin/main`, PR #82 merge) | exit 1; same key-download self-test failure |

At current `a19e9bc`, the inner self-test reports 17 passing cases and one failure:

```text
FAIL a key that cannot be DOWNLOADED is refused for that, not as a wrong key
  (exit 1 was right, but output lacked could not download the release signing key)
install: could not fetch the signing key
```

The outer harness invokes the inner self-test at `scripts/install.test.sh:279-287`; CI also invokes both harnesses at `.github/workflows/ci.yml:617-621`.

Live GitHub metadata agrees with the local reproduction:

- PR #82, run `50567970546`, job `156033037510`, `Shell scripts`: `Test the installer` failed and `Prove the installer exercises every platform` was skipped.
  https://github.com/archimedes-codes/fulcrum/actions/runs/50567970546/job/156033037510
- At investigation time PR #82 was already merged as `a19e9bc`; its only changed file was `src-tauri/tests/provider_gcloud_adc.rs`. Thus the card's description of PR #82 as open is stale, although its installer-related conclusion remains correct: this fix must be separate from the ADC test change.

### 4. The test is brittle, but the failure is not a false positive

The failing case is at `scripts/install.sh:868-870`. It requires the substring `could not download the release signing key` and forbids `refusing to import it`.

The harness generally checks exit status plus substring output, not complete output equality (`st_key_case` at `scripts/install.sh:702-721`). So it is **substring-coupled**, not exact-full-output-coupled.

The meaningful behavior is the distinction between transport failure and fingerprint failure. The current case's wording happens to select the second of two production paths. Merely accepting either existing sentence would make the red case pass while leaving two downloads in place.

The wrong-fingerprint case at `scripts/install.sh:848-849` uses a `gpg` stub that always returns a zero fingerprint (`scripts/install.sh:683-687`), regardless of whether the key file exists. Its forbidden `unreadable` substring is therefore not a robust proof that a real downloaded file was parsed. A replacement should make the stub derive its answer from file contents/existence and should assert that no import occurs.

The success case at `scripts/install.sh:881-882` does use a file-dependent `gpg` stub (`scripts/install.sh:765-776`), which is the better existing pattern for proving that the download is load-bearing.

### 5. Disposable mutation and call-count probes

Instrumented copies in a temporary directory recorded each case's stub log. The worktree remained clean throughout.

Current `a19e9bc` behavior:

| Self-test case | Key URL requests recorded |
|---|---:|
| wrong fingerprint | 2 |
| verified-package line | 2 |
| key download failure | 1 (then exit) |
| successful key download/verification | 2 |

The current suite still exits 1 only because of the message assertion; it does **not** reject the two successful downloads.

Mutation results:

| Disposable mutation | Self-test result |
|---|---|
| Remove first key request at line 353 | **Exit 0; all 18 cases pass** |
| Remove second key request at lines 376-377 | Exit 1 with the same message mismatch; first request still supplies the key |

This proves two things:

- the current tests do not pin “exactly one key download”;
- deleting the earlier request is a green mutation, so a future consolidation cannot rely on the existing message-only cases alone.

A future fix needs a healthy control and mutation proof for each new behavioral assertion. In particular, removing/bypassing the sole key request must make the success case fail for the intended reason, and adding a second request must make the request-count assertion fail.

### 6. Recommended behavioral contract

One real key request should occur immediately before fingerprint verification. The dry-run branch should continue to print the plan without downloading.

Recommended refusal taxonomy:

| Outcome | User-visible meaning | Required test observation |
|---|---|---|
| Key request fails | Download/transport failed; fingerprint check did not run | Exit nonzero; download diagnostic; no wrong-key/refusing-to-import message; no `gpg`, import, or `sudo` call |
| Download succeeds but key cannot be parsed | Key validation could not establish the expected identity | Exit nonzero; validation/unreadable diagnostic; no import or `sudo` call |
| Key parses but fingerprint differs | Downloaded key is not the trusted release key | Exit nonzero; fingerprint/trust refusal; no import or `sudo` call |
| Key fingerprint matches | Verification succeeded | Exactly one key request; verification precedes import; one privileged install operation |
| Dry-run | Plan only | Zero key requests; zero privileged actions |

A canonical download diagnostic is reasonable for usability, but tests should primarily assert the outcome class and observed operations. If a stable semantic substring is retained, it should be short and shared by the single production path—not two competing sentences.

### 7. Options considered

**A. Keep both requests and accept either error message.**
Rejected: preserves redundant network traffic and leaves the duplicate-download defect intact. A green test would no longer prove correct installation behavior.

**B. Consolidate to one request and retain only output-substring tests.**
Rejected as insufficient: it fixes the immediate red case but does not prove request count, verification ordering, or absence of privileged side effects. The green mutation above demonstrates this gap.

**C. Consolidate to one request and test behavior with input-derived stubs plus call logs.**
Recommended. It addresses both the production defect and the brittle-test concern while preserving distinct security outcomes.

**D. Collapse all failures into one generic refusal.**
Rejected: a network failure and a wrong cryptographic identity have different user meaning. The existing comments at `scripts/install.sh:371-375` explicitly require this distinction.

## Evidence

### Local primary sources

All line references are for `a19e9bc02631f7992c8be0b6a3d011defbc8a638` in `/home/daniel/Coding/Archimedes/fulcrum-installer-key-download`:

- `scripts/install.sh:67-76` — key URL and independent expected fingerprint
- `scripts/install.sh:80` — `die` exits 1
- `scripts/install.sh:184-195` — package download helper
- `scripts/install.sh:262-264` — RPM package/key paths
- `scripts/install.sh:337-353` — first key request and diagnostic
- `scripts/install.sh:359-382` — dry-run branch, second key request, fingerprint check
- `scripts/install.sh:399` — privileged key import/package install
- `scripts/install.sh:653-687` — key-specific curl failure stub and constant fingerprint stub
- `scripts/install.sh:702-721` — output assertions
- `scripts/install.sh:725-804` — file-dependent success stub
- `scripts/install.sh:848-882` — wrong-key, download-failure, and successful-download cases
- `scripts/install.test.sh:116-123` — failing network stub used by outer dry-run cases
- `scripts/install.test.sh:279-287` — inner self-test premise check
- `.github/workflows/ci.yml:617-621` — CI installer commands

### Git history and remote evidence

- #78: `09815c25579979fc09a6026a873c23b464729fbf`
- #76: `a6667e2e1b345ee4d6c9dc50a8ac37d19bd780b9`
- Current main/PR #82 merge: `a19e9bc02631f7992c8be0b6a3d011defbc8a638`
- PR #82: https://github.com/archimedes-codes/fulcrum/pull/82
- Failing CI job: https://github.com/archimedes-codes/fulcrum/actions/runs/50567970546/job/156033037510

Local revision, stub-log, and mutation evidence was directly observed on 2026-12-20. No live network installation or real privileged operation was performed.

## Unresolved Contradictions

- The card says PR #82 is open and CI red; GitHub now reports it **merged** as `a19e9bc`, with the installer failure also present on the resulting main push. The research conclusion is unchanged, but any later PR/update instructions must use current state rather than the card's stale wording.
- The card says detached `2fedae7` reproduces while base `5007349` passes. Local archived-revision runs confirm that exact result. The explanation is the combined installer tree, not a PR #82 installer edit.
- Existing comments claim the wrong-key stub's forbidden `unreadable` closes the absent-input hole. The stub always returns a fingerprint even when the file is absent, so that protection is weaker than the comment implies; the separate file-dependent success stub is stronger.

## Gaps

- The inner self-test does not currently assert per-case call logs, request counts, verification/import ordering, or absence of `gpg`/`sudo` after refusal. These need to be added to the future implementation's behavioral tests.
- The outer premise check requires only exit 0 and at least eight `ok` lines (`scripts/install.test.sh:280-286`); it does not pin the full case matrix. This is a separate harness-strength issue and need not block the focused installer fix.
- Broader installer coverage gaps noted by research (no-rpm fail-open path, real forced-install behavior, incomplete no-mutation observation) are out of scope for this focused key-download fix unless the implementation touches them.
- Live `KEY_URL` reachability and the committed key's real fingerprint were not tested; CI uses stubs. A separate non-privileged live smoke test would be needed to claim that end-to-end property.
- **Next step:** plan the focused installer change from this report, starting with one real key request and behavioral request/side-effect tests, then prove the new assertions can fail by mutation.
