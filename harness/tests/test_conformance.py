"""The conformance rig answers honestly, including when the corpus is empty.

`conformance/corpus/` is a directory of cases, each one file, and
`conformance/scoreboard.json` is what a run of them wrote: how many pass, how many
busty refuses with a code, how many fail. The README's conformance block is
rendered from that artifact and re-derived here.

What these tests hold, in the order the crew's rules ask for them:

- the published table re-derives from the artifact, and every number in it is
  gated — edit one and the check fails;
- a corpus that shrank since the artifact was written fails the check, so a case
  cannot be deleted to make a fraction look better;
- an empty corpus fails rather than passing, on both paths — the gate and the
  measurement;
- a refusal is never a pass, and a pass is never granted on anything but a byte
  for byte match with rustc;
- a failure budget is a list of named cases, so a new failure fails the gate and a
  fixed one makes the gate ask to be tightened.

Nothing here builds the compiler: the live run is the `--gate` step in CI, which
needs a `bustyc` this suite does not require. What is tested here is every rule the
live run is judged by, against synthetic observations.

Run with the other self-checks: ./busty selftest
"""

import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SCRIPT = os.path.join(ROOT, "scripts", "conformance.py")
ARTIFACT = os.path.join(ROOT, "conformance", "scoreboard.json")
CORPUS = os.path.join(ROOT, "conformance", "corpus")
PAGE = os.path.join(ROOT, "README.md")


