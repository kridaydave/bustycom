"""The citation check must fail on a bare external path, and must not on a named one.

`scripts/check_citations.py` exists because seven citations in this repository
pointed at `plans/rustc-memory-speed-plan.md` or `reports/*.md`, none of which
has ever been in the tree. This test holds the rule non-vacuous: the tree at
this head resolves, a file that cites the drive document without saying where it
is fails, the same file with the drive named passes, and a path that does exist
here never needs the marker.

Run with the other self-checks: python3 -m unittest discover -s harness/tests
"""

import os
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "scripts"))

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
        problems, _ = self.scan_text("This is U5 of `plans/rustc-memory-speed-plan.md`.\n")
        self.assertEqual([p["path"] for p in problems], ["plans/rustc-memory-speed-plan.md"])
        self.assertEqual(problems[0]["line"], 1)

    def test_the_same_path_named_as_the_drive_passes(self):
        problems, _ = self.scan_text(
            "This is U5 of `plans/rustc-memory-speed-plan.md` in the Busting Bro drive.\n")
        self.assertEqual(problems, [])

    def test_the_absolute_drive_path_is_not_a_citation(self):
        problems, _ = self.scan_text(
            "See `~/.capy/drive/captain-busting-bro/reports/m6-k.md`.\n")
        self.assertEqual(problems, [])

    def test_a_path_that_exists_here_needs_no_marker(self):
        problems, _ = self.scan_text(
            "The flags live in `plans/rustc-flags.json`.\n",
            {"plans/rustc-flags.json": "{}\n"})
        self.assertEqual(problems, [])

    def test_the_file_marker_covers_a_wrapped_citation(self):
        problems, _ = self.scan_text(
            "The plan's floor table (`plans/rustc-memory-speed-plan.md`,\n"
            "\"What a streaming rewrite still has to hold at 1M\") is the one\n"
            "in the Busting Bro drive.\n")
        self.assertEqual(problems, [])


if __name__ == "__main__":
    unittest.main()
