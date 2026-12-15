#!/usr/bin/env python3
"""A promotion flips a refusal's demand keys with its kind, and nothing else.

`promote_outgrown` is how the `derive` writer takes a `refuse` row the compiler has
outgrown and makes it a `pass` row. A `refuse` header is `kind`, `code`, `phrase`,
`stdout`, `exit`; a `pass` header carries no `code` and no `phrase`, and the case
parser refuses one. So a promotion that dropped only `code` produced a case file
that could not be read — the row would have failed for a header error after the
writer had already recorded the promotion on master.

The prose above the header and the source below `// ---` are the case's own record
of why it exists, so they are left byte for byte.

  ./scripts/test_conformance_promote.py     # unittest, exit 1 when a claim breaks
"""

import os
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)

import conformance as cf  # noqa: E402

REFUSAL = """// kind = "refuse"
// code = "BUSTY002"
// phrase = "`Wrap<&dyn E>` has no layout in this build"
// stdout = "true\\n"
// exit = 0
//
// A body's own annotation names an instantiation this build cannot lay out.
// ---
fn main() {
    println!("true");
}
"""


class Promotion(unittest.TestCase):
    def promote(self, text, stdout="true\n", exit_code=0):
        root = tempfile.mkdtemp()
        path = os.path.join(root, "case.rs")
        with open(path, "w", encoding="utf-8") as f:
            f.write(text)
        cf.rewrite_promoted_case(path, stdout, exit_code)
        with open(path, encoding="utf-8") as f:
            return path, f.read()

    def test_a_promoted_case_is_a_case_the_parser_reads(self):
        path, promoted = self.promote(REFUSAL)
        case = cf.parse_case(path)
        self.assertEqual(case["kind"], "pass")
        self.assertIsNone(case["expect_code"])
        self.assertIsNone(case["expect_phrase"])
        self.assertEqual(case["expect_stdout"], "true\n")
        self.assertEqual(case["expect_exit"], 0)

    def test_the_prose_and_the_source_are_left_alone(self):
        _, promoted = self.promote(REFUSAL)
        self.assertIn("// A body's own annotation names an instantiation this build cannot lay out.", promoted)
        self.assertIn('fn main() {\n    println!("true");\n}\n', promoted)

    def test_the_observation_replaces_the_old_stdout(self):
        _, promoted = self.promote(REFUSAL, stdout="1 2\n", exit_code=3)
        self.assertIn('// stdout = "1 2\\n"', promoted)
        self.assertIn("// exit = 3", promoted)


if __name__ == "__main__":
    unittest.main()
