"""The citation check must fail on a bare external path, and must not on a named one.

`scripts/check_citations.py` exists because nine citations in this repository
pointed at documents in the Busting Bro drive — the programme plan and its
reports — as if they were in the tree. This test holds the rule non-vacuous: the tree at
this head resolves, a file that cites the drive document without saying where it
is fails, the same file with the drive named beside it passes, a drive named ten
lines away does not cover it, a path that does exist here never needs the
marker, and a tree with no citation in it fails rather than passing on nothing.

Run with the other self-checks: python3 -m unittest discover -s harness/tests
"""

import os
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "scripts"))

# Built from parts so this file's own fixtures are not citations the gate has to
# read: a test that spells out a ghost path would fail the check it tests.
PLAN = "plans/" + "rustc-memory-speed-plan.md"
M5 = "reports/" + "m5-flat-bundle.md"

import check_citations                      # noqa: E402


class CitationTest(unittest.TestCase):
    def scan_text(self, text, extra=None):
        tmp = tempfile.mkdtemp()
        with open(os.path.join(tmp, "NOTES.md"), "w") as f:
            f.write(text)
        for rel, body in (extra or {}).items():
            path = os.path.join(tmp, rel)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w") as f:
                f.write(body)
        return check_citations.scan(tmp, ["NOTES.md"] + list(extra or {}))

    def test_the_tree_at_this_head_resolves(self):
        problems, cited = check_citations.scan(ROOT)
        self.assertEqual(problems, [], f"{cited} citations checked")
        self.assertGreater(cited, 0, "the scan found no citation at all, so it proves nothing")

    def test_a_bare_external_path_fails(self):
        problems, _ = self.scan_text(f"This is U5 of `{PLAN}`.\n")
        self.assertEqual([p["path"] for p in problems], [PLAN])
        self.assertEqual(problems[0]["line"], 1)

    def test_the_same_path_named_beside_it_passes(self):
        problems, _ = self.scan_text(f"This is U5 of `{PLAN}` in the Busting Bro drive.\n")
        self.assertEqual(problems, [])

    def test_a_drive_named_further_away_does_not_cover_it(self):
        text = ("Notes about the Busting Bro drive, and other things, in a paragraph\n"
                "that goes on for a while so the marker and the citation are not\n"
                "neighbours any more, however the file is wrapped later on.\n"
                "\n"
                "Filler.\n" * 1 + f"Filler `{PLAN}`.\n")
        problems, _ = self.scan_text(text)
        self.assertEqual([p["path"] for p in problems], [PLAN])

    def test_a_tree_with_no_citation_at_all_fails(self):
        tmp = tempfile.mkdtemp()
        with open(os.path.join(tmp, "NOTES.md"), "w") as f:
            f.write("Nothing to see.\n")
        self.assertEqual(check_citations.scan(tmp, ["NOTES.md"]), ([], 0))
        run = subprocess.run([sys.executable,
                              os.path.join(ROOT, "scripts", "check_citations.py"),
                              "--root", tmp, "--text"], capture_output=True, text=True)
        self.assertEqual(run.returncode, 2, "an empty tree passed, so the gate proves nothing")
        self.assertIn("no citation was read", run.stdout)

    def test_the_absolute_drive_path_is_not_a_citation(self):
        problems, _ = self.scan_text(
            "See `~/.capy/drive/captain-busting-bro/reports/m6-k.md`.\n")
        self.assertEqual(problems, [])

    def test_a_path_that_exists_here_needs_no_marker(self):
        problems, _ = self.scan_text(
            "The flags live in `plans/rustc-flags.json`.\n",
            {"plans/rustc-flags.json": "{}\n"})
        self.assertEqual(problems, [])

    def test_a_wrapped_citation_is_covered_by_a_neighbouring_marker(self):
        problems, _ = self.scan_text(
            f"The plan's floor table (`{PLAN}`,\n"
            "\"What a streaming rewrite still has to hold at 1M\") is the one\n"
            "in the Busting Bro drive.\n")
        self.assertEqual(problems, [])

    def test_the_m5_report_is_caught_when_it_stands_alone(self):
        problems, _ = self.scan_text(f"The prototype for M5 (`{M5}`).\n")
        self.assertEqual([p["path"] for p in problems], [M5])


if __name__ == "__main__":
    unittest.main()
