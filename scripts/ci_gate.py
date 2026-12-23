#!/usr/bin/env python3
"""ci_gate.py: whether the `ci` workflow's run passed, as its `ci` job decides (docs/process/testing.md,
"CI"). HudKata supports the newest macOS on Apple silicon and on Intel (R1.1), so each Mac job runs
on both (`macos-26`, `macos-26-intel`). On master both must pass. On a pull request, as GitHub's Mac
runners are often short, a Mac job passes when it passed on either and failed on neither: one given
no runner (cancelled) doesn't count (the owner, Dec 22). Every other job passes only by passing.

    ci_gate.py            reads this run's jobs from GitHub ($GITHUB_REPOSITORY, $GITHUB_RUN_ID,
                          $GITHUB_RUN_ATTEMPT, $GITHUB_EVENT_NAME, gh with GH_TOKEN), prints each
                          job's verdict, exits 1 if the run didn't pass

Standard library only."""

import json
import os
import re
import subprocess
import sys

# The jobs that decide nothing: this one, and what runs after it.
NOT_JUDGED = {"ci", "dev"}
PASSED = "success"
NOT_RUN = {"cancelled", "skipped"}


def group(name):
    """The job a run of it belongs to: a Mac job's runs on each Mac are one job."""
    m = re.match(r"^(.+?) \(macos-[\w-]+\)$", name)
    if m:
        return f"{m.group(1)} (macos)"
    return name


def verdicts(jobs, either):
    """Each judged job's verdict, from `jobs` as (name, conclusion): {job: (passed, conclusions)}.
    With `either` (a pull request), a Mac job passes on either Mac."""
    runs = {}
    for name, conclusion in jobs:
        if name in NOT_JUDGED:
            continue
        runs.setdefault(group(name), []).append(conclusion)
    out = {}
    for job, conclusions in runs.items():
        if either and job.endswith("(macos)"):
            ok = PASSED in conclusions and all(c == PASSED or c in NOT_RUN for c in conclusions)
        else:
            ok = all(c == PASSED for c in conclusions)
        out[job] = (ok, conclusions)
    return out


def this_runs_jobs():
    repo = os.environ["GITHUB_REPOSITORY"]
    run = os.environ["GITHUB_RUN_ID"]
    attempt = os.environ.get("GITHUB_RUN_ATTEMPT", "1")
    out = subprocess.run(
        ["gh", "api", "--paginate", f"repos/{repo}/actions/runs/{run}/attempts/{attempt}/jobs",
         "--jq", ".jobs[] | [.name, .conclusion]"],
        capture_output=True, text=True, check=True, timeout=60,
    ).stdout
    return [tuple(json.loads(line)) for line in out.splitlines() if line.strip()]


def main():
    either = os.environ.get("GITHUB_EVENT_NAME") == "pull_request"
    judged = verdicts(this_runs_jobs(), either)
    print("a pull request: a Mac job passes on either Mac" if either else "every Mac must pass")
    for job, (ok, conclusions) in sorted(judged.items()):
        print(f"{'passed' if ok else 'FAILED'}  {job}: {', '.join(str(c) for c in conclusions)}")
    return 0 if judged and all(ok for ok, _ in judged.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
