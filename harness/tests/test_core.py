"""Self-checks the harness can rerun: python3 -m unittest discover -s harness/tests.

Nothing here needs rustc, cargo, or a profiling tool: a missing tool is itself a
case the harness must report, so the tests use /bin/true and small stubs.
"""

import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)

from harness.core import artifacts as art         # noqa: E402
from harness.core import exec as ex               # noqa: E402
from harness.core import plan as plan_mod         # noqa: E402
from harness.core import probes, runner, stats    # noqa: E402
from harness.core import cases as cases_mod       # noqa: E402
from harness.core.store import Store              # noqa: E402


def run_plan(plan_data: dict, tmp: str, root: str = ROOT):
    """Execute a plan in tmp; returns (result, meta, rows)."""
    st = Store(os.path.join(tmp, "runs"))
    p = plan_mod.Plan(plan_data, root, "test").build()
    result = runner.execute(p, st, budget_s=60)
    meta = json.load(open(os.path.join(result.run.path, "run.json")))
    rows = result.run.samples
    return result, meta, rows


def stub(path: str, body: str) -> str:
    """Write an executable shell stub and return its path."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write("#!/bin/sh\n" + body)
    os.chmod(path, os.stat(path).st_mode | stat.S_IEXEC)
    return path


class StatsTest(unittest.TestCase):
    def test_describe_center_and_spread(self):
        d = stats.describe([10, 11, 12, 13, 100])
        self.assertEqual(d["n"], 5)
        self.assertEqual(d["median"], 12)
        self.assertEqual(d["min"], 10)
        self.assertEqual(d["max"], 100)
        self.assertGreater(d["cv"], 1)

    def test_quantile_interpolates(self):
        self.assertEqual(stats.quantile([1, 2, 3, 4, 5], 0.5), 3)
        self.assertEqual(stats.quantile([1, 2], 0.5), 1.5)
        self.assertIsNone(stats.quantile([], 0.5))

    def test_identical_samples_show_no_difference(self):
        c = stats.compare([5.0, 6.0, 5.5, 6.5, 5.2], [5.0, 6.0, 5.5, 6.5, 5.2], seed=1)
        self.assertEqual(c["verdict"], "no_measurable_difference")
        self.assertFalse(c["excludes_zero"])

    def test_clear_shift_is_detected(self):
        c = stats.compare([100, 101, 102, 99, 100], [200, 201, 202, 199, 200], seed=1)
        self.assertEqual(c["verdict"], "slower")
        self.assertTrue(c["excludes_zero"])
        self.assertGreater(c["delta_pct"], 90)

    def test_pairing_uses_equal_length(self):
        c = stats.compare([1, 2, 3, 4], [2, 3, 4, 5])
        self.assertTrue(c["paired"])
        c2 = stats.compare([1, 2, 3], [2, 3, 4, 5])
        self.assertFalse(c2["paired"])

    def test_outlier_detection(self):
        idx = stats.detect_outliers([10, 10.1, 9.9, 10.2, 60])
        self.assertIn(4, idx)

    def test_bootstrap_is_deterministic(self):
        a = stats.bootstrap_median_ci([1, 2, 3, 4, 5, 6], seed=7)
        b = stats.bootstrap_median_ci([1, 2, 3, 4, 5, 6], seed=7)
        self.assertEqual(a, b)
        self.assertLessEqual(a["lo"], a["hi"])

    def test_mde_shrinks_with_n(self):
        self.assertGreater(stats.mde(10, 5), stats.mde(10, 50))


class PeaksTest(unittest.TestCase):
    """Two peaks, two meanings: per-process maxrss and sampled tree PSS."""

    def test_tree_pss_is_shared_page_weighted(self):
        pid = os.getpid()
        rss, pss = ex.tree_rss_kb(pid), ex.tree_pss_kb(pid)
        self.assertGreater(pss, 0)
        # Shared pages are split under PSS but counted whole under RSS.
        self.assertLessEqual(pss, rss * 1.01)

    def test_run_records_both_peaks_under_distinct_keys(self):
        # Long enough for the 20 ms sampler to see the process alive.
        rec = ex.run(["/bin/sh", "-c", "sleep 0.2"], monitor_tree=True)
        self.assertEqual(rec["exit"], 0)
        self.assertGreater(rec["maxrss_kb"], 0)
        self.assertGreater(rec["tree_rss_kb"], 0)
        self.assertGreater(rec["tree_pss_kb"], 0)

    def test_summary_names_the_peaks(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        result, meta, rows = run_plan({"name": "p", "defaults": {"reps": 2}, "cases": [
            {"group": "g", "variant": "sleep", "run": ["/bin/sh", "-c", "sleep 0.02"]}]}, tmp)
        self.assertEqual(result.status, "completed")
        self.assertEqual(set(meta["peaks"]), {"maxrss_kb", "tree_rss_kb", "tree_pss_kb"})
        entry = result.summary["g"]["sleep"]
        self.assertGreater(entry["tree_pss_mb"]["median"], 0)
        self.assertGreater(entry["rss_mb"]["median"], 0)


class ArtifactsTest(unittest.TestCase):
    def test_globs_resolve_under_the_output_dir(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        with open(os.path.join(tmp, "a.rmeta"), "wb") as f:
            f.write(b"x" * 10)
        with open(os.path.join(tmp, "b.meta"), "wb") as f:
            f.write(b"y" * 5)
        got = art.glob_sizes(tmp, ["*.rmeta", "*.rlib"])
        self.assertEqual(got["*.rmeta"], {"bytes": 10, "files": 1})
        self.assertEqual(got["*.rlib"], {"bytes": 0, "files": 0})

    def test_incremental_finds_the_nested_dep_graph(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        session = os.path.join(tmp, "cache", "hello-abc", "s-1")
        os.makedirs(session)
        with open(os.path.join(session, "dep-graph.bin"), "wb") as f:
            f.write(b"d" * 40)
        with open(os.path.join(session, "query-cache.bin"), "wb") as f:
            f.write(b"q" * 2)
        got = art.incremental_stats(os.path.join(tmp, "cache"))
        self.assertEqual(got["dep_graph_bytes"], 40)
        self.assertEqual(got["bytes"], 42)

    def test_sizes_and_incremental_land_in_the_row_and_summary(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        out = os.path.join(tmp, "out")
        rustc = stub(os.path.join(tmp, "bin", "rustc"), f"""
