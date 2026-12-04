"""What the coverage classifier must not get wrong.

The load-bearing distinction is failed versus unavailable: a crate that fails on
a missing dependency from the local cache is not evidence about the compiler,
and counting it as an exclusion would make the subset look worse than it is (or
the reverse, if it is excused as a crash). These tests use recorded cargo JSON
and stderr shapes, not a live registry, so they run anywhere.
"""

import json
import os
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)

from harness.core import coverage  # noqa: E402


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


class ClassifyTest(unittest.TestCase):
    def events(self, *items):
        return coverage.parse_events(messages(*items).splitlines())

    def test_exit_zero_is_compiled(self):
        out = coverage.classify(0, self.events(finished()), "")
        self.assertEqual(out["status"], "compiled")

    def test_a_compiler_error_is_the_only_exclusion(self):
        out = coverage.classify(101, self.events(
            diag("E0432", "unresolved import `foo`",
                 "/x/.cargo/registry/src/index/serde-1.0.0/src/lib.rs"),
            finished(False)), "error: could not compile `cov_x`", crate="serde")
        self.assertEqual(out["status"], "failed")
        self.assertEqual(out["error_code"], "E0432")
        self.assertEqual(out["error_origin"], "crate")

    def test_an_error_in_a_dependency_says_so(self):
        out = coverage.classify(101, self.events(
            diag("E0433", "failed to resolve", "/x/.cargo/registry/src/index/proc-macro2-1/src/lib.rs"),
            finished(False)), "error: could not compile `proc-macro2`", crate="serde")
        self.assertEqual(out["status"], "failed")
        self.assertEqual(out["error_origin"], "dependency")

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
        out = coverage.classify(101, {}, stderr, crate="big")
        self.assertEqual(out["status"], "declined")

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


class SummarizeTest(unittest.TestCase):
    def rows(self):
        return [
            {"status": "compiled", "weight_s": 10.0, "rmeta_bytes": 1000},
            {"status": "compiled", "weight_s": 20.0, "rmeta_bytes": 3000},
            {"status": "failed", "weight_s": 40.0, "error_code": "E0432",
             "error_origin": "crate", "first_error": "error[E0432]"},
            {"status": "failed", "weight_s": 10.0, "error_code": "E0432",
             "error_origin": "dependency", "first_error": "error[E0432]"},
            {"status": "failed", "weight_s": 5.0, "error_code": None,
             "error_origin": "unknown", "first_error": "error: build script"},
            {"status": "unavailable", "weight_s": 0.0, "reason": "not-in-local-cache"},
            {"status": "unavailable", "weight_s": 0.0, "reason": "offline-miss"},
            {"status": "declined", "weight_s": 0.0},
            {"status": "skipped", "weight_s": 0.0},
            {"status": "compiled", "weight_s": 15.0},
        ]

    def test_the_two_denominators_are_reported(self):
        s = coverage.summarize("top-10", self.rows(), total=10, source="cache")
        self.assertEqual(s["counts"], {"compiled": 3, "failed": 3, "unavailable": 2,
                                       "declined": 1, "skipped": 1})
        self.assertEqual(s["fraction_compiled_of_total"], 0.3)
        self.assertEqual(s["fraction_compiled_of_testable"], 0.5)
        self.assertEqual(s["fraction_compiled_by_weight"], round(45.0 / 100.0, 4))
        self.assertEqual(s["rmeta_bytes"], 4000)

    def test_the_histogram_counts_first_codes_and_where_they_lived(self):
        s = coverage.summarize("top-10", self.rows(), total=10, source="cache")
        self.assertEqual(s["error_histogram"], {"E0432": 2, "(no code)": 1})
        self.assertEqual(s["error_origin"], {"crate": 1, "dependency": 1, "unknown": 1})

    def test_unavailable_is_counted_by_reason_and_never_as_an_exclusion(self):
        s = coverage.summarize("top-10", self.rows(), total=10, source="cache")
        self.assertEqual(s["unavailable_histogram"],
                         {"not-in-local-cache": 1, "offline-miss": 1})
        self.assertEqual(sum(s["error_histogram"].values()), s["counts"]["failed"])

    def test_a_truncated_tier_is_weakened_in_words(self):
        s = coverage.summarize("top-10", self.rows(), total=10, source="cache",
                               budget_exhausted=True)
        joined = " ".join(s["weak"])
        self.assertIn("never attempted", joined)
        self.assertIn("unavailable, not", joined)


