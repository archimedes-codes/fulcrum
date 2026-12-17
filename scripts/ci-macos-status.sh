#!/usr/bin/env bash
#
# WAS THE MACOS LEG EVER GIVEN A RUNNER? — the difference between "the code is
# broken" and "GitHub's arm64 pool had nothing to give".
#
#     usage: ci-macos-status.sh [repo-root] [--repo OWNER/NAME] [--run ID]
#                               [--job REGEX] [--wait SECONDS] [--json]
#
# WHY THIS EXISTS, IN ONE PARAGRAPH. A macOS leg that cannot acquire a hosted
# runner is cancelled after ~15 minutes with ZERO steps executed — and that looks
# IDENTICAL to a failed build in every summary a human reads. `gh run view` marks
# the job `cancelled`, the run goes red, and the only thing that distinguishes the
# two is a field the summary does not show: whether the job ever STARTED. Getting
# this wrong is expensive in both directions — a real regression gets waved off as
# "the pool again", and a pool stall gets investigated as a code defect. This
# script answers the question from the raw API instead of from a summary.
#
# ─────────────────────────────────────────────────────────────────────────────
# THE TRAP THIS SCRIPT EXISTS TO PROTECT YOU FROM, AND IT IS NOT THE ONE YOU THINK
# ─────────────────────────────────────────────────────────────────────────────
# `gh run view --json jobs` HAS NO RUNNER FIELD. Its job object carries exactly:
#
#     completedAt, conclusion, databaseId, name, startedAt, status, steps, url
#
# There is no `runnerName`. So `.runner_name` in a `gh run view --jq` expression is
# ALWAYS undefined, and any `// "NONE"` fallback prints NONE for a job that DID get
# a runner. That is not hypothetical — it produced three consecutive wrong
# "never acquired a runner" statements in the sibling `archimedes` repo during its
# v0.23.1 release, while the job was in fact running (measured there, not here):
#
#     gh run view RUN --json jobs  → status=in_progress runner_name=NONE started=null
#     gh api  .../actions/runs/RUN/jobs
#                                  → status=in_progress runner_name="GitHub Actions
#                                     1000004957" started=2026-12-17T11:02:54Z steps=24
#
# THE SAME JOB, TWO ANSWERS, AND THE SUMMARY IS THE WRONG ONE. This script therefore
# reads the RAW REST endpoint (`/actions/runs/<id>/jobs`), which does carry
# `runner_name`, `started_at` and the step list, and it never defaults a missing
# runner to a word that reads like an answer.
#
# ─────────────────────────────────────────────────────────────────────────────
# THE DISCRIMINATOR, AND WHY IT IS THREE SIGNALS AND NOT ONE
# ─────────────────────────────────────────────────────────────────────────────
# A job that never acquired has, from the raw API:
#
#   * `runner_name` EMPTY — no machine was ever assigned,
#   * `steps: []` — zero steps, because there was no runner to run them on,
#   * and no job log at all (the logs endpoint answers BlobNotFound), which is why
#     `gh run view --log-failed` is useless here.
#
# ⚠ `started_at` IS **NOT** PART OF THIS SIGNATURE, and the first version of this
# script got that wrong. It required `started_at` to be null, which meant the
# script returned UNKNOWN for every real cancellation it was written to catch.
# MEASURED across four cancelled macOS jobs in this repository
# (`runner=[]`, `steps=0`, and `started_at` SET in all four — e.g. runs
# 50021276670, 50008037552, 50007609599, 50007352455): GitHub stamps a start time
# when the job ENTERS the queue, not when a runner takes it. So the discriminator is
# the PAIR — empty runner AND empty steps — and `started_at` is reported for
# information only.
#
# A third shape exists and must not be confused with either: a SELF-HOSTED runner
# also leaves `runner_name` non-empty (`avrea-exe-…` in this repo's history), so a
# non-empty runner with zero steps is a job that STARTED and was cancelled, not one
# that never acquired.
#
# ─────────────────────────────────────────────────────────────────────────────
# WHAT IT DOES NOT DO
# ─────────────────────────────────────────────────────────────────────────────
# It does not re-run anything, does not cancel anything, and does not decide whether
# a release may proceed — that is a human call, and this script's whole point is to
# give the human the one fact that was missing. `--wait` polls and reports the
# moment a runner is ASSIGNED (or the job leaves the queue), because "did it ever
# get picked up" is a question about a transition, not a snapshot.
#
# Exit status: 0 = a runner was acquired (the leg's verdict is about the CODE),
# 1 = the leg was cancelled/failed WITHOUT ever acquiring (the verdict is about the
# POOL, and investigating the code is a misdirected hour), 2 = still queued or
# unknown (neither answer yet — do not read this as either).

