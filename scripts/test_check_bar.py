#!/usr/bin/env python3
"""The bar's own tests: a gate that cannot fail is a green light with no bulb.

`scripts/check_bar.py` turns Kriday's 10x rule into an exit code, and it has one
failure mode that matters more than the rest: passing when it measured nothing, or
passing a rung whose difference was inside the instrument's own noise. Both are green
over an unpriced set, and both are worse than no gate at all.

Nothing here runs a compiler. `judge()` is pure -- payload in, verdict out -- so the
cases are synthetic artifacts shaped exactly like the ones `head_to_head.py` writes.

  python3 scripts/test_check_bar.py -v
"""

import contextlib
import io
import json
import os
import sys
import tempfile
import os
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import check_bar  # noqa: E402


def _row(name="bin:hello", own=13.26, tree=7.04, own_reps=5, status="measured",
         own_claimable=True, tree_claimable=True, rustc_own=79_776, bustc_own=6_024,
         rustc_tree=120_048, bustc_tree=17_032, own_range=None,
         children_comms=("cc", "ld"), compiler=None):
    # `bytes` is the artifact each arm wrote: a row priced without it is a row priced
    # on a compiler that may have produced nothing, which is what `_produced_kb` is for.
    # `children_comms` is what the compiler's own tree held, which for a rung that links
    # is the host's `cc` and `ld`; `None` models an artifact written before the sampler
    # kept the names, which is the case the child clause has to refuse rather than trust.
    row = {"input": name, "status": status, "children": True,
           "children_comms": (None if children_comms is None else list(children_comms)),
           "arms": {"rustc": {"median_kb": rustc_tree, "process_peak_kb": [rustc_own] * 2,
                              "bytes": 4_336_168},
                    "bustc": {"median_kb": bustc_tree, "process_peak_kb": [bustc_own] * 2,
                              "bytes": 4_096}}}
    if compiler is not None:
        row["arms"]["bustc"]["compiler"] = compiler
    if status == "measured":
        row["own_ratio"] = {"value": own,
                            "range": list(own_range or [own - 0.1, own + 0.1]),
                            "paired_reps": own_reps, "claimable": own_claimable,
                            "refused": None if own_claimable else "inside the run-to-run floor"}
        row["ratio"] = {"value": tree, "range": [tree - 0.1, tree + 0.1],
                        "claimable": tree_claimable, "refused": None}
    else:
        row["refused"] = {"first_error": "error[BUSTY002]: the wall", "errors": 1}
    return row


def _payload(rows, cpu="AMD EPYC 9V74 80-Core Processor", noise="quiet"):
    # `stale: False` and a `head_sha` sit on every fixture because they are now what a
    # row has to carry to be judged at all: freshness is read out of the artifact, and a
    # missing field is no longer read as "fresh"; and a row that names no tree is not
    # publishable.
    return {"ok": True, "reps": 5, "warmup": 1, "rows": rows,
            "host": {"hostname": "here", "kernel": "6.1.0", "cpu": cpu,
                     "noise": {"level": noise,
                               "can_claim_differences": noise == "quiet"}},
            "bustc": {"path": "/nonexistent/bustc", "md5": "06c927c578a39408938571d341f72e52",
                      "stale": False, "written": "2026-12-18T05:00:00Z",
                      "newest_source": "2026-12-18T04:00:00Z"},
            "head_sha": "89968ab60c1f4e5b8f2a1d3c9e7b6a5d4c3b2a19", "head_dirty": False,
            "rustc": {"vV": "rustc 1.96.1 (31fca3adb 2026-06-26)\n"}}


def _change(ratio=1.000, claimable=False, increases=False, reps=5, delta=0.0, floor=180.0,
            refused=None, absolute=None, rustc_kb=79_700, branch_kb=8_000,
            base_absolute=None, base_kb=None):
    change = {"value": ratio, "claimable": claimable, "increases": increases,
              "paired_reps": reps, "delta_kb": delta, "noise_floor_kb": floor,
              "range": [ratio, ratio], "refused": refused}
    if absolute is not None:
        change.update({"absolute": absolute, "rustc_kb": rustc_kb, "branch_kb": branch_kb})
    if base_kb is not None:
        change["base_kb"] = base_kb
    if base_absolute is not None:
        change["base_absolute"] = base_absolute
    return change


class TheBar(unittest.TestCase):
    def test_a_rung_under_the_bar_fails_and_names_the_number(self):
        verdict = check_bar.judge(_payload([_row(own=9.48)]))
        self.assertFalse(verdict["ok"])
        self.assertEqual(verdict["priced"], 1)
        message = " ".join(verdict["problems"])
        self.assertIn("9.48x", message)
        self.assertIn("under the 10x bar", message)

    def test_the_failure_names_the_rung_both_bases_the_medians_and_the_reps(self):
        verdict = check_bar.judge(_payload([_row(own=9.48)]))
        message = " ".join(verdict["problems"])
        for fact in ("bin:hello", "own 9.48x", "whole tree 7.04x", "79.8", "6.0",
                     "120.0", "17.0", "5 reps", "judged on `own`"):
            self.assertIn(fact, message)

    def test_a_rung_at_or_over_the_bar_passes(self):
        verdict = check_bar.judge(_payload([_row(own=10.81)]))
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertEqual(verdict["rows"][0]["verdict"], "pass")

    def test_the_whole_tree_ratio_is_never_the_basis(self):
        # 7.04x on the tree with 10.81x on own is a pass: the tree carries the host's
        # linker and asserting on it would enforce a number no change of ours moves.
        verdict = check_bar.judge(_payload([_row(own=10.81, tree=7.04)]))
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertEqual(verdict["basis"], "own")

    def test_the_tree_being_high_does_not_rescue_an_own_ratio_under_the_bar(self):
        verdict = check_bar.judge(_payload([_row(own=9.0, tree=20.0)]))
        self.assertFalse(verdict["ok"])

    def test_a_ratio_inside_the_noise_floor_is_not_a_pass(self):
        verdict = check_bar.judge(_payload([_row(own=12.0, own_claimable=False)]))
        self.assertFalse(verdict["ok"])
        self.assertIn("inside the run-to-run floor", " ".join(verdict["problems"]))

    def test_an_allow_listed_rung_passes_and_names_why(self):
        exempt = {"bin:hello": {"reason": "links a binary; its own peak sits at the bar's edge"}}
        verdict = check_bar.judge(_payload([_row(own=9.6)]), exempt=exempt)
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertTrue(verdict["rows"][0]["exempt"])

    def test_an_exemption_without_a_reason_is_refused(self):
        verdict = check_bar.judge(_payload([_row(own=9.6)]),
                                  exempt={"bin:hello": {"reason": "  "}})
        self.assertFalse(verdict["ok"])
        self.assertIn("exception nobody can review", " ".join(verdict["problems"]))

    def test_a_refused_rung_is_skipped_and_said_to_be_skipped(self):
        verdict = check_bar.judge(_payload([_row(name="bin:workload", status="refused")]))
        self.assertFalse(verdict["ok"], "nothing was priced, so nothing passed")
        self.assertTrue(any("bin:workload refused" in s for s in verdict["skipped"]))
        self.assertIn("nothing was priced", " ".join(verdict["problems"]))

    def test_a_skip_does_not_condemn_a_run_that_also_priced_a_rung(self):
        verdict = check_bar.judge(_payload([_row(own=13.26),
                                            _row(name="bin:workload", status="refused")]))
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertEqual(verdict["priced"], 1)
        self.assertEqual(len(verdict["skipped"]), 1)

    def test_the_rungs_it_cannot_price_are_named_not_omitted(self):
        """A coverage gap a reader has to infer from a missing row is the failure mode
        this whole file exists to avoid."""
        verdict = check_bar.judge(_payload([_row(own=13.26)]))
        self.assertIn("bench/app", verdict["not_covered"])
        self.assertIn("bench/mid", verdict["not_covered"])
        self.assertIn("cargo_plumbing", verdict["not_covered"]["bench/app"])

    def test_an_empty_artifact_fails_rather_than_passing(self):
        verdict = check_bar.judge(_payload([]))
        self.assertFalse(verdict["ok"])
        self.assertIn("worse than no check", " ".join(verdict["problems"]))

    def test_a_measured_row_with_no_own_peak_is_unpriced_not_a_pass(self):
        row = _row(own=13.26)
        row["own_ratio"] = {"value": None, "claimable": False, "refused": "no reading"}
        verdict = check_bar.judge(_payload([row]))
        self.assertFalse(verdict["ok"])

    def test_a_heavier_host_linker_does_not_fail_the_record(self):
        """The 4-thread CI runner makes this rung 5.43x with 14.9 MB of children against
        the reference host's 7.04x and 9.8 MB -- same compiler, same source. The reason
        still describes it: the tree is under the bar and a child holds the difference."""
        verdict = check_bar.judge(_payload([_row(own=10.64, tree=5.43,
                                                 bustc_tree=22_300, bustc_own=7_400)]))
        self.assertTrue(verdict["ok"], verdict["problems"])

    def test_an_exception_for_a_rung_above_the_bar_is_stale(self):
        # If the whole tree ever clears 10x the exception is not needed, and a record
        # that keeps it is a reason for something that no longer happens.
        verdict = check_bar.judge(_payload([_row(own=13.26, tree=11.0,
                                                 bustc_tree=14_000, bustc_own=1_100)]))
        self.assertFalse(verdict["ok"])
        self.assertIn("no longer true", " ".join(verdict["problems"]))

    def test_a_record_whose_child_is_gone_is_refused(self):
        # The reason says a child it spawns holds the difference. A run whose tree is
        # its own peak has no such child, so the reason no longer describes it.
        verdict = check_bar.judge(_payload([_row(own=13.26, tree=7.04,
                                                 bustc_tree=7_500, bustc_own=7_000)]))
        self.assertFalse(verdict["ok"])
        self.assertIn("cannot be explained by one", " ".join(verdict["problems"]))


