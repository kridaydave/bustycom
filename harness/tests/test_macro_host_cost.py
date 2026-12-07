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
import importlib.util
import json
import os
import re
import statistics
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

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
# The derived rows the artifact must carry, by the names the script writes.
LOAD_ROW = "opening and scanning the proc-macro dylib in a compiler-shaped process"
EXPANSION_ROW = "one expansion above the loaded and scanned dylib"
IN_PROCESS_EXPANSION_ROW = "one expansion in a compiler-shaped process (open, scan, dlopen, expand)"
FIVE_ROW = "five expansions above one"
LOAD_WALL_ROW = "opening and scanning a proc-macro dylib (scan + dlopen), wall"
EXPANSION_WALL_ROW = "one expansion's stage (open, scan, dlopen, one expansion), wall"
# The child-process stage's peak, printed from a stage median rather than a row;
# it is a published row all the same, and the prose beside it names the number.
PROCESS_ROW = "a child host's peak, one expansion"
WALL_DECIMALS = 3
# A bare number with a unit is a measurement wherever it sits on the page.
NUMBER_WITH_UNIT = re.compile(r"(?<![\w§.])(\d+(?:\.\d+)?)\s?(kB|MB|GB|ms|\u00b5s|us|ns|%)")

# A ratio spelled in words is a measurement too. "lands within a few per cent of
# it" and "reached nearly a factor of two" state a quantity with no digit for the
# unit pattern above to attach to, so a guard that reads only digits passes them:
# both were on this page until the round-5 review.
NUMBER_WORD = r"(?:one|two|three|four|five|six|seven|eight|nine|ten|a\s+few|a\s+couple\s+of|several)"
SPELLED_QUANTITY = re.compile(
    r"\b(?:"
    r"factor\s+of\s+(?:" + NUMBER_WORD + r"|\d+)\b"
    r"|twice(?![-\w])"
    r"|doubl(?:e|ed|es|ing)(?![-\w])"
    r"|halv(?:e|es|ed|ing)(?![-\w])"
    r"|half(?![-\w])"
    r"|a\s+(?:third|quarter|tenth)\b"
    r"|" + NUMBER_WORD + r"[\s-]*fold\b"
    r"|" + NUMBER_WORD + r"\s+per\s*cent\b"
    r")",
    re.IGNORECASE,
)


def measured_numbers(text):
    """Every reading-shaped number in `text`: `724 kB`, `5.4 MB`, `13 ms`, `3%`,
    `nearly a factor of two`, `a few per cent`.

    Codes (`BUSTY002`), section numbers (`§3`) and identifiers (`proc_macro2`)
    are not readings: a digit inside a word, after a section sign or after a dot is
    part of a name, not a measurement of its own. A quantity spelled in words is a
    reading with no unit to catch it, so it is caught by its own pattern.
    """
    found = [(match.start(), match.group(0)) for match in NUMBER_WITH_UNIT.finditer(text)]
    found += [(match.start(), match.group(0)) for match in SPELLED_QUANTITY.finditer(text)]
    return [match for _, match in sorted(found)]


def run(*args):
    return subprocess.run([sys.executable, SCRIPT, *args], capture_output=True, text=True)


