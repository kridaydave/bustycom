#!/usr/bin/env python3
"""The head-to-head harness's own tests: a stop is named, or it is a failure.

`scripts/head_to_head.py` has three ways to end an arm without a measurement, and
before this file they were two: "refused" covered both a compiler that said no and
a compiler that was killed before it could say anything. Master read that collapse
as a defect: at the 100k tier `bustc` was stopped at the 1800 s input wall with an
empty stderr and the row said `refused: no diagnostic`, which looks exactly like a
compiler that died silently (it was still compiling). The opposite fixes hang off
telling them apart -- a bigger wall, or a bug hunt -- so each one is pinned here
against a real child process, not a mocked record:

- a process killed by a signal from outside is named (`SIGKILL`), and the row is
  not reported as silence;
- this harness's own wall is a `timeout` row carrying the wall and the peak it had
  reached, never `refused`, and it does not poison the rungs after it;
- a crash signal (SIGSEGV here) is a failure, because a crash is not a refusal;
- a process that exits non-zero with an empty stderr is a failure -- the class the
  100k row was mistaken for, tested on its own, not just on that instance;
- a death that printed something that is not an error line is a failure and the
  text is quoted, because that is the shape a failed allocation leaves;
- a named refusal (`error[BUSTY002]`) still passes, so the gate did not simply
  become stricter about everything;
- the gate is wired into the lane every merge waits on.

  python3 scripts/test_head_to_head.py -v
"""

import os
import sys
import tempfile
import textwrap
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
LANES = os.path.join(HERE, "gate_lanes.sh")
sys.path.insert(0, HERE)

import head_to_head as h2h  # noqa: E402


def _write(directory, name, body, interpreter="/bin/sh"):
    path = os.path.join(directory, name)
    with open(path, "w") as f:
        f.write("#!%s\n%s" % (interpreter, textwrap.dedent(body)))
    os.chmod(path, 0o755)
    return path


def _python(directory, name, body):
    """A fake compiler that is a Python process, so its peak is a real few MB."""
    return _write(directory, name, body, interpreter="/usr/bin/env python3")


def _case(directory, tag):
    """The minimum an entry needs for `measure` to run it twice through both arms."""
    src = os.path.join(directory, tag)
    os.makedirs(os.path.join(src, "src"), exist_ok=True)
    path = os.path.join(src, "src", "lib.rs")
    with open(path, "w") as f:
        f.write("pub fn probe(v: u64) -> u64 { v }\n")
    return {"name": tag, "kind": "portable", "label": tag, "lines": 1, "files": 1,
            "dir": src, "path": path, "sha256": "0" * 64, "edition": "2024"}