class TheWiring(unittest.TestCase):
    """The step in `memory`, asserted in the YAML rather than trusted.

    Three properties, and each of them is a way the enforcement could quietly stop
    being enforcement: the step could be moved before the release build (and then
    measure a debug compiler), a non-bar outcome could be made red (and then a lane
    flake reads as a 10x violation), or a bar violation could be swallowed with the
    rest (and then nothing is enforced at all).
    """

    WORKFLOW = os.path.join(os.path.dirname(HERE), ".github", "workflows", "busty.yml")

    def step(self):
        with open(self.WORKFLOW) as f:
            text = f.read()
        start = text.index("- name: Assert the 10x bar on the compiler's own peak")
        end = text.index("\n\n      - name:", start)
        return text, text[start:end]

    def memory_job(self):
        """The `memory` job alone: the whole file also builds a release driver for the
        base tree the straddle A/B reads, and a search over the file can be answered by
        that one instead of by the build this lane measures."""
        with open(self.WORKFLOW) as f:
            text = f.read()
        start = text.index("\n  memory:\n")
        return text[start:text.index("\n  in-process:\n", start)]

    BUILD = "- name: Build both profiles this row reads, and record what it built"
    BAR = "- name: Assert the 10x bar on the compiler's own peak"

    def test_the_bar_runs_after_the_release_build_it_measures(self):
        """The binary the bar grades is one this job built, earlier in this job.

        The assertion used to compare two offsets into the whole file — the release build
        and the bar — which since 18 Dec can be satisfied by the *base tree's* release build
        (the straddle A/B reads one) whether or not this job built its own. So it names the
        step now, and assertLess on the two step offsets is the property itself: a bar above
        the build measures a binary the job has not made yet. Both clauses are proved to
        fail in the PR description by moving the build step below the bar, and by dropping
        `--binary release/bustc` from it.
        """
        job = self.memory_job()
        self.assertIn(self.BUILD, job,
                      "`memory` no longer has a step that builds the profiles it reads")
        self.assertIn(self.BAR, job, "`memory` no longer has the 10x bar step")
        self.assertLess(job.index(self.BUILD), job.index(self.BAR),
                        "the bar would measure a compiler built later, or none: it runs above "
                        "the step that makes the binary it grades")
        step = job[job.index(self.BUILD):job.index("\n\n      - name:", job.index(self.BUILD))]
        self.assertIn("cargo build --release -p busty-driver -p busty-macro-host", step,
                      "the step the bar is ordered behind does not build the release driver "
                      "`release/bustc` — `busty-macro-host` beside it, because a release driver "
                      "without one refuses a proc-macro input (BUST-710)")
        self.assertIn("--binary release/bustc", step,
                      "the release build the bar measures is not held to "
                      "`build_manifest.py write`'s stale-binary refusal, which is what says the "
                      "binary came from this checkout")

    def test_it_measures_the_release_binary_by_absolute_path(self):
        _, step = self.step()
        self.assertIn('--bustc "$PWD/compiler/target/release/bustc"', step)
        self.assertNotIn("target/debug", step)

    def test_only_the_bar_can_fail_the_job(self):
        _, step = self.step()
        # exit 2 (bar violated) is red; 3 and 4 are a measurement that did not happen
        self.assertIn("2) ", step)
        self.assertIn("exit 2", step)
        # 5 joins 3 and 4: a reading that straddles the bar with no base pair is a
        # measurement that did not happen, not a violation -- the same reading of the
        # codes the lane already uses.
        self.assertIn("3|4|5)", step)
        self.assertIn("5 (a reading straddles the bar", step)
        self.assertIn("::warning::", step)

    def test_the_artifact_is_kept(self):
        _, step = self.step()
        self.assertIn("memory/bar", step)
        with open(self.WORKFLOW) as f:
            text = f.read()
        self.assertIn("path: |\n            memory/", text,
                      "memory/bar has to be inside the job's upload or a red bar is unreadable")




class TheSpreadDecides(unittest.TestCase):
    """A ratio that straddles the bar is a coin, and the two false merge blocks of
    12-13 Dec were both coins: 9.96x and 9.92x, on hosts whose own interleaved A/B said
    the tree had not moved. The bar is absolute and it stays absolute -- a rung under it
    on every rep still fails -- but a range that crosses it is answered by the paired
    branch-vs-base reading, with the spread printed beside the ratio either way."""

    def test_a_rung_under_the_bar_on_every_rep_still_fails(self):
        verdict = check_bar.judge(_payload([_row(own=9.48, own_range=(9.38, 9.58))]))
        self.assertFalse(verdict["ok"])
        self.assertIn("under the 10x bar on every rep", " ".join(verdict["problems"]))

    def test_a_shortfall_survives_an_unchanged_paired_ab(self):
        # The rule is absolute: a tree that did not move and is still short is short.
        verdict = check_bar.judge(_payload([_row(own=9.48, own_range=(9.38, 9.58))]),
                                  against={"bin:hello": _change()})
        self.assertFalse(verdict["ok"])
        self.assertEqual(len(verdict["problems"]), 1)

    def test_a_rung_above_the_bar_on_every_rep_passes_without_an_ab(self):
        verdict = check_bar.judge(_payload([_row(own=13.26, own_range=(13.1, 13.4))]))
        self.assertTrue(verdict["ok"], verdict["problems"])

    def test_a_row_that_meets_the_bar_with_a_crossing_spread_is_printed_not_failed(self):
        # 11.05x over 9.96--11.54x: the reading meets the bar and its own spread contradicts
        # every rep of the claim. That is the coin BUST-905 measured -- one binary, identical
        # execution in both modes -- so the row is printed with its spread and does not fail
        # the run. A reading *under* the bar stays undecided below.
        verdict = check_bar.judge(_payload([_row(own=11.05, own_range=(9.96, 11.54))]))
        row = verdict["rows"][0]
        self.assertEqual(row["verdict"], "short")
        self.assertIn("not on every rep", row["rule"])
        self.assertIn("9.96", row["note"])
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertEqual(verdict["undecided"], [])

    def test_a_straddling_reading_without_an_ab_is_not_decision_grade(self):
        verdict = check_bar.judge(_payload([_row(own=9.96, own_range=(9.81, 10.14))]))
        self.assertFalse(verdict["ok"])
        self.assertEqual(verdict["undecided"], ["bin:hello"])
        message = " ".join(verdict["problems"])
        self.assertIn("straddles the 10x bar", message)
        self.assertIn("not decision-grade", message)
        self.assertIn("9.96x", message)
        self.assertIn("--against", message)

    def test_a_straddling_reading_whose_tree_did_not_move_is_unresolved(self):
        # #337's own measurement: 15 paired reps, 9,692 kB on both arms, delta 0. The pair
        # says this change did not move the row. Since the unresolved verdict (21 Dec) that
        # is a coin flip rather than a failure -- and the pair is still recorded beside it.
        verdict = check_bar.judge(_payload([_row(own=9.96, own_range=(9.81, 10.14))]),
                                  against={"bin:hello": _change(ratio=1.000, claimable=False,
                                                                reps=15, delta=0.0)})
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertEqual(verdict["rows"][0]["verdict"], "unresolved")
        self.assertEqual(verdict["rows"][0]["against"]["value"], 1.0,
                         "the pair is still recorded, it just does not decide")

    def test_a_straddling_reading_whose_tree_costs_more_fails(self):
        verdict = check_bar.judge(_payload([_row(own=9.96, own_range=(9.81, 10.14))]),
                                  against={"bin:hello": _change(ratio=1.021, claimable=True,
                                                                increases=True, delta=126.0)})
        self.assertFalse(verdict["ok"])
        message = " ".join(verdict["problems"])
        self.assertIn("costs +2.1% more", message)
        self.assertIn("1.021", message)

    def test_a_straddling_reading_whose_tree_is_cheaper_is_unresolved(self):
        # Cheaper than its base and still under the bar on the point, with a spread that
        # crosses it: no regression, so no failure -- and not a pass either.
        verdict = check_bar.judge(_payload([_row(own=9.96, own_range=(9.81, 10.14))]),
                                  against={"bin:hello": _change(ratio=0.883, claimable=True,
                                                                increases=False, delta=-702.0)})
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertEqual(verdict["rows"][0]["verdict"], "unresolved")
        self.assertIn("-11.7%", verdict["rows"][0]["note"],
                      "the unresolved note does not carry the pair's delta")



    def test_a_paired_reading_still_short_of_the_bar_is_unresolved(self):
        # An unchanged A/B on a straddling row buys no pass, and since 21 Dec it does not
        # buy a failure either: the row is a coin flip and the pair says the change did not
        # move it. What still fails is a delta outside the floor, below.
        verdict = check_bar.judge(_payload([_row(own=9.96, own_range=(9.81, 10.14))]),
                                  against={"bin:hello": _change(ratio=1.000, claimable=False,
                                                                absolute=9.72, rustc_kb=77_760,
                                                                branch_kb=8_000)})
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertEqual(verdict["rows"][0]["verdict"], "unresolved")

    def test_a_paired_reading_over_the_bar_does_not_carry_a_short_one(self):
        # Kriday, 14 Dec 13:04Z: 10x is the minimum with no exceptions, and the reading
        # that is judged is the artifact's own. A paired window over the line beside a
        # point estimate under it is a second number about the same tree, not a licence --
        # the row is `unresolved` and counted as such, never as a pass.
        verdict = check_bar.judge(_payload([_row(own=9.96, own_range=(9.81, 10.14))]),
                                  against={"bin:hello": _change(ratio=1.000, claimable=False,
                                                                absolute=10.42, rustc_kb=77_760,
                                                                branch_kb=7_460)})
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertEqual(verdict["rows"][0]["verdict"], "unresolved")
        self.assertEqual(verdict["unresolved"], ["bin:hello"],
                         "an unresolved row must be counted, not read as a pass")
        self.assertIn("9.96x", verdict["rows"][0]["note"],
                      "the unresolved note does not name the reading it refuses")

    def test_an_unresolved_row_is_printed_with_its_point_spread_pair_and_floor(self):
        # The rule has to be visible on every run, not only in this file: the lane prints
        # `unresolved: <row> -- <rule>; <note>`, and the note carries the four numbers.
        with tempfile.TemporaryDirectory() as d:
            artifact = os.path.join(d, "a.json")
            with open(artifact, "w", encoding="utf-8") as f:
                json.dump(_payload([_row(own=9.96, own_range=(9.81, 10.14),
                                         own_reps=10)]), f)
            original = check_bar.ab
            check_bar.ab = lambda branch, base, entry, reps, **kw: _change(
                ratio=1.0, claimable=False, delta=0.0, floor=180.0, reps=10)
            try:
                out = io.StringIO()
                with contextlib.redirect_stdout(out):
                    code = check_bar.main(["--artifact", artifact, "--against", "/base",
                                           "--reps", "10", "--out", d, "--text"])
            finally:
                check_bar.ab = original
        printed = out.getvalue()
        self.assertEqual(code, 0, "an unresolved row must not fail the lane")
        self.assertIn("unresolved: bin:hello", printed)
        self.assertIn("9.96x", printed)
        self.assertIn("9.81", printed)
        self.assertIn("10.14", printed)
        self.assertIn("unresolved", printed.split("ok:")[-1] if "ok:" in printed else printed)

    def test_the_verdict_names_which_rule_fired(self):
        cases = {
            "under the bar on every rep": (
                _payload([_row(own=9.48, own_range=(9.38, 9.58))]), None),
            "clears the bar on every rep": (
                _payload([_row(own=13.26, own_range=(13.1, 13.4))]), None),
            "straddles the bar and was not paired": (
                _payload([_row(own=9.96, own_range=(9.81, 10.14))]), None),
            "straddles the bar, paired, and this tree costs more than its base": (
                _payload([_row(own=9.96, own_range=(9.81, 10.14))]),
                {"bin:hello": _change(ratio=1.02, claimable=True, increases=True, delta=160.0)}),
            "the spread crosses the bar and the pair is inside the floor": (
                _payload([_row(own=9.96, own_range=(9.81, 10.14))]),
                {"bin:hello": _change(ratio=1.000, claimable=False)}),
            # 0.6x under the bar with a spread that still reaches 10.2: outside the straddle
            # margin, so it is a shortfall in the paired window rather than a coin flip.
            "straddles the bar, paired, and still short of it in the paired window": (
                _payload([_row(own=9.40, own_range=(9.30, 10.20))]),
                {"bin:hello": _change(ratio=1.0, claimable=False, absolute=9.72)}),
        }
        for expected, (payload, against) in cases.items():
            verdict = check_bar.judge(payload, against=against)
            self.assertEqual(verdict["rows"][0]["rule"], expected,
                             "%r fired, not %r" % (verdict["rows"][0]["rule"], expected))


