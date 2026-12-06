#!/usr/bin/env python3
"""The compiler-budget gate's own tests: every failure mode must fail, and none may skip.

`scripts/check_compiler_budget.py` renders the architecture page's budget block
from seven committed artifacts. A check is only worth what it rejects, so each
case here breaks exactly one thing and requires exit 2 (a disagreement) or 4 (an
artifact a row needs is missing or empty):

- a figure in the block, mutated;
- a figure in the prose, mutated — the block is not the only place the page
  states a number;
- the block re-typed with the same numbers, away from the renderer;
- the markers missing, so there is no block to check;
- an artifact tree with the experiments removed, which must fail rather than
  render a table of zeros;
- the check missing from the job every merge waits on.

  python3 scripts/test_check_compiler_budget.py -v
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
CHECKER = os.path.join(HERE, "check_compiler_budget.py")
DOC = os.path.join(ROOT, "docs", "busty-compiler-architecture.md")
WORKFLOW = os.path.join(ROOT, ".github", "workflows", "busty.yml")


def run_checker(*args, doc=DOC, cwd=ROOT):
    return subprocess.run([sys.executable, CHECKER, *args, "--doc", doc],
                          capture_output=True, text=True, cwd=cwd)


class BudgetCheck(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="bustyc-budget-")
        self.doc = os.path.join(self.tmp, "page.md")
        shutil.copy(DOC, self.doc)
        with open(self.doc) as f:
            self.text = f.read()

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def assert_fails(self, text, why):
        open(self.doc, "w").write(text)
        result = run_checker(doc=self.doc)
        self.assertEqual(result.returncode, 2, "%s:: %s" % (why, result.stdout[:400]))

    def test_the_committed_page_re_derives(self):
        result = run_checker("--mutate", doc=self.doc)
        self.assertEqual(result.returncode, 0, result.stdout[:800])
        self.assertTrue(json.loads(result.stdout)["ok"])

    def test_a_block_figure_mutated_fails(self):
        self.assertIn("159.518", self.text)
        self.assert_fails(self.text.replace("159.518", "149.518", 1), "a block figure")

    def test_a_prose_figure_mutated_fails(self):
        # The 10x bar appears in the prose and in the block; a prose copy that
        # drifts to another value is exactly what this rule exists to catch.
        needle = "5.22x under"
        self.assertIn(needle, self.text)
        self.assert_fails(self.text.replace(needle, "9.22x under", 1), "a prose figure")

    def test_a_retyped_block_fails(self):
        start = self.text.index("<!-- budget:compiler")
        start = self.text.index("\n", start) + 1
        end = self.text.index("<!-- /budget:compiler -->")
        retyped = self.text[:start] + "\n" + self.text[start:end].replace("|", "| ") + self.text[end:]
        self.assert_fails(retyped, "a re-typed block")

    def test_a_missing_block_fails(self):
        self.assert_fails(self.text.replace("<!-- budget:compiler", "<!-- gone", 1), "no markers")

    def test_an_empty_artifact_tree_fails_and_does_not_render(self):
        tree = os.path.join(self.tmp, "tree")
        os.makedirs(os.path.join(tree, "scripts"))
        shutil.copy(CHECKER, os.path.join(tree, "scripts", "check_compiler_budget.py"))
        os.makedirs(os.path.join(tree, "docs"))
        doc = os.path.join(tree, "docs", "busty-compiler-architecture.md")
        open(doc, "w").write(self.text)
        result = subprocess.run([sys.executable, os.path.join(tree, "scripts", "check_compiler_budget.py"),
                                 "--doc", doc], capture_output=True, text=True)
        self.assertEqual(result.returncode, 4, "a tree with no artifacts must fail, not pass: %s"
                         % result.stdout[:300])
        self.assertIn("error", json.loads(result.stdout))

    def test_the_gate_runs_in_the_job_every_merge_waits_on(self):
        with open(WORKFLOW) as f:
            workflow = f.read()
        # The step's own `run:` lines, whole, rather than a substring of them: the
        # first version of this test matched `--mutate` and passed a job whose
        # `--json` the checker rejected, and appending ` --write` to the line
        # passed the second version while the gate rewrote the page instead of
        # checking it.
        self.assertIn("check_compiler_budget.py", workflow)
        block = workflow.split("check_compiler_budget.py", 1)[0]
        start = block.rindex("\n      - name:") + 1
        step = workflow[start:]
        step = step[:step.index("\n      - name:", 1)]
        run_at = step.index("run: |")
        body = step[run_at + len("run: |"):]
        commands = [line.strip() for line in body.splitlines() if line.strip() and not line.strip().startswith("#")]
        self.assertEqual(
            commands,
            ["./scripts/check_compiler_budget.py --mutate --json",
             "python3 scripts/test_check_compiler_budget.py -v"],
            "the gate step must be exactly the checked commands, nothing appended")
        # And under `selftest`, the job the crew's merge bar names.
        self.assertIn("check_compiler_budget.py", workflow.split("selftest:", 1)[1].split("memory:", 1)[0])


if __name__ == "__main__":
    unittest.main()
