"""What the coverage classifier must not get wrong.

The load-bearing distinction is failed versus unavailable: a crate that fails on
a missing dependency from the local cache is not evidence about the compiler,
and counting it as an exclusion would make the subset look worse than it is (or
the reverse, if it is excused as a crash). The second thing the suite pins is
that a compiler diagnostic always wins over any cargo-shaped text: rustc's
E0063 is literally "missing field ... in initializer", and a manifest rule that
reads stderr before the diagnostics files a real exclusion as unavailable.

The timings fixture is a real `cargo --timings` report captured from a build of
this harness, not a hand-written shape, so a change in cargo's format fails the
test instead of silently turning the weight fraction into wall time.
"""

import importlib.util
import json
import os
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)

from harness.core import coverage  # noqa: E402

FIXTURES = os.path.join(ROOT, "harness", "tests", "fixtures")


def load_cli():
    """The driver module: its slicing, version ordering and timings parser."""
    spec = importlib.util.spec_from_file_location(
        "coverage_cli", os.path.join(ROOT, "scripts", "coverage.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def messages(*items) -> str:
    return "\n".join(json.dumps(item) for item in items)


def diag(code, message, file_name=None, level="error"):
    spans = [{"file_name": file_name, "line_start": 3, "line_end": 3}] if file_name else []
    return {"reason": "compiler-message",
            "message": {"level": level, "message": message,
                        "code": {"code": code, "explanation": None} if code else None,
                        "spans": spans, "rendered": f"error[{code}]: {message}\n" if code
                        else f"error: {message}\n"}}


def finished(success=True, elapsed=1.5):
    return {"reason": "build-finished", "success": success, "elapsed": elapsed}


class ParseEventsTest(unittest.TestCase):
    def test_first_error_and_build_finished(self):
        events = coverage.parse_events(messages(
            diag("E0432", "unresolved import `foo`", "/x/registry/src/a-1/src/lib.rs"),
            diag("E0599", "no method", "/x/registry/src/b-2/src/lib.rs"),
            finished(False, 2.25)).splitlines())
        self.assertEqual(events["finished"], {"success": False, "elapsed_s": 2.25})
        self.assertEqual([e["code"] for e in events["errors"]], ["E0432", "E0599"])

    def test_a_repeated_error_is_counted_once(self):
        one = diag("E0308", "mismatched types", "/x/lib.rs")
        events = coverage.parse_events(messages(one, one).splitlines())
        self.assertEqual(len(events["errors"]), 1)

    def test_warnings_are_not_errors(self):
        events = coverage.parse_events(messages(
            diag("W0001", "unused", "/x/lib.rs", level="warning")).splitlines())
        self.assertEqual(events["errors"], [])

    def test_a_stream_without_build_finished_is_not_a_zero(self):
        events = coverage.parse_events(["not json at all"])
        self.assertIsNone(events["finished"])

    def test_only_cargo_s_own_lines_count(self):
        stderr = ("error: failed to run custom build command for `libfoo v0.1.0`\n"
                  "--- stderr\n"
                  "  thread 'main' panicked: failed to download https://x/y.tar.gz\n")
        own = coverage.cargo_lines(stderr)
        self.assertEqual(len(own), 1)
        self.assertIn("custom build command", own[0])


class ClassifyTest(unittest.TestCase):
    def events(self, *items):
        return coverage.parse_events(messages(*items).splitlines())

    def test_exit_zero_is_compiled(self):
        self.assertEqual(coverage.classify(0, self.events(finished()), "")["status"],
                         "compiled")

    def test_a_compiler_error_is_the_only_exclusion(self):
        out = coverage.classify(101, self.events(
            diag("E0432", "unresolved import `foo`",
                 "/x/.cargo/registry/src/index/serde-1.0.0/src/lib.rs"),
            finished(False)), "error: could not compile `cov_x`", crate="serde")
        self.assertEqual(out["status"], "failed")
        self.assertEqual(out["error_code"], "E0432")
        self.assertEqual(out["error_origin"], "crate")

    def test_a_real_e0063_is_failed_not_a_manifest_miss(self):
        # The full stderr a build of a broken crate produces: cargo's own
        # "error: could not compile" line plus rustc's E0063. "missing field" is
        # rustc's words, not cargo's, and must never reach the manifest rule.
        stderr = ("error[E0063]: missing field `name` in initializer of `Person`\n"
                  " --> src/main.rs:3:19\n"
                  "error: could not compile `cov_x` (lib) due to 1 previous error\n")
        out = coverage.classify(101, self.events(
            diag("E0063", "missing field `name` in initializer of `Person`", "src/main.rs"),
            finished(False)), stderr, crate="cov_x")
        self.assertEqual(out["status"], "failed")
        self.assertEqual(out["error_code"], "E0063")

    def test_a_dependency_failure_is_an_exclusion_and_says_where(self):
        out = coverage.classify(101, self.events(
            diag("E0433", "failed to resolve",
                 "/x/.cargo/registry/src/index/proc-macro2-1/src/lib.rs"),
            finished(False)), "error: could not compile `proc-macro2`", crate="serde")
        self.assertEqual(out["status"], "failed")
        self.assertEqual(out["error_origin"], "dependency")

    def test_a_build_script_that_mentions_downloads_is_not_a_network_miss(self):
        stderr = ("error: failed to run custom build command for `openssl-sys v0.9.1`\n"
                  "--- stderr\n"
                  "failed to download https://example.com/openssl.tar.gz: connection reset\n")
        out = coverage.classify(101, {"errors": [], "finished": None}, stderr,
                                crate="openssl-sys")
        self.assertEqual(out["status"], "failed")
        self.assertEqual(out["reason"], "build-script")

    def test_an_offline_cache_miss_is_unavailable_not_excluded(self):
        stderr = ("error: no matching package named `trybuild` found\n"
                  "location searched: crates.io index\n"
                  "required by package `anyhow v1.0.104`\n")
        out = coverage.classify(101, {"errors": [], "finished": None}, stderr, crate="anyhow")
        self.assertEqual(out["status"], "unavailable")
        self.assertEqual(out["reason"], "offline-miss")

    def test_a_cache_miss_with_a_stale_diagnostic_is_still_unavailable(self):
        # cargo can print a dependency's error before it fails to resolve a later
        # package; the crate was never reached, so it is not an exclusion.
        stderr = "error: failed to load source for dependency `syn`\n"
        out = coverage.classify(101, self.events(
            diag("E0432", "unresolved import", "/x/registry/src/index/syn-2/src/lib.rs")),
            stderr, crate="serde")
        self.assertEqual(out["status"], "unavailable")
        self.assertEqual(out["reason"], "offline-miss")

    def test_a_network_failure_is_unavailable(self):
        stderr = ("error: failed to download `serde v1.0.0`\n"
                  "Caused by: spurious network error (2 tries remaining)\n")
        out = coverage.classify(101, {"errors": [], "finished": None}, stderr, crate="serde")
        self.assertEqual(out["status"], "unavailable")
        self.assertEqual(out["reason"], "network")

    def test_a_bin_only_crate_has_no_library_target(self):
        stderr = "error: no library targets found in package `ripgrep`\n"
        out = coverage.classify(101, {"errors": [], "finished": None}, stderr, crate="ripgrep")
        self.assertEqual(out["status"], "unavailable")
        self.assertEqual(out["reason"], "no-library-target")

    def test_an_unresolvable_version_is_unavailable(self):
        stderr = "error: failed to select a version for the requirement `foo = \"=9.9.9\"`\n"
        out = coverage.classify(101, {"errors": [], "finished": None}, stderr, crate="foo")
        self.assertEqual(out["status"], "unavailable")
        self.assertEqual(out["reason"], "resolve")

    def test_a_build_script_failure_is_an_exclusion_with_no_code(self):
        stderr = ("error: failed to run custom build command for `libfoo v0.1.0`\n"
                  "process didn't exit successfully\n")
        out = coverage.classify(101, {"errors": [], "finished": None}, stderr, crate="libfoo")
        self.assertEqual(out["status"], "failed")
        self.assertIsNone(out["error_code"])
        self.assertEqual(out["reason"], "build-script")

    def test_an_oom_abort_is_declined_not_failed(self):
        stderr = "error: could not compile `big`\nmemory allocation of 8 bytes failed\n"
        self.assertEqual(coverage.classify(101, {}, stderr, crate="big")["status"], "declined")

    def test_a_killed_process_is_declined(self):
        self.assertEqual(coverage.classify(-9, {}, "", crate="big")["status"], "declined")
        self.assertEqual(coverage.classify(137, {}, "", crate="big")["status"], "declined")

    def test_every_unavailable_reason_is_in_the_closed_set(self):
        cases = ["error: no matching package named `x` found",
                 "error: failed to download `x`",
                 "error: failed to select a version for the requirement `x`",
                 "error: no library targets found in package `x`",
                 "error: failed to parse manifest at `/x/Cargo.toml`"]
        for stderr in cases:
            out = coverage.classify(101, {"errors": [], "finished": None}, stderr, crate="x")
            self.assertEqual(out["status"], "unavailable", stderr)
            self.assertIn(out["reason"], coverage.UNAVAILABLE, stderr)

    def test_the_first_error_s_line_is_not_the_message_twice(self):
        events = self.events(diag("E0308", "mismatched types", "/x/lib.rs"), finished(False))
        line = coverage._line(events["errors"][0])
        self.assertEqual(line.count("mismatched types"), 1)
        self.assertTrue(line.startswith("error[E0308]:"))


class ArtifactTest(unittest.TestCase):
    """The byte count is read from the files cargo named, not from a glob.

    The glob missed every row on CI once -- 0 of 100 crates had a `rmeta_bytes` --
    while the check passed, so the byte half of the claim was absent rather than
    wrong. Cargo's `compiler-artifact` records carry the paths it wrote.
    """

    def events(self):
        with open(os.path.join(FIXTURES, "cargo-check-events.jsonl")) as f:
            return coverage.parse_events(f.read().splitlines())

    def test_the_crate_s_artifacts_are_selected_from_cargo_s_own_ids(self):
        arts = coverage.crate_artifacts(self.events(), "thiserror", "2.0.21")
        self.assertEqual({a["target"] for a in arts}, {"build-script-build", "thiserror"})
        self.assertTrue(all("thiserror@2.0.21" in a["package"] for a in arts))

    def test_a_sibling_whose_name_starts_with_the_crate_is_not_selected(self):
        arts = coverage.crate_artifacts(self.events(), "thiserror", "2.0.21")
        self.assertTrue(arts)
        arts = coverage.crate_artifacts(self.events(), "thiserror-impl", "2.0.21")
        self.assertTrue(all("thiserror-impl@" in a["package"] for a in arts))

    def test_a_dependency_s_artifacts_are_not_selected(self):
        arts = coverage.crate_artifacts(self.events(), "proc-macro2", "1.0.107")
        # the build script and the check unit, and nothing of thiserror's
        self.assertEqual({a["target"] for a in arts}, {"build-script-build", "proc_macro2"})
        self.assertTrue(all("proc-macro2@" in a["package"] for a in arts))

    def test_the_bytes_come_from_the_file_cargo_named(self):
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "libthiserror-abc.rmeta")
            with open(path, "wb") as f:
                f.write(b"x" * 7)
            self.assertEqual(coverage.rmeta_bytes([{"files": [path]}]), 7)

    def test_no_rmeta_named_is_not_a_zero(self):
        self.assertIsNone(coverage.rmeta_bytes([{"files": ["/x/libfoo.rlib"]}]))
        self.assertIsNone(coverage.rmeta_bytes([]))

    def test_a_proc_macro_unit_names_the_gap_instead_of_reading_zero(self):
        # thiserror-impl 2.0.21 and serde_derive 1.0.229 were the two top-100 rows
        # whose byte claim went missing: a proc-macro lib is a shared object, so it
        # has no .rmeta, and "no files" must not be read as "wrote nothing".
        self.assertEqual(coverage.metadata_bytes([{"files": ["/x/libthiserror_impl.so"]}]),
                         (None, "no-rmeta-target"))
        self.assertEqual(coverage.metadata_bytes([]), (None, None))

    def test_metadata_bytes_says_which_fact_it_came_from(self):
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "libthiserror-abc.rmeta")
            with open(path, "wb") as f:
                f.write(b"x" * 11)
            self.assertEqual(coverage.metadata_bytes([{"files": [path, "x.d"]}]),
                             (11, "cargo-artifacts"))


