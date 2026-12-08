#!/usr/bin/env python3
"""Tests that scripts/std_inventory/analyze.py's gates fail when they must.

Three properties, the ones a report-rendering gate can get wrong:

  * a page rendered from a fixture matches itself under --check;
  * editing one published number makes --check exit 2 (the gate has teeth);
  * an inventory with no crate in the census exits 2 (a gate must fail on an
    empty plan, never pass a page rendered from nothing).

The fixture is synthetic and small on purpose: it is above the script's own
"too small to be this tree" floor (100 items, 10 crates) and nothing else.
"""
import json
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ANALYZE = os.path.join(HERE, "std_inventory", "analyze.py")
TEMPLATE = os.path.join(HERE, "std_inventory", "template.md")

CRATES = 12
PER = 10


def fixture(root):
    counts, census = {}, {"crates": [], "provenance": {}}
    for c in range(CRATES):
        name = f"crate{c}"
        items = {f"std::mem::f{c}_{i}": 2 for i in range(PER)}
        counts[f"{name}-1.0.0"] = {
            "files": 1, "lines": 100, "items": items, "imports": {},
            "names": {"Clone": 1}, "methods": {"clone": 1},
            "question_marks": 0, "for_loops": 0,
        }
        census["crates"].append({"name": name, "version": "1.0.0", "lines": 100,
                                 "features": []})
    counts["blueline"] = {
        "files": 1, "lines": 100, "items": {"std::io::Read": 3}, "imports": {},
        "names": {"Clone": 2}, "methods": {"read_to_end": 1},
        "question_marks": 1, "for_loops": 0,
    }
    census["crates"].append({"name": "blueline", "version": "0.4.0", "lines": 100,
                             "features": []})
    lock = "".join(f'[[package]]\nname = "{c["name"]}"\nversion = "{c["version"]}"\n'
                   for c in census["crates"])
    for fname, obj in (("counts.json", counts), ("census.json", census)):
        with open(os.path.join(root, fname), "w") as f:
            json.dump(obj, f)
    with open(os.path.join(root, "Cargo.lock"), "w") as f:
        f.write(lock)
    return (os.path.join(root, "counts.json"), os.path.join(root, "census.json"),
            os.path.join(root, "Cargo.lock"))


def run(root, counts, census, lock, report, check):
    cmd = [sys.executable, ANALYZE, "--counts", counts, "--census", census,
           "--lock", lock, "--template", TEMPLATE, "--out",
           os.path.join(root, "summary.json"), "--report", report]
    if check:
        cmd.append("--check")
    return subprocess.run(cmd, capture_output=True, text=True)


class Gates(unittest.TestCase):
    def test_render_then_check_passes(self):
        with tempfile.TemporaryDirectory() as root:
            counts, census, lock = fixture(root)
            report = os.path.join(root, "report.md")
            p = run(root, counts, census, lock, report, False)
            self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
            with open(report) as f:
                page = f.read()
            self.assertIn(f"| distinct std paths | {CRATES * PER + 1} |", page)
            q = run(root, counts, census, lock, report, True)
            self.assertEqual(q.returncode, 0, q.stdout + q.stderr)

    def test_edited_number_fails_check(self):
        with tempfile.TemporaryDirectory() as root:
            counts, census, lock = fixture(root)
            report = os.path.join(root, "report.md")
            self.assertEqual(run(root, counts, census, lock, report, False).returncode, 0)
            with open(report) as f:
                page = f.read()
            total = CRATES * PER + 1
            with open(report, "w") as f:
                f.write(page.replace(f"| distinct std paths | {total} |",
                                                     f"| distinct std paths | {total + 1} |"))
            q = run(root, counts, census, lock, report, True)
            self.assertEqual(q.returncode, 2, q.stdout + q.stderr)
            self.assertIn("drifted", q.stdout)

    def test_empty_inventory_fails(self):
        with tempfile.TemporaryDirectory() as root:
            counts, census, lock = fixture(root)
            with open(counts, "w") as f:
                json.dump({"unrelated-9.9.9": {"files": 1, "lines": 1, "items": {},
                                              "imports": {}, "names": {}, "methods": {},
                                              "question_marks": 0, "for_loops": 0}}, f)
            p = run(root, counts, census, lock, os.path.join(root, "report.md"), False)
            self.assertEqual(p.returncode, 2, p.stdout + p.stderr)


if __name__ == "__main__":
    unittest.main()