class TheReadingDecides(unittest.TestCase):
    """A row that meets the bar is not vetoed by a pair that re-divides the same medians.

    #675's `bin:hello` read 10.003x on the compiler's own peak (spread 9.80--10.21 over 8
    paired reps, 83.5 MB against 8.4 MB), the artifact published `claimable: true` and
    `ten_x: met`, and the lane went red anyway: a second clause recomputed 9.99x from
    those same two medians and read it as a shortfall. A paired window exists to attribute
    a change -- to say whether *this diff* moved the row -- not to veto a row that is
    already above the line. Six pull requests were blocked on it.
    """

    HELLO = dict(own=10.003, own_range=(9.80, 10.21), own_reps=8)

    def test_a_row_that_meets_the_bar_survives_an_unchanged_paired_window(self):
        verdict = check_bar.judge(
            _payload([_row(**self.HELLO)]),
            against={"bin:hello": _change(ratio=1.000, claimable=False, reps=8,
                                          delta=-0.4, floor=180.0, absolute=9.99)})
        self.assertTrue(verdict["ok"], verdict["problems"])
        row = verdict["rows"][0]
        self.assertEqual(row["verdict"], "pass")
        self.assertEqual(row["clause"], "own",
                         "the absolute reading met the bar, so the own clause decides")
        self.assertEqual(row["rule"],
                         "meets the bar on its reading, and the pair is inside the floor")
        self.assertIn("did not move this row", row["note"])

    def test_the_same_row_still_fails_when_the_pair_is_a_real_regression(self):
        # The one way the pair still fails a row that met the bar: the delta is outside
        # the floor and in the wrong direction.
        verdict = check_bar.judge(
            _payload([_row(**self.HELLO)]),
            against={"bin:hello": _change(ratio=1.012, claimable=True, increases=True,
                                          reps=8, delta=97.0)})
        self.assertFalse(verdict["ok"], "a resolved regression must still block")
        self.assertEqual(verdict["rows"][0]["clause"], "paired")
        self.assertIn("costs +1.2% more", " ".join(verdict["problems"]))

    def test_a_reading_under_the_bar_whose_spread_crosses_it_is_unresolved(self):
        # 9.96x on the point, 9.81--10.14 on the spread, an unchanged pair: the reading is
        # under the bar and four reps of its own spread are over it. That is the coin flip
        # the unresolved verdict exists for -- not a pass, not a failure, and the numbers
        # are printed. What still fails is a spread entirely below the bar, or a pair
        # outside the floor (the case below).
        verdict = check_bar.judge(
            _payload([_row(own=9.96, own_range=(9.81, 10.14))]),
            against={"bin:hello": _change(ratio=1.0, claimable=False, absolute=9.72)})
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertEqual(verdict["rows"][0]["verdict"], "unresolved")

    def test_a_row_under_on_every_rep_is_not_bought_by_a_flat_pair(self):
        verdict = check_bar.judge(
            _payload([_row(own=9.48, own_range=(9.38, 9.58))]),
            against={"bin:hello": _change(ratio=1.0, claimable=False, delta=0.0)})
        self.assertFalse(verdict["ok"], "an unchanged A/B does not license a shortfall")
        self.assertEqual(verdict["rows"][0]["rule"],
                         "under the bar, paired, and the pair is inside the floor")

    def test_the_summary_names_the_clause_that_decided(self):
        passing = check_bar.judge(
            _payload([_row(**self.HELLO)]),
            against={"bin:hello": _change(ratio=1.000, claimable=False, reps=8, absolute=9.99)})
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            check_bar._report(passing["ok"], passing["problems"], True, dict(passing))
        self.assertIn("ok: every priced rung clears 10x on the compiler's own peak "
                      "(1 on the own reading)", out.getvalue())

        failing = check_bar.judge(
            _payload([_row(**self.HELLO)]),
            against={"bin:hello": _change(ratio=1.012, claimable=True, increases=True,
                                          reps=8, delta=97.0)})
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            check_bar._report(failing["ok"], failing["problems"], True, dict(failing))
        self.assertIn("failed: bin:hello on the paired window", out.getvalue(),
                      "a red lane has to say which clause to argue with")

    def test_the_row_line_names_the_reference_compiler_beside_the_ratio(self):
        # rustc 1.96.1 at ~84 MB and rustc 1.99.0 at ~116 MB give the same tree two
        # different ratios; a row has to say which one it was taken against.
        verdict = check_bar.judge(_payload([_row(own=9.96, own_range=(9.81, 10.14))]))
        message = " ".join(verdict["problems"])
        self.assertIn("against rustc 1.96.1", message)
        self.assertEqual(verdict["rows"][0]["rustc"], "rustc 1.96.1 (31fca3adb 2026-06-26)")

    def test_the_row_line_prints_the_spread_beside_the_ratio(self):
        verdict = check_bar.judge(_payload([_row(own=9.96, own_range=(9.81, 10.14))]))
        message = " ".join(verdict["problems"])
        self.assertIn("spread 9.81--10.14x", message)