for a in "$@"; do
  case "$a" in incremental=*) d=${{a#incremental=}} ;; esac
done
mkdir -p "{out}" "$d"
printf 'artifact' > "{out}/thing.rmeta"
printf 'dep' > "$d/dep-graph.bin"
exit 0
""")
        result, meta, rows = run_plan({"name": "p", "defaults": {"reps": 2}, "cases": [{
            "group": "g", "variant": "inc",
            "run": ["rustc", "--crate-name", "x", "/dev/null", "-C", "opt-level=3"],
            "env": {"PATH": os.path.dirname(rustc) + ":" + os.environ.get("PATH", "")},
            "out_dir": out, "sizes": ["*.rmeta", "*.rlib"],
            "incremental": os.path.join(tmp, "inc")}]}, tmp)
        self.assertEqual(result.status, "completed")
        row = rows[0]
        self.assertEqual(row["sizes"]["*.rmeta"], {"bytes": 8, "files": 1})
        self.assertEqual(row["incr_dep_graph_bytes"], 3)
        self.assertEqual(row["incr_bytes"], 3)
        self.assertEqual(row["env"], {"opt-level": "3"})
        entry = result.summary["g"]["inc"]
        self.assertEqual(entry["sizes"]["*.rmeta"]["bytes"]["median"], 8)
        self.assertEqual(entry["incremental"]["dep_graph_bytes"]["median"], 3)
        self.assertEqual(entry["incremental"]["cache_bytes"]["median"], 3)

    def test_incremental_needs_a_rustc_command(self):
        case = cases_mod.Case({"group": "g", "variant": "v", "run": ["/bin/true"],
                               "incremental": "/tmp/x", "kind": "cmd"}, 0)
        self.assertTrue(any("incremental" in p for p in case.validate()))


class ToolchainTest(unittest.TestCase):
    def test_plans_default_to_stable_with_bootstrap(self):
        plan = plan_mod.Plan({"name": "p", "cases": [
            {"group": "g", "variant": "v", "run": ["rustc", "--version"]}]}, ROOT, "test")
        self.assertEqual(plan.toolchain, "stable")
        self.assertEqual(plan.to_json()["toolchain"], "stable")

    def test_nightly_is_selectable_and_rewrites_rust_programs(self):
        plan = plan_mod.Plan({"name": "p", "toolchain": "nightly", "cases": [
            {"group": "g", "variant": "v", "run": ["rustc", "--version"]},
            {"group": "g", "variant": "s", "run": ["bash", "-c", "exit 0"]}]},
            ROOT, "test").build()
        self.assertEqual(plan.cases[0].run_cmd, ["rustc", "+nightly", "--version"])
        self.assertEqual(plan.cases[1].run_cmd, ["bash", "-c", "exit 0"])

    def test_unknown_toolchain_is_refused(self):
        with self.assertRaises(SystemExit):
            plan_mod.Plan({"name": "p", "toolchain": "beta", "cases": [
                {"group": "g", "variant": "v", "run": ["rustc", "--version"]}]}, ROOT, "test")

    def test_the_plan_channel_beats_an_inherited_override(self):
        policy = {"RUSTUP_TOOLCHAIN": "stable", "RUSTC_BOOTSTRAP": "1"}
        case = cases_mod.Case({"group": "g", "variant": "v", "run": ["rustc", "--version"]}, 0)
        os.environ["RUSTUP_TOOLCHAIN"] = "nightly"
        self.addCleanup(os.environ.pop, "RUSTUP_TOOLCHAIN", None)
        env = runner._env(case, None, policy)
        self.assertEqual(env["RUSTUP_TOOLCHAIN"], "stable")
        self.assertEqual(env["RUSTC_BOOTSTRAP"], "1")

    def test_a_nightly_plan_names_nightly(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        result, meta, _ = run_plan({"name": "p", "toolchain": "nightly", "cases": [
            {"group": "g", "variant": "v", "run": ["/bin/sh", "-c", "exit 0"]}]}, tmp)
        self.assertEqual(meta["toolchain"], "nightly")
        self.assertEqual(meta["toolchain_env"]["RUSTUP_TOOLCHAIN"], "nightly")

    def test_bad_plan_input_is_json_exit_2(self):
        fd, path = tempfile.mkstemp(suffix=".json")
        with os.fdopen(fd, "w") as f:
            json.dump({"name": "p", "toolchain": "beta", "cases": [
                {"group": "g", "variant": "v", "run": ["/bin/true"]}]}, f)
        self.addCleanup(os.unlink, path)
        out = subprocess.run([sys.executable, os.path.join(ROOT, "busty"), "plan", path],
                             capture_output=True, text=True, cwd=ROOT)
        self.assertEqual(out.returncode, 2)
        self.assertIn("error", json.loads(out.stdout))

    def test_bootstrap_reaches_the_child_and_a_case_can_override(self):
        case = cases_mod.Case({"group": "g", "variant": "v", "run": ["rustc", "--version"]}, 0)
        env = runner._env(case, None, {"RUSTC_BOOTSTRAP": "1"})
        self.assertEqual(env["RUSTC_BOOTSTRAP"], "1")
        case.env = {"RUSTC_BOOTSTRAP": "0"}
        self.assertEqual(runner._env(case, None, {"RUSTC_BOOTSTRAP": "1"})["RUSTC_BOOTSTRAP"], "0")

    def test_rows_echo_toolchain_flags(self):
        flags = cases_mod.toolchain_flags(
            ["rustc", "-C", "codegen-units=16", "-Copt-level=3", "-Z", "debuginfo=2",
             "--edition", "2024"])
        self.assertEqual(flags, {"codegen-units": "16", "debuginfo": "2", "opt-level": "3"})
        self.assertEqual(cases_mod.toolchain_flags(["cargo", "build"]), {})


class ProbeTest(unittest.TestCase):
    def test_expect_accepts_substring_and_regex(self):
        self.assertTrue(probes.check_expect("time:", "x time: {}")["ok"])
        self.assertTrue(probes.check_expect(r'"pass":"\w+"', 'time: {"pass":"total"}')["ok"])

    def test_silent_probe_fails_visibly(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        result, meta, rows = run_plan({"name": "p", "cases": [{
            "group": "probe", "variant": "meta_stats", "kind": "probe", "reps": 2,
            "run": ["/bin/true"], "expect_stderr": "metadata-stats"}]}, tmp)
        self.assertEqual(result.status, "completed")
        self.assertEqual(meta["counts"]["failed"], 2)
        self.assertEqual(rows[0]["status"], "expect_failed")
        self.assertIn("did not match", rows[0]["fail"])

    def test_failed_assertion_is_not_a_successful_sample(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        result, meta, _ = run_plan({"name": "p", "cases": [
            {"group": "probe", "variant": "silent", "kind": "probe", "reps": 3,
             "run": ["/bin/true"], "expect_stderr": "metadata-stats"},
            {"group": "probe", "variant": "loud", "kind": "probe", "reps": 3,
             "run": ["/bin/sh", "-c", "echo metadata-stats >&2"],
             "expect_stderr": "metadata-stats"}]}, tmp)
        self.assertEqual(meta["counts"]["failed"], 3)
        silent = result.summary["probe"]["silent"]
        self.assertEqual(silent["n_ok"], 0)
        self.assertTrue(silent["all_failed"])
        self.assertEqual(result.summary["probe"]["loud"]["n_ok"], 3)

    def test_matching_expect_passes(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        result, meta, _ = run_plan({"name": "p", "cases": [{
            "group": "probe", "variant": "loud", "kind": "probe", "reps": 1,
            "run": ["/bin/sh", "-c", "echo metadata-stats >&2"],
            "expect_stderr": "metadata-stats"}]}, tmp)
        self.assertEqual(meta["counts"]["failed"], 0)
        self.assertEqual(result.summary["probe"]["loud"]["n_ok"], 1)

    def test_meta_stats_parses_the_section_table(self):
        table = probes.parse_meta_stats("\n".join([
            "meta-stats ================================================================",
            "meta-stats METADATA STATS: serde_json",
            "meta-stats Section                      Size",
            "meta-stats ----------------------------------------------------------------",
            "meta-stats tables                    427_059 (30.0%)",
            "meta-stats mir                       426_961 (30.0%)",
            "meta-stats def-ids                   336_547 (23.7%)",
            "meta-stats ----------------------------------------------------------------",
            "meta-stats Total                   1_422_713 (of which 41.6% are zero bytes)",
            "meta-stats ================================================================",
        ]))
        self.assertEqual(table["sections"]["tables"], 427059)
        self.assertEqual(table["total_bytes"], 1422713)
        self.assertEqual(table["mir_bytes"], 426961)
        self.assertEqual(table["index_bytes"], 1422713 - 426961)
        self.assertEqual(table["section_count"], 3)
        self.assertEqual(table["mir_share_pct"], 30.0)

    def test_meta_stats_with_no_table_is_empty_not_zero(self):
        table = probes.parse_meta_stats("warning: something else entirely\n")
        self.assertEqual(table["sections"], {})
        self.assertEqual(table["section_count"], 0)
        self.assertIsNone(table["mir_share_pct"])

    def test_meta_stats_case_fails_when_the_table_is_missing(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        result, meta, rows = run_plan({"name": "p", "cases": [{
            "group": "hello", "variant": "meta_stats", "kind": "probe", "reps": 1,
            "run": ["/bin/true"]}]}, tmp)
        self.assertEqual(meta["counts"]["failed"], 1)
        self.assertEqual(rows[0]["status"], "probe_failed")
        self.assertIn("no section table", rows[0]["fail"])

    def test_meta_stats_case_records_sections_and_rmeta_bytes(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        table = os.path.join(tmp, "pages.txt")
        rmeta = os.path.join(tmp, "out.rmeta")
        script = (f"printf 'meta-stats Section  Size\\n"
                  f"meta-stats tables                    100 (50.0%%)\\n"
                  f"meta-stats mir                        100 (50.0%%)\\n"
                  f"meta-stats Total                      200\\n' >&2; "
                  f"head -c 200 /dev/zero > {rmeta}")
        result, meta, rows = run_plan({"name": "p", "cases": [{
            "group": "hello", "variant": "meta_stats", "kind": "probe", "reps": 1,
            "run": ["/bin/sh", "-c", script],
            "binaries": [rmeta]}]}, tmp)
        self.assertEqual(meta["counts"]["failed"], 0, rows[0])
        recorded = json.load(open(os.path.join(result.run.path, "numbers.json")))
        got = recorded["probes"]["meta_stats"]["hello/meta_stats"]
        self.assertEqual(got["total_bytes"], 200)
        self.assertEqual(got["mir_bytes"], 100)
        self.assertEqual(got["index_bytes"], 100)
        self.assertEqual(got["rmeta_bytes"], 200)

    def test_self_profile_without_summarize_fails_the_case(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        profile = os.path.join(tmp, "prof")
        result, meta, rows = run_plan({"name": "p", "cases": [{
            "group": "probe", "variant": "self_profile", "kind": "probe", "reps": 1,
            "run": ["/bin/true", f"-Zself-profile={profile}"],
            "summarize": [os.path.join(tmp, "no-such-summarize")]}]}, tmp)
        self.assertEqual(result.status, "completed")
        self.assertEqual(meta["counts"]["failed"], 1)
        self.assertEqual(rows[0]["status"], "probe_failed")
        self.assertIn("not found", rows[0]["fail"])
        numbers = json.load(open(os.path.join(result.run.path, "numbers.json")))
        self.assertIn("error", numbers["probes"]["self_profile"])

    def test_self_profile_records_a_ranked_table(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        summarize = stub(os.path.join(tmp, "bin", "summarize"), """
echo '+------------------------+-----------+-----------------+------------+'
echo '| Item                   | Self time | % of total time | Item count |'
echo '+------------------------+-----------+-----------------+------------+'
echo '| typeck_tables_of       | 542.23ms  | 4.976           | 17470      |'
echo '| LLVM_emit_obj          | 4.51s     | 41.432          | 141        |'
echo '+------------------------+-----------+-----------------+------------+'
""")
        profile = os.path.join(tmp, "prof")
        os.makedirs(profile)
        rustc = stub(os.path.join(tmp, "bin", "rustc"), f"""
printf 'x' > "{profile}/rustc_mid-$$.mm_profdata"
exit 0
""")
        result, meta, _ = run_plan({"name": "p", "cases": [{
            "group": "probe", "variant": "self_profile", "kind": "probe", "reps": 1,
            "run": ["rustc", f"-Zself-profile={profile}"],
            "env": {"PATH": os.path.dirname(rustc) + ":" + os.environ.get("PATH", "")},
            "summarize": [summarize]}]}, tmp)
        self.assertEqual(meta["counts"]["failed"], 0)
        numbers = json.load(open(os.path.join(result.run.path, "numbers.json")))
        sp = numbers["probes"]["self_profile"]
        self.assertEqual(sp["count"], 2)
        self.assertEqual(sp["queries"][0]["query"], "LLVM_emit_obj")
        self.assertEqual(sp["queries"][0]["rank"], 1)
        self.assertAlmostEqual(sp["queries"][0]["self_s"], 4.51, places=3)
        self.assertTrue(os.path.exists(sp["output"]))
        report = open(os.path.join(result.run.path, "report.md")).read()
        # The reproduce line names the profile that was summarized, not its dir.
        self.assertIn(f"summarize summarize {sp['input']}", report)
        self.assertIn(f"({sp['input_kind']})", report)

    def test_self_profile_resolves_the_dir_against_the_case_cwd(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        work = os.path.join(tmp, "bench", "mid")
        profile = os.path.join(work, "profiles")
        os.makedirs(profile)
        summarize = stub(os.path.join(tmp, "bin", "summarize"), """
echo '| Item | Self time | % of total time | Item count |'
echo '| typeck | 1.00s | 10.0 | 1 |'
""")
        rustc = stub(os.path.join(tmp, "bin", "rustc"), f"""
printf 'x' > "{profile}/rustc_mid-$$.mm_profdata"
exit 0
""")
        result, meta, _ = run_plan({"name": "p", "cases": [{
            "group": "probe", "variant": "self_profile", "kind": "probe", "reps": 1,
            "cwd": os.path.join("bench", "mid"),
            "run": ["rustc", "-Zself-profile=profiles"],
            "env": {"PATH": os.path.dirname(rustc) + ":" + os.environ.get("PATH", "")},
            "summarize": [summarize]}]}, tmp, root=tmp)
        self.assertEqual(meta["counts"]["failed"], 0)
        numbers = json.load(open(os.path.join(result.run.path, "numbers.json")))
        sp = numbers["probes"]["self_profile"]
        self.assertEqual(sp["dir"], profile)
        # measureme takes the .mm_profdata file, not the directory around it.
        self.assertEqual(os.path.dirname(sp["input"]), profile)
        self.assertTrue(os.path.basename(sp["input"]).startswith("rustc_mid-"))
        self.assertEqual(sp["input_kind"], "file")

    def test_stale_profiles_are_not_the_input(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        profile = os.path.join(tmp, "prof")
        os.makedirs(profile)
        # A profile from an earlier run: the directory is never cleared, so the
        # input must be the file this rep wrote, never the old one.
        stale = os.path.join(profile, "rustc_mid-1111.mm_profdata")
        open(stale, "wb").close()
        os.utime(stale, (1_600_000_000, 1_600_000_000))
        summarize = stub(os.path.join(tmp, "bin", "summarize"), """
echo '| Item | Self time | % of total time | Item count |'
echo '| typeck | 1.00s | 10.0 | 1 |'
""")
        rustc = stub(os.path.join(tmp, "bin", "rustc"), f"""
printf 'x' > "{profile}/rustc_mid-$$.mm_profdata"
exit 0
""")
        result, meta, _ = run_plan({"name": "p", "cases": [{
            "group": "probe", "variant": "self_profile", "kind": "probe", "reps": 2,
            "run": ["rustc", f"-Zself-profile={profile}"],
            "env": {"PATH": os.path.dirname(rustc) + ":" + os.environ.get("PATH", "")},
            "summarize": [summarize]}]}, tmp)
        self.assertEqual(meta["counts"]["failed"], 0)
        numbers = json.load(open(os.path.join(result.run.path, "numbers.json")))
        sp = numbers["probes"]["self_profile"]
        self.assertEqual(sp["input_kind"], "file")
        self.assertNotEqual(sp["input"], stale)
        self.assertEqual(sp["profiles"], 1)

    def test_self_profile_reads_the_old_layout_by_prefix(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        profile = os.path.join(tmp, "prof")
        os.makedirs(profile)
        summarize = stub(os.path.join(tmp, "bin", "summarize"), """
echo '| Item | Self time | % of total time | Item count |'
echo '| typeck | 1.00s | 10.0 | 1 |'
""")
        rustc = stub(os.path.join(tmp, "bin", "rustc"), f"""
p="{profile}/rustc_mid-$$"
printf 'x' > "$p.events"
printf 'x' > "$p.string_data"
printf 'x' > "$p.string_index"
exit 0
""")
        result, meta, _ = run_plan({"name": "p", "cases": [{
            "group": "probe", "variant": "self_profile", "kind": "probe", "reps": 1,
            "run": ["rustc", f"-Zself-profile={profile}"],
            "env": {"PATH": os.path.dirname(rustc) + ":" + os.environ.get("PATH", "")},
            "summarize": [summarize]}]}, tmp)
        self.assertEqual(meta["counts"]["failed"], 0)
        numbers = json.load(open(os.path.join(result.run.path, "numbers.json")))
        sp = numbers["probes"]["self_profile"]
        # The old three-file layout is read by its <crate>-<pid> prefix.
        self.assertEqual(os.path.dirname(sp["input"]), profile)
        self.assertFalse(sp["input"].endswith(".events"))
        self.assertEqual(sp["input_kind"], "prefix")
        self.assertEqual(sp["profiles"], 1)

    def test_self_profile_that_writes_nothing_fails_visibly(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        profile = os.path.join(tmp, "prof")
        os.makedirs(profile)
        summarize = stub(os.path.join(tmp, "bin", "summarize"), """
echo '| Item | Self time | % of total time | Item count |'
echo '| typeck | 1.00s | 10.0 | 1 |'
""")
        result, meta, rows = run_plan({"name": "p", "cases": [{
            "group": "probe", "variant": "self_profile", "kind": "probe", "reps": 1,
            "run": ["/bin/true", f"-Zself-profile={profile}"],
            "summarize": [summarize]}]}, tmp)
        self.assertEqual(result.status, "completed")
        self.assertEqual(meta["counts"]["failed"], 1)
        self.assertEqual(rows[0]["status"], "probe_failed")
        self.assertIn("no .mm_profdata", rows[0]["fail"])

    def test_self_profile_needs_a_profile_dir(self):
        case = cases_mod.Case({"group": "g", "variant": "self_profile",
                               "kind": "probe", "run": ["rustc", "--version"]}, 0)
        self.assertTrue(any("self-profile" in p for p in case.validate()))

    def test_parse_summarize_ranks_by_self_time(self):
        table = """| Item | Self time | % of total time | Item count |
|---|---|---|---|
| a | 1.00s | 10.0 | 3 |
| b | 2.50s | 25.0 | 4 |"""
        rows = probes.parse_summarize(table)
        self.assertEqual([r["query"] for r in rows], ["b", "a"])
        self.assertEqual(rows[0]["count"], 4)
        self.assertEqual(probes.parse_summarize("nothing here"), [])


class PlanTest(unittest.TestCase):
    def write(self, data):
        fd, path = tempfile.mkstemp(suffix=".json")
        with os.fdopen(fd, "w") as f:
            json.dump(data, f)
        self.addCleanup(os.unlink, path)
        return path

    def test_variables_expand_and_substitute(self):
        path = self.write({"name": "p", "variables": {"OPT": ["0", "3"]},
                           "cases": [{"group": "g", "variant": "o$OPT",
                                      "run": ["echo", "$OPT"]}]})
        p = plan_mod.load(path, ROOT)
        self.assertEqual([c.variant for c in p.cases], ["o0", "o3"])
        self.assertEqual(p.cases[1].run_cmd, ["echo", "3"])

    def test_duplicate_ids_rejected(self):
        path = self.write({"name": "p", "cases": [
            {"group": "g", "variant": "v", "run": ["echo", "1"]},
            {"group": "g", "variant": "v", "run": ["echo", "2"]}]})
        with self.assertRaises(SystemExit):
            plan_mod.load(path, ROOT)

    def test_interleaved_order_round_robins(self):
        path = self.write({"name": "p", "defaults": {"reps": 2}, "cases": [
            {"group": "g", "variant": "a", "run": ["echo", "a"]},
            {"group": "g", "variant": "b", "run": ["echo", "b"]}]})
        p = plan_mod.load(path, ROOT)
        self.assertEqual([c.variant for c, _ in p.schedule()], ["a", "b", "a", "b"])

    def test_failed_case_still_runs_the_plan(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        result, meta, _ = run_plan({"name": "p", "defaults": {"reps": 2}, "cases": [
            {"group": "g", "variant": "ok", "run": ["/bin/true"]},
            {"group": "g", "variant": "bad", "run": ["/bin/false"]}]}, tmp)
        self.assertEqual(meta["status"], "completed")
        self.assertEqual(meta["counts"]["failed"], 2)
        self.assertEqual(meta["counts"]["measured"], 4)
        self.assertTrue(os.path.exists(os.path.join(result.run.path, "report.md")))
        self.assertTrue(os.path.exists(os.path.join(result.run.path, "summary.json")))

    def test_costs_plan_is_bounded_and_covers_the_new_fields(self):
        p = plan_mod.load("costs", ROOT)
        self.assertEqual({c.group for c in p.cases}, {"hello", "mid", "probe"})
        hello = [c for c in p.cases if c.group == "hello"]
        mid = [c for c in p.cases if c.group == "mid"]
        self.assertTrue(all(c.reps == 7 and c.warmup == 1 for c in hello))
        self.assertTrue(all(c.reps == 3 and c.warmup == 1 for c in mid))
        self.assertTrue(any(c.incremental for c in hello))
        self.assertTrue(all(c.sizes for c in p.cases))
        self.assertLess(p.estimate_s(), 1800)


class StoreTest(unittest.TestCase):
    def test_latest_resolves_to_newest_run(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        st = Store(os.path.join(tmp, "runs"))
        run = st.new_run("x")
        run.meta = {"status": "completed"}
        run.finish()
        self.assertEqual(st.resolve("latest"), run.path)
        self.assertEqual(st.load("latest").name, run.name)
        self.assertTrue(os.path.basename(st.baselines) == "baselines")


if __name__ == "__main__":
    unittest.main()
