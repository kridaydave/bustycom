"""The store-peak instrument's arithmetic, gate and fingerprint.

The published store ratios divided **arena bytes** by rustc's **whole-process**
peak. This instrument measures the store's own process, so the two things these
tests pin are (a) the arithmetic between a MiB peak, a decimal-MB arena counter
and the ratio against rustc, and (b) that a run which measured nothing fails
instead of passing on a default.

Run with the other self-checks: python3 -m unittest discover -s harness/tests
"""

import json
import os
import re
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "scripts"))

import check_claims  # noqa: E402
import check_ratios  # noqa: E402
import store_peak  # noqa: E402

# The measured 1M rows this instrument has to reproduce from the store's own
# counters: experiments/store-peak/peak.json, and the artifact the plan's 1M row
# was read from (reserved 91,574,620 B, HIR 59,664,372 B = 4,972,031 x 12).
FIXTURE_CLAIMS = os.path.join(ROOT, "harness", "tests", "fixtures", "claims", "real-source.json")
RESERVED_1M = 91_574_620
RESERVED_1M_FOLDED = 71_046_868
PEAK_1M_MIB = 201.774


def row(tier="1m", shape="path-row", rep=1, peak=PEAK_1M_MIB, reserved=RESERVED_1M,
        defs=181069, exit=0, pss=None, shape_reported=None, spans_out=0,
        def_hits=None, store_defs=None, store_hir=None, hir_bytes=None):
    if pss is None:
        pss = peak - 1.5 if peak is not None else None
    return {
        "tier": tier, "lines": {"250k": 250000, "500k": 500000, "1m": 1000000}.get(tier, tier),
        "shape": shape, "rep": rep,
        "fixture_sha256": "abc",
        "process_peak": {"mib": peak, "maxrss_kb": int(peak * 1024) if peak else None},
        "tree_pss": {"peak_mib": pss, "samples": 250},
        "arenas": {"reserved_mb": reserved / 1e6, "payload_mb": reserved / 1e6 * 0.9,
                   "reserved_bytes": reserved, "payload_bytes": int(reserved * 0.9),
                   "hir_bytes": (hir_bytes if hir_bytes is not None
                                 else (59_664_372 if shape == "path-row" else 39_136_620))},
        "query": {"defs": defs, "def_hits": def_hits if def_hits is not None else defs,
                  "spans_in_file": store_hir if store_hir is not None else defs,
                  "spans_out_of_file": spans_out},
        "store_rows": {"defs": store_defs if store_defs is not None else defs,
                       "hir": store_hir if store_hir is not None else defs},
        "exit": exit,
        "shape_reported": shape if shape_reported is None else shape_reported,
    }