class TheBaseIsRead(unittest.TestCase):
    """Kriday's rule: a correctness fix may land under 10x if the pair is inside the floor.

    Seven pull requests were held tonight by a row that reads 9.8--9.95x on a hosted runner
    while the tree they land on reads the same. A shortfall a change did not cause is a fact
    about master, and the only way to say so is the base binary's own reading, taken in the
    session the pair already runs in. The bar still blocks anything that costs real pages:
    a base over the line with a head under it is a regression, and so is any delta outside
    the floor in the wrong direction.
    """

    def _pair(self, **kwargs):
        # The pair the memory lane measured on a blocked pull request: inside the floor,
        # 9.84x in the window, with the base's own reading recorded beside the head's.
        base = dict(ratio=1.0, claimable=False, reps=9, delta=-0.4, floor=180.0,
                    absolute=9.84, branch_kb=8_336, rustc_kb=82_400,
                    base_absolute=9.62, base_kb=8_566)
        base.update(kwargs)
        return _change(**base)

    def test_a_shortfall_the_base_also_reads_blocks_on_the_tree_that_carries_it(self):
        # The clause #676 landed and Kriday withdrew on 14 Dec 13:04Z: the base reading
        # under the bar names the cause and no longer licenses the row.
        verdict = check_bar.judge(_payload([_row(own=9.81, own_range=(9.76, 9.97))]),
                                  against={"bin:hello": self._pair()})
        self.assertFalse(verdict["ok"], "an inherited shortfall passed as a row")
        row = verdict["rows"][0]
        self.assertEqual(row["verdict"], "failed")
        self.assertEqual(row["clause"], "own")
        self.assertEqual(row["rule"], "under the bar, and the base it lands on is under it too")
        self.assertIn("withdrawn", " ".join(verdict["problems"]),
                      "the failure does not say the exception that used to pass it is gone")

    def test_the_inherited_note_carries_head_base_and_the_paired_delta(self):
        verdict = check_bar.judge(_payload([_row(own=9.81, own_range=(9.76, 9.97))]),
                                  against={"bin:hello": self._pair()})
        note = verdict["rows"][0]["note"]
        for fragment in ("8336", "8566", "-0.4 kB", "180.0 kB", "9 reps", "BUST-905"):
            self.assertIn(fragment, note,
                          "the note must let a reader a week from now see what the row read, what "
                          "its base read and how far the pair moved; %r is missing from %r"
                          % (fragment, note))

    def test_a_base_over_the_bar_by_more_than_the_floor_is_a_regression(self):
        # 10.62x on the base and 9.81x on the head: the base was clear of the line and
        # this tree is not, so the drop is the change's whatever the pair reads.
        verdict = check_bar.judge(_payload([_row(own=9.81, own_range=(9.76, 9.97))]),
                                  against={"bin:hello": self._pair(base_absolute=10.62,
                                                                   base_kb=7_760,
                                                                   rustc_kb=82_400)})
        self.assertFalse(verdict["ok"])
        self.assertEqual(verdict["rows"][0]["clause"], "own")

    def test_a_base_over_the_bar_within_the_floor_still_blocks_the_head(self):
        # The bar is 1-2% wide on this row: a base at 10.08x is 20 kB short of the line
        # against a 180 kB floor. That used to make the head's shortfall the instrument's
        # resolution; with the exception withdrawn (Kriday, 14 Dec 13:04Z) the head is
        # short and the row blocks, whatever the base read.
        verdict = check_bar.judge(_payload([_row(own=9.81, own_range=(9.76, 9.97))]),
                                  against={"bin:hello": self._pair(base_absolute=10.08,
                                                                   base_kb=8_175,
                                                                   rustc_kb=82_400)})
        self.assertFalse(verdict["ok"], "a base near the line licensed a short head")
        self.assertEqual(verdict["rows"][0]["clause"], "own",
                         "the row must be decided by its own reading now")

    def test_a_base_over_the_bar_makes_it_a_regression(self):
        # The head is under and the base is over: the change put the row under the line.
        verdict = check_bar.judge(_payload([_row(own=9.81, own_range=(9.76, 9.97))]),
                                  against={"bin:hello": self._pair(base_absolute=10.62,
                                                                     base_kb=7_760)})
        self.assertFalse(verdict["ok"], "a base reading over the bar cannot license a shortfall")
        self.assertEqual(verdict["rows"][0]["clause"], "own")
        self.assertIn("both under the 10x bar", " ".join(verdict["problems"]))

    def test_a_real_regression_fails_whatever_the_base_reads(self):
        verdict = check_bar.judge(_payload([_row(own=9.81, own_range=(9.76, 9.97))]),
                                  against={"bin:hello": self._pair(ratio=1.03, claimable=True,
                                                                     increases=True, delta=250.0,
                                                                     absolute=10.4, base_absolute=9.62)})
        self.assertFalse(verdict["ok"])
        self.assertEqual(verdict["rows"][0]["clause"], "paired")
        self.assertIn("costs +3.0% more", " ".join(verdict["problems"]))

    def test_a_flat_pair_with_no_base_reading_keeps_the_old_verdict(self):
        # An artifact that never recorded the base cannot claim inheritance, so the row
        # blocks exactly as it did before this clause existed.
        verdict = check_bar.judge(_payload([_row(own=9.81, own_range=(9.76, 9.97))]),
                                  against={"bin:hello": _change(ratio=1.0, claimable=False,
                                                                absolute=9.84)})
        self.assertFalse(verdict["ok"])
        self.assertEqual(verdict["rows"][0]["clause"], "own")

    def test_a_straddle_inherited_from_its_base_is_unresolved_not_failed(self):
        # #676's own second mint: 9.95x on the point, 9.76--10.17 on the spread, and the
        # base it lands on under the bar too. Since 21 Dec that is `unresolved`: the row's
        # own uncertainty is wider than its margin, the point is 0.05x under the bar, and
        # the pair is no regression -- so the verdict is a coin flip, printed with every
        # number it rests on, and not a failure (Captain's ruling, BUST-978).
        verdict = check_bar.judge(_payload([_row(own=9.95, own_range=(9.76, 10.17))]),
                                  against={"bin:hello": self._pair(absolute=9.94)})
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertEqual(verdict["rows"][0]["verdict"], "unresolved")
        self.assertEqual(verdict["unresolved"], ["bin:hello"])
        note = verdict["rows"][0]["note"]
        for number in ("9.95", "9.76", "10.17", "10x"):
            self.assertIn(number, note, "the unresolved row does not print %r" % number)

    def test_the_summary_counts_no_clause_but_the_reading(self):
        # With the exception withdrawn there is one clause left that can decide a row:
        # the own-basis reading. `exempt` still exists for a recorded, reasoned exception.
        verdict = check_bar.judge(_payload([_row(own=9.81, own_range=(9.76, 9.97))]),
                                  against={"bin:hello": self._pair()})
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            check_bar._report(verdict["ok"], verdict["problems"], True, dict(verdict))
        self.assertIn("[1 on the own reading]", out.getvalue())
        self.assertNotIn("on the base it lands on", out.getvalue())


class ThePairedChange(unittest.TestCase):
    """`paired_change` is what makes the A/B a measurement rather than a comparison of
    two medians: rep i of the branch against rep i of its base, and a floor that refuses
    a difference the instrument cannot resolve."""

    def test_identical_arms_are_not_claimable(self):
        change = check_bar.paired_change([9_692] * 5, [9_692] * 5)
        self.assertFalse(change["claimable"])
        self.assertEqual(change["delta_kb"], 0.0)
        self.assertFalse(change["increases"])

    def test_a_real_regression_is_claimable_and_increases(self):
        change = check_bar.paired_change([9_692] * 5, [11_000] * 5)
        self.assertTrue(change["claimable"])
        self.assertTrue(change["increases"])
        self.assertGreater(change["value"], 1.0)

    def test_a_real_saving_is_claimable_and_does_not_increase(self):
        change = check_bar.paired_change([9_692] * 5, [8_000] * 5)
        self.assertTrue(change["claimable"])
        self.assertFalse(change["increases"])

    def test_one_paired_rep_claims_nothing(self):
        change = check_bar.paired_change([9_692], [8_000])
        self.assertFalse(change["claimable"])
        self.assertIsNone(change["value"])


class TheRowUnderOnEveryRep(unittest.TestCase):
    """A row that blocks outright is asked the pair's question too.

    A hostile host inflates every process, so a correct tree can read under the bar on
    every rep -- #386's range `[9.60-9.78]` never straddled, so nothing paired it and the
    only evidence its diff was innocent came from a second measurement outside the job.
    The pair answers it, and the absolute rule still holds when the pair explains nothing.
    """

    def _payload(self):
        return _payload([_row(own=9.3, own_range=(9.2, 9.4))])

    def test_the_row_names_itself_pairable_when_no_base_was_measured(self):
        verdict = check_bar.judge(self._payload())
        self.assertFalse(verdict["ok"])
        self.assertEqual(verdict["rows"][0]["rule"], "under the bar on every rep")
        self.assertEqual(verdict["pairable"], ["bin:hello"])

    def test_a_cheaper_base_explains_the_shortfall_and_the_row_still_blocks(self):
        verdict = check_bar.judge(self._payload(),
                                  against={"bin:hello": _change(ratio=0.92, claimable=True)})
        self.assertFalse(verdict["ok"], "a short row passed because its base was cheaper")
        self.assertEqual(verdict["rows"][0]["rule"],
                         "under the bar, paired, and this tree is cheaper than its base")
        self.assertIn("predates this change", " ".join(verdict["problems"]))

    def test_a_pair_inside_the_floor_does_not_explain_it(self):
        verdict = check_bar.judge(self._payload(),
                                  against={"bin:hello": _change(ratio=1.0, delta=0.0)})
        self.assertFalse(verdict["ok"], "an unchanged A/B does not license a shortfall")
        self.assertEqual(verdict["rows"][0]["rule"],
                         "under the bar, paired, and the pair is inside the floor")

    def test_a_pair_that_resolves_more_expensive_still_blocks(self):
        verdict = check_bar.judge(self._payload(),
                                  against={"bin:hello": _change(ratio=1.12, claimable=True,
                                                                increases=True, delta=900.0)})
        self.assertFalse(verdict["ok"])
        self.assertEqual(verdict["rows"][0]["rule"],
                         "under the bar, paired, and this tree costs more than its base")

    def test_a_branch_short_in_the_paired_window_still_blocks(self):
        """The absolute rule survives the pairing: cheaper than base is not enough."""
        verdict = check_bar.judge(self._payload(),
                                  against={"bin:hello": _change(ratio=0.92, claimable=True,
                                                                absolute=9.4)})
        self.assertFalse(verdict["ok"])
        self.assertEqual(verdict["rows"][0]["rule"],
                         "under the bar, paired, and still short of it in the paired window")


class TheRowHasToNameItsProvenance(unittest.TestCase):
    """A row that cannot say what it measured is not a verdict.

    Two hosts read the same tree 1.5 MB apart tonight with nothing in either artifact
    saying which was which, and a job published a debug emitter under the name of the
    sweep. The four things that make two rows comparable are the reference compiler,
    the binary md5, the sample size and the host.
    """

    def test_a_row_without_a_reference_compiler_is_not_published(self):
        payload = _payload([_row(own=9.95)])
        payload.pop("rustc")
        verdict = check_bar.judge(payload)
        self.assertFalse(verdict["ok"])
        self.assertTrue(any("does not name its reference compiler" in p
                            for p in verdict["problems"]), verdict["problems"])
        self.assertEqual(check_bar._report(False, verdict["problems"], False, {}), 5,
                         "not publishable is 5, not a bar violation")

    def test_a_row_without_a_binary_or_a_host_is_not_published(self):
        payload = _payload([_row(own=9.95)])
        payload["bustc"].pop("md5")
        payload.pop("host")
        message = " ".join(check_bar.judge(payload)["problems"])
        self.assertIn("bustc.md5", message)
        self.assertIn("host.hostname", message)

    def test_a_row_without_a_sample_size_is_not_published(self):
        payload = _payload([_row(own=12.0)])
        payload["reps"] = 0
        message = " ".join(check_bar.judge(payload)["problems"])
        self.assertIn("sample size", message)

    def test_a_complete_row_is_published(self):
        verdict = check_bar.judge(_payload([_row(own=12.0)]))
        self.assertTrue(verdict["ok"], verdict["problems"])


