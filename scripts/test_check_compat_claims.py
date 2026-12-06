#!/usr/bin/env python3
"""The compatibility page's claims check, tested against itself.

The value of `scripts/check_compat_claims.py` is not that it passes: it is that it
fails when a published number moves. These tests edit the page — one number, one
block, one pointer at a time — and require the check to catch it, which is the
only evidence that the gate has teeth.
"""

import importlib.util
import json
import re
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location(
    "check_compat_claims", ROOT / "scripts" / "check_compat_claims.py")
cc = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(cc)


class ClaimsPage(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.m = json.loads(cc.ARTIFACT.read_text())
        cls.text = cc.DOC.read_text()

    def test_the_page_matches_its_artifact(self):
        self.assertEqual(cc.check(self.text, self.m), [],
                         "docs/compat-inventory.md no longer re-derives from inventory.json")

    def test_every_block_is_on_the_page(self):
        for key in cc.RENDERERS:
            begin, end = cc.markers(key)
            self.assertIn(begin, self.text, f"block {key} is missing its opening marker")
            self.assertIn(end, self.text, f"block {key} is missing its closing marker")

    def test_an_edited_number_fails(self):
        # The first published figure in the tree block, moved by one.
        begin, end = cc.markers("tree")
        start = self.text.index(begin) + len(begin)
        stop = self.text.index(end, start)
        body = self.text[start:stop]
        mo = re.search(r"\d[\d,]*", body)
        self.assertIsNotNone(mo, "the tree block publishes no number")
        raw = mo.group(0)
        val = int(raw.replace(",", ""))
        bumped = f"{val + 1:,}" if "," in raw else str(val + 1)
        edited = self.text[:start] + body[:mo.start()] + bumped + body[mo.end():] + self.text[stop:]
        self.assertNotEqual(edited, self.text)
        self.assertTrue(cc.check(edited, self.m), "a one-number edit in a block was not caught")

    def test_an_edited_prose_number_fails(self):
        # A figure in the prose carries its field in an anchor, and the check has
        # to re-derive it exactly like a table cell.
        mo = cc.ANCHOR.search(self.text)
        self.assertIsNotNone(mo, "the page has no anchored prose figure")
        raw = mo.group(1)
        val = int(raw.replace(",", ""))
        bumped = f"{val + 1:,}" if "," in raw else str(val + 1)
        edited = self.text[:mo.start(1)] + bumped + self.text[mo.end(1):]
        self.assertTrue(cc.check(edited, self.m), "a prose figure was edited and not caught")

    def test_every_number_on_the_page_is_caught(self):
        result = cc.mutations(self.text, self.m)
        self.assertGreater(result["caught"], 0)
        self.assertEqual(result["missed"], [], f"uncaught numbers: {result['missed'][:5]}")

    def test_an_unknown_pointer_is_a_failure_not_a_blank(self):
        with self.assertRaises(ValueError):
            cc.render("the tree has {{tree.not_a_field}} crates", self.m)

    def test_the_ledger_names_every_pointer_the_page_publishes(self):
        ledger = (ROOT / "docs" / "claim-ledger.md").read_text()
        self.assertEqual(cc.ledger_problems(self.m, ledger), [])

    def test_a_block_marker_without_a_close_is_an_error(self):
        begin, _ = cc.markers("tree")
        with self.assertRaises(ValueError):
            cc.render(begin + "\n", self.m)


if __name__ == "__main__":
    unittest.main(verbosity=2)
