"""ci_gate.py's rule: on a pull request a Mac job passes on either Mac, a failure on either failing
it, unless it changes Mac code and this run's jobs for a Mac (Apple silicon's, Intel's) went to the
owner's Mac, when that Mac's must pass; on master both must pass."""

import unittest

import ci_gate


def run(*jobs, either=True):
    return {job: ok for job, (ok, _) in ci_gate.verdicts(list(jobs), either).items()}


BASE = [("tested", "success"), ("unit (ubuntu-24.04)", "success"), ("linux", "success")]


class Gate(unittest.TestCase):
    def test_on_a_pull_request_either_mac_passing_is_enough(self):
        v = run(*BASE, ("unit (macos-26)", "cancelled"), ("unit (macos-26-intel)", "success"),
                ("macos (macos-26)", "success"), ("macos (macos-26-intel)", "cancelled"))
        self.assertTrue(all(v.values()))
        self.assertEqual(set(v), {"tested", "unit (ubuntu-24.04)", "linux", "unit (macos)", "macos (macos)"})

    def test_a_failure_on_either_mac_fails_it(self):
        v = run(*BASE, ("macos (macos-26)", "success"), ("macos (macos-26-intel)", "failure"))
        self.assertFalse(v["macos (macos)"])

    def test_no_mac_run_at_all_fails_it(self):
        v = run(*BASE, ("macos (macos-26)", "cancelled"), ("macos (macos-26-intel)", "cancelled"))
        self.assertFalse(v["macos (macos)"])

    def test_on_master_both_macs_must_pass(self):
        both = [("macos (macos-26)", "success"), ("macos (macos-26-intel)", "success")]
        self.assertTrue(run(*BASE, *both, either=False)["macos (macos)"])
        one = [("macos (macos-26)", "success"), ("macos (macos-26-intel)", "cancelled")]
        self.assertFalse(run(*BASE, *one, either=False)["macos (macos)"])

    def test_every_other_job_must_pass_and_ci_and_dev_are_not_judged(self):
        v = run(("linux", "cancelled"), ("tested", "success"), ("ci", "failure"), ("dev", "skipped"))
        self.assertEqual(v, {"linux": False, "tested": True})
        self.assertEqual(ci_gate.group("unit (ubuntu-24.04)"), "unit (ubuntu-24.04)")

    def test_a_window_manager_with_known_gaps_is_shown_but_decides_nothing(self):
        v = run(("tested", "success"), ("linux-wm (openbox)", "failure"),
                ("linux-wm (xfwm4)", "success"))
        self.assertEqual(v, {"tested": True, "linux-wm (xfwm4)": True})
        self.assertFalse(run(("linux-wm (xfwm4)", "failure"))["linux-wm (xfwm4)"])


OURS = '["self-hosted","hudkata-mac"]'
GITHUBS = '"macos-26"'
OURS_INTEL = '["self-hosted","hudkata-mac-intel"]'
GITHUBS_INTEL = '"macos-26-intel"'
# Where a Mac's jobs went that isn't the owner's Mac: GitHub's image, a list of GitHub's labels,
# or nothing (no `tested` output)
NOT_OURS = (GITHUBS, '["macos-26"]', "")
NOT_OURS_INTEL = (GITHUBS_INTEL, '["macos-26-intel"]', "")


def mac_jobs(arm, intel="success"):
    """Both Mac jobs, on Apple silicon `arm` and on Intel `intel`."""
    return [(f"{job} (macos-26)", arm) for job in ("unit", "macos")] + [
        (f"{job} (macos-26-intel)", intel) for job in ("unit", "macos")]


def gate(runner, mac_code, arm, intel="success", intel_runner=GITHUBS_INTEL):
    """Whether a pull request's run passes, its Macs: `arm` Apple silicon, `intel` Intel; where
    each Mac's jobs went as the `ci` job passes them (Intel's on GitHub by default)."""
    required = ci_gate.required_macs({
        "MAC_RUNNER": runner, "MAC_RUNNER_INTEL": intel_runner, "MAC_CODE": mac_code})
    v = ci_gate.verdicts(BASE + mac_jobs(arm, intel), True, required)
    return all(ok for ok, _ in v.values())


