#!/usr/bin/env python3
"""The head-to-head harness's own tests: a stop is named, or it is a failure.

`scripts/head_to_head.py` has three ways to end an arm without a measurement, and
before this file they were two: "refused" covered both a compiler that said no and
a compiler that was killed before it could say anything. Master read that collapse
as a defect: at the 100k tier `bustc` was stopped at the 1800 s input wall with an
empty stderr and the row said `refused: no diagnostic`, which looks exactly like a
compiler that died silently (it was still compiling). The opposite fixes hang off
telling them apart -- a bigger wall, or a bug hunt -- so each one is pinned here
against a real child process, not a mocked record:

- a process killed by a signal from outside is named (`SIGKILL`), and the row is
  not reported as silence;
- this harness's own wall is a `timeout` row carrying the wall and the peak it had
  reached, never `refused`, and it does not poison the rungs after it;
- a crash signal (SIGSEGV here) is a failure, because a crash is not a refusal;
- a process that exits non-zero with an empty stderr is a failure -- the class the
  100k row was mistaken for, tested on its own, not just on that instance;
- a death that printed something that is not an error line is a failure and the
  text is quoted, because that is the shape a failed allocation leaves;
- a named refusal (`error[BUSTY002]`) still passes, so the gate did not simply
  become stricter about everything;
- the gate is wired into the lane every merge waits on.

  python3 scripts/test_head_to_head.py -v
"""

import contextlib
import io
import json
import os
import re
import sys
import tempfile
import textwrap
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
LANES = os.path.join(HERE, "gate_lanes.sh")
sys.path.insert(0, HERE)

import head_to_head as h2h  # noqa: E402
from harness.core import identity  # noqa: E402  (importable: h2h puts ROOT on the path)


def _write(directory, name, body, interpreter="/bin/sh"):
    path = os.path.join(directory, name)
    with open(path, "w") as f:
        f.write("#!%s\n%s" % (interpreter, textwrap.dedent(body)))
    os.chmod(path, 0o755)
    return path


def _python(directory, name, body):
    """A fake compiler that is a Python process, so its peak is a real few MB."""
    return _write(directory, name, body, interpreter="/usr/bin/env python3")


def _fake_rustc(directory, name, version, body="sleep 0.2\n"):
    """A fake compiler that answers `-vV` like a rustc, so the resolver can name it.

    `resolve_rustc` refuses a binary whose `-vV` prints nothing -- that is how it says
    "this is not the compiler you asked for" -- so a reference stand-in has to speak
    that one flag and then behave like the arm it stands in for.
    """
    return _write(directory, name,
                  'if [ "$1" = "-vV" ]; then\n'
                  '  printf "rustc %s (deadbeef 2026-01-01)\\nbinary: rustc\\n'
                  'host: x86_64-unknown-linux-gnu\\n"\n'
                  '  exit 0\n'
                  'fi\n'
                  '%s' % (version, body), interpreter="/bin/bash")


def _case(directory, tag):
    """The minimum an entry needs for `measure` to run it twice through both arms."""
    src = os.path.join(directory, tag)
    os.makedirs(os.path.join(src, "src"), exist_ok=True)
    path = os.path.join(src, "src", "lib.rs")
    with open(path, "w") as f:
        f.write("pub fn probe(v: u64) -> u64 { v }\n")
    return {"name": tag, "kind": "portable", "label": tag, "lines": 1, "files": 1,
            "dir": src, "path": path, "sha256": "0" * 64, "edition": "2024"}