class ThePageGapIsSaid(unittest.TestCase):
    """A low rep is described and still paired; a rep with no reading is a failure.

    The own-basis ratio pairs every rep that produced a reading. A rep that read a few MB
    under the best is a sample of that spread, not a miss to be cut -- the band that cut
    them left `tier:10k`'s row unpriced on a 2-vCPU box. A rep that produced **no**
    reading is a gap, and a gap makes the artifact's verdict fail even when another rung
    in it priced cleanly.
    """

    def test_a_low_rep_is_reported_and_paired(self):
        row = _row(own=9.4, own_range=(9.3, 9.5))
        row["arms"]["rustc"].update({"process_rss_observed": [82700, 82600, 80000, 79600],
                                     "process_rss_peak_kb": 82700,
                                     "process_rss_band_kb": 1600.0,
                                     "process_rss_low_reps": [80000, 79600],
                                     "process_rss_missing_reps": 0})
        message = " ".join(check_bar.judge(_payload([row]))["problems"] or [""])
        self.assertIn("every one is paired", message)
        self.assertIn("77.7-78.1 MB", message, "the low peaks are reported, not deleted")
        self.assertIn("2 of 4 reps", message)

    def test_a_rep_with_no_reading_fails_the_verdict(self):
        healthy = _row(name="hello", own=11.0, own_range=(10.9, 11.1))
        gapped = _row(name="tier:10k", own=1.0, own_range=(0.99, 1.01))
        gapped["own_ratio"] = {"value": None, "claimable": False, "resolved": False,
                               "refused": "fewer than two paired reps, so no ratio is claimable"}
        gapped["arms"]["rustc"].update({"process_rss_observed": [82700],
                                        "process_rss_missing_reps": 4})
        verdict = check_bar.judge(_payload([healthy, gapped]))
        self.assertFalse(verdict["ok"], "a gap passed because another rung priced")
        message = " ".join(verdict["problems"])
        self.assertIn("tier:10k", message)
        self.assertIn("lost 4 of its reps", message)
        self.assertIn("narrower sample", message)


class TheChildIsCharged(unittest.TestCase):
    """A peak that stops at the process boundary is a bar a helper can walk around.

    `VmHWM` and the page sampler both read one process, so a compiler that moves work
    into a child keeps its own peak and spends the machine. The row that reads 13x on
    its own process and 8.8x once the process it spawned is counted has not met the
    bar -- it has moved the cost. The names are what makes the difference decidable: a
    child called `ld` is the host's and a child called `bustc-asm-helper` is ours.
    """

    def test_a_helper_under_the_charged_bar_fails(self):
        row = _row(name="tier:10k", own=13.24, tree=13.24, rustc_own=79_776,
                   bustc_own=6_024, rustc_tree=120_048, bustc_tree=9_024,
                   children_comms=("bustc-asm-helper",))
        verdict = check_bar.judge(_payload([row]))
        self.assertFalse(verdict["ok"])
        message = " ".join(verdict["problems"])
        self.assertIn("**13.24x** on the compiler's own peak", message)
        self.assertIn("**8.84x** once the process it spawned is charged", message)
        self.assertIn("bustc-asm-helper", message)
        self.assertEqual(verdict["rows"][0]["clause"], "children")
        self.assertEqual(verdict["rows"][0]["verdict"], "failed")

    def test_a_helper_that_still_clears_is_named_and_passes(self):
        row = _row(name="tier:10k", own=13.24, tree=12.30, rustc_own=79_776,
                   bustc_own=6_024, rustc_tree=120_048, bustc_tree=6_524,
                   children_comms=("llc",))
        verdict = check_bar.judge(_payload([row]))
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertAlmostEqual(verdict["rows"][0]["charged"], 12.23, places=1)
        self.assertIn("llc", verdict["rows"][0]["note"] or "")

    def test_the_hosts_toolchain_is_not_charged(self):
        row = _row(own=13.26, tree=7.04, rustc_own=79_776, bustc_own=6_024,
                   rustc_tree=120_048, bustc_tree=17_032)
        verdict = check_bar.judge(_payload([row]))
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertIsNone(verdict["rows"][0]["charged"] or None,
                          "a linker's pages are the host's, and a bar may not charge them")

    def test_a_tree_gap_with_no_names_fails(self):
        row = _row(own=13.26, tree=7.04, rustc_own=79_776, bustc_own=6_024,
                   rustc_tree=120_048, bustc_tree=17_032, children_comms=None)
        verdict = check_bar.judge(_payload([row]))
        self.assertFalse(verdict["ok"],
                         "a 11 MB tree gap nobody can attribute is a blind peak")
        self.assertIn("cannot name what was in it", " ".join(verdict["problems"]))

    def test_a_lib_rung_with_no_names_and_no_gap_passes(self):
        row = _row(name="tier:10k", own=13.26, tree=13.20, rustc_own=79_776,
                   bustc_own=6_024, rustc_tree=120_048, bustc_tree=6_024,
                   children_comms=None)
        verdict = check_bar.judge(_payload([row]))
        self.assertTrue(verdict["ok"], verdict["problems"])

    def test_the_compilers_own_name_in_the_tree_is_not_a_helper(self):
        """The sampler names a fork before its exec with its parent's image.

        `bin:hello` on the 4-thread CI runner recorded `bustc` beside the host's
        `collect2`, `x86_64-linux-gnu-gcc-13` and `x86_64-linux-gnu-ld.bfd` -- the root
        caught in the window before its `cc` fork exec'd. A name equal to the compiler's
        own program is the root and not a helper, and the row's tree is the host's.
        """
        row = _row(name="bin:hello", own=10.22, tree=5.81, rustc_own=83_130,
                   bustc_own=8_160, rustc_tree=134_200, bustc_tree=23_100,
                   children_comms=("bustc", "collect2", "x86_64-linux-gnu-gcc-13",
                                   "x86_64-linux-gnu-ld.bfd"),
                   compiler="/home/runner/work/bustycom/bustycom/compiler/target/release/bustc")
        verdict = check_bar.judge(_payload([row]))
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertIsNone(verdict["rows"][0]["charged"] or None,
                          "the compiler's own name is the root, not a helper it spawned")
        self.assertIn("the host's", verdict["rows"][0]["note"] or "")

    def test_a_real_helper_is_still_charged_beside_the_compilers_own_name(self):
        row = _row(name="bin:hello", own=10.22, tree=5.81, rustc_own=83_130,
                   bustc_own=8_160, rustc_tree=134_200, bustc_tree=23_100,
                   children_comms=("bustc", "collect2", "bustc-asm-helper"),
                   compiler="/home/runner/work/bustycom/bustycom/compiler/target/release/bustc")
        verdict = check_bar.judge(_payload([row]))
        self.assertFalse(verdict["ok"], "a helper beside the root's own name is still ours")
        message = " ".join(verdict["problems"])
        self.assertIn("bustc-asm-helper", message)
        self.assertIn("spent by bustc-asm-helper", message)


class TheSampleSizeIsPartOfTheVerdict(unittest.TestCase):
    """A gate whose margin is smaller than its own spread is measuring the allocator.

    The `hello` row on a CI runner sits 1-3% above the bar, and bustc's own peak on an
    8.5 MB process moves by more than that between batches. The row therefore has to
    say how wide it is, and the verdict has to say when it is inside that width.
    """

    def test_the_row_line_prints_the_spread_beside_the_ratio(self):
        message = " ".join(check_bar.judge(_payload([_row(own=9.87)]))["problems"])
        self.assertIn("own 9.87x [9.77-9.97]", message)

    def test_a_median_under_the_bar_inside_the_spread_is_not_the_verdict(self):
        """Inside the spread the median is one host's number, and the row says which rule fired."""
        verdict = check_bar.judge(_payload([_row(own=9.95)]))
        message = " ".join(verdict["problems"])
        self.assertIn("straddles the 10x bar", message)
        self.assertIn("--against", message, "a straddle has to be answered by the paired reading")
        self.assertEqual(verdict["undecided"], ["bin:hello"])
        self.assertFalse(verdict["ok"], "undecided is not a pass; the hand-off is not an excuse")

    def test_a_failure_outside_the_spread_does_not_borrow_that_excuse(self):
        verdict = check_bar.judge(_payload([_row(own=8.0)]))
        message = " ".join(verdict["problems"])
        self.assertIn("under the 10x bar on every rep", message)
        self.assertNotIn("straddles", message)
        self.assertEqual(verdict["undecided"], [])

    def test_the_straddle_pair_is_measured_over_the_row_s_rep_count(self):
        """Both rows of a job are read over the same sample.

        The row is measured at `--reps`; the paired A/B defaulted to five, so one job
        could publish a five-rep paired reading beside a ten-rep row and invite the
        reader to compare them. The pair follows the row unless it is told otherwise.
        """
        seen = {}
        original = check_bar.ab
        check_bar.ab = lambda branch, base, entry, reps, **kw: seen.update(reps=reps) or _change()
        try:
            with tempfile.TemporaryDirectory() as d:
                artifact = os.path.join(d, "a.json")
                with open(artifact, "w", encoding="utf-8") as f:
                    json.dump(_payload([_row(own=9.95, own_range=(9.85, 10.05))]), f)
                code = check_bar.main(["--artifact", artifact, "--against", "/nonexistent/base",
                                       "--reps", "7", "--out", d, "--input-timeout", "1"])
        finally:
            check_bar.ab = original
        self.assertEqual(seen.get("reps"), 7, "the pair was read over a different sample")
        self.assertEqual(code, 0,
                         "9.95x over a 9.85--10.05x spread with an unchanged pair is unresolved, "
                         "and an unresolved row does not fail the job; the sample size is what "
                         "this case is about, not the verdict")

    def test_an_explicit_ab_rep_count_is_honoured(self):
        seen = {}
        original = check_bar.ab
        check_bar.ab = lambda branch, base, entry, reps, **kw: seen.update(reps=reps) or _change()
        try:
            with tempfile.TemporaryDirectory() as d:
                artifact = os.path.join(d, "a.json")
                with open(artifact, "w", encoding="utf-8") as f:
                    json.dump(_payload([_row(own=9.95, own_range=(9.85, 10.05))]), f)
                check_bar.main(["--artifact", artifact, "--against", "/nonexistent/base",
                                "--reps", "10", "--ab-reps", "3", "--out", d])
        finally:
            check_bar.ab = original
        self.assertEqual(seen.get("reps"), 3)

    def test_the_default_sample_is_ten_reps(self):
        parsed = check_bar.main.__globals__
        parser_args = None
        for name, value in parsed.items():
            if name == "argparse":
                parser_args = value
        self.assertIsNotNone(parser_args)
        # The default lives in `main`'s parser; read it back through the source so the
        # number is asserted where it is written.
        src = open(os.path.join(HERE, "check_bar.py")).read()
        self.assertIn('ap.add_argument("--reps", type=int, default=10)', src)


