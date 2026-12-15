# Known flakes

Every flake this repo has observed, with the evidence that identifies it and the
instruction to **re-run before investigating**. None of these is a drive-by fix.

## Status: some of these are FIXED, and reading an entry no longer means re-running

The opening rule below is right for an OPEN entry and wrong for a closed one, so
each entry now says which it is. **Neither `worker_e2e` entry below is one of them** — both stay
OPEN as of 2026-12-14: a real engine defect behind their error string was found and fixed
(the engine crate then named `fulcrum-harness`, PR (#59)), but measurement showed that fix does
not reach either test, so what remains is the unexplained empty-capture trigger (card #116).
Their entries carry a MECHANISM NOTE
saying so; **do not read "a real bug was fixed here" as "this entry is closed".**
⚠ **A SECOND mechanism note, dated the same day, revises the first one for the deny entry — read
`docs/research/empty-capture-trigger-the-artifact-nobody-read.md` first.** It reads the deny entry's
real CI failure log (`43787599220`, recovered with `--attempt 1`) and finds that its head pinned a
crate with BOTH #122 guards alive, so the guard contradiction IS that entry's cause — while WHY its
capture was empty stays open. That note also corrects three instruments in the entries below: the deny
entry's failing leg is **macos-latest** (`43787599220` only — `43881764169`'s ubuntu label is
correct and stands), its `grep -c` check was void because the line it greps for goes to an unarmed
file, and the instrument it recommended (a `frameSeq` monotonicity assertion) does not observe the
defect it was proposed for — see the corrected reason at the instrument paragraph below.
**Four entries were closed on 2026-12-10** —
three this repo plus `tool_child_reads_eof_on_closed_stdin` in the engine, and the
engine's `a_slow_stream_completes_but_a_silent_stream_errors` alongside it (named
below because its entry is still here, but its test does not run from this
checkout) — after a claim that they "need an owner" turned out to be a scheduling
gap rather than a technical wall. **Count them from the `— FIXED` / `— DELETED`
markers rather than from this sentence**, and note the two pre-existing `**FIXED**`
entries further down (`WebSearchSection`, `MessageBubble`) are not from this
pass.

**Check the entry's own status
before re-running anything** — a fixed flake that reddens again is a NEW incident,
not the old one, and the fix is in the commit named in the entry.

The three that are fixed and still live HERE (the two engine-side ones are in
`archimedes-codes/fulcrum`, whose tests do not run from this checkout at all):

- **`update_release_notes::a_slow_response_times_out_to_no_body_within_the_bound`
  — FIXED, and the fix is an injected bound rather than a wider ceiling.** It ran
  the 5 s production bound against a 10 s mock and asserted `elapsed < 9 s`, a
  FIXED 4 s margin. `fetch_release_body` now delegates to
  `fetch_release_body_with_timeout`, so the test injects **200 ms** and asserts
  under **2 s** — a 10x margin at 1/25th the runtime — and `REQUEST_TIMEOUT` is
  pinned at 5 s by an assertion in the same test. **Mutation-verified twice:**
  deleting `.timeout` fails at 10.01 s; widening the constant to 30 s fails on
  the pin. Do NOT widen either number again.
- **`mail::resilience::custom_session_url_persists_across_provider_reconnect_and_shutdown_aborts_hung_tasks`
  — FIXED, and the ceiling is DERIVED.** Its ceiling was a literal 4 s against a
  2.5 s cap (a 1.5 s margin). `SHUTDOWN_DRAIN_TIMEOUT` is now `pub(crate)` and
  the test asserts against `SHUTDOWN_DRAIN_TIMEOUT * 3`, so the margin scales
  with the production value instead of drifting from it. **A paused clock was
  tried and REJECTED by measurement** — `#[tokio::test(start_paused = true)]`
  panics at the connect, because this test does real wiremock HTTP and a fake
  clock does not advance a socket. Mutation-verified: stretching the drain to 4x
  the cap fails with `took 10.001s (ceiling 7.5s)`.
- **`agent::childproc::tests::tool_child_reads_eof_on_closed_stdin` — DELETED, in
  the engine.** Its own docblock said it "passes with OR without `closed_stdin`"
  on a host whose cargo stdin is `/dev/null`. Measured: neutering `closed_stdin`
  left it GREEN while `bash_without_stdin_reaches_eof_instead_of_the_deadline`
  went RED. So the entry below is now history; the EFFECT is pinned by the
  re-exec test and the SHAPE by the constructor census.

The one that is fixed but is a PRODUCT bug rather than a test bug:

- **`commands::settings::tests::provider_login_oidc_surfaces_the_manual_url_when_the_callback_fails`
  — FIXED AT THE CAUSE, and the entry below misfiled it.** It was filed as a
  flaky test; the race is in `CallbackServer::bind_with` in the engine, which
  probed a free port, DROPPED the listener, and re-bound the same number. The
  ephemeral branch now retries on `EADDRINUSE` (bounded, errno-matched, not
  message-matched). **The test needed four attempts to become non-vacuous** and
  the reason is worth keeping: dooming a PORT is unreachable because the OS hands
  out ephemeral ports from a wide non-repeating range (20 consecutive probes
  returned 20 distinct numbers), so the pin dooms an ATTEMPT INDEX instead.
  Mutation-verified against the pre-fix shape.

Read this file when a test goes red and the diff does not plausibly reach it. The
discriminator for most entries is the same: **a failure at a commit whose diff
cannot reach the failing test is proof of a load flake, and the check is one
command** — `git show --stat --format="" <sha>` — so run it before reading the
assertion.

Two rules apply to every entry here:

- **Cite a flake by CI run ID, not by head SHA.** After squash-merge the
  per-issue commits are unreachable from `main`, so `gh run view <id>` is the
  durable handle (see the squash-orphan entry in `repo-gotchas.md`).
- **Match on the test NAME, never the line number.** Every line number these
  entries once recorded has already moved; the quoted assertion is the part that
  survives the object.

- **`src/components/SpacesList.test.tsx`'s
  `lists the Archived rows in RECENCY order when the store's input order (the Manual order) disagrees`
  flakes on Windows with a TIMEOUT, and the mechanism is NOT located — re-run, and
  do not read the entry below as a fix.** Observed 2026-12-10 on CI run
  `48493728227` (`push`), job `148970716406`, step `pnpm test`:
  `Error: Test timed out in 20000ms.` The junit artifact for that run reports the
  test at **22.25 s** while its **74** siblings in the same file ran at a median
  of **0.041 s** (max 0.430 s), and the SAME run had two other far-above-neighbour
  tests (`ChatStream` 19.67 s, `App.test` 16.70 s) — a runner-wide slowdown, not
  one broken test. **Locally the file is 75/75 in ~2.6 s and stayed green across
  four runs including one under 8-way CPU load**, so it is not reproducible here.
  **The diff-reachability check the header prescribes is decisive and was run:**
  `git show --stat --format="" 6119832e` is ONE markdown file, +35/-3, and
  `git diff --stat 2275ee1f 6119832e` shows that same file is the ONLY difference
  between it and the commit whose Windows leg was green. `gh run rerun 48493728227
  --failed` went green on the FIRST attempt (attempt 2, all four jobs, including
  the `pnpm build` step attempt 1 never reached).
  **What was RULED OUT by reading, and why that is not a mechanism.** The test body
  is fully synchronous — no `waitFor`, no timer, no fake clock — so a 20 s timeout
  is a hang rather than a lost race, and none of the candidates can hang: the sort
  under test is one bounded `Array.prototype.sort` over two ids, `taskBadgeOf` is a
  map lookup, `SpacesList` has exactly ONE `useEffect` and it is gated by
  `hasStagedSessions` (the fixture carries no `stage`, so it stays closed), and no
  row component writes to a store, so there is no render loop. **The honest
  statement is therefore "a loaded Windows runner", which is a well-supported
  signature and NOT a proven cause** — the run's jsdom churn was heavy (314
  environments, 421 s of tracked time against a 336 s wall clock), and this entry
  does not guess further. Match on the test NAME; the line number moves.

- **`src/components/MessageBubble.codeblock.test.tsx`'s
  `renders a \`%s\` fence genuinely highlighted` (the `it.each` JSON case) flakes**
  — it intermittently renders the unhighlighted fallback through shiki's async
  path. Pre-existing, unrelated to whatever you just changed: if it fails once,
  re-run before investigating. It needs an owner, not a drive-by fix.
