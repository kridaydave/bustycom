"""The slice's README block is rendered from an artifact, and the gate is real.

`compiler/slice/phase-stamps.json` is what a run wrote: `cargo build` with `RUSTC`
naming `bustyc`, the executable it produced, and the driver's `VmHWM` readings at
every phase boundary. The README block is rendered from that file, so these tests
hold the two properties the crew's rules ask of a published measurement: the page
re-derives from the artifact character for character, and every number in it is
gated — edit one and the check fails. A third test reads the artifact against the
intent that produced it, row by row: the subject it names is the fixture as
committed, the program printed what the fixture says, and the phases are the
driver's documented order with a reading on each.

Run with the other self-checks: ./busty selftest
"""

import json
import os
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SCRIPT = os.path.join(ROOT, "scripts", "compiler_slice.py")
ARTIFACT = os.path.join(ROOT, "compiler", "slice", "phase-stamps.json")
FIXTURE = os.path.join(ROOT, "compiler", "slice", "hello", "src", "main.rs")
PAGE = os.path.join(ROOT, "README.md")

# `busty_driver::PHASE_ORDER`, spelled out: the artifact is compared against the
# documented order, not against whatever the driver happens to emit.
PHASES = ["parse", "expand", "lower", "resolve", "coherence", "typeck", "mir",
          "borrowck", "mono", "codegen", "link"]


def run(*args):
    return subprocess.run([sys.executable, SCRIPT, "--json", *args], capture_output=True, text=True)


class SliceBlockTest(unittest.TestCase):
    def test_the_page_rederives_from_the_artifact(self):
        result = run("--check")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(json.loads(result.stdout)["ok"])

    def test_every_published_number_is_gated(self):
        result = run("--mutate")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        tried, caught = json.loads(result.stdout)["mutations_caught"]
        self.assertEqual(caught, tried, "a mutation of the block passed the check")
        self.assertGreater(tried, 20, "the block publishes too few numbers for the gate to mean anything")

    def test_one_edited_number_fails_the_check(self):
        with open(PAGE) as f:
            page = f.read()
        marker = "| parse | "
        start = page.index(marker) + len(marker)
        end = page.index("|", start)
        edited = page[:start] + "999999 " + page[end:]
        with tempfile.NamedTemporaryFile("w", suffix=".md", delete=False) as f:
            f.write(edited)
            path = f.name
        try:
            result = run("--check", "--page", path)
        finally:
            os.unlink(path)
        self.assertNotEqual(result.returncode, 0, "a hand-edited row passed the check")
        self.assertIn("does not re-derive", json.loads(result.stdout)["problems"][0])

    def test_an_artifact_that_stamped_no_phase_fails(self):
        with open(ARTIFACT) as f:
            artifact = json.load(f)
        artifact["stamps"] = []
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(artifact, f)
            path = f.name
        try:
            result = run("--check", "--artifact", path)
        finally:
            os.unlink(path)
        self.assertNotEqual(result.returncode, 0, "a run that stamped no phase passed as a measurement")
        self.assertIn("no phase stamp", json.loads(result.stdout)["problems"][0])

    def test_a_missing_artifact_fails_rather_than_passing_on_nothing(self):
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            f.write("{}")
            path = f.name
        try:
            result = run("--check", "--artifact", path)
        finally:
            os.unlink(path)
        self.assertNotEqual(result.returncode, 0, "an empty artifact passed as a measurement")
        self.assertTrue(json.loads(result.stdout)["problems"])

    def test_the_artifact_matches_the_intent_that_produced_it(self):
        with open(ARTIFACT) as f:
            artifact = json.load(f)
        with open(FIXTURE) as f:
            source = f.read()
        self.assertEqual(artifact["subject"]["source"], source, "the artifact names another program than the fixture")
        self.assertEqual(artifact["subject"]["path"], "compiler/slice/hello/src/main.rs")
        self.assertEqual(artifact["program"]["stdout"], "hello\n", "the run's own stdout")
        self.assertEqual(artifact["program"]["exit"], 0)
        self.assertEqual([stamp["phase"] for stamp in artifact["stamps"]], PHASES,
                         "one stamp per phase, in the driver's documented order")
        for stamp in artifact["stamps"]:
            self.assertGreater(stamp["vm_hwm_kb"], 0, "%s stamped no peak resident set" % stamp["phase"])
            self.assertGreater(stamp["vm_rss_kb"], 0, "%s stamped no resident set" % stamp["phase"])
        self.assertEqual(artifact["stamps"][0]["defs"], 0, "nothing is lowered at the parse boundary")
        lowered = artifact["stamps"][PHASES.index("lower")]
        self.assertEqual((lowered["defs"], lowered["bodies"]), (1, 1), "the slice is one def and one body")


if __name__ == "__main__":
    unittest.main()