set -euo pipefail

usage() {
  cat >&2 <<'USAGE'
usage: ci-macos-status.sh [repo-root] [--repo OWNER/NAME] [--run ID]
                          [--job REGEX] [--wait SECONDS] [--json]

  --repo OWNER/NAME   the repository to query (default: this checkout's origin)
  --run ID            a specific run; default is the LATEST run of the default
                      workflow whose head matches this checkout
  --job REGEX         which job to inspect (default: anything matching `macos`)
  --wait SECONDS      poll until the job leaves the queue or the budget runs out
  --json              machine-readable output instead of the human report
USAGE
}

fail() {
  printf 'error: %s\n' "$1" >&2
  exit 2
}

repo_root=""
repo_slug=""
run_id=""
job_regex="macos"
wait_seconds=0
want_json=no

while [[ $# -gt 0 ]]; do
  case "$1" in
    -h | --help)
      usage
      exit 0
      ;;
    --repo)
      repo_slug="${2:-}"
      [[ -n "$repo_slug" ]] || fail "--repo requires OWNER/NAME"
      shift 2
      ;;
    --run)
      run_id="${2:-}"
      [[ -n "$run_id" ]] || fail "--run requires a run id"
      shift 2
      ;;
    --job)
      job_regex="${2:-}"
      [[ -n "$job_regex" ]] || fail "--job requires a regex"
      shift 2
      ;;
    --wait)
      wait_seconds="${2:-}"
      [[ "$wait_seconds" =~ ^[0-9]+$ ]] || fail "--wait takes a whole number of seconds"
      shift 2
      ;;
    --json)
      want_json=yes
      shift
      ;;
    -*)
      usage
      fail "unknown argument: $1"
      ;;
    *)
      [[ -z "$repo_root" ]] || fail "more than one positional argument"
      repo_root="$1"
      shift
      ;;
  esac
done

if ! command -v gh >/dev/null 2>&1; then
  fail "gh is not on PATH — this script reads the raw Actions API through it"
fi

# The repository, resolved from the checkout when not given. `gh repo view` is used
# rather than parsing `git remote -v`, because a remote may be an SSH url, a
# https url, or a fork's — and every one of those is a different parse.
if [[ -z "$repo_slug" ]]; then
  repo_root="${repo_root:-.}"
  repo_slug="$(cd "$repo_root" && gh repo view --json nameWithOwner --jq .nameWithOwner 2>/dev/null)" ||
    fail "could not resolve this checkout's repository — pass --repo OWNER/NAME"
fi
[[ -n "$repo_slug" ]] || fail "no repository resolved — pass --repo OWNER/NAME"