class MiBAndDecimalMB(unittest.TestCase):
    """A peak is MiB from kB/1024; an arena row is decimal MB. Never mixed."""

    def test_peak_is_kb_over_1024(self):
        self.assertAlmostEqual(store_peak.mib_of_kb(226_056), 220.7578125)

    def test_a_decimal_mb_row_converts_before_it_is_subtracted(self):
        # 111.46 MB is 106.30 MiB, not 111.46 MiB: the 4.86% a mixed-basis
        # subtraction would quietly hand back.
        self.assertAlmostEqual(store_peak.mib_of_decimal_mb(91.575), 87.33, places=2)
        peak = PEAK_1M_MIB
        self.assertAlmostEqual(store_peak.overhead_mib(peak, RESERVED_1M), 114.4, places=1)
        # 201.77 - 91.58 = 110.20 would be the wrong, mixed-basis answer.
        self.assertGreater(store_peak.overhead_mib(peak, RESERVED_1M), 110.20)

    def test_the_arena_basis_ratio_reproduces_the_published_row(self):
        # The published 1M path-row row is 94.09 MB: the arena counters plus the
        # 2.52 MB metadata index term. 94.09 MB is 89.74 MiB, and against rustc's
        # measured 8,318.6 / 8,509.6 MiB that is 92.7-94.8x, exactly what
        # claim-ledger PG-6 prints.
        lo, hi = store_peak.arena_basis_ratio(
            RESERVED_1M + store_peak.PUBLISHED_METADATA_BYTES)
        self.assertEqual((round(lo, 1), round(hi, 1)), (92.7, 94.8))
        self.assertAlmostEqual(
            (RESERVED_1M + store_peak.PUBLISHED_METADATA_BYTES) / 1e6, 94.09, places=2)
        # The folded shape is the other published row, 73.57 MB = 118.6-121.3x.
        lo, hi = store_peak.arena_basis_ratio(
            RESERVED_1M_FOLDED + store_peak.PUBLISHED_METADATA_BYTES)
        self.assertEqual((round(lo, 1), round(hi, 1)), (118.6, 121.3))

    def test_the_peak_basis_ratio_is_the_other_number(self):
        lo, hi = store_peak.peak_basis_ratio(PEAK_1M_MIB)
        self.assertEqual((round(lo, 1), round(hi, 1)), (41.2, 42.2))
        # And it is not the arena ratio, which is the point of measuring it.
        lo2, hi2 = store_peak.arena_basis_ratio(
            RESERVED_1M + store_peak.PUBLISHED_METADATA_BYTES)
        self.assertGreater(lo2, lo * 2)

    def test_a_row_carries_its_three_numbers(self):
        made = store_peak._row("1m", 1000000, "path-row", 1, {
            "maxrss_kb": 226056, "tree_pss_kb": 224_200, "pss_samples": 250,
            "rss_interval_s": 0.01, "wall_ms": 3000, "exit": 0,
            "rss_series_path": "rss/1m-path-row-rep1.csv"}, {
            "reserved_bytes": RESERVED_1M, "payload_bytes": 79_761_378,
            "hir_bytes": 59_664_372, "shape": "path-row",
            "query": {"defs": 181069, "def_hits": 181069, "spans_out_of_file": 0}},
            "abc")
        self.assertEqual(made["process_peak"]["mib"], 220.758)
        self.assertAlmostEqual(made["overhead_mib"], 133.425, places=3)
        self.assertAlmostEqual(made["overhead_vs_published_mib"], 131.022, places=3)
        self.assertEqual(made["peak_basis_ratio"], [37.7, 38.5])
        self.assertEqual(made["arena_basis_ratio_published_row"], [92.7, 94.8])
        self.assertEqual(made["shape_reported"], "path-row")


ROOT_README = os.path.join(ROOT, "README.md")

# A range separator may be a hyphen, an en dash or an em dash: the number is the
# claim, the punctuation is not, and the page is free to spell it any of the three.
_DEAD_DASHES = str.maketrans({chr(0x2013): "-", chr(0x2014): "-", chr(0x2212): "-"})


def by_value(text):
    """Whitespace collapsed and every dash normalised, for comparing two writings."""
    return " ".join(text.translate(_DEAD_DASHES).split())


def root_store_peak_problems(text, artifact):
    """The repo README's store-peak rows are a second publication of this artifact.

    No block markers and no renderer reach them, so this is the only thing that
    sees a stale row: the two process peaks, the peak-basis pair and the bullet
    that quotes the folded one. Every figure is re-derived from `peak.json`.
    """
    rows = {r["shape"]: r for r in artifact["summary"]["ratios"]["rows"]}
    path, fold = rows["path-row"], rows["folded"]
    want = [
        "| The flat store's own process at 1M, folded | **%.1f MiB** |"
        % fold["store_process_peak_mib"],
        "| The same store, a path row per node | **%.1f MiB** |"
        % path["store_process_peak_mib"],
        "**%.1f–%.1f×** (folded), **%.1f–%.1f×** (path row)"
        % (fold["peak_basis_ratio"][0], fold["peak_basis_ratio"][1],
           path["peak_basis_ratio"][0], path["peak_basis_ratio"][1]),
        "store-only (%.1f–%.1f× folded" % (fold["peak_basis_ratio"][0],
                                           fold["peak_basis_ratio"][1]),
    ]
    seen = by_value(text)
    return [w for w in want if by_value(w) not in seen]