def intel_gate(runner, mac_code, intel, arm="success"):
    """The same, where the Intel Mac's jobs went given, Apple silicon's on GitHub."""
    return gate(GITHUBS, mac_code, arm, intel, intel_runner=runner)


class AppleSilicon(unittest.TestCase):
    def test_on_the_owners_mac_mac_code_waits_for_apple_silicon(self):
        self.assertTrue(gate(OURS, "true", "success"))
        self.assertTrue(gate(OURS, "true", "success", intel="cancelled"))
        self.assertFalse(gate(OURS, "true", "failure"))
        self.assertFalse(gate(OURS, "true", "cancelled"))
        self.assertFalse(gate(OURS, "true", "success", intel="failure"))

    def test_on_the_owners_mac_other_code_passes_on_either_mac(self):
        self.assertTrue(gate(OURS, "false", "success"))
        self.assertFalse(gate(OURS, "false", "failure"))
        self.assertTrue(gate(OURS, "false", "cancelled"))
        self.assertFalse(gate(OURS, "false", "cancelled", intel="cancelled"))

    def test_on_githubs_mac_mac_code_passes_on_either_mac(self):
        for runner in NOT_OURS:
            self.assertTrue(gate(runner, "true", "success"))
            self.assertFalse(gate(runner, "true", "failure"))
            self.assertTrue(gate(runner, "true", "cancelled"))

    def test_on_githubs_mac_other_code_passes_on_either_mac(self):
        self.assertTrue(gate(GITHUBS, "false", "success"))
        self.assertFalse(gate(GITHUBS, "false", "failure"))
        self.assertTrue(gate(GITHUBS, "false", "cancelled"))

    def test_where_the_jobs_went_decides_with_no_switch(self):
        # A run the routing sent to GitHub's Mac (a pull request the owner's Mac doesn't take)
        # passes on either; one it sent to the owner's waits for it, its jobs cancelled failing it,
        # as nothing turns the owner's Mac off for a run whose jobs went there
        self.assertFalse(ci_gate.mac_required(GITHUBS, "true"))
        self.assertTrue(gate(GITHUBS, "true", "cancelled"))
        self.assertTrue(ci_gate.mac_required(OURS, "true"))
        self.assertFalse(gate(OURS, "true", "cancelled"))

    def test_mac_code_not_known_counts_as_mac_code(self):
        self.assertTrue(ci_gate.mac_required(OURS, ""))
        self.assertTrue(ci_gate.mac_required(OURS, "maybe"))
        self.assertFalse(ci_gate.mac_required("", ""))
        self.assertFalse(ci_gate.mac_required("not json", "true"))

    def test_on_master_both_macs_still_must_pass(self):
        v = ci_gate.verdicts(BASE + mac_jobs("success", intel="cancelled"), False, ["macos-26"])
        self.assertFalse(v["macos (macos)"][0])


