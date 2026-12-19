"""The compiler's README blocks are rendered from artifacts, and the gate is real.

Two subjects, each with its own artifact: `compiler/slice/phase-stamps.json` for
`fn main() { println!("hello"); }` and `compiler/slice/phase-stamps-core.json` for
the language core's program. Each artifact is what a run wrote — `cargo build`
with `RUSTC` naming `bustc`, the executable it produced, and the driver's `VmHWM`
readings at every phase boundary — and the README blocks are rendered from those
files. These tests hold the two properties the crew's rules ask of a published
measurement: the page re-derives from the artifacts character for character, and
**every number in every block** is gated — edit one, in either block, and the
check fails. Further tests read each artifact against the intent that produced it,
row by row: the subject it names is the fixture as committed, the program printed
what the fixture says, and the phases are the driver's documented order with a
reading on each.

Run with the other self-checks: ./busty selftest
"""

import json
import os
import re
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SCRIPT = os.path.join(ROOT, "scripts", "compiler_slice.py")
sys.path.insert(0, os.path.join(ROOT, "scripts"))
import compiler_slice                                  # noqa: E402

ARTIFACT = os.path.join(ROOT, "compiler", "slice", "phase-stamps.json")
CORE_ARTIFACT = os.path.join(ROOT, "compiler", "slice", "phase-stamps-core.json")
FIXTURE = os.path.join(ROOT, "compiler", "slice", "hello", "src", "main.rs")
CORE_FIXTURE = os.path.join(ROOT, "compiler", "slice", "core", "src", "main.rs")
PAGE = os.path.join(ROOT, "README.md")

PIPELINE = os.path.join(ROOT, "compiler", "crates", "busty-driver", "src", "pipeline.rs")


def prelude_count(artifact, name):
    """One of the prelude's own row counts, read from the artifact that recorded it.

    Every crate is parsed with two synthesised sources beside its root — the
    `core::fmt` floor and the std surface — so a raw store count on every row is a
    number about the library. `PhaseStamps` sets those rows aside and records them
    as `prelude_rows` beside the reading, which is what this reads: the intent that
    produced the artifact, not a constant someone has to keep in step with the
    prelude's size.
    """
    rows = artifact.get("prelude_rows")
    assert rows, "the artifact records no prelude_rows: the split is missing"
    assert name in rows, "prelude_rows carries %s" % name
    return rows[name]


# `busty_driver::PHASE_ORDER`, spelled out: the artifact is compared against the
# documented order, not against whatever the driver happens to emit.
PHASES = ["parse", "expand", "lower", "resolve", "coherence", "typeck", "mir",
          "borrowck", "mono", "codegen", "link"]


def run(*args):
    return subprocess.run([sys.executable, SCRIPT, "--json", *args], capture_output=True, text=True)