class TheRootReadmeIsChecked(unittest.TestCase):
    """A number the README prints with no marker and no renderer still has an artifact."""

    artifact = os.path.join(ROOT, "experiments", "store-peak", "peak.json")

    def test_the_store_peak_rows_rederive(self):
        with open(self.artifact) as f:
            data = json.load(f)
        with open(ROOT_README) as f:
            text = f.read()
        self.assertEqual(root_store_peak_problems(text, data), [])

    def test_a_moved_peak_in_the_root_readme_fails(self):
        with open(self.artifact) as f:
            data = json.load(f)
        with open(ROOT_README) as f:
            text = f.read()
        moved = text.replace("**201.8 MiB**", "**220.8 MiB**", 1)
        self.assertNotEqual(moved, text, "the README no longer prints the path-row peak")
        self.assertTrue(root_store_peak_problems(moved, data),
                        "a stale path-row peak passed the check")

    def test_a_moved_bullet_in_the_root_readme_fails(self):
        with open(self.artifact) as f:
            data = json.load(f)
        with open(ROOT_README) as f:
            text = f.read()
        moved = re.sub(r"store-only \(53\.3[-\u2013\u2014]54\.6× folded",
                       "store-only (49.3-50.5× folded", text, count=1)
        self.assertNotEqual(moved, text)
        self.assertTrue(root_store_peak_problems(moved, data))


class Slope(unittest.TestCase):
    def test_the_held_out_residual_is_a_property_of_the_series(self):
        fit = store_peak.least_squares([(250000, 57.1), (500000, 111.7), (1000000, 220.8)])
        self.assertEqual(fit["rungs"], [250000, 500000, 1000000])
        self.assertAlmostEqual(fit["slope_mib_per_mloc"], 218.3, places=0)
        held = fit["held_out"]
        self.assertEqual(held["lines"], 1000000)
        self.assertEqual(held["trained_on"], [250000, 500000])
        self.assertLess(abs(held["residual_pct"]), 1.0)

    def test_one_rung_is_not_a_fit(self):
        self.assertIsNone(store_peak.least_squares([(1000000, 220.8)]))


class Gate(unittest.TestCase):
    def test_an_empty_plan_fails(self):
        problems = store_peak.gate([], ["250k", "500k", "1m"], 2)
        self.assertTrue(problems)
        self.assertIn("zero cases", problems[0])

    def test_a_missing_rep_fails(self):
        rows = [row("1m", "path-row", 1), row("1m", "folded", 1)]
        problems = store_peak.gate(rows, ["1m"], 2)
        self.assertTrue(any("of 2 reps" in p for p in problems))

    def test_a_complete_plan_passes(self):
        rows = []
        for rep in (1, 2):
            rows.append(row("1m", "path-row", rep))
            rows.append(row("1m", "folded", rep))
        self.assertEqual(store_peak.gate(rows, ["1m"], 2), [])

    def test_every_way_a_row_can_be_broken_names_itself(self):
        unseen = row()
        unseen["tree_pss"] = {"peak_mib": None, "samples": 0}
        short_walk = row()
        short_walk["store_rows"]["hir"] = 999
        cases = [
            (row(defs=0), "resolved no definition"),
            (row(def_hits=0), "of 181069 definitions resolved"),
            (short_walk, "HIR rows bounded"),
            (row(hir_bytes=0), "so the arenas row is not a measurement"),
            (row(store_defs=999), "the store holds 999"),
            (row(spans_out=3), "outside their file"),
            (row(exit=101), "exit 101"),
            (unseen, "no tree PSS sample"),
            (row(shape_reported="folded"), "store says folded"),
            (row(peak=None), "no ru_maxrss"),
        ]
        for broken, expected in cases:
            problems = store_peak.gate([broken] * 2, ["1m"], 2)
            self.assertTrue(any(expected in p for p in problems), (expected, problems))


