#!/usr/bin/env python3
"""The 1M-baseline gate's own tests: every failure mode must fail, and none may skip.

`scripts/check_1m_baseline.py` is the gate the required `selftest` job runs. A
gate is only worth what it rejects, so each case here builds a copy of the
experiment directory, breaks exactly one thing, and requires exit 2:

- a published spread mutated;
- a log line edited under a fixed page;
- the block re-typed, with the same numbers, away from the renderer;
- a figure in the prose, where no block re-derives it -- including a small count
  and a value another block already holds;
- a log missing, empty, or carrying no `RESULT` row (fail, never skip);
- an evidence file with no trim header, so the trimming sentence would be typed;
- a ledger row (any of BS-1…BS-7) quoting a figure the page does not print, a
  truncated or re-precisioned figure, a row whose operands were swapped under a
  figure the page does print, a fresh figure added to a row, and a spread row
  that drops the operands beside it;
- a predicate asked about an empty subject (the `NoSubject` self-check);
- the check missing from the job every merge waits on.

  python3 scripts/test_check_1m_baseline.py -v
"""

import importlib.util
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
CHECKER = os.path.join(HERE, "check_1m_baseline.py")
EXPERIMENT = os.path.join(ROOT, "experiments", "1m-baseline")
README = os.path.join(EXPERIMENT, "README.md")
LANES = os.path.join(ROOT, "scripts", "gate_lanes.sh")
WORKFLOW = os.path.join(ROOT, ".github", "workflows", "busty.yml")
LEDGER = os.path.join(ROOT, "docs", "claim-ledger.md")
LOGS = ("01-runtime-specs-and-toolchain.log", "02-fixture-fingerprints.log",
        "03-750k-arms.log", "03-1m-arms.log", "04-1m-rlib-rep1.log",
        "04b-1m-rlib-rep2.log")
EVIDENCE = ("tp-750k.stderr", "tp-1m.stderr")


