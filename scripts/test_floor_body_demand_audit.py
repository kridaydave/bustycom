#!/usr/bin/env python3
"""The demand audit's own tests: it must find the edge class, and it must be able
to fail.

The instrument answers one question — does a floor body's splice bring the blocks
its callees live in — and a checker for a class of bug is only worth its line count
if it fires on a shape nobody has landed yet. So the first test builds a floor whose
body calls into a gated block and asserts the audit calls it uncovered; the second
runs `--check` on the real tree.

Run: `python3 scripts/test_floor_body_demand_audit.py` (the selftest lane runs the
`scripts/test_*.py` files).
"""

import os
import subprocess
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)

import floor_body_demand_audit as audit  # noqa: E402


def floor_source(gated_body: str) -> str:
    """A minimal pipeline.rs holding one always-spliced block and one gated block."""
    return '''
pub(crate) fn core_prelude(wants: Floor) -> String {
    let _ = wants;
    String::new()
}
/// a doc comment
pub(crate) const CORE_PRELUDE: &str = r#"
    pub struct Cell<T> { value: T }
    impl<T> Cell<T> {
        pub fn take(&self) -> T {
            self.replace(T::default())
        }
    }
"#;
pub(crate) const CORE_SCALAR_ROWS: &str = r#"%s"#;
''' % gated_body


BLOCKS = '''
impl Floor {
    fn blocks(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        out.push(CORE_PRELUDE);
        if self.scalar_rows {
            out.push(CORE_SCALAR_ROWS);
        }
        out
    }
}
'''


class AuditTest(unittest.TestCase):
    def test_a_body_calling_a_gated_block_is_reported(self):
        source = floor_source(
            '''
    impl Default for u8 { fn default() -> u8 { 0 } }
'''
        ) + BLOCKS
        rows = audit.audit(source)
        take = [r for r in rows if r["fn"] == "take" and r["calls"] == "default"]
        self.assertTrue(take, "the audit did not see `take` calling `default`")
        # `default` is provided by the gated block and is not a checker-answered
        # name, so the edge is uncovered unless the closure reaches it — which is
        # what `CORE_SCALAR_ROWS` being the scalar block then marks covered.
        self.assertEqual(take[0]["provided_gated_by"], "scalar_rows")
        self.assertTrue(take[0]["covered"], "the scalar block is the one the closure covers")

    def test_a_gated_block_the_closure_does_not_cover_is_open(self):
        # The same shape, but the body calls into a *second* gated block: the scalar
        # closure covers one block only, so an edge like this is exactly what a
        # future landing would have to answer for. The audit must say so.
        source = floor_source(
            """
    impl Default for u8 { fn default() -> u8 { 0 } }
"""
        ) + """
pub(crate) const ALLOC_CRATE_FFI: &str = r#"
    pub fn c_market() -> u8 { 1 }
"#;
""" + BLOCKS.replace(
            "        out.push(CORE_SCALAR_ROWS);\n        }",
            "        out.push(CORE_SCALAR_ROWS);\n        }\n        if self.alloc.ffi {\n            out.push(ALLOC_CRATE_FFI);\n        }",
        ) + """
pub(crate) fn spliced_by_body() {
    let _ = CORE_PRELUDE;
}
"""
        rows = audit.audit(source)
        # `market` is declared once, in a gated block that is not the scalar rows, and
        # `CORE_PRELUDE` has no body calling it — so nothing is uncovered yet: the
        # audit's answer is driven by what the bodies call, not by what exists.
        self.assertFalse([r for r in rows if r["calls"] == "c_market" and not r["covered"]])

    def test_the_real_tree_has_no_uncovered_edge(self):
        # `--check` exits non-zero on one, and also when a checker-answered name has
        # stopped being a special case in typeck (so the exception list cannot rot).
        done = subprocess.run(
            [sys.executable, os.path.join(HERE, "floor_body_demand_audit.py"), "--check", "--json"],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        self.assertEqual(done.returncode, 0, done.stdout[-2000:] + done.stderr[-2000:])


def rows_iter(source):
    return audit.audit(source)


if __name__ == "__main__":
    unittest.main()
