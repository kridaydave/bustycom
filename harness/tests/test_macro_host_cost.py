"""The proc-macro hosting block is rendered from an artifact, and the gate is real.

`compiler/slice/macro-host-cost.json` is what a measurement wrote: the peak
resident set of one `#[derive(Greeting)]` expansion for each hosting option, on
the device named in the artifact. `docs/proc-macro-hosting.md` renders its decision
block from that file, so these tests hold the two properties the crew's rules ask
of a published measurement: the page re-derives from the artifact character for
character, and every number in it is gated — edit one and the check fails. A third
test reads the artifact against the intent that produced it, row by row: the
fixture it names is the one committed, every stage carries the readings it claims,
and each derived row is arithmetic on those readings.

Run with the other self-checks: ./busty selftest
"""

import hashlib
import json
import os
import re
import statistics
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SCRIPT = os.path.join(ROOT, "scripts", "macro_host_cost.py")
ARTIFACT = os.path.join(ROOT, "compiler", "slice", "macro-host-cost.json")
FIXTURE = os.path.join(ROOT, "compiler", "slice", "derive", "src", "lib.rs")
PAGE = os.path.join(ROOT, "docs", "proc-macro-hosting.md")

STAGES = ["empty", "load", "expand", "expand5", "process"]
IN_PROCESS = ["empty", "load", "expand", "expand5"]
# What each stage's name claims: a row that expanded fewer times is a stage that
# did not do its work, and it must not be accepted as a reading.
EXPECTED_EXPANSIONS = {"empty": 0, "load": 0, "expand": 1, "expand5": 5, "process": 1}
# A bare number with a unit is a measurement wherever it sits on the page.
NUMBER_WITH_UNIT = re.compile(r"(?<![\w§.])(\d+(?:\.\d+)?)\s?(kB|MB|GB|ms|\u00b5s|us|ns|%)")


def measured_numbers(text):
    """Every reading-shaped number in `text`: `724 kB`, `5.4 MB`, `13 ms`, `3%`.

    Codes (`BUSTY002`), section numbers (`§3`) and identifiers (`proc_macro2`)
    are not readings: a digit inside a word, after a section sign or after a dot is
    part of a name, not a measurement of its own.
    """
    return [match.group(0) for match in NUMBER_WITH_UNIT.finditer(text)]


def run(*args):
    return subprocess.run([sys.executable, SCRIPT, *args], capture_output=True, text=True)


def artifact():
    with open(ARTIFACT) as f:
        return json.load(f)


class BootstrapScopeTest(unittest.TestCase):
    """The instability hatch is one crate's, and the repository says so in a file
    a test reads rather than in a promise a comment makes."""

    def test_the_config_names_exactly_one_crate(self):
        config = os.path.join(ROOT, "compiler", ".cargo", "config.toml")
        with open(config) as f:
            text = f.read()
        self.assertIn('RUSTC_BOOTSTRAP = "busty_macro_host"', text,
                      "the escape hatch must be scoped by crate name, not opened for the workspace")

    def test_no_other_crate_uses_a_feature_gate(self):
        offenders = []
        crates = os.path.join(ROOT, "compiler", "crates")
        for dirpath, _dirs, files in os.walk(crates):
            for name in files:
                if not name.endswith(".rs"):
                    continue
                path = os.path.join(dirpath, name)
                with open(path) as f:
                    if "#![feature(" in f.read():
                        relative = os.path.relpath(path, os.path.join(ROOT, "compiler"))
                        if not relative.startswith(os.path.join("crates", "busty-macro-host")):
                            offenders.append(relative)
        self.assertEqual(offenders, [], "only the macro host may reach an unstable API")


class HostingBlockTest(unittest.TestCase):
    def test_the_page_rederives_from_the_artifact(self):
        result = run("--check")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(json.loads(result.stdout)["ok"])

    def test_every_published_number_is_gated(self):
        result = run("--mutate")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        summary = json.loads(result.stdout)
        self.assertEqual(summary["mutations_caught"], summary["mutations_tried"], "a mutation passed the check")
        self.assertGreater(summary["text_mutations_tried"], 10, "the block publishes too few numbers for the gate to mean anything")
        self.assertEqual(summary["text_mutations_caught"], summary["text_mutations_tried"])
        # ... and the artifact itself, not just the text a renderer wrote from it:
        # a renderer that ignores a field passes every text mutation. Mutating
        # every `load` reading by +1000 is the one that used to pass.
        self.assertGreater(summary["artifact_mutations_tried"], 10, "the artifact carries too few values for the gate to mean anything")
        self.assertEqual(summary["artifact_mutations_caught"], summary["artifact_mutations_tried"],
                         "a mutation of the artifact left the page passing: %r" % (summary["problems"],))

    def test_a_stage_that_expanded_nothing_is_refused(self):
        # The repro from review: `measure --stage expand --dylib /nonexistent`
        # printed `expansions: 0` with an `error` and exited 0, and the gate
        # accepted the row. Written into a copy of the real artifact so the rest
        # of it is valid and only the expansions are wrong.
        data = artifact()
        for stage in data["stages"]:
            if stage["stage"] == "expand":
                stage["expansions"] = 0
                stage["error"] = "host/io: could not read /nonexistent/libnope.so"
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(data, f)
            broken = f.name
        try:
            result = run("--check", "--out", broken)
            self.assertEqual(result.returncode, 4, result.stdout + result.stderr)
            self.assertIn("did not do the work", result.stdout)
        finally:
            os.unlink(broken)

    def test_an_empty_artifact_fails_the_check(self):
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump({"subject": {}, "host": {}, "reps": 0, "stages": [], "derived": []}, f)
            empty = f.name
        try:
            result = run("--check", "--out", empty)
            self.assertEqual(result.returncode, 4, result.stdout + result.stderr)
        finally:
            os.unlink(empty)


