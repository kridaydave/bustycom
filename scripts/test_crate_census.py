#!/usr/bin/env python3
"""The rules of the crate census floor (`scripts/crate_census.py`), on fictions.

One question decides whether the count is a fact or a habit: **what it takes to walk
the number down.** Three nights of "11, then 10, then 11" came from censuses of one
hand-run over another trunk, and no file could say whether the last one was worse.
So the cases here are about the floor's two directions:

* a crate that leaves the compiled set fails **by name**, with the status it has now,
  not as a total that moved;
* a run that cannot pin what it measured -- no build manifest, a binary built at
  another commit, a reference arm on another rustc, a lock that resolved other crate
  versions, a target directory another tree left -- publishes no number at all;
* a rerun that disagrees with itself is a defect in the instrument and is refused;
* `compiled` and `consumable` are two numbers and neither can stand in for the other.

No compiler runs: every case is a measurement of fictions and the rules are pure.
"""

import contextlib
import copy
import io
import json
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import crate_census  # noqa: E402

FLOOR = {
    "compiled": 2,
    "crates": ["alpha 1.0.0", "beta 1.0.0"],
    "crates_total": 3,
    "profile": "release",
    "jobs": 1,
    "lockfile_sha256": "aa" * 32,
}

MEASUREMENT = {
    "summary": {"sha": "0123456789abcdef", "short": "012345678", "bustc_md5": "cd" * 16,
                "sha_source": "the build manifest beside the binary"},
    "master": "0123456789abcdef",
    "rustc": "rustc 1.96.1 (31fca3adb 2026-06-26)",
    "profile": "release",
    "jobs": 1,
    "tree": {"lockfile_sha256": "aa" * 32},
    "counts": {"crates": 3, "compiled": 2},
    "rows": [
        {"package": "alpha 1.0.0", "status": "compiled"},
        {"package": "beta 1.0.0", "status": "compiled"},
        {"package": "gamma 1.0.0", "status": "refused",
         "first_wall": {"file": "gamma/src/lib.rs", "line": 7}},
    ],
    "consumable": {"alpha 1.0.0": {"consumable": True, "consumed_by": ["beta 1.0.0"]},
                   "beta 1.0.0": {"consumable": False, "consumed_by": []}},
    "attempt": {"target": "distance/work/target-bustc"},
    "bustc": {"commit": {"checkout_matches": True}},
    "determinism": {"reps": 2, "agree": True, "counts": [2, 2], "differing": []},
}


def moved(**changes):
    """A copy of the measurement with fields moved -- the mutation each case is about."""
    after = copy.deepcopy(MEASUREMENT)
    for key, value in changes.items():
        if isinstance(value, dict) and isinstance(after.get(key), dict):
            after[key] = dict(after[key], **value)
        else:
            after[key] = value
    return after


def problems(measurement, floor=FLOOR, pin="1.96.1"):
    return crate_census.problems(measurement, floor, pin)


def refusal(needles, found):
    return [needle for needle in needles if not any(needle in problem for problem in found)]


class TheTwoCountsAreDifferent(unittest.TestCase):
    def test_a_compiled_crate_no_dependent_read_is_not_consumable(self):
        # beta compiles and nothing in the tree consumes it: the census counts it as a
        # compile and does not count it as consumable. Reading one as the other is how
        # "11 of 22" came to sound like more than it is.
        self.assertEqual(crate_census.compiled_names(MEASUREMENT), ["alpha 1.0.0", "beta 1.0.0"])
        self.assertEqual(crate_census.consumable_names(MEASUREMENT), ["alpha 1.0.0"])

    def test_the_headline_names_both_numbers(self):
        line = crate_census.headline(MEASUREMENT)
        self.assertIn("2 of 3 crates compile", line)
        self.assertIn("1 of the 2 are consumable", line)

    def test_the_headline_pins_the_sha_and_the_binary(self):
        line = crate_census.headline(MEASUREMENT)
        self.assertIn("012345678", line)
        self.assertNotIn("unpinned", line)
        self.assertIn("cdcdcdcd", line)
        self.assertIn("--jobs 1", line)