class StopClassification(unittest.TestCase):
    """Everything here runs a real child: sweep -> measure -> gate, then the render."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp = self._tmp.name
        self.out = os.path.join(self.tmp, "out")
        # The reference arm is a fake, and a Python one is unreadable by
        # construction: `HwmSampler._opened` opens its gate only when the child's
        # `/proc/<pid>/exe` differs from the harness's own, and this harness is
        # Python -- so a Python fake shares the parent's identity and is never read,
        # however long it lives. Hence a shell, and `bash` rather than `sh`: the
        # sampled peak has to clear `MIN_PEAK_KB` with room to spare (`bash` +
        # `sleep 0.2` reads 3,212-3,340 kB here; `sh` reads 1,076-1,084 kB, 5% over
        # a 1,024 kB floor), and the sleep has to outlive the sampler's 1 ms cadence
        # or no reading is taken at all.
        self.ok = _write(self.tmp, "ok", "sleep 0.2\n", interpreter="/bin/bash")

    def tearDown(self):
        self._tmp.cleanup()

    def measure(self, entries, bustc, reps=2, timeout=30.0):
        return h2h.measure(entries, bustc, reps, 0, self.out, timeout, 0, None,
                           rustc=self.ok)

    def text_of(self, rows):
        return h2h._text({"rows": rows, "summary": h2h.summary_of(rows)})

    def test_a_silent_exit_is_a_failure_not_a_refusal(self):
        """The class the 100k row was mistaken for: exit 1, nothing on stderr."""
        bustc = _write(self.tmp, "silent", "exit 1\n")
        rows = self.measure([_case(self.tmp, "silent-case")], bustc)
        self.assertEqual(rows[0]["status"], "refused")
        self.assertIsNone(rows[0]["refused"]["first_error"])
        self.assertEqual(rows[0]["refused"]["stderr_bytes"], 0)
        problems = h2h.gate(rows)
        self.assertTrue(any("dies silently" in p for p in problems), problems)

    def test_a_kill_from_outside_is_named_and_is_not_reported_as_silence(self):
        bustc = _write(self.tmp, "killed", "kill -9 $$\n")
        rows = self.measure([_case(self.tmp, "killed-case")], bustc, reps=1)
        stop = rows[0]["refused"]
        self.assertEqual(rows[0]["status"], "refused")
        self.assertEqual(stop["exit"], -9)
        self.assertEqual(stop["signal"], "SIGKILL")
        self.assertEqual(stop["stderr_bytes"], 0)
        # The kernel's word is the diagnostic: an outside kill is named, not silent.
        self.assertEqual(h2h.gate(rows), [])
        self.assertIn("SIGKILL", self.text_of(rows))

    def test_a_crash_signal_is_a_failure(self):
        bustc = _python(self.tmp, "crash",
                        "import os, signal\nos.kill(os.getpid(), signal.SIGSEGV)\n")
        rows = self.measure([_case(self.tmp, "crash-case")], bustc, reps=1)
        self.assertEqual(rows[0]["refused"]["signal"], "SIGSEGV")
        problems = h2h.gate(rows)
        self.assertTrue(any("SIGSEGV" in p and "crash" in p for p in problems), problems)

    def test_a_death_with_only_non_error_text_is_a_failure_and_is_quoted(self):
        """An allocation failure prints a line the error regex does not match."""
        bustc = _write(self.tmp, "alloc",
                       "printf 'memory allocation of 32 bytes failed\\n' >&2\nexit 101\n")
        rows = self.measure([_case(self.tmp, "alloc-case")], bustc, reps=1)
        problems = h2h.gate(rows)
        self.assertTrue(any("memory allocation of 32 bytes failed" in p for p in problems),
                        problems)

    def test_the_harness_wall_is_a_named_timeout(self):
        bustc = _write(self.tmp, "slow", "sleep 30\n")
        rows = self.measure([_case(self.tmp, "slow-case")], bustc, reps=1, timeout=1.0)
        row = rows[0]
        self.assertEqual(row["status"], "timeout")
        self.assertTrue(row["timeout"]["timed_out"])
        self.assertGreaterEqual(row["timeout"]["wall_ms"], 1000)
        self.assertIsNotNone(row["timeout"]["peak_before_timeout_mb"])
        self.assertIsNone(row["ratio"])
        self.assertTrue(row["arms"]["bustc"]["partial"])
        # A named wall is a diagnostic, so the lane stays green and says why.
        self.assertEqual(h2h.gate(rows), [])
        text = self.text_of(rows)
        self.assertIn("input wall", text)
        self.assertNotIn("no diagnostic", text)
        self.assertIn("timeout", h2h.render({"rows": rows, "summary": h2h.summary_of(rows)}))

    def test_a_timeout_does_not_poison_the_rows_after_it(self):
        # The fast arm has to outlive the sampler's cadence. A shell that exits in
        # a millisecond is often gone before its `VmHWM` can be read at all, and
        # then the row is not a measurement -- which is a different test (below).
        # This one is about the timeout on the row above it, so its fake compiler
        # has to be a process the instrument can actually see.
        bustc = _write(self.tmp, "case-by-case",
                       'case "$*" in *slow*) sleep 30;; *) sleep 0.02;; esac\nexit 0\n')
        entries = [_case(self.tmp, "slow"), _case(self.tmp, "fast")]
        rows = h2h.measure(entries, bustc, 2, 0, self.out, 1.0, 0, None, rustc=self.ok)
        self.assertEqual([r["status"] for r in rows], ["timeout", "measured"])
        self.assertEqual(h2h.gate(rows), [])
        self.assertIsNotNone(rows[1]["arms"]["bustc"]["median_mb"])

    def test_a_named_refusal_still_passes(self):
        bustc = _write(self.tmp, "refuse",
                       "printf 'error[BUSTY002]: a construct this compiler does not "
                       "read\\n' >&2\nexit 1\n")
        rows = self.measure([_case(self.tmp, "refuse-case")], bustc, reps=1)
        self.assertEqual(rows[0]["refused"]["busty_codes"], ["BUSTY002"])
        self.assertEqual(h2h.gate(rows), [])

    def test_no_time_ratio_leaves_the_instrument(self):
        """A measured row carries the arms' own milliseconds and no ratio of them.

        The sampler reads the peak by stopping the child, so the elapsed time it records
        is the compile plus the stops: on `tier:10k` one medium box that is 740 ms plain
        against 1,742-2,308 ms here. A ratio of those numbers is a claim about page-table
        size, and it read 1.645x where a timer read 0.904x -- so both time fields are
        refusals that name the freeze and the arms keep the raw readings.
        """
        rows = self.measure([_case(self.tmp, "time-case")], self.ok)
        row = rows[0]
        self.assertEqual(row["status"], "measured")
        for key in ("wall_ratio", "cpu_ratio"):
            field = row[key]
            self.assertIsNone(field["value"], field)
            self.assertFalse(field["claimable"])
            self.assertEqual(field["publishing"], "refused")
            self.assertIn("freezes the child", field["refused"])
        self.assertTrue(row["arms"]["bustc"]["wall_ms"], "the raw reading stays on the arm")
        self.assertTrue(row["arms"]["rustc"]["wall_median_ms"])
        self.assertFalse(h2h.summary_of(rows)["time_published"])
        text = self.text_of(rows)
        self.assertIn("cpu/wall: not published", text)
        self.assertNotIn("cpu 1.0", text)

    def test_a_rep_with_no_page_reading_fails_the_run(self):
        """A narrower sample is a failed measurement, not a smaller one.

        The bar is judged on the page-table peak, and that is the reading a rep can lose.
        A ratio over the reps that did land reads a number the run cannot stand behind --
        on `tier:10k` the old band left `own_ratio` refusing while the tree ratio read
        17.6x -- so one lost reading fails the run instead.
        """
        rows = self.measure([_case(self.tmp, "gap-case")], self.ok)
        self.assertEqual(rows[0]["status"], "measured")
        self.assertEqual(rows[0]["arms"]["rustc"]["process_rss_missing_reps"], 0)
        rows[0]["arms"]["rustc"]["process_rss_missing_reps"] = 1
        problems = h2h.gate(rows)
        self.assertTrue(any("narrower sample" in p for p in problems), problems)
        self.assertTrue(any("failed measurement" in p for p in problems), problems)

    def test_an_empty_plan_is_a_failure(self):
        self.assertEqual(h2h.gate([]), ["no input resolved: nothing was measured"])

    def test_shell_style_exit_codes_are_not_signals(self):
        self.assertEqual(h2h._signal_name(-9), "SIGKILL")
        self.assertEqual(h2h._signal_name(-15), "SIGTERM")
        self.assertIsNone(h2h._signal_name(137))  # 128 + 9, a status a shell reported
        self.assertIsNone(h2h._signal_name(1))
        self.assertIsNone(h2h._signal_name(None))

    def test_only_a_measurement_maps_to_measured(self):
        """`shape_peak` and `retention_probe` had their own maps, both defaulting
        an unknown outcome to `measured`, so a rung stopped at the wall went into
        their slopes with a partial peak."""
        self.assertEqual(h2h.status_of("measured"), "measured")
        self.assertEqual(h2h.status_of("timeout"), "timeout")
        for outcome in ("refused", "failed", "budget", "timed_out", None, ""):
            self.assertNotEqual(h2h.status_of(outcome), "measured", outcome)

    def test_a_row_that_read_no_compiler_peak_is_not_a_measurement(self):
        """A row whose peak is the harness's own size is not a measurement.

        The row is built, not measured. A stub compiler that exits 0 does leave
        `process_hwm_kb` empty, but a process that lives a millisecond is read at
        4 kB or at 780 kB or not at all, so a live stub cannot say which of the
        gate's two faults it will earn -- and a test that reads a sampled number to
        choose its own expected branch is racing its own instrument. `gate` is pure
        over the row, so the row is the input.

        `peak_kb` here is what the check saw before this fix, and passed:
        `process_peak_kb` falls back to `ru_maxrss`, whose floor is this harness's
        resident set at `fork` -- 13,924 kB for a compiler that did nothing.
        """
        def arm(own, reported):
            return {"reps": len(own), "exits": [0] * len(own), "peak_kb": reported,
                    "process_hwm_kb": own, "process_peak_kb": reported}
        row = {"input": "stub-case", "status": "measured",
               "arms": {"rustc": arm([78000, 80100], [78000, 80100]),
                        "bustc": arm([None, None], [13924, 13944])}}
        # The old check's only input, and why it passed a compiler that did nothing.
        self.assertGreaterEqual(min(row["arms"]["bustc"]["peak_kb"]), h2h.MIN_PEAK_KB)
        problems = h2h.gate([row])
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("bustc", problems[0])
        # Exit 0 is a compiler that ran: the row is unmeasured, it did not "not run".
        self.assertIn("not a measurement", problems[0])
        self.assertIn("exits [0, 0]", problems[0])
        self.assertNotIn("did not run", problems[0])
        self.assertNotIn("under the %d kB floor" % h2h.MIN_PEAK_KB, problems[0])

    def test_each_peak_fault_is_named_from_a_recorded_stream(self):
        """The classifier's two peak faults, fed as a recorded stream, one row each.

        `gate` is pure over the row, so the row is the input. A live stub that
        exits 0 in under a millisecond is read at 4 kB, at 780 kB or not at all
        depending on when the 1 ms sampler looked, so a test that runs the stub and
        then asserts *which* fault it earned is racing its own instrument. This one
        did, and it cost a pull request a merge slot on a busy runner: the stub
        outlived the peak floor, `gate` correctly found nothing, and the assertion
        read `AssertionError: 0 != 1 : []`. The two entries below are what those
        samplings look like once recorded.
        """
        def arm(own, reported):
            return {"reps": len(own), "exits": [0] * len(own), "peak_kb": reported,
                    "process_hwm_kb": own, "process_peak_kb": reported}

        stream = [
            # Gone before any rep could read it: only `ru_maxrss` at fork survives,
            # which is always above the floor and can never show a compile happened.
            ("nothing read", [None, None], [13924, 13944], "not a measurement"),
            # Read inside its own loader window: a dash before its text was mapped.
            ("read too early", [4, 1016], [78000, 80100],
             "under the %d kB floor" % h2h.MIN_PEAK_KB),
        ]
        for name, own, reported, expected in stream:
            with self.subTest(name):
                row = {"input": "stub-case", "status": "measured",
                       "arms": {"rustc": arm([78000, 80100], [78000, 80100]),
                                "bustc": arm(own, reported)}}
                problems = [p for p in h2h.gate([row]) if "bustc" in p]
                self.assertEqual(len(problems), 1, problems)
                self.assertIn(expected, problems[0])

    def test_a_live_stub_reaches_the_gate_without_pinning_which_fault(self):
        """The sampling path end to end, asserting only what cannot race.

        The live case may earn either peak fault, or none on a box that is busy
        enough for the stub to outlive the floor. What is not a race: the row comes
        out `measured`, both exits are 0, and `gate` returns verdicts over it rather
        than raising. Anything stronger would be the defect this pair replaced.
        """
        stub = _write(self.tmp, "stub-live", "exit 0\n")
        rows = self.measure([_case(self.tmp, "stub-live-case")], stub)
        self.assertEqual(rows[0]["status"], "measured")
        self.assertEqual(rows[0]["arms"]["bustc"]["exits"], [0, 0])
        self.assertTrue(rows[0]["arms"]["bustc"]["peak_kb"],
                        "the run recorded a peak, measured or sampled")
        verdict = h2h.gate(rows)
        self.assertIsInstance(verdict, list)
        for problem in verdict:
            self.assertIsInstance(problem, str)
            self.assertIn("stub-live", problem)

    def test_a_compiler_that_cannot_run_is_not_a_measurement(self):
        rows = self.measure([_case(self.tmp, "missing-case")],
                            os.path.join(self.tmp, "no-such-bustc"), reps=1)
        self.assertNotEqual(rows[0]["status"], "measured")
        problems = h2h.gate(rows)
        self.assertTrue(any("exec failed" in p for p in problems), problems)

    def test_a_peak_read_inside_the_loader_window_is_not_a_measurement(self):
        """4 kB is a dash sampled before its own text was mapped, not a compiler.

        Built by hand because it is the sampler's race, not a program: a process
        that lives a millisecond is read at 4 kB or not at all.
        """
        def arm(own):
            return {"reps": len(own), "exits": [0] * len(own), "peak_kb": own,
                    "process_hwm_kb": own, "process_peak_kb": own}
        row = {"input": "loader-case", "status": "measured",
               "arms": {"rustc": arm([9000, 9100]), "bustc": arm([4, 1016])}}
        problems = h2h.gate([row])
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("under the %d kB floor" % h2h.MIN_PEAK_KB, problems[0])
        self.assertIn("read before it finished starting", problems[0])
        self.assertNotIn("did not run", problems[0])
        self.assertNotIn("none of the", problems[0])
        # One rep was read in the loader window and the other measured 1,016 kB:
        # the row reports a median of its reps, so the dirty rep still fails it.
        self.assertIn("1016", problems[0])


def _rung(lines, rustc_tree, bustc_tree, rustc_process, bustc_process):
    """One measured rung, with the peaks the two bases report.

    The numbers are the shapes the CI memory lane produced once the sampler
    started walking every thread's children: `llc` is a real resident set, so
    bustc's whole tree is above rustc's at three of the four rungs while its own
    `VmHWM` stays below. Both are honest measurements of different things.
    """
    ratio = h2h.ratio_of([rustc_tree, rustc_tree - 40], [bustc_tree, bustc_tree - 40])
    own = h2h.ratio_of([rustc_process, rustc_process - 40], [bustc_process, bustc_process - 40])
    return {
        "input": "portable:%x" % lines, "lines": lines, "status": "measured",
        "basis": "tree", "ratio": ratio, "own_ratio": own,
        "ten_x": h2h._bar(own), "tree_ten_x": h2h._bar(ratio),
        "arms": {
            "rustc": {"median_kb": rustc_tree, "process_peak_kb": [rustc_process] * 2,
                      "tree_peak_kb": [rustc_tree] * 2},
            "bustc": {"median_kb": bustc_tree, "process_peak_kb": [bustc_process] * 2,
                      "tree_peak_kb": [bustc_tree] * 2},
        },
    }


def _ladder():
    """The CI ladder's shape: 0.54x, 0.69x, 0.79x on the tree, 1.06x at 50k."""
    return [_rung(2110, 83800, 156200, 82000, 98000),
            _rung(10540, 115600, 168300, 113000, 110000),
            _rung(21068, 144900, 183300, 142000, 125000),
            _rung(52735, 244200, 230300, 240000, 172000)]


