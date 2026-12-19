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

import contextlib
import io
import json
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
    # `target` and `tmp` are what a real arm records about where it built; a census
    # reads them to refuse a count taken off a directory the run did not create.
    return {"name": name, "compiler": name, "exit": exit_code, "timed_out": timed_out,
            "wall_s": 1.0, "messages": messages, "invocations": invocations, "stderr_tail": "",
            "target": "/work/target-%s" % name, "tmp": "/work/tmp-%s" % name}


ATTEMPT = arm("bustc", [artifact("id:bar", "bar"), artifact("id:foo", "foo")],
              [invocation("bar 1.0.0", 6_100), invocation("foo 1.0.0", 7_000)])


class Arguments:
    """The `run` subcommand's arguments, as argparse would hand them over."""

    bustc = sys.executable
    rustc_compiler = "rustc"
    profile = "release"
    jobs = 1
    reps = 1
    attempt_reps = 1
    timeout = 1800


class Harness(unittest.TestCase):
    """Two fictional arms, a stubbed flag probe and a temporary work directory.

    Nothing here runs a compiler: `build_arm` is replaced by canned cargo messages,
    so the cases below are about what the harness *publishes*, never about a build.
    """

    def setUp(self):
        work = tempfile.TemporaryDirectory(prefix="tree-distance-test-")
        self.addCleanup(work.cleanup)
        self.work = work.name
        self.saved = {name: getattr(tree_distance, name) for name in
                      ("WORK", "stage_tree", "metadata", "cargo_version", "rustc_version",
                       "git_rev", "flag_surface", "build_arm", "argument_refusals")}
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
        # The argument probe also runs the compiler; its own cases are below, and here
        # every refusal is the crate's own code.
        tree_distance.argument_refusals = lambda arm, rows, names, bustc: set()

    def _restore(self):
        for name, value in self.saved.items():
            setattr(tree_distance, name, value)

    def measured(self, reference):
        return self.measured_with(reference, ATTEMPT)

    def measured_with(self, reference, attempt):
        arms = {"rustc": reference, "bustc": attempt}
        tree_distance.build_arm = lambda tag, *a, **k: arms["rustc" if str(tag).startswith("rustc")
                                                            else "bustc"]
        result, code = tree_distance.run(Arguments())
        self.assertEqual(code, 0)
        return result


class RatioScope(Harness):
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

    def test_the_refusal_split_tells_a_compilers_wall_from_a_blocked_crate(self):
        """`refused` is this crate's own code; `blocked` is a dependency's refusal.

        One number cannot say which, and a field that loses a crate to a dependency's
        wall looks identical to one that loses it to its own.
        """
        reference = arm("rustc", [artifact("id:bar", "bar"), artifact("id:foo", "foo")],
                        [invocation("bar 1.0.0", 62_000), invocation("foo 1.0.0", 150_000)])
        refusal = {"reason": "compiler-message", "package_id": "id:bar",
                   "message": {"level": "error", "code": {"code": "E0308"},
                               "message": "mismatched types",
                               "spans": [{"file_name": "src/lib.rs", "line_start": 3,
                                          "column_start": 1, "is_primary": True}]}}
        attempt = arm("bustc", [refusal], [invocation("bar 1.0.0", 6_100)])
        result = self.measured_with(reference, attempt)
        self.assertEqual(result["refusals"]["own_code"], ["bar 1.0.0"])
        self.assertEqual(result["refusals"]["blocked_behind"],
                         [{"crate": "foo 1.0.0", "by": "bar 1.0.0"}])
        rows = {row["package"]: row for row in result["rows"]}
        self.assertEqual(rows["bar 1.0.0"]["refusal"], "own_code")
        self.assertEqual(rows["foo 1.0.0"]["refusal"], "blocked_behind")
        self.assertEqual(result["summary"]["refused_own_code"], 1)
        self.assertEqual(result["summary"]["blocked_behind_refusal"], 1)
        self.assertEqual(result["summary"]["compiled"], 0)
        self.assertEqual(result["summary"]["crates"], 2)


REFERENCE = arm("rustc", [artifact("id:bar", "bar"), artifact("id:foo", "foo")],
                [invocation("bar 1.0.0", 62_000), invocation("foo 1.0.0", 150_000)])


