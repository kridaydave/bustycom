#!/usr/bin/env python3
"""A case that records rustc's second code says so in a header, and it is checked.

rustc refuses `impl Copy for [u8]` twice — E0117 for the foreign subject and E0206
for the size — while bustc says E0206 and stands aside from the first. That gap used
to live in a comment in the case beside it: a sentence goes stale in silence, and a
second code nobody can pin is a lie the corpus cannot contradict. `rustc_codes` is
the header's record of rustc's whole ordered answer, verified against rustc exactly,
with `code` left as the one code busty must emit.

These are the rules that make the record mean something, on synthetic observations
so nothing here compiles a corpus:

  * a header list is parsed, ordered, and refused for a kind that cannot carry it;
  * rustc emitting the list the case names is a `passed` row carrying `divergence`;
  * rustc emitting a *different* list fails the row as stale, so the record cannot
    quietly stop describing rustc;
  * busty declining to emit the code the case demands fails the row as `wrong-code`,
    so the divergence cannot become a pass for a program nobody refuses;
  * a case with no list keeps the old rule: two different first codes are still the
    `code-divergence` finding.

  ./scripts/test_conformance_codes.py       # unittest, exit 1 when a claim breaks
"""

import json
import os
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import conformance as cf  # noqa: E402


def case_file(lines, source="impl Copy for [u8] {}\n\nfn main() {}\n"):
    """One case written to a scratch directory, headered by `lines`."""
    handle, path = tempfile.mkstemp(suffix=".rs", prefix="case-codes-")
    with os.fdopen(handle, "w", encoding="utf-8") as f:
        f.write("".join("// %s\n" % line for line in lines))
        f.write("// ---\n")
        f.write(source)
    return path


def refused(*codes):
    return {"status": "refused", "code": codes[0] if codes else None, "codes": list(codes),
            "executable": None, "detail": "", "message": ""}


def ran():
    return {"status": "ran", "code": None, "codes": [], "stdout": "", "stdout_bytes": b"",
            "stdout_sha256": "", "exit": 0, "detail": "", "executable": "/dev/null"}


class ParseRule(unittest.TestCase):
    def parse(self, lines):
        path = case_file(lines)
        try:
            return cf.parse_case(path)
        finally:
            os.remove(path)

    def test_the_list_is_parsed_in_order(self):
        case = self.parse(['kind = "error"', 'code = "E0206"', 'rustc_codes = ["E0117", "E0206"]'])
        self.assertEqual(case["rustc_codes"], ["E0117", "E0206"])
        self.assertEqual(case["expect_code"], "E0206")

    def test_a_case_without_a_list_says_so(self):
        case = self.parse(['kind = "error"', 'code = "E0206"'])
        self.assertIsNone(case["rustc_codes"])

    def test_a_list_belongs_to_an_error_case(self):
        with self.assertRaises(cf.CaseError):
            self.parse(['kind = "refuse"', 'code = "BUSTY002"', 'stdout = ""', "exit = 0",
                        'rustc_codes = ["E0117"]'])

    def test_a_list_and_a_single_code_are_not_both_written(self):
        with self.assertRaises(cf.CaseError):
            self.parse(['kind = "error"', 'code = "E0206"', 'rustc_code = "E0206"',
                        'rustc_codes = ["E0117", "E0206"]'])

    def test_a_list_holds_coded_diagnostics(self):
        for bad in ('[]', '["BUSTY002"]', '["E0117", 7]'):
            with self.assertRaises(cf.CaseError):
                self.parse(['kind = "error"', 'code = "E0206"', "rustc_codes = %s" % bad])


class Verdict(unittest.TestCase):
    def run_case(self, expect_code="E0206", rustc_codes=["E0117", "E0206"],
                 rustc=("E0117", "E0206"), busty=("E0206",)):
        return cf.classify("error", expect_code, None, None, refused(*rustc), refused(*busty),
                           rustc_code=expect_code, rustc_codes=rustc_codes)

    def test_the_recorded_list_that_rustc_still_emits_is_a_divergence_not_a_pass(self):
        verdict, extra = self.run_case()
        self.assertEqual(verdict, "passed")
        self.assertEqual(extra.get("divergence"), {"rustc": ["E0117", "E0206"], "busty": ["E0206"]})

    def test_rustc_moving_off_the_recorded_list_fails_the_row(self):
        verdict, extra = self.run_case(rustc=("E0206", "E0117"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "corpus-invalid")

    def test_busty_not_emitting_the_demanded_code_fails_the_row(self):
        verdict, extra = self.run_case(busty=("E0117",))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "wrong-code")

    def test_a_busty_that_speaks_the_second_code_is_asked_for_its_list_too(self):
        # Closing the gap is the record going stale in the other direction: the case
        # demands E0206 as busty's first code, so a build that leads with E0117 fails
        # until the demand and the list are made equal.
        verdict, extra = self.run_case(busty=("E0117", "E0206"))
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "wrong-code")

    def test_without_a_list_two_first_codes_are_still_a_divergence_finding(self):
        verdict, extra = cf.classify("error", "E0206", None, None, refused("E0117"),
                                     refused("E0206"), rustc_code="E0117")
        self.assertEqual(verdict, "failed")
        self.assertEqual(extra["reason"], "code-divergence")

    def test_a_list_that_opens_with_the_demanded_code_is_no_divergence(self):
        verdict, extra = cf.classify("error", "E0117", None, None, refused("E0117", "E0206"),
                                     refused("E0117"), rustc_code="E0117",
                                     rustc_codes=["E0117", "E0206"])
        self.assertEqual(verdict, "passed")
        self.assertNotIn("divergence", extra)


if __name__ == "__main__":
    unittest.main(verbosity=2)
