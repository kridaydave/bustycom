#!/usr/bin/env python3
"""The tests for the distance harness's ratio (`scripts/tree_distance.py`).

One question decides whether the ratio is a claim or a coincidence: **which crates it
is over**. The module states the rule itself — "the ratio is only stated when both arms
finish the tree, or over the crates both arms compiled" — and `counted` alone can only
answer for the attempt, so three cases pin the halves the reference arm decides:

* a reference killed at its budget measured part of a tree, and the peak it left is the
  peak of that part: published as "the whole tree" it divides one arm's crate into the
  other arm's crate and states a ratio between two different programs;
* a reference that exited cleanly but never built a crate the attempt did is the same
  shortfall by another route, and the pair over that crate has no denominator;
* both arms finishing the tree still publishes the tree ratio, so the rule narrows
  nothing it should not.

The arms are fictions — a `build_arm` that returns canned cargo messages — so no
compiler runs and nothing is written outside a temporary directory.
"""

import os
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import tree_distance  # noqa: E402

NAMES = {"id:foo": "foo 1.0.0", "id:bar": "bar 1.0.0"}
META = {
    "packages": [{"id": "id:foo", "name": "foo", "version": "1.0.0"},
                 {"id": "id:bar", "name": "bar", "version": "1.0.0"}],
    "resolve": {"nodes": [{"id": "id:foo", "dependencies": ["id:bar"]},
                          {"id": "id:bar", "dependencies": []}]},
}


def artifact(package, name):
    return {"reason": "compiler-artifact", "package_id": package,
            "target": {"name": name, "kind": ["lib"]}}


def invocation(package, peak_kb):
    """What the wrapper logs for one unit: the crate's own peak, keyed by its source."""
    return {"crate": package.split(" ")[0].replace("-", "_"),
            "source": "/tree/%s/src/lib.rs" % package.replace(" ", "-"),
            "argv": [], "wall_s": 1.0, "peak_kb": peak_kb, "tree_peak_kb": peak_kb + 80_000,
            "exit": 0}


def arm(name, messages, invocations, timed_out=False, exit_code=0):
    return {"name": name, "compiler": name, "exit": exit_code, "timed_out": timed_out,
            "wall_s": 1.0, "messages": messages, "invocations": invocations, "stderr_tail": ""}


ATTEMPT = arm("bustc", [artifact("id:bar", "bar"), artifact("id:foo", "foo")],
              [invocation("bar 1.0.0", 6_100), invocation("foo 1.0.0", 7_000)])


class Arguments:
    """The `run` subcommand's arguments, as argparse would hand them over."""

    bustc = sys.executable
    rustc_compiler = "rustc"
    profile = "release"
    jobs = 1
    reps = 1
    timeout = 1800