class VerdictTest(unittest.TestCase):
    def summary(self, compiled, failed, unavailable=0, skipped=0):
        total = compiled + failed + unavailable + skipped
        rows = ([{"status": "compiled", "weight_s": 1.0}] * compiled
                + [{"status": "failed", "weight_s": 1.0}] * failed
                + [{"status": "unavailable", "weight_s": 0.0, "reason": "x"}] * unavailable
                + [{"status": "skipped", "weight_s": 0.0}] * skipped)
        return coverage.summarize("t", rows, total=total, source="cache",
                                  budget_exhausted=bool(skipped))

    def test_below_the_plan_s_bar_is_named(self):
        v = coverage.verdict(self.summary(80, 20))
        self.assertEqual(v["verdict"], "below_bar")
        # count 0.80 < 0.90 fails; weight 0.80 == 0.80 does not
        self.assertEqual(v["fails"], ["count"])

    def test_at_the_bar_passes(self):
        self.assertEqual(coverage.verdict(self.summary(95, 5))["verdict"], "at_or_above_bar")

    def test_a_truncated_tier_is_provisional(self):
        self.assertTrue(coverage.verdict(self.summary(8, 2, skipped=90))["provisional"])

    def test_no_measurement_is_not_a_pass(self):
        v = coverage.verdict(self.summary(0, 0, unavailable=10))
        self.assertEqual(v["verdict"], "no_measurement")


class PlanTest(unittest.TestCase):
    def test_the_committed_plan_names_three_tiers_and_the_bars(self):
        data = coverage.plan(ROOT)
        self.assertEqual([t["name"] for t in data["_tiers"]], ["top-100", "top-1k", "top-10k"])
        self.assertAlmostEqual(data["bars"]["count"], 0.9)
        self.assertAlmostEqual(data["bars"]["weight"], 0.8)

    def test_the_committed_ranks_are_ordered_and_deep_enough(self):
        rows = coverage.ranks(ROOT)
        self.assertGreaterEqual(len(rows), 10000)
        self.assertEqual(rows[0]["rank"], 1)
        self.assertEqual([r["rank"] for r in rows[:3]], [1, 2, 3])
        self.assertGreaterEqual(rows[0]["downloads"], rows[99]["downloads"])


if __name__ == "__main__":
    unittest.main()


class UnitWeightTest(unittest.TestCase):
    """The build-time weight is cargo's own number, so the parser is pinned to its shape."""

    def setUp(self):
        import tempfile
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(lambda: __import__("shutil").rmtree(self.tmp, ignore_errors=True))
        sys.path.insert(0, os.path.join(ROOT, "scripts"))
        import importlib.util
        spec = importlib.util.spec_from_file_location(
            "coverage_cli", os.path.join(ROOT, "scripts", "coverage.py"))
        self.cli = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.cli)

    def write_report(self, units):
        import time
        directory = os.path.join(self.tmp, "cargo-timings")
        os.makedirs(directory, exist_ok=True)
        path = os.path.join(directory, "cargo-timing-20260101T000000Z-abc.html")
        with open(path, "w") as f:
            f.write("<html><script>\nconst UNIT_DATA = " + json.dumps(units) + ";\n</script></html>")
        os.utime(path, (time.time(), time.time()))
        return self.tmp

    def test_the_crate_s_own_units_are_summed_and_its_build_script_is_not(self):
        target = self.write_report([
            {"name": "serde", "mode": "todo", "target": " (check)", "duration": 1.25,
             "version": "1.0.0"},
            {"name": "serde", "mode": "todo", "target": " build-script", "duration": 9.0,
             "version": "1.0.0"},
            {"name": "serde", "mode": "run-custom-build", "target": " build-script (run)",
             "duration": 9.0, "version": "1.0.0"},
            {"name": "serde_derive", "mode": "todo", "target": " (check)", "duration": 9.0,
             "version": "1.0.0"},
        ])
        out = self.cli.unit_weights(target, "serde")
        self.assertEqual(out["unit_s"], 1.25)
        self.assertEqual(out["version"], "1.0.0")

    def test_no_report_for_the_crate_is_not_a_zero_weight(self):
        target = self.write_report([{"name": "other", "mode": "todo",
                                     "target": " (check)", "duration": 1.0}])
        self.assertEqual(self.cli.unit_weights(target, "serde"), {})