class SliceBlockTest(unittest.TestCase):
    def test_the_clock_columns_appear_only_when_the_artifact_has_them(self):
        """A column of dashes is a table claiming a reading it does not have.

        The stamp artifacts committed today were written before the driver recorded a
        clock (`us` from the run's start, `dur_us` since the previous boundary), so the
        rendered block is byte-identical to what it was: adding the columns
        unconditionally would publish eleven rows of `—` under a heading that says
        microseconds. One stamp carrying a clock turns them on for all of them, which is
        what a re-measure does.
        """
        artifact = json.load(open(ARTIFACT))
        subject = next(s for s in compiler_slice.SUBJECTS if s.artifact.endswith("phase-stamps.json"))
        plain = compiler_slice.render(subject, artifact)
        self.assertNotIn("us (dur_us)", plain)
        self.assertFalse(any("dur_us" in stamp for stamp in artifact["stamps"]))

        timed = json.loads(json.dumps(artifact))
        for index, stamp in enumerate(timed["stamps"]):
            stamp["us"] = index * 3000
            stamp["dur_us"] = 3000
        block = compiler_slice.render(subject, timed)
        self.assertIn("| phase | us (dur_us) | VmHWM (kB) |", block)
        self.assertIn("| %s | 0 (3000) | %d |" % (timed["stamps"][0]["phase"],
                                                  timed["stamps"][0]["vm_hwm_kb"]), block)
        self.assertIn("taken around the boundary's own readings", block)
        for stamp in timed["stamps"]:
            self.assertIn("| %s | %d (3000) | " % (stamp["phase"], stamp["us"]), block)

    def test_the_page_rederives_from_the_artifact(self):
        result = run("--check")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(json.loads(result.stdout)["ok"])

    def test_every_published_number_is_gated(self):
        result = run("--mutate")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        tried, caught = json.loads(result.stdout)["mutations_caught"]
        self.assertEqual(caught, tried, "a mutation of the block passed the check")
        self.assertGreater(tried, 100, "the blocks publish too few numbers for the gate to mean anything")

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

    def test_an_edited_number_in_the_second_block_fails_the_check(self):
        # A gate over one block is greener than the truth: the core block's rows
        # are rendered from a second artifact, and the check has to cover both.
        with open(PAGE) as f:
            page = f.read()
        second = page.index("compiler-core:phase-stamps")
        marker = "| codegen | "
        start = page.index(marker, second) + len(marker)
        end = page.index("|", start)
        edited = page[:start] + "999999 " + page[end:]
        with tempfile.NamedTemporaryFile("w", suffix=".md", delete=False) as f:
            f.write(edited)
            path = f.name
        try:
            result = run("--check", "--page", path)
        finally:
            os.unlink(path)
        self.assertNotEqual(result.returncode, 0, "a hand-edited number in the core block passed the check")
        self.assertIn("does not re-derive", json.loads(result.stdout)["problems"][0])

    def test_a_mutation_in_the_second_block_is_caught(self):
        with open(PAGE) as f:
            page = f.read()
        second = page.index("compiler-core:phase-stamps")
        start = page.index("| typeck | ", second) + len("| typeck | ")
        end = page.index("|", start)
        original = page[start:end].strip()
        edited = page[:start] + " %d " % (int(original) + 7) + page[end:]
        with tempfile.NamedTemporaryFile("w", suffix=".md", delete=False) as f:
            f.write(edited)
            path = f.name
        try:
            result = run("--check", "--page", path)
        finally:
            os.unlink(path)
        self.assertNotEqual(result.returncode, 0, "the core block's typeck row is not gated")

    def test_the_core_artifact_matches_the_intent_that_produced_it(self):
        with open(CORE_ARTIFACT) as f:
            artifact = json.load(f)
        with open(CORE_FIXTURE) as f:
            source = f.read()
        self.assertEqual(artifact["subject"]["source"], source, "the artifact names another program than the fixture")
        self.assertEqual(artifact["subject"]["path"], "compiler/slice/core/src/main.rs")
        self.assertEqual(artifact["program"]["stdout"].splitlines()[0], "gcd(48, 18) = 6", "the run's own stdout")
        self.assertEqual(artifact["program"]["exit"], 0)
        self.assertEqual([stamp["phase"] for stamp in artifact["stamps"]], PHASES,
                         "one stamp per phase, in the driver's documented order")
        for stamp in artifact["stamps"]:
            self.assertGreater(stamp["vm_hwm_kb"], 0, "%s stamped no peak resident set" % stamp["phase"])
            self.assertGreater(stamp["vm_rss_kb"], 0, "%s stamped no resident set" % stamp["phase"])
        lowered = artifact["stamps"][PHASES.index("lower")]
        self.assertEqual(
            (lowered["defs"], lowered["bodies"]), (12, 8),
            "twelve defs over nine items and three methods, and eight bodies",
        )
        self.assertGreater(lowered["hir"], 4, "its statements are HIR rows too")

    def test_the_two_artifacts_are_two_runs_of_two_programs(self):
        with open(ARTIFACT) as f:
            hello = json.load(f)
        with open(CORE_ARTIFACT) as f:
            core = json.load(f)
        self.assertNotEqual(hello["subject"]["sha256"], core["subject"]["sha256"], "one artifact for two subjects")
        self.assertEqual(hello["subject"]["path"], "compiler/slice/hello/src/main.rs")
        self.assertEqual(core["subject"]["path"], "compiler/slice/core/src/main.rs")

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
            absent = run("--check", "--artifact", path + ".gone")
        finally:
            os.unlink(path)
        for r, why in ((result, "an empty artifact"), (absent, "an absent artifact")):
            # 4, not 2: the documented code for "there is no artifact to check", so
            # a caller can tell an unchecked page from a checked-and-wrong one.
            self.assertEqual(r.returncode, 4, "%s did not exit 4" % why)
        self.assertTrue(json.loads(result.stdout)["problems"])
        # The message names the file it read, not the default, or a caller who
        # passed --artifact is told about a file they never named.
        self.assertIn(path, json.loads(result.stdout)["problems"][0])
        self.assertIn(path + ".gone", json.loads(absent.stdout)["problems"][0])

    def test_a_truncated_artifact_exits_4_with_json_rather_than_a_traceback(self):
        with open(ARTIFACT) as f:
            artifact = json.load(f)
        del artifact["host"]
        del artifact["stamps"][0]["vm_rss_kb"]
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(artifact, f)
            path = f.name
        try:
            result = run("--check", "--artifact", path)
        finally:
            os.unlink(path)
        self.assertEqual(result.returncode, 4, "a truncated artifact is the documented exit 4")
        self.assertTrue(json.loads(result.stdout)["problems"], "the failure is not a JSON problem list")
        self.assertNotIn("Traceback", result.stderr)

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
        self.assertEqual(artifact["stamps"][0]["hir"], 0, "and no HIR row either")
        lowered = artifact["stamps"][PHASES.index("lower")]
        self.assertEqual(
            (lowered["defs"], lowered["bodies"]), (1, 1),
            "the slice is one def and one body; the prelude's rows are set aside",
        )
        # The item row plus its statement row: two HIR nodes, which is what the
        # intent test must see or it cannot see the store grow at all.
        self.assertEqual(lowered["hir"], 2, "the item and its statement are two HIR rows")
        for stamp in artifact["stamps"][PHASES.index("lower"):]:
            self.assertEqual(stamp["hir"], 2, "%s lost a HIR row" % stamp["phase"])
        # The prelude's rows are real: its declarations and, since `std::sync`
        # arrived, its bodies too — `Arc::clone` is an atomic add and
        # `Option::is_none` is a `match`, so they are programs like any other. What
        # keeps a stub out of a build is the work list, not the store: a body no
        # crate reaches is never checked and never emitted.
        self.assertGreater(prelude_count(artifact, "defs"), 1, "the prelude's own defs")
        self.assertGreater(prelude_count(artifact, "hir"), 1, "the prelude's own HIR rows")
        self.assertGreater(prelude_count(artifact, "bodies"), 1, "the prelude's own bodies")

    def test_an_artifact_override_is_the_file_the_check_reads(self):
        """`--artifact name=PATH` names one subject's file, and it is read.

        Without this the override was accepted and ignored: the check re-derived
        from the committed artifact and passed whatever the caller handed it.
        """
        with open(ARTIFACT) as f:
            artifact = json.load(f)
        artifact["stamps"][-1]["vm_hwm_kb"] += 7
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(artifact, f)
            path = f.name
        try:
            substituted = run("--check", "--artifact", "hello=" + path)
        finally:
            os.unlink(path)
        self.assertNotEqual(substituted.returncode, 0,
                           "a substituted hello artifact passed: the override was ignored")

    def test_a_missing_or_empty_artifact_is_exit_four(self):
        """An artifact that cannot be read is exit 4, not a pass and not a crash."""
        for name, content in [("empty", {"stamps": []}), ("nosubject", {"program": {}, "compiler": {}})]:
            with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
                json.dump(content, f)
                path = f.name
            try:
                result = run("--check", "--artifact", "core=" + path)
            finally:
                os.unlink(path)
            self.assertEqual(result.returncode, 4, "%s: %s%s" % (name, result.stdout, result.stderr))
            self.assertIn("no phase stamp", result.stdout, name)
        absent = run("--check", "--artifact", "core=/nonexistent/phase-stamps-core.json")
        self.assertEqual(absent.returncode, 4, absent.stdout + absent.stderr)
        self.assertIn("no such file", (absent.stdout + absent.stderr).lower())

    def test_each_gated_rule_has_an_artifact_mutation_that_fails_it(self):
        """Every rule `check()` states must have a test that turns only it red.

        A mutation that also changes the rendered block proves nothing: the text
        diff catches it. So each case renders the page *from the mutated artifact*
        first, which makes the diff pass and leaves the rule under test as the only
        thing that can fail. The round-6 review deleted three rules and the suite
        stayed green; this is the shape that catches that.
        """
        with open(ARTIFACT) as f:
            good = json.load(f)

        hello = compiler_slice.BY_NAME["hello"]

        def page_for(artifact):
            """The committed page, re-rendered from `artifact` for the hello subject.

            The subject-aware signature matters: rendered with the wrong arity this
            raised, the bare `except` below swallowed it, and the unmutated page was
            written instead — so the text diff passed and a rule the review deleted
            was the only thing left that could fail, and did not.
            """
            with open(PAGE) as f:
                return compiler_slice.page_with(f.read(), hello, compiler_slice.render(hello, artifact))

        def mutated(change):
            artifact = json.loads(json.dumps(good))
            change(artifact)
            return artifact

        def swap(stamps):
            stamps[0], stamps[1] = stamps[1], stamps[0]

        def fake_digest(artifact):
            artifact["subject"]["sha256"] = "0" * 64

        def zero_reading(artifact):
            artifact["stamps"][3]["vm_hwm_kb"] = 0

        def no_stamps(artifact):
            artifact["stamps"] = []

        def moved_hir(artifact):
            artifact["stamps"][-1]["hir"] = 99

        def wrong_source(artifact):
            artifact["subject"]["source"] = "fn main() {}\n"

        def no_output(artifact):
            artifact["program"]["stdout"] = ""

        def lowered_nothing(artifact):
            for stamp in artifact["stamps"]:
                for field in ("defs", "hir", "bodies"):
                    if field in stamp:
                        stamp[field] = 0
            artifact["stamps"][PHASES.index("lower")]["defs"] = 0

        def rows_before_the_boundary(artifact):
            artifact["stamps"][0]["hir"] = 1

        def zero_rss(artifact):
            artifact["stamps"][5]["vm_rss_kb"] = 0

        def no_cc(artifact):
            artifact["compiler"]["cc"] = ""

        def no_host(artifact):
            artifact["host"] = ""

        def no_assembler(artifact):
            # Empty, not deleted: a deleted key makes `render` raise, the test falls
            # back to the unedited page, and the diff fails the check for the wrong
            # reason — a mutation that also changes the block proves nothing.
            artifact["compiler"]["assembler"] = ""

        cases = [
            ("a wrong subject digest", fake_digest),
            ("a swapped phase order", lambda a: swap(a["stamps"])),
            ("a zero reading", zero_reading),
            ("a HIR row that moved", moved_hir),
            # The four the round-7 review deleted from `check()` and the suite
            # stayed green on.
            ("a subject source that is not the fixture", wrong_source),
            ("no program output", no_output),
            ("a lower boundary that lowered nothing", lowered_nothing),
            ("store rows before the lower boundary", rows_before_the_boundary),
            # The round-7 review's remaining two: a zero resident set (check() read
            # only the peak) and an artifact that does not say which assembler built
            # it (`load_artifact` states that rule and nothing tested it).
            ("a zero resident set", zero_rss),
            ("an artifact with no assembler", no_assembler),
            ("an artifact with no linker", no_cc),
            ("an artifact with no host", no_host),
        ]
        for what, change in cases:
            artifact = mutated(change)
            with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
                json.dump(artifact, f)
                artifact_path = f.name
            with tempfile.NamedTemporaryFile("w", suffix=".md", delete=False) as f:
                # No fallback: a render that raises is a broken test, and swallowing
                # it would leave the committed page under test instead of the
                # mutated one.
                f.write(page_for(artifact))
                page_path = f.name
            try:
                result = run("--check", "--artifact", artifact_path, "--page", page_path)
            finally:
                os.unlink(artifact_path)
                os.unlink(page_path)
            self.assertNotEqual(result.returncode, 0, "%s passed the check with its page re-rendered" % what)

        # An artifact with no readings never reaches a page to diff: the renderer
        # refuses it, which is the earlier half of the same rule.
        with self.assertRaisesRegex(compiler_slice.NoSubject, "no phase readings"):
            compiler_slice.render(hello, mutated(no_stamps))



if __name__ == "__main__":
    unittest.main()
