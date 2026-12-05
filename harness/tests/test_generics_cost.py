"""The generics-cost page is a published block, so it is checked like one.

`experiments/generics-cost/README.md` renders every figure it publishes from
`results/`, and `derive.py --check` re-derives that block and fails on any drift.
Nothing ran it before: `derive.py` is not a CLI the repository invokes and the
page had no test, so "re-derived on every check" was a sentence about nothing.
This test is the gate — `./busty selftest` discovers `harness/tests`, and every
CI job needs the selftest job.

The three failures that matter, each driven here on a copy so the committed
record is never touched:

* a published number edited in the page must fail the check (the block is empty
  coverage otherwise);
* a pooled ratio edited in `summary.json` without its rows must fail (the pool is
  checked against the rows it was pooled from, not just read);
* a missing artifact must fail rather than skip (a figure with no file behind it
  is the defect the directory exists to close).

Run with the other self-checks: ./busty selftest
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
EXP = os.path.join(ROOT, "experiments", "generics-cost")
KEEP = ("derive.py", "report.py", "README.md", "results/raw.jsonl", "results/summary.json",
        "results/generics-cost.json", "results/inspection.json",
        "results/reproduce-2026-12-05/summary.json")
PAGE = os.path.join(ROOT, "docs", "e1-dictionary-cost.md")


def run(exp, *args, script="derive.py", page=None):
    argv = [sys.executable, os.path.join(exp, script), *args]
    if page:
        argv += ["--out", page]
    got = subprocess.run(argv, capture_output=True, text=True)
    return got.returncode, got.stdout + got.stderr


class GenericsCostTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="generics-cost-")
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.copy = os.path.join(self.tmp, "experiments", "generics-cost")
        for name in KEEP:
            dest = os.path.join(self.copy, name)
            os.makedirs(os.path.dirname(dest), exist_ok=True)
            shutil.copy2(os.path.join(EXP, name), dest)

    def edit(self, name, old, new):
        path = os.path.join(self.copy, name)
        with open(path) as fh:
            text = fh.read()
        self.assertIn(old, text, f"{name} does not carry {old!r}")
        with open(path, "w") as fh:
            fh.write(text.replace(old, new, 1))

    def test_the_committed_page_rederives_from_its_artifacts(self):
        code, out = run(self.copy, "--check")
        self.assertEqual(code, 0, out)

    def test_mutate_proves_the_check_can_fail(self):
        code, out = run(self.copy, "--check", "--mutate")
        self.assertEqual(code, 0, out)
        self.assertIn('"mutate": true', out)

    def test_one_edited_published_number_fails_the_check(self):
        with open(os.path.join(self.copy, "README.md")) as fh:
            page = fh.read()
        house = [line for line in page.splitlines() if line.startswith("| A/proc | sum |")]
        self.assertEqual(len(house), 1, "the A/proc sum row is the one this test edits")
        old = house[0].split("|")[3].strip()
        new = f"{float(old.split()[0]) + 0.5:.2f}" + old[len(old.split()[0]):]
        self.edit("README.md", house[0], house[0].replace(old, new, 1))
        code, out = run(self.copy, "--check")
        self.assertEqual(code, 2, out)
        self.assertIn("not the ones the artifacts give", out)

    def test_a_pooled_ratio_that_its_rows_do_not_give_is_an_error(self):
        path = os.path.join(self.copy, "results", "summary.json")
        with open(path) as fh:
            summary = json.load(fh)
        summary["ratios"]["A/proc/k0/dict"]["median"] += 0.01
        with open(path, "w") as fh:
            json.dump(summary, fh)
        code, out = run(self.copy, "--check")
        self.assertEqual(code, 2, out)
        self.assertIn("raw.jsonl derives", out)

    def test_a_missing_artifact_is_a_failure_not_a_skip(self):
        os.remove(os.path.join(self.copy, "results", "inspection.json"))
        code, out = run(self.copy, "--check")
        self.assertEqual(code, 2, out)
        self.assertIn("missing artifact", out)

    def test_the_published_page_rederives_from_the_artifacts(self):
        code, out = run(self.copy, "--check", script="report.py", page=PAGE)
        self.assertEqual(code, 0, out)
        code, out = run(self.copy, "--check", "--mutate", script="report.py", page=PAGE)
        self.assertEqual(code, 0, out)
        self.assertIn('"mutate": true', out)

    def test_an_edited_page_cell_fails_and_an_edited_artifact_fails(self):
        """Both directions: the page cannot move alone, and neither can the artifact."""
        with open(PAGE) as fh:
            page = fh.read()
        house = [line for line in page.splitlines()
                 if line.startswith("| A/proc — transform only | sum |")]
        self.assertEqual(len(house), 1, "the A/proc sum row is the one this test edits")
        cells = house[0].split("|")
        cells[4] = " 2.41 [2.25, 2.56] "
        edited = page.replace(house[0], "|".join(cells), 1)
        copy = os.path.join(self.tmp, "page.md")
        with open(copy, "w") as fh:
            fh.write(edited)
        code, out = run(self.copy, "--check", script="report.py", page=copy)
        self.assertEqual(code, 2, out)
        self.assertIn("not the ones the artifacts give", out)

        with open(copy, "w") as fh:
            fh.write(page)
        path = os.path.join(self.copy, "results", "summary.json")
        with open(path) as fh:
            summary = json.load(fh)
        summary["ratios"]["A/proc/k0/dict"]["median"] += 0.01
        with open(path, "w") as fh:
            json.dump(summary, fh)
        code, out = run(self.copy, "--check", script="report.py", page=copy)
        self.assertEqual(code, 2, out)
        self.assertIn("raw.jsonl derives", out)

    def test_two_arms_with_different_digests_are_an_error(self):
        """The page says every arm produced the same bytes; a set that holds two values must fail."""
        path = os.path.join(self.copy, "results", "raw.jsonl")
        with open(path) as fh:
            recs = [json.loads(line) for line in fh if line.strip()]
        for rec in recs:
            if rec["kind"] == "timing" and rec["stage"] == "B/mix":
                rec["digest"] += 1
                break
        with open(path, "w") as fh:
            fh.write("\n".join(json.dumps(r) for r in recs) + "\n")
        code, out = run(self.copy, "--check")
        self.assertEqual(code, 2, out)
        self.assertIn("different digests", out)

    def test_the_build_record_carries_the_sha_it_was_measured_at(self):
        with open(os.path.join(EXP, "results", "inspection.json")) as fh:
            inspect = json.load(fh)
        self.assertIn("head", inspect["run"])
        self.assertIn("rounds", inspect["run"])
        self.assertIn("only-dyn", inspect["vector_whole_binary"])


if __name__ == "__main__":
    unittest.main()