class ACrateLeavingTheSet(unittest.TestCase):
    def lower(self):
        return moved(
            rows=[{"package": "alpha 1.0.0", "status": "compiled"},
                  {"package": "beta 1.0.0", "status": "blocked", "blocked_by": "gamma 1.0.0",
                   "first_wall": None},
                  {"package": "gamma 1.0.0", "status": "refused",
                   "first_wall": {"file": "signature.rs", "line": 9}}],
            counts={"crates": 3, "compiled": 1},
        )

    def test_the_failure_names_the_crate_and_what_it_is_now(self):
        found = problems(self.lower())
        self.assertEqual(len(found), 1, found)
        self.assertIn("beta 1.0.0 compiled at the floor and does not now", found[0])
        self.assertIn("blocked behind gamma", found[0])

    def test_one_crate_short_is_not_reported_as_a_total(self):
        # The count moved too, and the count is the same fact. A second sentence about
        # "10 of 22" beside the name is a report a reader has to reconcile.
        self.assertFalse([problem for problem in problems(self.lower()) if "crates and the floor is" in problem])

    def test_the_measurement_that_holds_the_floor_passes(self):
        self.assertEqual(problems(MEASUREMENT), [])

    def test_a_crate_that_compiled_beyond_the_floor_is_slack_not_a_failure(self):
        more = moved(rows=MEASUREMENT["rows"] + [{"package": "delta 1.0.0", "status": "compiled"}],
                     counts={"crates": 4, "compiled": 3})
        self.assertEqual(problems(more), [])
        self.assertEqual(crate_census.slack(more, FLOOR), ["delta 1.0.0"])
        self.assertIn("met with 1 crate(s) of slack", crate_census.verdict(more, FLOOR, []))


class NoNumberFromAnUnpinnedRun(unittest.TestCase):
    def test_no_build_manifest_publishes_no_count(self):
        found = problems(moved(summary={"sha": None, "sha_source": "no build manifest beside the binary"},
                               bustc={"commit": {}}))
        self.assertEqual(refusal(["no commit", "build_manifest"], found), [], found)

    def test_a_binary_built_at_another_commit_describes_the_binary(self):
        found = problems(moved(bustc={"commit": {"checkout_matches": False}}))
        self.assertEqual(refusal(["built at", "describes the binary"], found), [], found)

    def test_a_reference_arm_on_another_rustc_is_another_field(self):
        found = problems(moved(rustc="rustc 1.99.0 (b940084d7 2026-09-28)"))
        self.assertEqual(refusal(["rust-toolchain.toml", "pins 1.96.1"], found), [], found)

    def test_a_lock_that_moved_is_named_as_a_different_tree(self):
        found = problems(moved(tree={"lockfile_sha256": "bb" * 32}))
        self.assertEqual(refusal(["Cargo.lock", "not a crate that stopped compiling"], found), [], found)

    def test_a_target_directory_the_run_did_not_create_is_a_cached_artifact(self):
        found = problems(moved(attempt={"target": "compiler/target"}))
        self.assertEqual(refusal(["compiler/target", "not a directory this run created"], found), [], found)

    def test_a_wider_job_count_is_another_field(self):
        self.assertEqual(refusal(["--jobs 1"], problems(moved(jobs=4))), [])

    def test_a_wrong_profile_is_another_field(self):
        self.assertEqual(refusal(["--profile"], problems(moved(profile="dev"))), [])

    def test_a_field_that_shrank_is_not_the_same_census(self):
        # A break in the middle of the graph takes its dependents out of the field
        # entirely: cargo never hands them to the compiler, so "9 of 20" reads as a
        # better ratio than the "10 of 22" it replaced.
        found = problems(moved(counts={"crates": 2, "compiled": 2}))
        self.assertEqual(refusal(["field is 2 crates", "was written over 3", "denominator"], found), [], found)

    def test_a_disagreeing_rerun_is_named_rather_than_published(self):
        found = problems(moved(determinism={
            "reps": 2, "agree": False, "counts": [2, 1],
            "differing": [{"package": "beta 1.0.0", "statuses": ["compiled", "refused"]}]}))
        self.assertEqual(refusal(["disagrees with itself", "beta 1.0.0"], found), [], found)


