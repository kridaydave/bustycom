#!/usr/bin/env python3
"""The tests for the pull-request-time refusal check (`scripts/refuse_freshness.py`).

The two incidents it exists for, both of which put a red on master after the pull
request had gone green:

  #456 added `corpus/crate/std_ffi_cstring.rs` as a `BUSTY002` refusal while #459
  landed the `CString` model (5a81886c);

  #422 added `corpus/fmt/char_width_refused.rs` as a `BUSTY002` refusal while #418
  landed the character leaf's own width (5ecf12ae).

So the tests are about the two things that decide whether it would have fired: which
rows get selected, and whether a stale row fails. The running itself is the ordinary
conformance rig and is exercised by that rig's own tests.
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


def git(repo, *args):
    subprocess.run(["git"] + list(args), cwd=repo, check=True, capture_output=True, text=True,
                   env=dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@e",
                            GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@e"))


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
    """The wiring: a stale row fails the run, a clean one passes, an untouched head is free."""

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
        self.real = freshness.stale_rows

    def tearDown(self):
        freshness.stale_rows = self.real
        self.area.cleanup()

    def args(self):
        binary = os.path.join(self.repo, "bustc")
        open(binary, "w").write("#!/bin/sh\n")
        return type("A", (), {"base": "master", "head": "HEAD", "repo": self.repo,
                              "master_bustc": binary})()

    def touch(self, body=REFUSE):
        path = os.path.join(self.repo, "conformance", "corpus", "crate", "row.rs")
        open(path, "w").write(body)
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-qm", "row")

    def test_a_head_that_touches_no_refuse_row_checks_nothing(self):
        freshness.stale_rows = lambda *a: self.fail("it should not have run the rig")
        self.touch(PASS)
        out = freshness.payload(self.args())
        self.assertTrue(out["ok"])
        self.assertEqual(out["checked"], [])
        self.assertEqual(out["stale"], [])

    def test_a_stale_row_fails_and_names_the_case(self):
        freshness.stale_rows = lambda rows, repo, binary: [
            {"case": "conformance/corpus/crate/row.rs", "stdout": "3\n", "exit": 0}]
        self.touch()
        out = freshness.payload(self.args())
        self.assertFalse(out["ok"])
        self.assertIn("conformance/corpus/crate/row.rs", out["detail"])
        self.assertIn("make it a `pass` row", out["detail"])

    def test_a_row_master_still_refuses_passes(self):
        freshness.stale_rows = lambda rows, repo, binary: []
        self.touch()
        out = freshness.payload(self.args())
        self.assertTrue(out["ok"])
        self.assertEqual(out["checked"], ["conformance/corpus/crate/row.rs"])
        self.assertIn("master still refuses", out["detail"])

    def test_a_missing_binary_is_bad_input(self):
        self.touch()
        code = freshness.main(["--master-bustc", os.path.join(self.repo, "nope")])
        self.assertEqual(code, 1)


class TheLabelMeansOneThing(unittest.TestCase):
    """`heavy` buys the whole ladder *and* the deeper bar sweep, or it means nothing.

    It reached both until the ladder was narrowed for pull requests and only the
    four bar variables kept it (found in #465's review, BUST-271): a label that
    starts a run and changes one of the two things it names is a label whose
    meaning has to be re-derived from the YAML by whoever reads it next.
    """

    WORKFLOW = os.path.join(freshness.ROOT, ".github", "workflows", "busty.yml")

    def setUp(self):
        with open(self.WORKFLOW) as handle:
            self.text = handle.read()

    def test_the_tier_sweep_asks_for_the_whole_ladder_under_heavy(self):
        # `HEAD_TIERS` is the bar sweep's variable, not the ladder's: anchored so the
        # test cannot pass on the bar sweep's `heavy` while the ladder lost it.
        self.assertRegex(self.text, r"(?<![_A-Z])TIERS: \$\{\{[^}\n]*labels\.\*\.name, 'heavy'[^}\n]*'10k'")

    def test_the_bar_sweep_keeps_its_four_variables(self):
        for name in ("HEAD_TIERS", "PORTABLE_RUNGS", "REPS", "WARMUP"):
            self.assertRegex(self.text, r"%s: \$\{\{[^}]*'heavy'" % name)

    def test_the_label_starts_a_run(self):
        self.assertIn("labeled", self.text)
        self.assertIn("unlabeled", self.text)


if __name__ == "__main__":
    unittest.main()
