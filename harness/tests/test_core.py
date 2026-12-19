"""Self-checks the harness can rerun: python3 -m unittest discover -s harness/tests.

Nothing here needs rustc, cargo, or a profiling tool: a missing tool is itself a
case the harness must report, so the tests use /bin/true and small stubs.
"""

import contextlib
import importlib.util
import io
import json
import os
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import time
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)

from harness.core import artifacts as art         # noqa: E402
from harness.core import exec as ex               # noqa: E402
from harness.core import fixture                  # noqa: E402
from harness.core import gate                     # noqa: E402
from harness.core import host                     # noqa: E402
from harness.core import plan as plan_mod         # noqa: E402
from harness.core import probes, runner, stats    # noqa: E402
from harness.core import util                     # noqa: E402
from harness.core import cases as cases_mod       # noqa: E402
from harness.core import pool                     # noqa: E402
from harness.core import sampler as smp           # noqa: E402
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


class ToolPathTest(unittest.TestCase):
    """Which `rustc` a child process resolves when several toolchains exist.

    The shim directory is what a shell resolves, so it must come first; the
    toolchain directories behind it must be newest-first, because sorting their
    paths lexicographically put 1.56.0 ahead of 1.96.1 and `busty doctor`
    reported rustc 1.56.0 on a box whose default is 1.96.1.
    """

    def test_toolchain_bins_are_newest_first(self):
        root = tempfile.mkdtemp(prefix="busty-toolchains-")
        self.addCleanup(shutil.rmtree, root, True)
        for name in ("1.56.0", "1.96.1", "1.100.0", "nightly"):
            os.makedirs(os.path.join(root, f"{name}-x86_64-unknown-linux-gnu", "bin"))
        names = [os.path.basename(os.path.dirname(path))
                 for path in util.toolchain_bins(root)]
        self.assertEqual(names[0], "nightly-x86_64-unknown-linux-gnu",
                         "a channel outranks every release")
        self.assertEqual([n.split("-")[0] for n in names],
                         ["nightly", "1.100.0", "1.96.1", "1.56.0"])

    def test_the_shim_directory_is_resolved_before_any_toolchain(self):
        shims = os.path.expanduser("~/.cargo/bin")
        if not os.path.isdir(shims):
            self.skipTest("no rustup shim directory on this host")
        saved = os.environ.get("PATH", "")
        self.addCleanup(lambda: os.environ.__setitem__("PATH", saved))
        util.ensure_tool_path()
        first = os.environ["PATH"].split(os.pathsep)[0]
        self.assertEqual(first, shims,
                         "a shell resolves the shim; so must a child process")

    def test_versions_sort_by_number_not_by_text(self):
        self.assertLess(util.toolchain_rank("/t/1.96.1-x/bin"),
                        util.toolchain_rank("/t/1.56.0-x/bin"), "newest sorts first")
        self.assertLess(util.toolchain_rank("/t/1.10.0-x/bin"),
                        util.toolchain_rank("/t/1.9.0-x/bin"),
                        "1.10 is newer than 1.9 and the strings say otherwise")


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


# A sampler fixture must outlive the polling *budget* the host gives the sampler, not
# the cadence the sampler asks for. The cadence is 10 ms, so a 250 ms child is 25 polls
# on an idle box and as few as one -- or none -- on a four-core CI runner that has three
# conformance shards and a compiler lane beside it: every poll walks the tree and reads
# each member's `smaps_rollup`, and under memory and CPU pressure one walk can cost
# longer than the fixture lives. A child that lives seconds is still exactly a test of
# "the sampler names the child the tree held"; a child that outlives no walk tests the
# host's scheduler and calls the result a sampler defect. Measured with a reader slowed
# to 150 ms per member (the CI shape, without needing CI): 0 of 5 runs of the 250 ms
# fixture named anything, 5 of 5 runs of this one named both children.
TREE_WINDOW_S = 1.5
# Polls that saw the tree alive, below which a missing name is not evidence that the
# sampler could not see the child: it is evidence that it was not given a schedule.
TREE_MIN_POLLS = 8


def sampled_tree(case, argv_for, window_s: float = TREE_WINDOW_S, tries: int = 3) -> tuple:
    """A monitored run of a fixture the sampler was given a fair chance to see.

    Retried -- the measurement, never the assertion -- only while the polls are too
    few, doubling the fixture's lifetime each time, so a host taking the polling budget
    away still ends up with a window the sampler can be judged in. Returns
    `(rec, window_s, polls)` for the attempt with the most polls; the caller asserts
    the names, so a retry can never turn a real omission into a green.
    """
    best = None
    for _ in range(tries):
        rec = ex.run(argv_for(window_s), monitor_tree=True)
        case.assertEqual(rec["exit"], 0)
        polls = rec.get("tree_samples") or 0
        if best is None or polls > best[2]:
            best = (rec, window_s, polls)
        if polls >= TREE_MIN_POLLS:
            return best
        window_s *= 2
    return best


def assert_fair_window(case, polls: int, window_s: float) -> None:
    """Refuse by name when the box starved the sampler, keep the assertion when it did not."""
    if polls < TREE_MIN_POLLS:
        why = host.empty_reading(f"the sampler took {polls} polls of a {window_s} s tree")
        if why:
            case.skipTest(why)
    case.assertGreaterEqual(polls, TREE_MIN_POLLS,
                            "a quiet host has no excuse for a sampler given "
                            f"{polls} polls of a {window_s} s tree")