class HostClassTests(unittest.TestCase):
    """A ratio carries the machine it was taken on, and the fleet is two machines.

    Measured on the hosted runners in one hour: the same job on an AMD EPYC 9V74 read
    3,096 kB of the compiler's own text on `hello` and on an Intel Xeon 6975P-C read
    4,592 kB. A before/after pair straddling those is a delta between CPU classes, so
    the gate refuses it by name instead of subtracting it.
    """

    def test_a_failing_row_names_the_class_it_was_measured_on(self):
        verdict = check_bar.judge(_payload([_row(own=9.48)]))
        problem = " ".join(verdict["problems"])
        self.assertIn("AMD EPYC 9V74 80-Core Processor", problem)
        self.assertIn("noise quiet", problem)

    def test_a_pair_across_two_cpu_classes_is_refused_by_name(self):
        change = _change(ratio=0.99, claimable=False, delta=-80.0)
        change["host"] = {"cpu": "Intel(R) Xeon(R) 6975P-C"}
        verdict = check_bar.judge(_payload([_row(own=9.48)]),
                                  against={"bin:hello": change})
        refused = " ".join(verdict.get("refused_pairs") or [])
        self.assertIn("not attributable", refused)
        self.assertIn("AMD EPYC 9V74 80-Core Processor", refused)
        self.assertIn("Intel(R) Xeon(R) 6975P-C", refused)
        # The pair is dropped, not subtracted: the row is decided by its own reading,
        # exactly as it would be with no pair at all, which here is a real shortfall.
        row = (verdict.get("rows") or [{}])[0]
        self.assertIsNone(row.get("against"))
        self.assertEqual(row.get("clause"), "own")
        self.assertEqual(row.get("verdict"), "failed")
        self.assertIn("under", row.get("rule") or "")

    def test_a_refused_pair_cannot_excuse_a_shortfall(self):
        # The same shape as the inheritance clause, but with the base read on another
        # CPU: an excusing base from a different class must not rescue the row.
        change = _change(ratio=1.000, claimable=False, delta=0.0, absolute=9.2,
                         base_kb=8_400)
        change["host"] = {"cpu": "Intel(R) Xeon(R) 6975P-C"}
        verdict = check_bar.judge(_payload([_row(own=9.48)]),
                                  against={"bin:hello": change})
        self.assertIn("not attributable", " ".join(verdict.get("refused_pairs") or []))
        self.assertEqual((verdict.get("rows") or [{}])[0].get("clause"), "own")

    def test_a_pair_on_one_class_still_reads(self):
        change = _change(ratio=0.99, claimable=True, increases=False, delta=-80.0,
                         absolute=10.4)
        change["host"] = {"cpu": "AMD EPYC 9V74 80-Core Processor"}
        verdict = check_bar.judge(_payload([_row(own=10.81)]),
                                  against={"bin:hello": change})
        self.assertEqual(verdict.get("refused_pairs"), [])
        self.assertTrue(verdict["ok"])

    def test_the_class_is_missing_from_an_old_artifact_and_reads_as_unrecorded(self):
        self.assertEqual(check_bar.class_sentence(check_bar.host_class({})),
                         "an unnamed CPU, kernel unrecorded, noise unstated")


class TheTwoEndsOfARatio(unittest.TestCase):
    """A quotient is a comparison of two peaks taken together, on one machine.

    `bin:hello` reads 9.15x on an AMD EPYC and 8.83x on an Intel Xeon for the same
    footprint, because the bar compares two peaks and a peak is a property of the machine
    as much as of the compiler. A row whose arms were measured on two classes is refused
    with the classes named, and it is not read as a shortfall.
    """

    def _row_on(self, bustc_cpu, rustc_cpu):
        row = _row(own=8.83)
        row["arms"]["bustc"]["host"] = {"cpu": bustc_cpu}
        row["arms"]["rustc"]["host"] = {"cpu": rustc_cpu}
        return row

    def test_two_classes_are_refused_by_name_rather_than_judged(self):
        payload = _payload([self._row_on("AMD EPYC 9V74 80-Core Processor",
                                         "Intel(R) Xeon(R) 6975P-C")])
        verdict = check_bar.judge(payload)
        refused = " ".join(verdict.get("refused_ends") or [])
        self.assertIn("not attributable", refused)
        self.assertIn("AMD EPYC 9V74 80-Core Processor", refused)
        self.assertIn("Intel(R) Xeon(R) 6975P-C", refused)
        self.assertEqual((verdict["rows"] or [{}])[0].get("verdict"), "undecided")
        self.assertEqual((verdict["rows"] or [{}])[0].get("clause"), "classes")
        # Not decision-grade, not a violation: 8.83x on one class is not a shortfall of
        # a tree whose two ends were never measured together.
        self.assertEqual(check_bar._report(verdict["ok"], verdict["problems"], False,
                                           dict(verdict), undecided=verdict["undecided"]), 5)

    def test_two_arms_on_one_class_are_judged_as_before(self):
        payload = _payload([self._row_on("AMD EPYC 9V74 80-Core Processor",
                                         "AMD EPYC 9V74 80-Core Processor")])
        verdict = check_bar.judge(payload)
        self.assertEqual(verdict.get("refused_ends"), [])
        self.assertEqual((verdict["rows"] or [{}])[0].get("verdict"), "failed")

    def test_the_row_says_which_class_each_end_ran_on(self):
        row = self._row_on("AMD EPYC 9V74 80-Core Processor", "Intel(R) Xeon(R) 6975P-C")
        row["_class"] = check_bar.host_class(_payload([]))
        line = check_bar._row_line(row)
        self.assertIn("its two ends ran on different classes", line)
        self.assertIn("bustc on `AMD EPYC 9V74 80-Core Processor`", line)


class TheRecordIsAClaimAboutItsClass(unittest.TestCase):
    """A recorded figure belongs to the machine it was written from."""

    def test_a_record_from_another_class_is_printed_beside_and_not_compared(self):
        recorded = {"bin:hello": {"basis": "whole tree", "ratio": 7.04, "children_mb": 9.8,
                                  "children_floor_mb": 1.0, "host_class": "AMD EPYC",
                                  "reason": "links a binary"}}
        row = _row(own=10.81, tree=5.66)
        row["_class"] = {"cpu": "Intel(R) Xeon(R) 6975P-C", "kernel": "7.0.0-1018-aws",
                         "noise": "quiet"}
        self.assertTrue(check_bar._recorded_elsewhere(row, recorded["bin:hello"]))
        row["_class"]["cpu"] = "AMD EPYC"
        self.assertFalse(check_bar._recorded_elsewhere(row, recorded["bin:hello"]))