class RatioScope(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory(prefix="tree-distance-test-")
        self.addCleanup(work.cleanup)
        self.saved = {name: getattr(tree_distance, name) for name in
                      ("WORK", "stage_tree", "metadata", "cargo_version", "rustc_version",
                       "git_rev", "flag_surface", "build_arm")}
        self.addCleanup(self._restore)
        tree_distance.WORK = work.name
        tree_distance.stage_tree = lambda: os.path.join(work.name, "tree")
        tree_distance.metadata = lambda tree: META
        tree_distance.cargo_version = lambda: "cargo 1.96.1"
        tree_distance.rustc_version = lambda: "rustc 1.96.1"
        tree_distance.git_rev = lambda path: "0" * 40
        # The flag probe shells out to the compiler under test; the ratio is not what
        # these cases are about, so it is answered rather than measured.
        tree_distance.flag_surface = lambda reference, bustc, tree: []

    def _restore(self):
        for name, value in self.saved.items():
            setattr(tree_distance, name, value)

    def measured(self, reference):
        arms = {"rustc": reference, "bustc": ATTEMPT}
        tree_distance.build_arm = lambda tag, *a, **k: arms["rustc" if str(tag).startswith("rustc")
                                                            else "bustc"]
        result, code = tree_distance.run(Arguments())
        self.assertEqual(code, 0)
        return result

    def test_a_reference_killed_mid_tree_publishes_no_tree_ratio(self):
        """A partial reference has a peak, and a peak of part of a tree is not the tree's."""
        reference = arm("rustc", [artifact("id:bar", "bar")], [invocation("bar 1.0.0", 62_000)],
                        timed_out=True, exit_code=None)
        result = self.measured(reference)
        self.assertTrue(result["reference"]["timed_out"])
        self.assertIsNone(result["reference"]["exit"])
        self.assertNotEqual((result["ratio"] or {}).get("scope"), "the whole tree",
                            "a reference arm that was killed measured part of the tree, and this ratio "
                            "says it measured all of it")
        # The one crate both arms did build is still priced, and from the same crate on
        # both sides rather than one arm's peak against another's.
        self.assertEqual(result["ratio"]["scope"], "1 crate both arms compiled")
        self.assertEqual(result["ratio"]["rustc_peak_kb"], 62_000)
        self.assertEqual(result["ratio"]["bustc_peak_kb"], 6_100)
        rows = {row["package"]: row for row in result["rows"]}
        self.assertIsNone(rows["foo 1.0.0"]["rustc_peak_kb"])
        self.assertEqual(rows["foo 1.0.0"]["rustc_status"], "blocked")

    def test_a_crate_the_reference_never_built_is_not_in_the_pair(self):
        """A clean exit does not mean every crate was built: the pair counts what both did."""
        reference = arm("rustc", [artifact("id:bar", "bar")], [invocation("bar 1.0.0", 62_000)])
        result = self.measured(reference)
        self.assertNotEqual((result["ratio"] or {}).get("scope"), "the whole tree")
        self.assertEqual(result["ratio"]["crates"], 1)

    def test_a_finished_tree_still_publishes_the_tree_ratio(self):
        """Both arms finished, so the tree is the scope — the rule narrows nothing here."""
        reference = arm("rustc", [artifact("id:bar", "bar"), artifact("id:foo", "foo")],
                        [invocation("bar 1.0.0", 62_000), invocation("foo 1.0.0", 150_000)])
        result = self.measured(reference)
        self.assertEqual(result["ratio"]["scope"], "the whole tree")
        self.assertEqual(result["ratio"]["crates"], 2)
        self.assertEqual(result["ratio"]["ratio"], 21.43)


class FlagProbe(unittest.TestCase):
    """A flag the probe cannot read is not a flag the compiler took.

    `flag_surface` asks the compiler under test whether it accepts each flag, and the
    only refusal it used to recognise was a diagnostic on the compiler's own arguments.
    Everything else — silence with a non-zero exit, an error about the probe's source —
    fell through to `accepted`, so a compiler that crashed on a flag was recorded as
    taking it. The three stubs below are that input and the two answers that are real.
    """

    SPEC = ["--cfg", 'feature="serde"']

    def surface(self, body):
        work = tempfile.mkdtemp(prefix="flag-probe-test-")
        self.addCleanup(shutil.rmtree, work, True)
        td = tree_distance
        saved_work = td.WORK
        td.WORK = work
        self.addCleanup(setattr, td, "WORK", saved_work)
        stub = os.path.join(work, "bustc")
        with open(stub, "w") as f:
            f.write("#!/bin/sh\n" + body)
        os.chmod(stub, 0o755)
        reference = {"invocations": [{"crate": "csv_core", "argv": ["rustc", "--crate-name", "csv_core"]
                                      + self.SPEC + ["src/lib.rs"]}]}
        table = tree_distance.flag_surface(reference, stub, None)
        rows = {row["spec"]: row["bustc"] for row in table if row["spec"] != "--crate-name"}
        self.assertEqual(sorted(rows), ["--cfg " + self.SPEC[1]], "the probe did not reach the flag")
        return rows["--cfg " + self.SPEC[1]]

    def test_a_clean_exit_is_accepted(self):
        self.assertEqual(self.surface("exit 0\n"), "accepted")

    def test_a_diagnostic_on_the_compilers_own_arguments_is_refused(self):
        self.assertEqual(self.surface(
            "echo '{\"message\":{\"level\":\"error\",\"message\":\"unknown flag\","
            "\"spans\":[{\"line_start\":0}]}}'\nexit 1\n"), "refused")

    def test_silence_with_a_failed_exit_is_unproven(self):
        """A compiler that died on the flag never looked at it."""
        self.assertEqual(self.surface("exit 1\n"), "unproven")
        self.assertEqual(self.surface("exit 139\n"), "unproven")

    def test_an_error_about_the_probes_source_is_unproven(self):
        self.assertEqual(self.surface(
            "echo '{\"message\":{\"level\":\"error\",\"message\":\"bad token\","
            "\"spans\":[{\"file_name\":\"probe.rs\",\"line_start\":1}]}}'\nexit 1\n"), "unproven")

    def test_an_error_with_no_span_is_unproven(self):
        self.assertEqual(self.surface(
            "echo '{\"message\":{\"level\":\"error\",\"message\":\"and then?\",\"spans\":[]}}'"
            "\nexit 1\n"), "unproven")


if __name__ == "__main__":
    unittest.main()