class UnpinnedArtifact(Harness):
    """A run whose binary has no manifest names no commit, anywhere.

    `Arguments.bustc` is this process's own interpreter, so every case here is a run
    with no `build-manifest.json` beside the binary -- the shape that produced a
    census quoted as `963af889` from a binary built sixteen hours earlier. The
    artifact's `master` is the field a reader quotes, so it is null and the reason is
    beside it; a `--text` run exits non-zero, because that line is what gets pasted
    into a report as a verdict on a commit.
    """

    def test_an_unpinned_run_publishes_no_commit(self):
        result = self.measured(REFERENCE)
        self.assertIsNone(result["summary"]["sha"])
        self.assertIsNone(result["master"], "an unpinned run published a commit to quote")
        self.assertIn("no build manifest", result["master_source"])

    def test_the_text_of_an_unpinned_run_refuses_to_be_a_verdict(self):
        result = self.measured(REFERENCE)
        lines = tree_distance.text(result).splitlines()
        self.assertTrue(lines[1].startswith("UNPINNED:"), lines[1])
        self.assertIn("must not be quoted", lines[1])
        self.assertNotIn("0" * 9, lines[1], "an unpinned line named a commit anyway")

    def exit_code(self, result):
        saved = (tree_distance.run, tree_distance.ARTIFACT, sys.argv)
        try:
            tree_distance.run = lambda args: (result, 0)
            tree_distance.ARTIFACT = os.path.join(self.work, "distance-run.json")
            sys.argv = ["tree_distance.py", "run", "--text"]
            with contextlib.redirect_stdout(io.StringIO()):
                return tree_distance.main()
        finally:
            tree_distance.run, tree_distance.ARTIFACT, sys.argv = saved

    def test_a_text_run_that_cannot_pin_its_binary_exits_non_zero(self):
        self.assertEqual(self.exit_code(self.measured(REFERENCE)), 2)

    def test_a_pinned_text_run_still_exits_zero(self):
        """The refusal narrows nothing it should not: a pinned run is still exit 0."""
        result = self.measured(REFERENCE)
        result["summary"]["sha"] = "a" * 40
        self.assertEqual(self.exit_code(result), 0)


class RerunThatDisagrees(Harness):
    """Two attempts at one sha, and what the instrument publishes when they differ.

    The whole determinism claim lives here: every attempt gets a fresh tree, a fresh
    `CARGO_TARGET_DIR` and a fresh `TMPDIR`, so a crate that compiled in one attempt
    and refused in the other is the instrument's defect and not the tree's -- and a
    count from it would be a number nobody could defend.
    """

    REFERENCE = [artifact("id:foo", "foo"), artifact("id:bar", "bar")]
    REFERENCE_INVOCATIONS = [invocation("foo 1.0.0", 62_000), invocation("bar 1.0.0", 60_000)]

    def two_attempts(self, second_messages, second_invocations):
        reference = arm("rustc", self.REFERENCE, self.REFERENCE_INVOCATIONS)
        first = arm("bustc", self.REFERENCE, [invocation("foo 1.0.0", 6_000),
                                              invocation("bar 1.0.0", 6_000)])
        second = arm("bustc-r1", second_messages, second_invocations)
        seen = {"rustc": reference, "bustc-r0": first, "bustc-r1": second}
        tree_distance.build_arm = lambda tag, *a, **k: seen[
            "rustc" if str(tag).startswith("rustc") else str(tag)]

        class Two(Arguments):
            attempt_reps = 2

        return tree_distance.run(Two())

    def test_two_attempts_that_disagree_publish_no_count(self):
        result, code = self.two_attempts([artifact("id:foo", "foo")],
                                         [invocation("foo 1.0.0", 6_000)])
        self.assertEqual(code, 2)
        self.assertEqual(result["determinism"]["counts"], [2, 1])
        self.assertEqual([row["package"] for row in result["determinism"]["differing"]], ["bar 1.0.0"])
        printed = tree_distance.text(result)
        self.assertIn("THE INSTRUMENT DISAGREES WITH ITSELF", printed)
        self.assertNotIn("compiled at", printed)

    def test_two_attempts_that_agree_publish_the_count(self):
        result, code = self.two_attempts(self.REFERENCE, [invocation("foo 1.0.0", 6_000),
                                                          invocation("bar 1.0.0", 6_000)])
        self.assertEqual(code, 0)
        self.assertTrue(result["determinism"]["agree"])
        self.assertEqual(result["determinism"]["counts"], [2, 2])
        self.assertIn("2 of 2 compiled", tree_distance.text(result))

    def test_one_attempt_cannot_disagree_with_itself(self):
        seen = {"rustc": arm("rustc", self.REFERENCE, self.REFERENCE_INVOCATIONS),
                "bustc": arm("bustc", self.REFERENCE, [invocation("foo 1.0.0", 6_000),
                                                       invocation("bar 1.0.0", 6_000)])}
        tree_distance.build_arm = lambda tag, *a, **k: seen[
            "rustc" if str(tag).startswith("rustc") else "bustc"]
        result, code = tree_distance.run(Arguments())
        self.assertEqual(code, 0)
        self.assertEqual(result["determinism"]["reps"], 1)
        self.assertTrue(result["determinism"]["agree"])


