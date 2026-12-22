#!/usr/bin/env python3
"""ci_gate.py: whether the `ci` workflow's run passed, as its `ci` job decides (docs/process/testing.md,
"CI"). On a pull request each Mac job runs on macOS 15 and on macOS 14, as GitHub's Mac runners
are often short (the owner, Dec 22): a Mac job passes when it passed on either, and none of its runs
failed; one given no runner (cancelled) doesn't count. Every other job passes only by passing.

    ci_gate.py            reads this run's jobs from GitHub ($GITHUB_REPOSITORY, $GITHUB_RUN_ID,
                          $GITHUB_RUN_ATTEMPT, gh with GH_TOKEN), prints each job's verdict, exits 1
                          if the run didn't pass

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
    """The job a run of it belongs to: a Mac job's runs on each version are one job."""
    m = re.match(r"^(.+?) \(macos-\d+\)$", name)
    if m:
        return f"{m.group(1)} (macos)"
    return name


def verdicts(jobs):
    """Each judged job's verdict, from `jobs` as (name, conclusion): {job: (passed, conclusions)}."""
    runs = {}
    for name, conclusion in jobs:
        if name in NOT_JUDGED:
            continue
        runs.setdefault(group(name), []).append(conclusion)
    out = {}
    for job, conclusions in runs.items():
        if job.endswith("(macos)"):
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
    judged = verdicts(this_runs_jobs())
    for job, (ok, conclusions) in sorted(judged.items()):
        print(f"{'passed' if ok else 'FAILED'}  {job}: {', '.join(str(c) for c in conclusions)}")
    return 0 if judged and all(ok for ok, _ in judged.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
