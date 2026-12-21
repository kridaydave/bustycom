#!/usr/bin/env python3
"""The image budget's own tests: a budget that cannot fail is a number nobody acts on.

`scripts/image_budget.py` prices the release image a compile enters, and its one job is to fail a landing
that grows it. The cases below are the two ways that has to be true — over the budget on a paired
comparison and over it on the fallback — plus the one that matters for the diet: a landing that shrinks the
image passes, and the record refuses to raise the budget without saying why.

Only `measure()` runs an external program, and it runs a stub named `size`, so nothing here needs a
compiler or a real binary.

  python3 scripts/test_image_budget.py -v
"""

import contextlib
import io
import json
import os
import stat
import sys
import tempfile
import textwrap
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import image_budget as budget  # noqa: E402


def parts(text=4_000_000, rodata=800_000):
    return {"image": text + rodata, "parts": {".text": text, ".rodata": rodata},
            "file": text + rodata + 600_000, "binary": "/tmp/bustc"}


class FloorTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.floor = os.path.join(self.dir.name, "image-budget.json")
        self.saved = budget.FLOOR
        budget.FLOOR = self.floor
        with open(self.floor, "w") as f:
            json.dump({"allowance_bytes": 4096, "fallback_bytes": 8192, "image": 4_800_000,
                       "target_image": 4_300_000}, f)

    def tearDown(self):
        budget.FLOOR = self.saved
        self.dir.cleanup()

    def test_a_landing_inside_the_budget_passes(self):
        base = parts(4_000_000, 800_000)
        head = parts(4_003_000, 800_500)
        result = budget.check(head, base)
        self.assertTrue(result["ok"], result)
        self.assertEqual(result["growth_bytes"], 3_500)
        self.assertEqual(result["growth_text"], 3_000)
        self.assertEqual(result["growth_rodata"], 500)

    def test_a_landing_over_the_budget_fails_and_names_both_sections(self):
        base = parts(4_000_000, 800_000)
        head = parts(4_010_000, 805_000)
        result = budget.check(head, base)
        self.assertFalse(result["ok"])
        self.assertEqual(result["growth_bytes"], 15_000)
        self.assertIn("+10000 text", result["error"])
        self.assertIn("+5000 rodata", result["error"])
        self.assertIn("4096", result["error"])

    def test_a_diet_passes_and_reports_the_distance_to_the_target(self):
        base = parts(4_000_000, 800_000)
        head = parts(3_700_000, 790_000)
        result = budget.check(head, base)
        self.assertTrue(result["ok"])
        self.assertEqual(result["growth_bytes"], -310_000)
        self.assertEqual(result["to_target_bytes"], 4_490_000 - 4_300_000)

    def test_with_no_base_the_recorded_floor_is_the_judge(self):
        roomy = budget.check(parts(4_000_000, 804_000), None)
        self.assertTrue(roomy["ok"], roomy)
        self.assertEqual(roomy["judged"], "against the recorded floor, with no base to pair against")
        over = budget.check(parts(4_000_000, 810_000), None)
        self.assertFalse(over["ok"])
        self.assertIn("no base to pair against", over["error"])

    def test_the_paired_budget_is_tighter_than_the_cross_host_fallback(self):
        # The paired judge compares two builds made on one host, so 4 kB is all a landing gets. The
        # fallback compares against a floor recorded elsewhere, and the measured cross-host delta on
        # identical source is 2,992 B, so it must not fire below that.
        paired = budget.check(parts(4_000_000, 805_000), parts(4_000_000, 800_000))
        self.assertFalse(paired["ok"])
        self.assertEqual(paired["allowance_bytes"], 4096)
        near = budget.check(parts(4_000_000, 802_900), None)
        self.assertTrue(near["ok"], near)
        self.assertEqual(near["allowance_bytes"], 8192)
        far = budget.check(parts(4_000_000, 810_000), None)
        self.assertFalse(far["ok"])
        self.assertIn("2,992 B measured", far["error"])

    def test_a_waiver_excuses_the_head_it_names_and_no_other(self):
        # A landing that cannot pay for itself records what it spent against its own head branch.
        # The paired budget is unchanged, so every other landing is still judged at 4 kB, and the
        # waiver is spent the moment the branch is squashed away.
        with open(self.floor, "w") as f:
            json.dump({"allowance_bytes": 4096, "fallback_bytes": 8192, "image": 4_800_000,
                       "target_image": 4_300_000,
                       "waivers": [{"ref": "typeck/a-wall", "bytes": 1_936, "reason": "a wall closed"}]}, f)
        base = parts(4_000_000, 800_000)
        head = parts(4_005_000, 801_032)
        self.assertFalse(budget.check(head, base)["ok"])
        waived = budget.check(head, base, "typeck/a-wall")
        self.assertTrue(waived["ok"], waived)
        self.assertEqual(waived["waived_bytes"], 1_936)
        self.assertEqual(waived["allowed_bytes"], 4096 + 1_936)
        self.assertEqual(waived["allowance_bytes"], 4096)
        self.assertEqual(waived["waiver_reason"], "a wall closed")
        # The runner sets `GITHUB_HEAD_REF` for every `pull_request` event, so the waiver must
        # reach a run whose workflow was taken from the base branch and carries no flag.
        saved = os.environ.pop("IMAGE_BUDGET_HEAD_REF", None)
        os.environ["GITHUB_HEAD_REF"] = "typeck/a-wall"
        try:
            from_env = budget.check(head, base)
        finally:
            os.environ.pop("GITHUB_HEAD_REF", None)
            if saved is not None:
                os.environ["IMAGE_BUDGET_HEAD_REF"] = saved
        self.assertTrue(from_env["ok"], from_env)
        self.assertEqual(from_env["waived_bytes"], 1_936)
        # Over a waiver as well is still a red, and the sentence says which two numbers it was
        # judged against rather than pretending the allowance moved.
        over = budget.check(parts(4_009_000, 800_000), base, "typeck/a-wall")
        self.assertFalse(over["ok"])
        self.assertIn("waiver of 1936 B", over["error"])

    def test_the_record_refuses_without_the_writer_flag(self):
        with self.assertRaises(SystemExit) as raised, contextlib.redirect_stdout(io.StringIO()):
            budget.record(parts(), False, None)
        self.assertEqual(raised.exception.code, 3)

    def test_the_record_refuses_to_raise_the_budget_without_a_reason(self):
        with self.assertRaises(SystemExit) as raised, contextlib.redirect_stdout(io.StringIO()) as said:
            budget.record(parts(4_900_000, 800_000), True, None)
        self.assertEqual(raised.exception.code, 3)
        self.assertIn("only ratchets down", said.getvalue())

    def test_the_record_writes_a_raise_that_says_why_and_a_lowering_that_does_not_have_to(self):
        budget.record(parts(3_900_000, 790_000), True, None)
        with open(self.floor) as f:
            written = json.load(f)
        self.assertEqual(written["image"], 4_690_000)
        self.assertEqual(written["text"], 3_900_000)
        self.assertIn("basis", written)
        # A raise is accepted once it is deliberate, and the reason travels with it.
        budget.record(parts(4_950_000, 800_000), True, "a crate that needs 60 kB of surface")
        with open(self.floor) as f:
            raised = json.load(f)
        self.assertEqual(raised["image"], 5_750_000)
        self.assertEqual(raised["reason"], "a crate that needs 60 kB of surface")


