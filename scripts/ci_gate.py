#!/usr/bin/env python3
"""ci_gate.py: whether the `ci` workflow's run passed, as its `ci` job decides (docs/process/testing.md,
"CI"). HudKata supports the newest macOS on Apple silicon and on Intel (R1.1), so each Mac job runs
on both (`macos-26`, `macos-26-intel`). On master both must pass. On a pull request, as GitHub's Mac
runners are often short, a Mac job passes when it passed on either and failed on neither: one given
no runner (cancelled) doesn't count (the owner, Dec 22). But while the owner's Mac takes the Apple
silicon jobs (the repository's variable HUDKATA_MAC_RUNNER is `self-hosted` and this run's went
there; DEVELOP.md, "A Mac of your own as CI's Mac runner"), a pull request that changes Mac code
(`MAC_CODE`) waits for Apple silicon: its runs (`unit (macos-26)`, `macos (macos-26)`) must pass,
the Intel ones passing or given no runner. Every other job passes only by passing.

    ci_gate.py            reads this run's jobs from GitHub ($GITHUB_REPOSITORY, $GITHUB_RUN_ID,
                          $GITHUB_RUN_ATTEMPT, $GITHUB_EVENT_NAME, gh with GH_TOKEN), prints each
                          job's verdict, exits 1 if the run didn't pass; on a pull request also
                          $HUDKATA_MAC_RUNNER (the switch, as the `ci` job reads it), $MAC_RUNNER
                          (the `tested` job's `mac`: where this run's Apple silicon jobs went, as
                          JSON) and $MAC_CODE (`tested`'s `mac_code`: true, false, or empty when
                          not known)
    ci_gate.py mac-code   reads file names, one a line, and prints `true` if any is Mac code, else
                          `false` (the `tested` job, on the pull request's changed files)

Standard library only."""

import fnmatch
import json
import os
import re
import subprocess
import sys

# The jobs that decide nothing: this one, and what runs after it.
NOT_JUDGED = {"ci", "dev"}
PASSED = "success"
NOT_RUN = {"cancelled", "skipped"}
# The Apple silicon Mac's runner label in a job's name: `macos (macos-26)`.
APPLE_SILICON = "macos-26"
# Mac code: what only the Mac jobs build or run (`*` crosses folders). The macOS driver; the app's
# macOS-only sources, gated `#[cfg(target_os = "macos")]` as whole files (`mod mac;`), and its
# end-to-end tests on the Mac; the .dmg's packaging; and the owner's Mac runner.
MAC_CODE = (
    "crates/macos/*",
    "crates/app/src/mac*.rs",
    "crates/app/src/mac/*",
    "crates/app/tests/huds.rs",
    "crates/app/tests/one_at_a_time.rs",
    "packaging/package.sh",
    "packaging/Info.plist",
    "packaging/dmg_art.py",
    "packaging/dmg_settings.py",
    "packaging/fix-mac-wont-open.txt",
    "scripts/mac-runner.sh",
)


def group(name):
    """The job a run of it belongs to: a Mac job's runs on each Mac are one job."""
    m = re.match(r"^(.+?) \(macos-[\w-]+\)$", name)
    if m:
        return f"{m.group(1)} (macos)"
    return name


def is_mac_code(path):
    """Whether the file at `path`, from the repository's top folder, is Mac code."""
    return any(fnmatch.fnmatchcase(path, p) for p in MAC_CODE)


def apple_silicon_required(switch, runner, mac_code):
    """On a pull request, whether its Mac jobs must pass on Apple silicon: when the switch
    (HUDKATA_MAC_RUNNER) is `self-hosted`, this run's Apple silicon jobs went to the owner's Mac
    (`runner`, the `tested` job's `mac`), and it changes Mac code (`mac_code`: "true", "false", or
    anything else when not known, which counts as Mac code)."""
    try:
        ours = "self-hosted" in json.loads(runner or '""')
    except ValueError:
        ours = False
    return switch == "self-hosted" and ours and mac_code != "false"


def verdicts(jobs, either, apple_silicon=False):
    """Each judged job's verdict, from `jobs` as (name, conclusion): {job: (passed, conclusions)}.
    With `either` (a pull request), a Mac job passes on either Mac, or, with `apple_silicon`, when
    its Apple silicon run passed; a failure on either Mac fails it."""
    runs = {}
    for name, conclusion in jobs:
        if name in NOT_JUDGED:
            continue
        runs.setdefault(group(name), []).append((name, conclusion))
    out = {}
    for job, named in runs.items():
        conclusions = [c for _, c in named]
        if either and job.endswith("(macos)"):
            if apple_silicon:
                arm = [c for n, c in named if n.endswith(f"({APPLE_SILICON})")]
                passed = bool(arm) and all(c == PASSED for c in arm)
            else:
                passed = PASSED in conclusions
            ok = passed and all(c == PASSED or c in NOT_RUN for c in conclusions)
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
    if sys.argv[1:] == ["mac-code"]:
        changed = [line.strip() for line in sys.stdin if line.strip()]
        print("true" if any(is_mac_code(p) for p in changed) else "false")
        return 0
    either = os.environ.get("GITHUB_EVENT_NAME") == "pull_request"
    arm = either and apple_silicon_required(
        os.environ.get("HUDKATA_MAC_RUNNER", ""),
        os.environ.get("MAC_RUNNER", ""),
        os.environ.get("MAC_CODE", ""),
    )
    judged = verdicts(this_runs_jobs(), either, arm)
    if arm:
        print("a pull request changing Mac code, the owner's Mac on: Apple silicon's must pass")
    elif either:
        print("a pull request: a Mac job passes on either Mac")
    else:
        print("every Mac must pass")
    for job, (ok, conclusions) in sorted(judged.items()):
        print(f"{'passed' if ok else 'FAILED'}  {job}: {', '.join(str(c) for c in conclusions)}")
    return 0 if judged and all(ok for ok, _ in judged.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