class TimeIsMeasuredLikeMemory(unittest.TestCase):
    """The two time bases, priced the same way as the two memory bases.

    `own` is the compiler process's own CPU (all its threads, none of its children) and
    `whole tree` is spawn-to-exit, which carries a linker on a rung that links. Both are
    paired ratios with the same noise floor, and a refusal has to say which quantity it
    is about -- a wall time is not a number of kilobytes.
    """

    def test_a_time_refusal_names_milliseconds(self):
        ratio = h2h.ratio_of([100.0, 100.2], [100.1, 100.0], unit="ms")
        self.assertFalse(ratio["claimable"])
        self.assertIn("ms", ratio["refused"])
        self.assertNotIn("kB", ratio["refused"])
        self.assertIn("noise_floor_ms", ratio)

    def test_a_memory_refusal_still_names_kilobytes(self):
        ratio = h2h.ratio_of([100000, 100040], [100010, 100000])
        self.assertIn("kB", ratio["refused"])
        self.assertIn("noise_floor_kb", ratio)

    def test_a_resolved_loss_in_time_says_time_not_peak(self):
        ratio = h2h.ratio_of([900.0, 910.0], [1100.0, 1120.0], unit="ms")
        self.assertFalse(ratio["claimable"])
        self.assertIn("bustc's time is", ratio["refused"])
        self.assertIn("ms", ratio["refused"])


class BinRungLabels(unittest.TestCase):
    """Two crates' entry points are both `main.rs`, so a bin rung is named for its
    directory. Two rows labelled `bin:main` are one rung measured twice as far as
    anything downstream can tell -- `check_bar.py` keys its record on this name."""

    def test_two_main_rs_in_different_directories_get_different_names(self):
        entries = h2h.bin_inputs([os.path.join(h2h.ROOT, "bench", "hello", "main.rs"),
                                  os.path.join(h2h.ROOT, "bench", "workload", "main.rs")])
        self.assertEqual([e["name"] for e in entries], ["bin:hello", "bin:workload"])
        self.assertEqual([e["label"] for e in entries], ["hello", "workload"])

    def test_a_known_spec_keeps_the_name_it_is_known_by(self):
        entries = h2h.bin_inputs(["hello"])
        self.assertEqual(entries[0]["name"], "bin:hello")

    def test_every_entry_point_in_bench_is_known_by_its_directory_name(self):
        # `check_bar.py` prices `bench/<name>/main.rs` by path for every crate it
        # finds, so a spec this script cannot resolve by name is a rung two
        # instruments disagree about: the bar prices it, `--bins` refuses it.
        bench = os.path.join(h2h.ROOT, "bench")
        expected = {name for name in os.listdir(bench)
                    if os.path.isfile(os.path.join(bench, name, "main.rs"))}
        self.assertEqual(expected - set(h2h.BIN_SOURCES), set())
        entries = h2h.bin_inputs(sorted(h2h.BIN_SOURCES))
        self.assertEqual(len(entries), len(h2h.BIN_SOURCES))


