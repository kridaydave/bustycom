#!/usr/bin/env python3
"""The stub-body audit's own tests: it must find the class, and it must be able to fail.

A checker for a class of bug is worth its line count only if it fires on a shape
nobody has landed yet. `File::flush` is that shape and the tests hold it down twice:
once as a stub the registrar has no row for, and once as a stub whose *name* is
registered for another type (`Formatter::flush`) — the collision that made a
name-only rule pass the very bug it was written for.

Run: `python3 scripts/test_stub_body_audit.py -v` (the selftest lane runs the
`scripts/test_*.py` files).
"""

import os
import subprocess
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)

import stub_body_audit as audit  # noqa: E402


def prelude_source(body: str, extra: str = "") -> str:
    """A minimal driver source: one registrar, one fragment holding one body."""
    return '''
pub fn classify(store: &mut Store) -> bool {
    let (Ok(fs), Ok(io)) = (spliced("fs"), spliced("io")) else {
        return false;
    };
    let file = item(fs, "File", true);
    let fs_open = item(fs, "open", false);
    let routines = [
        (file, "open", Intrinsic::FileOpen),
        (file, "write", Intrinsic::FileWrite),
    ];
%s
}
pub(crate) const FRAGMENTS: &[(&str, &str)] = &[
    ("fs", r#"    pub mod fs {
        pub struct File {
            fd: i64,
        }

        impl File {
%s
        }
    }
"#),
];
''' % (extra, body)


def store_source(fmt_rows=('"flush" => Intrinsic::Flush,\n            "open" => Intrinsic::Open,')) -> str:
    return '''
impl Intrinsic {
    pub fn of(method: &str) -> Option<Intrinsic> {
        Some(match method {
            %s
            _ => return None,
        })
    }
}
''' % (fmt_rows,)


PIPELINE = '''
const CORE_FMT_ROWS: &str = r#"
    impl Formatter {
        pub fn flush(&mut self) {
            loop {}
        }
    }
    pub unsafe fn unreachable_unchecked() -> ! {
        loop {}
    }
    fn __busty_size_of<T>() -> usize {
        loop {}
    }
"#;
'''


def rows(body: str, extra: str = "", forms=None):
    """The audit's rows for one fragment body, with a store that registers `flush` for Formatter."""
    store = store_source() if forms is None else forms
    return audit.audit(prelude_source(body, extra), store, "const EMPTY: &str = r#\"\"#;\n")


class TheRegistrarIsReadFromTheSource(unittest.TestCase):
    def test_a_method_the_registrar_names_passes(self):
        rows_, _, _ = rows("            pub fn write(&mut self) {\n                self.fd = 1;\n            }")
        self.assertEqual(rows_, [])

    def test_a_name_registered_for_another_type_does_not_answer_this_one(self):
        """`Formatter::flush` is registered; `File::flush` is not, and must not borrow its row."""
        rows_, registered, _ = rows("            pub fn flush(&mut self) {\n                loop {}\n            }")
        self.assertIn(("Formatter", "flush"), registered)
        self.assertNotIn(("File", "flush"), registered)
        self.assertIsNone(rows_[0]["answered"], rows_[0])

    def test_a_variable_bound_by_a_tuple_binding_names_its_module(self):
        """`let (Ok(fs), …) = (spliced("fs"), …)` is how `item(fs, "open")` gets its owner."""
        rows_, registered, _ = rows("            pub fn open(&mut self) {\n                loop {}\n            }")
        self.assertIn(("fs", "open"), registered)
        self.assertTrue(rows_[0]["answered"])

    def test_a_routines_row_names_its_type(self):
        rows_, registered, _ = rows("            pub fn write(&mut self) {\n                loop {}\n            }")
        self.assertIn(("File", "write"), registered)
        self.assertTrue(rows_[0]["answered"])


class TheThreeClauses(unittest.TestCase):
    def test_an_intrinsic_name_is_answered_by_the_backend(self):
        rows_, _, _ = rows("            fn __busty_size_of<T>() -> usize {\n                loop {}\n            }")
        self.assertIn("intrinsic_call", rows_[0]["answered"])

    def test_a_diverging_signature_is_the_divergence_it_promises(self):
        rows_, _, _ = rows("            pub unsafe fn unreachable_unchecked() -> ! {\n                loop {}\n            }")
        self.assertIn("-> !", rows_[0]["answered"])

    def test_todo_and_unimplemented_are_stubs(self):
        for body in ("todo!()", "unimplemented!()"):
            rows_, _, _ = rows("            pub fn missing(&mut self) {\n                %s\n            }" % body)
            self.assertIsNone(rows_[0]["answered"], body)

    def test_a_declaration_without_a_body_is_not_a_stub(self):
        rows_, _, _ = rows("            pub fn flush(&mut self) -> Result<(), Error>;")
        self.assertEqual(rows_, [])


class TheAuditCanFail(unittest.TestCase):
    def test_a_stub_with_nothing_behind_it_is_unanswered_and_names_its_place(self):
        rows_, _, _ = rows("            pub fn sync(&mut self) {\n                loop {}\n            }")
        self.assertIsNone(rows_[0]["answered"])
        self.assertEqual(rows_[0]["name"], "sync")
        self.assertEqual(rows_[0]["owner"], "File")
        self.assertIn("prelude.rs", rows_[0]["file"])
        message = audit.report(rows_, [])
        self.assertIn("`sync` in `File`", message)
        self.assertIn("prelude.rs:", message)
        self.assertIn("fix:", message)

    def test_a_registrar_this_audit_cannot_read_fails_the_check(self):
        """Blind, not silent: a missing table is a failure, never a pass."""
        with open(os.path.join(ROOT, "scripts", "stub_body_audit.py"), encoding="utf-8") as f:
            self.assertIn("--check", f.read())
        spots = audit.blind_spots(prelude_source(""), store_source().replace("pub fn of(method: &str)", "pub fn renamed(method: &str)"))
        self.assertEqual([spot["source"] for spot in spots if not spot["found"]], [audit.STORE + ": Intrinsic::of"])

    def test_the_real_tree_has_no_stub_with_nothing_behind_it(self):
        result = subprocess.run(
            [sys.executable, os.path.join(HERE, "stub_body_audit.py"), "--check", "--json"],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        self.assertEqual(result.returncode, 0, result.stderr[-2000:])


class TheFloorBlocksAreRead(unittest.TestCase):
    def test_a_const_block_and_a_fragments_row_are_both_scanned(self):
        rows_, _, _ = rows("            pub fn open(&mut self) {\n                loop {}\n            }")
        self.assertEqual(len(rows_), 1)
        pipeline_rows, _, _ = audit.audit(prelude_source(""), store_source(), PIPELINE)
        names = [row["name"] for row in pipeline_rows]
        self.assertEqual(names, ["flush", "unreachable_unchecked", "__busty_size_of"])
        self.assertIn("Formatter", pipeline_rows[0]["answered"])
        self.assertIn("-> !", pipeline_rows[1]["answered"])


if __name__ == "__main__":
    unittest.main()