class TheGatePricesWhatItNames(unittest.TestCase):
    """The merge block has to judge the rungs it says it judges.

    Three ways it did not, each measured on 15 Dec:

      * `measure()` passed `--portable ""`, so the artifact the gate read contained no
        portable row at all -- and the portable rungs are the ones closest to the bar.
        A tree the workflow calls judged could be under it and green here.
      * nothing read the host's own noise reading, so a sweep taken at load 19.58 with
        `can_claim_differences: false` was priced and exited 0.
      * nothing required the compiler to have produced an artifact, so `/bin/true`
        standing in for `bustc` read 3615.09x and "every priced rung clears 10x".
    """

    WORKFLOW = os.path.join(os.path.dirname(HERE), ".github", "workflows", "busty.yml")

    def test_the_sweep_this_gate_reads_contains_the_portable_rungs(self):
        seen = {}

        class Done:
            returncode = 0
            stdout = ""
            stderr = ""

        def fake_run(cmd, **kwargs):
            seen["cmd"] = cmd
            return Done()

        with tempfile.TemporaryDirectory() as tmp:
            real = check_bar.subprocess.run
            check_bar.subprocess.run = fake_run
            try:
                check_bar.measure("/repo", "/repo/compiler/target/release/bustc",
                                  [{"kind": "bin", "name": "bin:hello", "path": "/repo/b/main.rs"}],
                                  check_bar.TIERS, 3, 1, tmp, 60)
            finally:
                check_bar.subprocess.run = real
        cmd = seen["cmd"]
        portable = cmd[cmd.index("--portable") + 1]
        self.assertEqual(portable, "2k,20k",
                         "the bar is stated on the portable rungs; the sweep has to measure them")
        self.assertIn("/repo/b/main.rs", cmd[cmd.index("--bins") + 1])
        self.assertIn("10k", cmd[cmd.index("--tiers") + 1])

    def test_a_busy_host_is_not_judged_and_says_re_run(self):
        payload = _payload([_row(own=12.0)], noise="busy")
        payload["host"]["noise"].update({"can_claim_differences": False,
                                         "load": {"load1": 19.58, "threads": 4, "normalized": 4.9},
                                         "flags": ["load 19.58 on 4 threads (4.9x); other work "
                                                   "is running"],
                                         # The host as the sweep found it, which is the
                                         # reading the verdict judges.
                                         "before": {"level": "busy",
                                                    "load": {"load1": 19.63, "threads": 4}}})
        verdict = check_bar.judge(payload)
        self.assertFalse(verdict["ok"], "a busy host was priced and passed")
        self.assertTrue(verdict.get("unmeasurable"))
        message = " ".join(verdict["problems"])
        self.assertIn("not measurable", message)
        self.assertIn("load 19.63", message)
        self.assertIn("re-run", message)
        self.assertEqual(check_bar._report(False, verdict["problems"], False,
                                           dict(verdict)), 6,
                         "a busy host is its own exit code, not a skip and not a violation")

    def test_a_reading_that_cannot_claim_a_difference_is_not_measured(self):
        payload = _payload([_row(own=12.0)])
        payload["host"]["noise"]["can_claim_differences"] = False
        verdict = check_bar.judge(payload)
        self.assertFalse(verdict["ok"])
        self.assertIn("not measurable", " ".join(verdict["problems"]))

    def test_an_artifact_with_no_noise_reading_is_not_measured(self):
        payload = _payload([_row(own=12.0)])
        payload["host"].pop("noise")
        verdict = check_bar.judge(payload)
        self.assertFalse(verdict["ok"])
        self.assertIn("does not record the host's noise", " ".join(verdict["problems"]))

    def test_a_compiler_that_wrote_nothing_is_not_a_measurement(self):
        # The `/bin/true` reading, as an artifact: exit 0, a tiny peak, no output.
        row = _row(own=3615.09, tree=7.48, rustc_own=82_600, bustc_own=18_300)
        row["arms"]["bustc"]["bytes"] = None
        verdict = check_bar.judge(_payload([row]))
        self.assertFalse(verdict["ok"], "a run that produced no artifact was priced as a pass")
        self.assertIn("wrote no artifact", " ".join(verdict["problems"]))
        self.assertEqual(check_bar._report(False, verdict["problems"], False, dict(verdict)), 2)

    def test_a_quiet_host_that_produced_its_artifact_still_passes(self):
        verdict = check_bar.judge(_payload([_row(own=10.81)]))
        self.assertTrue(verdict["ok"], verdict["problems"])

    def test_the_sweeps_own_load_does_not_refuse_an_honest_row(self):
        # Measured on cox.local, 1369e5026: quiet (0.22) before the sweep, busy (1.84)
        # after it, A/A 1.000 immediately after. A 40-rep run on two cores is enough work
        # to raise its own 1-minute load, so the closing reading describes the measurement.
        payload = _payload([_row(own=11.84)], noise="busy")
        payload["host"]["noise"].update({"can_claim_differences": False,
                                         "load": {"load1": 1.84, "threads": 2, "normalized": 0.92},
                                         "flags": ["load 1.84 on 2 threads (0.92x); other work "
                                                   "is running"],
                                         "before": {"level": "quiet",
                                                    "load": {"load1": 0.22, "threads": 2}}})
        verdict = check_bar.judge(payload)
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertIn("when this sweep began", verdict["host_note"] or "")

    def test_the_lane_goes_red_when_the_host_was_busy(self):
        with open(self.WORKFLOW) as f:
            text = f.read()
        start = text.index("- name: Assert the 10x bar on the compiler's own peak")
        step = text[start:text.index("\n\n      - name:", start)]
        self.assertIn("6)", step)
        self.assertIn("re-run this lane", step)
        self.assertIn("exit 6", step)


class TheBinaryIsThisTreesBinary(unittest.TestCase):
    """A row about a compiler this checkout did not produce is not a row about this tree.

    `head_to_head.py` recorded the binary's md5 and nothing that says when it was built,
    so a `bustc` older than the newest source under `compiler/` was priced silently --
    the peak of a binary nobody built from this checkout. The record now carries
    `written`, `newest_source` and `stale` from `harness.core.identity`, and a stale one
    is its own exit code (7): rebuild, re-run.
    """

    def _stale(self, payload):
        payload["bustc"].update({"stale": True, "written": "2026-12-15T08:00:00Z",
                                 "newest_source": "2026-12-15T09:55:00Z",
                                 "path": "/x/compiler/target/release/bustc"})
        return payload

    def test_a_stale_binary_is_not_judged(self):
        verdict = check_bar.judge(self._stale(_payload([_row(own=12.0)])))
        self.assertFalse(verdict["ok"], "a stale binary was priced as this tree's compiler")
        self.assertTrue(verdict.get("unmeasured_binary"))
        message = " ".join(verdict["problems"])
        self.assertIn("not this tree's compiler", message)
        self.assertIn("2026-12-15T08:00:00Z", message)
        self.assertIn("2026-12-15T09:55:00Z", message)
        self.assertIn("Rebuild", message)
        self.assertEqual(check_bar._report(False, verdict["problems"], False, dict(verdict)), 7)

    def test_a_fresh_binary_is_judged(self):
        payload = _payload([_row(own=10.81)])
        payload["bustc"]["stale"] = False
        self.assertTrue(check_bar.judge(payload)["ok"])

    def test_an_artifact_with_no_freshness_reading_is_not_judged(self):
        # This test used to assert the opposite, and it was this file's own statement of
        # the defect: "inventing staleness from an absence would fail rows nobody can
        # rebuild". The artifacts it protected are exactly the ones the check was written
        # for -- every row measured before 15 Dec -- so the field's absence skipped its
        # target and `--artifact` exited 0 over a row 464 commits old. An artifact that
        # says nothing about which compiler it measured is not a row about this tree.
        payload = _payload([_row(own=12.0)])
        payload["bustc"] = {"path": "/x/compiler/target/release/bustc",
                            "md5": "443bca104c8176a9a53c309457b829ad"}
        verdict = check_bar.judge(payload)
        self.assertFalse(verdict["ok"], "an artifact of unknown age was priced")
        self.assertTrue(verdict.get("unmeasured_binary"))
        message = " ".join(verdict["problems"])
        self.assertIn("freshness unknown", message)
        self.assertIn("Re-measure", message)
        self.assertEqual(check_bar._report(False, verdict["problems"], False, dict(verdict)), 7)

    def test_a_row_that_names_no_tree_is_not_publishable(self):
        payload = _payload([_row(own=10.81)])
        payload.pop("head_sha")
        verdict = check_bar.judge(payload)
        self.assertFalse(verdict["ok"], "a row that named no tree was published")
        self.assertIn("head_sha", " ".join(verdict["problems"]))
        self.assertEqual(check_bar._report(False, verdict["problems"], False, dict(verdict)), 5)

    def test_the_lane_goes_red_on_a_stale_binary(self):
        with open(TheWiring.WORKFLOW) as f:
            text = f.read()
        start = text.index("- name: Assert the 10x bar on the compiler's own peak")
        step = text[start:text.index("\n\n      - name:", start)]
        self.assertIn("7)", step)
        self.assertIn("older than this tree", step)
        self.assertIn("exit 7", step)


