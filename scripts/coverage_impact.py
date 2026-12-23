#!/usr/bin/env python3
"""coverage_impact.py: a pull request's test coverage impact (docs/process/testing.md, "A pull
request's coverage impact"), as the section its description ends with: each area's lines and
regions before and after, from the table of the areas `scripts/coverage.py check` prints in the
`ci` workflow's Linux unit job.

    coverage_impact.py --pr N                   master's last green run against the pull request's
    coverage_impact.py --pr N BASE_RUN HEAD_RUN those two runs of ci.yml, by id
    ... --all                                   every area, not only those below

Before is master's last push run whose Linux unit job passed, After the pull request's run on its
head commit. A row is an area the pull request's files are in (scripts/areas.py), however little it
moved; any other area that moved MOVE points or more, in lines or in regions; and the total, `all`,
always, last. Each After figure carries its band's mark (BANDS), and a Legend line under the table
says what they mean. Needs gh, logged in."""

import argparse
import json
import re
import subprocess
import sys

import areas

REPO = "MojoKata/HudKata"
WORKFLOW = "ci.yml"
JOB = "unit (ubuntu-24.04)"
LOOK_BACK = 10  # master's runs looked through for one whose job passed, and shortcut runs followed
# what the CI shortcut's step says when its tree passed already (agents/skills/pr-stack/same_tree.py)
TESTED_IN = re.compile(r"passed in run (\d+); the parts are skipped")
MOVE = 0.5  # points, in lines or in regions, for an area's row
TOTAL = "all"
BANDS = ((95.0, "⭐"), (80.0, "🟢"), (60.0, "🟡"), (0.0, "🔴"))
LEGEND = "Legend: ⭐ 95% and up, 🟢 80–95%, 🟡 60–80%, 🔴 under 60%; — no figure (not measured, or none before)."

# a row of coverage.py's table: | slide | 1 | 100.0% | 251 of 251 | 100.0% | 431 of 431 |
ROW = re.compile(
    r"\| (\*\*all\*\*|[a-z][a-z ]*?) \| \d+ \| [\d.]+% \| ([\d,]+) of ([\d,]+) \| [\d.]+% \| ([\d,]+) of ([\d,]+) \|"
)


def gh(*args):
    return subprocess.run(["gh", *args], check=True, capture_output=True, text=True).stdout


def figures(log):
    """Each measured area of the first table of the areas in `log`: {area: (lines, of, regions, of)}."""
    out = {}
    for m in ROW.finditer(log):
        name = TOTAL if m.group(1) == "**all**" else m.group(1)
        if name in out:
            break
        out[name] = tuple(int(g.replace(",", "")) for g in m.groups()[1:])
    return out


def job_log(run):
    """The Linux unit job's log of `run`, if that job passed; else None."""
    jobs = json.loads(gh("run", "view", str(run), "--repo", REPO, "--json", "jobs"))["jobs"]
    job = next((j for j in jobs if j["name"] == JOB), None)
    if not job or job["conclusion"] != "success":
        return None
    # The job's own log through the API: `gh run view --job ... --log` refuses while the run's other
    # jobs still run, though this one has passed.
    return gh("api", "--allow-escape-sequences", f"repos/{REPO}/actions/jobs/{job['databaseId']}/logs")


def master_run():
    """Master's last push run whose Linux unit job passed: its id, commit and log."""
    runs = json.loads(gh("run", "list", "--repo", REPO, "--workflow", WORKFLOW, "--branch", "master",
                         "--event", "push", "--limit", str(LOOK_BACK), "--json", "databaseId,headSha"))
    for r in runs:
        log = job_log(r["databaseId"])
        if log is not None:
            return r["databaseId"], r["headSha"], log
    sys.exit(f"no run of master in the last {LOOK_BACK} whose {JOB} job passed")


def tested_in(run):
    """The run whose tree `run` matched, when its `tested` job found one and the rest were skipped
    (the pr-stack skill's CI shortcut, docs/process/testing.md, "CI"); else None."""
    jobs = json.loads(gh("run", "view", str(run), "--repo", REPO, "--json", "jobs"))["jobs"]
    job = next((j for j in jobs if j["name"] == "tested" and j["conclusion"] == "success"), None)
    if not job:
        return None
    log = gh("run", "view", "--repo", REPO, "--job", str(job["databaseId"]), "--log")
    m = TESTED_IN.search(log)
    return int(m.group(1)) if m else None