class Fingerprint(unittest.TestCase):
    def fixtures(self, sha="106f0e23"):
        return {"1m": {"lines": 1000000, "files": 8570, "bytes": 25541619, "sha256": sha}}

    def test_identical_fingerprints_compare_clean(self):
        rows = [row("1m", "path-row", 1), row("1m", "folded", 2, reserved=RESERVED_1M_FOLDED)]
        fp = store_peak.fingerprint(rows, self.fixtures())
        problems, drift, fatal, compared = store_peak.compare_fingerprints(fp, fp)
        self.assertEqual(problems, [])
        self.assertEqual((drift, fatal), ([], []))
        self.assertEqual(compared["tiers"], ["1m"])

    def test_a_moved_fixture_fails_and_names_the_field(self):
        rows = [row("1m", "path-row", 1)]
        committed = store_peak.fingerprint(rows, self.fixtures())
        measured = store_peak.fingerprint(rows, self.fixtures(sha="deadbeef"))
        problems, drift, fatal, _ = store_peak.compare_fingerprints(committed, measured)
        self.assertTrue(any("1m.sha256" in p for p in problems), problems)
        self.assertTrue(any("1m.sha256" in p for p in drift), drift)
        self.assertEqual(fatal, [])

    def test_a_moved_arena_byte_fails_and_names_the_row(self):
        committed = store_peak.fingerprint([row("1m", "path-row", 1)], self.fixtures())
        measured = store_peak.fingerprint([row("1m", "path-row", 1, reserved=111_000_000)],
                                          self.fixtures())
        problems, drift, _, _ = store_peak.compare_fingerprints(committed, measured)
        self.assertTrue(any("reserved_bytes" in p for p in problems), problems)
        self.assertTrue(any("reserved_bytes" in p for p in drift), drift)

    def test_the_coverage_line_counts_rows_from_the_artifact_not_from_skips(self):
        committed = store_peak.fingerprint(
            [row("1m", "path-row", 1), row("1m", "folded", 1, reserved=RESERVED_1M_FOLDED),
             row("500k", "path-row", 1, reserved=55_734_384),
             row("500k", "folded", 1, reserved=42_049_000)],
            dict(self.fixtures(), **{"500k": {"lines": 500000, "files": 4287,
                                              "bytes": 12720336, "sha256": "y"}}))
        measured = store_peak.fingerprint(
            [row("1m", "path-row", 1), row("1m", "folded", 1, reserved=RESERVED_1M_FOLDED)],
            self.fixtures())
        problems, _, _, compared = store_peak.compare_fingerprints(committed, measured)
        self.assertEqual(problems, [])
        self.assertEqual(compared["of_rows"], 4)
        self.assertEqual(len(compared["rows"]), 2)
        text = store_peak.render({"instrument": {"process_peak": "-", "tree_pss": "-"},
                                  "summary": {"per_rung": [], "slope": {},
                                              "ratios": {"rustc_peak_mib": [8318.6, 8509.6],
                                                         "note": ""}},
                                  "floor": {}, "verify": {"compared": compared},
                                  "verdict": {"problems": []}})
        self.assertIn("2 of 4 rows", text)
        self.assertNotIn("2 of 6 rows", text)

    def test_a_tier_not_regenerated_is_skipped_and_counted_not_failed(self):
        # `TIERS=1m reproduce.sh` is a legitimate subset. Counting a deliberate
        # subset as a mismatch made the documented command always exit 2.
        committed = store_peak.fingerprint(
            [row("1m", "path-row", 1), row("500k", "path-row", 1, reserved=55_734_384)],
            dict(self.fixtures(), **{"500k": {"lines": 500000, "files": 4287,
                                              "bytes": 12720336, "sha256": "y"}}))
        measured = store_peak.fingerprint([row("1m", "path-row", 1)], self.fixtures())
        problems, _, _, compared = store_peak.compare_fingerprints(committed, measured)
        self.assertEqual(problems, [])
        self.assertEqual(compared["tiers"], ["1m"])
        self.assertEqual(compared["of_tiers"], 2)
        self.assertTrue(any("500k" in line for line in compared["skipped"]), compared)


