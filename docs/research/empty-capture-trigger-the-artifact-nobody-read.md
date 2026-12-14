---
status: current
last-verified: 2026-12-14
verified-by: >-
  Six parallel researcher dispatches read the engine and desktop trees, and the empty-capture
  claim was then tested against the deny test's real CI failure log — recovered with
  `gh run view 43787599220 --attempt 1 --log-failed` at head `74e38fa1` — plus a local full-binary
  run (`cargo test --test worker_e2e`, 14 passed, 36.59s). The provenance finding — that the
  failing run pinned `fulcrum-harness` 0.3.2, not 0.12.11 — was read out of `src-tauri/Cargo.toml`
  AT THAT SHA (line 121, `git show 74e38fa1:src-tauri/Cargo.toml`) and confirmed against the lock
  file (`git show 74e38fa1:Cargo.lock`), not inferred from `main`. Every engine citation is BY
  CONTENT (symbol + crate-relative path + test name), never by line number, per this repo's
  locate-by-content rule and ADR 0125's amended anchor rule, and never with a version number inside
  the sentence that names the symbol.
  Re-verified and corrected 2026-12-14 (card (#116)) with: two `git show` calls against `74e38fa1`
  for the pin (`:src-tauri/Cargo.toml`, `:Cargo.lock`); `gh run view <id> --attempt 1 --log-failed`
  byte counts and per-attempt `grep -c` for every cited run; `gh api
  repos/archimedes-codes/archimedes/actions/runs/<id>/jobs` for the failing legs; a 30-day
  `created=` window scan of the `CI` workflow with a per-attempt `grep -c`; `grep -c` of the error
  string across the vendored 0.3.x and 0.12.11 trees; and reads of
  `worker_smoke.rs::every_frame_after_start_carries_a_monotonic_frame_seq` and of
  `StartEnv::with_diagnostics_dir` at the pinned crate. The corrections are marked in place
  throughout; no section is rewritten that they do not reach.
task: tsk_02da2b85-b867-4fba-92a9-105fb4ea0cdb
---

# The empty-capture trigger: what the failing artifact actually says

Card #116 was filed on a premise its own CORRECTION then overturned: that the flake's error string
proves nothing about which guard fired, so the mechanism is "the empty capture", and the trigger is
unexplained. **Both halves need revising, and the revision comes from an artifact nobody had read.**

This record supersedes nothing — `settled-with-no-output-two-guards-one-rule.md` stays `current` and
is right about everything it measured. What it did not have is the *version* the failing CI run
executed. That one fact reorganises the whole card.

## 1. The finding: every observation on this card ran against a tree with BOTH guards alive

The card's six dispatched angles all read `fulcrum-harness` **0.12.11** — the currently pinned
crate, the one PR #59's deletion shipped in. The failing run the card is *about* did not.

| Fact | How measured |
|---|---|
| The doc's length, stated once so it is not re-derived wrongly | **186** source lines, last byte `.` (no trailing newline) — `git show c233b988:docs/research/empty-capture-trigger-the-artifact-nobody-read.md \| wc -l` → 186, `tail -c1 \| xxd -p` → `2e`. `git diff --numstat` reports **187** for the same file: git counts the line plus the `"\ No newline at end of file"` marker. Both numbers describe the same file; neither is a second claim about its length |
| The failing log the registry cites for this card is run `43787599220`, **macos-latest** leg | `gh run view 43787599220 --attempt 1 --log-failed \| wc -c` → **351,966** bytes; the failing step is `cargo test (data dir redirected via HOME)` and its ubuntu / windows legs are both `success` (`gh api …/actions/runs/43787599220/jobs`) |
| **Every log the registry cites is reachable today — the "logs expired" reading is void** | `gh run view <id> --log-failed` returns the **default (latest) attempt's** log, so a run that went green on re-run yields **0 bytes** without the log having expired at all. All four zero-byte results were green re-runs (`run_attempt: 2`). With the durable form `gh run view <id> --attempt 1 --log-failed`: `43881764169` → **406,911** bytes, `47617838237` → **470,742**, `41280792380` → **533,327**, `43787599220` → **351,966** |
| That run's head is `74e38fa1`, docs-only: one file, +158 lines | `gh api repos/archimedes-codes/archimedes/commits/74e38fa1…` → `files: ["docs/features/anthropic-output-ceiling-known-gaps.md"]`, `additions: 158` |
| **Its `src-tauri/Cargo.toml` pins `fulcrum-harness = "0.3.2"`** | cited twice, so it is re-checkable: `git show 74e38fa1:src-tauri/Cargo.toml` at line **121** reads `fulcrum-harness = "0.3.2"`; `git show 74e38fa1:Cargo.lock` resolves `name = "fulcrum-harness"` / `version = "0.3.2"` / `source = "registry+https://github.com/rust-lang/crates.io-index"` |
| **Guard B was ALIVE in 0.3.2** | `grep -c "settled with no output"` in that version's `src/worker/core.rs` → **2**; its `Inbound::SubagentResult` arm reclassifies an effectively-empty `Completed` with **no tool-activity condition** |
| Guard A was present with the same string and the same condition | `settled_outcome`: `content_is_effectively_empty(&output) && !capture.saw_tool_activity()` |
| `captured_text()` was already last-message-id-only in 0.3.2 | read in that version's `src/worker/manager/subagent_flow.rs` |
| The retry ladder is identical in both versions | `DEFAULT_MAX_ATTEMPTS = 5`, `base_delay = 1s` in `src/harness/retry.rs` of **both** 0.3.2 and 0.12.11 |

**The version string this doc used to carry was wrong by a patch, and the line number was right.**
An earlier reading of this table quoted the wrong patch on line 121 of that `Cargo.toml`. Re-measured
above, line 121 is the right line and the pin on it is `0.3.2`; the lock file resolves the same
version from the crates.io registry, so the reading is confirmed by two independent artifacts rather
than by one API body. **The conclusion is unaffected, and it is worth stating why:** the guard is
alive anywhere in the 0.3.x line — `grep -c "settled with no output"` returns **2** in 0.3.2's
`src/worker/core.rs` *and* 2 in every other 0.3.x release checked, with the same reclassifying
`Inbound::SubagentResult` arm and no tool-activity condition in either. And **today's** pin
(`src-tauri/Cargo.toml`, `fulcrum-harness = "0.12.11"`) has
that arm as a documented pass-through — its comment reads "The inbound edge is a PASS-THROUGH" — with
**0** occurrences of the error string in `src/worker/core.rs`. So "the failing run executed a crate
that still contains the deleted guard" holds whatever the patch number is, and only the 0.12.x line
is free of it.

So the flake's recorded observations were produced by a crate that still contains the guard the
previous card deleted. **PR #59's deletion is therefore not "unobservable from the desktop" for the
flake's own history — it is a change to the code that produced every observation on this card.**
What is still true, and is the previous card's point, is narrower: no *green* test in either repo can
demonstrate the deletion, because it only fires on an empty capture.

## 2. The chain: the failing run's OWN sibling assertion identifies the guard

The card's CORRECTION is right that the error string alone cannot tell you which guard fired. It was
never tested against **the assertion three lines earlier in the same test, in the same run** — which
can.

`the_definition_permission_deny_refuses_the_child_real_worker` asserts, in file order:

1. `assert_eq!(closed["status"], "completed", "a gate refusal is a tool RESULT the child recovers
   from, got {closed:?}")`
2. `assert!(!sub_is_error, "the dispatch Completed (the refusal is inside the capture), got
   {sub_result:?}")` ← **the one the registry records as failing**

The run's panic text is assertion (2)'s verbatim. **Assertion (1) therefore passed** — a test stops
at its first failed `assert!`, and (1) precedes (2).

Now the ordering that makes this decisive, read in 0.3.2's `subagent_flow.rs`:

- the `Race::Settled` arm computes `output = capture.captured_text()`, calls `settled_outcome`, and
  passes the resulting `outcome` to `finish_subagent`;
- `finish_subagent` emits `subagent-closed` with `"status": "completed"` or `"status": "failed"`
  **from that outcome**;
- only then does it call `sink.deliver(state, parent_session_id, wire, outcome)`;
- **guard B sits downstream of `deliver`**, in the parent's `Inbound::SubagentResult` arm.

Consequence: if guard A had returned `Failed`, `finish_subagent` would have emitted
`status: "failed"` and assertion (1) would have reddened **first**, with a different message.

| Observed | Implies |
|---|---|
| assertion (1) passed (`status == "completed"`) | guard A returned **`Completed`** — its tool-activity exemption fired, exactly as it must for a child that announced `bash` |
| assertion (2) failed with `isError: true` | the `Failed` was manufactured **after** the close event, downstream of `deliver` |
| both | **guard B fired.** The guard contradiction is the mechanism, measured from the artifact |

This is a stronger claim than "the string is ambiguous", and it is not a mutation and not a green
test — it is a reading of one real failure against the code that version executed. **VERIFIED FACT**
for the ordering and the emission sites; the conclusion is an **INFERENCE** that rests on assertion
(1) having passed, which the libtest ordering guarantees.

**One honest limit.** Assertion (1) passing is an inference from libtest's fail-fast behaviour, not a
printed line — CI shows the failure, not the passes in between. It is a sound inference (a
`assert_eq!` that fails aborts the test body), but it is an inference.

**And one limit on the chain's SCOPE, which is not a limit on its conclusion: the chain is version-
bound to 0.3.2 and must NOT be replayed against 0.12.11.** Both steps above depend on a crate in which
guard B existed. On today's pin the same test reddens somewhere else, for a different reason: there,
guard A — `settled_outcome`'s `content_is_effectively_empty(&output) && !capture.saw_tool_activity()`
— is the **single** rule, because the second guard is gone, so the inference "assertion (1) passed ⇒
guard B manufactured the `Failed`" has nothing to conclude from. Concretely, for this test's child,
which announced `bash` and was refused: an empty capture takes **guard A's tool-activity exemption**
(the announcement is known to guard A and is *not* known at
guard B's edge, where `SubagentOutcome::Completed` carries no tool-activity field), so guard A
returns `Completed { output: "" }`. Guard A's exemption is what keeps it `Completed`, and the deleted
guard is therefore **no longer available to manufacture the `Failed` the second assertion sees.** Read the chain as a reading of one crate that
no longer ships, not as a standing rule about the test.

## 3. What the empty capture still is, and what is now refuted

Guard B explains the **mislabelling**. It does not explain why the capture was empty, and that half
of the card stands. Six angles enumerated it; four candidates die by code:

| Candidate | Verdict |
|---|---|
| `captured_text()` spans two message ids | **Refuted as an emptying path.** An empty-text final message never reaches the capture at all — `normalize`'s `message_start` arm returns `Vec::new()` and emits no frame — so `last_message_id` keeps the *previous* message and the capture is **stale-non-empty**, a different defect |
| `is_bookkeeping_message_id` drops a real answer | **REFUTED, twice over.** The predicate is **exact `:`-field equality**, not substring (the card's phrasing was wrong), and **no wire carries a `messageId`** — `ProviderEvent` and `RpcEvent` have no id variant; every id is minted by `TurnState` as `{6-hex}:m{n}`, and a hex stamp can never equal any of the five words |
| a cancel lands between the two adjacent emits | **NOT REACHABLE.** `Inbound::Abort` needs a *parent* cancel (neither test issues one); `Inbound::Close` comes only from `detach_worker`/`reap_all`/`finish_subagent`, none of which touch a child's `drives` entry mid-turn; the `Race::Dead` arm is **disabled** while a tool call is in flight and its bound is 30 minutes |
| `feed_capture`'s missing-`drives` early return, `Dead`/`Cancelled`/`Exited` | **Ruled out** — wrong error strings; the observed string exists only in `settled_outcome`'s `Race::Settled` arm |
| **`Lagged` on the parent's 256-slot broadcast** | **OPEN.** The only place a frame is discarded in normal operation. Its pin, `lagged_frames_log_continue_and_preserve_partial_salvage`, proves exactly what a lag costs a capture — and nothing observes a lag |
| **the child's two stdout writers reorder** | **OPEN, and unmeasured.** The loop task writes `SinkFrame`s, a spawned pump task writes `Outbound::Event`s; `stamp_outbound` runs **outside** the per-line mutex. There is **no ENGINE reader, and no reader that observes the chunk-versus-settle pair** — the one desktop reader, `worker_smoke.rs::every_frame_after_start_carries_a_monotonic_frame_seq`, reads `frameSeq` off the real wire and asserts *contiguity* (`seen[0] == 1`, then `pair[1] == pair[0] + 1` over `seen.windows(2)`). ⚠ **An earlier version of this row called that assertion "blind to reordering", which is WRONG**: a two-frame reversal `[8, 7]` trips `pair[1] == pair[0] + 1`. Its real limitation is scope — it reads the **first three stamped frames** of a startup-only session (`subagentEnabled: false`, `enabledTools: ["bash"]`, no `prompt` frame, so no turn runs), so no answer-chunk-versus-settle pair exists in what it observes. Enqueue-order ≠ write-order across those two writers. Same-channel order IS guaranteed (one pump task drains in order) |

The two survivors are both **feed-side**, and they make opposite predictions about latency — which is
the discriminator the card needs and nobody has run.

## 4. The 15 s is the retry ladder, and it does NOT discriminate

The forced reproduction (deleting the child's streamed `content` delta) reddens
`subagent_dispatch_end_to_end_real_workers` with **byte-identical** text to the CI failure, in
**15.09 s against 0.08 s healthy**. That 190× was unexplained; it is now explained, and the
explanation *removes* it as evidence:

`acc.text.is_empty() && acc.tool_calls.is_empty()` → `handle_empty_turn` → `retry_abandoned_attempt`
→ `RetryPolicy` exponential backoff, `base_delay = 1s`, `DEFAULT_MAX_ATTEMPTS = 5` → **1+2+4+8 =
15.000 s** against a measured 15.09 s. The empty capture is a *sibling symptom* of five empty turns,
not a cause of the latency.

So: the forced route proves an empty capture is **sufficient** for test 1's exact CI text. It does
**not** prove the CI capture emptied by that route, and on the interleave route `Race::Settled` fires
immediately and the 15 s is absent. **The two open candidates predict different durations, and the
failing run's duration cannot settle it** — the full local healthy binary run is **36.59 s** against
the failing run's 30.68 s for the same file, so the failing run was not slow.

## 5. Why this flake survived: the frame path is instrumented once, and that one instrument is unarmed

The registry's negative evidence — "no `worker pump lagged` line appears in the failed log" — is
**VACUOUS**, and not for the reason the previous card guessed:

- `diagnostics::record` appends to a **file** (`diagnostics.log`), never stdout, and returns
  immediately unless a host armed a directory with `diagnostics::init`.
- The test harness builds its `StartEnv` through `from_parts`, whose `diagnostics_dir` is `None` —
  the engine's own doc calls that "the load-bearing default, not an omission".
- The test process never calls `diagnostics::init` (only `src-tauri/src/lib.rs::run()` does, and no
  integration test reaches `run()`). The **child** is unarmed too.
- The `FULCRUM_DEBUG=1` route is inert here for the same reason: a missing `init`, not a missing
  var. Measured — a scratch `XDG_DATA_HOME` produced **zero** files.

Enumerating every hop from the child's stdout to `feed_capture` yields **eleven sites**, of which two
can drop frames in normal operation (`Lagged`; `feed_capture`'s silent `else { return; }`, which has
**no log at all on any channel**) and the rest are terminal or refuted. **None is observable in a CI
log for these two tests.** That is the answer to "why did this survive": a frame can vanish at six
places and the log cannot say which, and the one site with a purpose-built always-on line writes to a
file nobody opens.

**The instrument that fixes this is not a monotonicity assertion.** §7 gap 2 used to recommend
asserting `frameSeq` *monotonicity* at the parent's read task, and that recommendation is blind: a
reordering **preserves** contiguity — writing frames 7 then 8 in either order still yields the set
{7,8} — so a monotonicity pin cannot see candidate (B) at all, and `worker_smoke.rs` already pins it
(see §3's last row). What a reordering destroys is *ordering against causality*. The correct
assertion is **"a causally-preceding chunk's `frameSeq` is less than a later-in-log settle's"**, read
from the **parent's `supervisor.log`** — armed with `debuglog::init(true, Some(scratch))` — because
the parent's read task is one sequential loop that logs each inbound line and then `send`s it in read
order, so the order lines appear in that file **is** the order `feed_capture` sees. Both halves, and
the reason, are cross-referenced from the flake registry, which now carries the same correction.

## 6. Two registry defects, and one wrong attribution

| Defect | Evidence |
|---|---|
| **`43787599220` is labelled "ubuntu, `push`"; the failing job is `macos-latest`** | `gh api repos/archimedes-codes/archimedes/actions/runs/43787599220/jobs` → ubuntu-latest `success`, windows-latest `success`, **macos-latest `failure`** (failing step `cargo test (data dir redirected via HOME)`) — and the run-level `event` really is `push`, so only the OS half of the label was wrong. The panic line carries `Lint, test, and build (macos-latest)` |
| **the `grep -c` = 0 check is void** | §5 — the artifact that would contain the line is unarmed and deleted with the test's scratch dir. The entry also never names the pattern it greps for, so what that `0` measured cannot be recovered from the docs at all |
| **the mechanism note's capture witness is wrong for this test** | it says "the capture carries the child's **denied `bash` tool result**". A tool result never becomes an `agent_message_chunk`, and `SubagentCapture` is fed only from the `session-update` stream. The capture's non-empty witness is the child's **final answer**; the note's own closing instruction ("start from the child's FINAL ANSWER") is right and the sentence above it points at a string guard A can never see |

The first two are worth fixing where they stand, because both send the next reader the wrong way:
one tells them which OS is affected, the other tells them a hypothesis was tested when it was not.

### 6.1 Four of the sibling entry's five observations do not carry the error string

The sibling entry (`subagent_dispatch_end_to_end_real_workers`) records **"Five observations, one per
OS leg"** and lists five runs. Re-measured per run on attempt 1, **four of the five do not contain the
registered string at all** — `gh run view <id> --attempt 1 --log-failed | grep -c "the subagent
settled with no output"` prints **0** for each, on a log that is hundreds of kilobytes long, so these
are not empty-log artefacts:

| Run | `grep -c` of the string | What the run actually is |
|---|---|---|
| `41052924099` | **0** | a **temp-dir-census-only** red. `cargo test` was **GREEN** (`Running tests/worker_e2e.rs` … `test result: ok. 6 passed; 0 failed`, whole suite `1536 passed; 0 failed`) and the job died on `error: the Rust test suite left 1 new directories in /private/var/folders/… — #96's leak is back` |
| `41228486025` | **0** | the same shape. `Running tests/worker_e2e.rs` → `test result: ok. 6 passed; 0 failed` (suite `1602 passed; 0 failed`), then the same census `error:` line |
| `41188804029` | **0** | a **different assertion in the same test**. `subagent_dispatch_end_to_end_real_workers` fails `assertion 'left == right' failed: system + user + assistant` with `left: 2 / right: 3` — the recorded request array carries only `system` and `user` |
| `41054872558` | **0** | a **different assertion in the other test**. `the_definition_permission_deny_refuses_the_child_real_worker` fails `the SubagentDispatch arrives within the bound` |

**Four of those five citations do not evidence what the entry says they evidence.** The run IDs are
still real observations of *something* — three of them are real reds on real legs — and they are kept
for that reason, because deleting them would destroy the only record that those runs were ever red.
The **entry** is corrected in Part B (`docs/agents/flake-registry.md`), where the corrected count is
recorded beside the IDs. What survives as evidence for this card's string is `41280792380` alone, and
it is the one the entry itself already singles out as the run that then passed on re-run.

## 7. Gaps — the handoff

1. **Why the capture was empty is STILL OPEN.** §3 narrows it to two feed-side candidates that make
   opposite latency predictions. Nobody has run the discriminator.
2. **The instrument that would settle it does not exist.** Two changes, neither made:
   - arm the always-on channel in the test process — `diagnostics::init(Some(<the test's temp dir>))`
     in `worker_e2e.rs`'s `E2e::new()` (it already mints a scratch dir that outlives the body), plus
     `StartEnv::with_diagnostics_dir` so the **child's** `harness:` lines are alive. **Half of this
     half needs no engine change: `StartEnv::with_diagnostics_dir` ALREADY EXISTS and is `pub`** in
     the pinned crate (`src/worker_types.rs`), and the child **already inherits the parent's
     directory** — `worker/manager/subagent_flow.rs` does
     `let env = env.with_diagnostics_dir(parent_env.diagnostics_dir.clone());`. So one builder call on
     the parent's env arms both sides and the remaining work is test-side only, which changes the size
     of it. (Scope note, so nobody over-reads it: the setter is present in the 0.10.0-and-later
     0.x line; the 0.3.x crate this card's failing run executed predates it — **first present in
     `0.4.2`**, absent from `0.4.1` and from the whole 0.3.x line. Measured across every cached
     `.crate`: absent at 0.3.0–0.3.3 and at 0.4.1, present from 0.4.2 (`src/worker_types.rs:520`),
     present at 0.10.0 (`:595`). The 0.10.0-and-later range is simply the range this branch's
     `StartEnv` uses.)
   - assert a **causal ordering**, not a monotonicity, at the parent's read task. `frameSeq` is
     already on the wire (`stamp_outbound`). There is **no ENGINE reader, and no reader that observes
     the chunk-versus-settle pair** — the one desktop reader,
     `worker_smoke.rs::every_frame_after_start_carries_a_monotonic_frame_seq`, reads it off the real
     wire and asserts contiguity (`seen[0] == 1`, then `pair[1] == pair[0] + 1` over
     `seen.windows(2)`). ⚠ That assertion is **NOT** "blind to reordering" as this section used to say:
     a two-frame reversal `[8, 7]` trips it. Its limitation is **scope** — it reads only the first
     three stamped frames of a startup-only session (`subagentEnabled: false`, no `prompt` frame), so
     the pair this candidate is about is never in what it reads. The assertion to add is therefore *"a
     causally-preceding chunk's `frameSeq` is less than a later-in-log settle's"*, taken from the
     **parent's `supervisor.log`** (armed with `debuglog::init(true, Some(scratch))`), whose line
     order IS the order `feed_capture` sees — the parent's read task is one sequential loop that logs
     and then `send`s in read order. This is the cheapest instrument that ends the question, and it
     is the plan's Spec Decision 2 (monotonicity is blind) and Decision 3 (the log's order is the
     capture feed's order).
3. **Every cited failing log is reachable today — the "logs expired" inference is void.** What
   `gh run view <id> --log-failed` returns is the **default (latest) attempt's** failed-job log, so a
   run that went green on re-run yields **0 bytes** with nothing having expired; all four of the
   zero-byte results measured here were `run_attempt: 2` re-runs. The durable form is
   `gh run view <id> --attempt 1 --log-failed`, and it returns `43881764169` → **406,911** bytes,
   `47617838237` → **470,742**, `41280792380` → **533,327**, `43787599220` → **351,966** — every one
   carrying the registered string exactly once. **The doc's own advice survives this and should be
   kept: an observation should be archived into the repo the day it is seen.** What dies is only the
   inference drawn from a `0` — a `0` from the default attempt means "the latest attempt was green",
   not "the evidence is gone". Cite the run ID *and* `--attempt 1`.
4. **Whether the 0.3.2 guard B is the same shape as the deleted one was checked only for the string
   and the condition**, not line-by-line against 0.12.11's deleted arm. The conclusion in §2 does not
   depend on the difference, but a fix does.
5. **Test 1's observations were never read against their own pins — and §6.1 is the result of reading
   them.** `43787599220` proves the *deny* test's failure was guard B; the sibling test additionally
   asserts `metrics["output"] == "the answer is 42"`, so an empty capture reddens it even with guard B
   gone. **The conclusion survives: an empty capture does redden it.** What does not survive is the
   mechanism this gap used to imply — on 0.12.11 the guard that would have relabelled the outcome is
   gone, so `assert_eq!(closed["status"], "completed", …)` is **assertion #1** of that chain and
   reddens **first**, with the error string riding the payload rather than standing alone at
   `assert!(!sub_is_error, …)`; the `metrics["output"] == "the answer is 42"` check is **#3**. Read
   the two tests as reddening at *different* assertions for different reasons on today's pin — which
   is exactly why §2's inference chain is version-bound and must not be replayed against 0.12.11. The
   sibling's logs are **not** lost, so the same treatment is available for it: `41280792380` returns
   533,327 bytes under `--attempt 1` and carries the string (§6.1, gap 3).
6. **A documentation defect found, not fixed:** `src-tauri/src/bin/fake_worker.rs`'s module header
   claims the `worker_e2e` flake family spawns *that* binary. It does not — both tests spawn the real
   binary via `RealWorkerFactory` / `CARGO_BIN_EXE_fulcrum`. Anyone who reaches for `fake_worker`'s
   scripted scenarios is aiming at the wrong process.
7. **"Rare" means something different than it did a week ago, and the count is what says so.** A
   30-day window scan of this repo's `CI` workflow — 604 runs, 580 of them `CI` push/pull_request —
   with a per-attempt `gh run view <id> --attempt 1 --log-failed | grep -c "the subagent settled with
   no output"` on each finds **26 runs carrying the string, 8 of them dated 2026-12-06 or later, three
   of those `push` runs on `main`** (`47856715572` 2026-12-07, `48162069460` 2026-12-08,
   `48194246087` 2026-12-09), and the newest observation two days old on a feature branch
   (`48946418032`, 2026-12-12). **25 of the 26 are the deny test**; the string has not been observed
   from the sibling test alone in the whole window. The count, its instrument and its floor are
   recorded in full in the flake registry's deny entry, which is the file a future reader opens
   first — the reason it lives there is that the count is an argument about *how to treat the next
   red*, and the next red is read in the registry. **The limit that must travel with any such count:
   one green run on `main` after the 0.12.11 pin bump is NOT evidence of absence** — at roughly one
   observation every one to three days a single clean run is inside the noise, and the pin bump
   changes which assertion reddens, not whether the capture empties.

**Next step:** plan the instrumentation in gap 2 from this report. It is two small test-side changes
in the desktop repo, neither touches the engine — and the second is smaller than this report first
said, because `with_diagnostics_dir` already exists and the child already inherits the parent's
directory — and it is the first thing in this card's history that can *distinguish* the two surviving
candidates rather than argue about them.
---

## 8. The observation — N runs, the instrument named, and the verdict (card #116, Task 3)

§7's "next step" was executed. This section records what the instrument said, the measurement that
proves it *could* have said otherwise, and the honest verdict — including the two things it did
**not** establish. §1–§7 above are unchanged.

**The run.** `cargo test --test subagent_capture_ordering -- --nocapture`, ten consecutive runs
(one recorded loop command, `/tmp/ecb/t3-final-loop.sh`), on this host, against the pinned
`fulcrum-harness 0.12.11` from the crates.io registry — the bare version, `cargo tree -i
fulcrum-harness` printing no path suffix. Every run recorded **both** its exit code and its pass
count, because a filter that matches nothing exits 0 with `0 passed`:

| # | exit | passed | inbound census | parent outcome | `worker pump lagged` |
|---|---|---|---|---|---|
| 1–10 | **0** | **1** | 62 parsed, 0 skipped, 3 chunks, 2 settles, **5 ordered pairs COMPARED** | `status=completed`, `metrics["output"]="CAPTURE-ORDERING-PROBE-42 tail"`, effectively-empty=**false** | **0 lines** (file written every run) |

Ten for ten: exit 0, one passing test, `skipped = 0` (no inbound line was cut mid-JSON on this
fixture's wire), and the child's distinctive answer text delivered to the parent. **The parent's
outcome was non-empty in all ten runs**, so the empty capture this card is about did not occur
locally at all.

**N, and its arithmetic — the zero-rate branch, stated with its limit.** The local per-run rate of
the instrument firing was **r = 0/10 = 0**, so `N = ⌈log(0.05)/log(1−r)⌉` is **undefined** (`log(1)`
= −∞): no finite N can bound the miss probability at a zero observed rate, and inventing a larger N
to look conclusive would be the same error as claiming a fix from one green run. **N is therefore
reported as 10 — the plan's stated zero-rate branch — with its limit named:** ten runs bound nothing
about a CI-observed rate of roughly one failure every one to three days. This is a *local*
non-reproduction on a two-chunk mock stream, not a refutation of the CI observations.

**The sensitivity evidence, and it is not the shape this plan expected.** The plan's step 1 asked
whether mutation 2 (moving `stamp_outbound` inside the stdout lock) changes Task 2's verdict. It
does **not** — but the reason it does not is a measurement, not a shrug, and it is more useful than a
yes:

1. **The patch was proven LIVE, not assumed.** Two independent proofs, because a `[patch.crates-io]`
   that silently does nothing exits 0 and builds the published crate (`.cargo/config.toml.example`
   documents exactly that trap): `cargo tree -i fulcrum-harness` printed
   `fulcrum-harness v0.12.11 (/home/daniel/ecb-mutation2/…)`, and — the behavioural proof — the
   *inverted* comparison (mutation 1, `sseq >= cseq`) reddened with **exactly Task 2's 5 violations
   while the patch was live.**

   ⚠ **Read "5 violations" with its denominator, or it reads as an arbitrary subset:** the scan
   `comparisons` count on this fixture's wire is **5** (§8's run table above: 3 chunks, 2 settles, 5
   COMPARED), so the inverted predicate fired on **every** comparison the scan ran — which is
   **all 5 of them**, but that is a DERIVATION and not a counted violation list: the inverted
   predicate is total over the comparison set, so on a wire the measurement reports 0 clean
   violations the figure is 5 by construction. That is a stronger sensitivity result than "some
   frames reordered".

   ⚠ **A `grep` for the mutation's marker string in the built binary is NOT a valid probe** — it
   reports 0 on a correctly patched tree, because a binary carries string literals and not doc
   comments. The control that settles it is a comment-derived string that *should* be present
   (`the Supervisor is gone` → 1 hit) beside the marker (→ 0 hits).
2. **Under mutation 2, Task 2's verdict did NOT change:** 1 passed, and the child's wire was
   byte-identical to baseline — chunks at `frameSeq` 8 and 11, settle at 21.
3. **The controlled experiment is what makes that interpretable.** The engine copy was reverted to
   byte-identical (`diff -rq src/` empty), the patch left pointing at it, and the inverted test
   re-run: it **still reddened with the same 5 violations**. The same input under the same
   conditions, engine mutated vs engine pristine, produced *identical* output — so mutation 2 has **no
   observable effect on this fixture's wire**, and Task 2's verdict could not have changed.

**Why it has no effect, and the gap that leaves.** Reading the wire shows the two writers this
mutation was meant to serialise do not contend in a way the counter can see: the main loop's
`outbound_rx` arm and the pump task write frames that are already causally separated, so taking the
stamp outside the lock costs nothing observable here. Two structural facts about the log had to be
measured before any of this could be read at all, and both make a naive version of the check report
noise:

- **The log holds TWO counters, not one.** One `supervisor.log` per parent process receives every
  Worker it spawns, and each Worker stamps from its OWN counter, reset at its `Start`
  (`frame_seq.store(0, …)` on `Inbound::Start`). `frameSeq` 1..20 is the PARENT's and 1..37 the
  CHILD's, interleaved. A lens comparing numbers across workers reports **157 false inversions on an
  unmutated tree** — measured, and the reason the lens segments on the `hello` handshake. Read that
  157 with its measurement basis: it came from the lens's FIRST shape, which compared every
  `frameSeq` in one file against every other, and it is a figure of that shape and not of today's.
  Re-measured on a sibling unmutated run of the same whole-file shape it reads **155**, so it is
  run-to-run and not a constant. The PER-SEGMENT lens the tree carries today reports **0** on the
  parent segment on every recorded run and **0–1 intermittent** on the child's. A reader reconciling
  this line against a current lens output is comparing two different instruments.
- **`display-upsert` lines are NOT wire frames.** They are synthesised parent-side by
  `summarise_display_upsert` (`worker/client.rs`) and logged in place of the real frame; they carry
  no `frameSeq`. They are excluded from the arithmetic.

**What the instrument DID find, and it is a new candidate.** The per-worker lens reports, on every
run, the frames whose stamped `frameSeq` disagrees with their delivery order:

- **A `frameSeq` COLLISION, in all 10 recorded runs (§8's table above) and in both inversion samples
  (14 and 20 runs): the child stamps `21` twice** — once for the
  `event`/`agent_settled` and once for a `sink-frame`/`tool_call_update`, delivered adjacently at log
  positions 44 and 45. Two frames sharing one number means the shared counter handed out the same
  value twice, which is only possible if the stamp is not atomic with the write. It is intrinsic to
  the **pristine** crate: the collision survives the controlled revert above.
- **Number GAPS, on every run** (parent `[9, 11]`; child `[9|10, 13|14, 23, 28|29|30]`) — a number
  taken and then not written, the other half of the same race.
- **Delivered-order inversions of non-ordered-pair frames, intermittently** (4/14 and 4/20 runs in
  two independent samples): e.g. the parent's `frameSeq=16` `message_start` delivered before
  `frameSeq=15`. One apparent hit was investigated and is the PARENT's own `message_start`(28) ahead of
  its `agent_message_chunk`(27), two `event`-kind frames, not the chunk-versus-settle pair.
- **⚠ The claim "never once was an inversion inside the ordered pair" was WEAKLY EVIDENCED when
  first written, and is now re-measured on a corrected instrument.** The original wording rested on
  the lens's `[INVARIANT PAIR]` tag, and that tag was computed as
  `is_answer_chunk(l) || is_settle(l)` over **either** side — an OR across "either side is EITHER
  member", which does not answer the question it was tagging. A chunk inverted against any unrelated
  frame satisfies one disjunct through the chunk alone, so such an inversion was tagged as a
  reordering of the capture feed's own frames. **Measured consequence:** one run tagged an
  `agent_message_chunk` numbered 12 delivered before an unrelated `message_update` numbered 11 — the
  misreading in the direction that matters, since `[INVARIANT PAIR]` reads as "candidate (B) reached
  the capture". So the tag could not have supported a negative claim of the form "no pair inversion
  ever occurred": it was not detecting the pair.
  The tag is now `is_invariant_pair_inversion(a, b)`, which requires **one `agent_message_chunk` and
  one `agent_settled`** — both sides, the two right kinds. Its six unit tests are mutation-proven:
  restoring the old OR reddens 5 of 6 (the genuine-pair case passes under both shapes, which is why
  it is not the discriminator), and the run that produced the mislabel is pinned as
  `a_chunk_inverted_against_an_unrelated_frame_is_not_a_pair_inversion`.
  **Re-measured on the corrected instrument: 15 runs, 3 carrying an inversion, ZERO tagged** —
  together with the earlier 25-run sample (8 inversions, of which the only tagged hit is the
  mislabel above). The conclusion **stands** and is now load-bearing rather than assumed: no inversion
  inside the ordered pair was observed, and the instrument can now tell that apart from an inversion
  between unrelated frames. Candidate (B) remains **unreached**, not excluded — the pair is simply
  never reordered on this fixture, which is the same reachability gap as mutation 2.

**The verdict — prediction-table row 5, quoted, with the two gaps stated.**

> The inbound log is clean across all N runs, **no** lag line, the parent's outcome is **non-empty**,
> and the mutation-2 sensitivity check proved the assertion can fire | **(b) satisfied:
> unreproducible across N observations, instrument named.** Record N, the command, the host, the
> crate pin, and the sensitivity evidence. This is a legitimate terminal state, not a failure.

That row is selected, and the card's "Done when" is satisfied in its second shape: the trigger was
**not** identified by a reproducing measurement, and it is proven unreproducible across **N = 10**
local observations **with the instrument named** (`src-tauri/tests/subagent_capture_ordering.rs`).
Three qualifications travel with it and none may be dropped when this row is quoted elsewhere:

1. **"The mutation-2 sensitivity check proved the assertion can fire" is satisfied by MUTATION 1,
   not mutation 2.** Mutation 2 could **not** be made to redden anything, and the plan's last row
   ("the instrument is not proven sensitive, so no negative result is admissible") was therefore a
   live possibility. It does not apply, because sensitivity has a *different* and stronger proof
   here: the inverted comparison reddens with **5 violations on a correctly-ordered wire** — which is
   **all of the `comparisons` count — 5 of 5 by construction on a wire with 0 clean violations, a
   DERIVATION and not a counted list** (§8's run table above) — so the assertion demonstrably fires
   when the ordering it checks is broken. Mutation 2's failure to
   redden is a statement about *that mutation's* reach on this fixture, not about the instrument's
   sensitivity. **The instrument is proven sensitive; it is NOT proven sensitive to candidate (B)
   specifically, because nothing in this run forces the child's two writers to contend.** That is
   the stated gap.
2. **No lag line is weak evidence, not strong.** The channel was armed and `diagnostics.log` was
   written on all ten runs (2 lines each), so the witness was present and silent — but a 256-slot
   broadcast does not lag on a two-chunk mock stream. Row 3's absence here is expected, not
   informative.
3. **The empty capture never occurred.** Every row of the table is about *reading* an empty capture;
   ten runs with a non-empty one cannot exercise any of them. The trigger remains **unexplained**,
   and the collision + gaps above are a **new, previously unrecorded candidate** that no earlier
   note on this card contemplated — recorded here as a follow-up, not as a diagnosis.

### ⚠ A NEW LEAD, found 2026-12-15 while reviewing the instrument — and it names a mechanism

Two independent findings, both measured, that together point at a mechanism nobody had proposed:

1. **The engine documents, in its own words, a window in which `feed_capture` becomes a permanent
   no-op.** `src/worker/manager/subagent_flow.rs` (~1748-1760, `fulcrum-harness 0.12.11`) describes
   the teardown's `drives` clear and the `drives.remove` at the end of `finish_subagent`, and says
   the window between them is **"WIDE, not narrow"**: `reap_worker` sits between them and awaits the
   child's exit with **up to TWO SECONDS** of grace. The pump is live for all of that — *"it stops
   only when the process dies"* — so a frame landing in those ~2 s is fed to a `drives` entry that
   has already been drained. The comment's own conclusion: **"once `drives.remove` lands NOTHING can
   ever repair it: `feed_capture` becomes a permanent no-op for this child."**

   **That is candidate (A)'s drop site, and it is not a `Lagged`.** It is the silent
   `let Some(drive) = drives.get_mut(session_id) else { return; };`, and the engine has already
   characterised the race that reaches it. The card's two candidates were both feed-*side*
   mechanisms; this one is a **teardown-ordering** mechanism with a named ~2 s window and a named
   consequence (an unrecoverable row). It is consistent with every observation on this card: the
   inbound log stays **clean** (the frames really did arrive and really were in order — the lens
   agrees), and the capture is empty because the frames were fed to a drained entry.

2. **The instrument's own scan cannot see a chunk that precedes its settle in the log.**
   `scan_causal_ordering` filters `settles.iter().filter(|s| s.position > chunk.position)`, so a
   settle logged BEFORE its chunk is never compared — measured directly: a synthetic wire with
   settle@10/seq 11 and chunk@11/seq 12 yields **`comparisons = 0, violation = false`** under the
   current predicate. The existing `comparisons > 0` vacuity guard is satisfied by the PARENT's later
   pairs, so the run still reads green. (An automated review raised this as "pair them regardless of
   position"; that remedy is **wrong as stated** — on a healthy wire every settle is logged after
   every chunk of the same turn, so dropping the position filter compares cross-turn pairs and
   manufactures violations. The honest form is to compare a chunk against a settle **in the same
   worker segment regardless of position**, and to count a settle-before-chunk pair as its own
   reported category rather than as a violation.)

Neither is a fix, and neither is a diagnosis: (1) is a mechanism that fits the evidence and has never
been observed emptying a capture on this fixture, and (2) is a coverage hole in the new instrument.
Both belong with the follow-up that arms the silent `else` — which is now clearly the highest-value
item on this card, because it is the only one that can observe (1) directly.

**Follow-ups this observation implies, none of them a fix:**

- The `frameSeq` collision and the gaps are engine-side and observable **today** without any
  mutation. `worker_smoke.rs::every_frame_after_start_carries_a_monotonic_frame_seq` asserts
  *contiguity* and so cannot see a duplicate-or-gap pattern that stays inside `[1, max]`; a
  uniqueness assertion per worker segment would. That is a desktop-side test, and it is the cheapest
  next instrument on this card.
- Candidate (B) is still untested *for reachability*, not for sensitivity. Proving it needs a
  workload that makes the two writers contend, not a change to where the stamp is taken.
- `feed_capture`'s silent `let Some(drive) = drives.get_mut(session_id) else { return; };` remains
  the least-instrumented drop site in the engine, and this instrument cannot see it by construction.