class AComparisonIsNotAMeasurement(unittest.TestCase):
    """`--check` without an artifact compiles nothing, and its output has to say so.

    The ordinary case is a branch behind a floor-raising landing: its committed floor names
    11, master's names 12, and the crate in the difference compiles fine. The sentence used
    to read "`anyhow` leaves the floor: a crate that compiled on master and does not here",
    which is a regression claim this command never measured — the same class of defect as an
    instrument that names a reading it did not take.
    """

    def test_the_branch_half_names_its_basis(self):
        lines = crate_census.comparison_lines(
            {"compiled": 11, "crates": ["alpha 1.0.0"], "crates_total": 3},
            {"compiled": 12, "crates": ["alpha 1.0.0", "beta 1.0.0"], "crates_total": 3},
            "origin/master", [])
        self.assertIn("floor: comparing committed files only, nothing was compiled", lines,
                      "a branch comparison does not say that nothing was compiled, so a list "
                      "difference reads as a measurement")
        self.assertTrue(lines[1].startswith("floor: 11 compiled on this branch, 12 on origin/master"),
                        lines[1])

    def test_a_name_in_the_difference_is_a_list_difference(self):
        found = crate_census.branch_problems(
            {"compiled": 1, "crates": ["alpha 1.0.0"], "crates_total": 3},
            {"compiled": 2, "crates": ["alpha 1.0.0", "beta 1.0.0"], "crates_total": 3})
        self.assertEqual(refusal(["beta 1.0.0", "present in master's list and absent from this "
                                 "branch's"], found), [], found)
        self.assertFalse([problem for problem in found if "compiled on master" in problem],
                         "a crate absent from a committed list is still reported as having "
                         "compiled on master: nothing was compiled to know that")

    def test_the_count_difference_names_the_two_lists(self):
        found = crate_census.branch_problems(
            {"compiled": 1, "crates": ["alpha 1.0.0"], "crates_total": 3},
            {"compiled": 2, "crates": ["alpha 1.0.0", "beta 1.0.0"], "crates_total": 3})
        self.assertEqual(refusal(["the committed floor names 1 crates and master's names 2"], found),
                         [], found)


class TheFloorOnlyRises(unittest.TestCase):

    def test_a_branch_that_left_the_floor_alone_passes(self):
        self.assertEqual(crate_census.branch_problems(FLOOR, FLOOR), [])

    def test_a_branch_that_raised_the_floor_passes(self):
        raised = {"compiled": 3, "crates": ["alpha 1.0.0", "beta 1.0.0", "gamma 1.0.0"], "crates_total": 3}
        self.assertEqual(crate_census.branch_problems(raised, FLOOR), [])

    def test_a_branch_that_shrank_the_field_is_refused(self):
        # `crates_total` is in the floor so that a regression that removes a crate's
        # dependents from the census cannot lower the denominator instead of the count.
        found = crate_census.branch_problems(dict(FLOOR, crates_total=2), FLOOR)
        self.assertEqual(refusal(["denominator is part of the number"], found), [], found)

    def test_a_floor_whose_count_and_names_disagree_is_not_a_floor(self):
        with self.assertRaises(SystemExit):
            crate_census.floor_of({"compiled": 3, "crates": ["alpha 1.0.0"], "crates_total": 3}, "the floor")

    def test_a_floor_with_no_field_size_is_not_a_floor(self):
        # Omission is the dodge: a floor that does not say how many crates the field
        # held cannot be checked against a field that shrank.
        with self.assertRaises(SystemExit):
            crate_census.floor_of({"compiled": 2, "crates": ["alpha 1.0.0", "beta 1.0.0"]}, "the floor")

    def test_the_writer_refuses_without_as_writer(self):
        buffer = io.StringIO()
        with contextlib.redirect_stdout(buffer):
            code = crate_census.raise_floor(
                type("Args", (), {"as_writer": False, "artifact": None, "repin": False, "text": True})())
        self.assertEqual(code, 2)
        self.assertIn("--as-writer", buffer.getvalue())

    def test_the_writer_writes_the_names_and_the_count_they_add_up_to(self):
        with tempfile.TemporaryDirectory() as scratch:
            floor = os.path.join(scratch, "floor.json")
            artifact = os.path.join(scratch, "distance-run.json")
            with open(artifact, "w", encoding="utf-8") as f:
                json.dump(MEASUREMENT, f)
            saved = crate_census.FLOOR
            crate_census.FLOOR = floor
            try:
                with contextlib.redirect_stdout(io.StringIO()):
                    code = crate_census.raise_floor(
                        type("Args", (), {"as_writer": True, "artifact": artifact, "repin": False,
                                          "text": True})())
                self.assertEqual(code, 0)
                with open(floor, encoding="utf-8") as f:
                    written = json.load(f)
            finally:
                crate_census.FLOOR = saved
        self.assertEqual(written["compiled"], 2)
        self.assertEqual(written["crates"], ["alpha 1.0.0", "beta 1.0.0"])
        self.assertEqual(written["measured"]["sha"], "0123456789abcdef")
        self.assertEqual(written["lockfile_sha256"], "aa" * 32)
        self.assertIn("consumable", written["why"])

    def test_the_writer_refuses_a_measurement_below_the_floor(self):
        lower = moved(rows=[{"package": "alpha 1.0.0", "status": "compiled"},
                            {"package": "beta 1.0.0", "status": "refused",
                             "first_wall": {"file": "x.rs", "line": 1}}],
                      counts={"crates": 3, "compiled": 1})
        with tempfile.TemporaryDirectory() as scratch:
            floor = os.path.join(scratch, "floor.json")
            artifact = os.path.join(scratch, "distance-run.json")
            with open(floor, "w", encoding="utf-8") as f:
                json.dump(FLOOR, f)
            with open(artifact, "w", encoding="utf-8") as f:
                json.dump(lower, f)
            saved = crate_census.FLOOR
            crate_census.FLOOR = floor
            try:
                buffer = io.StringIO()
                with contextlib.redirect_stdout(buffer):
                    code = crate_census.raise_floor(
                        type("Args", (), {"as_writer": True, "artifact": artifact, "repin": False,
                                          "text": True})())
            finally:
                crate_census.FLOOR = saved
            with open(floor, encoding="utf-8") as f:
                untouched = json.load(f)
        self.assertEqual(code, 2)
        self.assertIn("only rises", buffer.getvalue())
        self.assertEqual(untouched, FLOOR)


