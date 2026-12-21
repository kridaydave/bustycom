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
import re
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
LANES = os.path.join(ROOT, "scripts", "gate_lanes.sh")


def run_checker(*args, doc=DOC, cwd=ROOT):
    return subprocess.run([sys.executable, CHECKER, *args, "--doc", doc],
                          capture_output=True, text=True, cwd=cwd)


class BudgetCheck(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="bustc-budget-")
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
        # Two hops, both checked, and neither may have anything appended to it.
        # The merge bar's job runs one script; that script's harness lane is the
        # command list. The first version of this test matched a substring and
        # passed a job whose `--json` the checker rejected; appending ` --write`
        # passed the second and rewrote the page instead of checking it — so the
        # commands are compared whole, at the hop they now live at.
        with open(WORKFLOW) as f:
            workflow = f.read()
        job = re.search(r"\n  selftest:\n(.*?)(?=\n  [a-z][a-z0-9-]*:\n)", workflow, re.S)
        self.assertIsNotNone(job, "no `selftest` job in the workflow")
        self.assertIn("./scripts/gate_lanes.sh", job.group(1),
                      "the job every merge waits on must run the lanes script")
        with open(LANES) as f:
            lanes = f.read()
        body = lanes.split("harness() {", 1)[1].split("\n}", 1)[0]
        commands = [line.strip().rstrip("&").strip() for line in body.splitlines()
                    if line.strip() and not line.strip().startswith("#")]
        # A gate that joins the lane appends its command here in the same change,
        # so the list stays exact: the test still refuses a command that the lane
        # runs without a gate behind it, and refuses a gate that is listed but no
        # longer run. The list is the lane's contract, not this file's opinion of it.
        self.assertEqual(
            [c for c in commands if c],
            ["./busty selftest --json",
             "./scripts/check_diagnostics.py --mutate --json",
             "python3 scripts/test_check_diagnostics.py -v",
             # One subject, one impl in the prelude floor: a duplicate under two
             # spellings broke every crate at once on 21 Dec, and the self-test
             # proves the rule fires before the check runs on the tree.
             "python3 scripts/check_prelude_mirrors.py --self-test",
             "python3 scripts/check_prelude_mirrors.py --text",
             "python3 scripts/check_compat_claims.py --mutate --text",
             "python3 scripts/test_check_compat_claims.py -v",
             "./scripts/check_compiler_budget.py --mutate --json",
             "python3 scripts/test_check_compiler_budget.py -v",
             "./scripts/check_1m_baseline.py --mutate --json",
             "python3 scripts/test_check_1m_baseline.py -v",
             "python3 scripts/test_floor_math.py -v",
             # A promotion flips a `refuse` row's `code` and `phrase` with its kind,
             # and a `pass` case may carry neither: the derive writer's promotion is
             # a case file the parser reads back, and that is what this gate checks.
             "python3 scripts/test_conformance_promote.py -v",
             # A pull request is judged against the base its merge ref was built on,
             # not `origin/master` at fetch time: the fixture is one tree read as a
             # merge ref (passes) and as a push on master (fails), which is the only
             # place that distinction is checked.
             "python3 scripts/test_conformance_base.py -v",
             # Three scripts ask "which rev am I judging this head against": the
             # conformance gate reads the merge ref's base for its floor and record,
             # `check_derived` from the same base for its change set, and the arm's
             # floor from it too. One fixture, one origin/master that is behind, equal
             # and ahead, and each script held to the revision its checkout tests.
             "python3 scripts/test_gate_base.py -v",
             "python3 scripts/stub_body_audit.py --check",
             "python3 scripts/test_stub_body_audit.py -v",
             "python3 scripts/test_head_to_head.py -v",
             "python3 scripts/test_check_bar.py -v",
             # The image budget judges the row the bar is graded on at its smallest rung,
             # so its own rules are held beside the bar's: a landing over the allowance
             # fails on both judges, and the record refuses to raise the budget without
             # a reason.
             "python3 scripts/test_image_budget.py -v",
             # The wall ratchet joined the lane with the `wall` job that runs it: a gate
             # nothing runs from CI is a script, and this is the list that says which
             # checks a merge actually waits on.
             "python3 scripts/test_wall_time.py -v",
             # #979 put the host settlement in front of the bar sweep and did not add it
             # here, so the contract described a lane that had already grown a command and
             # this check read red on master for a reason no branch had caused. It is a
             # gate the graded sweep depends on, so it stays in the lane and it is listed.
             "python3 scripts/test_settle_host.py -v",
             "python3 scripts/test_pr_memory_comment.py -v",
             "python3 scripts/test_refuse_freshness.py -v",
             # A failed lane prints the test that failed rather than only its exit
             # code; the reporter's own test runs in the lane it reports on, so a
             # regression in the reporting is caught by the gate it reports for.
             "python3 scripts/test_lane_failure.py -v",
             "python3 scripts/test_tree_distance.py -v",
             # The crate census's floor is a committed number, so its rules are held
             # where the other floors' are: `--mutate` proves each of the fifteen fails
             # on its own mutation (a crate leaving the compiled set, an unpinned
             # measurement, a reference arm on another rustc, a field that shrank), and
             # the cases hold both directions of the floor -- it rises, never falls.
             "python3 scripts/crate_census.py --mutate",
             "python3 scripts/test_crate_census.py -v"],
            "the harness lane must be exactly the checked commands, nothing appended")


if __name__ == "__main__":
    unittest.main()
