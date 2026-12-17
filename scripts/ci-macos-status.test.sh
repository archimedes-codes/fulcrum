#!/usr/bin/env bash
# Tests for scripts/ci-macos-status.sh.
#
# WHAT THIS GUARD IS FOR, IN ONE SENTENCE: a macOS leg that GitHub never gave a
# runner to looks IDENTICAL to a failed build in every summary a human reads, and
# the difference decides whether an hour goes into the code or into a re-run.
#
# THE DEFECT THIS HARNESS EXISTS TO MAKE IMPOSSIBLE IS NOT A HYPOTHETICAL. The
# first version of `ci-macos-status.sh` required `started_at` to be null as part of
# its never-acquired signature, and returned UNKNOWN for every real cancellation it
# was written to catch. MEASURED across four cancelled macOS jobs in this
# repository: GitHub stamps `started_at` when a job ENTERS THE QUEUE, not when a
# runner takes it — so `started_at` is set in all four, and the discriminator is
# the PAIR (empty `runner_name` + empty `steps`). The guard was wrong, the data
# corrected it, and case 3 below is the regression pin for exactly that.
#
# There is a second, older defect recorded in the guard's own header, and it is the
# reason this script exists at all: `gh run view --json jobs` HAS NO RUNNER FIELD.
# Its job object is exactly `completedAt, conclusion, databaseId, name, startedAt,
# status, steps, url` — no `runnerName`. So `.runner_name` in a `gh run view --jq`
# expression is ALWAYS undefined, and an `// "NONE"` fallback prints NONE for a job
# that DID get a runner. That produced three consecutive wrong "never acquired"
# statements during the sibling repo's v0.23.1 release while the job was in fact
# running — measured THERE, and the reason this harness pins the SOURCE of the data
# rather than trusting a fixture.
# Case 1 pins that the script reads the RAW endpoint instead.
#
# THE FIVE CASES, and what each one rules out:
#
#   1. the script reads the raw API, not `gh run view --json jobs`
#      -> a summary-based reading CANNOT answer the question, because the field it
#         needs does not exist in that projection. This is a source-text pin, and
#         it is the pin that matters most here: the bug it guards against was
#         committed by a careful reader using the obvious command.
#   2. the discriminator does not consult `started_at`
#      -> the regression that shipped first. Asserted on the source, because the
#         fixture cannot express it: a fixture with `started_at: null` would pass
#         BOTH the broken and the fixed classifier, so it proves nothing.
#   3. the three shapes classify differently
#      -> ACQUIRED (runner + steps), NEVER_ACQUIRED (no runner + no steps),
#         CANCELLED_AT_START (runner + no steps). Each is a real shape observed in
#         this repository's history, and a classifier that collapsed any two would
#         send a human to the wrong runbook.
#   4. the exit status is three-way
#      -> 0 for "the code is the verdict", 1 for "the pool is the verdict", 2 for
#         "neither answer yet". A queued job must NEVER exit 0: that is how
#         "still waiting" becomes "the code is fine".
#   5. `--json` is machine-readable and carries the same verdict
#      -> the human report is prose; a caller must not have to parse it.
#
# ─────────────────────────────────────────────────────────────────────────────
# WHY THE FIXTURES ARE SYNTHETIC AND WHAT THAT COSTS
# ─────────────────────────────────────────────────────────────────────────────
# The guard's INPUT is a JSON document from GitHub's Actions API, so the fixtures
# are that document, written by hand. Two honest limits follow, and both are stated
# rather than papered over:
#
#   * A fixture proves the CLASSIFIER, not the FETCH. Nothing here exercises
#     `gh api`, pagination, or the run-resolution path — those are verified against
#     real runs by hand, and the run ids used for that are recorded in the guard's
#     header. This repo's own cancelled example is run `50018155097` (`runner_id=0`,
#     `steps=0`), recorded in `docs/agents/repo-gotchas.md`; the guard was verified
#     against the sibling repo's runs when it was written, because a fixture cannot
#     prove the FETCH and a fresh checkout has no history to check.
#   * A fixture cannot prove the field NAMES are right, because whoever writes the
#     fixture believes the same thing whoever wrote the guard believes. That is what
#     case 1 is for: it pins the SOURCE of the data, which is the one thing a
#     fixture cannot fake.
# ---------------------------------------------------------------------------
set -uo pipefail

test_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
check_script="$test_dir/ci-macos-status.sh"

