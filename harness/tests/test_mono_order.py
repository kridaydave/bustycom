"""The mono-window checks are order-independent, so run them both ways in one process.

D-30 was a cells root that one test left pointing at a temporary directory the
same test then removed: `test_mono_per_item` (10 tests) and `test_mono_window`
(13) each passed alone, and the run that failed only did so once a second build
came after the cleanup. Two processes, one file each, cannot see that; one
process running both can. Both orders run here, inside `./busty selftest`, so a
re-formed module-level cells root fails at the order that exposes it instead of
waiting for a suite reshuffle.

The count is asserted, not the exit code alone: a subprocess that collected no
tests exits 0 and would pass a check that only reads the return code.

Run with the other self-checks: ./busty selftest
"""

import os
import subprocess
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
FILES = ("harness.tests.test_mono_per_item", "harness.tests.test_mono_window")
RAN = 24


class MonoOrderTest(unittest.TestCase):
    def _run(self, modules):
        run = subprocess.run([sys.executable, "-m", "unittest", *modules],
                             cwd=ROOT, capture_output=True, text=True)
        tail = run.stdout[-2000:] + run.stderr[-2000:]
        self.assertEqual(run.returncode, 0, tail)
        self.assertIn("Ran %d tests" % RAN, run.stderr,
                      "both files must run in one process, not one file twice:\n" + tail)

    def test_per_item_then_window_in_one_process(self):
        self._run(FILES)

    def test_window_then_per_item_in_one_process(self):
        """The reverse order is the one the two fail in, so it is pinned separately."""
        self._run(tuple(reversed(FILES)))
