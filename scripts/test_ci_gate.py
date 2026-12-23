"""ci_gate.py's rule: on a pull request a Mac job passes on either Mac, a failure on either failing
it, unless it changes Mac code while the owner's Mac takes the Apple silicon jobs, when Apple
silicon's must pass; on master both must pass."""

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


OURS = '["self-hosted","hudkata-mac"]'
GITHUBS = '"macos-26"'


def mac_jobs(arm, intel="success"):
    """Both Mac jobs, on Apple silicon `arm` and on Intel `intel`."""
    return [(f"{job} (macos-26)", arm) for job in ("unit", "macos")] + [
        (f"{job} (macos-26-intel)", intel) for job in ("unit", "macos")]


def gate(switch, runner, mac_code, arm, intel="success"):
    """Whether a pull request's run passes, its Macs: `arm` Apple silicon, `intel` Intel."""
    required = ci_gate.apple_silicon_required(switch, runner, mac_code)
    v = ci_gate.verdicts(BASE + mac_jobs(arm, intel), True, required)
    return all(ok for ok, _ in v.values())


class AppleSilicon(unittest.TestCase):
    def test_with_the_switch_on_mac_code_waits_for_apple_silicon(self):
        self.assertTrue(gate("self-hosted", OURS, "true", "success"))
        self.assertTrue(gate("self-hosted", OURS, "true", "success", intel="cancelled"))
        self.assertFalse(gate("self-hosted", OURS, "true", "failure"))
        self.assertFalse(gate("self-hosted", OURS, "true", "cancelled"))
        self.assertFalse(gate("self-hosted", OURS, "true", "success", intel="failure"))

    def test_with_the_switch_on_other_code_passes_on_either_mac(self):
        self.assertTrue(gate("self-hosted", OURS, "false", "success"))
        self.assertFalse(gate("self-hosted", OURS, "false", "failure"))
        self.assertTrue(gate("self-hosted", OURS, "false", "cancelled"))
        self.assertFalse(gate("self-hosted", OURS, "false", "cancelled", intel="cancelled"))

    def test_with_the_switch_off_mac_code_passes_on_either_mac(self):
        for switch in ("", "github", "Self-Hosted"):
            self.assertTrue(gate(switch, GITHUBS, "true", "success"))
            self.assertFalse(gate(switch, GITHUBS, "true", "failure"))
            self.assertTrue(gate(switch, GITHUBS, "true", "cancelled"))

    def test_with_the_switch_off_other_code_passes_on_either_mac(self):
        self.assertTrue(gate("", GITHUBS, "false", "success"))
        self.assertFalse(gate("", GITHUBS, "false", "failure"))
        self.assertTrue(gate("", GITHUBS, "false", "cancelled"))

    def test_apple_silicon_on_githubs_mac_passes_on_either(self):
        # The switch on, but this run's Apple silicon jobs on GitHub's Mac (a pull request the
        # owner's Mac doesn't take), or the switch turned off since they went to the owner's
        self.assertFalse(ci_gate.apple_silicon_required("self-hosted", GITHUBS, "true"))
        self.assertTrue(gate("self-hosted", GITHUBS, "true", "cancelled"))
        self.assertFalse(ci_gate.apple_silicon_required("", OURS, "true"))
        self.assertTrue(gate("", OURS, "true", "cancelled"))

    def test_mac_code_not_known_counts_as_mac_code(self):
        self.assertTrue(ci_gate.apple_silicon_required("self-hosted", OURS, ""))
        self.assertTrue(ci_gate.apple_silicon_required("self-hosted", OURS, "maybe"))
        self.assertFalse(ci_gate.apple_silicon_required("self-hosted", "", ""))
        self.assertFalse(ci_gate.apple_silicon_required("self-hosted", "not json", "true"))

    def test_on_master_both_macs_still_must_pass(self):
        v = ci_gate.verdicts(BASE + mac_jobs("success", intel="cancelled"), False, True)
        self.assertFalse(v["macos (macos)"][0])


class MacCode(unittest.TestCase):
    def test_mac_code_is_the_macs_own(self):
        for path in ("crates/macos/src/driver.rs", "crates/macos/tests/three_calls.rs",
                     "crates/macos/Cargo.toml", "crates/app/src/mac.rs",
                     "crates/app/tests/huds.rs", "crates/app/tests/one_at_a_time.rs",
                     "packaging/package.sh", "packaging/Info.plist", "packaging/dmg_art.py",
                     "packaging/dmg_settings.py", "packaging/fix-mac-wont-open.txt",
                     "scripts/mac-runner.sh"):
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