def load_script():
    """The script as a module, for the readings a subprocess's exit code cannot show."""
    spec = importlib.util.spec_from_file_location("macro_host_cost", SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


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

    def test_the_mutation_sweep_covers_every_published_row_removal(self):
        # A removal is not an edit: deleting the child-host row from `render()` left
        # `--check --mutate` green (every mutation edited a number that was still
        # there), while the page lost the 3788 kB floor its own prose points at. The
        # sweep now deletes each published row in turn.
        result = run("--mutate")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        summary = json.loads(result.stdout)
        self.assertEqual(summary["row_removals_caught"], summary["row_removals_tried"],
                         "a removed row passed: %r" % (summary["problems"],))
        # One per stage row, one per derived row, and the child host's peak.
        self.assertEqual(summary["row_removals_tried"], len(STAGES) + 6 + 1)

    def test_a_renderer_that_stops_publishing_a_row_fails_the_check(self):
        # The block and the page agree on a row that is gone when the renderer is
        # the thing that lost it and `--write` regenerated the page from it, so a
        # check that only compares the two cannot see it. The check holds the block
        # to the rows the artifact publishes instead.
        module = load_script()
        data = artifact()
        full = module.render(data)
        for dropped in (PROCESS_ROW, "expand", EXPANSION_ROW):
            shortened = "\n".join(line for line in full.splitlines()
                                  if not line.startswith("| %s |" % dropped))
            page = "<!-- a page -->\n\n%s\n%s\n%s\n" % (module.BEGIN, shortened.strip("\n"), module.END)
            with mock.patch.object(module, "render", lambda _artifact, block=shortened: block):
                reason = module.check_page(page, data)
            self.assertIsNotNone(reason, "a block that lost %r passed the check" % dropped)
            self.assertIn(dropped, reason, "the check does not name the row the block lost")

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


class ArtifactArithmeticTest(unittest.TestCase):
    """The artifact must re-derive from itself, and a hand-edited cell must fail.

    `--mutate` proves the renderer cannot hide a changed value; these prove the
    loader refuses one, which is what catches the edit the crew rules name — a cell
    typed by hand rather than measured.
    """

    def checked(self, mutate):
        data = artifact()
        mutate(data)
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(data, f)
            broken = f.name
        try:
            return run("--check", "--out", broken)
        finally:
            os.unlink(broken)

    def assert_refused(self, result, needle):
        self.assertEqual(result.returncode, 4, result.stdout + result.stderr)
        body = json.loads(result.stdout)
        self.assertFalse(body["ok"])
        self.assertIn(needle, body["reason"])
        return body

    def test_a_derived_row_that_disagrees_with_its_stages_is_refused(self):
        def edit(data):
            for row in data["derived"]:
                if row["name"] == LOAD_ROW:
                    row["value"] += 1000
        self.assert_refused(self.checked(edit), "derived row")

    def test_a_within_spread_flag_that_disagrees_is_refused(self):
        def edit(data):
            for row in data["derived"]:
                if row["name"] == EXPANSION_ROW:
                    row["within_spread"] = not row["within_spread"]
        self.assert_refused(self.checked(edit), "within_spread")

    def test_a_spread_that_disagrees_with_the_stages_is_refused(self):
        def edit(data):
            data["spread_kb"] += 1
        self.assert_refused(self.checked(edit), "spread")

    def test_a_reps_that_disagrees_with_the_readings_is_refused(self):
        def edit(data):
            data["reps"] += 1
        self.assert_refused(self.checked(edit), "readings")

    def test_a_recommendation_that_disagrees_with_the_stages_is_refused(self):
        def edit(data):
            data["recommendation"]["compiler_peak_delta_loading_kb"] += 1
        self.assert_refused(self.checked(edit), "recommendation")

    def test_an_artifact_measured_by_another_release_is_refused(self):
        # Finding 9's repro: the artifact and its block agree with each other about
        # 1.95.0 while the workspace pins another release. `--check` has to compare
        # against `compiler/rust-toolchain.toml`, not only against itself.
        def edit(data):
            data["host"]["pin"] = "1.95.0"
            data["host"]["host_rustc"] = "1.95.0"
            data["subject"]["built_by_rustc"] = "1.95.0"
        body = self.assert_refused(self.checked(edit), "pinned")
        self.assertIn("1.95.0", body["reason"])

    def test_a_stage_measured_by_another_release_is_refused(self):
        # A reviewer's green: moving every stage's `rustc` to a release that is not
        # the pin exited 0, because the check read `host.host_rustc` and never each
        # stage's own record of the host it ran.
        def edit(data):
            for stage in data["stages"]:
                stage["rustc"] = "1.99.0"
        body = self.assert_refused(self.checked(edit), "pinned")
        self.assertIn("1.99.0", body["reason"])

    def test_the_machines_default_rustc_is_recorded_and_is_not_gated(self):
        # The blocker: a CI run's artifact records the runner's default rustc
        # (1.100.1) beside the pin (1.96.1), and the old check compared that field
        # to the pin and refused the artifact its own job had just uploaded. The
        # default rustc builds neither side, so it is recorded and not gated.
        data = artifact()
        self.assertIn("ambient_rustc", data["host"], "the artifact does not record the machine's default rustc")
        self.assertNotIn("rustc", data["host"], "the ambient rustc is still recorded under the gated field's name")

        def edit(copy):
            copy["host"]["ambient_rustc"] = "1.100.1"
        result = self.checked(edit)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(json.loads(result.stdout)["ok"])

    def test_an_artifact_from_another_host_at_the_pin_is_accepted_and_not_rendered(self):
        # A CI run's artifact is a reading of another machine: its numbers are not
        # this page's, so `--out` holds it to its own stages and the pin and says
        # the page was not compared — instead of comparing it to a page it never
        # wrote.
        data = artifact()
        for stage in data["stages"]:
            stage["vm_hwm_kb"] = [value + 1000 for value in stage["vm_hwm_kb"]]
            stage["vm_rss_kb"] = [value + 1000 for value in stage["vm_rss_kb"]]
        data["host"]["hostname"] = "someotherrunner"
        data["recommendation"]["host_peak_kb"] += 1000
        result = self.checked(lambda copy: copy.update(data))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        body = json.loads(result.stdout)
        self.assertTrue(body["ok"])
        self.assertIn("not compared", body["page"])

    def test_an_artifact_in_the_shape_the_ci_run_uploaded_passes(self):
        # Run 47853839649's artifact, reproduced field for field: the ambient rustc
        # is the runner's 1.100.1, the child stage predates the per-stage release
        # record, and the wall rows were recorded in whole milliseconds. Every fact
        # that artifact claims is true of the pin, so the check has to pass it.
        # The one field of that shape the check now refuses is the row it did not
        # carry — see `test_a_run_artifact_missing_a_derived_row_is_refused`: a
        # foreign artifact is checked at the precision it records, but not for a
        # smaller set of rows than the measurement publishes.
        data = artifact()
        data["host"]["ambient_rustc"] = "1.100.1"
        for stage in data["stages"]:
            if stage["stage"] == "process":
                del stage["rustc"]
        for row in data["derived"]:
            if row["unit"] == "ms":
                row["value"] = int(round(row["value"]))
        # Its recommendation predates the names that say which peak-delta figure is
        # which, so it is reproduced under the names it was written with; the check
        # still holds it to its own stages.
        for key in ("compiler_peak_delta_one_expansion_kb", "compiler_peak_delta_one_expansion_within_spread"):
            data["recommendation"].pop(key)
        data["recommendation"]["compiler_peak_delta_kb"] = data["recommendation"].pop(
            "compiler_peak_delta_loading_kb")
        data["recommendation"]["compiler_peak_delta_within_spread"] = data["recommendation"].pop(
            "compiler_peak_delta_loading_within_spread")
        result = self.checked(lambda copy: copy.update(data))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_a_run_artifact_missing_a_derived_row_is_refused(self):
        # The finding: the completeness check at the loader ran only for the
        # committed page, so `--check --out` accepted the artifact the workflow
        # publishes with a derived row missing — a number published nowhere, from
        # the file that is the run's own record of what it measured.
        for dropped in (IN_PROCESS_EXPANSION_ROW, LOAD_ROW):
            data = artifact()
            data["derived"] = [row for row in data["derived"] if row["name"] != dropped]
            result = self.checked(lambda copy, data=data: copy.update(data))
            self.assertEqual(result.returncode, 4, result.stdout + result.stderr)
            self.assertIn(dropped, result.stdout,
                          "the refusal does not name the row the artifact lost")

    def test_a_run_artifact_names_the_run_that_took_it(self):
        # A reading the workflow took carries the head sha, the run and the
        # repository; the committed reading was taken on the device and carries no
        # `ci` object. Both shapes are admissible, which is what lets one check gate
        # each.
        def edit(data):
            data["ci"] = {"head_sha": "a" * 40, "run_id": "47876222025",
                          "repository": "kridaydave/bustycom"}
        result = self.checked(edit)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("ci", artifact(), "the committed reading names a run it was not taken in")

    def test_a_ci_record_that_names_only_part_of_its_run_is_refused(self):
        # Provenance with a hole is not provenance: the head sha without the run
        # cannot be opened, and a cancelled run's file becomes indistinguishable
        # from a green one's.
        def edit(data):
            data["ci"] = {"head_sha": "a" * 40, "repository": "kridaydave/bustycom"}
        self.assert_refused(self.checked(edit), "ci")

    def test_an_environment_carrying_both_shas_records_the_head_one(self):
        # On a `pull_request` event `GITHUB_SHA` is the merge commit the run built,
        # not the head it measured. Provenance naming the merge commit is the
        # misreading it exists to prevent, so the explicit head wins when both are
        # set, and `GITHUB_SHA` still serves when it is the only sha there is.
        module = load_script()
        head = "4b0cf49f734d9a4660317430df8905867aaa8abb"
        merge = "e626571d47df485008a22407fe2a1496de34cefb"
        env = {"BUSTY_HEAD_SHA": head, "GITHUB_SHA": merge, "GITHUB_RUN_ID": "47877680463",
               "GITHUB_REPOSITORY": "kridaydave/bustycom"}
        with mock.patch.dict(os.environ, env):
            self.assertEqual(module.ci_provenance(),
                             {"head_sha": head, "run_id": "47877680463",
                              "repository": "kridaydave/bustycom"})
            del os.environ["BUSTY_HEAD_SHA"]
            self.assertEqual(module.ci_provenance()["head_sha"], merge)

    def test_a_wall_row_in_whole_milliseconds_is_refused_by_the_committed_artifact(self):
        # Whole milliseconds round a 0.39 ms reading to `0` and the reading is gone.
        # The committed artifact is the one the page renders, so it must carry the
        # decimals; a foreign artifact is checked at the precision it records.
        module = load_script()
        data = artifact()
        for row in data["derived"]:
            if row["unit"] == "ms":
                row["value"] = int(round(row["value"]))
        with self.assertRaises(module.NoSubject) as refused:
            module.require_readings(data, strict=True)
        self.assertIn("whole milliseconds", str(refused.exception))
        module.require_readings(data, strict=False)

    def test_a_structurally_broken_artifact_exits_with_json_not_a_traceback(self):
        def edit(data):
            del data["spread_kb"]
        result = self.checked(edit)
        self.assertEqual(result.returncode, 4, result.stdout + result.stderr)
        self.assertNotIn("Traceback", result.stderr, "a broken artifact raised instead of refusing")
        body = json.loads(result.stdout)
        self.assertFalse(body["ok"])
        self.assertTrue(body["reason"])

    def test_an_artifact_whose_derived_rows_are_not_the_published_set_is_refused(self):
        def edit(data):
            data["derived"] = []
        self.assert_refused(self.checked(edit), "derived row")


class ClaimabilityTest(unittest.TestCase):
    """A quiet host's artifact agrees with itself, and its own gate passes.

    `--write` on a quiet host stamps `noise.claimable: true`. Every row and
    sentence that says whether a wall reading is usable follows that flag, and the
    `--mutate` gate has to be able to catch a flip of it: the old mutation set
    `noise.level` to `quiet`, which on a quiet artifact changed nothing, so
    `--mutate` exited 2 on exactly the recording path it exists to check.
    """

    def written_and_gated(self, claimable):
        """The block `--write` would publish, then the gate `--check --mutate` runs.

        `--write` is measure + `write_artifact` + `write_page`; nothing here fakes
        a measurement, because the stages are the committed artifact's and only
        the claimability differs. The page is a scratch file carrying the two
        markers, so `write_page` does the same edit it does on the real page, and
        `check_page` / `mutate` read it back the same way `--check --mutate` does.
        """
        module = load_script()
        data = json.loads(json.dumps(artifact()))
        data["noise"] = {"level": "quiet" if claimable else "busy", "claimable": claimable}
        data["derived"] = module.derived_rows(data["stages"], claimable)
        with tempfile.TemporaryDirectory() as scratch:
            page = os.path.join(scratch, "page.md")
            with open(page, "w") as f:
                f.write("# a page\n\n%s\n\n%s\n" % (module.BEGIN, module.END))
            module.write_page(data, page)
            with open(page) as f:
                text = f.read()
        self.assertIsNone(module.check_page(text, data), "the written block does not re-derive")
        summary = module.mutate(data, page=text)
        self.assertEqual(summary["problems"], [])
        self.assertEqual(summary["caught"], summary["tried"], "a mutation passed on this noise level")
        self.assertGreater(summary["text_tried"], 10)
        self.assertGreater(summary["artifact_tried"], 10)
        return text

    def test_a_quiet_artifact_passes_write_then_check_and_mutate(self):
        text = self.written_and_gated(claimable=True)
        self.assertIn("claimable deltas", text)
        self.assertNotIn("resident-byte readings", text,
                         "a quiet artifact's block denies the claimability it just printed")

    def test_a_busy_artifact_passes_write_then_check_and_mutate(self):
        text = self.written_and_gated(claimable=False)
        self.assertIn("resident-byte readings", text)

    def test_the_committed_artifact_labels_its_wall_rows_for_its_own_noise(self):
        module = load_script()
        data = artifact()
        want = module.wall_label(data["noise"]["claimable"])
        for row in data["derived"]:
            if row["unit"] == "ms":
                self.assertEqual(row["label"], want,
                                 "the artifact says claimable: %r and labels a wall row %r"
                                 % (data["noise"]["claimable"], row["label"]))
                self.assertIn(module.wall_basis(data["noise"]["claimable"]), row["from"])

    def test_an_artifact_whose_level_and_flag_disagree_is_refused(self):
        module = load_script()
        data = artifact()
        data["noise"]["claimable"] = not data["noise"]["claimable"]
        with self.assertRaises(module.NoSubject) as refused:
            module.require_readings(data)
        self.assertIn("disagree", str(refused.exception))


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
            # Every stage was served by that binary, so every stage names the
            # release that built it; the machine's default rustc is recorded
            # beside the pin and not as it.
            self.assertIn("ambient_rustc", artifact["host"])
            for stage in artifact["stages"]:
                self.assertEqual(stage["rustc"], artifact["host"]["pin"], stage["stage"])
            # A measurement taken inside the workflow records which run took it,
            # and one taken on a bare device records nothing: the same code writes
            # both shapes.
            ci = artifact.get("ci")
            if ci is not None:
                self.assertEqual(sorted(ci), ["head_sha", "repository", "run_id"])
                for value in ci.values():
                    self.assertTrue(value)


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
        walls = {stage["stage"]: round(statistics.median(stage["wall_ms"]), WALL_DECIMALS)
                 for stage in data["stages"]}
        # The bound is the in-process population's, not the child-process stage's:
        # that stage is one population away from the deltas it would bound.
        spread = max(max(stage["vm_hwm_kb"]) - min(stage["vm_hwm_kb"])
                     for stage in data["stages"] if stage["stage"] in IN_PROCESS)
        self.assertEqual(data["spread_kb"], spread)
        self.assertIn("in-process stages", data["spread_basis"])
        rows = {row["name"]: row for row in data["derived"]}
        self.assertEqual(sorted(rows), sorted([LOAD_ROW, EXPANSION_ROW, IN_PROCESS_EXPANSION_ROW, FIVE_ROW,
                                               LOAD_WALL_ROW, EXPANSION_WALL_ROW]))

        def expected(delta):
            return spread if abs(delta) <= spread else delta

        dylib = rows[LOAD_ROW]
        self.assertEqual(dylib["value"], expected(medians["load"] - medians["empty"]))
        self.assertEqual(dylib["within_spread"], abs(medians["load"] - medians["empty"]) <= spread)
        one = rows[EXPANSION_ROW]
        self.assertEqual(one["value"], expected(medians["expand"] - medians["load"]))
        # The in-process cost of one expansion is the loading plus the expansion,
        # measured as the two ends of the stages rather than as a sum of its parts.
        whole = rows[IN_PROCESS_EXPANSION_ROW]
        self.assertEqual(whole["value"], expected(medians["expand"] - medians["empty"]))
        self.assertEqual(whole["within_spread"], abs(medians["expand"] - medians["empty"]) <= spread)
        five = rows[FIVE_ROW]
        self.assertEqual(five["value"], expected(medians["expand5"] - medians["expand"]))
        self.assertEqual(rows[LOAD_WALL_ROW]["value"], walls["load"])
        self.assertEqual(rows[EXPANSION_WALL_ROW]["value"], walls["expand"])
        for row in data["derived"]:
            self.assertIn(row["unit"], ("kB", "ms"))
            self.assertTrue(row["from"], "a derived row must say what it is derived from")
        # The recommendation quotes the same numbers the block prints: the loading
        # delta, and the cost of one expansion in-process, which is the row the
        # decision argues from.
        self.assertEqual(data["recommendation"]["host_peak_kb"], medians["process"])
        # Named for which half each one is: the loading cost alone, and the whole
        # in-process expansion the decision turns on.
        self.assertEqual(data["recommendation"]["compiler_peak_delta_loading_kb"], dylib["value"])
        self.assertEqual(data["recommendation"]["compiler_peak_delta_loading_within_spread"], dylib["within_spread"])
        self.assertEqual(data["recommendation"]["compiler_peak_delta_one_expansion_kb"], whole["value"])
        self.assertEqual(data["recommendation"]["compiler_peak_delta_one_expansion_within_spread"],
                         whole["within_spread"])
        self.assertNotIn("compiler_peak_delta_kb", data["recommendation"],
                         "the loading delta is recorded under a name that does not say it is the loading half")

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

    def test_a_spelled_ratio_outside_the_block_fails_the_guard(self):
        # The mutation the round-5 review asked for: the previous head's two
        # phrases, put back one at a time. A guard that reads only digits passes
        # every one of them, which is how they survived a green check.
        with open(PAGE) as f:
            page = f.read()
        begin = page.index("<!-- macro-host-cost")
        end = page.index("<!-- /macro-host-cost -->")
        outside = page[:begin] + page[end:]
        self.assertEqual(measured_numbers(outside), [], "a spelled ratio is still on the page")
        for phrase in (
            "the runner's artifact lands within a few per cent of it",
            "the loading stage has reached nearly a factor of two",
            "the split is twice as large",
            "the split doubles",
            "half the delta",
            "the loading stage halves",
            "two-fold",
            "a few per cent",
            "three per cent",
            "factor of 2",
        ):
            self.assertNotEqual(measured_numbers(outside + "\n" + phrase), [],
                                "a spelled ratio passed the guard: %r" % phrase)
        # ... and the detector does not fire on the page's hyphenated compounds.
        self.assertEqual(measured_numbers(outside + " a half-written line"), [],
                         "the guard reads a hyphenated compound as a ratio")


class WallPrecisionTest(unittest.TestCase):
    """A wall median is a fraction of a millisecond, and must not print as `0`."""

    def stages_with_walls(self, module, load_ms, expand_ms):
        data = artifact()
        mean = {stage["stage"]: stage for stage in data["stages"]}
        for name, values in (("load", load_ms), ("expand", expand_ms)):
            mean[name]["wall_ms"] = values * data["reps"]
        return data["stages"]

    def test_a_sub_millisecond_median_keeps_its_digits(self):
        # The head's CI artifact recorded both wall rows as `0`, from medians of
        # 0.390 and 0.441 ms: the reading was rounded away, not small.
        module = load_script()
        stages = self.stages_with_walls(module, [0.389, 0.390, 0.391], [0.440, 0.441, 0.442])
        rows = {row["name"]: row for row in module.derived_rows(stages, claimable=False)}
        load = rows[LOAD_WALL_ROW]
        self.assertEqual(load["value"], 0.39)
        self.assertEqual(module.reading(load), "0.390")
        self.assertEqual(module.reading(rows[EXPANSION_WALL_ROW]), "0.441")

    def test_a_wall_reading_that_rounds_to_zero_is_refused(self):
        module = load_script()
        with self.assertRaises(module.NoSubject) as refused:
            module.wall_value(0.0004)
        self.assertIn("the reading is lost", str(refused.exception))

    def test_the_committed_artifact_records_the_decimals(self):
        module = load_script()
        for row in artifact()["derived"]:
            if row["unit"] == "ms":
                self.assertIsInstance(row["value"], float, "a wall row in whole milliseconds loses the reading")
                self.assertRegex(module.reading(row), r"^\d+\.\d{3}$")

    def test_mutate_with_another_artifact_is_refused(self):
        # `--mutate` edits the committed page; an artifact it is not rendered from
        # would make every mutation "caught" by not being that artifact.
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(artifact(), f)
            other = f.name
        try:
            result = run("--check", "--mutate", "--out", other)
            self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        finally:
            os.unlink(other)


class ChoiceParagraphTest(unittest.TestCase):
    """The choice paragraph states the readings the table prints, bounds included.

    A row inside the spread prints there as `≤ spread`; a sentence that printed the
    same row's value through a plain format said "the expansion itself adds 600 kB"
    while the table above it said `≤ 600` — a measurement the table had already
    refused to make.
    """

    def bounded_artifact(self, load_is_empty, expand_is_load):
        """The committed artifact with stages moved so the spread bounds a delta."""
        module = load_script()
        data = artifact()
        stages = {stage["stage"]: stage for stage in data["stages"]}
        if load_is_empty:
            stages["load"]["vm_hwm_kb"] = list(stages["empty"]["vm_hwm_kb"])
            stages["load"]["vm_rss_kb"] = list(stages["empty"]["vm_rss_kb"])
        if expand_is_load:
            stages["expand"]["vm_hwm_kb"] = list(stages["load"]["vm_hwm_kb"])
            stages["expand"]["vm_rss_kb"] = list(stages["load"]["vm_rss_kb"])
        data["spread_kb"] = module.spread(data)
        data["derived"] = module.derived_rows(data["stages"], data["noise"]["claimable"])
        rows = {row["name"]: row for row in data["derived"]}
        data["recommendation"].update({
            "host_peak_kb": module.median("vm_hwm_kb", "process", data),
            "compiler_peak_delta_loading_kb": rows[LOAD_ROW]["value"],
            "compiler_peak_delta_loading_within_spread": rows[LOAD_ROW]["within_spread"],
            "compiler_peak_delta_one_expansion_kb": rows[IN_PROCESS_EXPANSION_ROW]["value"],
            "compiler_peak_delta_one_expansion_within_spread":
                rows[IN_PROCESS_EXPANSION_ROW]["within_spread"],
        })
        # The artifact the paragraph is rendered from is one its own loader accepts.
        module.require_readings(data)
        return module, data, rows

    def paragraph(self, block):
        start = block.find("The choice")
        self.assertGreaterEqual(start, 0, "the block carries no choice paragraph")
        return " ".join(block[start:block.find("\n\n", start)].split())

    def test_a_bounded_expansion_term_prints_as_the_bound(self):
        module, data, rows = self.bounded_artifact(load_is_empty=False, expand_is_load=True)
        row = rows[EXPANSION_ROW]
        self.assertTrue(row["within_spread"], "the fixture does not bound the expansion term")
        self.assertFalse(rows[LOAD_ROW]["within_spread"], "the fixture bounds the loading term too")
        paragraph = self.paragraph(module.render(data))
        self.assertIn("plus %s kB for the expansion itself" % module.reading(row), paragraph)
        self.assertIsNone(re.search(r"(?<!\u2264 )\b%d kB" % row["value"], paragraph),
                          "the paragraph states a spread-bounded term as a measured value: %r"
                          % paragraph)

    def test_every_bounded_term_in_the_other_branch_prints_as_the_bound(self):
        # The sentence the finding did not name: with the loading row inside the
        # spread too, the paragraph states three bounded terms instead of one.
        module, data, rows = self.bounded_artifact(load_is_empty=True, expand_is_load=True)
        bounded = [rows[LOAD_ROW], rows[EXPANSION_ROW], rows[IN_PROCESS_EXPANSION_ROW]]
        for row in bounded:
            self.assertTrue(row["within_spread"], row["name"])
        paragraph = self.paragraph(module.render(data))
        for row in bounded:
            self.assertIn(module.reading(row) + " kB", paragraph,
                          "the paragraph does not print %r as the table does" % row["name"])
            self.assertIsNone(re.search(r"(?<!\u2264 )\b%d kB" % row["value"], paragraph),
                              "the paragraph states %r's bounded value as a measurement"
                              % row["name"])


class LimitsTest(unittest.TestCase):
    """The page names the expansion bounds, and the code holds those numbers.

    A limit an operator reads on the page is a published number; when the constant
    moves, the sentence has to move with it or say something that was never true.
    """

    def test_the_documented_expansion_bounds_are_the_ones_the_code_holds(self):
        pipeline = os.path.join(ROOT, "compiler", "crates", "busty-driver", "src", "pipeline.rs")
        with open(pipeline) as f:
            source = f.read()
        depth = re.search(r"const DERIVE_DEPTH_BOUND: usize = (\d+);", source)
        total = re.search(r"const DERIVE_EXPANSION_LIMIT: usize = (\d+);", source)
        self.assertIsNotNone(depth, "the driver names no derive depth bound")
        self.assertIsNotNone(total, "the driver names no whole-crate expansion limit")
        with open(PAGE) as f:
            page = f.read()
        self.assertIn("a depth of %s" % depth.group(1), page,
                      "the page's depth bound is not the one the driver holds")
        self.assertIn("%s expansions in total" % total.group(1), page,
                      "the page's whole-crate limit is not the one the driver holds")


if __name__ == "__main__":
    unittest.main(verbosity=2)