class SummarizeTest(unittest.TestCase):
    def rows(self):
        return [
            {"status": "compiled", "weight_s": 10.0, "rmeta_bytes": 1000,
             "weight_source": "cargo-timings", "rmeta_source": "cargo-artifacts"},
            {"status": "compiled", "weight_s": 20.0, "rmeta_bytes": 3000,
             "weight_source": "cargo-timings", "rmeta_source": "cargo-artifacts"},
            {"status": "failed", "weight_s": 40.0, "error_code": "E0432",
             "error_origin": "crate", "first_error": "error[E0432]",
             "weight_source": "cargo-timings"},
            {"status": "failed", "weight_s": 10.0, "error_code": "E0432",
             "error_origin": "dependency", "first_error": "error[E0432]",
             "weight_source": "cargo-timings"},
            {"status": "failed", "weight_s": 5.0, "error_code": None,
             "error_origin": "unknown", "first_error": "error: build script",
             "weight_source": "wall"},
            {"status": "unavailable", "weight_s": 0.0, "reason": "not-in-local-cache",
             "weight_source": "wall"},
            {"status": "unavailable", "weight_s": 0.0, "reason": "offline-miss",
             "weight_source": "wall"},
            {"status": "declined", "weight_s": 0.0, "weight_source": "wall"},
            {"status": "skipped", "weight_s": 0.0, "weight_source": "wall"},
            {"status": "compiled", "weight_s": 15.0, "weight_source": "wall"},
        ]

    def test_both_denominators_carry_their_own_numbers(self):
        s = coverage.summarize("top-10", self.rows(), total=10, source="cache", tier_size=100)
        self.assertEqual(s["counts"], {"compiled": 3, "failed": 3, "unavailable": 2,
                                       "declined": 1, "skipped": 1})
        self.assertEqual(s["fraction_compiled_of_tier"], 0.03)   # 3 of 100
        self.assertEqual(s["fraction_compiled_of_run"], 0.3)     # 3 of 10
        self.assertEqual(s["fraction_compiled_of_testable"], 0.5)  # 3 of 6
        self.assertTrue(s["sampled"])

    def test_the_weight_fraction_names_where_each_row_s_weight_came_from(self):
        s = coverage.summarize("top-10", self.rows(), total=10, source="cache")
        self.assertEqual(s["weight_source"], {"cargo-timings": 4, "wall": 6})
        self.assertEqual(s["fraction_compiled_by_weight"], round(45.0 / 100.0, 4))
        self.assertTrue(any("wall time" in w for w in s["weak"]))

    def test_a_row_with_no_rmeta_target_is_named_not_dropped(self):
        rows = self.rows()
        rows[-1] = {**rows[-1], "rmeta_bytes": None, "rmeta_source": "no-rmeta-target"}
        s = coverage.summarize("top-10", rows, total=10, source="cache")
        self.assertEqual(s["rmeta_source"],
                         {"cargo-artifacts": 2, "no-rmeta-target": 1})
        self.assertEqual(s["rmeta_bytes"], 4000)

    def test_the_byte_source_is_reported_per_row(self):
        s = coverage.summarize("top-10", self.rows(), total=10, source="cache")
        self.assertEqual(s["rmeta_source"], {"cargo-artifacts": 2})

    def test_the_histogram_counts_first_codes_and_origins_per_code(self):
        s = coverage.summarize("top-10", self.rows(), total=10, source="cache")
        self.assertEqual(s["error_histogram"], {"E0432": 2, "(no code)": 1})
        self.assertEqual(s["error_origins_by_code"],
                         {"E0432": {"crate": 1, "dependency": 1}, "(no code)": {"unknown": 1}})

    def test_unavailable_is_counted_by_reason_and_never_as_an_exclusion(self):
        s = coverage.summarize("top-10", self.rows(), total=10, source="cache")
        self.assertEqual(s["unavailable_histogram"],
                         {"not-in-local-cache": 1, "offline-miss": 1})
        self.assertEqual(sum(s["error_histogram"].values()), s["counts"]["failed"])

    def test_a_full_run_is_not_labelled_a_sample(self):
        s = coverage.summarize("top-10", self.rows(), total=10, source="cache", tier_size=10)
        self.assertFalse(s["sampled"])