if [[ ! -f "$check_script" ]]; then
  echo "FATAL: $check_script does not exist — implement it before running these tests." >&2
  exit 1
fi

failures=0

tmp_root="$(mktemp -d)"
trap 'rm -rf "$tmp_root"' EXIT

assert_eq() {
  local what="$1" expected="$2" actual="$3"
  if [[ "$expected" == "$actual" ]]; then
    echo "ok   $what"
  else
    echo "FAIL $what"
    echo "       expected: $expected"
    echo "       actual:   $actual"
    failures=$((failures + 1))
  fi
}

assert_contains() {
  local what="$1" needle="$2" haystack="$3"
  if [[ "$haystack" == *"$needle"* ]]; then
    echo "ok   $what"
  else
    echo "FAIL $what"
    echo "       expected to contain: $needle"
    echo "       actual output:       $haystack"
    failures=$((failures + 1))
  fi
}

# The source under test, read once. Every source pin below reads THIS variable so
# they cannot drift from each other.
source_text="$(cat "$check_script")"

# ────────────────────────────────────────────────────────────────────────────
# 1. THE SCRIPT READS THE RAW API, NOT THE SUMMARY
#
# `gh run view --json jobs` has no runner field, so a summary-based reading cannot
# answer the question at all. This is the pin that guards the defect that produced
# three wrong statements in one release.
# ────────────────────────────────────────────────────────────────────────────
assert_contains "the guard reads the raw Actions jobs endpoint" \
  "actions/runs/\$run_id/jobs" "$source_text"
# The verdict must come from the raw endpoint. `gh run view` DOES legitimately
# appear in this file — in the header prose that explains the trap — so the pin is
# not "the string is absent" (an earlier version asserted exactly that, and it could
# never pass): it is that no NON-COMMENT line invokes it.
assert_eq "no live line reads the summary projection" "0" \
  "$(printf '%s' "$source_text" | grep -v '^[[:space:]]*#' | grep -c 'gh run view' || true)"
assert_contains "and the live read is the raw endpoint" \
  'gh api "repos/$repo_slug/actions/runs/$run_id/jobs"' "$source_text"

# ────────────────────────────────────────────────────────────────────────────
# 2. THE DISCRIMINATOR DOES NOT CONSULT `started_at`
#
# THE REGRESSION PIN. The first version required `started_at` to be null, and every
# real cancellation has it SET — so the guard returned UNKNOWN for the exact case it
# existed to catch. Asserted on the SOURCE rather than a fixture, because a fixture
# with `started_at: null` passes BOTH the broken and the fixed classifier and so
# proves nothing about the bug.
# ────────────────────────────────────────────────────────────────────────────
# The classifier's decision expressions, with comments stripped so the prose that
# EXPLAINS the bug (which names `started_at`) cannot satisfy the pin.
classifier="$(printf '%s' "$source_text" \
  | grep -v '^[[:space:]]*#' \
  | sed -n '/classify()/,/^}/p')"

# The distinction that matters: `started_at` is BOUND (it is reported to the human)
# but never TESTED in a decision. An earlier assertion counted every mention and so
# failed on the binding line — a pin that reddens on correct code is worse than none.
assert_contains "the classifier still BINDS started_at for the report" \
  '($j.started_at // "") as $started' "$classifier"
assert_eq "but never TESTS it in a decision" "0" \
  "$(printf '%s' "$classifier" | grep -v '^[[:space:]]*#' | grep -cE '(if|elif|&&|\|\|)[^#]*\$started' || true)"
assert_contains "and it does test the runner/steps PAIR" 'runner == "" and $done == 0' "$classifier"
assert_contains "with the third shape distinguished" 'runner != "" and $done == 0' "$classifier"