class SummaryLine(unittest.TestCase):
    """The one line two runs are compared by, and the pins behind every token.

    A count without a pin is not comparable: tonight's field moved by one crate
    between two shas with nothing in the artifact naming the commit, the lock, the
    flags or the binary. These cases hold the line to its shape and hold an absent
    pin to `unpinned` rather than to the checkout's HEAD.
    """

    def target(self, holder):
        """A fake <target>/release/bustc, plus whatever manifest the case wants."""
        target = tempfile.mkdtemp(prefix="tree-provenance-test-")
        self.addCleanup(shutil.rmtree, target, True)
        os.makedirs(os.path.join(target, "release"))
        binary = os.path.join(target, "release", "bustc")
        with open(binary, "wb") as f:
            f.write(b"\x7fELF not really\n")
        holder["target"] = target
        holder["binary"] = binary
        return binary

    def manifest(self, holder, head_sha, sha256=None):
        import hashlib

        with open(holder["binary"], "rb") as f:
            live = hashlib.sha256(f.read()).hexdigest()
        manifest = {
            "head_sha": head_sha,
            "sources": {"sha256": "d" * 64, "files": 3},
            "binaries": [{"path": "release/bustc", "sha256": sha256 or live, "bytes": 16,
                          "mtime": 0}],
        }
        with open(os.path.join(holder["target"], "build-manifest.json"), "w") as f:
            json.dump(manifest, f)
        return live

    def summarised(self, md5="b1c8cff8bcc9ff33b9ba6abd2c33be98"):
        counted = {"crates": 22, "compiled": 6, "refused": 6, "blocked": 10, "attempted": 12}
        split = {"own_code": ["anyhow 1.0.105"], "arguments": [],
                 "blocked_behind": [{"crate": "clap 4.6.10", "by": "clap_builder 4.6.10"}],
                 "unattributed": []}
        flags = {"cfg": [{"spec": '--cfg feature="alloc"', "crates": 2, "names": []},
                         {"spec": '--cfg feature="std"', "crates": 20, "names": []}]}
        commit = {"sha": "495cbcab7" + "0" * 31, "short": "495cbcab7",
                  "source": "the build manifest beside the binary", "sources_sha256": "d" * 64}
        return tree_distance.summarise(counted, split, commit, flags, "release", 1, md5)

    def test_the_line_names_the_sha_the_flags_and_the_binary(self):
        self.assertEqual(
            self.summarised()["line"],
            '6 of 22 compiled at 495cbcab7 with --cfg feature="alloc" --cfg feature="std" '
            "--profile release --jobs 1 and bustc b1c8cff8",
        )

    def test_the_refusal_split_is_in_the_summary(self):
        summary = self.summarised()
        self.assertEqual(summary["refused_own_code"], 1)
        self.assertEqual(summary["blocked_behind_refusal"], 1)
        self.assertEqual(summary["refused_arguments"], 0)

    def test_a_pinned_binary_names_the_commit_it_was_built_from(self):
        holder = {}
        binary = self.target(holder)
        self.manifest(holder, "a" * 40)
        provenance = tree_distance.provenance(binary)
        self.assertEqual(provenance["commit"]["sha"], "a" * 40)
        self.assertEqual(provenance["commit"]["short"], "a" * 9)
        self.assertEqual(provenance["commit"]["sources_sha256"], "d" * 64)

    def test_a_binary_with_no_manifest_is_unpinned_and_says_why(self):
        holder = {}
        provenance = tree_distance.provenance(self.target(holder))
        self.assertIsNone(provenance["commit"]["sha"])
        self.assertIn("no build manifest", provenance["commit"]["source"])

    def test_a_manifest_for_another_build_is_not_a_pin(self):
        """The file in hand must be the file the manifest packaged, or the sha is not its own."""
        holder = {}
        binary = self.target(holder)
        self.manifest(holder, "a" * 40, sha256="e" * 64)
        provenance = tree_distance.provenance(binary)
        self.assertIsNone(provenance["commit"]["sha"])
        self.assertIn("describes another build", provenance["commit"]["source"])

    def test_the_cfg_flags_are_read_from_the_argv_cargo_passed(self):
        reference = {"invocations": [
            {"crate": "serde_core", "argv": ["rustc", "--crate-name", "serde_core", "--cfg",
                                             'feature="std"', "--cfg", 'feature="alloc"', "src/lib.rs"]},
            {"crate": "itoa", "argv": ["rustc", "--crate-name", "itoa", "--cfg",
                                       'feature="std"', "src/lib.rs"]},
            {"crate": "___", "argv": ["rustc", "-", "--print=cfg"]},
        ]}
        flags = tree_distance.cargo_flags(reference)
        self.assertEqual([row["spec"] for row in flags["cfg"]],
                         ['--cfg feature="alloc"', '--cfg feature="std"'])
        self.assertEqual([row["crates"] for row in flags["cfg"]], [1, 2])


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