class VerdictTest(unittest.TestCase):
    def summary(self, compiled, failed, unavailable=0, skipped=0, declined=0, tier_size=None):
        total = compiled + failed + unavailable + skipped + declined
        rows = ([{"status": "compiled", "weight_s": 1.0}] * compiled
                + [{"status": "failed", "weight_s": 1.0}] * failed
                + [{"status": "unavailable", "weight_s": 0.0, "reason": "x"}] * unavailable
                + [{"status": "skipped", "weight_s": 0.0}] * skipped
                + [{"status": "declined", "weight_s": 0.0}] * declined)
        return coverage.summarize("t", rows, total=total, source="cache",
                                  budget_exhausted=bool(skipped),
                                  tier_size=tier_size or total)

    def test_below_the_plan_s_bar_is_named(self):
        v = coverage.verdict(self.summary(80, 20))
        self.assertEqual(v["verdict"], "below_bar")
        self.assertEqual(v["fails"], ["count"])

    def test_at_the_bar_passes(self):
        self.assertEqual(coverage.verdict(self.summary(95, 5))["verdict"], "at_or_above_bar")

    def test_a_sampled_tier_is_provisional_and_cannot_clear_the_bar(self):
        v = coverage.verdict(self.summary(20, 0, tier_size=1000))
        self.assertTrue(v["provisional"])
        # 20 of 1000 measured: the floor is 2%, the ceiling is 100%, and the bar
        # sits inside that range. A sample neither clears nor fails it.
        self.assertEqual(v["verdict"], "indeterminate")
        self.assertEqual(v["indeterminate"], ["count"])
        self.assertEqual(v["fails"], [])
        self.assertEqual(v["unplaced"], 980)
        self.assertEqual(v["count_floor"], 0.02)
        self.assertEqual(v["count_ceiling"], 1.0)
        self.assertEqual(v["count_margin"], round(0.02 - 0.90, 4))

    def test_an_unavailable_crate_puts_the_bar_inside_the_range(self):
        v = coverage.verdict(self.summary(80, 0, unavailable=10, tier_size=100))
        self.assertEqual(v["verdict"], "indeterminate")
        self.assertTrue(v["provisional"])
        self.assertEqual((v["count_floor"], v["count_ceiling"]), (0.8, 1.0))

    def test_a_ceiling_under_the_bar_is_a_firm_below_bar(self):
        # every crate in the tier placed, and the weight bar passes: the count fail
        # is decided by the ceiling, so no unknown can flip it
        v = coverage.verdict(self.summary(80, 20))
        self.assertEqual(v["verdict"], "below_bar")
        self.assertEqual(v["count_ceiling"], 0.8)
        self.assertEqual(v["unplaced"], 0)
        self.assertFalse(v["provisional"])

    def test_an_unavailable_crate_keeps_a_weight_fail_provisional(self):
        # the 5 unavailable crates add no weight, so the weight fail rests on a
        # denominator that could still grow
        v = coverage.verdict(self.summary(70, 25, unavailable=5, tier_size=100))
        self.assertEqual(v["verdict"], "below_bar")
        self.assertTrue(v["provisional"])
        self.assertEqual(v["unplaced"], 5)

    def test_a_crate_that_fails_to_compile_carries_the_wall_it_cost(self):
        # Cargo records a failed unit with `duration: 0.0`. If that zero were the
        # weight, 90 compiled crates would weigh 90 s against 0 s of failure and
        # the 0.8 weight bar could not be failed by anything that fails.
        rows = ([{"status": "compiled", "weight_s": 1.0, "weight_source": "cargo-timings"}] * 90
                + [{"status": "failed", "weight_s": 100.0, "error_code": "E0063",
                    "error_origin": "crate", "weight_source": "wall"}] * 10)
        s = coverage.summarize("t", rows, total=100, source="network", tier_size=100)
        self.assertEqual(s["weight_source"], {"cargo-timings": 90, "wall": 10})
        v = coverage.verdict(s)
        self.assertEqual(v["verdict"], "below_bar")
        self.assertEqual(v["fails"], ["weight"])
        self.assertFalse(v["provisional"])

    def test_a_host_bounded_tier_is_provisional(self):
        self.assertTrue(coverage.verdict(self.summary(1000, 0, declined=3))["provisional"])

    def test_a_truncated_tier_is_provisional(self):
        self.assertTrue(coverage.verdict(self.summary(8, 2, skipped=90))["provisional"])

    def test_no_measurement_is_not_a_pass(self):
        self.assertEqual(coverage.verdict(self.summary(0, 0, unavailable=10))["verdict"],
                         "no_measurement")