class VerifyCannotPassOnNothing(unittest.TestCase):
    """A verify that compared nothing is a green check about the job.

    Both holes here were reproduced through the real function before they were
    fixed: an empty `peak.json` exited 0 ("0 of 0 committed tiers compared"), and
    so did an artifact whose whole 1m block had been deleted.
    """

    rows = [row("1m", "path-row", 1), row("1m", "path-row", 2),
            row("1m", "folded", 1, reserved=RESERVED_1M_FOLDED),
            row("1m", "folded", 2, reserved=RESERVED_1M_FOLDED)]

    def setUp(self):
        import tempfile
        self.tmp = tempfile.mkdtemp(prefix="store-peak-verify-")
        self.artifact = os.path.join(self.tmp, "peak.json")
        self.fp = store_peak.fingerprint(self.rows, {"1m": {
            "lines": 1000000, "files": 8570, "bytes": 25541619, "sha256": "abc"}})
        self.patches = []

    def tearDown(self):
        for name, value in self.patches:
            setattr(store_peak, name, value)
        import shutil
        shutil.rmtree(self.tmp, ignore_errors=True)

    def patch(self, name, value):
        self.patches.append((name, getattr(store_peak, name)))
        setattr(store_peak, name, value)

    def verify_against(self, payload):
        with open(self.artifact, "w") as f:
            json.dump(payload, f)
        self.patch("measure", lambda *a, **k: (self.rows, {"1m": {
            "lines": 1000000, "files": 8570, "bytes": 25541619, "sha256": "abc"}}, [], None))
        self.patch("_floor", lambda *a, **k: {"mib": 1.0, "maxrss_kb_range": [1024],
                                              "reps": 1, "instrument": "stub"})
        return store_peak.main(["verify", "--artifact", self.artifact, "--out", self.tmp,
                                "--tiers", "1m", "--reps", "2", "--text"])

    def test_an_empty_artifact_exits_2(self):
        code = self.verify_against({})
        self.assertEqual(code, 2)
        out = json.load(open(os.path.join(self.tmp, "peak.json")))
        problems = out["verdict"]["problems"]
        self.assertTrue(any("no subject" in p for p in problems), problems)
        self.assertTrue(any("not in the artifact" in p for p in problems), problems)
        # A malformed artifact is not drift: reproduce.sh must not blame the tree.
        self.assertEqual(out["verify"]["drift"], [])
        self.assertTrue(out["verify"]["fatal"])

    def test_an_artifact_with_the_1m_block_deleted_exits_2(self):
        code = self.verify_against({"instrument": {}, "verify": {}, "fingerprint": {
            "tiers": {}, "arenas": []}})
        self.assertEqual(code, 2)
        out = json.load(open(os.path.join(self.tmp, "peak.json")))
        problems = out["verdict"]["problems"]
        self.assertTrue(any("measured but not in the artifact" in p for p in problems), problems)
        self.assertEqual(out["verify"]["drift"], [])
        self.assertTrue(out["verify"]["fatal"])

    def test_the_committed_fingerprint_passes_and_names_its_denominator(self):
        payload = {"fingerprint": self.fp, "summary": {"per_rung": []}}
        code = self.verify_against(payload)
        self.assertEqual(code, 0)
        out = json.load(open(os.path.join(self.tmp, "peak.json")))
        self.assertEqual(out["verify"]["compared"]["tiers"], ["1m"])
        self.assertEqual(out["verify"]["compared"]["of_tiers"], 1)


class Rungs(unittest.TestCase):
    def test_a_rung_not_in_the_tier_file_still_means_a_line_count(self):
        self.assertEqual(store_peak.lines_for("250k"), 250000)
        self.assertEqual(store_peak.lines_for("1m"), 1000000)
        self.assertEqual(store_peak.lines_for("300000"), 300000)
        self.assertIsNone(store_peak.lines_for("lots"))

    def test_tier_names_skips_empty_fields(self):
        self.assertEqual(store_peak.tier_names("250k, 500k,,1m"), ["250k", "500k", "1m"])


# What the artifact must contain, written here rather than read out of the
# artifact: a test whose expectations come from the file it tests asserts that the
# file agrees with itself. These are the rungs, shapes and reps the README and the
# plan row are written about.
ARTIFACT_TIERS = ["250k", "500k", "1m"]
ARTIFACT_SHAPES = ("path-row", "folded")
ARTIFACT_REPS = 2