def refusal(package, message, code=None, file_name=None, target="foo"):
    span = {"is_primary": True, "line_start": 0, "column_start": 0}
    if file_name:
        span["file_name"] = file_name
    return {"reason": "compiler-message", "package_id": package, "target": {"name": target},
            "message": {"level": "error", "message": message, "spans": [span],
                        "code": {"code": code} if code else None}}


class SpanlessRefusal(unittest.TestCase):
    """A refusal with no span is not evidence about the command line.

    bustc writes `BUSTY001` on the dummy span when codegen cannot lower an item and
    has no source location to point at — `heck`'s 12-byte store into an 8-byte
    destination is the case that filed a crate's wall as a usage error — and a
    refused argument is `BUSTY002` on that same dummy span, so the diagnostic alone
    says which of the two it is for neither. `classify` asks the compiler instead,
    and these three cases pin what that answer is allowed to decide.
    """

    HECK = ("code generation for def 1447 is not possible in this build (backend: native): "
            "a store of 12 bytes into a 8-byte destination (%l43)")

    def refused(self, messages, arguments_refused):
        rows = tree_distance.classify(arm("bustc", messages, []), NAMES, arguments_refused)
        return rows["foo 1.0.0"]["first_wall"]

    @staticmethod
    def never(package, target, refusal=None):
        return False

    @staticmethod
    def always(package, target, refusal=None):
        return True

    def test_a_spanless_codegen_wall_is_the_crates(self):
        wall = self.refused([refusal("id:foo", self.HECK, code="BUSTY001")], self.never)
        self.assertFalse(wall["usage"], "a spanless codegen wall was filed as an argument refusal")
        self.assertEqual(wall["unit"], "crate")
        self.assertEqual(wall["code"], "BUSTY001")

    def test_a_refused_command_line_is_still_the_arguments(self):
        wall = self.refused(
            [refusal("id:foo", "unrecognized option: `--bogus`", code="BUSTY002")],
            self.always,
        )
        self.assertTrue(wall["usage"])
        self.assertEqual(wall["unit"], "arguments")

    def test_a_wall_that_names_its_line_is_never_the_arguments(self):
        """The compiler's answer about the argv decides nothing about a spanned wall."""
        wall = self.refused(
            [refusal("id:foo", "no method named `map_or`", code="E0599", file_name="src/lib.rs")],
            self.always,
        )
        self.assertFalse(wall["usage"])
        self.assertEqual(wall["unit"], "crate")