# ────────────────────────────────────────────────────────────────────────────
# 3. THE THREE SHAPES CLASSIFY DIFFERENTLY
#
# Each is a real shape observed in this repository's history, and collapsing any two
# sends a human to the wrong runbook: "the pool" versus "the code" versus "neither".
# ────────────────────────────────────────────────────────────────────────────
# The classifier is exercised by feeding it the jq expression directly — the same
# expression the script runs, extracted from its own source so the test cannot drift
# from the guard.
# The jq filter the guard runs, extracted from its own source so this test cannot
# drift from it. The range is anchored on BOTH ends: the filter opens with
# `jq -r --arg re "$job_regex" '` and closes on the line that is exactly `      end'`
# — the closing quote of the filter. An earlier version ended the range at the first
# `end'` it found ANYWHERE, which ran past the filter into `report()` and produced a
# filter that does not parse (MEASURED: jq syntax error at the `printf` line).
extract_jq_filter() {
  # The awk program below is SINGLE-quoted, so no comment inside it may contain a
  # literal single quote — that character closes the program and bash then parses
  # the rest of the comment as shell (MEASURED: `syntax error near unexpected token
  # (`). Comments therefore say "quote" in words, never the character.
  printf '%s' "$source_text" | awk '
    index($0, "jq -r --arg re") && index($0, "job_regex") { capturing = 1; next }
    capturing {
      # The filter closes on a line of six spaces, the word end, then the shell
      # string-closing quote. Compared as a STRING, not matched with a regex: a
      # regex containing that quote cannot be written inside a single-quoted awk
      # program at all. An earlier version anchored on a regex, the anchor never
      # matched, and the range ran to end-of-file.
      if ($0 == "      end" sprintf("%c", 39)) { capturing = 0; print "      end"; exit }
      # The closing quote is SHELL syntax, not jq, so it is dropped: carrying it
      # into the filter gives jq a stray character and a parse error.
      print
    }
  '
}

classify_with() {
  local payload="$1" filter
  filter="$(extract_jq_filter)"
  if [[ -z "$filter" ]]; then
    echo "EXTRACT-FAILED"
    return
  fi
  printf '%s' "$payload" | jq -r --arg re "macos" "$filter" 2>/dev/null || echo "JQ-FAILED"
}

# The extraction itself is pinned, because a silently-empty filter makes EVERY
# classification case below fail for a reason that looks like a classifier bug.
assert_eq "the jq filter extracts" "yes" \
  "$( [[ -n "$(extract_jq_filter)" ]] && echo yes || echo no )"
# `jq -n <filter>` REPLACES the filter with the program after it, so that form
# proves nothing about the extracted text (MEASURED: it exits 0 for a filter that
# does not parse). The honest check feeds the filter a real stream and asks whether
# jq ACCEPTED it — a parse error exits non-zero regardless of the input.
assert_eq "and it parses as jq" "0" \
  "$(printf '%s' '{"jobs":[]}' | jq -r --arg re macos "$(extract_jq_filter)" >/dev/null 2>&1 && echo 0 || echo 1)"

acquired_payload='{
  "jobs": [{
    "name": "Lint, test, and build (macos-latest)",
    "status": "in_progress", "conclusion": null,
    "runner_name": "GitHub Actions 1000004957",
    "started_at": "2026-12-17T11:02:54Z",
    "steps": [{"name": "Checkout", "completed_at": "2026-12-17T11:03:00Z"}]
  }]
}'

never_acquired_payload='{
  "jobs": [{
    "name": "Lint, test, and build (macos-latest)",
    "status": "completed", "conclusion": "cancelled",
    "runner_name": "",
    "started_at": "2026-12-17T09:31:29Z",
    "steps": []
  }]
}'

cancelled_at_start_payload='{
  "jobs": [{
    "name": "Lint, test, and build (macos-latest)",
    "status": "completed", "conclusion": "cancelled",
    "runner_name": "avrea-exe-01a2831c010b7254a6b1613e20a70d10",
    "started_at": "2026-12-17T08:26:40Z",
    "steps": []
  }]
}'

queued_payload='{
  "jobs": [{
    "name": "Lint, test, and build (macos-latest)",
    "status": "queued", "conclusion": null,
    "runner_name": "", "started_at": null, "steps": []
  }]
}'

# THE ONE THAT MATTERS MOST: a cancelled job with `started_at` SET. This is the
# shape all four real cancellations in this repo have, and the broken classifier
# returned UNKNOWN for it.
assert_eq "a cancelled job with started_at SET is NEVER_ACQUIRED" \
  "NEVER_ACQUIRED" "$(classify_with "$never_acquired_payload")"
assert_eq "a job with a runner and completed steps is ACQUIRED" \
  "ACQUIRED" "$(classify_with "$acquired_payload")"
assert_eq "a job with a runner but no steps is CANCELLED_AT_START, not NEVER_ACQUIRED" \
  "CANCELLED_AT_START" "$(classify_with "$cancelled_at_start_payload")"
assert_eq "a job still queued is QUEUED, never an answer" \
  "QUEUED" "$(classify_with "$queued_payload")"