# The run: given, or the most recent one whose head is this checkout's HEAD. The
# latter is the useful default and the former is the escape hatch, because "the last
# run" is NOT necessarily this commit's run — and a script that answers about the
# wrong commit is worse than one that answers about none.
head_sha=""
if [[ -z "$run_id" ]]; then
  head_sha="$(cd "${repo_root:-.}" && git rev-parse HEAD 2>/dev/null)" || head_sha=""
  run_id="$(gh run list --repo "$repo_slug" --limit 30 --json databaseId,headSha \
    --jq "[.[] | select(.headSha == \"$head_sha\")][0].databaseId // empty" 2>/dev/null)" || run_id=""
  if [[ -z "$run_id" ]]; then
    printf 'note: no workflow run found for HEAD %s — falling back to the latest run, and SAYING SO\n' \
      "${head_sha:-<unknown>}" >&2
    run_id="$(gh run list --repo "$repo_slug" --limit 1 --json databaseId --jq '.[0].databaseId')"
  fi
fi
[[ -n "$run_id" ]] || fail "no run to inspect — pass --run ID"

# ── the read ────────────────────────────────────────────────────────────────
#
# ONE call, and it is the raw endpoint rather than `gh run view`, for the reason in
# the header: `gh run view --json jobs` has no runner field, so a summary-based
# reading cannot answer this question at all.
read_jobs() {
  # ONE document, however many pages. `--paginate` emits one JSON ARRAY per page, so
  # the naive form produces several documents and everything downstream breaks in a
  # different way each time: `classify` emits one verdict PER PAGE (so a large run
  # yields e.g. `NO_MATCH\nACQUIRED`, which matches no exit branch and exits 2
  # despite having found the job), and `--json` prints several objects carrying that
  # combined verdict. Merging the pages' `jobs` arrays into one document is the fix —
  # `jq -s` slurps the stream and `add` concatenates the arrays.
  #
  # A run with FEWER jobs than one page is unaffected either way, which is why this
  # was invisible until a run grew past the page size.
  #
  # ⚠ A FAILED `gh` CALL IS NOT AN EMPTY JOB LIST, and conflating them is a silent
  # misdiagnosis. Under `set -euo pipefail` a `gh` failure (expired token, network,
  # bad run id) would abort the script with exit 1 — and **exit 1 is this tool's
  # "never acquired a runner" verdict**, so an auth problem would be reported to a
  # human as a pool problem and they would re-run the job forever. Capture the status
  # explicitly and route every failure to exit 2 ("no answer yet"), never to 1.
  local raw
  if ! raw="$(gh api "repos/$repo_slug/actions/runs/$run_id/jobs" --paginate 2>/dev/null)"; then
    fail "the Actions API call failed for run $run_id (bad id, expired login, or network) — this is NOT a verdict about a runner"
  fi
  printf '%s' "$raw" | jq -s '{ jobs: (map(.jobs // []) | add // []) }'
}

# The verdict, computed from the raw JSON. Every field is read defensively: a job
# still queued has `started_at: null` and no `runner_name`, and a script that
# assumed otherwise would report the transient state as the final one.
# WHY THE FIRST ARM TESTS THE JOB'S STATUS AND NOT ITS STEP COUNT: a job GitHub still
# considers RUNNING or QUEUED is never a CANCELLATION, whatever `$done` says — `$done`
# counts COMPLETED steps, and a live job's first step is by definition not complete.
# The earlier shape tested `$done > 0` first, so an `in_progress` job holding a runner
# fell through to the CANCELLED_AT_START arm and exited 1 for a job that was RUNNING
# (Greptile, P1).
#
# Two shapes worth knowing, both measured:
#
#   * The arms are FLAT, not nested. jq accepts a nested `if`, but nesting made bash's
#     parser and this harness's own filter extraction both fail on the enclosing quote.
#   * A comment cannot sit INSIDE the jq pipe chain — a `#` line between two `|`
#     continuations is not whitespace to jq and breaks the pipeline. That is why this
#     prose is above the function rather than beside the arm it explains.
classify() {
  local payload="$1"
  printf '%s' "$payload" | jq -r --arg re "$job_regex" '
    [ .jobs[] | select(.name | test($re)) ] as $m
    | if ($m | length) == 0 then
        "NO_MATCH"
      else
        ($m[0]) as $j
        | ($j.runner_name // "") as $runner
        | ($j.started_at // "") as $started
        | (($j.steps // []) | map(select(.completed_at != null)) | length) as $done
        | if ($runner != "" and ($j.status == "in_progress" or $j.status == "waiting")) then
            "ACQUIRED"
          elif $j.status == "waiting" then
            # A job AWAITING APPROVAL (a first-run gate on a fork, a required
            # reviewer, a protected-environment hold) has no runner yet and never
            # will until a human acts. It must NOT be read as NEVER_ACQUIRED: that
            # verdict tells a human the POOL failed and to re-run, and re-running
            # changes nothing because the job is waiting on a decision, not a
            # machine. (Greptile.)
            #
            # NO APOSTROPHES IN THIS BLOCK. The whole jq program is a single-quoted
            # shell string, so a bare apostrophe in a comment here TERMINATES the
            # string and bash parses the remainder as shell — measured as
            # `syntax error near unexpected token 'elif'`. Write "a first-run gate",
            # never "a fork" + apostrophe + "s".
            "AWAITING_APPROVAL"
          elif $j.status == "queued" then
            "QUEUED"
          elif $runner != "" and $done > 0 then
            # A runner was assigned AND work happened: whatever its conclusion, the
            # verdict is about the CODE.
            "ACQUIRED"
          elif $runner == "" and $done == 0 then
            # THE SIGNATURE: no runner ever assigned, and nothing ran. `started_at`
            # is deliberately NOT consulted — see the header, which records the
            # measurement that killed it.
            "NEVER_ACQUIRED"
          elif $runner != "" and $done == 0 then
            # A runner WAS assigned but nothing completed: cancelled at start-up, or
            # killed before the first step. Neither the pool nor the code — report it
            # rather than guessing.
            "CANCELLED_AT_START"
          else
            "UNKNOWN"
          end
      end'
}

# The one-line human facts, so the report never has to be re-derived by a reader.
report() {
  local payload="$1" verdict="$2"
  printf '%s' "$payload" | jq -r --arg re "$job_regex" --arg v "$verdict" '
    [ .jobs[] | select(.name | test($re)) ][0] as $j
    | "  job:        \($j.name // "?")",
      "  verdict:    \($v)",
      "  status:     \($j.status // "?")/\($j.conclusion // "-")",
      "  runner:     \($j.runner_name // "(none)")",
      "  started_at: \($j.started_at // "(never)")",
      "  steps done: \((($j.steps // []) | map(select(.completed_at != null)) | length)) of \(($j.steps // []) | length)"'
}

# GitHub's own explanation, when it gives one. These are check-run ANNOTATIONS on
# the job, and they are the only place the capacity notice appears — the job record
# itself says nothing about why it was cancelled.
annotations() {
  local job_id="$1"
  gh api "repos/$repo_slug/check-runs/$job_id/annotations" --jq '.[].message' 2>/dev/null || true
}

deadline=$(( $(date +%s) + wait_seconds ))
while :; do
  payload="$(read_jobs)"
  [[ -n "$payload" ]] || fail "the Actions API returned nothing for run $run_id"

  verdict="$(classify "$payload")"
  case "$verdict" in
    ACQUIRED | NEVER_ACQUIRED | CANCELLED_AT_START | AWAITING_APPROVAL | UNKNOWN)
      # CANCELLED_AT_START MUST be here. It is a TERMINAL verdict — the job finished —
      # and it was missing from this list, so `--wait` kept polling a completed job
      # until the whole budget expired (Greptile). A finished job has nothing left to
      # wait for; only QUEUED and NO_MATCH are worth polling.
      break
      ;;
  esac

  # QUEUED (or NO_MATCH): poll, but only while the budget lasts. A queue that never
  # resolves must end as "unknown", never as an answer.
  if (( $(date +%s) >= deadline )); then
    break
  fi
  (( wait_seconds > 0 )) || break
  sleep 15
done

job_id="$(printf '%s' "$payload" | jq -r --arg re "$job_regex" \
  '[ .jobs[] | select(.name | test($re)) ][0].id // empty')"

if [[ "$want_json" == yes ]]; then
  printf '%s' "$payload" | jq --arg re "$job_regex" --arg verdict "$verdict" --arg run "$run_id" \
    --arg repo "$repo_slug" '
    { repo: $repo, run: ($run | tonumber), verdict: $verdict,
      job: ([ .jobs[] | select(.name | test($re)) ][0]
            | if . == null then null
              else { name, status, conclusion, runner_name, started_at,
                     steps_done: ((.steps // []) | map(select(.completed_at != null)) | length),
                     steps_total: ((.steps // []) | length) }
              end ) }'
else
  printf 'run %s in %s\n' "$run_id" "$repo_slug"
  report "$payload" "$verdict"
  if [[ -n "$job_id" ]]; then
    notes="$(annotations "$job_id")"
    if [[ -n "$notes" ]]; then
      printf '  annotations:\n'
      printf '%s\n' "$notes" | sed 's/^/    /'
    fi
  fi
fi

# ── the exit status ─────────────────────────────────────────────────────────
#
# Deliberately three-way. A queued job is NOT a pass and NOT a failure: exiting 0
# would let a caller treat "still waiting" as "the code is fine", and exiting 1
# would send a human to investigate a build that never ran.
case "$verdict" in
  ACQUIRED)
    [[ "$want_json" == yes ]] || printf '\nA runner WAS acquired — this leg verdict is about the CODE.\n'
    exit 0
    ;;
  NEVER_ACQUIRED)
    [[ "$want_json" == yes ]] || printf '\nThe leg was cancelled WITHOUT ever acquiring a runner — this is the\npool, not the code. Do not investigate the build; re-run the job.\n'
    exit 1
    ;;
  AWAITING_APPROVAL)
    [[ "$want_json" == yes ]] || printf '\nA runner was never assigned because the job is WAITING ON A DECISION, not on a\n'
    [[ "$want_json" == yes ]] || printf 'machine — approve the workflow run (or its environment), then it proceeds.\n'
    [[ "$want_json" == yes ]] || printf 'Re-running does NOT help: nothing is queued for a runner yet.\n'
    exit 2
    ;;
  CANCELLED_AT_START)
    [[ "$want_json" == yes ]] || printf '\nA runner WAS assigned but no step completed — cancelled at start-up.\nNeither the pool nor the code: read the annotations above.\n'
    exit 1
    ;;
  *)
    [[ "$want_json" == yes ]] || printf '\nStill queued, or the job did not match %s — NEITHER answer yet.\n' "$job_regex"
    exit 2
    ;;
esac