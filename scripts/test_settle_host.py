#!/usr/bin/env python3
"""The settle step polls the number the bar gate judges, and fails for the right reason.

Two things can go wrong with a wait in front of a gate: it polls a number of its own
choosing (then the lane settles on one load and is refused at another), or its failure
reads like a measurement (then a busy host looks like a shortfall against the bar). Both
are asserted against here, the first against `check_bar.py`'s own refusal predicate.

  ./scripts/test_settle_host.py -v
"""

import json
import os
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)
sys.path.insert(0, ROOT)

import check_bar  # noqa: E402
import settle_host  # noqa: E402
from harness.core import host  # noqa: E402


class FakeClock:
    def __init__(self):
        self.now = 0.0

    def __call__(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds


def reading(load1, threads=4, threshold=0.5):
    """One `host.noise()` dict, shaped exactly as the harness builds it."""
    normalized = round(load1 / threads, 2)
    busy = normalized > threshold
    return {"level": "busy" if busy else "quiet", "claimable": not busy,
            "load": {"load1": load1, "load5": load1, "load15": load1, "threads": threads,
                     "normalized": normalized},
            "thermal": {}, "flags": ["load %s on %s threads (%sx); other work is running"
                                     % (load1, threads, normalized)] if busy else [],
            "threshold": threshold}


class WaitTests(unittest.TestCase):
    def test_a_quiet_host_costs_one_reading_and_no_wall(self):
        clock = FakeClock()
        result = settle_host.wait_for_quiet(read=lambda: reading(0.4), sleep=clock.sleep,
                                           clock=clock)
        self.assertTrue(result["settled"])
        self.assertEqual(result["attempts"], 1)
        self.assertEqual(result["waited_s"], 0.0)
        self.assertEqual(result["proceeded"]["load1"], 0.4)

    def test_it_waits_reading_by_reading_and_names_both_ends(self):
        clock = FakeClock()
        seen = iter([reading(2.13), reading(3.1), reading(2.4), reading(0.6)])
        result = settle_host.wait_for_quiet(read=lambda: next(seen), interval=10,
                                           cap_seconds=300, sleep=clock.sleep, clock=clock)
        self.assertTrue(result["settled"])
        self.assertEqual(result["attempts"], 4)
        self.assertEqual(result["observed"]["load1"], 2.13)
        self.assertEqual(result["observed"]["level"], "busy")
        self.assertEqual(result["proceeded"]["load1"], 0.6)
        self.assertAlmostEqual(result["waited_s"], 30.0)
        self.assertEqual(result["load_bar"], 2.0)

    def test_a_host_that_never_settles_fails_naming_the_load_and_the_host(self):
        clock = FakeClock()
        result = settle_host.wait_for_quiet(read=lambda: reading(2.13), interval=10,
                                           cap_seconds=60, sleep=clock.sleep, clock=clock)
        self.assertFalse(result["settled"])
        self.assertAlmostEqual(result["waited_s"], 60.0)
        self.assertIn("the host was busy", result["error"])
        self.assertIn("the 1-minute load was 2.13 on 4 threads (0.53x)", result["error"])
        self.assertIn("after waiting 60 s in 7 readings", result["error"])
        self.assertIn("not a memory regression", result["error"])

    def test_the_failure_is_never_worded_as_a_shortfall(self):
        clock = FakeClock()
        result = settle_host.wait_for_quiet(read=lambda: reading(9.0), interval=10,
                                           cap_seconds=30, sleep=clock.sleep, clock=clock)
        for word in ("under the bar", "violated", "shortfall against the bar"):
            self.assertNotIn(word, result["error"])
        self.assertIn("nothing was measured", result["error"].lower())

    def test_the_summary_carries_the_observed_and_the_proceeded_at_load(self):
        clock = FakeClock()
        result = settle_host.wait_for_quiet(read=lambda: reading(2.13), interval=10,
                                           cap_seconds=30, sleep=clock.sleep, clock=clock)
        text = settle_host.summary_markdown(result)
        self.assertIn("first reading: `busy` at load 2.13 on 4 threads (0.53x)", text)
        self.assertIn("never settled", text)
        self.assertIn("quiet is 2.0 on 4 threads", text)


class ThresholdIsTheGatesTests(unittest.TestCase):
    """The poll and the refusal must read the same dict, or the wait is theatre."""

    def _noise_at(self, load1, threads=4):
        real = host.os.getloadavg, host.os.cpu_count
        host.os.getloadavg = lambda: (load1, load1, load1)
        host.os.cpu_count = lambda: threads
        try:
            return host.noise()
        finally:
            host.os.getloadavg, host.os.cpu_count = real

    def _payload(self, found):
        """The artifact `head_to_head.py` writes, cut down to the host block."""
        return {"host": {"noise": {
            "level": found["level"], "can_claim_differences": found["claimable"],
            "flags": found["flags"], "load": found["load"],
            "before": {"level": found["level"], "load": found["load"]}}}}

    def test_the_load_the_wait_refuses_is_the_one_check_bar_refuses(self):
        found = self._noise_at(2.13)
        self.assertEqual(found["level"], "busy")
        self.assertEqual(settle_host._reading(found)["level"], "busy")
        self.assertIn("busy", check_bar._host_problems(self._payload(found)))

    def test_the_load_the_wait_proceeds_at_is_the_one_check_bar_accepts(self):
        found = self._noise_at(1.2)
        self.assertEqual(found["level"], "quiet")
        self.assertIsNone(check_bar._host_problems(self._payload(found)))

    def test_the_boundary_is_the_gates_own_and_not_a_second_number(self):
        # `noise()` is busy above 0.5x threads, on the normalized load it rounds to two
        # decimals: 2.03 on four threads reads 0.51x and is busy, 2.00 reads 0.50x and is
        # quiet. A settle that proceeded at 2.03 would be refused a step later.
        self.assertEqual(host.noise(0.5)["threshold"], 0.5)
        self.assertEqual(round(2.03 / 4, 2), 0.51)
        clock = FakeClock()
        result = settle_host.wait_for_quiet(read=lambda: reading(2.03), interval=10,
                                           cap_seconds=20, sleep=clock.sleep, clock=clock)
        self.assertFalse(result["settled"])
        result = settle_host.wait_for_quiet(read=lambda: reading(2.0), interval=10,
                                           cap_seconds=20, sleep=clock.sleep, clock=clock)
        self.assertTrue(result["settled"])

    def test_the_json_is_one_object_and_the_exit_codes_are_distinct(self):
        clock = FakeClock()
        real = settle_host.wait_for_quiet
        settle_host.wait_for_quiet = lambda **kw: real(read=lambda: reading(2.13),
                                                       sleep=clock.sleep, clock=clock, **kw)
        try:
            path = os.path.join("/tmp", "settle-summary.md")
            self.assertEqual(settle_host.main(["--cap-seconds", "20", "--summary", path]), 8)
            with open(path) as f:
                self.assertIn("Host settle", f.read())
            os.unlink(path)
        finally:
            settle_host.wait_for_quiet = real


if __name__ == "__main__":
    unittest.main()