class ReportTest(unittest.TestCase):
    def result(self):
        s = coverage.summarize("top-100", SummarizeTest().rows(), total=10, source="cache",
                               tier_size=100)
        s["verdict"] = coverage.verdict(s)
        return {"plan": "coverage", "source": "cache", "run": "r1", "written": "now",
                "tiers": [s], "cost": {"runner": "ci", "usd_per_minute": 0.008,
                                       "crate_seconds": 100.0,
                                       "projected_billed_minutes": 2,
                                       "projected_usd": 0.016, "basis": "projection"}}

    def test_every_fraction_prints_its_denominator(self):
        text = coverage.report_markdown(self.result())
        self.assertIn("3 of 100 ranks", text)      # the tier
        self.assertIn("3 of 10", text)             # this run
        self.assertIn("3 of 6", text)              # testable
        self.assertIn("of cargo `--timings` unit seconds", text)

    def test_the_origin_column_is_per_code(self):
        text = coverage.report_markdown(self.result())
        row = next(l for l in text.splitlines() if l.startswith("| `E0432`"))
        self.assertIn("crate 1, dependency 1", row)

    def test_failures_are_split_by_whether_the_error_lived_in_a_dependency(self):
        text = coverage.report_markdown(self.result())
        self.assertIn("3 crates excluded, 1 of them on a dependency", text)

    def test_a_provisional_verdict_is_labelled(self):
        self.assertIn("provisional", coverage.report_markdown(self.result()))

    def test_the_blind_spots_are_printed(self):
        text = coverage.report_markdown(self.result())
        for needle in ("Features", "Targets", "Binaries", "Version drift"):
            self.assertIn(needle, text)


