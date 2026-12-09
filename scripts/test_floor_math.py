#!/usr/bin/env python3
"""The claim this repository's memory bar rests on, as a test that can fail.

`experiments/floor-ladder/floor-sweep.json` is one measured session on the statements
shape: rustc, bustc-release and bustc-debug at 2k/5k/10k/20k lines, three interleaved
reps each. From it: the ratio rustc/bustc falls with size, its limit is the slope
ratio, and on this shape that limit is close to 1 — so "N times less memory" is a
claim about a size, and no size reaches ten.

The tolerances are pinned from the committed ladder and sit just outside the fit's own
held-out residual (0.08%, 0.28%, 0.69%), not at round numbers that any drift passes.
`test_the_claim_fails_on_a_mutated_measurement` proves the assertions are capable of
failing: a ladder whose bustc peaks are 10% lower must not pass it, and neither does
one whose bustc-debug peaks are 20% higher.

  ./scripts/test_floor_math.py            # unittest, exit 1 when a claim breaks
"""

import json
import os
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)

import floor_math as fm  # noqa: E402

ARTIFACT = os.path.join(ROOT, "experiments/floor-ladder/floor-sweep.json")
ARMS = ("rustc", "bustc-release", "bustc-debug")


def load(path=ARTIFACT):
    with open(path) as f:
        return json.load(f)