class StopClassification(unittest.TestCase):
    """Everything here runs a real child: sweep -> measure -> gate, then the render."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp = self._tmp.name
        self.out = os.path.join(self.tmp, "out")
        self.ok = _python(self.tmp, "ok", "import sys\nsys.exit(0)\n")

    def tearDown(self):
        self._tmp.cleanup()

    def measure(self, entries, bustc, reps=2, timeout=30.0):
        return h2h.measure(entries, bustc, reps, 0, self.out, timeout, 0, None,
                           rustc=self.ok)

    def text_of(self, rows):
        return h2h._text({"rows": rows, "summary": h2h.summary_of(rows)})

    def test_a_silent_exit_is_a_failure_not_a_refusal(self):
        """The class the 100k row was mistaken for: exit 1, nothing on stderr."""
        bustc = _write(self.tmp, "silent", "exit 1\n")
        rows = self.measure([_case(self.tmp, "silent-case")], bustc)
        self.assertEqual(rows[0]["status"], "refused")
        self.assertIsNone(rows[0]["refused"]["first_error"])
        self.assertEqual(rows[0]["refused"]["stderr_bytes"], 0)
        problems = h2h.gate(rows)
        self.assertTrue(any("dies silently" in p for p in problems), problems)

    def test_a_kill_from_outside_is_named_and_is_not_reported_as_silence(self):
        bustc = _write(self.tmp, "killed", "kill -9 $$\n")
        rows = self.measure([_case(self.tmp, "killed-case")], bustc, reps=1)
        stop = rows[0]["refused"]
        self.assertEqual(rows[0]["status"], "refused")
        self.assertEqual(stop["exit"], -9)
        self.assertEqual(stop["signal"], "SIGKILL")
        self.assertEqual(stop["stderr_bytes"], 0)
        # The kernel's word is the diagnostic: an outside kill is named, not silent.
        self.assertEqual(h2h.gate(rows), [])
        self.assertIn("SIGKILL", self.text_of(rows))

    def test_a_crash_signal_is_a_failure(self):
        bustc = _python(self.tmp, "crash",
                        "import os, signal\nos.kill(os.getpid(), signal.SIGSEGV)\n")
        rows = self.measure([_case(self.tmp, "crash-case")], bustc, reps=1)
        self.assertEqual(rows[0]["refused"]["signal"], "SIGSEGV")
        problems = h2h.gate(rows)
        self.assertTrue(any("SIGSEGV" in p and "crash" in p for p in problems), problems)

    def test_a_death_with_only_non_error_text_is_a_failure_and_is_quoted(self):
        """An allocation failure prints a line the error regex does not match."""
        bustc = _write(self.tmp, "alloc",
                       "printf 'memory allocation of 32 bytes failed\\n' >&2\nexit 101\n")
        rows = self.measure([_case(self.tmp, "alloc-case")], bustc, reps=1)
        problems = h2h.gate(rows)
        self.assertTrue(any("memory allocation of 32 bytes failed" in p for p in problems),
                        problems)

    def test_the_harness_wall_is_a_named_timeout(self):
        bustc = _write(self.tmp, "slow", "sleep 30\n")
        rows = self.measure([_case(self.tmp, "slow-case")], bustc, reps=1, timeout=1.0)
        row = rows[0]
        self.assertEqual(row["status"], "timeout")
        self.assertTrue(row["timeout"]["timed_out"])
        self.assertGreaterEqual(row["timeout"]["wall_ms"], 1000)
        self.assertIsNotNone(row["timeout"]["peak_before_timeout_mb"])
        self.assertIsNone(row["ratio"])
        self.assertTrue(row["arms"]["bustc"]["partial"])
        # A named wall is a diagnostic, so the lane stays green and says why.
        self.assertEqual(h2h.gate(rows), [])
        text = self.text_of(rows)
        self.assertIn("input wall", text)
        self.assertNotIn("no diagnostic", text)
        self.assertIn("timeout", h2h.render({"rows": rows, "summary": h2h.summary_of(rows)}))

    def test_a_timeout_does_not_poison_the_rows_after_it(self):
        bustc = _write(self.tmp, "case-by-case",
                       'case "$*" in *slow*) sleep 30;; esac\nexit 0\n')
        entries = [_case(self.tmp, "slow"), _case(self.tmp, "fast")]
        rows = h2h.measure(entries, bustc, 2, 0, self.out, 1.0, 0, None, rustc=self.ok)
        self.assertEqual([r["status"] for r in rows], ["timeout", "measured"])
        self.assertEqual(h2h.gate(rows), [])
        self.assertIsNotNone(rows[1]["arms"]["bustc"]["median_mb"])

    def test_a_named_refusal_still_passes(self):
        bustc = _write(self.tmp, "refuse",
                       "printf 'error[BUSTY002]: a construct this compiler does not "
                       "read\\n' >&2\nexit 1\n")
        rows = self.measure([_case(self.tmp, "refuse-case")], bustc, reps=1)
        self.assertEqual(rows[0]["refused"]["busty_codes"], ["BUSTY002"])
        self.assertEqual(h2h.gate(rows), [])

    def test_an_empty_plan_is_a_failure(self):
        self.assertEqual(h2h.gate([]), ["no input resolved: nothing was measured"])

    def test_shell_style_exit_codes_are_not_signals(self):
        self.assertEqual(h2h._signal_name(-9), "SIGKILL")
        self.assertEqual(h2h._signal_name(-15), "SIGTERM")
        self.assertIsNone(h2h._signal_name(137))  # 128 + 9, a status a shell reported
        self.assertIsNone(h2h._signal_name(1))
        self.assertIsNone(h2h._signal_name(None))

    def test_only_a_measurement_maps_to_measured(self):
        """`shape_peak` and `retention_probe` had their own maps, both defaulting
        an unknown outcome to `measured`, so a rung stopped at the wall went into
        their slopes with a partial peak."""
        self.assertEqual(h2h.status_of("measured"), "measured")
        self.assertEqual(h2h.status_of("timeout"), "timeout")
        for outcome in ("refused", "failed", "budget", "timed_out", None, ""):
            self.assertNotEqual(h2h.status_of(outcome), "measured", outcome)


class LaneWiring(unittest.TestCase):
    def test_the_gate_runs_in_the_lane_every_merge_waits_on(self):
        with open(LANES) as f:
            lanes = f.read()
        harness_lane = lanes.split("harness() {", 1)[1].split("}", 1)[0]
        self.assertIn("scripts/test_head_to_head.py", harness_lane)


if __name__ == "__main__":
    unittest.main()