class TheRowsPricedFromAStart(unittest.TestCase):
    """A row under the bar is priced for a regression, not licensed to pass.

    `unicode-ident` at its own size reads 6.76x and the flat shape falls under 10x above
    100k lines. Priced against the bar, either one blocks every landing on a number no
    landing can move; priced against nothing -- which is where both sat -- a 7x row is
    invisible in a green lane. So they are priced from a recorded start: measured every
    run, printed with the shortfall, failed only when they move the wrong way.
    """

    START = {"starts": [{"ratio": 6.76, "bustc_kb": 15_340, "rustc_kb": 90_592,
                         "host_class": "AMD EPYC", "threads": 2, "rustc": "1.96.1",
                         "binary_md5": "c90687fbc1aa8de9b160fd1e176c6db4",
                         "date": "2026-12-18", "reps": 3}],
             "lines": 976}

    def _payload(self, own, cpu="AMD EPYC", threads=2, lo=None, hi=None, name="crate:unicode-ident"):
        row = _row(name=name, own=own, own_range=[lo or own - 0.05, hi or own + 0.05])
        payload = _payload([row], cpu=cpu)
        payload["host"]["threads"] = threads
        return payload

    def test_a_row_under_the_bar_is_short_and_not_a_pass(self):
        verdict = check_bar.judge(self._payload(6.70), short_start={"crate:unicode-ident": self.START})
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertEqual(verdict["rows"][0]["verdict"], "short")
        self.assertEqual(verdict["short"], ["crate:unicode-ident"])
        # The summary must not read as a clean pass over it.
        summary = check_bar._summary(True, [], verdict)
        self.assertIn("except crate:unicode-ident", summary)
        self.assertIn("nothing here passes on a short row", summary)

    def test_the_row_carries_its_shortfall_from_the_bar(self):
        verdict = check_bar.judge(self._payload(6.70), short_start={"crate:unicode-ident": self.START})
        note = verdict["rows"][0]["note"]
        self.assertIn("6.70x against the 10x bar", note)
        self.assertIn("6.76x", note)  # the start it is read against
        self.assertIn("2026-12-18", note)

    def test_a_row_below_its_start_fails_and_names_the_start(self):
        # 6.00x against a start of 6.76x on a run that resolves 0.10x.
        verdict = check_bar.judge(self._payload(6.00), short_start={"crate:unicode-ident": self.START})
        self.assertFalse(verdict["ok"], "a ratchet row fell below its start and passed")
        message = " ".join(verdict["problems"])
        self.assertIn("below the 6.76x it started from", message)
        self.assertIn("crate:unicode-ident", message)
        # It is answerable by the paired question, so the caller measures the pair.
        self.assertIn("crate:unicode-ident", verdict["pairable"])

    def test_a_wobble_inside_this_runs_spread_is_not_a_regression(self):
        # 6.70x against 6.76x, on a run whose own range is 0.20x wide.
        verdict = check_bar.judge(self._payload(6.70, lo=6.60, hi=6.80),
                                  short_start={"crate:unicode-ident": self.START})
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertEqual(verdict["rows"][0]["verdict"], "short")

    def test_a_start_from_another_host_class_is_printed_and_not_compared(self):
        verdict = check_bar.judge(self._payload(5.00, cpu="Intel Xeon 6975P-C"),
                                  short_start={"crate:unicode-ident": self.START})
        self.assertTrue(verdict["ok"], "a cross-class comparison was judged")
        self.assertEqual(verdict["rows"][0]["verdict"], "short")
        self.assertIn("unverified", verdict["rows"][0]["note"])
        self.assertIn("Intel Xeon 6975P-C", verdict["rows"][0]["note"])

    def test_another_thread_count_is_another_class(self):
        verdict = check_bar.judge(self._payload(5.00, threads=4),
                                  short_start={"crate:unicode-ident": self.START})
        self.assertTrue(verdict["ok"])
        self.assertIn("unverified", verdict["rows"][0]["note"])

    def test_reaching_the_bar_spends_the_start(self):
        verdict = check_bar.judge(self._payload(10.40),
                                  short_start={"crate:unicode-ident": self.START})
        self.assertEqual(verdict["rows"][0]["verdict"], "pass")
        self.assertIn("reached the bar", verdict["rows"][0]["rule"])
        self.assertIn("delete", verdict["rows"][0]["note"])
        self.assertEqual(verdict["short"], [])

    def test_a_start_row_that_clears_the_bar_but_straddles_keeps_its_start(self):
        # 10.40x over 9.90--10.60x: a row priced from a start clears the bar on this reading
        # and not on every rep, so the start is not spent. Retiring it would price a coin
        # flip absolutely, which is the case BUST-905 measured on the three straddling rungs.
        verdict = check_bar.judge(self._payload(10.40, lo=9.90, hi=10.60),
                                  short_start={"crate:unicode-ident": self.START})
        row = verdict["rows"][0]
        self.assertEqual(row["verdict"], "short")
        self.assertIn("still live", row["rule"])
        self.assertEqual(verdict["short"], ["crate:unicode-ident"])

    def test_deleting_the_entry_prices_the_row_absolutely_again(self):
        verdict = check_bar.judge(self._payload(6.70), short_start={})
        self.assertFalse(verdict["ok"], "a 6.70x row passed once its start was removed")
        self.assertIn("under the 10x bar", " ".join(verdict["problems"]))

    def test_the_two_coverage_rows_are_the_ones_recorded(self):
        for name, entry in check_bar.SHORT_START.items():
            self.assertTrue(entry.get("why"), "%s has no reason a reader can review" % name)
            self.assertTrue(entry.get("starts"), "%s has no recorded start" % name)
            for start in entry["starts"]:
                self.assertLess(start["ratio"], check_bar.BAR,
                                "%s is recorded at %sx on `%s` over %s threads, at or over the "
                                "bar, so that start does not need recording"
                                % (name, start["ratio"], start.get("host_class"),
                                   start.get("threads")))
                for key in ("host_class", "threads", "rustc", "bustc_kb", "rustc_kb", "date"):
                    self.assertIn(key, start, "%s's start does not name its %s" % (name, key))
            # One start per class: two starts on one class and one reference is one
            # reading recorded twice, and the second would never be compared with.
            seen = [(s.get("host_class"), s.get("threads"), s.get("rustc"))
                    for s in entry["starts"]]
            self.assertEqual(len(seen), len(set(seen)),
                             "%s records two starts for one host class" % name)

    def test_the_acceptance_set_document_names_every_start_the_code_prices(self):
        # The document is what AGENTS.md points at for "which rows the claim is graded on",
        # so a row that moves class in `check_bar.py` and not in the prose leaves a reader
        # with the answer from before the change (BUST-905). Both halves are asserted: the
        # row's class cell says `start`, and the sentence that counts them counts the right
        # number.
        text = open(os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                                 "docs", "memory-acceptance-set.md")).read()
        words = {1: "one", 2: "two", 3: "three", 4: "four", 5: "five"}
        self.assertIn("The %s below were taken" % words[len(check_bar.SHORT_START)], text,
                      "the document's start section counts %d rows and the table holds %d"
                      % (len(check_bar.SHORT_START), len(check_bar.SHORT_START)))
        for name in check_bar.SHORT_START:
            cells = [line for line in text.splitlines()
                     if line.startswith("| `%s` |" % name)]
            self.assertTrue(cells, "`%s` is priced from a start and the document does not "
                                   "name it" % name)
            self.assertTrue(any(("start" in cell or "ratchet" in cell) for cell in cells),
                            "`%s` is priced from a start and its row in the document does not "
                            "say so: %r" % (name, cells[0]))

    def test_a_second_class_gets_its_own_start_and_the_first_still_judges(self):
        starts = [dict(self.START["starts"][0]),
                  {"ratio": 7.10, "bustc_kb": 11_000, "rustc_kb": 78_100,
                   "host_class": "Intel Xeon 6975P-C", "threads": 4, "rustc": "1.96.1",
                   "date": "2026-12-19", "reps": 3}]
        entry = {"lines": 976, "starts": starts, "why": "two classes read once each"}
        # The console class is judged against its own start, not the graded one.
        here = check_bar.judge(self._payload(6.20), short_start={"crate:unicode-ident": entry})
        self.assertFalse(here["ok"], "6.20x against its own 6.76x start passed")
        graded = check_bar.judge(self._payload(7.19, cpu="Intel Xeon 6975P-C", threads=4),
                                 short_start={"crate:unicode-ident": entry})
        self.assertTrue(graded["ok"], graded["problems"])
        self.assertIn("7.10x", graded["rows"][0]["note"])
        self.assertEqual(graded["rows"][0]["verdict"], "short")


class TheCoverageSweepIsWalked(unittest.TestCase):
    """The two rows the claim is about have to be in a sweep, on some lane.

    Both were priced by nothing before 18 Dec: no rung above 20k lines existed in the
    flat shape (the generator's join hit the parser's nesting cap) and no real crate
    was in any sweep. A row absent from the artifact is not skipped, it is invisible,
    so these tests read the command a run builds rather than a verdict.
    """

    def _cmd(self, cover):
        seen = {}

        class Done:
            returncode = 0
            stdout = ""
            stderr = ""

        def fake_run(cmd, **kwargs):
            seen.setdefault("cmds", []).append(cmd)
            # A sweep's contract is its artifact: `measure` reads the file back, so a
            # stub that writes none is a sweep that produced nothing.
            out = cmd[cmd.index("--out") + 1]
            os.makedirs(out, exist_ok=True)
            with open(os.path.join(out, "head-to-head.json"), "w") as f:
                json.dump(_payload([_row(own=10.81)]), f)
            return Done()

        with tempfile.TemporaryDirectory() as tmp:
            real = check_bar.subprocess.run
            check_bar.subprocess.run = fake_run
            try:
                check_bar.measure("/repo", "/repo/compiler/target/release/bustc",
                                  [{"kind": "bin", "name": "bin:hello",
                                    "path": "/repo/b/main.rs"}],
                                  check_bar.TIERS, 3, 1, tmp, 60, cover=cover)
            finally:
                check_bar.subprocess.run = real
        return seen.get("cmds") or []

    def test_the_merge_block_does_not_pay_for_the_coverage_rows(self):
        cmds = self._cmd(False)
        self.assertEqual(len(cmds), 1, "a merge sweep ran a second sweep for nothing")
        self.assertEqual(cmds[0][cmds[0].index("--crates") + 1], "")

    def test_the_coverage_rows_are_a_second_sweep_with_their_own_rep_count(self):
        cmds = self._cmd(True)
        self.assertEqual(len(cmds), 2, "the coverage rungs were not swept")
        bar, cover = cmds
        self.assertEqual(bar[bar.index("--portable") + 1], "2k,20k")
        self.assertEqual(cover[cover.index("--tiers") + 1], "200k")
        self.assertEqual(cover[cover.index("--portable") + 1], "200k")
        self.assertEqual(cover[cover.index("--crates") + 1], "unicode-ident")
        self.assertEqual(cover[cover.index("--reps") + 1], str(check_bar.COVER_REPS))
        self.assertEqual(bar[bar.index("--reps") + 1], "3")

    def test_a_coverage_sweep_that_wrote_nothing_is_not_publishable(self):
        # The bar sweep writes its artifact; the coverage sweep dies before writing one.
        # The rows it promised are then absent, and an absent row is invisible -- which
        # is exactly how both of them went unpriced for a month -- so the run is not
        # publishable rather than quietly narrower.
        class Done:
            returncode = 2
            stdout = ""
            stderr = "no compiler"

        def fake_run(cmd, **kwargs):
            out = cmd[cmd.index("--out") + 1]
            if "unicode-ident" in cmd:
                return Done()
            os.makedirs(out, exist_ok=True)
            with open(os.path.join(out, "head-to-head.json"), "w") as f:
                json.dump(_payload([_row(own=10.81)]), f)
            return type("D", (), {"returncode": 0, "stdout": "", "stderr": ""})()

        with tempfile.TemporaryDirectory() as tmp:
            real = check_bar.subprocess.run
            check_bar.subprocess.run = fake_run
            try:
                payload, error = check_bar.measure(
                    "/repo", "/repo/compiler/target/release/bustc",
                    [{"kind": "bin", "name": "bin:hello", "path": "/repo/b/main.rs"}],
                    check_bar.TIERS, 3, 1, tmp, 60, cover=True)
            finally:
                check_bar.subprocess.run = real
        self.assertIsNotNone(payload, "the bar sweep's own rows were thrown away")
        self.assertIn("not publishable", error)
        payload["measure_problems"] = [error]
        verdict = check_bar.judge(payload)
        self.assertFalse(verdict["ok"])
        self.assertEqual(check_bar._report(False, verdict["problems"], False, dict(verdict)), 5)


if __name__ == "__main__":
    unittest.main()