class MeasureTest(unittest.TestCase):
    """`measure` reads `size -A`, so the stub writes the one shape it reads."""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.saved_path = os.environ["PATH"]
        os.environ["PATH"] = self.dir.name + os.pathsep + self.saved_path
        self.size = os.path.join(self.dir.name, "size")
        self.binary = os.path.join(self.dir.name, "bustc")
        with open(self.binary, "w") as f:
            f.write("not a binary, only something `size` will be told about\n")

    def tearDown(self):
        os.environ["PATH"] = self.saved_path
        self.dir.cleanup()

    def _stub(self, body):
        with open(self.size, "w") as f:
            f.write("#!/bin/sh\n" + textwrap.dedent(body))
        os.chmod(self.size, os.stat(self.size).st_mode | stat.S_IEXEC)

    def test_the_image_is_text_plus_rodata_and_eh_frame_is_not_in_it(self):
        self._stub("""
            cat <<'TABLE'
            .text             4519109   1675712
            .rodata            892892    112192
            .eh_frame          597184   1074432
            Total             6282166
            TABLE
        """)
        measured = budget.measure(self.binary)
        self.assertEqual(measured["parts"][".text"], 4_519_109)
        self.assertEqual(measured["parts"][".rodata"], 892_892)
        self.assertEqual(measured["image"], 5_412_001)
        self.assertEqual(measured["file"], 6_282_166)

    def test_a_binary_without_rodata_is_refused_rather_than_priced_from_one_section(self):
        self._stub("""
            printf '.text  100  1\\nTotal 100\\n'
        """)
        with self.assertRaises(SystemExit) as raised, contextlib.redirect_stdout(io.StringIO()):
            budget.measure(self.binary)
        self.assertEqual(raised.exception.code, 3)

    def test_a_base_asked_for_and_absent_falls_back_rather_than_failing_the_tree(self):
        self._stub("""
            printf '.text 4000000 1\\n.rodata 800000 1\\nTotal 4800000\\n'
        """)
        saved = budget.FLOOR
        floor = os.path.join(self.dir.name, "floor.json")
        with open(floor, "w") as f:
            json.dump({"allowance_bytes": 4096, "image": 4_800_000}, f)
        budget.FLOOR = floor
        try:
            with contextlib.redirect_stdout(io.StringIO()) as said:
                code = budget.main(["--check", "--bustc", self.binary, "--base", os.path.join(self.dir.name, "absent")])
        finally:
            budget.FLOOR = saved
        self.assertEqual(code, 0)
        self.assertIn("against the recorded floor", said.getvalue())

    def test_an_absent_binary_is_a_refusal_not_an_empty_row(self):
        with self.assertRaises(SystemExit) as raised, contextlib.redirect_stdout(io.StringIO()):
            budget.measure(os.path.join(self.dir.name, "absent"))
        self.assertEqual(raised.exception.code, 3)


if __name__ == "__main__":
    unittest.main()
