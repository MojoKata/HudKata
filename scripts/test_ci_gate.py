"""ci_gate.py's rule: on a pull request a Mac job passes on either Mac, a failure on either failing
it; on master both must pass."""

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


if __name__ == "__main__":
    unittest.main()
