"""The object suite's verdicts: a refusal is not a difference.

The suite once compared rustc's object against this build's refusal, printed the
row as a mismatch, and the claim ledger quoted the total as a codegen result.
These tests pin the three verdicts — `identical`, `differing`, `unavailable` —
and the gate rule that a case nobody could compare fails the suite by name.

A stub compiler stands in for the second rustc, so the tests need one toolchain
and no build of bustc: the stubs forward to the host's rustc except in the one
behaviour under test (refuse a named crate, refuse everything, emit a perturbed
object).

Run with the other self-checks: python3 -m unittest harness.tests.test_equiv_verdicts
"""

import os
import subprocess
import sys
import tempfile
import textwrap
import unittest
import importlib.util

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

VALID = """pub fn sum(a: u32, b: u32) -> u32 {
    a.wrapping_add(b)
}
"""

STUB = textwrap.dedent(
    """\
    #!{python}
    import os, subprocess, sys
    RUSTC = {rustc!r}
    MODE = {mode!r}
    args = sys.argv[1:]
    if args == ["-vV"]:
        sys.exit(subprocess.run([RUSTC] + args).returncode)
    wall = any(arg.endswith("wall.rs") for arg in args)
    if MODE == "refuse_all" or (MODE == "refuse_wall" and wall):
        sys.stderr.write("error[BUSTY002]: this build does not implement that\\n")
        sys.exit(1)
    rc = subprocess.run([RUSTC] + args).returncode
    if MODE == "perturb_ok" and not wall:
        obj = args[args.index("-o") + 1] if "-o" in args else None
        if obj and os.path.exists(obj):
            with open(obj, "ab") as handle:
                handle.write(b"\\0")
    sys.exit(rc)
    """
)


def rustc():
    """The reference compiler: `EQUIV_RUSTC` if set, else the host's sysroot rustc."""
    if os.environ.get("EQUIV_RUSTC"):
        return os.environ["EQUIV_RUSTC"]
    sysroot = subprocess.run(["rustc", "--print", "sysroot"], capture_output=True,
                             text=True, check=True).stdout.strip()
    return os.path.join(sysroot, "bin", "rustc")


def load_equiv():
    path = os.path.join(ROOT, "scripts", "equiv.py")
    spec = importlib.util.spec_from_file_location("equiv_under_test", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class ObjectVerdicts(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.equiv = load_equiv()
        cls.root = tempfile.mkdtemp(prefix="equiv-verdicts-")
        cls.crates = os.path.join(cls.root, "crates")
        cls.outdir = os.path.join(cls.root, "out")
        os.makedirs(cls.crates)
        os.makedirs(cls.outdir)
        for name in ("ok.rs", "wall.rs"):
            with open(os.path.join(cls.crates, name), "w") as handle:
                handle.write(VALID)
        cls.equiv.CRATES = cls.crates
        cls.equiv.KNOWN = os.path.join(cls.root, "no-known-differences.json")
        cls.rustc = rustc()
        cls.reference = cls.equiv.Compiler("reference", cls.rustc)

    def stub(self, mode):
        path = os.path.join(self.root, f"stub-{mode}")
        with open(path, "w") as handle:
            handle.write(STUB.format(python=sys.executable, rustc=self.rustc, mode=mode))
        os.chmod(path, 0o755)
        return self.equiv.Compiler(mode, path)

    def suite(self, candidate):
        return self.equiv.object_suite(self.reference, candidate, self.outdir)

    def test_comparable_cases_pass(self):
        data = self.suite(self.stub("passthrough"))
        self.assertTrue(data["ok"], data["reason"])
        self.assertEqual(data["cases"], 4)
        self.assertEqual(data["available"], 4)
        self.assertEqual(data["unavailable"], 0)
        self.assertEqual(data["differing"], 0)

    def test_a_candidate_refusal_is_unavailable_and_never_a_difference(self):
        data = self.suite(self.stub("refuse_wall"))
        self.assertFalse(data["ok"])
        self.assertEqual(data["differing"], 0, "a refusal was counted as a codegen difference")
        self.assertEqual(sorted(data["unavailable_cases"]), ["wall.rs@o0", "wall.rs@o3"])
        rows = {row["case"]: row for row in data["rows"]}
        self.assertEqual(rows["wall.rs@o0"]["verdict"], "unavailable")
        self.assertEqual(rows["wall.rs@o0"]["unavailable_sides"], ["candidate"])
        self.assertIsNone(rows["wall.rs@o0"]["candidate"])
        self.assertIn("candidate produced no object", rows["wall.rs@o0"]["diagnosis"])
        self.assertEqual(rows["ok.rs@o0"]["verdict"], "identical")

    def test_the_row_names_the_reference_when_it_produced_nothing(self):
        stub = self.stub("refuse_wall")
        data = self.equiv.object_suite(stub, self.reference, self.outdir)
        rows = {row["case"]: row for row in data["rows"]}
        self.assertEqual(rows["wall.rs@o0"]["verdict"], "unavailable")
        self.assertEqual(rows["wall.rs@o0"]["unavailable_sides"], ["reference"])

    def test_every_unavailable_case_fails_closed(self):
        data = self.suite(self.stub("refuse_all"))
        self.assertFalse(data["ok"])
        self.assertEqual(data["available"], 0)
        self.assertEqual(data["differing"], 0)
        self.assertEqual(data["unavailable"], 4)
        self.assertIn("every case was unavailable (4 of 4)", data["reason"])

    def test_a_real_object_difference_still_reads_as_a_difference(self):
        data = self.suite(self.stub("perturb_ok"))
        rows = {row["case"]: row for row in data["rows"]}
        self.assertEqual(rows["ok.rs@o0"]["verdict"], "differing")
        self.assertEqual(data["differing"], 2)
        self.assertEqual(data["unavailable"], 0)
        self.assertIn("first_difference", rows["ok.rs@o0"])
        self.assertFalse(data["ok"])


if __name__ == "__main__":
    unittest.main()