class TheArtifactIsTheInstrument(unittest.TestCase):
    """What the committed artifact says, read the way the PR body reads it."""

    artifact = os.path.join(ROOT, "experiments", "store-peak", "peak.json")

    def setUp(self):
        if not os.path.exists(self.artifact):
            self.skipTest("no committed artifact yet")

    def test_the_artifact_covers_every_rung_shape_and_rep(self):
        data = json.load(open(self.artifact))
        self.assertEqual(data["instrument"]["tiers"], ARTIFACT_TIERS)
        self.assertEqual(tuple(data["instrument"]["shapes"]), ARTIFACT_SHAPES)
        self.assertEqual(data["instrument"]["reps"], ARTIFACT_REPS)
        got = [(r["tier"], r["shape"], r["rep"]) for r in data["rows"]]
        want = [(t, sh, rep) for t in ARTIFACT_TIERS for sh in ARTIFACT_SHAPES
                for rep in range(1, ARTIFACT_REPS + 1)]
        self.assertEqual(sorted(got), sorted(want))
        self.assertEqual(data["verdict"], {"code": 0, "problems": []})

    def test_every_rung_and_shape_is_measured_on_two_reps(self):
        data = json.load(open(self.artifact))
        for tier in ARTIFACT_TIERS:
            for shape in store_peak.SHAPES:
                got = [r for r in data["rows"] if r["tier"] == tier and r["shape"] == shape]
                self.assertEqual(len(got), ARTIFACT_REPS, (tier, shape))
                for r in got:
                    self.assertIsNotNone(r["process_peak"]["mib"])
                    self.assertIsNotNone(r["tree_pss"]["peak_mib"])
                    self.assertEqual(r["query"]["spans_out_of_file"], 0)

    def test_the_1m_row_reproduces_the_published_arena_bytes(self):
        data = json.load(open(self.artifact))
        rows = [r for r in data["rows"] if r["tier"] == "1m"]
        path = next(r for r in rows if r["shape"] == "path-row")
        folded = next(r for r in rows if r["shape"] == "folded")
        self.assertEqual(path["arenas"]["reserved_bytes"], RESERVED_1M)
        self.assertEqual(folded["arenas"]["reserved_bytes"], RESERVED_1M_FOLDED)
        self.assertEqual(path["arenas"]["hir_bytes"], 59_664_372)

    def test_the_metadata_term_is_the_1m_rung_only(self):
        self.assertEqual(store_peak.metadata_bytes_at(1_000_000), 2_520_000)
        self.assertIsNone(store_peak.metadata_bytes_at(500_000))
        small = store_peak._row("500k", 500000, "path-row", 1, {
            "maxrss_kb": 114_368, "tree_pss_kb": 112_000, "pss_samples": 100,
            "rss_interval_s": 0.01, "wall_ms": 1500, "exit": 0,
            "rss_series_path": "rss/500k-path-row-rep1.csv"}, {
            "reserved_bytes": 55_734_384, "payload_bytes": 50_000_000,
            "hir_bytes": 39_778_272, "shape": "path-row",
            "store": {"defs": 90_000, "hir": 2_486_015},
            "query": {"defs": 90_000, "def_hits": 90_000, "spans_in_file": 2_486_015,
                      "spans_out_of_file": 0}}, "abc")
        self.assertIsNone(small["arenas"]["published_row_mb"])
        self.assertIsNone(small["arena_basis_ratio_published_row"])
        self.assertIsNotNone(small["arena_basis_ratio"])

    def test_the_plan_row_can_be_cited_from_the_artifact(self):
        data = json.load(open(self.artifact))
        table = {r["shape"]: r for r in data["summary"]["ratios"]["rows"]}
        self.assertEqual(table["path-row"]["peak_basis_ratio"], [41.2, 42.2])
        self.assertEqual(table["folded"]["peak_basis_ratio"], [53.3, 54.6])


if __name__ == "__main__":
    unittest.main()