def rungs(artifact):
    """(lines, kB) per arm, from the reps that exited 0.

    A failed rep is not a measurement and does not enter the median; a rung with no
    successful rep at all is not a point, and a ladder missing one is not a ladder.
    """
    points = {arm: [] for arm in ARMS}
    for case, arms in sorted(artifact["cases"].items(), key=lambda kv: kv[1]["rustc"]["lines"]):
        if not case.startswith("statements:"):
            continue
        for arm in ARMS:
            row = arms[arm]
            kept = [peak for peak, exit in zip(row["peak_kb"], row["exits"]) if exit == 0]
            if not kept:
                raise AssertionError("%s %s has no successful rep: %s"
                                     % (case, arm, row["exits"]))
            points[arm].append((row["lines"], sorted(kept)[len(kept) // 2]))
    return points


def fits(artifact):
    points = rungs(artifact)
    for arm in ARMS:
        if len(points[arm]) < 3:
            raise AssertionError("a fit on %d rung(s) is not a ladder (%s)"
                                 % (len(points[arm]), arm))
    return {arm: fm.fit(points[arm]) for arm in ARMS}


def fits_mb(artifact):
    return {arm: fm.from_kb(f["floor_kb"], f["slope_kb_per_1k_lines"])
            for arm, f in fits(artifact).items()}


def assert_the_claim(testcase, artifact):
    """The claim, in one place, so the mutation test can run it against a broken ladder."""
    fit = fits(artifact)
    mb = fits_mb(artifact)
    rustc, release = mb["rustc"], mb["bustc-release"]

    # 1. The slope ratio is the ceiling, and on this shape it is about one -- for
    #    both bustc arms, because the debug build is the one that is *worse* than
    #    rustc per line and an assertion on release alone would not see it move.
    asymptote = fm.asymptote(rustc, release)
    testcase.assertAlmostEqual(asymptote, 1.08, delta=0.05,
                               msg="statements asymptote moved: %.3f" % asymptote)
    asymptote_debug = fm.asymptote(rustc, mb["bustc-debug"])
    testcase.assertAlmostEqual(asymptote_debug, 0.99, delta=0.05,
                               msg="statements asymptote, debug, moved: %.3f" % asymptote_debug)
    testcase.assertLess(asymptote_debug, 1.05,
                        "bustc-debug no longer loses the slope to rustc; the report says it does")

    # 2. So ten times is not reachable at any size, and two times only below a fence.
    testcase.assertIsNone(fm.crossing(rustc, release, 10),
                          "a size now reaches 10x; the ladder and the report disagree")
    fence_2x = fm.crossing(rustc, release, 2)
    testcase.assertIsNotNone(fence_2x)
    testcase.assertTrue(10000 < fence_2x < 22000,
                        "the 2x fence moved out of the measured range: %r" % fence_2x)

    # 3. The ratio falls with size -- on the *measured* peaks, not on the fitted line,
    #    which is monotone by construction and could not fail this assertion.
    points = rungs(artifact)
    sizes = sorted(lines for lines, _ in points["rustc"])
    by_size = {arm: dict(points[arm]) for arm in ("rustc", "bustc-release")}
    ratios = [by_size["rustc"][size] / by_size["bustc-release"][size] for size in sizes]
    for lower, higher in zip(ratios, ratios[1:]):
        testcase.assertGreater(lower, higher, "the measured ratio is not falling: %s" % ratios)
    testcase.assertAlmostEqual(ratios[-1], 1.82, delta=0.06,
                               msg="ratio at 20k moved: %.2f" % ratios[-1])
    testcase.assertGreater(ratios[0], 4.0,
                           "the ratio at the smallest rung is no longer the biggest number")
    testcase.assertLess(ratios[-1], asymptote + 0.9,
                        "the top rung is no longer inside the ceiling's neighbourhood")

    # 4. The fits are trustworthy to their own stated error, not to zero.
    for arm, bound in (("bustc-release", 0.5), ("bustc-debug", 0.5), ("rustc", 2.0)):
        held = abs(fit[arm]["held_out_pct"])
        testcase.assertLessEqual(held, bound,
                                 "%s held-out residual %.2f%% exceeds %.1f%%"
                                 % (arm, held, bound))

    # 5. Ten times by a slope cut alone is a ~90% cut, and at 20k the floor stops it.
    testcase.assertAlmostEqual(fit["rustc"]["slope_kb_per_1k_lines"]
                               / fit["bustc-release"]["slope_kb_per_1k_lines"],
                               asymptote, places=9, msg="the ceiling is not the slope ratio")
    budget, target = fm.slope_budget(rustc, release[0], 20000, 10)
    testcase.assertGreater(budget, 0, "no slope reaches 10x at 20k")
    testcase.assertLess(budget / release[1], 0.10,
                        "the 10x slope budget at 20k is no longer a ~90% cut")


class FloorMath(unittest.TestCase):
    def test_fit_recovers_the_line_it_was_given(self):
        points = [(1000 * i, 5_000 + 3_000 * i) for i in range(1, 5)]
        f = fm.fit(points)
        self.assertAlmostEqual(f["floor_kb"], 5_000, places=6)
        self.assertAlmostEqual(f["slope_kb_per_1k_lines"], 3_000, places=6)
        self.assertAlmostEqual(f["held_out_pct"], 0.0, places=6)

    def test_held_out_is_scored_on_the_point_the_fit_never_saw(self):
        # A curve that bends: interpolation is exact, the extrapolation is not.
        points = [(1000, 10_000), (2000, 20_000), (3000, 30_000), (4000, 50_000)]
        f = fm.fit(points)
        self.assertGreater(abs(f["held_out_pct"]), 5.0)

    def test_crossing_sign_says_whether_the_size_exists(self):
        # Falling ratio: 6x at zero lines, 1x in the limit. Ten is already behind us.
        self.assertIsNone(fm.crossing((60.0, 3.0), (10.0, 3.0), 10))
        # A ratio that rises with size has a real crossing.
        self.assertAlmostEqual(fm.crossing((10.0, 9.0), (10.0, 1.0), 2), 10.0 / 7.0 * 1000, places=6)

    def test_the_ceiling_ignores_the_floors(self):
        rustc, bustc = (60.0, 3.0), (10.0, 1.5)
        self.assertAlmostEqual(fm.asymptote(rustc, bustc), 2.0, places=9)
        self.assertAlmostEqual(fm.asymptote((600.0, 3.0), (1.0, 1.5)), 2.0, places=9)

    def test_the_measured_ladder_supports_the_claim(self):
        assert_the_claim(self, load())

    def test_the_claim_fails_on_a_mutated_measurement(self):
        """A ladder whose bustc peaks are 10% lower must not pass: a gate that cannot
        fail on a wrong measurement is decoration."""
        artifact = load()
        for case, arms in artifact["cases"].items():
            if case.startswith("statements:"):
                for arm in ("bustc-release", "bustc-debug"):
                    arms[arm]["peak_kb"] = [int(p * 0.90) for p in arms[arm]["peak_kb"]]
                    arms[arm]["median_kb"] = int(arms[arm]["median_kb"] * 0.90)
        with self.assertRaises(AssertionError):
            assert_the_claim(self, artifact)

    def test_the_claim_fails_on_a_debug_only_regression(self):
        """The debug arm is the one that loses the slope; an assertion that only sees
        release would let it drift 20% without a word."""
        artifact = load()
        for case, arms in artifact["cases"].items():
            if case.startswith("statements:"):
                arms["bustc-debug"]["peak_kb"] = [int(p * 1.20)
                                                  for p in arms["bustc-debug"]["peak_kb"]]
        with self.assertRaises(AssertionError):
            assert_the_claim(self, artifact)

    def test_a_failed_rep_leaves_the_median_and_a_dead_rung_is_not_a_point(self):
        artifact = load()
        row = artifact["cases"]["statements:10k"]["bustc-release"]
        before = [p for p, e in zip(row["peak_kb"], row["exits"]) if e == 0]
        row["exits"] = [1, 1, 1]
        with self.assertRaises(AssertionError):
            rungs(artifact)
        row["exits"] = [1, 1, 0]
        self.assertEqual(dict(rungs(artifact)["bustc-release"])[row["lines"]], before[-1])

    def test_an_empty_ladder_is_a_failure(self):
        artifact = load()
        artifact["cases"] = {}
        with self.assertRaises(AssertionError):
            fits(artifact)


if __name__ == "__main__":
    unittest.main()
