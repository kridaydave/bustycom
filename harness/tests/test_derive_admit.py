"""When a red `selftest` is the writer's own input, and when it is not.

`derive.yml` used to refuse every tree whose `selftest` concluded `failure`, on the rule
that nothing the writer publishes may describe a tree known to be broken. Since `--gate`
refuses a record that is not the corpus, that rule refused every tree there is: the
record drifts, `selftest` goes red on the drift, and the only job that can re-record sits
behind it. `derive_admit.py` is the question in between, and the messages it decides on
are built here from `scripts/conformance.py` itself — a rule reworded on that side has
to fail here rather than turn into a silent refusal.
"""

import importlib.util
import json
import os
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "scripts"))

import conformance  # noqa: E402
import derive_admit  # noqa: E402


def refused(*problems):
    return {"ok": False, "problems": list(problems)}


class TheTwoRulesTheWriterClearsTest(unittest.TestCase):

    def record_count_problem(self):
        """`record_covers_corpus`'s own words, from the module that refuses with them.

        On master, which is where the writer's own input comes from: a branch's excess
        cases are `unrecorded` and fail nothing, so the only tree this writer is
        admitted on a red `selftest` for is the master whose record it raises.
        """
        artifact = {"cases": [{"case": "a"}, {"case": "b"}]}
        committed = {"cases": [{"case": "a"}]}
        problems = conformance.record_covers_corpus(artifact, committed,
                                                    corpus=os.path.join(ROOT, "conformance", "corpus"),
                                                    on_master=True)
        self.assertEqual(len(problems), 1, problems)
        return problems[0]

    def rustc_problem(self):
        artifact = {"compilers": {"rustc": "rustc 1.100.1 (20ddd0171 2026-11-25)"},
                    "cases": []}
        committed = {"compilers": {"rustc": "rustc 1.99.0 (b940084d7 2026-09-28)"}, "cases": []}
        problems = conformance.reference_problems(artifact, committed)
        self.assertEqual(len(problems), 1, problems)
        return problems[0]

    def test_a_corpus_that_outgrew_its_record_is_the_writer_s_to_clear(self):
        admitted, problems = derive_admit.admit(refused(self.record_count_problem()))
        self.assertTrue(admitted, problems)

    def test_a_record_of_a_different_rustc_is_the_writer_s_to_clear(self):
        admitted, problems = derive_admit.admit(refused(self.rustc_problem()))
        self.assertTrue(admitted, problems)

    def test_both_at_once_is_still_the_writer_s(self):
        admitted, problems = derive_admit.admit(refused(self.record_count_problem(),
                                                       self.rustc_problem()))
        self.assertTrue(admitted, problems)
        self.assertEqual(len(problems), 2, "an admitted reason is dropped from the record it admits")

    def test_an_outgrown_refusal_is_the_writer_s_to_promote(self):
        """`--write` promotes it, so a `selftest` that went red on it is the writer's input.

        This is the third rule and the last leg of the loop: master's lane goes red on a
        `refuse` row the compiler outgrew, `promote_outgrown` rewrites that row during
        `--write`, and refusing the tree for it kept every cut from running. Built from
        `conformance.promotion_reason` so a reword on that side fails here.
        """
        problem = conformance.promotion_reason("conformance/corpus/vec/clone_through_deref_refused.rs")
        admitted, problems = derive_admit.admit(refused(problem))
        self.assertTrue(admitted, problems)
        self.assertEqual(problems, [problem], "an admitted reason is dropped from the record it admits")

    def test_a_promotion_beside_a_broken_row_is_still_refused(self):
        promotion = conformance.promotion_reason("conformance/corpus/vec/clone_through_deref_refused.rs")
        row = "conformance/corpus/slice/exit_three.rs failed: stdout differs"
        admitted, problems = derive_admit.admit(refused(promotion, row))
        self.assertFalse(admitted, "a promotion buys a broken row a measurement")
        self.assertEqual(problems, [row])

    def refusal_exemption_problem(self):
        """`gate_of`'s stale-exemption finding, from the module that refuses with it.

        One case declared `pass`, measured passing, and still carrying the exemption that
        said this build refuses it: exactly what `#1325`'s `println!()` arm did to
        `slice/empty_println.rs`. `retire_dead_exemptions` is the writer's step that
        removes the entry, so the tree is admitted on it.
        """
        floor = {"min_cases": 1, "min_passed": 1, "failed_exempt": [],
                 "refused_exempt": [{"case": "conformance/corpus/x.rs", "code": "BUSTY002",
                                     "phrase": "`x!` is not implemented", "reason": "waits on the surface"}]}
        rows = [{"case": "conformance/corpus/x.rs", "kind": "pass", "verdict": "passed"}]
        reasons = conformance.gate_of(floor, {"cases": 1, "passed": 1, "refused": 0, "failed": 0}, rows)["reasons"]
        self.assertEqual(len(reasons), 1, reasons)
        return reasons[0]

    def failure_exemption_problem(self):
        """The same rule on the other list: a `failed_exempt` whose case no longer fails."""
        floor = {"min_cases": 1, "min_passed": 1, "refused_exempt": [],
                 "failed_exempt": [{"case": "conformance/corpus/y.rs", "reason": "waits on a surface"}]}
        rows = [{"case": "conformance/corpus/y.rs", "kind": "pass", "verdict": "passed"}]
        reasons = conformance.gate_of(floor, {"cases": 1, "passed": 1, "refused": 0, "failed": 0}, rows)["reasons"]
        self.assertEqual(len(reasons), 1, reasons)
        return reasons[0]

    def test_a_dead_refusal_exemption_is_the_writer_s_to_retire(self):
        problem = self.refusal_exemption_problem()
        admitted, problems = derive_admit.admit(refused(problem))
        self.assertTrue(admitted, problems)
        self.assertEqual(problems, [problem])

    def test_a_dead_failure_exemption_is_the_writer_s_to_retire(self):
        problem = self.failure_exemption_problem()
        admitted, problems = derive_admit.admit(refused(problem))
        self.assertTrue(admitted, problems)
        self.assertEqual(problems, [problem])

    def test_a_dead_exemption_beside_a_broken_row_is_still_refused(self):
        row = "conformance/corpus/slice/exit_three.rs failed: stdout differs"
        admitted, problems = derive_admit.admit(refused(self.refusal_exemption_problem(), row))
        self.assertFalse(admitted, "a dead exemption buys a broken row a measurement")
        self.assertEqual(problems, [row])