class BothDenominators(unittest.TestCase):
    """A memory ratio has two members, and the row now carries both, each named.

    The record's 9.19x at 444k lines is 9.209x against `rustc 1.96.1` and 8.977x against
    `rustc 1.100.1` -- one binary, one fixture, one session (BUST-857). The canonical
    reference is the bar's denominator and drives every ratio a reader already reads;
    the gate toolchain's reading of the same row rides beside it. Neither may overwrite
    the other, and a second reference that would not start cannot unsay the first.
    """

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp = self._tmp.name
        self.out = os.path.join(self.tmp, "out")

    def tearDown(self):
        self._tmp.cleanup()

    def _row(self):
        return {"status": "measured", "basis": "page",
                "arms": {"rustc": {"process_rss_observed": [80_000, 80_200]},
                         "bustc": {"process_rss_observed": [8_000, 8_100]}}}, None

    def test_both_references_are_recorded_and_the_canonical_one_drives_the_ratio(self):
        canonical = _fake_rustc(self.tmp, "ref-canonical", "1.96.1", "sleep 0.15\n")
        alt = _fake_rustc(self.tmp, "ref-alt", "1.100.1", "sleep 0.35\n")
        bustc = _write(self.tmp, "bustc-own", "sleep 0.05\n", interpreter="/bin/bash")
        rows = h2h.measure([_case(self.tmp, "both")], bustc, 2, 0, self.out, 30, 0, None,
                           rustc=canonical, alt=h2h.resolve_rustc(alt))
        row = rows[0]
        self.assertEqual(row["status"], "measured")
        # The canonical ratio is the one the canonical arms make, and the alt block
        # carries its own reference identity: two each, and neither borrowed.
        self.assertEqual(row["own_ratio"]["value"],
                         h2h.ratio_of(*h2h._peaks(row["arms"], "page"))["value"])
        self.assertEqual(row["alt"]["reference"]["version"], "1.100.1")
        self.assertEqual(row["alt"]["reference"]["md5"], h2h._md5_file(alt))
        self.assertIn("rustc 1.100.1", row["alt"]["reference"]["vV"])
        alt_arm = row["alt"]["arms"]["rustc"]
        self.assertEqual(alt_arm["reps"], 2)
        self.assertEqual(row["alt"]["own_ratio"]["value"],
                         h2h.ratio_of(alt_arm["process_rss_observed"],
                                      row["arms"]["bustc"]["process_rss_observed"])["value"])

    def test_the_alt_reading_is_its_own_number_and_never_writes_onto_the_row(self):
        row = {"status": "measured", "basis": "page",
               "arms": {"rustc": {"process_rss_observed": [80_000, 80_200]},
                        "bustc": {"process_rss_observed": [8_000, 8_100]}}}
        before = json.loads(json.dumps(row))
        runs = [{"exit": 0, "warm": False, "process_rss_kb": 20_000, "process_peak_kb": 20_000,
                 "tree_peak_kb": 20_000},
                {"exit": 0, "warm": False, "process_rss_kb": 20_100, "process_peak_kb": 20_100,
                 "tree_peak_kb": 20_100}]
        alt = h2h.alt_reading(runs, row, {"resolved": True, "path": "/x/rustc",
                                          "version": "1.100.1", "vV": "rustc 1.100.1"})
        self.assertEqual(row, before, "the alt reading wrote onto the canonical row")
        self.assertEqual(alt["own_ratio"]["value"],
                         h2h.ratio_of([20_000, 20_100], [8_000, 8_100])["value"])
        self.assertNotEqual(alt["own_ratio"]["value"], 10.0,
                            "the alt arm's own counts, not the canonical rustc's")
        self.assertEqual(alt["own_ratio"]["paired_reps"], 2)

    def test_an_alt_arm_that_did_not_measure_is_refused_without_invalidating_the_row(self):
        row, _ = self._row()
        before = json.loads(json.dumps(row))
        runs = [{"exit": 1, "warm": False, "timed_out": False,
                 "stderr": "error: unknown option `--edition 2024`\n",
                 "process_rss_kb": 4_000, "process_peak_kb": 4_000}]
        alt = h2h.alt_reading(runs, row, {"resolved": True, "path": "/x/rustc",
                                          "version": "1.100.1", "vV": "rustc 1.100.1"})
        self.assertIsNone(alt["own_ratio"])
        self.assertIsNone(alt["ratio"])
        self.assertIn("unknown option", alt["refused"])
        self.assertEqual(row, before, "a reference that did not measure wrote onto the row")

    def test_an_unresolved_reference_is_named_and_never_substituted(self):
        rec = h2h.resolve_rustc("0.0.0")
        self.assertFalse(rec["resolved"])
        self.assertIsNone(rec["path"])
        self.assertIn("0.0.0", rec["refused"],
                      "a channel nobody has must be named, and never quietly swapped for "
                      "the rustc that happens to be on PATH")
        row, _ = self._row()
        alt = h2h.alt_reading([], row, rec)
        self.assertIn("0.0.0", alt["refused"])

    def test_a_version_channel_resolves_to_the_binary_it_names(self):
        rec = h2h.resolve_rustc(os.path.join(self.tmp, "no-such-rustc"))
        self.assertFalse(rec["resolved"])
        self.assertIn("no file at", rec["refused"])

    def test_the_rendered_block_names_both_references(self):
        row = {"input": "bin:hello", "lines": 3, "status": "measured",
               "arms": {"rustc": {"median_mb": 120.0, "process_median_mb": 84.4,
                                  "process_rss_median_mb": 83.9},
                        "bustc": {"median_mb": 17.0, "process_median_mb": 7.1,
                                  "process_rss_median_mb": 6.9}},
               "own_ratio": {"value": 11.88, "range": [11.7, 12.0], "claimable": True,
                             "resolved": True},
               "ratio": {"value": 7.04, "claimable": True, "resolved": True},
               "alt": {"reference": {"version": "1.100.1"},
                       "arms": {"rustc": {}},
                       "own_ratio": {"value": 11.2, "claimable": True, "resolved": True}}}
        payload = {"rows": [row], "summary": h2h.summary_of([row]),
                   "bustc": {"path": "/tmp/bustc", "md5": "443b"},
                   "rustc": {"vV": "rustc 1.96.1 (31fca3adb 2026-06-26)\n"},
                   "reference": {"canonical": {"version": "1.96.1"},
                                 "alt": {"version": "1.100.1"}}}
        text = h2h.render(payload)
        header = [line for line in text.splitlines() if line.startswith("| input")][0]
        self.assertIn("ratio (own), rustc 1.96.1", header)
        self.assertIn("ratio (own), rustc 1.100.1", header)
        self.assertIn("the bar's denominator is **rustc 1.96.1**", text)
        line = [row for row in text.splitlines() if row.startswith("| bin:hello")][0]
        self.assertTrue(line.rstrip().endswith("**11.20x** |"), line)
        self.assertIn("alt 11.20x", h2h._text(payload))

    def test_the_help_names_what_the_second_arm_costs(self):
        """The lane's cost is raised, so the flag has to say so where it is read."""
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf), self.assertRaises(SystemExit):
            h2h.main(["--help"])
        help_text = " ".join(buf.getvalue().split())
        self.assertIn("--rustc-alt", help_text)
        self.assertIn("1.100.1", help_text)
        self.assertIn("one more rustc run per rep", help_text)
        self.assertIn("`bustc` is unchanged", help_text)

    def test_the_artifact_names_both_denominators_and_the_rows_carry_the_second(self):
        stub = _write(self.tmp, "stub-both", "sleep 0.08\n", interpreter="/bin/bash")
        canon = _fake_rustc(self.tmp, "canon", "1.96.1", "sleep 0.08\n")
        alt = _fake_rustc(self.tmp, "altref", "1.100.1", "sleep 0.08\n")
        out = os.path.join(self.tmp, "artifact")
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            with self.assertRaises(SystemExit):
                h2h.main(["--bustc", stub, "--bins", "hello", "--tiers", "", "--portable", "",
                          "--reps", "2", "--warmup", "0", "--out", out,
                          "--rustc", canon, "--rustc-alt", alt])
        payload = json.loads(buf.getvalue())
        self.assertEqual(payload["reference"]["canonical"]["version"], "1.96.1")
        self.assertEqual(payload["reference"]["alt"]["version"], "1.100.1")
        self.assertEqual(payload["reference"]["alt"]["md5"], h2h._md5_file(alt))
        self.assertEqual(payload["rustc"]["vV"].splitlines()[0],
                         "rustc 1.96.1 (deadbeef 2026-01-01)",
                         "the payload's `rustc` is the canonical reference, not the other one")
        self.assertEqual(payload["rows"][0]["alt"]["reference"]["version"], "1.100.1")