def load_module():
    spec = importlib.util.spec_from_file_location("conformance", SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


conformance = load_module()


def run(*args):
    return subprocess.run([sys.executable, SCRIPT, "--json", *args], capture_output=True, text=True)


def ran(stdout, exit_code=0):
    return {"status": "ran", "code": None, "stdout": stdout, "exit": exit_code, "detail": ""}


def refused(code):
    return {"status": "refused", "code": code, "stdout": None, "exit": None, "detail": ""}


def failed_with(reason, detail=""):
    return {"status": reason, "code": None, "stdout": None, "exit": None, "detail": detail}


class BlockTest(unittest.TestCase):
    def test_the_page_rederives_from_the_artifact(self):
        result = run("--check")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(json.loads(result.stdout)["ok"])

    def test_every_published_number_is_gated(self):
        result = run("--mutate")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        tried, caught = json.loads(result.stdout)["mutations_caught"]
        self.assertEqual(caught, tried, "a mutation of the block passed the check")
        self.assertGreater(tried, 5, "the block publishes too few numbers for the gate to mean anything")

    def test_one_edited_number_fails_the_check(self):
        with open(PAGE) as f:
            page = f.read()
        with open(ARTIFACT) as f:
            artifact = json.load(f)
        marker = "| **total** | **"
        start = page.index(marker) + len(marker)
        end = page.index("**", start)
        edited = page[:start] + str(int(page[start:end]) + 1) + page[end:]
        with tempfile.NamedTemporaryFile("w", suffix=".md", delete=False) as f:
            f.write(edited)
            path = f.name
        try:
            result = run("--check", "--page", path)
        finally:
            os.unlink(path)
        self.assertNotEqual(result.returncode, 0, "a hand-edited total passed the check")
        self.assertIn("does not re-derive", json.loads(result.stdout)["problems"][0])


class CorpusTest(unittest.TestCase):
    def test_a_corpus_that_shrank_fails_the_check(self):
        """A case deleted is a case not asked, so the scoreboard must notice."""
        cases, _ = conformance.load_corpus(CORPUS)
        self.assertGreater(len(cases), 0)
        with tempfile.TemporaryDirectory() as corpus:
            for case in cases[:-1]:
                target = os.path.join(corpus, case["category"])
                os.makedirs(target, exist_ok=True)
                shutil.copy(os.path.join(ROOT, case["path"]), os.path.join(target, os.path.basename(case["path"])))
            with open(ARTIFACT) as f:
                artifact = json.load(f)
            with open(PAGE) as f:
                page = f.read()
            problems = conformance.check(page, artifact, corpus=corpus)
        self.assertTrue(any("without `--write`" in problem for problem in problems), problems)

    def test_an_empty_corpus_fails_the_gate_rather_than_passing(self):
        with tempfile.TemporaryDirectory() as corpus:
            result = run("--gate", "--corpus", corpus)
        self.assertNotEqual(result.returncode, 0, "an empty corpus passed the gate")
        problems = json.loads(result.stdout)["problems"]
        self.assertTrue(any("empty corpus" in problem for problem in problems), problems)

    def test_an_artifact_of_no_case_fails_the_check(self):
        with open(ARTIFACT) as f:
            artifact = json.load(f)
        artifact["totals"]["cases"] = 0
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(artifact, f)
            path = f.name
        try:
            result = run("--check", "--artifact", path)
        finally:
            os.unlink(path)
        self.assertNotEqual(result.returncode, 0, "a scoreboard of nothing passed as a result")

    def test_every_case_declares_what_conformance_demands_of_it(self):
        cases, _ = conformance.load_corpus(CORPUS)
        self.assertGreaterEqual(len(cases), 20, "the starter corpus is the floor's subject")
        for case in cases:
            self.assertIn(case["kind"], conformance.KINDS, case["path"])
            if case["kind"] in ("pass", "refuse"):
                self.assertIsInstance(case["expect_stdout"], str, case["path"])
                self.assertIsInstance(case["expect_exit"], int, case["path"])
            if case["kind"] in ("refuse", "error"):
                self.assertRegex(case["expect_code"] or "", conformance.CODED, case["path"])


class VerdictTest(unittest.TestCase):
    """A refusal is a result, and nothing else is a pass."""

    def verdict(self, kind, rustc, busty, code="BUSTY002", stdout="x\n", exit_code=0):
        return conformance.classify(kind, code, stdout, exit_code, rustc, busty)

    def test_a_refusal_is_never_a_pass(self):
        verdict, extra = self.verdict("pass", ran("x\n"), refused("BUSTY002"))
        self.assertEqual(verdict, "refused")
        self.assertFalse(extra.get("promote"), "a refusal was offered as a pass")

    def test_a_pass_requires_the_same_stdout_byte_for_byte(self):
        verdict, extra = self.verdict("pass", ran("x\n"), ran("x"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "mismatch")

    def test_a_pass_requires_the_same_exit_code(self):
        verdict, extra = self.verdict("pass", ran("x\n", 0), ran("x\n", 1))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "mismatch")

    def test_a_coded_refusal_of_the_declared_case_is_refused(self):
        verdict, _ = self.verdict("refuse", ran("x\n"), refused("BUSTY002"))
        self.assertEqual(verdict, "refused")

    def test_a_refusal_with_the_wrong_code_fails(self):
        verdict, extra = self.verdict("refuse", ran("x\n"), refused("BUSTY001"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "wrong-code")

    def test_a_refusal_with_no_code_fails(self):
        verdict, extra = self.verdict("pass", ran("x\n"), failed_with("nocode"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "nocode")

    def test_an_uncoded_failure_is_not_a_refusal(self):
        """A build that stops without a code is one a build system cannot read."""
        verdict, extra = self.verdict("pass", ran("x\n"), failed_with("nocode", "panicked"))
        self.assertEqual(verdict, "failed")

    def test_a_refuse_case_the_compiler_outgrew_is_a_promotion_not_a_pass(self):
        verdict, extra = self.verdict("refuse", ran("x\n"), ran("x\n"))
        self.assertEqual(verdict, "passed")
        self.assertTrue(extra.get("promote"), "the corpus must be told to promote a stale refusal")

    def test_a_refuse_case_the_compiler_compiles_wrongly_fails(self):
        verdict, extra = self.verdict("refuse", ran("x\n"), ran("y\n"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "mismatch")

    def test_a_case_rustc_rejects_is_the_corpus_failing_not_busty(self):
        verdict, extra = self.verdict("pass", refused("E0601"), refused("BUSTY002"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "corpus-invalid")

    def test_a_case_whose_recorded_stdout_is_wrong_is_corpus_invalid(self):
        verdict, extra = self.verdict("pass", ran("y\n"), ran("x\n"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "corpus-invalid")

    def test_an_error_case_agrees_with_rustc_when_the_codes_match(self):
        verdict, _ = self.verdict("error", refused("E0601"), refused("E0601"), code="E0601")
        self.assertEqual(verdict, "passed")

    def test_an_error_case_with_a_different_code_fails(self):
        verdict, extra = self.verdict("error", refused("E0277"), refused("E0580"), code="E0277")
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "wrong-code")

    def test_an_error_case_that_busty_accepts_fails(self):
        verdict, extra = self.verdict("error", refused("E0601"), ran(""), code="E0601")
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "silent-accept")


class FloorTest(unittest.TestCase):
    def floor(self, min_cases=31, min_passed=10, exempt=()):
        return {"min_cases": min_cases, "min_passed": min_passed,
                "failed_exempt": [{"case": case, "why": "test"} for case in exempt]}

    def totals(self, cases=31, passed=10, refused=20, failed=1):
        return {"cases": cases, "passed": passed, "refused": refused, "failed": failed}

    def test_a_shrunk_corpus_fails_the_floor(self):
        gate = conformance.gate_of(self.floor(), self.totals(cases=30), ["c"])
        self.assertFalse(gate["ok"])
        self.assertTrue(any("shrank" in reason for reason in gate["reasons"]))

    def test_a_regressed_pass_count_fails_the_floor(self):
        gate = conformance.gate_of(self.floor(), self.totals(passed=9, refused=21), ["c"])
        self.assertFalse(gate["ok"])
        self.assertTrue(any("the floor is 10" in reason for reason in gate["reasons"]))

    def test_a_new_failure_fails_the_floor(self):
        gate = conformance.gate_of(self.floor(exempt=["a"]), self.totals(failed=2), ["a", "b"])
        self.assertFalse(gate["ok"])
        self.assertTrue(any("b fails" in reason for reason in gate["reasons"]))

    def test_an_exempt_failure_is_met(self):
        gate = conformance.gate_of(self.floor(exempt=["a"]), self.totals(), ["a"])
        self.assertTrue(gate["ok"], gate["reasons"])

    def test_a_stale_exemption_fails_the_floor(self):
        """An exemption that outlives its bug is a hole in the gate."""
        gate = conformance.gate_of(self.floor(exempt=["a"]), self.totals(passed=11, refused=20, failed=0), [])
        self.assertFalse(gate["ok"])
        self.assertTrue(any("stale" in reason for reason in gate["reasons"]))

    def test_a_floor_without_a_rung_is_not_a_floor(self):
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump({"min_cases": 31, "failed_exempt": []}, f)
            path = f.name
        try:
            with self.assertRaises(conformance.NoSubject):
                conformance.load_floor(path)
        finally:
            os.unlink(path)

    def test_an_unstated_rung_fails_the_floor_rather_than_passing(self):
        gate = conformance.gate_of({"failed_exempt": []}, self.totals())
        self.assertFalse(gate["ok"])
        self.assertTrue(any("min_passed" in reason for reason in gate["reasons"]))

    def test_the_committed_floor_exempts_only_what_it_names(self):
        with open(os.path.join(ROOT, "conformance", "floor.json")) as f:
            floor = json.load(f)
        named = [entry["case"] for entry in floor["failed_exempt"]]
        with open(ARTIFACT) as f:
            artifact = json.load(f)
        failing = conformance.failing_cases(artifact)
        self.assertEqual(sorted(named), sorted(failing),
                         "the floor and the scoreboard disagree about which cases fail")


if __name__ == "__main__":
    unittest.main()