class RepinningTheTree(unittest.TestCase):
    """A fixture whose lock changed on purpose is a deliberate rewrite, not a raise.

    `--repin` is the only way through, and it is a flag rather than a default because
    a lock that moved on its own is the case the rule exists for: the crate names are
    then names in a different tree, and a count difference between the two is not a
    crate that stopped compiling.
    """

    def write_with(self, measurement, repin):
        with tempfile.TemporaryDirectory() as scratch:
            floor = os.path.join(scratch, "floor.json")
            artifact = os.path.join(scratch, "distance-run.json")
            with open(floor, "w", encoding="utf-8") as f:
                json.dump(FLOOR, f)
            with open(artifact, "w", encoding="utf-8") as f:
                json.dump(measurement, f)
            saved = crate_census.FLOOR
            crate_census.FLOOR = floor
            try:
                buffer = io.StringIO()
                with contextlib.redirect_stdout(buffer):
                    code = crate_census.raise_floor(
                        type("Args", (), {"as_writer": True, "artifact": artifact, "repin": repin,
                                          "text": True})())
                with open(floor, encoding="utf-8") as f:
                    written = json.load(f)
            finally:
                crate_census.FLOOR = saved
        return code, written, buffer.getvalue()

    def test_a_new_lock_refuses_a_raise_until_it_is_named_deliberately(self):
        code, written, output = self.write_with(moved(tree={"lockfile_sha256": "bb" * 32}), repin=False)
        self.assertEqual(code, 2)
        self.assertIn("Cargo.lock", output)
        self.assertEqual(written, FLOOR)

    def test_repin_writes_the_lock_the_measurement_saw(self):
        code, written, _ = self.write_with(moved(tree={"lockfile_sha256": "bb" * 32}), repin=True)
        self.assertEqual(code, 0)
        self.assertEqual(written["lockfile_sha256"], "bb" * 32)
        self.assertEqual(written["crates_total"], 3)


class TheMutationTableFires(unittest.TestCase):
    def test_every_rule_fires_on_its_own_mutation(self):
        buffer = io.StringIO()
        with contextlib.redirect_stdout(buffer):
            code = crate_census.mutate()
        output = buffer.getvalue()
        self.assertEqual(code, 0, output)
        self.assertIn("0 failure(s)", output)
        self.assertNotIn("FAIL", output)


if __name__ == "__main__":
    unittest.main()
