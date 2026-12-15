#!/usr/bin/env python3
"""`scripts/check_diagnostics.py` tested against itself.

The value of the check is not that the tree passes: it is that a fabricated
expression in a message fails it. These tests feed the scanner one message at a
time — a placeholder, a language form, a suggestion, and a hand-written
expression — and require the verdicts BUST-227 would have wanted.
"""

import importlib.util
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location(
    "check_diagnostics", ROOT / "scripts" / "check_diagnostics.py")
cd = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(cd)


def scan(text):
    return cd.scan_source("probe/src/lib.rs", text)


class FragmentRule(unittest.TestCase):
    def test_a_member_call_is_hand_written(self):
        self.assertEqual(cd.fragment_problem("w.n.take()"), "member-call")

    def test_an_assignment_is_hand_written(self):
        self.assertEqual(cd.fragment_problem("x = 1"), "assign")

    def test_an_index_is_hand_written(self):
        self.assertEqual(cd.fragment_problem("a[1..3]"), "index")

    def test_a_dereference_is_hand_written(self):
        self.assertEqual(cd.fragment_problem("*w"), "deref")

    def test_a_placeholder_is_the_program(self):
        self.assertIsNone(cd.fragment_problem("{}"))
        self.assertIsNone(cd.fragment_problem("{name}"))

    def test_a_language_form_is_a_description(self):
        for form in ("Box<[T]>", "&mut [T]", "#[repr(transparent)]", "fn main()",
                     "0..=9", "Variant = value", "`*const`"):
            self.assertIsNone(cd.fragment_problem(form), form)

    def test_a_suggestion_is_not_a_claim(self):
        for suggestion in ("iter::once(7i32)", "fold(|acc, n| acc + n)", "a..b",
                           "try_into().unwrap_or(..)"):
            self.assertIsNone(cd.fragment_problem(suggestion), suggestion)

    def test_a_command_line_flag_is_not_rust(self):
        self.assertIsNone(cd.fragment_problem("--emit=obj -o {}"))

    def test_every_shape_that_used_to_slip_is_caught(self):
        # The narrow first pass anchored on a lowercase identifier directly
        # followed by the operator, so every one of these read clean. Each is a
        # shape the wide rules must now reject, with the rule that rejects it.
        shapes = {
            "f().take()": "member-call",
            "Box::new(1).take()": "member-call",
            "W.take()": "member-call",
            ".take()": "member-call",
            "w . n . take ( )": "member-call",
            "s.name": "field",
            "x = Some(1)": "assign",
            "x -= 1": "assign",
            "V[0]": "index",
            "make(1)[0]": "index",
            "*Box::new(1)": "deref",
        }
        for shape, rule in shapes.items():
            with self.subTest(shape=shape):
                self.assertEqual(cd.fragment_problem(shape), rule)


class SourceScan(unittest.TestCase):
    def test_a_fabricated_local_in_a_refusal_is_caught(self):
        source = (
            "fn refusal(_: &mut (), _: u8, what: &str) { let _ = what; }\n"
            "fn probe(diags: &mut ()) {\n"
            "    refusal(diags, 0, \"a by-value receiver on a place that is not a local (`w.n.take()`)\");\n"
            "}\n"
        )
        problems, read = scan(source)
        self.assertGreater(read, 0, "no fragment was read, so the scan proved nothing")
        self.assertEqual([p["fragment"] for p in problems], ["w.n.take()"])

    def test_a_message_that_names_the_program_is_clean(self):
        source = (
            "fn refusal(_: &mut (), _: u8, what: &str) { let _ = what; }\n"
            "fn probe(diags: &mut (), name: &str) {\n"
            "    refusal(diags, 0, &format!(\"a by-value method receiver on a place reached through a pointer or `Box` (`{name}`)\"));\n"
            "}\n"
        )
        problems, read = scan(source)
        self.assertGreater(read, 0)
        self.assertEqual(problems, [])

    def test_a_carrier_inside_a_comment_cannot_sweep_the_file(self):
        # BUST-488: the old fallback read 400 characters past an unbalanced
        # carrier, so a `refusal(` written in prose swallowed the rest of the
        # file and a clean tree read hundreds of problems.
        source = "// refusal(\n" + "\n".join(
            f'const S{i}: &str = "`a[1..3]` x = y";' for i in range(50)) + "\n"
        problems, read = scan(source)
        self.assertEqual(read, 0, "a comment carrier was read as a message")
        self.assertEqual(problems, [])

    def test_a_doc_comment_example_is_not_read(self):
        source = "/// see `refusal(` `w.n.take()` `)` in prose\nfn f() {}\n"
        problems, read = scan(source)
        self.assertEqual((read, problems), (0, []))

    def test_an_err_string_return_is_read(self):
        source = (
            "fn probe() -> Result<(), String> {\n"
            "    return Err(\"a set operation over `w.n.take()`\".to_owned());\n"
            "}\n"
        )
        problems, read = scan(source)
        self.assertEqual([p["fragment"] for p in problems], ["w.n.take()"])

    def test_a_message_field_still_reaches_its_literal(self):
        source = 'struct E { message: String }\nfn f() { let _ = E { message: "a `a[1..3]`".to_owned() }; }\n'
        problems, read = scan(source)
        self.assertEqual([p["fragment"] for p in problems], ["a[1..3]"])


if __name__ == "__main__":
    unittest.main()
