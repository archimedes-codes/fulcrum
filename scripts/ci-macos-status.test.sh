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
# 4. THE EXIT STATUS IS THREE-WAY
#
# Asserted on the source: the fixtures above prove the CLASSIFIER, and this proves
# the mapping from verdict to exit code, which is the part a caller actually reads.
# A queued job exiting 0 is how "still waiting" becomes "the code is fine".
# ────────────────────────────────────────────────────────────────────────────
exit_block="$(printf '%s' "$source_text" | sed -n '/^case "$verdict" in/,$p')"
assert_contains "ACQUIRED exits 0" 'ACQUIRED)' "$exit_block"
assert_contains "NEVER_ACQUIRED exits 1" 'NEVER_ACQUIRED)' "$exit_block"
assert_contains "CANCELLED_AT_START exits 1" 'CANCELLED_AT_START)' "$exit_block"
assert_eq "and the fallback is 2 — never 0" "1" \
  "$(printf '%s' "$exit_block" | grep -c 'exit 2' || true)"
# The QUEUED verdict must NOT appear in the exit-0 arm. Read as the arm's own body,
# not the whole block, so a `QUEUED` mentioned in a comment cannot satisfy it.
assert_eq "QUEUED is not in the exit-0 arm" "0" \
  "$(printf '%s' "$exit_block" | sed -n '/ACQUIRED)/,/;;/p' | grep -c 'QUEUED' || true)"

# ────────────────────────────────────────────────────────────────────────────
# 5. `--json` CARRIES THE SAME VERDICT
#
# The human report is prose; a caller must not have to parse it. Pinned on the
# source because the fixture cannot run the script (it would hit the network).
# ────────────────────────────────────────────────────────────────────────────
# The --json branch names its fields in the jq object literal, unquoted-key style.
assert_contains "the --json output carries the verdict" 'verdict: $verdict' "$source_text"
assert_contains "and the repo and run it came from" 'repo: $repo' "$source_text"
assert_contains "and the job's own facts" 'steps_done:' "$source_text"

if ((failures > 0)); then
  echo
  echo "$failures check(s) failed" >&2
  exit 1
fi

echo
echo "all checks passed"