class PublishedRatiosAreRendered(unittest.TestCase):
    """A ratio that divides one unit by another looks like a measurement.

    Three review rounds found that class in prose, so the pages carry rendered
    blocks and nothing else may hold a ratio. These tests are the gate: a number
    typed over in a block fails, a ratio line without its operands fails, and a
    ratio outside every block fails.
    """

    artifact = os.path.join(ROOT, "experiments", "store-peak", "peak.json")
    page = "experiments/store-peak/README.md"

    def temp_root(self, text):
        import tempfile
        root = tempfile.mkdtemp(prefix="store-peak-page-")
        os.makedirs(os.path.join(root, "experiments", "store-peak"), exist_ok=True)
        os.makedirs(os.path.join(root, "experiments", "flat-store"), exist_ok=True)
        for rel in ("experiments/store-peak/README.md", "experiments/flat-store/README.md"):
            body = text if rel == self.page else open(os.path.join(ROOT, rel)).read()
            with open(os.path.join(root, rel), "w") as f:
                f.write(body)
        self.addCleanup(__import__("shutil").rmtree, root, True)
        return root

    def test_the_committed_pages_derive_every_ratio(self):
        self.assertEqual(check_ratios.check(self.artifact), [])

    def test_a_number_typed_over_in_a_block_fails(self):
        text = open(os.path.join(ROOT, self.page)).read()
        body = store_peak.block_body(text, "claims")
        moved = body.replace("201.8 MiB", "196.8 MiB", 1)
        self.assertNotEqual(moved, body)
        problems = check_ratios.check(self.artifact, root=self.temp_root(
            text.replace(body, moved)))
        self.assertTrue(any("does not match the artifact" in p for p in problems), problems)

    def test_a_ratio_without_operands_fails(self):
        problems = store_peak.basis_problems("claims", "| peak | 3.77x under the bar |")
        self.assertTrue(problems and "no operands" in problems[0], problems)

    def test_a_ratio_that_divides_mib_by_mb_fails(self):
        problems = store_peak.basis_problems("claims", "| bar | 7.2x (831.9 MiB ÷ 114.82 MB) |")
        self.assertTrue(problems and "divides MiB by MB" in problems[0], problems)

    def test_a_ratio_outside_every_block_fails(self):
        text = open(os.path.join(ROOT, self.page)).read()
        problems = check_ratios.check(self.artifact, root=self.temp_root(
            text + "\nThe store clears the bar by 7.4x.\n"))
        self.assertTrue(any("outside any rendered block" in p for p in problems), problems)

    def test_the_flat_store_page_carries_its_process_block(self):
        text = open(os.path.join(ROOT, "experiments", "flat-store", "README.md")).read()
        self.assertIsNotNone(store_peak.block_body(text, "process"))

    def test_a_mutation_of_the_bar_share_on_the_flat_store_page_fails(self):
        # The line the old exemption left to nothing. Round 3's defect lived here;
        # mutating 12.9-13.2% to 17.9-19.2% must fail the check, not pass it.
        page = "experiments/flat-store/README.md"
        text = open(os.path.join(ROOT, page)).read()
        self.assertIn("10.6–10.9%", text)
        mutated = text.replace("10.6–10.9%", "17.9–19.2%")
        root = self.temp_root_page(page, mutated)
        problems = check_ratios.check(self.artifact, root=root)
        self.assertTrue(any("does not match the artifact" in p for p in problems), problems)

    def temp_root_page(self, page, text):
        import shutil
        import tempfile
        root = tempfile.mkdtemp(prefix="store-peak-page-")
        self.addCleanup(shutil.rmtree, root, True)
        for rel in ("experiments/store-peak/README.md", "experiments/flat-store/README.md"):
            body = text if rel == page else open(os.path.join(ROOT, rel)).read()
            path = os.path.join(root, rel)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w") as f:
                f.write(body)
        return root

    def test_every_notation_a_ratio_is_written_in_is_seen(self):
        seen = ["3.77x", "7.4X", "3.8 times", "12.9–13.2%", "220.8 / 8,318.6", "37.7-38.5×"]
        for token in seen:
            self.assertTrue(store_peak.RATIO_TOKEN.search("the store is " + token),
                            token)
        for prose in ["memory/store-peak/peak.json", "150.0 MB target",
                      "8,318.6–8,509.6 MiB", "1.048576 is"]:
            self.assertIsNone(store_peak.RATIO_TOKEN.search(prose), prose)

    def test_a_bare_number_under_a_ratio_header_fails(self):
        table = ("| shape | x rustc@1M |\n"
                 "|---|---|\n"
                 "| folded | 168.6 |\n")
        problems = store_peak.table_column_problems("claims", table)
        self.assertTrue(problems and "bare number under a ratio header" in problems[0], problems)

    def test_the_foreign_block_is_gated_by_its_own_checker(self):
        # `outside_ratios` skips the real-source block. That is delegation, not an
        # exemption, and this proves it: a mutated number in that block fails
        # check_claims against the fixture artifacts.
        import check_claims
        page = "experiments/flat-store/README.md"
        text = open(os.path.join(ROOT, page)).read()
        begin, end = store_peak.FOREIGN_BLOCKS[0]
        body = text[text.index(begin):text.index(end)]
        mutated_body = __import__("re").sub(r"\d+\.\d+ MB", "999.99 MB", body, count=1)
        self.assertNotEqual(mutated_body, body)
        root = self.temp_root_page(page, text.replace(body, mutated_body))
        try:
            code = check_claims.main(["--artifact", FIXTURE_CLAIMS,
                                      "--tier-artifact", FIXTURE_CLAIMS,
                                      "--readme", os.path.join(root, page), "--text"])
        except SystemExit as exc:  # the check may exit rather than return
            code = exc.code or 1
        self.assertNotEqual(code, 0)