def pr_run(pr):
    """The pull request's run on its head commit: its id and log. A run the CI shortcut passed
    has the log of the run that tested the same tree."""
    head = json.loads(gh("pr", "view", str(pr), "--repo", REPO, "--json", "headRefOid"))["headRefOid"]
    runs = json.loads(gh("run", "list", "--repo", REPO, "--workflow", WORKFLOW, "--commit", head,
                         "--event", "pull_request", "--limit", "1", "--json", "databaseId"))
    if not runs:
        sys.exit(f"no run of #{pr}'s head {head[:7]} yet")
    run = runs[0]["databaseId"]
    for _ in range(LOOK_BACK):
        log = job_log(run)
        if log is not None:
            return run, log
        run = tested_in(run)
        if run is None:
            break
    sys.exit(f"#{pr}'s run {runs[0]['databaseId']}: its {JOB} job hasn't passed")


def touched(pr):
    """The areas the pull request's files are in."""
    names = gh("pr", "diff", str(pr), "--repo", REPO, "--name-only").split()
    return {a for a in map(areas.area_of, names) if a}


def pct(covered, of):
    return 100.0 * covered / of if of else None


def shown(p, marked=False):
    if p is None:
        return "—"
    return f"{next(s for low, s in BANDS if p >= low)} {p:.1f}%" if marked else f"{p:.1f}%"


def gain(a, b):
    return "—" if a is None or b is None else f"{b - a:+.1f}"


def moved(a, b):
    return (a is None) != (b is None) or (a is not None and abs(b - a) >= MOVE)


def table(before, after, touches=(), every=False):
    """The impact table, then the Legend line: the areas of `touches`, any other that moved, every
    area with `every`, and the total last. An area coverage doesn't measure shows dashes."""
    rows = ["| Area | Before (lines / regions) | After (lines / regions) | Gain (lines / regions) |",
            "|---|---|---|---|"]
    for name in list(areas.AREAS) + [TOTAL]:
        a, b = before.get(name), after.get(name)
        al, ar = (pct(a[0], a[1]), pct(a[2], a[3])) if a else (None, None)
        bl, br = (pct(b[0], b[1]), pct(b[2], b[3])) if b else (None, None)
        if name != TOTAL and not every and name not in touches and not (moved(al, bl) or moved(ar, br)):
            continue
        label = f"**{name}**" if name == TOTAL else name
        rows.append(f"| {label} | {shown(al)} / {shown(ar)} | {shown(bl, True)} / {shown(br, True)} "
                    f"| {gain(al, bl)} / {gain(ar, br)} |")
    return "\n".join(rows) + "\n\n" + LEGEND + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--pr", type=int, required=True)
    parser.add_argument("runs", nargs="*", type=int, help="BASE_RUN HEAD_RUN")
    parser.add_argument("--all", action="store_true", help="every area")
    args = parser.parse_args()
    if args.runs and len(args.runs) != 2:
        parser.error("give both runs, or neither")
    if args.runs:
        base_id, base_log = args.runs[0], job_log(args.runs[0]) or sys.exit(f"run {args.runs[0]}: no passed {JOB} job")
        head_id, head_log = args.runs[1], job_log(args.runs[1]) or sys.exit(f"run {args.runs[1]}: no passed {JOB} job")
        base_name = f"run {base_id}"
    else:
        base_id, sha, base_log = master_run()
        head_id, head_log = pr_run(args.pr)
        base_name = f"master ({sha[:7]}) at run {base_id}"
    before, after = figures(base_log), figures(head_log)
    print("## Test coverage impact\n")
    note = "" if before else ", which predates the table of the areas: no figures before"
    print(f"Before: {base_name}{note}. After: this branch at run {head_id}.\n")
    print(table(before, after, touched(args.pr), args.all), end="")
    return 0


if __name__ == "__main__":
    sys.exit(main())
