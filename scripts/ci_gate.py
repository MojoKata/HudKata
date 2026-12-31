#!/usr/bin/env python3
"""ci_gate.py: whether the `ci` workflow's run passed, as its `ci` job decides (docs/process/testing.md,
"CI"). HudKata supports the newest macOS on Apple silicon and on Intel (R1.1), so each Mac job runs
on both (`macos-26`, `macos-26-intel`). On master both must pass. On a pull request, as GitHub's Mac
runners are often short, a Mac job passes when it passed on either and failed on neither: one given
no runner (cancelled) doesn't count (the owner, Dec 22). But when this run's jobs for one Mac went
to the owner's own Mac (the `tested` job's routing by build-mojo's action, its runs-on holding
`self-hosted`; DEVELOP.md, "A Mac of your own as CI's Mac runner"), a pull request that changes Mac
code (`MAC_CODE`) waits for that Mac: its runs (`unit (macos-26)` and `macos (macos-26)`, or
`unit (macos-26-intel)` and `macos (macos-26-intel)`) must pass, the other Mac's passing or given
no runner; when the owner's Macs took both, both must pass. Every other job passes only by
passing.

    ci_gate.py            reads this run's jobs from GitHub ($GITHUB_REPOSITORY, $GITHUB_RUN_ID,
                          $GITHUB_RUN_ATTEMPT, $GITHUB_EVENT_NAME, gh with GH_TOKEN), prints each
                          job's verdict, exits 1 if the run didn't pass; on a pull request also
                          $MAC_RUNNER (the `tested` job's `mac`: where this run's Apple silicon
                          jobs went, their runs-on as JSON), $MAC_RUNNER_INTEL (Intel's,
                          `tested`'s `mac_intel`) and $MAC_CODE (`tested`'s `mac_code`: true,
                          false, or empty when not known)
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
# The jobs that run and are shown, failing or not, but whose failures don't fail the run: the window
# managers under which HudKata has gaps known and written down (docs/process/testing.md,
# `linux-wm`), each until the fix for its gaps lands and takes it out of here.
REPORTED = {
    "linux-wm (muffin)",
    "linux-wm (marco)",
    "linux-wm (openbox)",
}
PASSED = "success"
NOT_RUN = {"cancelled", "skipped"}
# Each Mac's runner label in a job's name: `macos (macos-26)`, `macos (macos-26-intel)`.
APPLE_SILICON = "macos-26"
INTEL = "macos-26-intel"
# Mac code: what only the Mac jobs build or run (`*` crosses folders). The macOS driver; the app's
# macOS-only sources, gated `#[cfg(target_os = "macos")]` as whole files (`mod mac;`), and its
# end-to-end tests on the Mac; and the .dmg's packaging.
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


def mac_required(runner, mac_code):
    """On a pull request, whether its Mac jobs must pass on one Mac: when this run's jobs for it
    went to the owner's Mac (`runner`, the `tested` job's `mac` or `mac_intel`, a runs-on as JSON
    holding `self-hosted`), and it changes Mac code (`mac_code`: "true", "false", or anything else
    when not known, which counts as Mac code)."""
    try:
        ours = "self-hosted" in json.loads(runner or '""')
    except ValueError:
        ours = False
    return ours and mac_code != "false"


def required_macs(env):
    """On a pull request, the Macs whose runs must pass, from the `ci` job's environment `env`."""
    code = env.get("MAC_CODE", "")
    macs = ((APPLE_SILICON, "MAC_RUNNER"), (INTEL, "MAC_RUNNER_INTEL"))
    return [mac for mac, runner in macs if mac_required(env.get(runner, ""), code)]


def verdicts(jobs, either, required=()):
    """Each judged job's verdict, from `jobs` as (name, conclusion): {job: (passed, conclusions)}.
    With `either` (a pull request), a Mac job passes on either Mac, or, with `required` (Mac
    labels, `macos-26`, `macos-26-intel`), when its runs on each of those passed; a failure on
    either Mac fails it."""
    runs = {}
    for name, conclusion in jobs:
        if name in NOT_JUDGED or name in REPORTED:
            continue
        runs.setdefault(group(name), []).append((name, conclusion))
    out = {}
    for job, named in runs.items():
        conclusions = [c for _, c in named]
        if either and job.endswith("(macos)"):
            if required:
                passed = True
                for mac in required:
                    on = [c for n, c in named if n.endswith(f"({mac})")]
                    passed = passed and bool(on) and all(c == PASSED for c in on)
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
    required = required_macs(os.environ) if either else []
    jobs = this_runs_jobs()
    judged = verdicts(jobs, either, required)
    if required:
        names = " and ".join({APPLE_SILICON: "Apple silicon", INTEL: "Intel"}[m] for m in required)
        print(f"a pull request changing Mac code, the owner's Mac on: {names}'s must pass")
    elif either:
        print("a pull request: a Mac job passes on either Mac")
    else:
        print("every Mac must pass")
    for job, (ok, conclusions) in sorted(judged.items()):
        print(f"{'passed' if ok else 'FAILED'}  {job}: {', '.join(str(c) for c in conclusions)}")
    for name, conclusion in sorted(j for j in jobs if j[0] in REPORTED):
        print(f"shown   {name}: {conclusion} (known gaps: it doesn't decide the run)")
    return 0 if judged and all(ok for ok, _ in judged.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
