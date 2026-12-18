#!/usr/bin/env python3
"""A failed lane must print its reason, not only its exit code.

`gate_lanes.sh` reaped three lanes and printed `the compiler lane failed`, and that was
the whole evidence: the failing test's name was in the lane's log and nothing carried it
into the job summary. Two heads in one night were diagnosed by reproducing instead of by
reading — #1381's `compiler 101` only became legible when its 47-second build gave the
cause away by another route, and #1361's never was.

So the reporting lives in `lane_failure.py` and this is its test: a synthetic lane log
of each kind must yield the test's name and its assertion, a conformance record must
yield the row the gate refused, and an empty log must say so out loud rather than print
nothing (an empty log is what a lane that died before writing looks like — TBE-381).

  ./scripts/test_lane_failure.py           # unittest, exit 1 when the reporting loses a name
"""

import os
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import lane_failure as lf  # noqa: E402

COMPILER_LOG = """\
   Compiling busty-driver v0.1.0
    Finished `test` profile [unoptimized] target(s) in 0.01s
     Running unittests src/lib.rs (target/debug/deps/busty_codegen-1234)
running 1 test
test tests::a_dispatch_reads_a_slot ... FAILED

failures:

---- tests::a_dispatch_reads_a_slot stdout ----
thread 'tests::a_dispatch_reads_a_slot' panicked at crates/busty-codegen/src/lib.rs:16940:9:
the object is built from the value and the address of a table

failures:
    tests::a_dispatch_reads_a_slot

test result: FAILED. 59 passed; 1 failed; 0 ignored
"""

HARNESS_LOG = """\
test_a_case (test_conformance.WriteTest.test_a_case) ... FAIL

======================================================================
FAIL: test_a_case (test_conformance.WriteTest.test_a_case)
----------------------------------------------------------------------
AssertionError: 'refused' != 'passed'
"""

SHARD = {
    "cases": [
        {"case": "conformance/corpus/items/a.rs", "kind": "pass", "verdict": "refused"},
        {"case": "conformance/corpus/items/b.rs", "kind": "pass", "verdict": "passed"},
        {"case": "conformance/corpus/errors/c.rs", "kind": "refused", "verdict": "refused"},
    ]
}

UNION = {"problems": ["hashmap_struct_key.rs: exit Some(0), not 1"], "gate": {"reasons": []}}


class CompilerLane(unittest.TestCase):
    def reported(self):
        return lf.compiler_failures(COMPILER_LOG)

    def test_the_target_is_named(self):
        joined = "\n".join(self.reported())
        self.assertIn("unittests src/lib.rs", joined)

    def test_the_failing_test_is_named(self):
        joined = "\n".join(self.reported())
        self.assertIn("tests::a_dispatch_reads_a_slot", joined)

    def test_the_assertion_line_is_named(self):
        joined = "\n".join(self.reported())
        self.assertIn("the object is built from the value and the address of a table", joined)


class HarnessLane(unittest.TestCase):
    def test_the_python_failure_is_named(self):
        joined = "\n".join(lf.harness_failures(HARNESS_LOG))
        self.assertIn("test_a_case", joined)


class ConformanceLane(unittest.TestCase):
    def test_the_union_reason_is_named(self):
        with tempfile.TemporaryDirectory() as directory:
            with open(os.path.join(directory, "conformance-run.json"), "w", encoding="utf-8") as handle:
                handle.write(__import__("json").dumps(UNION))
            joined = "\n".join(lf.conformance_failures(directory))
        self.assertIn("hashmap_struct_key.rs: exit Some(0), not 1", joined)

    def test_a_pass_row_that_refused_is_named_and_a_passing_one_is_not(self):
        import json

        with tempfile.TemporaryDirectory() as directory:
            with open(os.path.join(directory, "conformance-shard-0.json"), "w", encoding="utf-8") as handle:
                handle.write(json.dumps(SHARD))
            joined = "\n".join(lf.conformance_failures(directory))
        self.assertIn("conformance/corpus/items/a.rs", joined)
        self.assertNotIn("conformance/corpus/items/b.rs", joined)
        self.assertNotIn("conformance/corpus/errors/c.rs", joined)


class TheCommandLine(unittest.TestCase):
    """The call `gate_lanes.sh` makes has to print the name, not only exit."""

    def test_prints_the_failing_test_and_its_assertion(self):
        import contextlib
        import io

        with tempfile.TemporaryDirectory() as directory:
            with open(os.path.join(directory, "lane-compiler.log"), "w", encoding="utf-8") as handle:
                handle.write(COMPILER_LOG)
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                code = lf.main(["compiler", "--dir", directory])
        printed = out.getvalue()
        self.assertEqual(code, 0)
        self.assertIn("tests::a_dispatch_reads_a_slot", printed)
        self.assertIn("the object is built from the value and the address of a table", printed)


class TheWiring(unittest.TestCase):
    """A reporter nothing calls is the defect again, one layer out."""

    def test_every_lane_asks_for_its_reason(self):
        with open(os.path.join(HERE, "gate_lanes.sh"), encoding="utf-8") as handle:
            script = handle.read()
        for lane in ("harness", "compiler", "conformance"):
            self.assertIn("why %s" % lane, script)


class AnEmptyLog(unittest.TestCase):
    def test_says_so_rather_than_printing_nothing(self):
        with tempfile.TemporaryDirectory() as directory:
            open(os.path.join(directory, "lane-compiler.log"), "w", encoding="utf-8").close()
            code = lf.main(["compiler", "--dir", directory])
        self.assertEqual(code, 1)


if __name__ == "__main__":
    unittest.main(verbosity=2)