class WindowTest(unittest.TestCase):
    """A limit's default must never be the thing that decides nothing ran."""

    def setUp(self):
        self.cli = load_cli()
        self.entries = [{"rank": i, "name": f"c{i}"} for i in range(1, 101)]

    def test_no_limit_means_every_rank(self):
        self.assertEqual(len(self.cli.window(self.entries, 0, None)), 100)

    def test_zero_is_not_a_silent_empty_run(self):
        self.assertEqual(len(self.cli.window(self.entries, 0, 0)), 100)

    def test_a_limit_takes_that_many_and_an_offset_moves_the_start(self):
        rows = self.cli.window(self.entries, 80, 5)
        self.assertEqual([r["rank"] for r in rows], [81, 82, 83, 84, 85])

    def test_the_committed_plan_has_a_budget_for_every_tier(self):
        data = coverage.plan(ROOT)
        for tier in data["_tiers"]:
            self.assertIn(tier["name"], data["budgets"])
            # the budget has to exceed the tier's own projection, or the job
            # exits 3 truncated every week (top-100 projects to ~6 min).
            self.assertGreaterEqual(data["budgets"][tier["name"]], 1800)


class WeightOfTest(unittest.TestCase):
    """A failed unit's `duration: 0.0` is not a weight.

    Cargo records a unit that failed with `duration: 0.0`, so a failed crate whose
    weight came straight from `--timings` would weigh nothing and the 0.8 weight
    bar could not be failed by anything that fails to compile.
    """

    def setUp(self):
        self.cli = load_cli()

    def test_a_failed_crate_is_weighted_by_the_wall_it_cost(self):
        self.assertEqual(self.cli.weight_of({"status": "failed", "unit_s": 0.0,
                                             "wall_s": 4.5}, {}), (4.5, "wall"))

    def test_a_measured_unit_is_weighted_by_cargo_timings(self):
        self.assertEqual(self.cli.weight_of({"unit_s": 1.25, "wall_s": 4.5,
                                             "weight_source": "cargo-timings"}, {}),
                         (1.25, "cargo-timings"))

    def test_a_missing_unit_falls_back_to_the_sample_wall(self):
        self.assertEqual(self.cli.weight_of({}, {"wall_ms": 2500.0}), (2.5, "wall"))