class ScalingFromMeasuredRungs(unittest.TestCase):
    """A slope is one arm against size; a ratio is the arms against each other.

    The fixed tree sampler made three of the CI ladder's four pairings resolve
    *against* bustc, and `scaling()` used to read that as "no slope": it filtered
    the rungs on `ratio.claimable` and refused with "fewer than two claimable
    rungs", leaving `slope_profiles.py` no fit and failing the memory lane. These
    pin the two claims apart and pin the refusal wording, so a resolved 72 MB
    difference can never be described as noise again.
    """

    def test_a_resolved_difference_against_bustc_is_not_called_noise(self):
        ratio = h2h.ratio_of([83800, 83760], [156200, 156160])
        self.assertLess(ratio["value"], 1.0)
        self.assertFalse(ratio["claimable"])
        self.assertTrue(ratio["resolved"])
        self.assertNotIn("inside the run-to-run floor", ratio["refused"])
        self.assertIn("above rustc's", ratio["refused"])

    def test_a_difference_inside_the_floor_is_still_called_noise(self):
        ratio = h2h.ratio_of([83800, 83820], [83810, 83790])
        self.assertFalse(ratio["claimable"])
        self.assertFalse(ratio["resolved"])
        self.assertIn("inside the run-to-run floor", ratio["refused"])

    def test_every_measured_rung_yields_a_slope_though_three_ratios_lost(self):
        block = h2h.scaling(_ladder())
        self.assertNotIn("refused", block)
        self.assertEqual(block["claimable_ratios"], 1)
        self.assertEqual(block["resolved_ratios"], len(block["series"]))
        self.assertIsNotNone(block["fits"]["bustc"]["marginal_kb_per_klines"])
        self.assertIsNotNone(block["fits"]["rustc"]["marginal_kb_per_klines"])

    def test_the_slope_is_fitted_on_each_arm_s_own_peak(self):
        block = h2h.scaling(_ladder())
        self.assertEqual(block["fits"]["bustc"]["basis"], "process_peak_kb (VmHWM)")
        self.assertEqual(block["tree_fits"]["bustc"]["basis"],
                         "tree_peak_kb (whole tree, 10 ms)")
        # The fixture's process peaks grow more slowly than its tree peaks, so a
        # fit that silently used the tree would state the wrong slope.
        self.assertNotEqual(block["fits"]["bustc"]["slope_kb_per_klines"],
                            block["tree_fits"]["bustc"]["slope_kb_per_klines"])
        series = block["series"][0]
        self.assertEqual(series["bustc_process_kb"], 98000)
        self.assertEqual(series["bustc_kb"], 156200)

    def test_a_rung_whose_ratio_lost_keeps_it_in_the_series(self):
        block = h2h.scaling(_ladder())
        unclaimable = [r for r in block["series"] if not r["ratio_claimable"]]
        self.assertEqual(len(unclaimable), 3)
        for row in unclaimable:
            self.assertIsNotNone(row["ratio"])
            self.assertTrue(row["ratio_resolved"])
            self.assertIn("above rustc's", row["ratio_refused"])

    def test_two_measured_rungs_are_not_enough_for_a_slope(self):
        block = h2h.scaling(_ladder()[:2])
        self.assertIn("fewer than three measured rungs", block["refused"])

    def test_a_resolved_loss_reads_as_missed_not_unmeasured(self):
        rows = _ladder()
        summary = h2h.summary_of(rows)
        self.assertEqual(summary["ten_x"], "missed")
        self.assertEqual(summary["resolved"], 4)
        self.assertEqual([r["ten_x"] for r in rows], ["missed"] * 4)

    def test_the_rendered_block_names_both_fits_and_claimability(self):
        rows = _ladder()
        text = h2h.render({"rows": rows, "summary": h2h.summary_of(rows),
                           "scaling": h2h.scaling(rows)})
        self.assertIn("resolved", text)
        self.assertIn("own peak (VmHWM)", text)
        self.assertIn("whole tree (10 ms sample)", text)


class TheRenderedRow(unittest.TestCase):
    """The cells beside a ratio are the quantity that ratio was taken from.

    The header said `rustc peak | bustc peak` and both cells carried the whole-tree
    median, so an own ratio sat beside two tree numbers: on 13 Dec a reader deciding
    whether `own 9.93x` straddled the bar saw tree peaks 1.5x the own ones, and the
    row's spread appeared not to bracket the value beside it.
    """

    def _payload(self):
        row = {"input": "bin:hello", "lines": 3, "status": "measured",
               "arms": {"rustc": {"median_mb": 120.0, "process_median_mb": 84.4,
                                  "process_rss_median_mb": 83.9},
                        "bustc": {"median_mb": 17.0, "process_median_mb": 7.1,
                                  "process_rss_median_mb": 6.9}},
               "own_ratio": {"value": 11.88, "range": [11.7, 12.0], "claimable": True,
                             "resolved": True},
               "ratio": {"value": 7.04, "claimable": True, "resolved": True}}
        return {"rows": [row], "summary": h2h.summary_of([row])}

    def test_an_own_ratio_is_printed_beside_the_own_peaks(self):
        text = h2h.render(self._payload())
        line = [row for row in text.splitlines() if row.startswith("| bin:hello")][0]
        cells = [cell.strip() for cell in line.strip("|").split("|")]
        self.assertEqual(cells[2], "83.9 MB / 84.4 MB",
                         "the own cells are the page peak with the water mark beside it")
        self.assertEqual(cells[3], "6.9 MB / 7.1 MB")
        self.assertEqual(cells[4], "11.88x")
        self.assertEqual(cells[5], "11.70-12.00", "the spread has to bracket the ratio beside it")
        # The windows the compiler entered, between the spread and the tree basis: the
        # metric a text change moves, and the one a reader checks before believing a
        # small byte-level difference.
        self.assertEqual(cells[6], "-", "a row with no window count says so rather than zero")
        self.assertEqual(cells[7], "7.04x")
        self.assertEqual(cells[8], "120.0 MB, 17.0 MB", "the tree basis is dropped instead of renamed")

    def test_the_block_names_the_binary_it_measured_and_its_reference(self):
        """A ratio is a claim against a binary, and the block used to name neither.

        Two hosts read the same tree differently (7.1 MB against 8.6 MB on `hello`), and
        nothing in the table said which compiler produced which row. The md5 is the
        identity every crew report quotes; the rustc line is what the ratio is a
        multiple of.
        """
        payload = self._payload()
        payload["bustc"] = {"path": "/tmp/bustc", "md5": "443bca104c8176a9a53c309457b829ad"}
        payload["rustc"] = {"vV": "rustc 1.96.1 (31fca3adb 2026-06-26)\n"}
        text = h2h.render(payload)
        self.assertIn("bustc `443bca104c8176a9a53c309457b829ad` at /tmp/bustc", text)
        self.assertIn("reference rustc 1.96.1 (31fca3adb 2026-06-26)", text)

    def test_the_block_names_the_host_s_page_policy(self):
        """Two hosts disagree about one binary, and the policy is why.

        Same source read `own 6.75 MB` at `transparent_hugepage=madvise` and `8.89 MB` at
        `always` here (five reps each, spreads under 0.3 MB), and BUST-205 measured 2.3 MB
        between two boxes for one binary md5. A row that does not say the policy is not
        comparable with one that does.
        """
        payload = self._payload()
        payload["host"] = {"hostname": "h", "kernel": "6.1.0",
                           "transparent_hugepage": {"enabled": "madvise", "defrag": "madvise"},
                           "page_probe_kb": 3968,
                           "noise": {"level": "quiet", "can_claim_differences": True}}
        text = h2h.render(payload)
        self.assertIn("transparent_hugepage `madvise`", text)
        self.assertIn("`defrag` `madvise`", text)
        self.assertIn("3968 kB of RSS", text)

    def test_the_header_names_the_basis_each_cell_carries(self):
        header = [row for row in h2h.render(self._payload()).splitlines()
                  if row.startswith("| input")][0]
        self.assertIn("rustc own (page, VmHWM)", header)
        self.assertIn("bustc own", header)
        self.assertIn("spread of paired ratios", header)
        self.assertIn("tree rustc, bustc", header)


