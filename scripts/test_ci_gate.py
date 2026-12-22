"""ci_gate.py's rule: a Mac job passes on either version, a failure on either fails it."""

import unittest

import ci_gate


def run(*jobs):
    return {job: ok for job, (ok, _) in ci_gate.verdicts(list(jobs)).items()}


BASE = [("tested", "success"), ("unit (ubuntu-24.04)", "success"), ("linux", "success")]


class Gate(unittest.TestCase):
    def test_either_mac_version_passing_is_enough(self):
        v = run(*BASE, ("unit (macos-15)", "cancelled"), ("unit (macos-14)", "success"),
                ("macos (macos-15)", "success"), ("macos (macos-14)", "cancelled"))
        self.assertTrue(all(v.values()))
        self.assertEqual(set(v), {"tested", "unit (ubuntu-24.04)", "linux", "unit (macos)", "macos (macos)"})

    def test_a_failure_on_either_version_fails_it(self):
        v = run(*BASE, ("macos (macos-15)", "success"), ("macos (macos-14)", "failure"))
        self.assertFalse(v["macos (macos)"])

    def test_no_mac_run_at_all_fails_it(self):
        v = run(*BASE, ("macos (macos-15)", "cancelled"), ("macos (macos-14)", "cancelled"))
        self.assertFalse(v["macos (macos)"])

    def test_on_master_the_one_version_must_pass(self):
        self.assertFalse(run(*BASE, ("macos (macos-15)", "cancelled"))["macos (macos)"])
        self.assertTrue(run(*BASE, ("macos (macos-15)", "success"))["macos (macos)"])

    def test_every_other_job_must_pass_and_ci_and_dev_are_not_judged(self):
        v = run(("linux", "cancelled"), ("tested", "success"), ("ci", "failure"), ("dev", "skipped"))
        self.assertEqual(v, {"linux": False, "tested": True})
        self.assertEqual(ci_gate.group("unit (ubuntu-24.04)"), "unit (ubuntu-24.04)")


if __name__ == "__main__":
    unittest.main()