- **`src-tauri/tests/worker_e2e.rs::subagent_dispatch_end_to_end_real_workers` flakes, is
  undocumented elsewhere, and needs an owner — not a drive-by fix. STILL OPEN: the #122 guard
  contradiction fixed in the engine does NOT close this entry (see the MECHANISM NOTE on the entry
  below), because this test additionally asserts on CAPTURED TEXT.** It intermittently fails
  `the subagent dispatch Completed (not Failed), got {"isError": true, "text": "subagent failed:
  the subagent settled with no output"}` — a real-worker spawn that settles before its output
  rendezvous. **Five observations were filed, one per OS leg — but only ONE of the five carries this
  entry's error string, and the other four are corrected here rather than deleted.** The five run
  IDs, each measured with `gh run view <id> --attempt 1 --log-failed | grep -c "the subagent settled
  with no output"`:
  - `41280792380` (ubuntu, PR #142 — which then PASSED on re-run at the same SHA) — **count 1**,
    533,327 bytes. The only one of the five that evidences this entry.
  - `41052924099` (macOS) — **count 0**, 463,010 bytes. A **temp-dir-census-only** red:
    `Running tests/worker_e2e.rs` … `test result: ok. 6 passed; 0 failed` (suite `1536 passed; 0
    failed`), then the job died on `error: the Rust test suite left 1 new directories in
    /private/var/folders/… — #96's leak is back`.
  - `41228486025` (macOS, PR #140) — **count 0**, 474,176 bytes. Same shape:
    `test result: ok. 6 passed; 0 failed` (suite `1602 passed; 0 failed`), then the same census
    `error:` line.
  - `41188804029` (macOS, PR #137) — **count 0**, 469,397 bytes. A **different assertion in this
    same test**: `assertion 'left == right' failed: system + user + assistant` with `left: 2 / right:
    3` — the recorded request array carries only `system` and `user`.
  - `41054872558` (Windows) — **count 0**, 334,337 bytes. A **different assertion in the OTHER
    test**: `the SubagentDispatch arrives within the bound`.

  **Four of the five citations do not evidence what this entry said they evidence.** The run IDs are
  KEPT — they are real reds on real legs, and deleting them would destroy the only record that those
  runs were ever red — but read them as observations of *something*, not as five observations of this
  string. **Cite these run IDs, not the head SHAs**, and cite them WITH the attempt: `gh run view <id>
  --log-failed` returns the **default (latest) attempt's** failed-job log, so a re-run that went
  green yields **0 bytes** without the log having expired — `41280792380` measured exactly that way
  (its latest attempt is `run_attempt: 2`, `success`, so the bare command prints **0** bytes). The
  durable form is **`gh run view <id> --attempt 1 --log-failed`**, and it is what produced every byte
  count above. Four of the five are unreachable from `main` (one is not even
  a local object), which is the squash-orphan trap this file already records — `gh run view <id>` is
  the durable handle, and the quoted assertion above is the version that survives the object. Only
  PR #142's case is verified Rust-free in its diff; the older four were not audited. But three OSes
  and five unrelated checkouts is not one branch's bug, and same-SHA pass/fail across legs is the
  load signature — **with the caveat that the "three OSes" now rests on the legs these runs actually
  failed on (`41280792380` ubuntu, `41052924099` / `41228486025` / `41188804029` macOS, `41054872558`
  Windows), not on five observations of one string.**
  So re-run the job before
  investigating, and do not go hunting for a Rust fix when the diff is TypeScript. Note the
  assertion's line number moves with the file (`:1287` and `:1314` were both observed) — match on
  the test name, never the line. **An empty capture reddens this test EVEN WITH the #122 guard
  contradiction gone** — it asserts `metrics["output"] == "the answer is 42"`, so the trigger behind
  it (card #116, `docs/research/settled-with-no-output-two-guards-one-rule.md` §7) is the thing that
  is still open here, not the two guards. **That conclusion stands; its mechanism needed a
  version caveat, and the caveat is now measured.** On 0.12.11 — today's pin — the guard that would
  have relabelled the outcome is gone, so `assert_eq!(closed["status"], "completed", …)` is assertion
  **#1** of the chain and reddens **first** (the error string then rides the payload rather than
  standing alone), and `metrics["output"] == "the answer is 42"` is **#3**. The two `worker_e2e`
  tests therefore redden at *different* assertions for different reasons on today's pin; do not
  replay the deny entry's inference chain against 0.12.11.
- **`src-tauri/tests/worker_e2e.rs::the_definition_permission_deny_refuses_the_child_real_worker`
  — STILL OPEN, and this entry's ORIGINAL DIAGNOSIS WAS WRONG. It is a load flake, but the mechanism
  it was filed under is refuted; the real one is unexplained (card #116).** Read the mechanism note
  at the bottom of this entry BEFORE re-running or investigating. **KEEP RE-RUNNING IT** — the
  flakiness is real and unresolved; what changes is what you do after the re-run goes green.
  It fails at `assert!(!sub_is_error, "the dispatch Completed (the refusal is inside the capture),
  got {sub_result:?}")` — the same real-worker rendezvous shape as `subagent_dispatch_end_to_end_real_workers`,
  in a different test, so the file has TWO flaky real-worker dispatch tests and fixing one will not
  fix the other. **Two observations, on two different OS legs — read the label per run, it is NOT one
  label for the pair:** CI run `43881764169` (**ubuntu**, `push`, at `ad86d157` / PR #200's squash)
  and CI run `43787599220` (**macos-latest**, `push`, at `74e38fa1`). Measured per run with
  `gh api repos/archimedes-codes/archimedes/actions/runs/<id>/jobs`, on attempt 1: `43881764169` →
  ubuntu-latest `failure` with windows and macos `success`, so its **ubuntu** label is CORRECT and
  stands; `43787599220` → **macos-latest `failure`** (failing step `cargo test (data dir redirected
  via HOME)`) with ubuntu-latest and windows-latest BOTH `success`, so the "ubuntu" half of that
  run's old label was wrong. Both runs' `event` really is `push` on `main`. **Recover the log with
  `gh run view <id> --attempt 1 --log-failed`** — `43881764169` → 406,911 bytes, `43787599220` →
  351,966 — because the bare `gh run view <id> --log-failed` returns the LATEST attempt's log and
  both of these went green on re-run, so it prints 0 bytes for them. Cite the run IDs, not the SHAs,
  per the squash-orphan rule. **The load signature here is stronger than a same-SHA split, and it is the one
  that settles it: `74e38fa1` is a DOCS-ONLY commit** — `git show --stat` on it is one file,
  `docs/features/anthropic-output-ceiling-known-gaps.md`, +158 lines — and a markdown file cannot break a
  real-worker permission test. When a red appears at a commit whose diff cannot reach the failing test,
  that is the proof, and the check is one command (`git show --stat --format="" <sha>`), so run it before
  reading the assertion. The `ad86d157` case was additionally proven by tree-identity: its tree is
  byte-identical to PR #200's head, which had already passed all three OS legs on BOTH its `push` and
  `pull_request` runs. **`gh run rerun <id> --failed` went green on the first attempt both times.**
  **This entry's `grep -c` check was VOID — the `0` measured nothing, and the honest replacement is
  that a negative grep here proves nothing.** This entry used to record that "this one did NOT
  co-occur with the temp-dir census guard (`grep -c` over the failed log printed `0`)". Three things
  are wrong with that, and the first two are load-bearing. **(a) The line was never available to be
  found.** The line it greps for (`worker pump lagged …`) is emitted engine-side into
  `diagnostics::record`, which appends to a **file** (`<dir>/diagnostics.log`) and returns
  immediately unless a host armed a directory with `diagnostics::init`. The test harness leaves
  `StartEnv::diagnostics_dir` at `None` — the load-bearing default; `from_parts` never takes the
  field, and no call site under `src-tauri/tests/` calls `with_diagnostics_dir` — and the test
  process never calls `diagnostics::init` (only the Tauri setup in `src-tauri/src/lib.rs` does, which
  these tests never enter), so the child is unarmed too. **(b) The entry never names its grep
  pattern**, so what that `0` measured cannot be recovered from the docs at all — even re-running the
  check would not reproduce the original claim. **(c)** A census co-occurrence was never the thing
  to look for in the same log anyway: the census guard fails its OWN step, after `cargo test`.
  **Replace the claim with this one: no frame-loss site in this path is observable in a CI log for
  these two tests, so a negative grep here proves nothing.** A red here is still one incident — the
  census guard runs in a separate step and did not fire in either run — but that now rests on the
  step list, not on a grep of a log that could not have contained the line.
  **A THIRD observation, on a leg this entry had not seen: run `47617838237` (macOS, `push`), job
  `145981929084`, step `cargo test (data dir redirected via HOME)`.** With the first two it is now
  three observations on three legs, so no leg is safe. **That sentence was wrong when written and is
  corrected here: the first two were NOT both ubuntu** — `43881764169` failed on ubuntu-latest and
  `43787599220` failed on macos-latest (per-run `gh api …/actions/runs/<id>/jobs`), so `47617838237`
  is the SECOND macOS observation, not the first. What the sentence was reaching for still holds, and
  is now stronger: the string has since been observed on **all three** legs. Recover this log with
  `gh run view 47617838237 --attempt 1 --log-failed` → **470,742** bytes; the bare form returns 0
  bytes because the re-run went green. The captured panic is the
  registered assertion verbatim, including the payload: `the dispatch Completed (the refusal is
  inside the capture), got Object {"content": Array [Object {"text": String("subagent failed: the
  subagent settled with no output") …}], "isError": Bool(true)}` — match on the test name and this
  text, never the line number (`:1975` here, and the entry's opening already warns it moves).
  **The signature for THIS one is the same-SHA split, not a docs-only diff:** the `pull_request` run
  at the identical commit, `47617842389`, passed the macOS leg outright, and the branch's whole diff
  (75 files) does not contain `src-tauri/tests/worker_e2e.rs` — it adds a *sibling* integration test
  file, so the file that redded is untouched. `gh run rerun 47617838237 --failed` went green on the
  first attempt (new macOS job `145987482828`), third time, first attempt each time.
  **MECHANISM NOTE (2026-12-14) — the "two #122 guards" diagnosis for this entry does not hold, and
  the fix that shipped does NOT close it.** The guard contradiction was real and is fixed in the
  engine (the crate then named `fulcrum-harness`, PR (#59)) — see
  `docs/research/settled-with-no-output-two-guards-one-rule.md` for the full mechanism. But three
  measurements say it is not this entry's cause:
  1. **The error string does not identify a guard.** `"the subagent settled with no output"` is
     produced by `settled_outcome` — the SUPERVISOR-side guard, which the fix does **not** touch —
     as well as by the deleted child-side one. The string cannot tell you which guard fired.
  2. **Restoring the deleted guard does not redden this test — measured, not argued.** The deleted
     arm was put back in the engine and this worktree rebuilt against it: this test **passes**
     (exit 0, 1 passed). So does its sibling. Both children have a NON-EMPTY capture, and the
     deleted guard only fires on an *empty* `Completed`. Be careful which string is the capture —
     they are not the same kind of thing in these two tests:
     - here, the capture carries the child's **denied `bash` tool result** (`"refused by the
       file-access policy"`, asserted separately); the child's own final streamed answer is
       `"blocked by the definition"`, and `"all done"` belongs to the **PARENT's** second stream.
     - in the sibling, `metrics["output"] == "the answer is 42"` is the child's captured **final
       answer**.
  3. **A test that PASSES cannot separate the two guards.** Guard B's condition is
     `content_is_effectively_empty(&output)`, and both tests' captures are non-empty, so guard B is
     never entered — on the healthy path or the flaking one until the capture empties. The input that
     separates the guards **is** the flake's input.
  **So: what is actually open here is the EMPTY-CAPTURE TRIGGER — why the capture was empty in the
  first place (card #116).** The fix makes an empty capture surface as a *successful-but-silent*
  child instead of a loud failure, which makes the trigger **harder to see, not gone**. If this test
  reddens again, do NOT re-run and move on believing the guards were the problem: establish why the
  capture was empty — and when you do, start from the child's FINAL ANSWER, not its tool output.
  Note also that guard B sits in the PARENT's `worker/core.rs` (`send_subagent_result` resolves
  `parent_session_id`), so every one-level subagent dispatch passes through it — it is on the
  ordinary path and is NOT engine-internal, which is exactly why its unreachability from a green test
  is a statement about the test and not about the code.
  **MECHANISM NOTE (2026-12-14, SECOND) — the guard contradiction IS this entry's cause, and the
  artifact that proves it had not been read. Read
  `docs/research/empty-capture-trigger-the-artifact-nobody-read.md` before re-running.** The first
  mechanism note above is right that the error STRING cannot identify a guard, but it was never
  tested against the assertion three lines EARLIER in the same test, which can. Three measurements:
  1. **This entry's failing run executed a crate with BOTH guards alive.** Run `43787599220`'s head
     `74e38fa1` pins `fulcrum-harness = "0.3.2"`, cited twice so it is re-checkable:
     `git show 74e38fa1:src-tauri/Cargo.toml` line **121** reads `fulcrum-harness = "0.3.2"`, and
     `git show 74e38fa1:Cargo.lock` resolves `name = "fulcrum-harness"` / `version = "0.3.2"` /
     `source = "registry+https://github.com/rust-lang/crates.io-index"`. Guard B was ALIVE there —
     its `Inbound::SubagentResult` arm reclassifies an effectively-empty `Completed` with no
     tool-activity condition (`grep -c "settled with no output"` → **2** in that version's
     `src/worker/core.rs`); today's pin, `0.12.11`, has the same arm as a documented pass-through
     with **0** occurrences of the string. **An earlier reading of this note quoted the wrong patch
     for that pin; the line number it gave was right and the version string was off by one.** The
     conclusion is
     unaffected — the guard is alive anywhere in the 0.3.x line (`grep -c "settled with no output"` →
     **2** in 0.3.2's `src/worker/core.rs`, and 2 in every other 0.3.x release checked) and only the
     0.12.x line is free of it. Every observation on card (#116) was filed against the 0.12.11
     reading; PR (#59)'s deletion is a change to the code that PRODUCED them.
  2. **The sibling assertion in the same run identifies the guard.** The test asserts
     `closed["status"] == "completed"` BEFORE `assert!(!sub_is_error, …)`, and libtest stops at the
     first failure — so the status assert PASSED. `finish_subagent` writes that status from the
     outcome guard A produced, and only THEN calls `sink.deliver`; guard B is downstream of `deliver`.
     A `Completed` reaching assertion (2) as `isError: true` therefore means **guard B manufactured
     the `Failed` after the close event**. The two-channel disagreement is the mechanism, measured.
     (Limit: "assertion (1) passed" is an inference from libtest's fail-fast, not a printed line.)
  3. **Two of this entry's own instruments are wrong.** Its label sentence covered BOTH early runs
     with one "ubuntu, `push`", and that is wrong for ONE of them and right for the other:
     **`43787599220`'s failing job is `macos-latest`** — `gh api
     repos/archimedes-codes/archimedes/actions/runs/43787599220/jobs` → macos-latest `failure`
     (step `cargo test (data dir redirected via HOME)`), ubuntu-latest `success`, windows-latest
     `success` — while **`43881764169`'s `ubuntu` label is CORRECT** (ubuntu-latest `failure`, the
     other two legs `success`) and stands. Both runs' `event` is `push`. And its `grep -c` = 0 check
     is VOID, for the reason spelled out in the entry body above: `worker pump lagged` goes to
     `diagnostics::record`, which appends to a FILE (`<dir>/diagnostics.log`) that is UNARMED on both
     sides here (`StartEnv::from_parts` never takes `diagnostics_dir`, it stays `None` — the
     load-bearing default — and no call site under `src-tauri/tests/` calls `with_diagnostics_dir`;
     the test process never calls `diagnostics::init`, only `src-tauri/src/lib.rs`'s Tauri setup
     does), so **the line was never available to be found**, and the entry never names the grep
     pattern, so the `0` cannot even be re-derived. Of eleven
     frame-loss sites between the child's stdout and `feed_capture`, **none** is observable in a CI
     log for these two tests — which is why this flake survived.
  **What is STILL open, and this note does not close it: WHY the capture was empty.** Four candidate
  mechanisms are refuted by code (a two-message-id capture, `is_bookkeeping_message_id` — which is
  exact-field-equality and unreachable because no wire carries a `messageId`, a cancel, and the
  salvage races). Two survive, both feed-side and making OPPOSITE latency predictions: `Lagged` on
  the parent's 256-slot broadcast, and the child's two stdout writers reordering (`frameSeq` is
  stamped OUTSIDE the per-line mutex; there is **no ENGINE reader, and no reader that checks ordering
  against causality** — the one desktop reader,
  `worker_smoke.rs::every_frame_after_start_carries_a_monotonic_frame_seq`, reads it off the real
  wire and asserts only CONTIGUITY: `seen[0] == 1`, then `pair[1] == pair[0] + 1` over
  `seen.windows(2)`). The forced reproduction's 15 s is
  the retry ladder (1+2+4+8 s), so it discriminates nothing.
  **THE INSTRUMENT — and the version this note first shipped recommended the wrong one, so read this
  paragraph and not the sentence it replaces.** An earlier draft of this note said "assert `frameSeq`
  monotonicity at the parent's read task". **Monotonicity is the wrong assertion, but NOT for the
  reason this note first gave — corrected 2026-12-15, and the correction matters because it changes
  what the replacement has to buy.** The note claimed a reordering PRESERVES contiguity, since frames
  7 and 8 written in either order are still the set {7,8}. That reasoning is wrong about the
  assertion as written: `worker_smoke.rs` pins `pair[1] == pair[0] + 1` over *adjacent* frames, and a
  two-frame reversal `[8, 7]` **does** trip it. The real defect of the recommendation is **scope**,
  not blindness: that pin reads only the first three stamped frames of a startup-only session
  (`subagentEnabled: false`, no `prompt` frame, so no turn runs), so the answer-chunk-versus-settle
  pair this candidate is about is never in what it observes — and no other reader observes it either.
  So the recommendation is replaced with BOTH of its halves, which together close the scope gap:
  - **The assertion:** "a causally-preceding chunk's `frameSeq` is **LESS THAN** a later-in-log
    settle's" — a causal-ordering invariant over `frameSeq`, not a monotonicity/contiguity pin.
  - **The vantage point:** the **parent's `supervisor.log`**, armed with
    `debuglog::init(true, Some(scratch))`. The parent's read task is **one sequential loop** that
    logs every inbound line and then `send`s it, in read order, so **the order lines appear in that
    file IS the order `feed_capture` sees** — an ordering violation there is an ordering violation in
    the capture feed.
  Both halves are this plan's Spec **Decision 2** (the discriminator is a causal-ordering assertion;
  the existing pin's limitation is scope, not blindness — see the correction above) and **Decision 3**
  (the log's line order is the capture feed's order),
  and neither needs an engine change: `debuglog::init` is `pub`, and — smaller than the note first
  said — `StartEnv::with_diagnostics_dir` **already exists and is `pub`** in the pinned crate
  (`src/worker_types.rs`), with the child **already inheriting the parent's directory**
  (`worker/manager/subagent_flow.rs`:
  `let env = env.with_diagnostics_dir(parent_env.diagnostics_dir.clone());`). So arming the always-on
  channel is ONE test-side builder call on the parent's env, not an engine change.
  **⚠ The instrument's stated blind spot, so a clean result is not read as "case closed":** the log
  point is BEFORE the parent's broadcast and before `feed_capture`, so it cannot see a frame dropped
  after it — a `Lagged` drop, or `feed_capture`'s silent `else { return; }`. The candidates are
  therefore separated by a **three-way** reading: the reordering shows up as an ordering violation in
  the log; `Lagged` AND the silent-drop site both show up as **a clean log with an empty parent
  outcome**, which localises the loss inside the parent, past the log point. (Spec Decision 4.)
  **⚠ Every log this entry cites is reachable TODAY — the "logs expired" reading is void.**
  `gh run view <id> --log-failed` returns the **default (latest) attempt's** failed-job log, so a run
  that went green on re-run yields **0 bytes** with nothing having expired; that is where the old
  "only one failing log remains reachable" claim came from, and it was an artefact of the missing
  flag. **The durable form is `gh run view <id> --attempt 1 --log-failed`**, measured: `43881764169`
  → **406,911** bytes, `47617838237` → **470,742**, `41280792380` → **533,327**, `43787599220` →
  **351,966** — each carrying the registered string exactly once. **The advice that survives, and
  should be followed: archive any observation into the repo the day it is seen.** What dies is only
  the inference from a `0`: a `0` from the default attempt means "the latest attempt was green".
  **⚠ And the string is NOT rare enough to treat one green run as a fix. **Eight runs since
  2026-12-06 (26 in the full 30-day window) carry it, three of them `push` runs on `main`.**
  Measured 2026-12-14 by scanning this repo's `CI` workflow over a 30-day `created=` window
  (`gh api
  "repos/archimedes-codes/archimedes/actions/runs?created=>=<30-days-ago>&per_page=100" --paginate`
  → **604** runs, **580** of them `CI` push/pull_request), then a per-attempt
  `gh run view <id> --attempt 1 --log-failed | grep -c "the subagent settled with no output"` on
  each: **26 runs** carry the string, of which **8** are dated 2026-12-06 or later —
  `47617838237` (2026-12-06, macos — this entry's third observation), `47793546871` (2026-12-07),
  `47856715572` (**2026-12-07, `push` on `main`**, windows + ubuntu red), `48122857738` (2026-12-08),
  `48162069460` (**2026-12-08, `push` on `main`**, ubuntu), `48194246087` (**2026-12-09, `push` on
  `main`**, macos), `48571832052` (2026-12-10, a **feature branch**, `pull_request`) and
  `48946418032` (2026-12-12). **25 of the 26 are THIS entry's test and one
  (`47793546871`) is both this entry's and the sibling's.** Re-derive the count with that instrument
  rather than trusting the integer, and note the floor it has: such a scan **under-counts**, because a
  run whose failing attempt's log has aged out returns 0 bytes and is then indistinguishable from a
  green one.
  **The limit that must travel with the count: the engine pin bump to 0.12.11 (`96fcba32`,
  2026-12-14) has ONE green run on `main` behind it, and one green run is NOT evidence of absence at
  this rate** — the observed rate is roughly one observation every one to three days, and the newest
  observation here (`48946418032`, 2026-12-12) is two days old on a branch, not on `main`. The bump
  changes WHICH assertion reddens (see the sibling entry's caveat), not whether the capture empties.
  **THE OBSERVATION (2026-12-14, card #116 Task 3) — the instrument was BUILT and RUN, and the
  second shape of this entry's "Done when" is the one that happened: the trigger was NOT identified
  by a reproducing measurement, and it is proven unreproducible across N = 10 local observations with
  the instrument named. Reproduce it with `cargo test --test subagent_capture_ordering
  -- --nocapture` (ten consecutive runs, each exit 0 and 1 passed, 62 parsed inbound lines with
  `skipped = 0`, and `metrics["output"]` non-empty every run), read
  `docs/research/empty-capture-trigger-the-artifact-nobody-read.md` §8 for the full record, and KEEP
  THIS ENTRY OPEN — a local non-reproduction on a two-chunk mock stream is not a fix, the observed CI
  rate is still roughly one every one to three days, and the empty capture never occurred locally, so
  nothing here exercised the empty-capture path at all.** Three things travel with that sentence and
  must not be dropped when it is quoted: **(1) the instrument's sensitivity is proven by MUTATION 1,
  not mutation 2** — inverting the assertion's comparison reddens a correctly-ordered wire with 5
  violations — **every one of the 5 ordered pairs the scan `comparisons` count reports (§8's run
  table in the research doc: 3 chunks, 2 settles, 5 COMPARED)**, not an arbitrary subset. That
  "5 of 5" is a DERIVATION and not a measured list of five violations: the inverted predicate is
  total over the scan's comparison set, so the count is 5 by construction on a wire with 0 clean
  violations. So the assertion demonstrably fires when its ordering is broken; mutation 2
  (`stamp_outbound` moved INSIDE the stdout lock, via a temporary `[patch.crates-io]` over a writable
  copy of the extract, never by writing the registry extract) could **not** be made to redden
  anything, and the controlled experiment says why: reverting the engine copy to byte-identical while
  the patch stayed live left the inverted test reddening with the SAME 5 violations (again all 5 of
  the 5 `comparisons`, by the same derivation — the figure is total-over-the-comparison-set, not a
  second count), so that mutation has no observable effect on this fixture's wire.
  **The instrument is proven sensitive; it is NOT
  proven sensitive to candidate (B) specifically, because nothing in the run forces the child's two
  writers to contend** — that is a stated gap, not a result. **(2) The absence of a
  `worker pump lagged` line is WEAK evidence here, not strong:** the always-on channel WAS armed
  (`diagnostics::init` + `StartEnv::with_diagnostics_dir`, `diagnostics.log` written on all ten runs)
  and the witness was silent, but a 256-slot broadcast does not lag on a two-chunk mock stream, so
  row 3's absence is expected rather than informative. **(3) A NEW candidate, previously
  unrecorded on this card: the child stamps the SAME `frameSeq` twice.** All 10 recorded runs
  (§8's run table in the research doc) and both inversion samples (14 and 20 runs) carry
  a collision at `frameSeq = 21` — once for `event`/`agent_settled`, once for
  `sink-frame`/`tool_call_update`, delivered adjacently — plus number GAPS on every run (parent
  `[9, 11]`, child `[9|10, 13|14, 23, 28|29|30]`). Both are intrinsic to the **pristine** crate and
  need no mutation to observe. They are consistent with the stamp being taken OUTSIDE the per-line
  stdout lock, and `worker_smoke.rs::every_frame_after_start_carries_a_monotonic_frame_seq` asserts
  CONTIGUITY so it cannot see a duplicate-inside-range pattern. **A per-worker-segment UNIQUENESS
  assertion is the cheapest next instrument on this card and it is desktop-side.** ⚠ Two traps this
  run hit, recorded so the next reader does not: the parent's `supervisor.log` holds **TWO**
  independent `frameSeq` counters (one per Worker, each reset at its `Start`, so `1..20` is the
  PARENT's and `1..37` the CHILD's — comparing across them yields 157 false inversions on an
  unmutated tree, measured on the lens's FIRST whole-file shape, before it segmented by Worker: a
  sibling unmutated run of that same shape reads 155, so the figure is run-to-run, and the
  per-segment lens reports 0 on the parent segment on every recorded run and 0–1 intermittent on the
  child's. Do NOT reconcile the 157 against a current per-segment lens output — they are different
  instruments), and **`display-upsert` lines are synthesised parent-side by
  `summarise_display_upsert`, are NOT wire frames, and carry no `frameSeq`**. Also: `grep` for a
  mutation's marker string in a built binary is NOT a valid liveness probe — a binary carries string
  literals, not doc comments, and the probe reports 0 on a correctly patched tree.

  A fourth figure in the paragraph above needs the same treatment as the 157: the sensitivity claim
  that inverting the comparison reddens a correctly-ordered wire with **5 violations** is the same
  DERIVED figure as (1) above — total over the comparison set, 5 by construction on a wire with 0
  clean violations — and no run printed a five-entry violation list. None is claimed here.
- **The `cargo test` temp-dir guard (`the Rust test suite left N new directories in … — #96's leak
  is back`) is often a CONSEQUENCE of the `worker_e2e` flake above, not a second failure.** Seven
  observations (runs `41052924099`, `41187113475`, `41188776833`, `41192896331`, `41195614333`,
  `41225507859`, `41228486025`), every one on `macos-latest` — though the CI
  step is `if: runner.os != 'windows'`, so it runs on ubuntu too and has simply never tripped there.
  Measured overlap: of the five runs where `subagent_dispatch_end_to_end_real_workers` failed, two
  (`41052924099`, `41228486025`) ALSO tripped the guard in the same job — a killed-or-abandoned
  real-worker spawn leaves its temp
  dir behind. So read a red guard on a run that also failed that test as one incident, not two, and
  do not go looking for a new leak on the branch under review. It is a distinct mechanism from the
  `check-temp-dir-census` case-13 bullet below (that is the script's own `--self-test` on Linux
  `/tmp`; this is the CI wrapper around `cargo test` on macOS's per-user `$TMPDIR`), and the
  guard's own message names #96 as the leak it exists to catch.
  **A NEW SHAPE, and it corrects the sentence above: the guard HAS now tripped on ubuntu — on a
  job whose `cargo test` was GREEN.** Run `47621517844` (`pull_request`) attempt 1, ubuntu job
  `145993442428`, step `Check the test suite left no temp directories`: `error: the Rust test
  suite left 1 new directories in /tmp — #96's leak is back`, blaming
  `systemd-private-8c04635b533145af90245c9013b6729b-systemd-timedated.service-B0BrLu` marked
  `<UNATTRIBUTED: no known minter matches this prefix>`. The snapshot opened at 13 depth-1
  directories and the verify pass counted one more. So the "has simply never tripped there"
  sentence above was true when written and is now false — read it as "never tripped before
  run `47621517844`". **What makes this a new shape and not a third consequence: `cargo test` in
  that same job reports `test result: ok. 1328 passed; 0 failed`, so there is no failed
  `worker_e2e` spawn anywhere in the job to blame, and the blamed directory belongs to a host
  `systemd-timedated` unit.** That is precisely the mode the script's own header accepts as the
  price of a whole-temp-dir delta — "a VISIBLE FALSE POSITIVE (a foreign process writing into
  the temp dir mid-bracket), which is exactly what the 'print the offending names + attribution'
  failure message is for — a name that attributes to no file in the table is recognisable as
  foreign in one read". So: a census red **with a green suite** and a `systemd-private-…` name is
  one re-run, not a leak hunt, and the seven-observation consequence rule above does not apply to
  it. **Never widen the tolerance table** — the guard's own triage line says "a prefix NOT in the
  tolerance table is a real leak — fix the test, never widen the table", and the header explains
  why an allow-list is the worse instrument (silent permanent green). The red is also not free:
  that job's `pnpm test` step reads `skipped`, so a census red additionally means "the frontend
  never ran on this leg" — check the step list rather than assuming coverage. Re-run before
  investigating.
- **`Reasoning.test.tsx`'s `is O(last line), not O(whole text)` is a wall-clock
  assertion and flakes under full-suite load.** It measures
  `performance.now()` for a big input vs a small one and requires the ratio to be
  under 50, so a loaded machine or a GC pause can tip it — it passes in isolation
  and failed once on `main` right after an unrelated merge. Same advice: re-run
  before investigating, and do not "fix" it by tightening or loosening the
  threshold, which only moves the flake.
- **`harness::provider::transport::tests::a_slow_stream_completes_but_a_silent_stream_errors`
  flakes on ubuntu and needs an owner — not a drive-by fix.** It dribbles one body byte every
  **50 ms** against a **200 ms `read_timeout`** and asserts the dribbling stream COMPLETES while a
  silent one ERRORS, so a scheduler stall longer than the 150 ms margin reads as "the slow stream
  was cut". **Two failures, one per CI event type, in two runs of PR #158:** run
  **`41944729705`** (a `pull_request` run) failed while its sibling `push` run at the same SHA
  passed; then run **`41947586793`** (a `push` run) failed on **attempt 1** and went green on the
  re-run, while its sibling `pull_request` run `41947592114` passed at that same SHA. **That
  cross-event split at an unchanged SHA is the load signature** — cite these run IDs, not the SHAs,
  per the squash-orphan rule below. **Passed on re-run both times.** **Pre-existing, not
  introduced by the crate extraction** — verified at the time by diffing the test body against the file
  as it then stood at its desktop path (the harness provider's transport module, under `src-tauri/src`
  in the layout this repo had then), which printed **0 differing lines**. That desktop path is gone from
  `origin/main` today — **PR #158** (`eb8ac18b`) moved the engine out — while the module split that
  created it, `24b8e06a`, and every rev between that and the move still carry it, so a reader who wants
  the pre-extraction text checks it out at any rev in that window; both bounds are `main`-reachable, so
  neither is an orphaned citation. The text itself now lives in
  the engine crate (then named `fulcrum-harness`) as `src/harness/provider/transport.rs`
  (crate-rooted; read at the version
  `src-tauri/Cargo.toml` pins rather than at a remembered number). The measurement stands:
  **0 differing lines**, only its
  path moved (`agent/harness/` → the engine package's `src/harness/`, today
  `archimedes-codes-harness-core` on crates.io). Same advice as the two above:
  re-run before investigating, and do not touch the 50/200 ms thresholds, which only moves the flake.
- **`scripts/check-temp-dir-census.test.sh` case 13 (`--self-test leaves the real
  census base unchanged`) reddens on a loaded Linux box, and the assertion is
  correct.** Its metric is `count_entries` — `find /tmp -mindepth 1 -maxdepth 1`,
  **every** depth-1 entry, not just directories, so on a dev box it is in the
  hundreds (~729 measured here) rather than the ~130 a directory-only count gives.
  `/tmp` here is a **tmpfs** shared with everything else on the machine, so anything
  else creating a temp dir mid-run legitimately violates the assertion. It moved
  twice (686→683, 697→694) during a wave that ran three agents in one tree with two
  cold `cargo build --all-targets` in flight — those two figures come from the agent
  that hit them, not from a re-measurement, but their magnitude agrees with the ~729
  above, so they are the same metric. On a quiet box the count was stable at 729
  across six samples. So re-run before investigating, and do not "fix" it by
  loosening the assertion — the churn is a real violation, and CI's `/tmp` does not
  churn. If it ever bites CI, the honest fix is a dedicated temp root for the census,
  not a wider tolerance.
- **`agent::childproc::tests::tool_child_reads_eof_on_closed_stdin` flakes on Windows and needs
  an owner — not a drive-by fix.** Observed failing on CI's `windows-latest` leg while
  `childproc.rs` was untouched by the branch under review, passing on the other run of the same
  SHA and on all runs of the next push. Its own docblock already says why: *"A regression pin,
  not the proof. On a host where cargo's own stdin is already `/dev/null` — which is what a CI
  step gets — this test passes with OR without `closed_stdin`."* So its pass/fail depends on the
  inherited handle, and the behaviour proof lives in the `execute_tool` test that re-execs the
  binary with a real pipe. Re-run before investigating.
- **`src-tauri/tests/provider_gcloud_adc.rs` flakes under concurrent load — this file names it once
  already, but only as a source-text-lint MOVE HAZARD (the "Moving a file between the two packages"
  bullet below), never as a flake — and it needs an owner, not a drive-by fix.** Two of its
  tests intermittently fail with
  `left: None` where an ADC-minted bearer was expected: `env_override_beats_the_provider_flag`
  (`assertion \`left == right\` failed: an unrecognised env value defers to the provider flag`,
  `right: Some("ya29.env-token")`) and `resolve_bearer_serves_the_minted_adc_token` (`the ADC token
  is the effective bearer`, `right: Some("ya29.arm-token")`). **Three observations on 2026-11-14,
  two distinct tests.** The run logs were in `/tmp` and are ephemeral, so per the squash-orphan rule
  above the quoted assertions are the durable handle, not the paths or the lines. Match on the test
  NAME: the file is byte-identical to `main` (below), which is why both
  `resolve_bearer_serves_the_minted_adc_token` panics landed on the same `provider_gcloud_adc.rs:337`
  — the line is not evidence of anything and it moves the moment the file is edited.
  **Pre-existing, not this branch's, and no storage change can reach it.** `git log main..HEAD --
  src-tauri/tests/provider_gcloud_adc.rs` prints nothing and `git diff --stat main...HEAD --` that
  same path prints nothing — identical to `main` — and the file has zero database contact:
  `grep -cE 'Db::open|rusqlite|Connection' src-tauri/tests/provider_gcloud_adc.rs` → **0** (and
  case-insensitive `sqlite` and `\bDb\b`: also 0). So do not go hunting for a storage fix here.
  **The load signature is a correlation, not a discriminator — and the control run refutes it.** The box
  is 8 cores (`nproc`). All three failures overlapped a `vitest` run. In two of them the cargo log's last
  write lands inside the paired `pnpm test`'s window — 16:01:14 against a `Start at 16:01:04` for a 130 s
  run, and 17:46:28 against a vitest ending 17:48:28 — and `provider_gcloud_adc` is that cargo run's LAST
  target, so its tail executed while vitest was running. The third (a cargo run ending 14:55:50) overlaps
  a vitest in a SIBLING worktree, and that one is a **weak** witness: it did not run the app's suite at
  all, it **failed on module resolution** (`Cannot find package '@earendil-works/pi-tui'`; 103 of its 154
  test files failed, only 38 tests actually failed while 868 passed, and the whole run lasted 24 s against
  the ~130–138 s a real `pnpm test` takes here), so it applied far less load than a full 187-file run. **The control
  run breaks the theory outright: a run in THIS tree PASSED 979/0 across 39 test binaries with every one
  of this file's 14 tests `ok` (`test result: ok. 14 passed; 0 failed`), and its cargo test phase sits
  entirely inside its own vitest window.** Reconstruct such a window without timestamps by summing the
  per-target `finished in N s` lines — 58.3 s over that run's 40 `test result:` lines (39 test binaries
  plus one doc-test) — and subtracting from the log's mtime: 15:54:16–15:55:15 against a vitest window of
  15:54:02–15:56:20. So concurrency plausibly raises the odds and is nowhere near sufficient; a 981/0 run
  probably overlapped too but its vitest log survives only as a 60-byte tail with no `Start at`, so that
  is not provable. **Two runs are provably alone: a 981/0 at 18:28:10 and a 1003/0 at 20:01:46.** "Alone"
  means no other SUITE ran alongside, so check it on suite-ness, not on any-file-in-`/tmp` — list the `.log`
  files in the window and show which carry a `cargo test` result:

  ```bash
  alone() {   # alone <window-start> <window-end>
    find /tmp -maxdepth 1 -name '*.log' -newermt "$1" ! -newermt "$2" -printf "%T+ %p\n" | sort |
      while read -r t f; do printf "%s %-26s test-result-lines=%s\n" "$t" "$(basename "$f")" \
        "$(grep -ac 'test result:' "$f" 2>/dev/null)"; done
  }
  alone "2026-11-14 18:10:00" "2026-11-14 18:45:00"   # around the 18:28:10 run
  alone "2026-11-14 19:31:46" "2026-11-14 20:31:46"   # around the 20:01:46 run
  ```

  Around 18:28:10 (window `18:10`–`18:45`) that prints **one line** — the run's own log, 40 result lines.
  Around 20:01:46 (window `19:31:46`–`20:31:46`) it prints three, and only the run's own log plus a second
  1003/0 at 20:16:04 carry `test-result-lines=40`; the third is a clippy capture with `0`, which is not a
  suite. **Run that check yourself before repeating this sentence:
  these logs are ephemeral and the day they are gone the sentence is unfalsifiable, which is exactly why the
  assertions up top are the durable handle.** Two corrections while I am here, both to claims this bullet
  used to make: the clippy log it named as "the only thing between" the two 1003/0 runs is in fact dated
  19:48:25, **before both of them** (so it was not between them at all, and the claim was right by accident),
  and `/tmp` was **not** empty between 17:50 and 18:35 — three non-suite entries are dated inside that window
  — though no second SUITE log is, which is all the claim ever needed. Corollary, and it
  bit once already: **all three failing runs are 26-target and all three passing runs are 39-target.**
  Cargo's fail-fast stops the binary list at `error: test failed, to rerun pass \`--test
  provider_gcloud_adc\``, so the 13 targets after it (`worker_e2e`, `storage`, `skills`,
  `provider_oidc`, …) never ran. A 26-target `cargo test` log is a TRUNCATED run, not a smaller
  suite, and its 856/857/859 totals are not comparable to 981/1003.
  **CI is safe and cannot hit this, so a red on CI is never "unexplained" here.**
  `.github/workflows/ci.yml` holds two jobs; `cargo test` and `pnpm test` are sequential STEPS of
  the one `lint-test-build` job (the three `cargo test` steps are mutually exclusive —
  `if: runner.os == 'linux'`, `'macos'`, `'windows'` — and `pnpm test` is a later step of that same
  job), and the `scripts` job runs neither. Running the two suites at once is the only reproduction
  anyone has, but read the paragraph above first: it raises the odds and does not reliably
  reproduce.
  **The mechanism this file's sibling doc carries does not fit the evidence — start there.**
  `docs/features/improvement-boundary-residue-closeout.md` §7 names this file's flake (that entry is
  the only prior documentation, and it names `env_override_beats_the_provider_flag` alone) and
  attributes it to "process-global `LITELLM_GCLOUD_TOKEN_AUTH` bleed under parallel harnesses". That
  cannot explain `resolve_bearer_serves_the_minted_adc_token`, which never touches that variable;
  and intra-process bleed is excluded by construction, because every env-mutating test in the file
  holds the SAME `test_support::ENV_LOCK` whether it spells it `env_lock()` or `adc_serial()`, so
  they are mutually exclusive — and the lib-test binary that also drives the override
  (`agent/session/tests/mod.rs`) is a different PROCESS holding its own copy of that static, so a
  cross-binary env bleed is arithmetically impossible. What the evidence does fit: both failures are
  a MINT resolving to `None` and the target binary reports `finished in 0.05–0.08 s` — far inside the
  `HTTP_TIMEOUT` of **30 s** that the engine's `provider_auth/gcloud.rs` sets (line 47 at the pinned
  **0.3.3**; re-check it on any bump, since the constant lives in the published crate and NOT in this tree —
  `grep -rn HTTP_TIMEOUT src-tauri/src src-tauri/tests` prints nothing), so the ADC leg failed fast rather than timing out:
  an absent-or-unreadable ADC file, a
  parse rejection, or a refused POST to the in-process `wiremock` server under CPU starvation. Both tests
  that mint can lose; the tests that assert `None` cannot, which is why they never show up here.
  **The two bare-lock tests, located by content, and the trap in the obvious fix.**
  `env_override_beats_the_provider_flag` and `token_is_none_when_no_adc_file_exists_anywhere` are the
  only two of the file's twelve `#[tokio::test]`s that take a bare `env_lock()`; the other ten split
  **9 on `adc_serial()`** and one (`the_refresher_passes_a_gcloud_adc_credential_through_unchanged`)
  on neither, correctly, because it mutates no env. Both bare-lock tests mutate process-global state
  (`HOME`, `LITELLM_GCLOUD_TOKEN_AUTH`, `gcloud::ADC_ENV_VAR`) across `.await`s. But moving both onto
  `adc_serial()` is WRONG for the second, and that is the trap: `adc_serial()` installs
  `AdcFileSource::Explicit(None)`, which REPLACES discovery, so running
  `token_is_none_when_no_adc_file_exists_anywhere` — whose entire subject is the PRODUCTION discovery
  path over a scratch `HOME` — through it would pass having tested nothing. And a second bare
  `env_lock()` in one thread deadlocks: the file's own note on
  `an_ordinary_row_never_touches_the_adc_flow` records `ENV_LOCK` as a non-reentrant
  `std::sync::Mutex` and calls that "the one way this suite can hang". So the real fix is a
  thread-local override (or a reentrant-aware serialization), not a re-lock. **Isolation is green —
  the close-out records `env_override_beats_the_provider_flag` as green standalone 3× and green as a
  target 3×, green on the next 4 full runs — but those runs left no artifact I could find (no
  single-target `cargo test` log survives in `/tmp`), so that figure is the close-out's, not a
  re-measurement here.** Re-run alone before investigating.

- **`commands::settings::tests::provider_login_oidc_surfaces_the_manual_url_when_the_callback_fails`
  flakes on ubuntu with `EADDRINUSE`, and it is NOT yet fixed — it needs an owner.** It fails
  `assertion failed: message.contains("authorize manually at:")` with the preceding line reading
  `every configured redirect port failed to bind (no redirect ports were configured); the ephemeral
  fallback failed too: could not bind the OIDC callback listener: Address already in use (os error 98)`.
  So the test's own fallback bind loses a race for an ephemeral port and the manual-URL branch it
  asserts never runs. **One observation: CI run `45569694538` (ubuntu, `push`), which PASSED on
  re-run at the same SHA.** Cite the run ID, not the SHA, per the rule above.
  **The load signature is the strongest in this file and it is worth naming as a template: that run
  failed a DIFFERENT test on each of its first two attempts** — attempt 1 this OIDC port bind, attempt
  2 `the_definition_permission_deny_refuses_the_child_real_worker` (a registered entry above) — at an
  unchanged SHA whose entire diff was one `.gitattributes` file. Two unrelated reds at one commit, and
  a diff that is a checkout-normalisation file, cannot both be the commit's fault. `git show --stat`
  settles it in one command.
  **Do not read this as a Windows finding.** It appeared on the ubuntu leg while the Windows leg at
  that same SHA was green; the `.gitattributes` change that was under test affects checkout only.
  One consequence is worth knowing before triaging anything in that job: because `cargo test` fails
  fast, an `EADDRINUSE` here silently skips `pnpm test` and `pnpm build` on that leg, so a red here
  also means "the frontend never ran here" — check the step list rather than assuming coverage.

- **`agent::session::tests::resolve_derives_anthropic_messages_wire_for_claude_route`
  flakes on macOS — a THIRD test whose subject is a local HTTP probe, and it needs an
  owner.** Its assertion, quoted because line numbers move and this does not:
  `assertion \`left == right\` failed: a Claude-adapter route with the messages probe
  passing derives the Messages wire / left: Some("litellm") / right:
  Some("anthropic-messages")`. The mechanism is a race, not a logic error: the test
  starts a local `litellm_server` and points a provider at it, and the one-time
  `GET /v1/messages` liveness probe's **2xx is the latch's only evidence** that the
  Messages wire is available — so a probe that does not answer in time is read as
  "Messages not available" and the route correctly, deterministically derives the
  `litellm` fallback. The test asserts the opposite branch. A slow probe is therefore
  a GREEN-shaped outcome reached by a real code path, which is why it is load-sensitive
  rather than merely slow.
  **One observation: CI run `45611911727` (macOS, `push`), which PASSED on re-run at
  the same SHA.** Cite the run ID, not the SHA, per the rule above.
  **The load signature is the cleanest available and is worth naming: at that one SHA
  the ubuntu, Windows and Shell-scripts legs were all GREEN and only the macOS leg was
  red**, on a branch whose entire Rust surface was zero files (`git diff --name-only
  main...HEAD | grep -c src-tauri` → `0`). Same tree, three legs pass, one fails, diff
  cannot reach it — both discriminators this file's header names, in one run.
  **Do not go looking for a Rust fix when the diff is TypeScript.** And unlike the
  `worker_e2e` entries above, this one does NOT co-occur with the temp-dir census
  guard: on that run the census step passed and only `cargo test` failed, so a red
  here is one incident and nothing else needs explaining.

- **`src/lib/paletteTestKit.test.ts`'s four discovery tests fail TOGETHER, all with the identical
  `src/styles/guardprobe.css cannot be read — a Palette spec must name a CSS file it owns` — a LOCAL
  cross-worker plant/delete race, and it needs an owner, not a drive-by fix.** **It bit LOCALLY, on a
  desktop `pnpm test`, not on a CI leg** — so there is no run ID to cite and `gh run view` is the wrong
  tool; check your own terminal first. It is a LOCAL entry in the sense that rule #1 above cannot serve
  it: there is no run to view. The `check-temp-dir-census` case-13 bullet and the `provider_gcloud_adc`
  bullet above are local on their own text too — case-13 churns a `/tmp` CI does not have, and
  `provider_gcloud_adc` is local-only by construction because CI *cannot* hit it (see its "CI is safe"
  paragraph) — but unlike both, this one needs no load at all. It is also the **only entry here whose
  mechanism is a test writing into this repo's own working tree**: every other local or load entry
  churns `/tmp`, a scratch `HOME`, a process-global env, or a local port, whereas this plant is a
  TRANSIENT UNTRACKED file inside tracked directories — visible to a filesystem walk (`grep -rln`) and
  invisible to `git ls-files`, which cannot see an untracked path even while it exists.
  The four tests, named in file order because you must match on the NAME:
  `every row's modes match its blocks, and every registry mode is graded`,
  `every row declares its own id and its own CSS file`,
  `grades every shipped Palette clean, so the harness is not simply broken`, and
  `grades every graded text token in every Palette — a Palette cannot shrink the set`.
  **Every `path:NNN` below is dated provenance, not a match key** — measured on
  `feature/tool-registration` (PR #225) on 2026-11-27, where every one of them resolves (and still
  resolving at the tree this entry was written in). Rule #2 above is the
  one that governs: the four NAMES are how you match this flake, and the line numbers are the part that
  moves.
  **THE TELL, which is cheap and recognisable: all four fail with the SAME message, and it names
  `guardprobe`.** It is thrown by `readCssFile` (`src/lib/paletteTestKit.ts:72`; the message literal
  is at `:73`) from the palette-discovery walk and from `gradePalette`
  (`src/lib/paletteTestKit.ts:568-569`, which reads `spec.cssFile` and `spec.baseCssFile`). If you see
  one of those four red alone, it is not this. If you see **all four** red with that one string, stop
  reading assertions and re-run.
  **The cause is a race between two vitest WORKERS, not load and not timing sensitivity.**
  `src/lib/paletteCompleteness.test.ts` runs a live guard that PLANTS a fake Palette into the real
  swept directory — `src/lib/palettes/guardprobe.ts` + `src/styles/guardprobe.css`
  (`GUARD_TS`/`GUARD_CSS` at `:3020-3021`) — writes them at `:3069-3070` and `:3080-3081`, and removes
  them in a `finally` at `:3233-3234`, with a further delete in `beforeEach` at `:3107` and a
  boot-time cleanup of both paths at `:84-85`. It cannot write anywhere else and still test discovery.
  `paletteTestKit.test.ts` takes its discovery snapshot ONCE, at module scope
  (`const specs = await listPaletteSpecs()`, `:44`), and discovery excludes nothing —
  `specFileNames`' filter is `/^[a-z][a-z0-9-]*\.ts$/` (`src/lib/paletteTestKit.ts:309`) and
  `guardprobe.ts` matches it. `vite.config.ts:40-43` sets `environment: "jsdom"` and overrides neither
  `fileParallelism` nor `maxWorkers`, so vitest builds one environment per file and runs these files in
  parallel workers, and the window is real.
  **CORRECTION TO THE OBVIOUS STORY, and it matters because it decides what the fix is: the hazard is
  NOT "the `.ts` row exists while the `.css` does not".** That interleaving is not reachable from this
  code's ordering — the plant writes **CSS first** (`:3069`) and the delete removes **TS first**
  (`:3050`), so the `.css` is the last thing to go and the first thing to arrive. The window that
  actually produces the error is the SNAPSHOT OUTLIVING THE PLANT: discovery captures the `guardprobe`
  row while both files exist, the guard's `finally` then removes them, and the four tests later read
  `cssFile` off a row they are already holding. The `.ts` being gone is irrelevant by then — the row
  survives in the snapshot, and `readCssFile` hits the deleted `.css`. **Consequence: "make the plant
  atomic" does NOT close this.** A perfectly atomic plant still leaves a snapshot holding a row whose
  CSS is deleted afterwards. What closes it is giving the guard its own file set that discovery cannot
  enumerate (or excluding the probe from discovery) — real work, with a blast radius wider than it
  looks: `grep -rln guardprobe src/ scripts/` measures **ten files** today
  (`paletteCompleteness.test.ts`, `paletteTestKit.ts`, `paletteTestKit.test.ts`, `sourceSweep.ts`,
  `sourceSweep.test.ts`, `layerBoundary.test.ts`, `classNameConvention.test.ts`,
  `themeTokens.test.ts`, `tauriBarrel.test.ts`, `tauriBoundary.test.ts`), and seven of them carry a
  vanished-path tolerance written for this probe (`layerBoundary.test.ts:139`/`:343`/`:389`,
  `classNameConvention.test.ts:113`/`:330`, `themeTokens.test.ts:836`/`:1365`/`:1408`,
  `tauriBarrel.test.ts:61`, `tauriBoundary.test.ts:86`, `paletteTestKit.ts:323`/`:382`, and
  `sourceSweep.ts:101`/`:108` (`const VANISHED_CODES` and its exported predicate
  `isVanishedError`), which are the tolerance's definition rather than a second copy of it). The other
  three do not carry one: `paletteTestKit.test.ts` deliberately reads with `named()`, not `listed()`
  (`:22-23`), so its pin goes red rather than skipping, `sourceSweep.test.ts` drives the mechanism on
  `.tmp` probes it plants itself, and `paletteCompleteness.test.ts` routes its `.tsx` sweep through the
  reader for uniformity, not for its own probe — its header at `:101-108` says so out loud. **The hazard
  is therefore already documented in-repo and only TOLERATED, never closed** —
  `paletteTestKit.test.ts:668` and `paletteTestKit.ts:316` both name the other-worker plant/delete
  explicitly, and `sourceSweep.ts:8-23` exists precisely because seven gates list-then-read a tree
  another worker is churning. What that machinery catches is a path that VANISHED before it was
  opened; `readCssFile` is a bare `readFileSync` in a `try`/`catch` (`:68-76`) with no vanished-path
  tolerance at all, which is why the probe's CSS throws instead of being skipped.
  **Why the failure count is EXACTLY FOUR, and the arithmetic corroborates the diagnosis:** six tests
  in the file iterate that snapshot, but only these four read CSS from it — `:304`, `:347`, `:353`
  (via `gradePalette`) and `:642`/`:644`. The other two (`discovers one row per Palette the registry
  offers` at `:233`, `discovers AT LEAST the two shipped Palettes…` at `:277`) only map over `spec.id`,
  and an extra `guardprobe` id passes both by design — `:239-248` records that the
  directory-may-exceed-registry direction was deliberately removed, so a surplus row is legal. Four CSS
  readers, four failures. That is the shape, not a coincidence.
  **Evidence: one observation, LOCAL, on `feature/tool-registration` (PR #225) on 2026-11-27** (the
  integrated tree of that branch, a merge commit — so read its diff against BOTH parents, not with a bare
  `git show --stat`, which on a merge lists only what differs from every parent and here printed a
  single file). `pnpm test` reported `Test Files 1 failed (220) / Tests 4 failed | 5285 passed |
  1 skipped`, and those four tests were the only failures. An **immediate re-run of the same command on
  the same commit** reported `Test Files 220 passed (220)` with **zero** occurrences of the string
  `guardprobe` in the output. **The re-run-green conclusion is sound rather than a coin flip, and the
  check is the one this file's header prescribes:** the union of that merge's two parent diffs is seven
  files — `src/components/settings/McpSection.tsx`, `McpSection.test.tsx`,
  `src-tauri/src/commands/settings.rs`, `scripts/file-size-baseline.txt`,
  `docs/features/mcp-known-gaps.md`, `CONTEXT.md`, and the new
  `docs/decisions/0123-user-supplied-tool-code-is-declined-the-registered-tool-surface-is-mcp-and-data.md`
  — and **none of them is reachable from palette code**. That was measured, not asserted, and the two
  counts are the record: matching the seven changed paths against `palette|src/styles` returned **`0`**,
  and matching the whole diff text against `palette|guardprobe` returned **`0`** too, i.e. the word does
  not appear anywhere in the diff. A diff with zero palette references cannot change what discovery
  enumerates. Per the file's own squash-orphan rule, the run's own output above is the record, not the
  tree it ran in: that merge was an ancestor of `feature/tool-registration`'s HEAD when this was written
  and did not survive the squash-merge, so the diff it names is reachable here only through a ref a fresh
  clone does not fetch.
  **Re-run before investigating, and name the tell out loud so nobody re-derives the race.** Then do
  not treat this as a drive-by: unlike the load entries above there IS a real defect here, it is just
  not in the tests — closing it means the file-set change described above across the ten files, which
  is its own task with its own blast radius. And because this one is LOCAL, a green CI leg proves
  nothing about it: the load-sensitive entries above need a loaded runner to bite, this one only needs
  two files to be scheduled as near-simultaneous workers on your own machine.

- **`src/components/settings/WebSearchSection.test.tsx`'s `SpecStream` describe — the test
  `clears with an empty field and reports \`not configured\` again` — flaked on BOTH CI OS legs.
  FIXED, and the evidence below is kept because the mechanism is the file's, not one test's.
  Read the FIX paragraph before trusting any prescription in this entry — one of them measured out
  wrong.** Its assertion, quoted because line numbers move and this
  does not: `TestingLibraryElementError: Unable to find an element with the text: configured`. The
  row's status badge has not been filled in yet when the assertion reads it.
  **Four observations, two OS legs, three head SHAs (a fifth, on a THIRD leg, is recorded in the
  FIX paragraph below), and in every one of the four the junit report
  reads `WebSearchSection.test.tsx` with `tests="28" failures="1"` — exactly one failure, always this
  test**: runs **`46657698521`** (ubuntu, job `142678511661`, red on attempt 1, green on the re-run)
  and **`46657686717`** (macOS, job `142678470104`, red on attempt 1, green on the re-run), **both at
  the same SHA — one is the `pull_request` run and the other is the `push` run at that SHA** — plus
  **`46845876309`** (ubuntu, red at `a970f17d`, while its sibling `push` run **`46845865277`** at that
  same SHA was green on all four of its jobs) and **`46855119504`** (macOS, red at `6a5e50b8`, with
  the ubuntu, Windows and Shell-scripts legs green and **never re-attempted**, so this one's re-run
  outcome is UNKNOWN and must not be reported as green).
  **That cross-event / cross-leg split at an unchanged SHA is the load signature** — the same one the
  `a_slow_stream_completes_but_a_silent_stream_errors` entry names ("a failure at a commit whose diff
  cannot reach the failing test is proof") and the `resolve_derives_anthropic_messages_wire…` entry
  calls cleanest-available ("same tree, three legs pass, one fails"). One caveat on the word *load*:
  see the timing paragraph below — the signature here proves the diff is not the cause, it does not
  prove a loaded runner is.
  **The diff cannot reach it, and the check is the one command this file's header prescribes.**
  `git show --stat --format=""` prints **8 files** on `a970f17d` and **8 files** on `6a5e50b8`, and
  **zero** of them are `.ts` or `.tsx` on either — the first is Rust and Cargo metadata, the second is
  markdown plus one `.rs`. The `3406827e` pair is one file, also not TypeScript. A diff containing no
  frontend source cannot change what this test renders.
  **THE MECHANISM IS LOCATED, NOT EXPLAINED — do not read this entry as a fix.** There is no
  `fireEvent` before the failing assertion, so the un-awaited thing is not an interaction, it is the
  MOUNT read: the component's `useEffect` calls `readStatus()`, which fires `getSearchProviderKeys()`
  and sets state in a `.then`. The helper the test waits on, `rowFor`, promises in its docstring to
  return the row *"once its async status read has landed"*, but its body is `await
  screen.findAllByText(label)` — and `label` is `"SpecStream"`, the row's STATIC heading, which is on
  screen whether or not the read resolved, so it settles on the first poll either way. The same file
  already measured this exact hazard and fixed it once: `await act(async () => {});` sits at `:748`
  with a comment recording that under the defect a `waitFor` *"discriminated by TIMING OUT, and in the
  passing case it resolves on its first poll"*, i.e. `waitFor` cannot separate the settled row from
  the mount default. **None of the five `await act(async` sites in the file (`:579`, `:629`, `:748`,
  `:914`, `:922`) is in this test.** That asymmetry — five tests that drain the queue, this one that
  does not — is the hazard's address. (**Every `path:NNN` in this entry is dated provenance, not a
  match key** — rule #2 above governs, and the quoted test NAME is how you match this flake.)
  **Why the window opened now and not at the commit that
  introduced the file (`4705d36d`, 2026-10-16, six weeks before the first observation) is unknown
  here**, and this entry does not guess. What IS measured: the failing test is FAST, 33–78 ms against
  `testTimeout: 20_000` (`vite.config.ts:49`), which is the signature of returning early, not of
  losing a CPU fight — so `waitFor`-with-a-longer-clock reasoning does not apply to it.
  **The CI DOM dump proves the component answered CORRECTLY, which is what makes this a test-timing
  entry and not a product-defect entry.** In all four reports the dumped row shows the badge `…`, a
  `Retry SpecStream key status read` button, and Save disabled — and that triple is exactly
  `status === undefined` by construction (`WebSearchSection.tsx:490` sets `const unknown = status ===
  undefined`, `:520` renders `unknown ? "…" : configured ? "configured" : "not configured"`, `:544`
  is the Retry's `aria-label`). The UI was in the claim-free state the design reserves for "the read
  is in flight"; the test asserted a settled answer out of it.
  **The tmpfs class is excluded, by its tell — do not file this under it.** `AGENTS.md` defines that
  class by the tell **"0 tests ran"** (`ENOENT: … open '/tmp/<rand>/…'` at import time, summary
  `Tests no tests`). Here the run totals are **5553, 5553, 5557 and 5576 tests**, one named failure
  apiece, with a per-test duration recorded for it, and `grep -c ENOENT` over each report is **`0`**.
  The tell is absent by construction, not merely unreported.
  **Reading the evidence is a trap on two of the four, so read it this way.** `46657698521` and
  `46657686717` both report top-level `conclusion: success` because they were re-attempted, and
  `gh run view <id>` will show you a wall of green ticks. So will `gh run view --job <job-id> --log`:
  measured, both cited job IDs return the CURRENT attempt's log, which reads `232 passed`. The proof
  is the attempt-1 **junit artifact** — `vitest-results-ubuntu-latest` and
  `vitest-results-macos-latest` — which names `clears with an empty field and reports \`not
  configured\` again` under `failures="1"`. Two notes that make those artifacts findable: the upload
  step is `if: failure()`, so **the artifact's OS suffix is itself the record of which single leg
  went red**, and the default jobs endpoint lists only the LATEST attempt's job IDs, so
  `142678511661` / `142678470104` do not appear under their runs — they resolve directly via
  `actions/jobs/<id>`, where each reports `conclusion=failure`.
  **Cite the run IDs and job IDs above, not the head SHAs** — rule #1 of this file. `3406827e` and
  `7964a399` are already reachable from **0 refs** (`git for-each-ref --contains` → `0`); `a970f17d`
  and `6a5e50b8` survive only on their still-open PR branches, which squash-merge will remove.
  **Durability: the four junit artifacts were retrievable on 2026-12-02 (`expired=false`), but
  they will not stay that way** — CI's `Upload the vitest junit report` step in `ci.yml`'s `Lint,
  test, and build` matrix job uploads them with `retention-days: 7` (the step sits under the
  `name: vitest-results-${{ matrix.os }}` artifact key). The step name is the anchor and no number
  is quoted — the anchor this entry carried (`ci.yml:362`) had already moved 46 lines before card
  (#113), which moved it 13 more, and nothing downstream can count the intermediate moves (ADR
  0125 §2).
  The durable payload is therefore the **test name plus the run IDs**, not the artifact; the quoted
  assertion above is the part that survives the object.
  **Do NOT cite `46651245879` as an observation of this flake** (it is cited in the originating
  card, and it is not evidence): its macOS job `142655706913` has `steps: []`, an empty
  `runner_name`, and conclusion `cancelled` after sitting queued for 900 s, and the run carries
  **zero** artifacts. A job that never started cannot have run `pnpm test`, and that run's ubuntu leg
  PASSED this file. Putting a non-evidentiary handle in a file whose stated purpose is to avoid dead
  handles is the failure mode this entry exists to prevent.
  **So re-run the job before investigating** — and then do not "fix" it by reaching for
  `46651245879` or by raising the timeout, when the test finished in 33–78 ms of a 20,000 ms budget.

  **FIXED, and the blast radius was 8 tests, not 1.** The entry above names one test because CI only
  ever surfaced one. The cause is the `rowFor` helper: it promises the row "once its async status
  read has landed" and its body is `await screen.findAllByText(label)`, where `label` is the row's
  STATIC heading — so it never synchronised on the status at all, and every test that then read the
  badge with a bare `getByText` or clicked Save (which `unknown` DISABLES) was racing the mount read.
  Reproduced off CI by deferring the mocked read to a MACROTASK: **8 tests red**, not one. The fix
  splits the helper into `rowFor` (label only — correct for the three rejected-read cases whose
  SUBJECT is the `…` state, and for the status-independent `Get key` link) and `settledRowFor`
  (waits for `…` to LEAVE), applied per call site rather than wholesale; the one post-save
  transition keeps a plain `waitFor` on its own assertion instead, because a re-read replaces one
  KNOWN value with another and never passes through `…`. Proven by control run, not by a green
  suite: under the deferred read the pre-fix shape fails 8, the fixed shape fails 0.

  **A fifth observation, on a leg this entry did not cover: `47323914747` (Windows, `pnpm test`), at
  `c323f6e8`, junit `tests="28" failures="1"` on this same test name.** The entry's opening said
  "BOTH CI OS legs"; the fifth makes it three legs, ubuntu, macOS and Windows, so no leg is safe.

  **THE PRESCRIPTION ABOVE IS WRONG, and this is the correction that matters most.** It told the next
  reader to make settlement "a matter of construction rather than of polling timing" (the
  `await act(async () => {})` drain, which five other tests use) and ruled out a `waitFor` as unable
  to discriminate. The drain is a **NO-OP here, measured**: with the read deferred to a macrotask,
  drain-alone leaves 8 red and `waitFor`-alone leaves 0; with a microtask-resolving mock the drain
  changes nothing. The entry already contains its own refutation — `rowFor` awaits `findAllByText`,
  which it elsewhere says "flushes microtasks", so there is nothing left for a drain to flush. And
  the `cannot discriminate` warning is about the REJECTED-READ case, which asserts the MOUNT DEFAULT
  and so cannot poll for a change; a caller asserting the SETTLED state can. **Generalise carefully:
  a drain orders microtasks and the production read is a real Tauri IPC promise, so only a wait on
  the observable consequence orders the macrotask case.**
- **`src-tauri/src/commands/update_release_notes.rs::a_slow_response_times_out_to_no_body_within_the_bound`
  flakes on a wall-clock bound, and it needs an owner — not a drive-by fix.** It fails the elapsed
  assertion, `assert!(elapsed < Duration::from_secs(9), "the fetch must give up near the 5 s bound,
  took {elapsed:?}")`, which sits 3 lines behind a 5 s fetch bound against a mock that answers at
  10 s. **One observation: CI run `47612966985` (macOS, `push`), job `145966585664`,** step
  `cargo test (data dir redirected via HOME)`, `test result: FAILED. 1318 passed; 1 failed; 1
  ignored`. Cite the run ID, not the SHA, per the squash-orphan rule.
  **The load signature is the same-SHA split this file already treats as proof:** the `pull_request`
  run at the *identical* commit, `47612971548`, passed the macOS leg outright, and
  `gh run rerun 47612966985 --failed` went green on the first attempt (new job `145971443049`).
  **And the diff-reachability check is clean, which is the check the header tells you to run
  first:** at that commit the branch's whole diff does not touch the file — `git diff --name-only
  <merge-base> HEAD` has no `update_release_notes` entry, and the file is byte-identical to
  `origin/main`. A branch that cannot reach the file did not break the test.
  **The tell that it is a load flake and not a logic bug is WHICH assertion fires.** The line above
  the bound, `assert_eq!(got, None, "a response past the bound must not be used")`, did NOT fail —
  the fetcher gave up correctly and returned no body, which is the behaviour under test. Only the
  wall-clock bound tripped, so a 5 s timeout on a loaded runner took more than 9 s of elapsed
  wall time. **So read a red here as "the runner was slow", never as "the timeout is broken"**, and
  do not go widening the bound to make it green: that deletes the only thing the test asserts.
  **The honest fix is to stop measuring wall time against a fixed margin** (drive the clock, or
  assert the bound on a fake timer rather than on `Instant::now`), which is a test-design change
  with an owner missing, not a threshold edit. The elapsed figure from the failed attempt was NOT
  captured — `--log-failed` returns the newest attempt, so it rotated away the moment the rerun
  finished. **Re-run the job before investigating.**

- **`src-tauri/src/mail/tests/resilience.rs::custom_session_url_persists_across_provider_reconnect_and_shutdown_aborts_hung_tasks`
  flakes on a wall-clock drain bound — the SAME family as the
  `a_slow_response_times_out_to_no_body_within_the_bound` entry above — and it needs an owner, not
  a drive-by fix.** Its last assertion measures how long `shutdown()` takes to abort a task that
  never completes: `assert!(start.elapsed() < Duration::from_secs(4), "shutdown must abort hung
  tasks after 2.5s cap")`, against `SHUTDOWN_DRAIN_TIMEOUT` = **2500 ms** in
  `src-tauri/src/mail/service.rs`. A 2.5 s drain inside a 4 s ceiling is a **1.5 s fixed margin**,
  and a runner that stalls the drain by more than that reads as a broken abort. **One observation:
  CI run `47621511422` (`push`, attempt 1), macOS job `145993423580`, step `cargo test (data dir
  redirected via HOME)`,** panicking at `resilience.rs:424:5` with the assertion's own message
  `shutdown must abort hung tasks after 2.5s cap`; the binary reported `test result: FAILED. 1318
  passed; 1 failed; 1 ignored`. Cite the run ID, not the SHA (rule #1), and match on the test NAME
  — the line number is dated provenance, not a match key (rule #2).
  **The load signature is the same-SHA split this file already treats as proof, and here it is
  several legs wide: the `pull_request` run at the identical commit, `47621517844`, passed the
  macOS leg outright — as did its attempt-1 macOS job `145993442324` and its re-run macOS job
  `146000382557`, both at that same SHA.** One tree, one red leg, three greens. The
  diff-reachability check agrees and it is the one command the header prescribes: the branch's
  75-file diff has no `resilience` entry at all, and the file's blob is byte-identical to
  `origin/main` (`git rev-parse origin/main:src-tauri/src/mail/tests/resilience.rs` equals
  `git rev-parse HEAD:…`). A branch that cannot reach the file did not break the test.
  **As with the `update_release_notes` entry, the tell that this is load and not logic is WHICH arm
  fired.** Everything before the bound — the reconnect still serving the custom session URL, the
  per-account worker stopping on disconnect — passed, so the behaviour under test held and only the
  elapsed bound tripped. **Read a red here as "the runner was slow", never as "shutdown is
  broken",** and do not widen the 4 s ceiling to make it green: the elapsed assertion is the only
  thing distinguishing a real abort from a leaked task.
  **The honest cure is the one that entry already names and it is still unfixed: stop measuring
  against a fixed wall-clock margin** — drive the clock, or assert the drain on a fake timer rather
  than on `Instant::now` — a test-design change whose owner is missing. **The re-run outcome for
  `47621511422` is UNRECORDED** (that run is still at attempt 1 with conclusion `failure`), so do
  not report it as green. Re-run the job before investigating.

- **`src-tauri/tests/mail_ipc.rs::mail_ai_ipc_surface_and_detached_session_filtering_roundtrip`
  flakes on ubuntu and needs an owner — not a drive-by fix.** It rejects `mail_start_session` with
  no account connected and asserts the ADR 0063 error envelope is populated:
  `assert!(start_err["kind"].as_str().is_some_and(|k| !k.is_empty()))`. **One observation: CI run
  `47621517844` (`pull_request`) attempt 2, ubuntu job `145997530672`, step `cargo test`,**
  panicking at `mail_ipc.rs:277:5` on exactly that line, target reporting `test result: FAILED. 3
  passed; 1 failed`. Match on the test NAME (rule #2); cite the run and job IDs, not the SHA
  (rule #1).
  **A SECOND observation, on a dependency pin bump: CI run `49251302602` (`pull_request`, PR #293),
  ubuntu job `151521786969`, step `cargo test`** — same assertion, same `mail_ipc.rs:277:5`, same
  `test result: FAILED. 3 passed; 1 failed`. **`gh run rerun --failed` went green on the first
  attempt** (ubuntu job `151534279214`, `cargo test` success), and windows, macos and Shell scripts
  were `SUCCESS` at the same commit on the first attempt. The branch's delta is a two-line
  engine pin bump plus three markdown files, so `src-tauri/tests/mail_ipc.rs` and the
  mail command surface are untouched — the same innocence argument as the first observation, and it
  now covers a change of a different kind (a registry version bump), which is worth knowing: **a pin
  bump is not innocent-by-inspection here either, so re-run rather than reasoning about it.**
  **The proof that the commit is innocent is the strongest available: the tree is byte-identical to
  a commit that passed, and the SAME RUN passed this step on its other two attempts.**
  `git rev-parse 478b89b:src-tauri` and `git rev-parse 31beea9:src-tauri` both print
  `2127953576da58fd222b7e3e55a31b0f6561eeae` — ONE tree — and the entire delta between those two
  heads is **12 lines of markdown** in `docs/agents/flake-registry.md`. `478b89b` passed ubuntu on
  both of its legs (`push` run `47619536652`, `pull_request` run `47619539293`). Inside the failing
  run: attempt 1's ubuntu job `145993442428` ran `cargo test` **green** on that tree, attempt 2 went
  red, attempt 3's ubuntu job `146000381581` is green again (`cargo test`, the census step and
  `pnpm test` all success). Three attempts, one tree, one red in the middle. A markdown file cannot
  break an IPC envelope assertion, and `src-tauri/tests/mail_ipc.rs` is not in the branch diff at
  all.
  **What this red is NOT — and this is the trap in that run: it is not the census guard, and the
  census red in the same run is not this.** They sit on different attempts and different jobs.
  Attempt 1's ubuntu job failed ONLY the census step (its `cargo test` is `success`); attempt 2's
  failed ONLY `cargo test` (its census step is `success`). Two independent incidents in one run —
  do not merge them into one story, and do not go looking for a leak behind this assertion.
  **The mechanism, named before anyone re-reads the command as broken:** the `kind` the test demands
  is a `&'static str` from an exhaustive `match` (`MailError::kind()`; `SessionError` carries its own
  hand-written `impl From<SessionError> for tauri::ipc::InvokeError`, exhaustive on purpose so a new
  variant is a compile error rather than a runtime serialization failure), so **no variant can yield
  an empty `kind`**. A missing `kind` therefore means the rejection never became a typed error at
  all: `invoke_raw` runs the IPC call through `tokio::task::spawn_blocking` and the assertion reads
  whatever came back, so a starvation-shaped response is what to suspect, not a logic bug. The
  failing attempt's payload beyond the panic line was not retrievable, so that paragraph is
  reasoning, not measurement. **Re-run before investigating, and do not "fix" the assertion** — it
  is the guard that caught this, and loosening it would make the envelope untested.

- **`src/components/MessageBubble.test.tsx`'s `renders the session's subagent rows
  nested under the subagent tool call` — FIXED, kept here because the mechanism is
  the reusable lesson.** Observed 2026-12-08 on CI run `48122857738` (`push`) and
  run `48122874820` (`pull_request`), BOTH at the same head, ubuntu job
  `147677880343`, step `pnpm test`:
  `TestingLibraryElementError: Found multiple elements with the text: reviewer`.
  The two matching nodes were named in the failure body — the collapsed header's
  summary span (`min-w-0 truncate text-ui-sm text-foreground-subtlest`) and the
  directory row's name span (`shrink-0 font-medium text-ui-base text-foreground`).
  **The subject is timing, not product:** the header's summary slot began carrying
  an aggregate whose first segment is the child's agent name, so the summary span
  reads `"reviewer · <clock>"` — and RTL matches a node's OWN NORMALISED text, so
  the collision needs the clock segment ABSENT, which is the `durationMs > 0`
  guard's zero arm. Whether the card's mount-time `Date.now()` is sub-millisecond
  past `addSession`'s `startedAt` stamp is scheduling.
  **NOT reproduced locally in 4 probe runs**, every one of which rendered the
  `"<0.1s"` form — so the honest statement is "matches a fast runner's
  scheduling", not "reproduced". The same run's OTHER ubuntu leg and both
  `pull_request` legs were green, and macOS was `cancelled`, so this is one red in
  a set of four legs at one SHA.
  **The fix is a SCOPED query, not a loosened one:**
  `getByText("reviewer", { selector: "span.text-foreground" })`. CSS class tokens
  are exact, so it matches the directory row's name and cannot match the header's
  `text-foreground-subtlest`. The subject is unchanged — the row still renders the
  agent name.
  **The transferable rule:** when a card gains text in a SHARED header, grep every
  test that reads the child's name/verb/agent through a bare `getByText` in ANY
  file — the collision lands in the file that renders the card, not the file that
  owns it. `MessageBubble.test.tsx` rendered `SubagentDelegatingCard` and was
  declared green by a run that happened to lose the race the other way.