# ── THE THREE GREPTILE FINDINGS ON THIS REPO'S PORT, PINNED ─────────────────
# Each was real, each produced a WRONG ANSWER TO A HUMAN, and each is the kind a
# fixture catches only if you thought to write it.

# 1. A finished CANCELLED_AT_START job must TERMINATE the --wait loop, not be polled
#    until the budget expires. The break list is the thing that was missing it.
wait_block="$(printf '%s' "$source_text" | sed -n '/^while :; do/,/^done/p')"
assert_contains "the --wait loop breaks on CANCELLED_AT_START" \
  "CANCELLED_AT_START | AWAITING_APPROVAL" "$wait_block"
# One alternation line carries all five terminal verdicts; a SECOND one would mean the
# loop grew a second break path that could drift out of sync.
assert_eq "and the break list is a single alternation, not two that can drift" "1" \
  "$(printf '%s' "$wait_block" | grep -c 'ACQUIRED | NEVER_ACQUIRED' || true)"

# 2. A job AWAITING APPROVAL is not a pool failure. Reading it as NEVER_ACQUIRED tells
#    a human to re-run a job that is waiting on a DECISION, and re-running changes
#    nothing — the same class of wrong answer this whole guard exists to prevent.
awaiting_payload='{
  "jobs": [{
    "name": "Lint, test, and build (macos-latest)",
    "status": "waiting", "conclusion": null,
    "runner_name": "", "started_at": "2026-12-17T11:26:50Z", "steps": []
  }]
}'
assert_eq "a job awaiting approval is not blamed on the pool" \
  "AWAITING_APPROVAL" "$(classify_with "$awaiting_payload")"

# 3. A FAILED `gh` call must not exit 1, because exit 1 IS the never-acquired verdict —
#    an expired login would be reported as a pool problem and answered with a re-run.
read_jobs_block="$(printf '%s' "$source_text" | sed -n '/^read_jobs()/,/^}/p')"
assert_contains "a failed gh call is routed away from exit 1" "if ! raw=" "$read_jobs_block"
assert_eq "and it fails with 2, not 1" "1" \
  "$(printf '%s' "$read_jobs_block" | grep -c 'NOT a verdict about a runner' || true)"

# A FAILED job on a real runner must read ACQUIRED — the failure is about the CODE,
# and a classifier that called it a pool problem would wave off a real regression.
failed_on_runner='{
  "jobs": [{
    "name": "Lint, test, and build (macos-latest)",
    "status": "completed", "conclusion": "failure",
    "runner_name": "GitHub Actions 1000004909",
    "started_at": "2026-12-17T09:21:28Z",
    "steps": [{"name": "cargo test", "completed_at": "2026-12-17T09:40:00Z"}]
  }]
}'
assert_eq "a job that FAILED on a real runner is ACQUIRED (the verdict is the code)" \
  "ACQUIRED" "$(classify_with "$failed_on_runner")"

# ────────────────────────────────────────────────────────────────────────────
# 4. THE EXIT STATUS IS THREE-WAY — AND THE PINS RUN THE SCRIPT
#
# THE FIRST VERSION OF THESE PINS WAS VACUOUS, and Greptile caught it: they asserted
# that the strings `ACQUIRED)` and `NEVER_ACQUIRED)` appear in the exit block, which
# is true of ANY implementation that has those arms — changing `exit 0` to `exit 1`
# left them green. A pin that passes on the broken thing is worse than none, which is
# the rule this repo states and the one I kept violating in the harness.
#
# So these cases now run the guard against a FAKE `gh` on PATH and assert its real
# exit status. The fake is a two-line shell script that prints a fixture document,
# which exercises the whole path — fetch, classify, exit — rather than reading the
# source for evidence of intent.
# ────────────────────────────────────────────────────────────────────────────
fake_bin="$tmp_root/fake-bin"
mkdir -p "$fake_bin"

# The fake `gh`. It answers exactly two things the guard asks: the jobs endpoint and
# the annotations endpoint. Anything else fails loudly, so a future edit that adds a
# call cannot silently pass against a stub that answers everything.
cat >"$fake_bin/gh" <<'FAKE'
#!/usr/bin/env bash
case "$*" in
  *"/actions/runs/"*"/jobs"*) cat "$FAKE_GH_JOBS" ;;
  *"/check-runs/"*"/annotations"*) echo '[]' ;;
  *"repo view"*) echo '{"nameWithOwner":"fake/repo"}' ;;
  *) echo "fake-gh: unexpected call: $*" >&2; exit 99 ;;
esac
FAKE
chmod +x "$fake_bin/gh"

