#!/usr/bin/env bash
#
# Reads one run attempt's jobs, as `gh api
# repos/OWNER/REPO/actions/runs/ID/attempts/N/jobs` prints them, on stdin and
# prints the jobs that did not succeed, each as `runner` or `test`:
#
#   {"retry": true, "jobs": [{"name": "...", "kind": "runner"}, ...]}
#
# A `runner` failure is a job no runner ever took: GitHub's macOS arm64 runners
# are scarce enough that a job often ends, failed or cancelled, without a
# runner name and without having run a single step. Every other failed or
# cancelled job is a `test` failure. `retry` is true when every failure is a
# `runner` one, since only then does running the same commit again help.
#
# `CI result` is left out: it only folds the other jobs' results, so it fails
# whenever any of them does.
#
# Called by nightly-triage.yml. Needs jq. Runnable locally:
# `gh api .../attempts/1/jobs | .github/workflows/classify_failed_jobs.sh`.

set -o errexit -o nounset -o pipefail

jq --compact-output '
  [ .jobs[]
    | select(.conclusion == "failure" or .conclusion == "cancelled")
    | select(.name | endswith("CI result") | not)
    | { name,
        kind: (if (.runner_name // "") == "" and (.steps // []) == []
               then "runner" else "test" end) } ]
  | {retry: (length > 0 and all(.kind == "runner")), jobs: .}
'