class VersionKeyTest(unittest.TestCase):
    def setUp(self):
        self.cli = load_cli()

    def test_a_release_sorts_above_its_pre_release(self):
        paths = ["/c/serde-1.0.0", "/c/serde-1.0.0-rc.1", "/c/serde-0.9.0"]
        self.assertEqual(sorted(paths, key=self.cli._version_key, reverse=True),
                         ["/c/serde-1.0.0", "/c/serde-1.0.0-rc.1", "/c/serde-0.9.0"])

    def test_numeric_ordering_not_lexical(self):
        paths = ["/c/x-0.9.0", "/c/x-0.10.0", "/c/x-0.2.1"]
        self.assertEqual(sorted(paths, key=self.cli._version_key, reverse=True),
                         ["/c/x-0.10.0", "/c/x-0.9.0", "/c/x-0.2.1"])


class UnitWeightTest(unittest.TestCase):
    def setUp(self):
        self.cli = load_cli()
        import tempfile
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(lambda: __import__("shutil").rmtree(self.tmp, ignore_errors=True))

    def write_report(self, units):
        import time
        directory = os.path.join(self.tmp, "cargo-timings")
        os.makedirs(directory, exist_ok=True)
        path = os.path.join(directory, "cargo-timing-20260101T000000Z-abc.html")
        with open(path, "w") as f:
            f.write("<html><script>\nconst UNIT_DATA = " + json.dumps(units)
                    + ";\n</script></html>")
        os.utime(path, (time.time(), time.time()))
        return self.tmp

    def test_a_real_cargo_report_prices_the_crate_s_own_units(self):
        with open(os.path.join(FIXTURES, "cargo-timing-units.json")) as f:
            real = json.load(f)
        out = self.cli.unit_weights(self.write_report(real["units"]), "hashbrown")
        self.assertAlmostEqual(out["unit_s"], 1.69, places=3)
        self.assertEqual(out["version"], real["units"][-1]["version"])

    def test_the_build_script_is_not_charged_to_the_crate(self):
        target = self.write_report([
            {"name": "serde", "mode": "todo", "target": " (check)", "duration": 1.25,
             "version": "1.0.0"},
            {"name": "serde", "mode": "todo", "target": " build-script", "duration": 9.0,
             "version": "1.0.0"},
            {"name": "serde", "mode": "run-custom-build", "target": " build-script (run)",
             "duration": 9.0, "version": "1.0.0"},
        ])
        self.assertEqual(self.cli.unit_weights(target, "serde")["unit_s"], 1.25)

    def test_no_report_for_the_crate_is_not_a_zero_weight(self):
        target = self.write_report([{"name": "other", "mode": "todo",
                                     "target": " (check)", "duration": 1.0}])
        self.assertEqual(self.cli.unit_weights(target, "serde"), {})


class PlanTest(unittest.TestCase):
    def test_the_committed_plan_names_three_tiers_and_the_bars(self):
        data = coverage.plan(ROOT)
        self.assertEqual([t["name"] for t in data["_tiers"]], ["top-100", "top-1k", "top-10k"])
        self.assertAlmostEqual(data["bars"]["count"], 0.9)
        self.assertAlmostEqual(data["bars"]["weight"], 0.8)

    def test_the_committed_ranks_are_ordered_over_the_whole_list(self):
        rows = coverage.ranks(ROOT)
        self.assertGreaterEqual(len(rows), 10000)
        inversions = [(i + 1, rows[i]["name"], rows[i + 1]["name"])
                      for i in range(len(rows) - 1)
                      if rows[i]["downloads"] < rows[i + 1]["downloads"]]
        self.assertEqual(inversions[:5], [])
        self.assertEqual([r["rank"] for r in rows[:3]], [1, 2, 3])
        self.assertEqual([r["rank"] for r in rows], list(range(1, len(rows) + 1)))


if __name__ == "__main__":
    unittest.main()