class TheCompilerIsNamed(unittest.TestCase):
    """No silent default: a published sweep has to say which compiler it measured.

    `--bustc` defaulted to `compiler/target/debug/bustc`, and two of the four CI calls
    passed nothing, so the `memory/head-to-head` block -- the one a reader screenshots --
    was a debug emitter: whole-tree 6.49x on `hello` where the gate, naming the release
    binary, read 6.69x. A default that picks one silently is how that survived a year of
    green runs; no default at all cannot.
    """

    def test_the_flag_is_required(self):
        with self.assertRaises(SystemExit) as raised:
            h2h.main(["--tiers", "10k"])
        self.assertEqual(raised.exception.code, 2, "a missing compiler is a usage error")

    def test_every_workflow_call_names_a_compiler(self):
        with open(os.path.join(ROOT, ".github", "workflows", "busty.yml")) as f:
            lines = f.read().replace("\\\n", " ").splitlines()
        calls = [line.strip() for line in lines if "./scripts/head_to_head.py" in line]
        self.assertTrue(calls, "the workflow no longer runs the sweep")
        for call in calls:
            self.assertIn("--bustc", call, "a published sweep without a named compiler: %r" % call[:120])

    def test_every_workflow_call_says_which_crate_rungs_it_walks(self):
        # `--crates` has a default, and a default that picks silently is how a debug
        # build was once published as the sweep. A crate row is not a point on a
        # generated ladder either: it would enter the scaling fit as though it were a
        # size in a series. The coverage sweep is the one place it is measured, so every
        # call names what it wants -- empty everywhere else.
        with open(os.path.join(ROOT, ".github", "workflows", "busty.yml")) as f:
            lines = f.read().replace("\\\n", " ").splitlines()
        calls = [line.strip() for line in lines if "./scripts/head_to_head.py" in line]
        for call in calls:
            self.assertIn("--crates", call,
                          "a sweep does not say which crate rungs it walks: %r" % call[:140])
            self.assertRegex(call, r"--crates\s+(\"\"|'')",
                             "a lane that is not the coverage sweep walks a crate rung: %r"
                             % call[:140])


class TheArtifactNamesItsTree(unittest.TestCase):
    """The commit a row is about, inside the artifact rather than in the prose beside it.

    `bustc.md5` names the compiler; until this existed nothing named the tree, so the 68
    memory artifacts on the crew drive carried 0 git revisions between them and the one
    citable row in the record was tied to its commit by the report that quoted it. A
    `head_sha` a reader can cite, and `head_dirty` because a sha over uncommitted work
    is a provenance claim that is not true.
    """

    def setUp(self):
        self.tmp = tempfile.mkdtemp()

    def test_the_record_names_the_commit(self):
        rec = identity.head_record(ROOT)
        self.assertRegex(rec["head_sha"] or "", r"^[0-9a-f]{40}$", rec)
        self.assertIn(rec["head_dirty"], (True, False))

    def test_off_git_is_null_rather_than_invented(self):
        rec = identity.head_record(tempfile.mkdtemp())
        self.assertIsNone(rec["head_sha"])
        self.assertIsNone(rec["head_dirty"])

    def test_the_written_artifact_carries_it(self):
        stub = _write(self.tmp, "stub-tree", "exit 0\n")
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            with self.assertRaises(SystemExit):
                h2h.main(["--bustc", stub, "--bins", "hello", "--tiers", "",
                          "--portable", "", "--reps", "1", "--warmup", "0",
                          "--out", self.tmp])
        payload = json.loads(buf.getvalue())
        self.assertRegex(payload.get("head_sha") or "", r"^[0-9a-f]{40}$")
        self.assertIn(payload.get("head_dirty"), (True, False))
        with open(os.path.join(self.tmp, "head-to-head.json")) as f:
            on_disk = json.load(f)
        self.assertEqual(on_disk.get("head_sha"), payload.get("head_sha"),
                         "the artifact a lane uploads names a different tree than the row")


class ThePageSeriesIsEveryRep(unittest.TestCase):
    """A rep that read below the best is a sample; a rep with no reading is a gap.

    The series the own-basis ratio is paired over used to keep only the reps within two
    scaled MADs of the arm's best, and on a 2-vCPU box that threw away 4 of 5 `rustc`
    reps at `tier:10k` (222,996 / 223,116 / 221,604 / 227,708 / 217,632 kB against a
    4,128 kB band) and left the row's own ratio refusing for "fewer than two paired
    reps". The paired ratio is built to absorb exactly that spread, so the whole series
    is what it reads; the low reps are described, never deleted.
    """

    def test_a_low_rep_is_paired_and_named(self):
        band = h2h._page_reps([81_400, 81_200, 69_000])
        self.assertEqual(band["process_rss_observed"], [81_400, 81_200, 69_000])
        self.assertEqual(band["process_rss_missing_reps"], 0)
        self.assertEqual(band["process_rss_low_reps"], [69_000])
        self.assertEqual(band["process_rss_peak_kb"], 81_400)

    def test_a_rep_with_no_reading_is_a_gap_not_a_sample(self):
        band = h2h._page_reps([81_400, None, 69_000])
        self.assertEqual(band["process_rss_observed"], [81_400, 69_000])
        self.assertEqual(band["process_rss_missing_reps"], 1)

    def test_the_series_the_ratio_reads_is_the_whole_one(self):
        arms = {"rustc": {"process_rss_observed": [80_000, 81_000, 68_000]},
                "bustc": {"process_rss_observed": [8_000, 8_100, 8_050]}}
        self.assertEqual(h2h._peaks(arms, "page"),
                         ([80_000, 81_000, 68_000], [8_000, 8_100, 8_050]))

    def test_a_hwm_only_artifact_falls_back_rather_than_refusing(self):
        arms = {"rustc": {"process_peak_kb": [80_000]}, "bustc": {"process_peak_kb": [8_000]}}
        self.assertEqual(h2h._peaks(arms, "page"), ([80_000], [8_000]))