class EverythingElseIsRefusedTest(unittest.TestCase):

    def test_a_case_that_stopped_passing_is_refused_by_name(self):
        problem = "conformance/corpus/slice/exit_three.rs failed: stdout differs"
        admitted, problems = derive_admit.admit(refused(problem))
        self.assertFalse(admitted)
        self.assertEqual(problems, [problem], "the refusal does not name the row that broke")

    def test_one_real_failure_beside_the_drift_is_still_refused(self):
        drift, row = "the corpus at conformance/corpus holds 1927 cases", "a rung fell"
        admitted, problems = derive_admit.admit(refused(drift, row))
        self.assertFalse(admitted, "a drifting record buys a broken row a measurement")
        self.assertEqual(problems, [row])

    def test_a_lane_that_passed_is_not_this_rule(self):
        admitted, problems = derive_admit.admit({"ok": True, "problems": []})
        self.assertFalse(admitted)
        self.assertIn("conformance lane passed", problems[0])

    def test_a_record_that_names_no_problem_explains_nothing(self):
        admitted, problems = derive_admit.admit({"ok": False, "problems": []})
        self.assertFalse(admitted)
        self.assertIn("holds no problem", problems[0])

    def test_a_record_with_no_problem_list_explains_nothing(self):
        admitted, problems = derive_admit.admit({"ok": False})
        self.assertFalse(admitted)
        self.assertIn("holds no problem", problems[0])