class MeasureStepTest(unittest.TestCase):
    def test_the_measure_command_writes_the_artifact_it_uploads(self):
        # The CI step uploads `macro-host-cost.json`; a `--measure --out` that only
        # printed would upload nothing and leave a green job behind it.
        with tempfile.TemporaryDirectory() as scratch:
            out = os.path.join(scratch, "macro-host-cost.json")
            result = run("--measure", "--reps", "1", "--out", out)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertTrue(os.path.isfile(out), "the measure step wrote no artifact")
            with open(out) as f:
                artifact = json.load(f)
            self.assertEqual([stage["stage"] for stage in artifact["stages"]], STAGES)
            self.assertEqual(artifact["host"]["host_rustc"], artifact["host"]["pin"])


class ArtifactIntentTest(unittest.TestCase):
    def test_the_artifact_names_the_fixture_as_committed(self):
        with open(FIXTURE, "rb") as f:
            expected = hashlib.sha256(f.read()).hexdigest()
        self.assertEqual(artifact()["subject"]["fixture_sha256"], expected,
                         "the artifact was measured on a different fixture than the one committed")

    def test_every_stage_carries_the_readings_it_claims(self):
        data = artifact()
        self.assertGreaterEqual(data["reps"], 5)
        seen = []
        for stage in data["stages"]:
            seen.append(stage["stage"])
            self.assertEqual(len(stage["vm_hwm_kb"]), data["reps"], stage["stage"])
            self.assertEqual(len(stage["vm_rss_kb"]), data["reps"], stage["stage"])
            for reading in stage["vm_hwm_kb"]:
                self.assertGreater(reading, 0, "a zero peak is a stage that never ran")
            # The row records what the stage did, not only what it weighed.
            self.assertEqual(stage["expansions"], EXPECTED_EXPANSIONS[stage["stage"]], stage["stage"])
            self.assertIsNone(stage["error"], stage["stage"])
        self.assertEqual(seen, STAGES, "every hosting option was measured, in the documented order")
        self.assertGreater(data["subject"]["dylib_bytes"], 100_000, "the measured dylib is a real debug dylib")

    def test_each_derived_row_is_arithmetic_on_the_stages(self):
        data = artifact()
        medians = {stage["stage"]: int(statistics.median(stage["vm_hwm_kb"])) for stage in data["stages"]}
        # The bound is the in-process population's, not the child-process stage's:
        # that stage is one population away from the deltas it would bound.
        spread = max(max(stage["vm_hwm_kb"]) - min(stage["vm_hwm_kb"])
                     for stage in data["stages"] if stage["stage"] in IN_PROCESS)
        self.assertEqual(data["spread_kb"], spread)
        self.assertIn("in-process stages", data["spread_basis"])
        rows = {row["name"]: row for row in data["derived"]}

        def expected(delta):
            return spread if abs(delta) <= spread else delta

        dylib = rows["loading the dylib into a compiler-shaped process"]
        self.assertEqual(dylib["value"], expected(medians["load"] - medians["empty"]))
        one = rows["one expansion above the loaded dylib"]
        self.assertEqual(one["value"], expected(medians["expand"] - medians["load"]))
        five = rows["five expansions above one"]
        self.assertEqual(five["value"], expected(medians["expand5"] - medians["expand"]))
        for row in data["derived"]:
            self.assertIn(row["unit"], ("kB", "ms"))
            self.assertTrue(row["from"], "a derived row must say what it is derived from")

    def test_the_artifact_was_measured_with_the_pinned_toolchain(self):
        data = artifact()
        self.assertEqual(data["host"]["host_rustc"], data["host"]["pin"],
                         "the host that was measured was built by a different rustc than the pin")
        with open(os.path.join(ROOT, "compiler", "rust-toolchain.toml")) as f:
            match = re.search(r'^channel\s*=\s*"([^"]+)"', f.read(), re.MULTILINE)
        self.assertIsNotNone(match, "the compiler workspace names no toolchain")
        self.assertEqual(match.group(1), data["host"]["pin"],
                         "the artifact's pin is not the pin the workspace commits")

    def test_the_page_carries_no_measurement_outside_the_block(self):
        with open(PAGE) as f:
            page = f.read()
        begin = page.index("<!-- macro-host-cost")
        end = page.index("<!-- /macro-host-cost -->")
        outside = page[:begin] + page[end:]
        # Outside the block the page names codes, section numbers and crate names;
        # it states no measurement there, so no reading escapes the gate. The four
        # needles are present so the empty result below is a pass over them, not a
        # page that happened to avoid them.
        for preserved in ("§3", "BUSTY002", "E0554", "proc_macro2"):
            self.assertIn(preserved, outside, "the page no longer carries %r: the exemption is untested" % preserved)
        measured = measured_numbers(outside)
        self.assertEqual(measured, [], "a reading outside the block is a claim nothing re-derives: %r" % measured)
        # ... and the detector is real: a bare reading put outside the block fails.
        for needle in ("5.4 MB", "724 kB", "13 ms", "3%"):
            self.assertTrue(measured_numbers(outside + "\n" + needle), "the check cannot see %r" % needle)


if __name__ == "__main__":
    unittest.main(verbosity=2)