class TheTenKRungIsPriced(unittest.TestCase):
    """The recorded `tier:10k` series that read `unmeasured`, replayed as a row.

    These are the five page peaks the sweep actually took on one 2-vCPU box (rustc
    222,996 / 223,116 / 221,604 / 227,708 / 217,632 kB against bustc 14,172 / 14,156 /
    14,084 / 14,036 / 14,088 kB). Their spread is wider than twice the scaled MAD -- the
    band was 4,128 kB and only the 227,708 kB rep cleared it -- so the old filter left
    `ratio_of` one pair and it refused with "fewer than two paired reps" while the same
    row's tree ratio read 17.558x. The case fails if that filter comes back: it is the
    readings, not a stub, that have to price.
    """

    RUSTC = [222_996, 223_116, 221_604, 227_708, 217_632]
    BUSTC = [14_172, 14_156, 14_084, 14_036, 14_088]

    def arms(self, rustic=None):
        return {"rustc": {"process_rss_observed": list(rustic or self.RUSTC),
                          "process_rss_kb": list(rustic or self.RUSTC)},
                "bustc": {"process_rss_observed": list(self.BUSTC),
                          "process_rss_kb": list(self.BUSTC)}}

    def test_the_spread_costs_four_reps_the_band_and_none_the_ratio(self):
        facts = h2h._page_reps(self.RUSTC)
        self.assertEqual(facts["process_rss_missing_reps"], 0)
        self.assertGreater(100 * (max(self.RUSTC) - min(self.RUSTC)), facts["process_rss_band_kb"],
                           "the case is only interesting when the spread is wider than the band")
        self.assertEqual(len(facts["process_rss_low_reps"]), 4, facts["process_rss_low_reps"])
        arms = self.arms()
        arms["rustc"].update(facts)
        self.assertEqual(len(h2h._peaks(arms, "page")[0]), 5, "every reading is paired")

    def test_the_row_prices_instead_of_refusing(self):
        arms = self.arms()
        arms["rustc"].update(h2h._page_reps(self.RUSTC))
        arms["bustc"].update(h2h._page_reps(self.BUSTC))
        own = h2h.ratio_of(*h2h._peaks(arms, "page"))
        self.assertIsNone(own["refused"], own)
        self.assertTrue(own["claimable"])
        self.assertEqual(own["paired_reps"], 5)
        self.assertAlmostEqual(own["value"], 15.735, places=3)

    def test_the_same_row_with_a_lost_reading_fails_the_gate(self):
        gapped = [self.RUSTC[0], self.RUSTC[1], self.RUSTC[2], self.RUSTC[3], None]
        arms = self.arms(gapped)
        arms["rustc"].update(h2h._page_reps(gapped))
        arms["bustc"].update(h2h._page_reps(self.BUSTC))
        self.assertEqual(arms["rustc"]["process_rss_missing_reps"], 1)
        self.assertEqual(len(h2h._peaks(arms, "page")[0]), 4, "the reading that landed is paired")
        row = {"input": "tier:10k", "status": "measured", "arms": arms,
               "own_ratio": h2h.ratio_of(*h2h._peaks(arms, "page")),
               "ratio": {"value": 17.558, "claimable": True, "resolved": True, "refused": None}}
        for arm in ("rustc", "bustc"):
            row["arms"][arm].update({"reps": 5, "exits": [0] * 5,
                                     "process_hwm_kb": [p for p in
                                                        (gapped if arm == "rustc" else self.BUSTC)]})
        problems = h2h.gate([row])
        self.assertTrue(any("narrower sample" in p for p in problems), problems)
        self.assertTrue(any("failed measurement" in p for p in problems), problems)


class TheBandHasAFloor(unittest.TestCase):
    """Two scaled MADs of a tight cluster is smaller than the between-rep difference.

    A near-tie is not a miss, so the description band never goes below half a megabyte --
    while a ten-megabyte spread is still named in `low`.
    """

    def test_a_near_tie_is_not_flagged_low(self):
        band = h2h._page_reps([81_400, 81_390, 81_410, 81_000])
        self.assertEqual(band["process_rss_low_reps"], [])
        self.assertEqual(band["process_rss_band_kb"], 512.0)

    def test_a_ten_megabyte_spread_is_named_and_kept(self):
        band = h2h._page_reps([81_400, 81_200, 69_000])
        self.assertEqual(band["process_rss_low_reps"], [69_000])
        self.assertEqual(len(band["process_rss_observed"]), 3)


class TheControl(unittest.TestCase):
    """The A/A: one binary as both arms, so a delta has a floor under it.

    On 15 Dec a graded row was read from one rep on every pull request, and one rep
    has no spread at all: `ratio_of` refuses it ("fewer than two paired reps"), so the
    lane published peaks and no delta, and the `portable:20k` margin was argued about
    with nothing under it. The control is the same compiler spawned twice per round and
    paired copy to copy, which states what this session reads between two runs of *one*
    binary and the smallest delta a change has to move the rung by to be attributable.
    """

    def test_two_runs_of_one_binary_are_inside_their_own_floor(self):
        aa = h2h._aa_result("portable:2k", [8_000, 8_012, 8_004], [8_008, 8_000, 8_016])
        self.assertTrue(aa["holds"])
        self.assertIsNone(aa["refused"])
        # The floor is the wider series' observed range (8,000-8,016), and the median
        # gap (-8 kB) sits inside it: nothing smaller than the floor is attributable.
        self.assertEqual(aa["noise_floor_kb"], 16.0)
        self.assertEqual(aa["resolves_kb"], 16.0)
        self.assertEqual(aa["reps"], 3)
        self.assertEqual(aa["basis"], "page")

    def test_a_host_that_moves_one_copy_against_the_other_says_so(self):
        aa = h2h._aa_result("portable:20k", [13_000, 13_010, 13_020],
                            [12_900, 12_905, 12_910])
        self.assertFalse(aa["holds"], "a control outside its floor is the host, not the change")
        self.assertEqual(aa["diff_median_kb"], 105.0)
        # What a reader may attribute is the reading, not the floor it already falsified.
        self.assertEqual(aa["resolves_kb"], 105.0)

    def test_one_rep_cannot_carry_a_control(self):
        aa = h2h._aa_result("portable:2k", [8_000], [8_010])
        self.assertIsNone(aa["holds"])
        self.assertIn("fewer than two paired reps", aa["refused"])

    def test_a_rep_with_no_page_reading_is_not_a_pair(self):
        aa = h2h._aa_result("portable:2k", [8_000, None, 8_004], [8_008, 8_000, None])
        self.assertEqual(aa["reps"], 1)
        self.assertIsNone(aa["holds"])