class PeaksTest(unittest.TestCase):
    """Two peaks, two meanings: per-process maxrss and sampled tree PSS."""

    @unittest.skipUnless(os.path.exists(f"/proc/self/task/{os.getpid()}/children"),
                         "needs /proc/<pid>/task/<tid>/children")
    def test_tree_walk_counts_a_child_forked_from_a_worker_thread(self):
        """`task/<pid>/children` is per thread.

        A child forked from a worker thread is listed only under that thread's tid,
        so a walk that read only the main thread's file saw the root and nothing
        under it. bustc forks `llc` from a worker thread; the tree peak missed every
        one of them until this walk read every thread's file.
        """
        code = (
            "import subprocess, sys, threading\n"
            "def fork():\n"
            "    child = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(30)'])\n"
            "    print(child.pid, flush=True)\n"
            "    child.wait()\n"
            "t = threading.Thread(target=fork)\n"
            "t.start()\n"
            "t.join()\n")
        root = subprocess.Popen([sys.executable, "-c", code], stdout=subprocess.PIPE, text=True)
        child = None
        try:
            child = int(root.stdout.readline())
            self.assertIn(child, smp.children(root.pid))
            members = smp._tree_walk(root.pid, rss=lambda pid: 1, pss=lambda pid: (0, ""))[0]
            self.assertEqual(members, 2)
        finally:
            if child is not None:
                os.kill(child, signal.SIGKILL)
            root.kill()
            root.wait()
            root.stdout.close()

    def test_tree_pss_is_shared_page_weighted(self):
        pid = os.getpid()
        rss, pss = ex.tree_rss_kb(pid), ex.tree_pss_kb(pid)
        if not pss:
            # A host that refuses `smaps_rollup` reads zero for every Pss, and a busy
            # one can lose the reading too; only the box can say which of the two it
            # was, and on a quiet box neither is an excuse.
            why = host.empty_reading("this process's own tree read no Pss")
            if why:
                self.skipTest(why)
        self.assertGreater(pss, 0)
        # Shared pages are split under PSS but counted whole under RSS.
        self.assertLessEqual(pss, rss * 1.01)

    def test_the_tree_records_which_programs_it_held(self):
        """A whole-tree peak above the process's own is somebody else's kB.

        Whether that somebody is the host's linker or a helper the compiler spawned is
        the difference between a cost no change can move and a cost this tree moved out
        of its own address space, so the sampler keeps the names beside the number.

        The fixture is a **pipeline**, and that is the point of this test rather than a
        detail of it. `sh -c 'sleep 0.25'` is one command, and a shell that can is
        entitled to `exec` it in place: `dash` forks a child for it, `bash` does not.
        This assertion passed for weeks on GitHub's image, whose `/bin/sh` is `dash`,
        and failed 40 of 40 on the self-hosted box, whose `/bin/sh` is `bash` — where
        the tree genuinely held no second process, so the sampler was right and the
        fixture was wrong. A pipeline has two processes on every shell, because the
        shell cannot become either end of it.

        The claim is about *classification*, not about which reading wins a race. The
        sampler names a pid once `execve` has given it an argv of its own
        (`sampler.TreeSampler._name_members`); a process caught inside its exec window --
        no argv yet, or the root's own image and argv -- is left unnamed and retried on
        the next poll. So the fork bash makes for `cat` is never named, and the root's
        own image is not a program the tree held: naming either would charge a rung for
        the `cc` it had not become yet.

        Read on both sides: the harness's fork of the root inherits the harness's pages,
        so the tree's first high-water mark is usually the instant *before* the root's
        exec, after which the sum is smaller. Naming that was tied to a new mark, not to
        the sample, which is why `sleep` could go missing on an idle box while a loaded
        one passed.

        And the fixture is **seconds**, not 250 ms, because the assertion has to be true
        of the property and not of the polling budget. This test failed a required CI
        lane on a busy runner while the run's own exit codes read `harness 2` and the
        conformance lane beside it read `0 failed`: the sampler's cadence is a budget the
        host can take away, and a child that ends before the host lets the sampler read
        the tree is unnamed by *any* correct sampler. See [TREE_WINDOW_S] for the
        measurement. The window is retried wider -- never the assertion -- when the polls
        say the sampler was not given a schedule.
        """
        rec, window_s, polls = sampled_tree(
            self, lambda w: ["/bin/sh", "-c", f"sleep {w} | cat"])
        assert_fair_window(self, polls, window_s)
        self.assertEqual(rec.get("tree_child_names") or [], ["cat", "sleep"],
                         f"both ends of the pipeline are named over {polls} polls of a "
                         f"{window_s} s tree, and neither the shell itself nor a fork "
                         "still holding its image and argv is")

    def test_a_fork_before_its_exec_is_not_named_and_the_program_it_becomes_is(self):
        """The exec window, widened until catching it is a property of the experiment.

        A shell's own fork crosses the fork-to-exec window in a few milliseconds, so
        "the shell was never named" over a short sample is a statement about a race that
        a loaded host moves. A child that forks and then *waits* before `exec` makes the
        same window [TREE_WINDOW_S]/5 wide -- 300 ms -- so the sampler cannot miss it; the
        fork must not be named, and the program it becomes must be there over the
        fixture's whole life, which is what makes both halves of the claim survive a
        starved sampler rather than riding on three polls.

        Asserted as the whole list, not against `basename(sys.executable)`: the
        interpreter on this path is `/usr/bin/python3` whose `/proc/<pid>/exe` resolves
        to `python3.12`, so a test naming one spelling cannot see a phantom named with
        the other.

        A sampler that named on first sight instead of waiting for `execve` would record
        `["python3.12", "sleep"]` here, and one that never named would record `[]`; both
        are red against the whole list.
        """
        code = (
            "import os, sys, time\n"
            "pid = os.fork()\n"
            "if pid == 0:\n"
            "    time.sleep({pre})\n"
            "    os.execvpe('/bin/sleep', ['sleep', '{post}'], os.environ)\n"
            "    os._exit(127)\n"
            "os.waitpid(pid, 0)\n")
        rec, window_s, polls = sampled_tree(
            self, lambda w: [sys.executable, "-c",
                             code.format(pre=round(w / 5, 3), post=w)])
        assert_fair_window(self, polls, window_s)
        self.assertEqual(rec.get("tree_child_names") or [], ["sleep"],
                         f"over {polls} polls of a {window_s} s tree, the tree held one "
                         "child: not the fork, which still carries the parent's image and "
                         "argv, but the `sleep` that fork became")

    def test_a_starved_sampler_still_names_a_child_that_outlives_its_polls(self):
        """The polling budget is the host's to take, and the property must survive it.

        This is the failing CI lane reproduced deterministically instead of waiting for
        a busy runner to hand it back. The sampler's cadence is 10 ms of *its own* clock:
        each poll walks the tree and reads every member's `smaps_rollup`, and on a loaded
        box one walk costs far more than the cadence, so the fixture is sampled twice
        where an idle box samples it thirty times. Here the reader is slowed to 150 ms
        per member, which is that budget taken away without needing a load generator.

        The claim is the one the pipeline test makes, under the condition that broke it:
        a child that outlives the polls it is given is named, because the name comes from
        the same walk the kB does. Against the 250 ms fixture this case is red 5 runs of
        5 -- every poll lands while the children are still being forked -- and against
        this one it is green 5 of 5 at a single poll. Not skipped, not weakened: the
        sampler's starvation is injected, so the only variable left is the fixture.
        """
        proc, sam = subprocess.Popen(["/bin/sh", "-c", f"sleep {TREE_WINDOW_S} | cat"]), None
        try:
            def slow_rss(pid):
                time.sleep(0.15)
                return smp.rss_kb(pid)
            sam = smp.TreeSampler(proc.pid, rss=slow_rss)
            sam.start()
            proc.wait()
        finally:
            proc.kill()
            proc.wait()
            if sam is not None:
                sam.stop.set()
                sam.join()
        if not sam.tree_samples:
            why = host.empty_reading(f"the sampler read no sample of a {TREE_WINDOW_S} s tree")
            if why:
                self.skipTest(why)
        self.assertLessEqual(sam.tree_samples, 5,
                             f"the injected cost did not starve the sampler ({sam.tree_samples} "
                             "polls), so this case proves nothing about a starved one")
        self.assertEqual(sorted(sam.child_names), ["cat", "sleep"],
                         f"both ends of the pipeline are named from {sam.tree_samples} "
                         f"polls of a {TREE_WINDOW_S} s tree, taken 150 ms apart per member")

    def test_run_records_both_peaks_under_distinct_keys(self):
        # Long enough for the 20 ms sampler to see the process alive at the budget a
        # loaded host gives it, not only at the one an idle one does ([TREE_WINDOW_S]).
        rec, window_s, polls = sampled_tree(self, lambda w: ["/bin/sh", "-c", f"sleep {w}"])
        assert_fair_window(self, polls, window_s)
        if not rec["pss_samples"]:
            why = host.empty_reading(
                f"the tree sampler read no Pss over {polls} polls of a {window_s} s child")
            if why:
                self.skipTest(why)
        self.assertGreater(rec["maxrss_kb"], 0)
        self.assertGreater(rec["tree_rss_kb"], 0)
        self.assertGreater(rec["tree_pss_kb"], 0)
        self.assertGreater(rec["pss_samples"], 0)

    def test_the_process_peak_is_the_child_and_not_the_harness(self):
        """The reading that decided a whole report, pinned.

        `wait4`'s `ru_maxrss` is initialised at `fork` to the *caller's* resident
        set and `exec` does not reset it, so a small child spawned from a large
        parent reports the parent: `/bin/true` from a 214 MB harness reads
        210,492 kB. A 3 MB child spawned from a 40 MB parent is the same
        experiment at a size a test can pay for: the child's own peak must read
        as the child, `maxrss_kb` must carry the parent, and the row must say how
        big that parent was.
        """
        ballast = bytearray(40 * 1024 * 1024)
        for offset in range(0, len(ballast), 4096):
            ballast[offset] = 1
        # A third of a second, not a twentieth: the sampler polls every 2 ms, so
        # 50 ms is 25 chances and a loaded runner can lose most of them -- the same
        # race that failed `test_a_live_stub_is_flagged...` on a busy box. The claim
        # is about which process the peak belongs to, not about how fast this host
        # schedules a child, so the child is given long enough that "must be
        # sampled" is a property of the experiment.
        rec = ex.run(["/bin/sh", "-c", "sleep 0.3"])
        self.assertEqual(rec["exit"], 0)
        hwm, maxrss = rec["process_hwm_kb"], rec["maxrss_kb"]
        if hwm is None or rec["hwm_samples"] <= 3:
            # A box that never scheduled this process while the child lived is the
            # candidate for a reading of nothing, and three polls of the 150 a 300 ms
            # child allows is not a measurement either.
            why = host.empty_reading(f"the child's VmHWM was read {rec['hwm_samples']} time(s) of the "
                               "150 a 300 ms child allows at the 2 ms cadence")
            if why:
                self.skipTest(why)
        self.assertIsNotNone(hwm, "the child was alive for hundreds of ms; it must be sampled")
        self.assertGreater(rec["hwm_samples"], 3)
        # The parent-inclusive figure carries this process's own size, which the
        # ballast has just made large; the child's own peak does not.
        self.assertGreater(rec["maxrss_includes_parent_kb"], 40 * 1024)
        self.assertGreater(maxrss, 30 * 1024)
        self.assertLess(hwm, 10 * 1024)
        self.assertLess(hwm, maxrss - 20 * 1024)
        del ballast

    def test_a_one_to_three_ms_process_is_measured_or_unmeasured_never_zero(self):
        # /bin/true lives 1-3 ms, inside what used to be one 20 ms poll interval.
        # The eager sampler usually catches it; when it does not, the row carries
        # null and a reason instead of a zero the gate would read as a failure.
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        result, meta, rows = run_plan({"name": "p", "defaults": {"reps": 5}, "cases": [
            {"group": "short", "variant": "true", "run": ["/bin/true"]}]}, tmp)
        self.assertEqual(result.status, "completed")
        self.assertEqual(meta["counts"]["failed"], 0)
        self.assertEqual(len(rows), 5)
        for row in rows:
            self.assertIn("pss_samples", row)
            self.assertTrue(row["pss_supported"])
            self.assertIn("tree_samples", row)
            if row["pss_samples"] == 0:
                self.assertIsNone(row["tree_pss_kb"])
                self.assertIn("poll interval", row["tree_pss_unmeasured"])
            else:
                self.assertGreater(row["tree_pss_kb"], 0)
        got = gate.check(rows, expected=["short/true"])
        self.assertTrue(got["ok"], got["failed"])

    def test_a_twenty_to_fifty_ms_process_records_pss_samples(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        result, meta, rows = run_plan({"name": "p", "defaults": {"reps": 3}, "cases": [
            {"group": "short", "variant": "sleep", "run": ["/bin/sh", "-c", "sleep 0.05"]}]}, tmp)
        self.assertEqual(meta["counts"]["failed"], 0)
        if not all(row["pss_samples"] for row in rows):
            # 50 ms is five chances at the 10 ms cadence, and a box that granted this
            # process none of them is the candidate for the empty rows.
            why = host.empty_reading("the tree sampler read no Pss of a child that lived 50 ms")
            if why:
                self.skipTest(why)
        for row in rows:
            self.assertGreater(row["pss_samples"], 0)
            self.assertGreater(row["tree_pss_kb"], 0)
            self.assertTrue(row["pss_supported"])
        self.assertTrue(gate.check(rows, expected=["short/sleep"])["ok"])

    def test_an_unreadable_pss_is_a_failed_measurement_not_a_short_process(self):
        # A host with no readable smaps_rollup returns zero for every Pss. The
        # sampler then sees a live tree but records no Pss, and the gate must
        # fail that row instead of excusing it as a process too short to poll.
        orig_self, orig_read = ex._pss_kb, ex._pss_read
        ex._pss_kb = lambda pid: 0
        ex._pss_read = lambda pid: (0, "unreadable")
        self.addCleanup(setattr, ex, "_pss_kb", orig_self)
        self.addCleanup(setattr, ex, "_pss_read", orig_read)
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        result, meta, rows = run_plan({"name": "p", "defaults": {"reps": 1}, "cases": [
            {"group": "short", "variant": "sleep", "run": ["/bin/sh", "-c", "sleep 0.05"]}]}, tmp)
        row = rows[0]
        self.assertGreater(row["tree_samples"], 0)
        self.assertEqual(row["pss_samples"], 0)
        self.assertFalse(row["pss_supported"])
        # An empty or unreadable rollup is the transient short-process case,
        # not a live process refusing measurement; only Pss denial counts.
        self.assertEqual(row["pss_denied"], 0)
        self.assertIsNone(row["tree_pss_kb"])
        self.assertNotIn("poll interval", row["tree_pss_unmeasured"])
        self.assertIn("not readable", row["tree_pss_unmeasured"])
        got = gate.check(rows, expected=["short/sleep"])
        self.assertFalse(got["ok"])
        self.assertIn("tree_pss_kb is null", got["failed"][0])

    def test_a_target_that_denies_pss_fails_despite_a_readable_self(self):
        # The harness can read its own Pss, so pss_supported is true, but this
        # target refuses every smaps_rollup read (dumpability or ownership).
        # That is a broken measurement, not a process too short to poll, and
        # the gate must reject it rather than label it a poll-interval miss.
        orig_read = ex._pss_read
        ex._pss_read = lambda pid: (0, "denied") \
            if pid != os.getpid() else orig_read(pid)
        self.addCleanup(setattr, ex, "_pss_read", orig_read)
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        result, meta, rows = run_plan({"name": "p", "defaults": {"reps": 1}, "cases": [
            {"group": "short", "variant": "sleep", "run": ["/bin/sh", "-c", "sleep 0.05"]}]}, tmp)
        row = rows[0]
        self.assertGreater(row["tree_samples"], 0)
        self.assertEqual(row["pss_samples"], 0)
        self.assertTrue(row["pss_supported"])
        self.assertGreater(row["pss_denied"], 0)
        self.assertIsNone(row["tree_pss_kb"])
        self.assertNotIn("poll interval", row["tree_pss_unmeasured"])
        self.assertIn("refused the Pss read", row["tree_pss_unmeasured"])
        got = gate.check(rows, expected=["short/sleep"])
        self.assertFalse(got["ok"])
        self.assertIn("Pss was denied", got["failed"][0])

    def test_a_killed_process_still_fails_the_gate(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        result, meta, rows = run_plan({"name": "p", "defaults": {"reps": 1}, "cases": [
            {"group": "short", "variant": "killed", "run": ["/bin/sh", "-c", "kill -9 $$"]}]}, tmp)
        self.assertEqual(rows[0]["exit"], -9)
        self.assertIn("killed", gate.exhaustion(rows[0]))
        got = gate.check(rows, expected=["short/killed"], declinable=False)
        self.assertFalse(got["ok"])
        self.assertIn("exit=-9", got["failed"][0])

    def test_summary_names_the_peaks(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        result, meta, rows = run_plan({"name": "p", "defaults": {"reps": 2}, "cases": [
            {"group": "g", "variant": "sleep", "run": ["/bin/sh", "-c", "sleep 0.02"]}]}, tmp)
        self.assertEqual(result.status, "completed")
        self.assertEqual(set(meta["peaks"]),
                         {"process_hwm_kb", "maxrss_kb", "tree_rss_kb", "tree_pss_kb"})
        entry = result.summary["g"]["sleep"]
        if not all(row["pss_samples"] for row in rows):
            why = host.empty_reading("the tree sampler read no Pss of a child that lived 20 ms")
            if why:
                self.skipTest(why)
        self.assertGreater(entry["tree_pss_mb"]["median"], 0)
        # `rss_mb` is the process's own peak; the parent-inclusive `ru_maxrss` is
        # a separate column, so the two can never be read as one number.
        self.assertGreater(entry["rss_mb"]["median"], 0)
        self.assertGreater(entry["maxrss_mb"]["median"], 0)
        self.assertLessEqual(entry["rss_mb"]["median"], entry["maxrss_mb"]["median"] + 1)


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


class FixtureTest(unittest.TestCase):
    """The memory fixture: same seed, same bytes; the cost centres are present."""

    def gen(self, lines=2000, seed=None):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        return fixture.generate(ROOT, None, lines=lines, dest_dir=tmp,
                                seed=seed or 20261203), tmp

    def test_the_same_seed_is_byte_identical(self):
        one, _ = self.gen()
        two, _ = self.gen()
        self.assertEqual(one["sha256"], two["sha256"])
        self.assertEqual(one["lines"], 2000)
        self.assertGreater(one["files"], 3)

    def test_a_different_seed_changes_the_bytes(self):
        one, _ = self.gen()
        two, _ = self.gen(seed=7)
        self.assertNotEqual(one["sha256"], two["sha256"])

    def test_the_line_count_is_exact(self):
        for lines in (1200, 2000, 5000):
            got, path = self.gen(lines=lines)
            total = 0
            for dirpath, _, names in os.walk(path):
                for name in names:
                    if name.endswith(".rs"):
                        with open(os.path.join(dirpath, name)) as f:
                            total += len(f.read().splitlines())
            self.assertEqual(total, lines)
            self.assertEqual(got["lines"], lines)

    def test_the_crate_carries_the_cost_centres(self):
        got, path = self.gen(lines=20000)
        texts = {}
        for dirpath, _, names in os.walk(os.path.join(path, "src")):
            for name in names:
                if name.endswith(".rs"):
                    full = os.path.join(dirpath, name)
                    with open(full) as f:
                        texts[os.path.relpath(full, path)] = f.read()
        leaves = [t for p, t in texts.items() if os.path.basename(p).startswith("m")
                  and os.path.basename(p) != "mod.rs"]
        self.assertEqual(len(leaves), got["leaves"])
        for text in leaves:
            # one marker type, one bounded impl, three monomorphised widths
            self.assertIn("impl Kernel for Mark", text)
            self.assertEqual(text.count("Cell::<Mark"), 3 * got["items"])
            self.assertIn("#[inline]", text)
        prelude = texts[os.path.join("src", "prelude.rs")]
        self.assertIn("#[inline(always)]", prelude)
        self.assertIn("impl<K: Kernel> Carrier<K> for u64", prelude)
        # a module tree deeper than the level lib.rs declares
        deepest = max(len(p.split(os.sep)) for p in texts)
        self.assertGreaterEqual(deepest, 5)
        # every module declared is a file that exists, and vice versa
        declared = 0
        for p, text in texts.items():
            declared += text.count("pub mod ")
        self.assertEqual(declared, len(texts) - 1)  # every file but lib.rs is declared once

    def test_a_fanout_below_two_or_no_items_is_bad_input(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        with self.assertRaises(SystemExit):
            fixture.generate(ROOT, None, lines=1200, dest_dir=tmp, fanout=1)
        with self.assertRaises(SystemExit):
            fixture.generate(ROOT, None, lines=1200, dest_dir=tmp, leaf_items=0)

    def test_a_malformed_field_is_bad_input_not_a_traceback(self):
        # `definitions` is the shape check: a bad file is one JSON object and
        # exit 2, never a ValueError traceback out of the driver.
        base = {"name": "t", "seed": 20261203, "fanout": 8, "leaf_items": 8,
                "ceiling_mb": 5500, "tiers": [{"name": "10k", "lines": 10000}]}
        for field, value in (("seed", 0), ("fanout", True), ("leaf_items", "many"),
                             ("tiers", [])):
            tmp = tempfile.mkdtemp()
            self.addCleanup(shutil.rmtree, tmp, True)
            os.makedirs(os.path.join(tmp, "fixtures"))
            with open(os.path.join(tmp, "fixtures", "tiers.json"), "w") as f:
                json.dump(dict(base, **{field: value}), f)
            with self.assertRaises(SystemExit) as caught:
                fixture.definitions(tmp)
            self.assertIn("tiers.json", str(caught.exception))
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        os.makedirs(os.path.join(tmp, "fixtures"))
        with open(os.path.join(tmp, "fixtures", "tiers.json"), "w") as f:
            f.write("[1, 2]")
        with self.assertRaises(SystemExit):
            fixture.definitions(tmp)

    def test_the_tier_definitions_are_ascending(self):
        defs = fixture.definitions(ROOT)
        names = [t["name"] for t in defs["tiers"]]
        lines = [int(t["lines"]) for t in defs["tiers"]]
        self.assertEqual(lines, sorted(lines))
        for required in ("10k", "100k", "500k"):
            self.assertIn(required, names)
        self.assertEqual(names[-1], "1m")
        self.assertGreaterEqual(int(defs["fanout"]), 2)
        self.assertGreater(int(defs["ceiling_mb"]), 0)


class GateTest(unittest.TestCase):
    """The memory gate: both peaks present, every glob matched, nothing quietly missing."""

    def row(self, **kw):
        row = {"case": "10k/rlib", "group": "10k", "variant": "rlib", "rep": 1,
               "status": "ok", "exit": 0, "timed_out": False, "err_head": "",
               "maxrss_kb": 300_000, "tree_pss_kb": 290_000,
               "pss_samples": 7, "tree_samples": 7, "pss_denied": 0,
               "pss_supported": True,
               "sizes": {"*.rlib": {"bytes": 4096, "files": 1}}}
        row.update(kw)
        return row

    def test_a_clean_row_passes(self):
        got = gate.check([self.row()], expected=["10k/rlib"])
        self.assertTrue(got["ok"])
        self.assertEqual(got["counts"], {"ok": 1, "failed": 0, "declined": 0})

    def test_a_null_peak_fails(self):
        got = gate.check([self.row(maxrss_kb=None)], expected=["10k/rlib"])
        self.assertFalse(got["ok"])
        self.assertIn("maxrss_kb is null", got["failed"][0])
        got = gate.check([self.row(tree_pss_kb=0)], expected=["10k/rlib"])
        self.assertIn("tree_pss_kb is null", got["failed"][0])

    def test_an_unmeasured_pss_after_a_clean_short_exit_passes(self):
        # The process exited 0 with its exact ru_maxrss before a Pss sample
        # landed: null PSS is honest and does not by itself fail the row.
        row = self.row(tree_pss_kb=None, pss_samples=0, tree_samples=0,
                       tree_pss_unmeasured="the process tree exited inside one poll interval")
        got = gate.check([row], expected=["10k/rlib"])
        self.assertTrue(got["ok"], got["failed"])
        self.assertIsNone(got["cases"][0]["tree_pss_kb"])
        self.assertIn("poll interval", got["cases"][0]["unmeasured"])

    def test_the_floor_may_record_unmeasured_pss_but_not_decline(self):
        # `rustc --version` on a busy host can exit before the poller sees it;
        # that is not a memory decline, and its exact maxrss still grounds the
        # floor, so declinable=False does not turn the honest null into a failure.
        row = self.row(case="floor/rustc_version", group="floor", variant="rustc_version",
                       tree_pss_kb=None, pss_samples=0, tree_samples=0,
                       tree_pss_unmeasured="the process tree exited inside one poll interval")
        self.assertTrue(gate.check([row], expected=["floor/rustc_version"],
                                   declinable=False)["ok"])

    def test_an_unreadable_pss_on_a_live_process_still_fails(self):
        # smaps_rollup was unreadable: the sampler saw the process (tree_samples)
        # but never read a Pss, so null is a broken measurement, not a short
        # process, and the host capability flag refuses the exemption.
        row = self.row(tree_pss_kb=None, pss_samples=0, tree_samples=9,
                       pss_supported=False, pss_denied=9)
        got = gate.check([row], expected=["10k/rlib"])
        self.assertFalse(got["ok"])
        self.assertIn("tree_pss_kb is null", got["failed"][0])

    def test_a_target_that_denied_the_pss_read_still_fails(self):
        # The host exposes Pss and the harness can read its own, but the target
        # refused the read (dumpability or ownership). That is still a broken
        # measurement, so a readable self must not carry the exemption.
        row = self.row(tree_pss_kb=None, pss_samples=0, tree_samples=9,
                       pss_supported=True, pss_denied=9)
        got = gate.check([row], expected=["10k/rlib"])
        self.assertFalse(got["ok"])
        self.assertIn("tree_pss_kb is null", got["failed"][0])

    def test_an_unmeasured_pss_does_not_excuse_a_missing_maxrss(self):
        row = self.row(maxrss_kb=None, tree_pss_kb=None, pss_samples=0, tree_samples=0,
                       tree_pss_unmeasured="the process tree exited inside one poll interval")
        got = gate.check([row], expected=["10k/rlib"])
        self.assertFalse(got["ok"])
        self.assertIn("maxrss_kb is null", got["failed"][0])

    def test_a_sampled_case_with_a_zero_pss_still_fails(self):
        # The sampler saw the process and read no Pss: that is a broken
        # measurement, not a process too short to poll.
        row = self.row(tree_pss_kb=0, pss_samples=3, tree_samples=9)
        got = gate.check([row], expected=["10k/rlib"])
        self.assertFalse(got["ok"])
        self.assertIn("tree_pss_kb is null", got["failed"][0])

    def test_a_glob_that_matched_nothing_fails(self):
        got = gate.check([self.row(sizes={"*.rlib": {"bytes": 0, "files": 0}})])
        self.assertFalse(got["ok"])
        self.assertIn("matched nothing", got["failed"][0])

    def test_a_failed_case_fails(self):
        got = gate.check([self.row(status="probe_failed", exit=None, maxrss_kb=None,
                                  tree_pss_kb=None, fail="no table")])
        self.assertFalse(got["ok"])
        self.assertIn("probe_failed", got["failed"][0])

    def test_a_declined_case_is_recorded_not_gated(self):
        got = gate.check([self.row()], expected=["10k/rlib", "1m/rlib"],
                         declined={"1m/rlib": "projected 7000 MB, above the ceiling"})
        self.assertTrue(got["ok"])
        self.assertEqual(got["counts"]["declined"], 1)
        self.assertEqual(got["declined"]["1m/rlib"], "projected 7000 MB, above the ceiling")

    def test_a_case_the_plan_scheduled_and_nothing_recorded_fails(self):
        got = gate.check([self.row()], expected=["10k/rlib", "10k/metadata"])
        self.assertFalse(got["ok"])
        self.assertIn("no sample was recorded", got["failed"][0])

    def test_a_compiler_killed_for_memory_is_the_one_declined_metric(self):
        rows = [self.row(exit=137, maxrss_kb=None, tree_pss_kb=None)]
        spent = gate.exhausted_cases(rows)
        self.assertEqual(list(spent), ["10k/rlib"])
        self.assertIn("killed", spent["10k/rlib"])
        got = gate.check(rows, expected=["10k/rlib"])
        self.assertTrue(got["ok"])
        self.assertEqual(list(got["declined_rows"]), ["10k/rlib rep 1"])
        self.assertEqual(got["counts"]["declined"], 1)

    def test_a_memory_abort_is_found_at_the_end_of_a_long_stderr(self):
        stderr = "warning: unused\n" * 400 + "memory allocation of 8 bytes failed\n"
        rec = ex.finish({"stdout": "", "stderr": stderr}, capture_head=4096)
        self.assertTrue(rec["stderr_tail"].endswith("bytes failed\n"))
        self.assertNotIn("memory allocation", rec["stderr_head"])
        row = {"exit": 134, "timed_out": False,
               "err_head": rec["stderr_head"][:400], "err_tail": rec["stderr_tail"]}
        self.assertIn("memory allocation", gate.exhaustion(row))

    def test_an_ok_row_that_merely_mentions_out_of_memory_is_not_a_ceiling(self):
        row = self.row(exit=1, err_head="error: probe said out of memory and cannot allocate memory")
        self.assertEqual(gate.exhaustion(row), "")
        self.assertFalse(gate.check([row])["ok"])

    def test_a_glob_that_recorded_files_but_no_bytes_fails(self):
        got = gate.check([self.row(sizes={"*.rlib": {"bytes": None, "files": 3}})])
        self.assertFalse(got["ok"])
        self.assertIn("recorded no bytes", got["failed"][0])

    def test_an_incremental_row_with_a_zero_dep_graph_fails(self):
        # `incremental_stats` returns zeros for a missing cache, so an incremental
        # case that wrote nothing must fail rather than pass as a measured floor.
        row = self.row(incr_dir="/tmp/x/cache", incr_bytes=0, incr_dep_graph_bytes=0)
        got = gate.check([row])
        self.assertFalse(got["ok"])
        self.assertIn("incremental dep graph recorded no bytes", got["failed"][0])

    def test_a_declined_row_carries_the_same_keys_as_an_ok_row(self):
        got = gate.check([self.row(exit=137, maxrss_kb=None, tree_pss_kb=None)],
                         expected=["10k/rlib"])
        ok = gate.check([self.row()])["cases"][0]
        self.assertIn("sizes", got["cases"][0])
        self.assertEqual(set(got["cases"][0]) - {"declined"}, set(ok))

    def test_the_floor_cannot_be_declined(self):
        # `rustc --version` never needs the runner's memory: a killed floor sample
        # is a broken measurement, so the floor gate refuses the decline.
        row = self.row(case="floor/rustc_version", group="floor",
                       variant="rustc_version", exit=137, maxrss_kb=None, tree_pss_kb=None)
        self.assertTrue(gate.check([row], expected=["floor/rustc_version"])["ok"])
        got = gate.check([row], expected=["floor/rustc_version"], declinable=False)
        self.assertFalse(got["ok"])
        self.assertIn("exit=137", got["failed"][0])

    def test_a_bare_abort_is_a_failure_not_a_ceiling(self):
        # rustc aborts with SIGABRT on a stack overflow and prints no allocation
        # text; that is a compiler crash, not the runner's memory.
        row = self.row(exit=134, err_head="thread 'rustc' has overflowed its stack")
        self.assertEqual(gate.exhausted_cases([row]), {})
        self.assertFalse(gate.check([row])["ok"])

    def test_a_sibling_rep_is_not_excused_by_its_case_being_declined(self):
        rows = [self.row(exit=137, maxrss_kb=None, tree_pss_kb=None),
                self.row(rep=2, exit=1, err_head="error: expected one of `!`")]
        got = gate.check(rows, expected=["10k/rlib"])
        self.assertFalse(got["ok"])
        self.assertEqual(list(got["declined_rows"]), ["10k/rlib rep 1"])
        self.assertEqual(len(got["failed"]), 1)
        self.assertIn("rep 2", got["failed"][0])

    def test_a_timeout_or_a_compile_error_is_not_a_declined_metric(self):
        # The runner records status=ok for any nonzero exit, so the exit code and
        # stderr decide this, and neither of these is a memory ceiling.
        for row in (self.row(exit=None, timed_out=True, maxrss_kb=None),
                    self.row(exit=1, err_head="error: expected one of `!`")):
            self.assertEqual(gate.exhausted_cases([row]), {})
            self.assertFalse(gate.check([row])["ok"])

    def test_an_allocation_failure_declines_only_its_own_row(self):
        rows = [self.row(exit=134, err_head="memory allocation of 8 bytes failed"),
                self.row(case="10k/metadata", variant="metadata",
                         sizes={"*.rmeta": {"bytes": 0, "files": 0}})]
        spent = gate.exhausted_cases(rows)
        got = gate.check(rows, expected=["10k/rlib", "10k/metadata"])
        self.assertEqual(list(spent), ["10k/rlib"])
        self.assertFalse(got["ok"])
        self.assertTrue(any("matched nothing" in f for f in got["failed"]))

    def test_slope_reads_bytes_per_line_and_the_floor_crossing(self):
        points = [
            {"tier": "10k", "lines": 10_000, "bytes": 100_000, "rss_kb": 60_000, "pss_kb": 55_000},
            {"tier": "100k", "lines": 100_000, "bytes": 1_000_000, "rss_kb": 240_000, "pss_kb": 200_000},
        ]
        got = gate.slope(points, floor_kb=30_000)
        self.assertEqual(got["pairs"][0]["bytes_per_line"], 10.0)
        self.assertEqual(got["pairs"][0]["rss_kb_per_line"], 2.0)
        self.assertEqual(got["overall"]["bytes_per_line"], 10.0)
        # 30_000 kB of floor at 2 kB per line: the floor dominates below 15k lines.
        self.assertEqual(got["floor_cross_lines"], 15_000)

    def test_slope_leaves_pss_unavailable_when_an_endpoint_was_not_measured(self):
        # The tier driver keeps an unmeasured tree PSS as null; the slope must
        # report no PSS rate rather than subtract a fabricated zero, while the
        # RSS and byte rates the rows did measure stay.
        points = [
            {"tier": "10k", "lines": 10_000, "bytes": 100_000, "rss_kb": 60_000, "pss_kb": None},
            {"tier": "100k", "lines": 100_000, "bytes": 1_000_000, "rss_kb": 240_000, "pss_kb": 200_000},
        ]
        got = gate.slope(points, floor_kb=30_000)
        self.assertIsNone(got["pairs"][0]["pss_kb_per_line"])
        self.assertIsNone(got["overall"]["pss_kb_per_line"])
        self.assertEqual(got["pairs"][0]["rss_kb_per_line"], 2.0)
        self.assertEqual(got["pairs"][0]["bytes_per_line"], 10.0)
        self.assertEqual(got["overall"]["rss_kb_per_line"], 2.0)


class MemoryPlanTest(unittest.TestCase):
    def test_the_plan_measures_every_tier_with_both_peaks_and_bytes(self):
        p = plan_mod.load("costs-10x", ROOT)
        names = [t["name"] for t in fixture.definitions(ROOT)["tiers"]]
        self.assertEqual({c.group for c in p.cases}, set(names) | {"floor"})
        for name in names:
            variants = {c.variant: c for c in p.cases if c.group == name}
            self.assertIn("rlib", variants)
            self.assertIn("metadata", variants)
            for case in variants.values():
                if case.variant == "pool-floor":
                    # The instrument floor is `/bin/true`: it writes no artifact,
                    # and its exact `ru_maxrss` is the measurement.
                    self.assertEqual(case.run_cmd, ["/bin/true"])
                    continue
                self.assertTrue(case.sizes, f"{case.id} must record artifact bytes")
                self.assertIn("--crate-type", case.run_cmd)
        self.assertTrue(any(c.incremental for c in p.cases))
        floor = [c for c in p.cases if c.group == "floor"][0]
        self.assertEqual(floor.run_cmd, ["rustc", "--version"])

    def test_the_incremental_case_is_warm_only(self):
        p = plan_mod.load("costs-10x", ROOT)
        incr = [c for c in p.cases if c.incremental]
        self.assertTrue(incr)
        for case in incr:
            # A `pre` that wipes the cache ahead of the case would make every
            # measured rep cold, so the case is warm-only: one warmup brings it in.
            self.assertEqual(case.pre, [])
            self.assertGreaterEqual(case.warmup, 1)
            self.assertGreaterEqual(case.reps, 5)

    def test_the_plan_does_not_gate_wall_or_run_heavy_cases_locally(self):
        p = plan_mod.load("costs-10x", ROOT)
        # Every case carries its own timeout, so a hung runner cannot wedge the job.
        self.assertTrue(all(c.timeout_s >= 60 for c in p.cases))
        # Peaks are what a busy host can still claim: a run only needs one rep for them.
        self.assertTrue(all(1 <= c.reps <= 7 for c in p.cases))


class CodegenPeakTest(unittest.TestCase):
    def test_the_plan_probes_every_crate_and_profile_for_pass_boundaries(self):
        p = plan_mod.load("codegen", ROOT)
        groups = {c.group for c in p.cases}
        for group in ("mid", "hello", "tier10k", "tier100k"):
            self.assertIn(group, groups)
            variants = sorted(c.variant for c in p.cases if c.group == group)
            self.assertEqual(variants, ["time_passes-opt0", "time_passes-opt3"])
            for case in (c for c in p.cases if c.group == group):
                self.assertEqual(case.kind, "probe")
                self.assertIn("-Ztime-passes", case.run_cmd)
                # A probe that prints no table is a failed case, not an empty one.
                self.assertTrue(case.expect_stderr)

    def test_the_plan_sweeps_the_cgu_cap_at_both_opt_levels(self):
        p = plan_mod.load("codegen", ROOT)
        sweep = [c for c in p.cases if c.group.startswith("cgu")]
        self.assertEqual(sorted({c.group for c in sweep}), ["cgu1", "cgu16", "cgu256", "cgu64"])
        self.assertEqual(len(sweep), 8)
        for case in sweep:
            cap = case.group[3:]
            self.assertIn(f"codegen-units={cap}", case.run_cmd)
            # The count of codegen units on disk is the gate that the cap applied.
            self.assertIn("-Csave-temps=y", case.run_cmd)
            self.assertIn("*.rcgu.o", case.sizes)
            self.assertTrue(case.out_dir)

    def test_a_second_time_passes_probe_keeps_its_own_table(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)

        def row(name, end):
            # time-passes writes to stderr; a stub that echoes to stdout would let
            # a probe that read nothing pass.
            return ("echo 'time: {\"pass\":\"%s\",\"time\":0.1,\"rss_start\":1,"
                    "\"rss_end\":%s}' >&2" % (name, end))

        result, _, _ = run_plan({"name": "p", "cases": [
            {"group": "a", "variant": "time_passes-opt0", "kind": "probe", "reps": 1,
             "run": ["/bin/sh", "-c", row("codegen_crate", 200)]},
            {"group": "b", "variant": "time_passes-opt3", "kind": "probe", "reps": 1,
             "run": ["/bin/sh", "-c", row("LLVM_passes", 300)]}]}, tmp)
        numbers = json.load(open(os.path.join(result.run.path, "numbers.json")))
        by_case = numbers["probes"]["time_passes_by_case"]
        self.assertEqual(sorted(by_case), ["a/time_passes-opt0", "b/time_passes-opt3"])
        self.assertEqual(by_case["a/time_passes-opt0"]["passes"][0]["pass"], "codegen_crate")
        self.assertEqual(by_case["b/time_passes-opt3"]["passes"][0]["pass"], "LLVM_passes")

    def test_the_cgu_gate_refuses_a_sweep_that_never_applied_the_cap(self):
        sys.path.insert(0, os.path.join(ROOT, "scripts"))
        import codegen_peak
        flat = [{"case": f"cgu{cap}/time_passes-opt0", "variant": "time_passes-opt0",
                 "objs": 5, "maxrss_kb": 1} for cap in ("1", "16", "64", "256")]
        ok, why = codegen_peak.gate_cgu(flat)
        self.assertFalse(ok)
        self.assertIn("never applied the cap", why)
        rising = [{"case": f"cgu{cap}/time_passes-opt0", "variant": "time_passes-opt0",
                   "objs": int(cap), "maxrss_kb": 1} for cap in ("1", "16", "64", "256")]
        self.assertTrue(codegen_peak.gate_cgu(rising)[0])
        missing = [{"case": f"cgu{cap}/time_passes-opt0", "variant": "time_passes-opt0",
                    "objs": None, "maxrss_kb": 1} for cap in ("1", "16", "64", "256")]
        ok, why = codegen_peak.gate_cgu(missing)
        self.assertFalse(ok)
        self.assertIn("save-temps", why)

    def test_a_cgu_only_selection_still_generates_the_crate_it_compiles(self):
        sys.path.insert(0, os.path.join(ROOT, "scripts"))
        import codegen_peak
        # Every cgu case compiles the wide crate, and only a cgu group would
        # otherwise ask for it: a cgu-only run that skips generation fails every
        # probe on a missing source file.
        self.assertEqual(codegen_peak.tiers_for(["cgu1", "cgu16", "cgu64", "cgu256"]),
                         ["wide"])
        self.assertEqual(codegen_peak.tiers_for(["mid", "hello", "tier10k"]), ["10k"])
        self.assertEqual(codegen_peak.tiers_for(["tier10k", "cgu16"]), ["10k", "wide"])

    def test_the_wide_crate_keeps_its_codegen_units_at_opt3(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        sys.path.insert(0, os.path.join(ROOT, "scripts"))
        import codegen_peak
        got = codegen_peak.wide_crate(os.path.join(tmp, "wide"))
        text = open(got["path"]).read()
        # `#[inline]` here would let the partitioner merge the leaves back into one
        # CGU at -Copt-level=3, and every cap would read one object: the sweep would
        # price a cap it never applied.
        self.assertNotIn("#[inline]\n", text)
        self.assertEqual(text.count("#[inline(never)]"), 256 * 16)
        self.assertEqual(text.count("pub mod m"), 256)

    def test_the_plan_keeps_a_long_time_passes_table_in_capture(self):
        p = plan_mod.load("codegen", ROOT)
        probes = [c for c in p.cases if c.kind == "probe"]
        self.assertTrue(probes)
        for case in probes:
            # 100k lines print ~2,300 `time:` rows (one drop_ast per module), so the
            # codegen rows sit in the middle: a 200 KB head+tail capture cuts them.
            self.assertGreaterEqual(case.capture, 2_000_000)
            # And the assertion names the row rustc prints last, which no capture
            # can drop, instead of one in the middle.
            self.assertIn("total", case.expect_stderr)

    def test_a_failed_assertion_does_not_erase_a_measured_peak(self):
        sys.path.insert(0, os.path.join(ROOT, "scripts"))
        import codegen_peak
        table = codegen_peak._case_table([
            {"case": "a/x", "status": "expect_failed", "maxrss_kb": 1234, "wall_ms": 5}])
        self.assertEqual(table["a/x"]["maxrss_kb"], 1234)
        self.assertEqual(table["a/x"]["n_ok"], 0)

    def test_the_cgu_gate_checks_each_profile_and_not_their_maximum(self):
        sys.path.insert(0, os.path.join(ROOT, "scripts"))
        import codegen_peak
        def rows(opt_counts):
            out = []
            for opt, counts in opt_counts.items():
                for cap, objs in zip(("1", "16", "64", "256"), counts):
                    out.append({"case": f"cgu{cap}/time_passes-opt{opt}",
                                "variant": f"time_passes-opt{opt}", "objs": objs,
                                "maxrss_kb": 1})
            return out
        # opt0 moves, opt3 is flat: the maximum across profiles would pass this.
        ok, why = codegen_peak.gate_cgu(rows({"0": [1, 16, 64, 256], "3": [1, 1, 1, 1]}))
        self.assertFalse(ok)
        self.assertIn("opt3", why)
        self.assertIn("never applied the cap", why)
        self.assertTrue(codegen_peak.gate_cgu(rows({"0": [1, 16, 64, 256],
                                                    "3": [1, 4, 20, 200]}))[0])

    def test_boundaries_rank_the_peak_pass_and_keep_the_total_row_apart(self):
        sys.path.insert(0, os.path.join(ROOT, "scripts"))
        import codegen_peak
        numbers = {"probes": {"time_passes_by_case": {"mid/time_passes-opt0": {"passes": [
            {"pass": "total", "seconds": 1.0, "rss_start_mb": 28.0, "rss_end_mb": 80.9},
            {"pass": "codegen_crate", "seconds": 0.1, "rss_start_mb": 146.6,
             "rss_end_mb": 191.0},
            {"pass": "type_check_crate", "seconds": 0.2, "rss_start_mb": 74.0,
             "rss_end_mb": 108.4}]}}}}
        got = codegen_peak.boundaries(numbers)["mid/time_passes-opt0"]
        self.assertEqual(got["peak_pass"], "codegen_crate")
        self.assertEqual(got["peak_rss_mb"], 191.0)
        # The total row is never the peak, and it is kept beside it, not instead of it.
        self.assertEqual(got["total_row_mb"], 80.9)

    def test_boundaries_never_name_the_total_row_as_the_peak_pass(self):
        sys.path.insert(0, os.path.join(ROOT, "scripts"))
        import codegen_peak
        numbers = {"probes": {"time_passes_by_case": {"x/time_passes-opt0": {"passes": [
            {"pass": "total", "seconds": 2.0, "rss_start_mb": 28.0, "rss_end_mb": 240.0},
            {"pass": "codegen_crate", "seconds": 0.2, "rss_start_mb": 150.0,
             "rss_end_mb": 191.0}]}}}}
        got = codegen_peak.boundaries(numbers)["x/time_passes-opt0"]
        self.assertEqual(got["peak_pass"], "codegen_crate")
        self.assertEqual(got["peak_rss_mb"], 191.0)
        self.assertEqual(got["total_row_mb"], 240.0)


class RealSourceSchemaTest(unittest.TestCase):
    """The driver reads one key set out of every `flat_ingest` report.

    A key that leaves the list is a row that can leave a table without a word,
    so the set is pinned here as well as exercised by the drop-a-key case.
    """

    KEYS = {
        "lines", "bodies", "bodies_per_mloc",
        "body_arena_bytes", "body_bytes_per_line", "body_arena_bytes_per_body",
        "hir_arena_bytes", "hir_bytes_per_line", "hir_bytes_per_node",
        "hir_arena_bytes_scaled", "hir_bytes_per_line_scaled", "hir_bytes_per_node_scaled",
        "hir_nodes_without_paths",
        "hir_len_bytes", "hir_capacity_bytes", "hir_slack_pct", "span_width_clamped",
        "reserved_by_row",
        "type_arena_bytes", "type_bytes_per_line",
        "preds_bytes", "preds_bytes_per_line",
        "def_index_bytes", "def_index_bytes_per_line",
        "files_bytes", "files_bytes_per_line",
        "strings_bytes", "strings_bytes_per_line",
        "reserved_bytes", "reserved_bytes_per_line",
        "stmts_per_body", "locals_per_body", "scopes_per_body",
        "raw_fn_keywords", "raw_lets", "fn_keywords_attributed",
        "unattributed_fns", "unattributed_lets",
        "fn_keywords_reconcile", "let_keywords_reconcile",
    }

    def setUp(self):
        path = os.path.join(ROOT, "scripts", "real_source.py")
        spec = importlib.util.spec_from_file_location("real_source", path)
        self.mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.mod)
        self.point = {key: 0 for key in self.KEYS}
        self.point["store"] = {"types": 1}

    def test_the_required_keys_are_exactly_the_pinned_set(self):
        self.assertEqual(set(self.mod.REQUIRED_POINT_KEYS), self.KEYS)
        self.assertEqual(tuple(self.mod.REQUIRED_STORE_KEYS), ("types",))
        self.assertEqual(self.mod.validate_point(self.point, "mid"), "")

    def test_the_hir_row_is_emitted_as_a_live_and_committed_pair(self):
        point = {"arenas": {"hir": {"entries": 8922, "len_bytes": 178_440,
                                    "capacity_bytes": 327_680,
                                    "ever_allocated_bytes": 327_680}}}
        pair, why = self.mod.hir_pair(point, "mid")
        self.assertEqual(why, "")
        self.assertEqual(pair["hir_len_bytes"], 178_440)
        self.assertEqual(pair["hir_capacity_bytes"], 327_680)
        # Slack is committed-relative: the share of the reservation not held.
        self.assertEqual(pair["hir_slack_pct"], round(100.0 * (327_680 - 178_440) / 327_680, 2))
        self.assertEqual(tuple(sorted(pair)), tuple(sorted(self.mod.HIR_PAIR_KEYS)))

    def test_a_point_without_the_arenas_block_cannot_emit_the_pair(self):
        for point in ({}, {"arenas": {}}, {"arenas": {"hir": {}}},
                      {"arenas": {"hir": {"entries": 1}}}):
            pair, why = self.mod.hir_pair(point, "mid")
            self.assertIsNone(pair, f"{point!r} produced {pair!r}")
            self.assertIn("mid", why)
            self.assertTrue(why, "a missing pair has to say why it is missing")

    def test_the_slack_ceiling_names_the_points_that_miss_it(self):
        def point(label, live, capacity):
            return {"label": label, "lines": 1, "hir_len_bytes": live,
                    "hir_capacity_bytes": capacity,
                    "hir_slack_pct": round(100.0 * (capacity - live) / capacity, 2)}
        rows = self.mod.hir_slack_rows([point("10k", 974_480, 1_310_720),
                                        point("100k", 9_928_400, 10_485_760)])
        self.assertEqual([row["ok"] for row in rows], [False, True])
        self.assertEqual(rows[0]["hir_slack_pct"], 25.65)

    def test_a_point_without_either_half_of_the_pair_is_named_at_the_gate(self):
        complete = {"label": "100k", "hir_len_bytes": 1, "hir_capacity_bytes": 1,
                    "hir_slack_pct": 0.0}
        self.assertEqual(self.mod.pairless_points([complete]), [])
        for key in self.mod.HIR_PAIR_KEYS:
            point = dict(complete)
            del point[key]
            self.assertEqual(self.mod.pairless_points([complete, point]), ["100k"],
                             f"a point without `{key}` printed as a pair")

    def test_a_point_missing_any_key_is_named_and_refused(self):
        for key in sorted(self.KEYS):
            point = dict(self.point)
            del point[key]
            why = self.mod.validate_point(point, "mid")
            self.assertIn(f"`{key}`", why, f"dropping {key} went unremarked: {why!r}")
        point = dict(self.point)
        del point["store"]
        self.assertIn("`store`", self.mod.validate_point(point, "mid"))
        point = dict(self.point)
        point["store"] = {}
        self.assertIn("`types`", self.mod.validate_point(point, "mid"))


class RealSourceRungTest(unittest.TestCase):
    """A 1,000,000-line figure is a measurement or it is named as a projection.

    The tier gate earns `ok` only from a point measured at exactly that line
    count. A ladder that stops lower is `indeterminate` at the gate, its figures
    say `extrapolated` and carry their model, and the fit carries the residual of
    the same model asked to predict its own largest rung.
    """

    ARENA_COEFF = {
        "files": 0.07, "bodies": 0.10, "stmts": 0.40, "locals": 0.10, "scopes": 0.05,
        "types": 0.15, "arg_slices": 0.05, "arg_elems": 0.05, "preds": 0.02,
        "defs": 0.50, "sigs": 0.10, "impls": 0.05, "strings": 0.10,
    }
    INTERN_COEFF = {"types": 0.10, "args": 0.05, "preds": 0.001, "defs": 0.20,
                    "sigs": 0.10, "strings": 0.05}

    def setUp(self):
        path = os.path.join(ROOT, "scripts", "real_source.py")
        spec = importlib.util.spec_from_file_location("real_source", path)
        self.mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.mod)

    def point(self, kind, label, lines, slack=0.05):
        """One ingest report, self-consistent between its rows and its arenas."""
        arenas = {}
        for name, coeff in self.ARENA_COEFF.items():
            live = int(coeff * lines)
            arenas[name] = {"entries": 1, "len_bytes": live,
                            "capacity_bytes": int(live * (1.0 + slack)) + 1,
                            "ever_allocated_bytes": int(live * (1.0 + slack)) + 1}
        nodes = 5 * lines
        arenas["hir"] = {"entries": nodes, "len_bytes": 80 * lines,
                         "capacity_bytes": 160 * lines,
                         "ever_allocated_bytes": 160 * lines}
        interners = {name: {"entries": 1, "capacity": 2, "estimate_bytes": int(c * lines) + 1}
                     for name, c in self.INTERN_COEFF.items()}
        point = {
            "kind": kind, "label": label, "lines": lines, "files": 7,
            "bodies": max(lines // 20, 1), "bodies_per_mloc": 50_000.0,
            "counts": {"nodes": nodes, "paths": 2 * lines},
            "store": {"types": max(lines // 100, 1)},
            "arenas": arenas, "interners": interners,
            "hir_nodes_without_paths": nodes - 2 * lines,
            "body_arena_bytes_per_body": float(int(0.65 * lines) // max(lines // 20, 1)),
            "hir_bytes_per_node": 16.0, "hir_bytes_per_node_scaled": 10.56,
            "stmts_per_body": 2.0, "locals_per_body": 1.0, "scopes_per_body": 1.8,
            "raw_fn_keywords": 100, "raw_lets": 100,
            "unattributed_fns": 0, "unattributed_lets": 0,
            "fn_keywords_attributed": 100,
        }
        point["hir_len_bytes"] = arenas["hir"]["len_bytes"]
        point["hir_capacity_bytes"] = arenas["hir"]["capacity_bytes"]
        point["hir_slack_pct"] = round(
            100.0 * (point["hir_capacity_bytes"] - point["hir_len_bytes"])
            / point["hir_capacity_bytes"], 2)
        # The store prints the seven rows itself; this fixture builds the same
        # block from its arenas so the driver has one source for both bases.
        rows = {
            "files": ({"files": 1}, ()),
            "body": ({"bodies": 1, "stmts": 1, "locals": 1, "scopes": 1}, ()),
            "hir": ({"hir": 1}, ()),
            "types": ({"types": 1, "arg_slices": 1, "arg_elems": 1}, ("types", "args")),
            "preds": ({"preds": 1}, ("preds",)),
            "def_index": ({"defs": 1, "sigs": 1, "impls": 1}, ("defs", "sigs")),
            "strings": ({"strings": 1}, ("strings",)),
        }
        point["reserved_by_row"] = {}
        for name, (groups, tables) in rows.items():
            point["reserved_by_row"][name] = {
                "len_bytes": sum(arenas[a]["len_bytes"] for a in groups),
                "reserved_bytes": (sum(arenas[a]["capacity_bytes"] for a in groups)
                                   + sum(interners[t]["estimate_bytes"] for t in tables)),
            }
        for key in self.mod.BUDGET_ROWS["scaled"] + self.mod.BUDGET_ROWS["unscaled"]:
            point[key] = self.mod.row_pair(point, key)["reserved"]
        point["body_bytes_per_line"] = point["body_arena_bytes"] / lines
        point["hir_bytes_per_line"] = point["hir_arena_bytes"] / lines
        point["hir_bytes_per_line_scaled"] = point["hir_arena_bytes_scaled"] / lines
        point["type_bytes_per_line"] = point["type_arena_bytes"] / lines
        point["preds_bytes_per_line"] = point["preds_bytes"] / lines
        point["def_index_bytes_per_line"] = point["def_index_bytes"] / lines
        point["files_bytes_per_line"] = point["files_bytes"] / lines
        point["strings_bytes_per_line"] = point["strings_bytes"] / lines
        point["reserved_bytes_per_line"] = sum(
            point[key] for key in self.mod.BUDGET_ROWS["scaled"]) / lines
        return point

    def metadata(self):
        return {"bases": {"model": {"index_bytes": [990_000, 2_960_000],
                                    "index_mb": [0.99, 2.96]}},
                "bytes_per_item_on_disk": 904}

    def ladder(self, rungs=(10_000, 100_000, 500_000)):
        points = [self.point("bench", "mid", 2_000), self.point("bench", "app", 4_000)]
        for lines in rungs:
            label = {10_000: "10k", 100_000: "100k", 500_000: "500k",
                     1_000_000: "1m"}[lines]
            points.append(self.point("tier", label, lines))
        return points

    def args(self, out):
        return type("Args", (), {"gate": "tier", "text": False, "claims": False,
                                 "regrade": None})()

    def test_an_unmeasured_rung_cannot_produce_ok_tier(self):
        verdict = self.mod.decide(self.ladder(), self.metadata(), 150.0)["verdict"]
        self.assertEqual(verdict["rungs"]["tier"]["reading"], "unmeasured")
        self.assertEqual(verdict["tier_gate"], "indeterminate")
        self.assertIsNone(verdict["ok_tier"])
        for shape in self.mod.SHAPES:
            for entry in verdict["fits"]["tier"][shape]:
                self.assertEqual(entry["reading"], "extrapolated")
                self.assertIn("least-squares slope", entry["model"])
                self.assertEqual(entry["measured_at"]["largest_rung"]["lines"], 500_000)
                self.assertFalse(entry["row_bytes"], "an extrapolation has no measured rows")
                test = entry["backtest"]
                self.assertIsNotNone(test)
                self.assertEqual(test["fit_on"]["points"], 2)
                self.assertEqual(test["predict"]["lines"], 500_000)
                self.assertIn("error_pct", test["through_origin"]["total_mb"])

    def test_the_indeterminate_gate_exits_four_and_keeps_its_error(self):
        decided = self.mod.decide(self.ladder(), self.metadata(), 150.0)
        payload = {"ok": False, "points": self.ladder(), "verdict": decided["verdict"]}
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        with contextlib.redirect_stdout(io.StringIO()):
            code = self.mod.gate_exit(payload, tmp, self.args(tmp))
        self.assertEqual(code, 4)
        stored = json.load(open(os.path.join(tmp, "real-source.json")))
        self.assertIn("indeterminate", stored["error"])
        self.assertFalse(stored["ok"])

    def test_a_measured_rung_is_the_verdict_and_carries_both_bases(self):
        points = self.ladder((10_000, 100_000, 500_000, 1_000_000))
        verdict = self.mod.decide(points, self.metadata(), 150.0)["verdict"]
        self.assertEqual(verdict["rungs"]["tier"]["reading"], "measured")
        self.assertEqual(verdict["tier_gate"], "measured")
        self.assertIsNotNone(verdict["ok_tier"])
        at = next(p for p in points if p["lines"] == 1_000_000)
        for shape in self.mod.SHAPES:
            for entry in verdict["fits"]["tier"][shape]:
                self.assertEqual(entry["reading"], "measured")
                self.assertIsNone(entry["model"])
                self.assertEqual(set(entry["row_bytes"]), set(self.mod.BUDGET_ROWS[shape]))
                for pair in entry["row_bytes"].values():
                    self.assertGreater(pair["live_bytes"], 0)
                    self.assertGreaterEqual(pair["reserved_bytes"], pair["live_bytes"])
            # The total is that point's own bytes plus the metadata term, not a fit.
            entry = verdict["fits"]["tier"][shape][0]
            rows = self.mod.row_bytes(at, shape)
            self.assertEqual(entry["total_mb"],
                             round((sum(r["reserved"] for r in rows.values())
                                    + 2_960_000) / 1_000_000.0, 2))
            self.assertEqual(entry["backtest"]["predict"]["lines"], 1_000_000)
            self.assertEqual(entry["backtest"]["fit_on"]["points"], 3)
        # The two shapes are two rows at the same rung, not one row printed twice.
        scaled = verdict["fits"]["tier"]["scaled"][0]
        unscaled = verdict["fits"]["tier"]["unscaled"][0]
        self.assertLess(scaled["hir_committed_mb"], unscaled["hir_committed_mb"])
        self.assertEqual(unscaled["hir_committed_mb"],
                         round(at["hir_arena_bytes"] / 1_000_000.0, 2))

    def test_a_rung_without_its_arena_block_is_unmeasured_not_zero(self):
        points = self.ladder((10_000, 100_000, 500_000, 1_000_000))
        bare = next(p for p in points if p["lines"] == 1_000_000)
        del bare["reserved_by_row"]
        verdict = self.mod.decide(points, self.metadata(), 150.0)["verdict"]
        self.assertEqual(verdict["rungs"]["tier"]["reading"], "unmeasured")
        self.assertEqual(verdict["tier_gate"], "indeterminate")
        self.assertIsNone(verdict["ok_tier"])


class PoolTest(unittest.TestCase):
    """K is two per-worker readings, and only the marginal one is a derivative."""

    def test_the_two_readings_are_not_the_same_number(self):
        pw = pool.per_worker({1: 900_000, 2: 950_000, 4: 1_050_000}, 27_000,
                             instrument_floor_kb=9_000)
        self.assertEqual(pw["marginal_kb"], 50_000)
        self.assertEqual(pw["standalone_kb"], 235_500)
        self.assertEqual(pw["instrument_floor_kb"], 9_000)
        self.assertFalse(pw["peaks_inside_instrument_floor"]["4"])

    def test_a_peak_inside_the_instrument_floor_is_the_instrument(self):
        pw = pool.per_worker({1: 8_000, 2: 8_100, 4: 8_200}, 27_000,
                             instrument_floor_kb=9_000)
        self.assertTrue(pw["peaks_inside_instrument_floor"]["4"])

    def test_k_and_the_crossover(self):
        got = pool.crossover(50_000, 48_312.5)
        self.assertLess(got["n_star"], 16)
        self.assertTrue(got["saves"])
        self.assertEqual(got["saving_mb"], pool.Y_MB)
        got = pool.crossover(235_500, 48_312.5)
        self.assertGreater(got["n_star"], 16)
        self.assertFalse(got["saves"])
        self.assertEqual(got["saving_mb"], 0.0)

    def test_a_zero_share_is_unavailable_not_a_fabricated_k(self):
        got = pool.crossover(50_000, 0)
        self.assertIsNone(got["K"])
        self.assertIsNone(got["n_star"])

    def test_the_report_names_the_marginal_reading(self):
        got = pool.report({1: 900_000, 2: 950_000, 4: 1_050_000}, 27_000, 800_000,
                          instrument_floor_kb=9_000)
        self.assertEqual(got["recommend"], "marginal")
        self.assertEqual(got["share_kb"], round((800_000 - 27_000) / 16))
        self.assertLess(got["readings"]["marginal"]["n_star"],
                        got["readings"]["standalone"]["n_star"])

    def test_a_negative_marginal_cannot_decide_and_falls_back(self):
        got = pool.report(
            {1: 1_141_652, 2: 1_184_612, 4: 1_085_160}, 27_369, 701_864,
            instrument_floor_kb=44_344,
            spreads_kb={1: (1_133_260, 1_147_016), 4: (1_073_044, 1_098_056)})
        self.assertEqual(got["recommend"], "standalone")
        self.assertTrue(got["decided"]["provisional"])
        self.assertIn("negative", got["decided"]["caveat"])
        self.assertFalse(got["per_worker"]["marginal_claimable"])
        self.assertGreater(got["readings"]["standalone"]["K"], 3)

    def test_a_marginal_inside_the_spread_cannot_decide(self):
        got = pool.report(
            {1: 900_000, 2: 900_500, 4: 905_000}, 27_000, 800_000,
            spreads_kb={1: (890_000, 910_000), 4: (895_000, 915_000)})
        self.assertEqual(got["recommend"], "standalone")
        self.assertTrue(got["decided"]["provisional"])

    def test_the_floor_band_carries_both_ends(self):
        got = pool.report({1: 900_000, 2: 950_000, 4: 1_050_000}, 27_000, 800_000,
                          instrument_floor_kb=9_000)
        self.assertEqual(got["per_worker"]["floor_band_mb"], [6.8, 12.8])

    def test_the_spread_rides_beside_k(self):
        got = pool.report(
            {1: 900_000, 2: 950_000, 4: 1_050_000}, 27_000, 800_000,
            spreads_kb={1: (890_000, 910_000), 4: (1_040_000, 1_060_000)})
        self.assertEqual(got["readings"]["marginal"]["spread_kb"], 20_000)
        self.assertEqual(got["readings"]["marginal"]["spread_mb"], 19.531)


class StderrKeepTest(unittest.TestCase):
    def test_a_case_keeps_its_whole_stderr_when_asked(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        plan = {
            "name": "sk", "slug": "sk", "order": "sequential", "toolchain": "stable",
            "defaults": {"reps": 1, "warmup": 0, "timeout_s": 60},
            "cases": [{
                "group": "g", "variant": "v", "kind": "probe", "stderr_keep": True,
                "capture": 2000,
                "run": ["bash", "-c",
                        "printf 'head\\n' >&2; i=0; while [ $i -lt 200 ]; do "
                        "printf 'row %04d xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\\n' $i >&2; "
                        "i=$((i+1)); done; printf 'TAIL\\n' >&2"],
            }],
        }
        result, meta, rows = run_plan(plan, tmp)
        self.assertEqual(meta["status"], "completed")
        row = rows[0]
        self.assertIn("stderr_full_path", row)
        path = os.path.join(result.run.path, row["stderr_full_path"])
        text = open(path).read()
        self.assertIn("TAIL", text)
        self.assertGreater(len(text), 2000)
        self.assertIn("row 0199", text)

    def test_every_rep_keeps_its_own_whole_table(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        counter = os.path.join(tmp, "rep-count")
        # Two reps that print different boundaries. The second rep's table must
        # not overwrite the first's, and each rep's boundary must stay with it.
        row = stub(os.path.join(tmp, "table.sh"),
                   f'i=$(cat {counter} 2>/dev/null || echo 0)\n'
                   f'i=$((i+1))\n'
                   f'echo $i > {counter}\n'
                   'echo "time: {\\"pass\\":\\"codegen_crate\\",\\"time\\":0.1,'
                   '\\"rss_start\\":1024000,\\"rss_end\\":$(($i*1024000))}" >&2\n'
                   'echo "time: {\\"pass\\":\\"total\\",\\"time\\":0.2,'
                   '\\"rss_start\\":1024000,\\"rss_end\\":1024000}" >&2\n')
        result, _, rows = run_plan({"name": "reps", "slug": "reps", "order": "sequential",
                                    "toolchain": "stable",
                                    "defaults": {"reps": 2, "warmup": 0, "timeout_s": 60},
                                    "cases": [{"group": "t", "variant": "time_passes",
                                               "kind": "probe", "capture": 0,
                                               "run": [row]}]}, tmp)
        numbers = json.load(open(os.path.join(result.run.path, "numbers.json")))
        table = numbers["probes"]["time_passes_by_case"]["t/time_passes"]
        self.assertEqual(sorted(table["by_rep"]), ["1", "2"])
        self.assertEqual(table["by_rep"]["1"]["highest"]["rss_end_kb"], 1000)
        self.assertEqual(table["by_rep"]["2"]["highest"]["rss_end_kb"], 2000)
        for rep, kb in (("1", 1000), ("2", 2000)):
            path = os.path.join(result.run.path, table["by_rep"][rep]["stderr_full"])
            self.assertTrue(path.endswith(f"stderr_full_rep{rep}.txt"), path)
            self.assertIn(f'"rss_end":{kb * 1024}', open(path).read())
        # The last rep's rows stay at the top for the readers that want one table.
        self.assertEqual(table["rep"], 2)

    def test_the_series_gap_pairs_the_peak_with_its_own_rep(self):
        sys.path.insert(0, os.path.join(ROOT, "scripts"))
        import memory_tiers
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        os.makedirs(os.path.join(tmp, "rss"))
        with open(os.path.join(tmp, "rss", "t_time_passes_rep1.csv"), "w") as f:
            f.write("t_s,rss_kb,pss_kb\n1.0,4800000,1\n2.0,5000000,1\n")
        # Rep 1 is the widest tree and its own boundary is 4,000,000 kB. The last
        # parsed table (rep 2) reaches 4,500,000 kB, and reading that one instead
        # is exactly the cross-rep defect: it would report a 500,000 kB gap.
        rows = [{"rep": 0, "tree_rss_kb": 5000000, "rss_peak_at_s": 2.0,
                 "rss_series_path": "rss/t_time_passes_rep1.csv",
                 "rss_accounted_kb": 4000000},
                {"rep": 1, "tree_rss_kb": 4700000,
                 "rss_series_path": "rss/t_time_passes_rep2.csv",
                 "rss_accounted_kb": 4500000}]
        merged = [{"pass": "codegen_crate", "seconds": 1.0, "rss_start_kb": 3000000,
                   "rss_end_kb": 4500000}]
        by_rep = {
            "1": {"rep": 1, "count": 2, "stderr_full": "artifacts/t/stderr_full_rep1.txt",
                  "highest": {"pass": "codegen_crate", "rss_end_kb": 4000000},
                  "codegen_crate_rows": [{"seconds": 1.0,
                                          "rss_start_kb": 3000000,
                                          "rss_end_kb": 4000000}]},
            "2": {"rep": 2, "count": 1, "stderr_full": "artifacts/t/stderr_full_rep2.txt",
                  "highest": {"pass": "codegen_crate", "rss_end_kb": 4500000},
                  "codegen_crate_rows": merged},
        }
        numbers = {"probes": {"time_passes_by_case": {"t/time_passes": {
            "passes": merged, "count": 1, "rep": 2, "by_rep": by_rep}}}}
        got = memory_tiers._series(rows, numbers, "t", tmp)
        self.assertEqual(got["pairing"], "same_rep")
        self.assertEqual(got["rep"], 1)
        self.assertEqual(got["gap_kb"], 1000000)
        self.assertEqual(got["gap_pct"], 20.0)
        self.assertTrue(got["boundary_matches_row"])
        # One `codegen_crate` row in this rep's table, read from the renamed probe
        # key: the field is the single-row count (D-17), never the map's four.
        self.assertEqual(got["codegen_crate_rows_in_table"], 1)
        self.assertEqual(got["table_path"], "artifacts/t/stderr_full_rep1.txt")
        # The window above the boundary is read from the same rep's series: both
        # of its kept samples sit above that rep's own 4,000,000 kB boundary.
        self.assertEqual(got["above_boundary"]["samples"], 2)
        # Every rep's pair rides in the artifact, so the spread is not left to
        # whichever rep the widest peak picked.
        self.assertEqual([(p["rep"], p["gap_kb"]) for p in got["reps"]],
                         [(2, 200000), (1, 1000000)])

    def test_every_rep_reports_its_own_gap_not_one_sample(self):
        sys.path.insert(0, os.path.join(ROOT, "scripts"))
        import memory_tiers
        rows = [{"group": "t", "variant": "time_passes", "rep": 0,
                 "tree_rss_kb": 1000, "rss_accounted_kb": 900},
                {"group": "t", "variant": "time_passes", "rep": 1,
                 "tree_rss_kb": 1004, "rss_accounted_kb": 1004},
                {"group": "t", "variant": "rlib", "rep": 0,
                 "tree_rss_kb": 999, "rss_accounted_kb": 1}]
        got = memory_tiers._gap_by_rep(rows, "t")
        # Sorted by gap: the second rep's boundary reaches its own peak, the
        # first rep's is 100 kB short. One of those is not "the" gap.
        self.assertEqual([r["gap_kb"] for r in got], [0, 100])
        self.assertEqual([r["rep"] for r in got], [2, 1])
        self.assertEqual(got[1]["gap_pct"], 10.0)

    def test_the_series_says_so_when_the_two_halves_are_not_one_rep(self):
        sys.path.insert(0, os.path.join(ROOT, "scripts"))
        import memory_tiers
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        rows = [{"rep": 0, "tree_rss_kb": 5000000, "rss_series_path": "rss/x.csv"}]
        numbers = {"probes": {"time_passes_by_case": {"t/time_passes": {
            "passes": [{"pass": "drop_ast", "seconds": 1.0, "rss_end_kb": 1050000}]}}}}
        got = memory_tiers._series(rows, numbers, "t", tmp)
        # A run from before the per-rep tables kept one table for the case; its
        # gap crosses reps and is labelled as one rather than read as same-rep.
        self.assertEqual(got["pairing"], "merged_last_rep")
        self.assertIsNone(got["table_path"])

    def test_a_two_rung_ladder_says_it_is_a_sample_of_four(self):
        sys.path.insert(0, os.path.join(ROOT, "scripts"))
        import memory_tiers
        # The workflow hands a pull request `--tiers 10k,100k`; the artifact and the
        # job summary must then say two of four rungs, so a reader cannot take the
        # rows for the whole ladder. A full run says nothing about sampling.
        sample = memory_tiers._summary({
            "floor_kb": 26000, "ceiling_mb": 5500, "tiers": [], "failed": [],
            "ladder": {"requested": ["10k", "100k"], "of": ["10k", "100k", "500k", "1m"],
                       "partial": True}})
        self.assertIn("2 of 4 rungs", sample)
        self.assertIn("10k, 100k", sample)
        full = memory_tiers._summary({
            "floor_kb": 26000, "ceiling_mb": 5500, "tiers": [], "failed": [],
            "ladder": {"requested": ["10k", "100k", "500k", "1m"],
                       "of": ["10k", "100k", "500k", "1m"], "partial": False}})
        self.assertNotIn("rungs", full)

    def test_a_two_rung_ladder_says_it_is_a_sample_of_four(self):
        sys.path.insert(0, os.path.join(ROOT, "scripts"))
        import memory_tiers
        # The workflow hands a pull request `--tiers 10k,100k`; the artifact and the
        # job summary must then say two of four rungs, so a reader cannot take the
        # rows for the whole ladder.
        all4 = ["10k", "100k", "500k", "1m"]
        ladder = memory_tiers._ladder(["10k", "100k"], all4)
        self.assertEqual(ladder, {"requested": ["10k", "100k"], "of": all4, "partial": True})
        sample = memory_tiers._summary({
            "floor_kb": 26000, "ceiling_mb": 5500, "tiers": [], "failed": [], "ladder": ladder})
        self.assertIn("2 of 4 rungs", sample)
        self.assertIn("10k, 100k", sample)
        full = memory_tiers._summary({
            "floor_kb": 26000, "ceiling_mb": 5500, "tiers": [], "failed": [],
            "ladder": memory_tiers._ladder(None, all4)})
        self.assertNotIn("rungs", full)

    def test_the_ladder_record_is_the_set_named_not_the_order_typed(self):
        sys.path.insert(0, os.path.join(ROOT, "scripts"))
        import memory_tiers
        all4 = ["10k", "100k", "500k", "1m"]
        # Every rung, typed backwards, is still the whole ladder: comparing the
        # typed list called it "4 of 4 rungs", which is a fraction of itself.
        self.assertFalse(memory_tiers._ladder(["1m", "500k", "100k", "10k"], all4)["partial"])
        # A duplicate is not a fifth rung, and the record keeps the fixture's order
        # because that is the order the ladder was climbed in.
        dup = memory_tiers._ladder(["100k", "100k", "10k"], all4)
        self.assertEqual(dup, {"requested": ["10k", "100k"], "of": all4, "partial": True})
        self.assertEqual(memory_tiers._ladder(None, all4),
                         {"requested": all4, "of": all4, "partial": False})

    def test_naming_no_rung_is_bad_input_not_a_run_of_nothing(self):
        sys.path.insert(0, os.path.join(ROOT, "scripts"))
        import memory_tiers
        # `--tiers ,` used to be a ladder over zero rows that exited 0 — a gate
        # passing on an empty plan. It has to be exit 2, with one JSON object and
        # the error inside it.
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        with self.assertRaises(SystemExit) as raised:
            memory_tiers.main(["--tiers", ",", "--out", tmp])
        self.assertEqual(raised.exception.code, 2)
        with open(os.path.join(tmp, "gate.json")) as f:
            self.assertIn("named no rung", json.load(f)["error"])

    def test_a_time_passes_probe_keeps_its_table_without_being_asked(self):
        base = {"run": ["rustc", "-Z", "time-passes", "x.rs"], "kind": "probe"}
        self.assertTrue(cases_mod.Case(dict(base, variant="time_passes"), 0).stderr_keep)
        self.assertTrue(cases_mod.Case(dict(base, variant="time_passes-opt0"), 0).stderr_keep)
        off = cases_mod.Case(dict(base, variant="time_passes", stderr_keep=False), 0)
        self.assertFalse(off.stderr_keep)

    def test_the_costs_10x_plan_carries_the_pool_and_the_500k_series(self):
        p = plan_mod.load("costs-10x", ROOT)
        cases = {c.id: c for c in p.cases}
        for w in (1, 2, 4):
            self.assertIn(f"100k/pool-w{w}", cases)
            self.assertIn(f"threads={w}", cases[f"100k/pool-w{w}"].run_cmd)
            self.assertIn("codegen-units=16", cases[f"100k/pool-w{w}"].run_cmd)
        self.assertEqual(cases["100k/pool-floor"].run_cmd, ["/bin/true"])
        self.assertGreater(cases["500k/time_passes"].rss_keep, 0)
        # The 100k table is kept whole as well: the 4 MB capture once reached
        # `codegen_crate` by luck, and what is knowable must not depend on that.
        for tier in ("10k", "100k", "500k"):
            self.assertTrue(cases[f"{tier}/time_passes"].stderr_keep, tier)

    def test_a_case_keeps_its_rss_series_only_when_asked(self):
        off = cases_mod.Case({"run": ["/bin/true"], "kind": "cmd", "reps": 1,
                              "timeout_s": 60}, 0)
        self.assertEqual(off.rss_keep, 0)
        on = cases_mod.Case({"run": ["/bin/true"], "kind": "cmd", "reps": 1,
                             "timeout_s": 60, "rss_keep": 64}, 0)
        self.assertEqual(on.rss_keep, 64)
        self.assertEqual(on.describe()["rss_keep"], 64)


def smp_module():
    from harness.core import sampler as smp
    return smp


class TheBlocksEntered(unittest.TestCase):
    """A text row is charged in 64 kB windows, so a row counts the windows it entered.

    A file-backed fault maps up to 64 kB around itself (measured on this host: one page
    touched takes the mapping's Rss up 64 kB, four runs out of four, and `MADV_RANDOM`
    does not change it). `smaps` reports bytes per mapping and cannot say how many of
    those windows the pages landed in, so the count comes from the process's own page
    tables; the kernel's fault counter beside it is the number of *entries*, since the
    pages a fault maps around itself do not each add one.
    """

    @staticmethod
    def _self_faults():
        with open("/proc/self/stat") as f:
            text = f.read()
        tail = text[text.rfind(")") + 2:].split()
        return int(tail[7]), int(tail[9])

    def test_faults_come_from_the_process_own_stat(self):
        from harness.core import sampler as smp
        # Bracketed, not equal: this process keeps faulting between the two reads, so an
        # exact comparison is a race that passes on a quiet host and fails on a busy one.
        # A wrong field (cminflt is 0, flags is small) lands outside the bracket.
        before = self._self_faults()
        got = smp.proc_stat_faults(os.getpid())
        after = self._self_faults()
        self.assertLessEqual(before[0], got["minflt"], "no fewer faults than before the call")
        self.assertLessEqual(got["minflt"], after[0], "no more than after it")
        self.assertLessEqual(before[1], got["majflt"])
        self.assertLessEqual(got["majflt"], after[1])
        self.assertEqual(smp.proc_stat_faults(2 ** 22), {}, "a process that is not there is null")

    def test_the_image_is_counted_in_pages_and_windows(self):
        from harness.core import sampler as smp
        img = smp.image_pages(os.getpid())
        if not img:
            self.skipTest("an unmeasurable host: the kernel refused /proc/self/pagemap for this "
                          "process, so the image count was never taken (null, never zero)")
        if not img["own_image_pages"] or not img["own_text_pages"]:
            # The reading is empty, which is either a regression or a kernel that
            # reclaimed this process's text while it waited for a core. Nothing in the
            # count separates the two, so the host is asked whether it has an excuse:
            # on a quiet one it has none, and the assertions below fail for real.
            why = host.empty_reading("the page tables of this process hold no resident page of its "
                               "own image")
            if why:
                self.skipTest(why)
        self.assertEqual(img["block_kb"], smp.BLOCK_KB)
        self.assertGreater(img["own_image_pages"], 0, "this process has its image mapped")
        self.assertGreater(img["own_text_pages"], 0, "and some of it is executable")
        self.assertLessEqual(img["own_image_blocks"], img["own_image_pages"],
                             "a window holds at least one page")
        self.assertLessEqual(img["own_text_blocks"], img["own_text_pages"])
        per_block = smp.BLOCK_KB // img["page_kb"]
        self.assertGreaterEqual(img["own_image_blocks"],
                               -(-img["own_image_pages"] // per_block) // 2,
                               "pages cannot be in half as many windows as a packed run")

    def test_an_image_replaced_on_disk_is_still_the_image_the_walk_counts(self):
        """A test runner upgrades an interpreter under a live process, and one did.

        `maps` names a replaced image `/path/to/exe (deleted)` while `/proc/<pid>/exe`
        still reads `/path/to/exe`, so comparing the two literally found no mapping and
        returned a page count of zero for a process whose text was entirely resident --
        a measurement that reads as "this process has no image", which is exactly the
        red `test_the_image_is_counted_in_pages_and_windows` reports. The copy is what
        makes this a host fact a test can produce: replace and unlink it under the
        child and the count must be the same as the live one.
        """
        from harness.core import sampler as smp
        source = smp.exe_link(os.getpid()).split(smp.DELETED)[0]
        if not os.path.exists(source):
            self.skipTest(f"this process is running {source}, which is not on disk to copy")
        root = tempfile.mkdtemp(prefix="busty-replaced-")
        self.addCleanup(shutil.rmtree, root, True)
        copy = os.path.join(root, "interpreter")
        shutil.copy(source, copy)
        child = subprocess.Popen([copy, "-c", "import time; time.sleep(60)"])
        self.addCleanup(child.wait)
        self.addCleanup(child.kill)
        for _ in range(100):
            if smp.exe_link(child.pid):
                break
            time.sleep(0.02)
        # The child's own start-up faults are not the property under test, so it is
        # given a moment to reach a steady resident set before the live reading.
        time.sleep(0.5)
        live = smp.image_pages(child.pid)
        self.assertGreater(live["own_text_pages"], 0, "the live image is counted")
        os.unlink(copy)
        time.sleep(0.1)
        self.assertTrue(smp.exe_link(child.pid).endswith(smp.DELETED),
                        "the child is not running an image its own maps can no longer name")
        replaced = smp.image_pages(child.pid)
        self.assertGreaterEqual(replaced["own_image_pages"], live["own_image_pages"],
                                "a replaced image is the same image, and its pages are its own")
        self.assertGreater(replaced["own_text_pages"], 0, "the text is resident, not deleted")

    def test_blocks_are_read_at_each_new_resident_peak(self):
        from harness.core import sampler as smp
        import time
        sampler = smp.HwmSampler(os.getpid())
        sampler.opened = True
        sampler.opened_at = time.perf_counter() - 1.0
        hwms = iter([100, 200, 200, 300])
        sampler.read = lambda pid: next(hwms)
        rss = iter([90, 180, 175, 290])
        sampler.read_rss = lambda pid: next(rss)
        rolls = iter([{"Rss": 90}, {"Rss": 180}, {"Rss": 290}])
        sampler.read_rollup = lambda pid: next(rolls)
        sampler.read_classes = lambda pid: {}
        reads = []
        sampler.read_blocks = lambda pid: reads.append(pid) or {"own_text_blocks": len(reads)}
        faults = iter([{"minflt": 10}, {"minflt": 20}, {"minflt": 30}])
        sampler.read_faults = lambda pid: next(faults)
        for _ in range(4):
            sampler.sample()
        self.assertEqual(len(reads), 3, "one window count per new resident maximum")
        self.assertEqual(sampler.blocks["own_text_blocks"], 3)
        self.assertEqual(sampler.faults["minflt"], 30, "the last freeze carries the count")


class AnUnmeasurableHost(unittest.TestCase):
    """A reading the machine did not produce is refused by name, never asserted on.

    The two directions are the whole point: a refusal that fires on a quiet host is a
    test that asserts nothing, and an assertion on a busy host is a red that names the
    tree for the box's load. `host.noise()` is the instrument both sides read, so this
    hands it the two shapes it returns rather than waiting for a load to happen.
    """

    QUIET = {"level": "quiet", "claimable": True, "threshold": 0.5,
             "load": {"load1": 0.2, "load5": 0.2, "load15": 0.2, "threads": 4, "normalized": 0.05},
             "flags": []}
    BUSY = {"level": "busy", "claimable": False, "threshold": 0.5,
            "load": {"load1": 12.4, "load5": 9.0, "load15": 4.1, "threads": 4, "normalized": 3.1},
            "flags": ["load 12.4 on 4 threads (3.1x); other work is running"]}

    def test_a_quiet_host_has_no_excuse_for_an_empty_reading(self):
        self.assertEqual(host.empty_reading("no resident text", noise_now=self.QUIET), "",
                         "a quiet box still fails the assertion, which is what keeps it a test")

    def test_a_busy_host_names_the_load_it_would_not_measure_under(self):
        why = host.empty_reading("no resident text", noise_now=self.BUSY)
        self.assertIn("an unmeasurable host", why)
        self.assertIn("no resident text", why, "the reading that came back empty is named")
        self.assertIn("load 12.4 on 4 threads", why, "the load is named")
        self.assertIn("3.1x", why)
        self.assertIn("over the 0.5x", why, "the bar it is over is named, not implied")

    def test_the_verdict_reads_the_host_it_is_running_on(self):
        # Not a stub: on whatever box this runs, the sentence and the box agree. A
        # refusal that fired on a quiet host would pass the two tests above and turn
        # every conversion into a skip.
        noise = host.noise()
        why = host.empty_reading("no resident text", noise_now=noise)
        self.assertEqual(bool(why), not noise["claimable"], noise)


class ThePageTablePeak(unittest.TestCase):
    """The bar's basis: `smaps_rollup`'s Rss at its highest, not the water mark.

    The two agree on a host that counts shared pages in both and differ by ~1.5 MB on
    a quiet 6.1 host, so the instrument publishes both and judges on this one. The
    rollup is read only while `VmHWM` is climbing: each read is a kernel walk of the
    process's mappings, and one per 1 ms tick would cost more than the compile.
    """

    def sampler(self, hwm_values, rollup_values=None, rss_values=None):
        from harness.core import sampler as smp
        import time
        sampler = smp.HwmSampler(os.getpid())
        sampler.opened = True
        sampler.opened_at = time.perf_counter() - 1.0
        values = iter(hwm_values)
        sampler.read = lambda pid: next(values)
        resident = iter(rss_values if rss_values is not None else hwm_values)
        sampler.read_rss = lambda pid: next(resident)
        rolls = iter(rollup_values if rollup_values is not None else [{}] * len(hwm_values))
        sampler.read_rollup = lambda pid: next(rolls)
        sampler.read_classes = lambda pid: {}
        for _ in hwm_values:
            sampler.sample()
        return sampler

    def test_the_rollup_is_read_at_each_new_resident_maximum(self):
        # Keyed on `VmRSS`, not on `VmHWM`: the water mark lags the resident set, and a
        # rollup read after the set has already fallen reports a peak that did not happen.
        sampler = self.sampler(
            [100, 200, 200, 300, 300], [{"Rss": 90}, {"Rss": 180}, {"Rss": 290}],
            rss_values=[90, 180, 175, 290, 280])
        self.assertEqual(sampler.peak, 300)
        self.assertEqual(sampler.rss_samples, 3, "one read per new resident maximum")
        self.assertEqual(sampler.rss_peak, 290)

    def test_the_highest_rollup_wins_not_the_last(self):
        sampler = self.sampler([100, 200, 300], [{"Rss": 250}, {"Rss": 120}, {"Rss": 80}],
                               rss_values=[100, 200, 300])
        self.assertEqual(sampler.rss_peak, 250, "a fall after the peak must not lower the peak")
        self.assertEqual(sampler.rss_detail, {"Rss": 250})

    def test_a_host_that_refuses_the_rollup_is_null_not_zero(self):
        sampler = self.sampler([100, 200], [{}, {}], rss_values=[100, 200])
        self.assertEqual(sampler.peak, 200)
        self.assertEqual(sampler.rss_samples, 0)
        self.assertEqual(sampler.rss_peak, 0, "zero with no samples is 'not measured' at the edge")

    def test_the_reference_is_read_frozen_not_sampled(self):
        """A sampled rollup undercounts a brief peak; the freeze is what makes it fair.

        Measured on `bench/hello`: rustc reads 69.7 MB sampled against 80.9 MB frozen, a
        13% undercount that turns a 10.18x row into a spurious 9.52x.
        """
        from harness.core import sampler as smp
        seen = {}

        class Child:
            def __init__(self):
                import subprocess
                self.proc = subprocess.Popen(["/bin/sleep", "5"])

        child = Child()
        try:
            smp.frozen_rollup(child.proc.pid, reader=lambda pid: seen.setdefault("read", pid) and {})
        finally:
            child.proc.kill()
            child.proc.wait()
        self.assertEqual(seen.get("read"), child.proc.pid, "the rollup was not read at all")

    def test_the_freeze_reports_a_process_that_is_already_gone(self):
        self.assertEqual(smp_module().frozen_rollup(2 ** 22), {},
                         "a vanished child is empty, not an exception")


if __name__ == "__main__":
    unittest.main()