class Intel(unittest.TestCase):
    """Where the Intel Mac's jobs went (`tested`'s `mac_intel`): the same rule as Apple
    silicon's."""

    def test_on_the_owners_mac_mac_code_waits_for_intel(self):
        self.assertTrue(intel_gate(OURS_INTEL, "true", "success"))
        self.assertTrue(intel_gate(OURS_INTEL, "true", "success", arm="cancelled"))
        self.assertFalse(intel_gate(OURS_INTEL, "true", "failure"))
        self.assertFalse(intel_gate(OURS_INTEL, "true", "cancelled"))
        self.assertFalse(intel_gate(OURS_INTEL, "true", "success", arm="failure"))

    def test_on_the_owners_mac_other_code_passes_on_either_mac(self):
        self.assertTrue(intel_gate(OURS_INTEL, "false", "success"))
        self.assertTrue(intel_gate(OURS_INTEL, "false", "cancelled"))
        self.assertFalse(intel_gate(OURS_INTEL, "false", "failure"))
        self.assertFalse(intel_gate(OURS_INTEL, "false", "cancelled", arm="cancelled"))

    def test_on_githubs_mac_mac_code_passes_on_either_mac(self):
        for runner in NOT_OURS_INTEL:
            self.assertTrue(intel_gate(runner, "true", "success"))
            self.assertTrue(intel_gate(runner, "true", "cancelled"))
            self.assertFalse(intel_gate(runner, "true", "failure"))

    def test_where_the_jobs_went_decides_with_no_switch(self):
        # Intel's jobs on GitHub's Mac pass on either; on the owner's, cancelled fails them
        self.assertTrue(intel_gate(GITHUBS_INTEL, "true", "cancelled"))
        self.assertFalse(intel_gate(OURS_INTEL, "true", "cancelled"))

    def test_mac_code_not_known_counts_as_mac_code(self):
        self.assertFalse(intel_gate(OURS_INTEL, "", "cancelled"))
        self.assertFalse(intel_gate(OURS_INTEL, "maybe", "cancelled"))
        self.assertTrue(intel_gate("not json", "", "cancelled"))

    def test_both_macs_the_owners_both_must_pass(self):
        both = dict(intel_runner=OURS_INTEL)
        self.assertTrue(gate(OURS, "true", "success", "success", **both))
        self.assertFalse(gate(OURS, "true", "success", "cancelled", **both))
        self.assertFalse(gate(OURS, "true", "cancelled", "success", **both))
        # with other code, either still passes it
        self.assertTrue(gate(OURS, "false", "cancelled", "success", **both))
        self.assertTrue(gate(OURS, "false", "success", "cancelled", **both))

    def test_each_mac_by_where_its_own_jobs_went(self):
        env = {"MAC_RUNNER": GITHUBS, "MAC_RUNNER_INTEL": OURS_INTEL, "MAC_CODE": "true"}
        self.assertEqual(ci_gate.required_macs(env), ["macos-26-intel"])
        env.update(MAC_RUNNER=OURS, MAC_RUNNER_INTEL=GITHUBS_INTEL)
        self.assertEqual(ci_gate.required_macs(env), ["macos-26"])
        env.update(MAC_RUNNER_INTEL=OURS_INTEL)
        self.assertEqual(ci_gate.required_macs(env), ["macos-26", "macos-26-intel"])
        env.update(MAC_CODE="false")
        self.assertEqual(ci_gate.required_macs(env), [])
        self.assertEqual(ci_gate.required_macs({}), [])

    def test_on_master_both_macs_still_must_pass(self):
        v = ci_gate.verdicts(BASE + mac_jobs("cancelled", intel="success"), False, ["macos-26-intel"])
        self.assertFalse(v["macos (macos)"][0])


class MacCode(unittest.TestCase):
    def test_mac_code_is_the_macs_own(self):
        for path in ("crates/macos/src/driver.rs", "crates/macos/tests/three_calls.rs",
                     "crates/macos/Cargo.toml", "crates/app/src/mac.rs",
                     "crates/app/tests/huds.rs", "crates/app/tests/one_at_a_time.rs",
                     "packaging/package.sh", "packaging/Info.plist", "packaging/dmg_art.py",
                     "packaging/dmg_settings.py", "packaging/fix-mac-wont-open.txt"):
            self.assertTrue(ci_gate.is_mac_code(path), path)

    def test_shared_and_linux_code_is_not(self):
        for path in ("crates/core/src/manager.rs", "crates/linux/src/driver.rs",
                     "crates/app/src/main.rs", "crates/app/src/linux.rs",
                     "crates/app/src/settings_ui.rs", "crates/app/src/guard.rs",
                     "crates/app/tests/linux_huds.rs", "packaging/appimage.sh",
                     "packaging/release-dev.sh", "scripts/ci_gate.py", "docs/process/testing.md",
                     ".github/workflows/ci.yml", "Cargo.lock"):
            self.assertFalse(ci_gate.is_mac_code(path), path)

    def test_the_command_reads_the_changed_files(self):
        import subprocess
        import sys

        def answer(names):
            return subprocess.run([sys.executable, ci_gate.__file__, "mac-code"], input=names,
                                  capture_output=True, text=True, check=True).stdout.strip()
        self.assertEqual(answer("docs/x.md\ncrates/macos/src/lib.rs\n"), "true")
        self.assertEqual(answer("docs/x.md\ncrates/core/src/lib.rs\n"), "false")
        self.assertEqual(answer(""), "false")


if __name__ == "__main__":
    unittest.main()