class TheControlRunsOnARealBinary(unittest.TestCase):
    """One real child twice: the artifact carries the control and the log shows it."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp = self._tmp.name
        self.out = os.path.join(self.tmp, "out")
        # `bash` + a sleep, for the reason `StopClassification` gives: the sampler only
        # reads a child whose `/proc/<pid>/exe` differs from the harness's own.
        self.same = _write(self.tmp, "same", "sleep 0.2\n", interpreter="/bin/bash")

    def tearDown(self):
        self._tmp.cleanup()

    def run_measure(self, bustc, aa=True):
        return h2h.measure([_case(self.tmp, "aa")], bustc, 2, 0, self.out, 30, 0, None,
                           rustc=self.same, aa=aa)

    def test_the_row_carries_the_control_and_the_log_names_it(self):
        rows = self.run_measure(self.same)
        aa = rows[0]["aa"]
        self.assertEqual(aa["reps"], 2)
        self.assertEqual(len(aa["series"]["a"]), 2)
        self.assertEqual(len(aa["series"]["b"]), 2)
        self.assertGreater(aa["resolves_kb"], 0)
        text = h2h._text({"rows": rows, "summary": h2h.summary_of(rows)})
        self.assertIn("A/A control (same binary twice)", text)
        self.assertIn("this session resolves", text)
        block = "\n".join(h2h._aa_lines({"rows": rows}))
        self.assertIn("| aa | 2 |", block)

    def test_the_control_is_opt_in(self):
        self.assertNotIn("aa", self.run_measure(self.same, aa=False)[0])

    def test_a_refused_rung_gets_no_control(self):
        refuses = _write(self.tmp, "refuses",
                         "echo 'error[BUSTY002]: a wall this build cannot pass' >&2\nexit 1\n",
                         interpreter="/bin/bash")
        rows = self.run_measure(refuses)
        self.assertEqual(rows[0]["status"], "refused")
        self.assertNotIn("aa", rows[0])


class LaneWiring(unittest.TestCase):
    def test_the_gate_runs_in_the_lane_every_merge_waits_on(self):
        with open(LANES) as f:
            lanes = f.read()
        harness_lane = lanes.split("harness() {", 1)[1].split("}", 1)[0]
        self.assertIn("scripts/test_head_to_head.py", harness_lane)

    def test_a_pull_requests_sweep_carries_a_control(self):
        """`REPS` has to be a count an A/A can be taken over, and the step has to ask.

        One rep cannot carry the control -- `ratio_of` refuses a ratio under two paired
        reps -- and one rep is what this line asked for on a pull request until 15 Dec
        (`&& '1' || '3'`): every pull request published peaks and `own ratio refused:
        fewer than two paired reps`, with no spread and no A/A under a margin that was
        being argued about. Two reps buy a floor; three is the smallest odd count, so
        one tail cannot become the median, and it is the landing row's sample size.
        """
        with open(os.path.join(ROOT, ".github", "workflows", "busty.yml")) as f:
            text = f.read()
        step = text.split("- name: Measure peak memory head to head", 1)[1] \
                   .split("\n      - name:", 1)[0]
        self.assertIn("--aa", step, "the sweep does not ask for the A/A control")
        reps = [line for line in step.splitlines() if line.strip().startswith("REPS:")]
        self.assertEqual(len(reps), 1, reps)
        counts = [int(n) for n in re.findall(r"'(\d+)'", reps[0])]
        self.assertTrue(counts, reps[0])
        self.assertGreaterEqual(min(counts), 3,
                                "no path may ask for fewer than three reps: %r" % reps[0])


class TheBlocksBesideThePages(unittest.TestCase):
    """A row says how many 64 kB windows the compiler entered, not only how many bytes.

    A text row is charged in 64 kB windows: a change moves it only by removing a
    window or by moving an entry into one already entered, which is why 284 kB of
    `.text` removed moved nothing and 600 kB removed moved seven windows. The row
    carries both counts from the rep whose page peak is the arm's median, so the pair
    describes one instant.
    """

    def test_the_cell_renders_the_pair_from_one_rep(self):
        arm = {"process_image": {"own_text_blocks": 99},
               "process_peak_evidence": {"image": {"own_text_blocks": 48},
                                         "faults": {"minflt": 1294}}}
        self.assertEqual(h2h._blocks_cell(arm), "48 blocks, 1294 faults")

    def test_a_row_that_measured_no_windows_says_so(self):
        self.assertEqual(h2h._blocks_cell({}), "-")
        self.assertEqual(h2h._blocks_cell({"process_peak_evidence": {"image": {}}}), "-")

    def test_the_median_rep_is_the_one_reported(self):
        kept = [{"process_rss_kb": 900, "process_image": {"own_text_blocks": 90},
                 "process_peak_faults": {"minflt": 9}},
                {"process_rss_kb": 700, "process_image": {"own_text_blocks": 48},
                 "process_peak_faults": {"minflt": 1294}},
                {"process_rss_kb": 800, "process_image": {"own_text_blocks": 60},
                 "process_peak_faults": {"minflt": 600}}]
        ev = h2h._peak_evidence_at_median(kept)
        self.assertEqual(ev["image"]["own_text_blocks"], 60)
        self.assertEqual(ev["faults"]["minflt"], 600)


class TheInputClasses(unittest.TestCase):
    """A rung is a source, a shape, and the argv both arms are given.

    Two of those were invisible before 18 Dec. A real crate at its own size was not an
    input class at all, so `unicode-ident` -- 976 lines, one enormous const table, and
    the crate a reader actually builds -- was priced by nothing while reading 6.76x.
    And the flat shape's crate root joined every module with `^` in one expression,
    which is a chain whose depth is the module count, so every rung above ~80k lines
    was refused by the parser's nesting cap (`MAX_EXPR_DEPTH`, 256) and no ratio above
    20k lines existed at all.
    """

    def test_a_real_crate_is_an_input_class(self):
        with tempfile.TemporaryDirectory() as tmp:
            entry = h2h.crate_inputs(["unicode-ident"], tmp)[0]
            self.assertEqual(entry["name"], "crate:unicode-ident")
            self.assertEqual(entry["kind"], "crate")
            self.assertEqual(entry["version"], "1.0.27")
            self.assertEqual(entry["edition"], "2021")
            self.assertEqual(entry["lines"], 976)
            self.assertTrue(os.path.isfile(entry["path"]))
            self.assertEqual(len(entry["sha256"]), 64)

    def test_the_crate_is_compiled_from_a_copy_so_the_corpus_case_stays_clean(self):
        # A compile beside a corpus case leaves `busty_out.objN/` there: gitignored, so
        # the tree looks clean, and the next `conformance.py --gate` refuses the whole
        # run over it. The pinned sources are read and never written to.
        pinned = h2h.CRATE_SOURCES["unicode-ident"]["dir"]
        before = sorted(h2h._source_files(os.path.join(pinned, "src")))
        with tempfile.TemporaryDirectory() as tmp:
            entry = h2h.crate_inputs(["unicode-ident"], tmp)[0]
            self.assertFalse(entry["path"].startswith(pinned),
                             "the rung compiles the pinned copy in place")
            copy = os.path.join(tmp, "crates", "unicode-ident", "src")
            self.assertTrue(os.path.isfile(os.path.join(copy, "lib.rs")))
            self.assertTrue(os.path.isfile(os.path.join(copy, "tables.rs")))
        self.assertEqual(before, sorted(h2h._source_files(os.path.join(pinned, "src"))))

    def test_the_argv_names_the_crate_the_manifest_names(self):
        entry = {"name": "crate:unicode-ident", "crate_name": "unicode_ident",
                 "edition": "2021", "path": "/x/src/lib.rs"}
        argv = h2h.argv_for("/bin/bustc", entry, "/tmp/out.rlib")
        self.assertEqual(argv[argv.index("--crate-name") + 1], "unicode_ident")
        self.assertEqual(argv[argv.index("--edition") + 1], "2021")
        self.assertEqual(argv[argv.index("--crate-type") + 1], "lib")

    def test_a_rung_with_no_crate_name_falls_back_to_its_rung_name(self):
        entry = {"name": "portable:2k", "edition": "2024", "path": "/x/lib.rs"}
        argv = h2h.argv_for("/bin/bustc", entry, "/tmp/out.rlib")
        self.assertEqual(argv[argv.index("--crate-name") + 1], "portable_2k")

    def test_an_unknown_crate_is_a_named_refusal(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(SystemExit) as caught:
                h2h.crate_inputs(["serde_core"], tmp)
            self.assertIn("no known crate", str(caught.exception.code))

    def test_the_rungs_the_bar_is_stated_on_keep_the_chain(self):
        # 2k and 20k are 7 and 64 modules: far under the cap, so their bytes -- and the
        # readings the bar publishes -- must not move. Measured: the statement join is
        # 0.82 MB cheaper at 64 modules, which would move `portable:20k` by about 0.8x.
        with tempfile.TemporaryDirectory() as tmp:
            for spec, modules in (("2k", 7), ("20k", 64)):
                gen = h2h.portable_crate(os.path.join(tmp, spec), h2h.lines_of(spec))
                self.assertEqual(gen["modules"], modules)
                self.assertEqual(gen["join"], "chain")
                source = open(os.path.join(tmp, spec, "src", "lib.rs")).read()
                self.assertIn("pub fn entry() -> u64 {\n    m0::run0(", source)

    def test_a_rung_above_the_cap_joins_its_modules_as_statements(self):
        with tempfile.TemporaryDirectory() as tmp:
            gen = h2h.portable_crate(os.path.join(tmp, "100k"), 100000)
            self.assertGreater(gen["modules"], h2h.CHAIN_MAX_TERMS)
            self.assertEqual(gen["join"], "statements")
            source = open(os.path.join(tmp, "100k", "src", "lib.rs")).read()
            self.assertIn("let mut acc = 0u64;", source)
            # The chain the parser refused is gone, and every module is still reached
            # exactly once: the crate root is not a file with nothing to compile, and
            # no module is dropped by the switch.
            self.assertNotIn("^ m1::run8(2u64) ^ m2::", source)
            self.assertEqual(source.count("acc = acc ^ m"), gen["modules"])
            self.assertIn("acc = acc ^ m%d::run%d(%du64);" % (gen["modules"] - 1,
                                                              (gen["modules"] - 1) * 8,
                                                              gen["modules"]), source)

    def test_the_join_a_rung_used_is_on_its_row(self):
        with tempfile.TemporaryDirectory() as tmp:
            entries = h2h.portable_inputs(["2k", "100k"], tmp)
        self.assertEqual([e["join"] for e in entries], ["chain", "statements"])


if __name__ == "__main__":
    unittest.main()