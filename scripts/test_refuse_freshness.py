#!/usr/bin/env python3
"""The tests for the pull-request-time refusal check (`scripts/refuse_freshness.py`).

Two things decide whether that check is worth having, and each gets its own cases:

* **which rows it selects** — the `refuse` rows a head adds or changes, and nothing
  else; and
* **what it concludes about them** — `stale` only when master's program is the one
  the case demands *and* a leak oracle finds nothing. The branch that matters is the
  one that is not "master builds it": BUST-262's `LinkedList` shapes compile on
  master, print the right bytes, and lose 2 bytes, so the refusal is correct and a
  check that asked only "does it build" would fail a PR for being right.

The running is the ordinary conformance rig and is exercised by that rig's own tests.
"""

import os
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import refuse_freshness as freshness  # noqa: E402

REFUSE = """// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\\n"
// exit = 0
//
// the surface is absent
// ---
fn main() { println!("3"); }
"""

PASS = """// kind = "pass"
// stdout = "3\\n"
// exit = 0
// ---
fn main() { println!("3"); }
"""

CASE = {"path": "conformance/corpus/crate/row.rs", "expect_stdout": "3\n", "expect_exit": 0}


def git(repo, *args):
    subprocess.run(["git"] + list(args), cwd=repo, check=True, capture_output=True, text=True,
                   env=dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@e",
                            GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@e"))


def probed(**overrides):
    """What master's binary did, as `probe()` reports it, with the clean case as the base."""
    out = {"builds": True, "build_status": "built", "refused": False, "stdout": "3\n", "exit": 0,
           "leaks": 0, "oracle": "auto", "oracle_ran": True}
    out.update(overrides)
    return out


class Declared(unittest.TestCase):
    def test_a_refuse_header_is_selected(self):
        with tempfile.TemporaryDirectory() as area:
            path = os.path.join(area, "case.rs")
            open(path, "w").write(REFUSE)
            self.assertTrue(freshness.declared_refuse(path))

    def test_a_pass_header_is_not(self):
        with tempfile.TemporaryDirectory() as area:
            path = os.path.join(area, "case.rs")
            open(path, "w").write(PASS)
            self.assertFalse(freshness.declared_refuse(path))

    def test_the_marker_after_the_header_is_not_a_declaration(self):
        """A `pass` case may mention `// kind = "refuse"` in its prose; the header is the claim."""
        with tempfile.TemporaryDirectory() as area:
            path = os.path.join(area, "case.rs")
            open(path, "w").write(PASS.replace("// ---", '// this used to be kind = "refuse"\n// ---'))
            self.assertFalse(freshness.declared_refuse(path))

    def test_a_missing_file_is_not_a_declaration(self):
        self.assertFalse(freshness.declared_refuse("/nonexistent/case.rs"))


class Selection(unittest.TestCase):
    def setUp(self):
        self.area = tempfile.TemporaryDirectory()
        self.repo = self.area.name
        os.makedirs(os.path.join(self.repo, "conformance", "corpus", "crate"))
        git(self.repo, "init", "-q")
        open(os.path.join(self.repo, "README"), "w").write("x")
        git(self.repo, "add", "README")
        git(self.repo, "commit", "-qm", "root")
        git(self.repo, "branch", "-m", "master")
        git(self.repo, "checkout", "-q", "-b", "topic")

    def tearDown(self):
        self.area.cleanup()

    def write(self, name, body):
        path = os.path.join(self.repo, "conformance", "corpus", "crate", name)
        open(path, "w").write(body)
        return os.path.join("conformance", "corpus", "crate", name)

    def test_only_the_refuse_rows_are_selected(self):
        self.write("a_refuse.rs", REFUSE)
        self.write("b_pass.rs", PASS)
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-qm", "two rows")
        rows = freshness.changed_rows("master", "HEAD", self.repo)
        self.assertEqual(sorted(rows), ["conformance/corpus/crate/a_refuse.rs",
                                        "conformance/corpus/crate/b_pass.rs"])
        self.assertEqual(freshness.selected(rows, self.repo),
                         ["conformance/corpus/crate/a_refuse.rs"])

    def test_a_deleted_row_is_not_selected(self):
        path = self.write("gone.rs", REFUSE)
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-qm", "row")
        os.remove(os.path.join(self.repo, path))
        git(self.repo, "commit", "-qam", "delete it")
        self.assertEqual(freshness.selected(freshness.changed_rows("master", "HEAD", self.repo),
                                            self.repo), [])


class Verdict(unittest.TestCase):
    """One case per branch of the decision, because a gate with only a happy path is
    how the first version of this check shipped asking a question it could not answer."""

    def judge(self, oracle="auto", **overrides):
        return freshness.judge(dict(CASE), probed(**overrides), oracle)

    def test_master_builds_it_cleanly_and_matches_the_case_is_stale(self):
        out = self.judge()
        self.assertEqual(out["verdict"], "stale")
        self.assertIn("promote the row to `pass`", out["why"])

    def test_master_still_refuses_it_stands(self):
        out = self.judge(builds=False, build_status="refused", stdout=None, exit=None)
        self.assertEqual(out["verdict"], "stands")
        self.assertIn("does not build it (refused)", out["why"])

    def test_master_builds_it_and_it_dies_stands(self):
        out = self.judge(exit=-6, stdout="")
        self.assertEqual(out["verdict"], "stands")
        self.assertIn("dies (exit -6)", out["why"])

    def test_master_builds_it_and_prints_other_bytes_stands(self):
        """The shape builds and is wrong: the row is a bug report, not a stale record."""
        out = self.judge(stdout="4\n")
        self.assertEqual(out["verdict"], "stands")
        self.assertIn("prints '4\\n' with exit 0", out["why"])

    def test_master_builds_it_and_leaks_stands(self):
        """BUST-262: the LinkedList shapes compile, print the right bytes and lose memory."""
        out = self.judge(leaks=2)
        self.assertEqual(out["verdict"], "stands")
        self.assertIn("loses 2 bytes", out["why"])

    def test_an_invalid_access_stands_even_with_no_leak_line(self):
        out = self.judge(invalid=True)
        self.assertEqual(out["verdict"], "stands")
        self.assertIn("invalid access", out["why"])

    def test_the_head_arm_is_reported_beside_masters_verdict(self):
        """A row neither compiler refuses is a different message, not a different verdict."""
        out = self.judge(head_builds=True, head_compiler="def")
        self.assertEqual(out["verdict"], "stale")
        self.assertIn("this head's own compiler (def) builds it too", out["why"])

    def test_a_valgrind_that_cannot_start_is_undecided_not_stale(self):
        """The bug BUST-289 found: exit 1 reads as `leaks is None`, which meant "clean".

        `failed to start tool 'memcheck'` -- a denied ptrace or a VEX failure -- exits 1
        and prints no loss line, so `code is not None` called it a reading. A 4,096-byte
        leak then read STALE, which tells a worker to promote the leaking program to a
        `pass` row: the gate would block the refusal it exists to protect *and* put the
        leak in the corpus. Only 0 and 99 are readings.
        """
        self.assertEqual([freshness.oracle_ran(code) for code in (None, 1, 137)],
                         [False, False, False])
        self.assertEqual([freshness.oracle_ran(code) for code in (0, 99)], [True, True])

    def test_no_oracle_is_undecided_not_stale(self):
        """Without valgrind a program that looks right and leaks cannot be told apart."""
        out = self.judge(oracle_ran=False, leaks=None)
        self.assertEqual(out["verdict"], "undecided")
        self.assertIn("no leak oracle", out["why"])

    def test_oracle_off_says_so_in_the_payload_not_in_silence(self):
        out = self.judge(oracle="off", oracle_ran=False, leaks=None)
        self.assertEqual(out["verdict"], "stale")


class EndToEnd(unittest.TestCase):
    def setUp(self):
        self.area = tempfile.TemporaryDirectory()
        self.repo = self.area.name
        os.makedirs(os.path.join(self.repo, "conformance", "corpus", "crate"))
        git(self.repo, "init", "-q")
        open(os.path.join(self.repo, "README"), "w").write("x")
        git(self.repo, "add", "README")
        git(self.repo, "commit", "-qm", "root")
        git(self.repo, "branch", "-m", "master")
        git(self.repo, "checkout", "-q", "-b", "topic")

    def tearDown(self):
        self.area.cleanup()

    def args(self, oracle="auto"):
        binary = os.path.join(self.repo, "bustc")
        open(binary, "w").write("#!/bin/sh\n")
        return type("A", (), {"base": "master", "head": "HEAD", "repo": self.repo,
                              "master_bustc": binary, "leak_oracle": oracle})()

    def touch(self, body=REFUSE):
        open(os.path.join(self.repo, "conformance", "corpus", "crate", "row.rs"), "w").write(body)
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-qm", "row")

    def test_a_head_that_touches_no_refuse_row_checks_nothing(self):
        self.touch(PASS)
        out = freshness.payload(self.args())
        self.assertTrue(out["ok"])
        self.assertEqual(out["checked"], [])
        self.assertEqual(out["rows"], [])

    def test_a_missing_binary_is_bad_input(self):
        self.touch()
        self.assertEqual(freshness.main(["--master-bustc", os.path.join(self.repo, "nope")]), 1)

    def test_require_without_valgrind_refuses_to_run(self):
        self.touch()
        original = freshness.valgrind
        freshness.valgrind = lambda: None
        try:
            self.assertEqual(freshness.main(["--master-bustc", os.path.join(self.repo, "bustc"),
                                             "--leak-oracle", "require"]), 1)
        finally:
            freshness.valgrind = original


if __name__ == "__main__":
    unittest.main()