class ArgumentProbe(unittest.TestCase):
    """The question put to the compiler: does it refuse this command line?

    The replay keeps every option and swaps only the source, so an argv the parser
    refuses is refused again while a wall inside the crate is not.
    """

    INVOCATION = {"crate": "foo", "source": "/tree/src/lib.rs",
                  "argv": ["/nowhere/bustc", "--crate-name", "foo", "--error-format=json",
                           "--out-dir", "/tree/target/x", "src/lib.rs"]}

    def refuses(self, body, refusal=None):
        work = tempfile.mkdtemp(prefix="argument-probe-test-")
        self.addCleanup(shutil.rmtree, work, True)
        tree = os.path.join(work, "tree")
        os.makedirs(os.path.join(tree, "src"))
        stub = os.path.join(work, "bustc")
        with open(stub, "w") as f:
            f.write("#!/bin/sh\n" + body)
        os.chmod(stub, 0o755)
        invocation = dict(self.INVOCATION, source=os.path.join(tree, "src", "lib.rs"))
        return tree_distance.refuses_arguments(stub, invocation, tree, work, refusal)

    def test_a_command_line_the_compiler_takes_is_not_refused(self):
        self.assertFalse(self.refuses("exit 0\n"))

    def test_an_option_the_compiler_refuses_is_a_refused_command_line(self):
        self.assertTrue(self.refuses(
            "echo '{\"message\":{\"level\":\"error\",\"message\":\"unrecognized option\","
            "\"code\":{\"code\":\"BUSTY002\"},\"spans\":[{\"line_start\":0}]}}'\nexit 1\n"))

    def test_a_refusal_about_the_source_is_not_a_refused_command_line(self):
        self.assertFalse(self.refuses(
            "echo '{\"message\":{\"level\":\"error\",\"message\":\"bad token\","
            "\"spans\":[{\"file_name\":\"probe.rs\",\"line_start\":1}]}}'\nexit 1\n"))

    def test_a_different_wall_over_the_same_command_line_is_not_the_arguments(self):
        """`clap_builder`'s argv refuses a one-line source over an `--extern` it cannot
        read. Without the sentence, that refusal is filed as the command line's."""
        body = ("echo '{\"message\":{\"level\":\"error\",\"message\":\"the metadata of "
                "`anstyle` gives `Color::cmp` a signature this build cannot represent\","
                "\"spans\":[{\"line_start\":0}]}}'\nexit 1\n")
        heck = "code generation for def 1447 is not possible in this build"
        self.assertFalse(self.refuses(body, heck))
        self.assertTrue(self.refuses(body, "the metadata of `anstyle` gives `Color::cmp` "
                                            "a signature this build cannot represent"))

    def test_the_question_is_put_to_the_unit_that_reported(self):
        """A build script and its library are separate command lines, and the wall names one."""
        work = tempfile.mkdtemp(prefix="argument-probe-test-")
        self.addCleanup(shutil.rmtree, work, True)
        saved = tree_distance.WORK
        tree_distance.WORK = work
        self.addCleanup(setattr, tree_distance, "WORK", saved)
        tree = os.path.join(work, "tree")
        lib = os.path.join(tree, "foo-1.0.0", "src", "lib.rs")
        script = os.path.join(tree, "foo-1.0.0", "build.rs")
        os.makedirs(os.path.dirname(lib))
        log = os.path.join(work, "asked.txt")
        stub = os.path.join(work, "bustc")
        with open(stub, "w") as f:
            f.write('#!/bin/sh\nfor a in "$@"; do echo "$a" >> %s; done\nexit 0\n' % log)
        os.chmod(stub, 0o755)
        arms = arm("bustc", [], [
            {"crate": "foo", "source": lib, "argv": [stub, "--crate-name", "foo", "foo-1.0.0/src/lib.rs"]},
            {"crate": "build_script_build", "source": script,
             "argv": [stub, "--crate-name", "build_script_build", "foo-1.0.0/build.rs"]},
        ])
        asked = tree_distance.argument_refusals(arms, {"id:foo": "foo 1.0.0"}, stub, tree)
        self.assertFalse(asked("foo 1.0.0", "build_script_build"))
        with open(log) as f:
            self.assertEqual(f.read().split(),
                             ["--crate-name", "build_script_build",
                              os.path.join(work, "arg-probe", "probe.rs")])


if __name__ == "__main__":
    unittest.main()