class TheRecordItReadsTest(unittest.TestCase):

    def setUp(self):
        self.tree = tempfile.TemporaryDirectory()
        self.addCleanup(self.tree.cleanup)

    def write(self, text):
        path = os.path.join(self.tree.name, "conformance-run.json")
        with open(path, "w", encoding="utf-8") as f:
            f.write(text)
        return path

    def run_main(self, path):
        return derive_admit.main(["--record", path])

    def test_a_record_that_did_not_arrive_is_not_a_record(self):
        document, problems = derive_admit.load(os.path.join(self.tree.name, "absent.json"))
        self.assertIsNone(document)
        self.assertIn("no conformance record at", problems[0])
        self.assertEqual(self.run_main(os.path.join(self.tree.name, "absent.json")), 2)

    def test_an_absent_record_on_a_tree_the_writer_gated_itself_is_admitted(self):
        """The loop one step further in: the lane that writes the record never ran.

        `selftest` runs `check_derived.py --check` before the conformance lane, so a
        master whose floor lags its corpus skips the lane and arrives with no record
        (run 50042344417). The gate the writer runs itself is then the evidence, and it
        is the gate's *exit code* that admits -- a tree it refused is still refused.
        """
        verdict = os.path.join(self.tree.name, "verdict.txt")
        absent = os.path.join(self.tree.name, "absent.json")
        self.assertEqual(derive_admit.main(["--record", absent, "--handed-gate", "0",
                                            "--verdict-out", verdict]), 0)
        with open(verdict, encoding="utf-8") as f:
            self.assertEqual(f.read().strip(), "unrecorded",
                             "a tree admitted without a record claims the verdict a record gives")

    def test_an_absent_record_on_a_tree_the_writer_refused_is_refused(self):
        absent = os.path.join(self.tree.name, "absent.json")
        done = subprocess.run([sys.executable, os.path.join(ROOT, "scripts", "derive_admit.py"),
                               "--record", absent, "--handed-gate", "2", "--text"],
                              capture_output=True, text=True)
        self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
        self.assertIn("`check_derived.py --writer-input` refused this tree (exit 2)", done.stdout)

    def test_a_record_that_arrived_is_judged_on_the_record_alone(self):
        """A passing handed-tree gate does not admit a record that names a failing case."""
        record = self.write(json.dumps(refused("conformance/corpus/x.rs failed")))
        self.assertEqual(derive_admit.main(["--record", record, "--handed-gate", "0"]), 2)

    def test_an_admitted_record_names_its_ground(self):
        verdict = os.path.join(self.tree.name, "verdict.txt")
        record = self.write(json.dumps(refused("the corpus at conformance/corpus holds 2 cases")))
        self.assertEqual(derive_admit.main(["--record", record, "--handed-gate", "0",
                                            "--verdict-out", verdict]), 0)
        with open(verdict, encoding="utf-8") as f:
            self.assertEqual(f.read().strip(), "failure")

    def test_a_record_that_is_not_json_is_refused(self):
        self.assertEqual(self.run_main(self.write("not json")), 2)

    def test_a_record_that_is_a_list_is_refused(self):
        self.assertEqual(self.run_main(self.write("[1, 2]")), 2)

    def test_an_admitted_record_exits_zero(self):
        record = {"ok": False, "problems": ["the corpus at conformance/corpus holds 2 cases"]}
        self.assertEqual(self.run_main(self.write(json.dumps(record))), 0)

    def test_a_refused_record_exits_two_and_says_why_on_stdout(self):
        record = {"ok": False, "problems": ["conformance/corpus/x.rs failed"]}
        path = self.write(json.dumps(record))
        done = subprocess.run([sys.executable, os.path.join(ROOT, "scripts", "derive_admit.py"),
                               "--record", path, "--text"],
                              capture_output=True, text=True)
        self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
        self.assertIn("conformance/corpus/x.rs failed", done.stdout)
        self.assertIn("refused on:", done.stdout)

    def test_the_json_answer_carries_the_problems_it_admitted_on(self):
        record = {"ok": False, "problems": ["the reference compiler here is 'x'"]}
        path = self.write(json.dumps(record))
        document, _ = derive_admit.load(path)
        admitted, problems = derive_admit.admit(document)
        self.assertTrue(admitted)
        self.assertEqual(problems, ["the reference compiler here is 'x'"])