def load_checker():
    spec = importlib.util.spec_from_file_location("check_1m_baseline", CHECKER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class Gate(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="1m-baseline-gate-")
        self.exp = os.path.join(self.tmp, "1m-baseline")
        shutil.copytree(EXPERIMENT, self.exp, ignore=shutil.ignore_patterns("scripts"))
        self.readme = os.path.join(self.exp, "README.md")

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def gate(self, root=None, readme=None, *args):
        proc = subprocess.run(
            [sys.executable, CHECKER, "--root", root or self.exp,
             "--readme", readme or self.readme] + list(args),
            capture_output=True, text=True)
        return proc.returncode, proc.stdout + proc.stderr

    def edit(self, relative, old, new, base=None):
        path = os.path.join(base or self.exp, relative)
        with open(path, encoding="utf-8") as handle:
            text = handle.read()
        self.assertIn(old, text, "%s does not carry the text the test edits" % relative)
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text.replace(old, new, 1))

    def assert_fails(self, code, output, needle):
        self.assertEqual(code, 2, "the gate passed a page it should have refused:\n" + output)
        self.assertIn(needle, output)

    def test_committed_page_re_derives(self):
        code, output = self.gate(EXPERIMENT, README, "--mutate")
        self.assertEqual(code, 0, "the committed page does not re-derive:\n" + output)
        self.assertIn('"ok": true', output)

    def test_mutated_spread_fails(self):
        self.edit("README.md", "at 1M (2.30%)", "at 1M (2.31%)")
        code, output = self.gate()
        self.assert_fails(code, output, "does not re-derive")

    def test_edited_log_line_fails(self):
        self.edit("logs/04-1m-rlib-rep1.log", '"ru_maxrss_kb": 6657652',
                  '"ru_maxrss_kb": 6657653')
        code, output = self.gate()
        self.assert_fails(code, output, "does not re-derive")

    def test_retyped_block_fails(self):
        self.edit("README.md",
                  "Each spread is `(max − min) ÷ min` over that tier's two `rlib` reps:",
                  "Each spread is the range between the two `rlib` reps, taken over the smaller:")
        code, output = self.gate()
        self.assert_fails(code, output, "does not re-derive")

    def test_figure_added_to_prose_fails(self):
        self.edit("README.md", "on a free Colab CPU runtime, at the peak the arm table gives.",
                  "on a free Colab CPU runtime, at peak 8,318.9 MB.")
        code, output = self.gate()
        self.assert_fails(code, output, "outside every rendered block")

    def test_small_count_added_to_prose_fails(self):
        self.edit("README.md", "the dropped rows are passes it does",
                  "the 57 dropped rows are passes it does")
        code, output = self.gate()
        self.assert_fails(code, output, "'57'")

    def test_figure_copied_from_another_block_fails(self):
        self.edit("README.md", "two reps of `rlib`, every arm",
                  "two reps of `rlib` at 8,509.6 MB, every arm")
        code, output = self.gate()
        self.assert_fails(code, output, "outside every rendered block")

    def test_evidence_without_a_trim_header_fails(self):
        self.edit("evidence/tp-1m.stderr", "# trimmed: 6 of 57 pass rows kept, 51 dropped",
                  "# the pass table")
        code, output = self.gate()
        self.assert_fails(code, output, "carries no trim header")

    def test_ledger_row_drifting_from_the_page_fails(self):
        ledger = os.path.join(self.tmp, "claim-ledger.md")
        shutil.copyfile(LEDGER, ledger)
        with open(ledger, encoding="utf-8") as handle:
            text = handle.read()
        self.assertIn("195,604 kB ÷ 8,518,232 kB** at 1M (2.30%)", text)
        with open(ledger, "w", encoding="utf-8") as handle:
            handle.write(text.replace("195,604 kB ÷ 8,518,232 kB** at 1M (2.30%)",
                                      "195,604 kB ÷ 8,518,232 kB** at 1M (2.31%)", 1))
        code, output = self.gate(None, None, "--ledger", ledger)
        self.assert_fails(code, output, "drifted from the page")

    def test_ledger_row_without_its_operands_fails(self):
        ledger = os.path.join(self.tmp, "claim-ledger.md")
        shutil.copyfile(LEDGER, ledger)
        with open(ledger, encoding="utf-8") as handle:
            text = handle.read()
        with open(ledger, "w", encoding="utf-8") as handle:
            handle.write(text.replace("98,768 kB ÷ 6,558,884 kB** at 750k (1.51%)",
                                      "**1.51%** at 750k", 1))
        code, output = self.gate(None, None, "--ledger", ledger)
        self.assert_fails(code, output, "BS-3")

    def ledger_with(self, old, new):
        ledger = os.path.join(self.tmp, "claim-ledger.md")
        shutil.copyfile(LEDGER, ledger)
        with open(ledger, encoding="utf-8") as handle:
            text = handle.read()
        self.assertIn(old, text, "docs/claim-ledger.md does not carry the text the test edits")
        with open(ledger, "w", encoding="utf-8") as handle:
            handle.write(text.replace(old, new, 1))
        return self.gate(None, None, "--ledger", ledger)

    def test_ledger_operands_under_a_figure_fail(self):
        code, output = self.ledger_with("**195,604 kB ÷ 8,518,232 kB** at 1M (2.30%)",
                                        "**230 kB ÷ 10,000 kB** at 1M (2.30%)")
        self.assert_fails(code, output, "the arms block does not carry it")

    def test_ledger_fresh_figure_fails(self):
        code, output = self.ledger_with(
            "and **98,768 kB ÷ 6,558,884 kB** at 750k (1.51%)",
            "and **98,768 kB ÷ 6,558,884 kB** at 750k (1.51%), and 3.47% (486 kB ÷ 14,000 kB)")
        self.assert_fails(code, output, "'3.47'")

    def test_ledger_arm_row_drift_fails(self):
        code, output = self.ledger_with("**8,318.6 / 8,509.6**", "**8,319.1 / 8,509.6**")
        self.assert_fails(code, output, "BS-1")

    def test_ledger_fixture_row_drift_fails(self):
        code, output = self.ledger_with("25,541,624 B", "25,541,999 B")
        self.assert_fails(code, output, "BS-7")

    def test_ledger_truncated_figure_fails(self):
        code, output = self.ledger_with("**6,501.6 / 6,405.2**", "**6 / 6,405.2**")
        self.assert_fails(code, output, "'6'")

    def test_ledger_precision_drift_fails(self):
        code, output = self.ledger_with("wall 163.15 /", "wall 163.1 /")
        self.assert_fails(code, output, "'163.1'")

    def test_missing_ledger_fails(self):
        code, output = self.gate(None, None, "--ledger", os.path.join(self.tmp, "absent.md"))
        self.assert_fails(code, output, "is missing")

    def test_missing_log_fails_rather_than_skipping(self):
        for name in LOGS + EVIDENCE:
            with self.subTest(missing=name):
                sub = "logs" if name in LOGS else "evidence"
                path = os.path.join(self.exp, sub, name)
                kept = path + ".kept"
                os.rename(path, kept)
                try:
                    code, output = self.gate()
                    self.assert_fails(code, output, name)
                    self.assertIn("is missing", output)
                finally:
                    os.rename(kept, path)

    def test_empty_log_fails(self):
        with open(os.path.join(self.exp, "logs", "03-1m-arms.log"), "w"):
            pass
        code, output = self.gate()
        self.assert_fails(code, output, "is empty")

    def test_log_with_no_result_row_fails(self):
        path = os.path.join(self.exp, "logs", "04b-1m-rlib-rep2.log")
        with open(path, encoding="utf-8") as handle:
            lines = handle.readlines()
        with open(path, "w", encoding="utf-8") as handle:
            handle.writelines(line for line in lines if not line.startswith("RESULT "))
        code, output = self.gate()
        self.assert_fails(code, output, "carries no RESULT row")

    def test_dropped_arm_row_fails(self):
        path = os.path.join(self.exp, "logs", "03-750k-arms.log")
        with open(path, encoding="utf-8") as handle:
            lines = handle.readlines()
        with open(path, "w", encoding="utf-8") as handle:
            handle.writelines(line for line in lines if '"arm": "obj"' not in line)
        code, output = self.gate()
        self.assert_fails(code, output, "expected one `obj` row for 750k")

    def test_empty_subject_is_refused_by_every_predicate(self):
        checker = load_checker()
        self.assertEqual(checker.self_test(), [])
        for call in (lambda: checker.spread([], "x"),
                     lambda: checker.spread([6558884], "x"),
                     lambda: checker.agreement_bound([], "x"),
                     lambda: checker.delta(1, 0, "x")):
            with self.assertRaises(checker.NoSubject):
                call()

    def test_check_runs_in_the_required_selftest_job(self):
        # Two hops: the job every merge waits on runs the lanes script, and that
        # script's harness lane runs this gate. Checking only the workflow would
        # pass a job that runs a script which dropped the gate.
        with open(WORKFLOW, encoding="utf-8") as handle:
            text = handle.read()
        start = text.index("\n  selftest:")
        end = text.index("\n  memory:", start)
        job = text[start:end]
        self.assertIn("gate_lanes.sh", job,
                      "the `selftest` job does not run the lanes script, so no merge "
                      "waits on the gates inside it")
        with open(LANES, encoding="utf-8") as handle:
            lanes = handle.read()
        self.assertIn("check_1m_baseline.py", lanes.split("harness() {", 1)[1].split("\n}", 1)[0],
                      "the 1M-baseline gate is not in the harness lane, so no merge "
                      "waits on it")


if __name__ == "__main__":
    unittest.main()
