"""The mono-window cells root has no lifetime, and both checks share one process.

D-30 was `cannot read .../cells-tier-1000000.json` after a build whose cells
directory `tempfile` had already removed. The root was the module constant `EXP`:
`agree()` rebound it to the fresh directory it was handed, and the tests rebound
it to their temporary copies, so the next build on that module resolved its lookup
against a path whose owner had deleted it. `build()` and `tier_row()` now take the
directory as an argument, and the first test here runs the in-process sequence
that used to fail: compare against a fresh copy, delete the copy, build again.

The second pair runs `test_mono_per_item` and `test_mono_window` in one process,
in both orders — the co-residence shape the report described. A fresh module per
test means these two cases cannot catch the leak on their own; the lifetime tests
above are what red on the old shape. The expected count is derived from the loaded
suites, and each file must collect something, so an emptied file cannot pass by
shrinking the total.

Run with the other self-checks: ./busty selftest
"""

import contextlib
import importlib.util
import io
import json
import os
import subprocess
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)

from harness.tests import scratch  # noqa: E402

EXP = os.path.join(ROOT, "experiments", "mono-window")
CELLS = ("cells-12k.json", "cells-types.json", "cells-types5.json",
         "cells-tier-250000.json", "cells-tier-500000.json", "cells-tier-1000000.json")
FILES = ("harness.tests.test_mono_per_item", "harness.tests.test_mono_window")


def _module():
    spec = importlib.util.spec_from_file_location(
        "mono_split_order", os.path.join(EXP, "scripts", "split.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _committed():
    with open(os.path.join(EXP, "split.json")) as f:
        return json.load(f)


def _fresh(tmp):
    for name in CELLS:
        scratch.copy_whole(os.path.join(EXP, name), os.path.join(tmp, name))


class CellsRootLifetimeTest(unittest.TestCase):
    def test_a_fresh_comparison_does_not_leave_its_directory_on_the_module(self):
        """D-30, in process: `agree()` must not outlive the directory it was handed."""
        mod = _module()
        committed = _committed()
        with scratch.scratch() as fresh:
            _fresh(fresh)
            result = mod.agree(fresh, committed, [250000])
            self.assertTrue(result["checked"], "the comparison checked nothing, so nothing was pinned")
            self.assertEqual(result["failed"], [], "a faithful copy must agree with the record")
        self.assertEqual(mod.build(), committed,
                         "a build after the fresh directory was removed read the cells from "
                         "the directory the comparison handed in — D-30")

    def test_a_missing_directory_outside_the_tree_names_itself(self):
        """The D-30 message has to say which directory it missed, not eight `../`."""
        mod = _module()
        with scratch.scratch() as gone:
            missing = os.path.join(gone, "not-a-run")
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                with self.assertRaises(SystemExit):
                    mod.build(missing)
        message = err.getvalue()
        self.assertIn("cannot read " + missing + "/cells-12k.json", message,
                      "the message must name the file and directory missed, not the OSError's echo")
        self.assertNotIn("..", message)

    def test_a_truncated_cells_artifact_names_its_size(self):
        """`cannot read …: Expecting value` is one sentence for three different disks.

        A starved lane died on this reader and the refusal named the file and no size, so
        a reader could not tell an artifact its own lane was still writing from one that
        had been deleted — the difference between a full tmpfs under a concurrent shard
        and a directory some other owner removed. The bytes on disk are what separates
        them, so the bytes are what the refusal says.
        """
        mod = _module()
        with scratch.scratch() as cells:
            _fresh(cells)
            path = os.path.join(cells, "cells-tier-1000000.json")
            whole = os.path.getsize(path)
            with open(path, "r+") as f:
                f.truncate(whole // 2)
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                with self.assertRaises(SystemExit):
                    mod.build(cells)
        message = err.getvalue()
        self.assertIn(path, message, "the refusal must name the file it could not read")
        self.assertIn("%d bytes" % (whole // 2), message,
                      "the refusal must say how many bytes were there: a short artifact and "
                      "an absent one are different defects")
        self.assertIn("truncated", message)

    def test_a_read_that_is_one_poll_short_is_retried_before_it_refuses(self):
        """A staging copy one write old is not a corrupted artifact.

        The reader retries once, which is what stops a lane that reads a copy another
        process has just renamed into place from reporting the rename as a defect.
        """
        mod = _module()
        real = mod.json
        calls = {"n": 0}
        with scratch.scratch() as cells:
            _fresh(cells)
            path = os.path.join(cells, "cells-tier-250000.json")

            class ShortOnce:
                def load(self, handle):
                    calls["n"] += 1
                    if calls["n"] == 1:
                        raise json.JSONDecodeError("short read", "", 0)
                    return real.load(handle)

                def __getattr__(self, name):
                    return getattr(real, name)

            mod.json = ShortOnce()
            try:
                data = mod.load(path)
            finally:
                mod.json = real
        self.assertEqual(calls["n"], 2, "the reader did not retry exactly once")
        self.assertIn("arms", data, "the retry did not return the artifact it read")

    def test_an_empty_cells_argument_is_bad_input_not_a_default(self):
        mod = _module()
        self.assertEqual(mod.main(["--cells", ""]), 2, "an empty --cells fell through to the default")
        self.assertEqual(mod.main(["--agrees", os.path.join(EXP, "split.json"), "--rungs", "250000"]), 2,
                         "--agrees without --cells compared the record with itself")


class MonoOrderTest(unittest.TestCase):
    def _expected(self):
        loader = unittest.TestLoader()
        counts = {name: loader.loadTestsFromName(name).countTestCases() for name in FILES}
        for name, ran in counts.items():
            self.assertGreater(ran, 0, "%s collected no tests, so the total would shrink" % name)
        return sum(counts.values())

    def _run(self, modules):
        run = subprocess.run([sys.executable, "-m", "unittest", *modules],
                             cwd=ROOT, capture_output=True, text=True)
        tail = run.stdout[-2000:] + run.stderr[-2000:]
        self.assertEqual(run.returncode, 0, tail)
        self.assertIn("Ran %d tests" % self._expected(), run.stderr,
                      "both files must run in one process, not one file twice:\n" + tail)

    def test_per_item_then_window_in_one_process(self):
        self._run(FILES)

    def test_window_then_per_item_in_one_process(self):
        self._run(tuple(reversed(FILES)))