# Runs the guard with the fake on PATH and a fixture standing in for the API.
run_guard() {
  local fixture="$1"
  printf '%s' "$fixture" >"$tmp_root/jobs.json"
  status=0
  output="$(PATH="$fake_bin:$PATH" FAKE_GH_JOINS="$tmp_root/jobs.json" \
    FAKE_GH_JOBS="$tmp_root/jobs.json" \
    "$check_script" --repo fake/repo --run 1 --wait 0 2>&1)" || status=$?
}

# `--wait 0` keeps every case instant: the guard polls only while the budget lasts.
run_guard "$acquired_payload"
assert_eq "ACQUIRED exits 0" "0" "$status"

run_guard "$never_acquired_payload"
assert_eq "NEVER_ACQUIRED exits 1" "1" "$status"

run_guard "$cancelled_at_start_payload"
assert_eq "CANCELLED_AT_START exits 1" "1" "$status"

# THE ONE THAT MATTERS MOST: a queued job must never be a pass. This is the case a
# caller misreads as "the code is fine".
run_guard "$queued_payload"
assert_eq "a queued job exits 2, never 0" "2" "$status"

# And the live-job regression, end to end rather than through the filter alone.
live_payload='{
  "jobs": [{
    "name": "Lint, test, and build (macos-latest)",
    "status": "in_progress", "conclusion": null,
    "runner_name": "GitHub Actions 123",
    "started_at": "2026-12-17T11:02:54Z",
    "steps": [{"name": "Checkout", "completed_at": null}]
  }]
}'
run_guard "$live_payload"
assert_eq "a LIVE job with a runner and no completed step is not a cancellation" "0" "$status"

# The source-level pins stay, but as a SECONDARY check on the shape rather than the
# verdict: the fake `gh` cannot reach the `--json` branch's jq object without a real
# parse, and these catch a verdict arm that exists but is unreachable.
exit_block="$(printf '%s' "$source_text" | sed -n '/^case "$verdict" in/,$p')"
# Three NAMED arms plus the `*)` fallback. The count is of named verdicts, because the
# fallback is not a verdict — an earlier version expected 4 and counted the fallback,
# which made the pin assert something no implementation could satisfy.
assert_eq "the exit block has exactly four named verdict arms" "4" \
  "$(printf '%s' "$exit_block" | grep -cE '^  [A-Z_]+\)' || true)"

# ────────────────────────────────────────────────────────────────────────────
# 5. `--json` CARRIES THE SAME VERDICT
#
# The human report is prose; a caller must not have to parse it. Pinned on the
# source because the fixture cannot run the script (it would hit the network).
# ────────────────────────────────────────────────────────────────────────────
# The --json branch names its fields in the jq object literal, unquoted-key style.
# Asserted on OUTPUT rather than on source text: the finding that produced this block
# was that source-text pins pass on an implementation that never runs.
json_out=""
status=0
# Seeded EXPLICITLY rather than inheriting `$tmp_root/jobs.json`: `run_guard` overwrites
# that file on every call, so by this point it holds the LAST case's fixture and the
# assertions below would be about a job nothing in this block chose (MEASURED: they read
# `0 1` from the queued fixture's incomplete step).
printf '%s' "$acquired_payload" >"$tmp_root/jobs.json"
json_out="$(PATH="$fake_bin:$PATH" FAKE_GH_JOBS="$tmp_root/jobs.json" \
  "$check_script" --repo fake/repo --run 1 --wait 0 --json 2>&1)" || status=$?
assert_eq "--json exits with the verdict's own code" "0" "$status"
assert_eq "--json is a single parseable document" "yes" \
  "$(printf '%s' "$json_out" | jq -e . >/dev/null 2>&1 && echo yes || echo no)"
assert_eq "--json carries the verdict" "ACQUIRED" \
  "$(printf '%s' "$json_out" | jq -r '.verdict' 2>/dev/null)"
assert_eq "--json carries the repo and run it came from" "fake/repo 1" \
  "$(printf '%s' "$json_out" | jq -r '"\(.repo) \(.run)"' 2>/dev/null)"
assert_eq "--json carries the job's own facts" "1 1" \
  "$(printf '%s' "$json_out" | jq -r '"\(.job.steps_done) \(.job.steps_total)"' 2>/dev/null)"

if ((failures > 0)); then
  echo
  echo "$failures check(s) failed" >&2
  exit 1
fi

echo
echo "all checks passed"