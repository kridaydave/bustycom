#!/usr/bin/env python3
"""Every gate reads the base its checkout tests against, not whatever origin/master is.

Three scripts ask "which rev am I judging this head against", and until #1116 only one of
them pinned the answer. The conformance gate read `origin/master` outright, which reddened
pull requests on cases master landed after their merge ref was built (#1033, #890, #1112).
The other two reduce `origin/master` to the fork point — `merge-base` — which survives a
master that has moved *ahead* and not one that is *behind*: in a checkout whose fetch is
older than the merge ref, the diff from that older commit carries master's own landings as
if the branch had made them, and `check_derived` then tells a branch that adds one corpus
case that it rewrote `conformance/scoreboard.json` and `conformance/floor.json`. That is
the sentence this file pins, in both directions, for both scripts:

    conformance/scoreboard.json is written on master, by scripts/conformance.py --write
    from its own run's artifact: a branch that changes it is a branch every other open
    branch conflicts with

A merge ref fixes the base as its first parent, so `HEAD^1` is the answer, and the tests
below hold each script to it while `origin/master` is behind, equal and ahead. The
`merge-base` narrowing stays where it belongs — a push, and a branch checked out without
a merge ref — and the tests keep that too, so a repair here cannot pass by answering
`HEAD^1` everywhere.

The fixtures are real git repositories (a master with a writer landing between the stale
ref and the fork, a head that adds one case, the merge ref GitHub would build), and the
verdicts are the scripts' own functions on that history rather than a re-implementation.

  ./scripts/test_gate_base.py       # unittest, exit 1 when a claim breaks
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)

import check_derived as cd  # noqa: E402
import llvm_arm_verdicts as lv  # noqa: E402


class Repo:
    """master, a writer landing, a branch off it and the merge ref GitHub would build.

    `stale` is master before the writer's landing; `base` is the writer's landing, which
    the head was merged with; `ahead` is a further master commit. A checkout whose fetch
    predates the merge ref points `origin/master` at `stale`, which is the state that
    turned master's landings into the branch's change set.
    """

    def __init__(self):
        self.root = tempfile.mkdtemp(prefix="gate-base-")

    def cleanup(self):
        shutil.rmtree(self.root, ignore_errors=True)

    def git(self, *args):
        done = subprocess.run(["git"] + list(args), cwd=self.root, capture_output=True, text=True)
        if done.returncode != 0:
            raise AssertionError("git %s: %s" % (" ".join(args), done.stderr.strip()))
        return done.stdout.strip()

    def write(self, path, text):
        full = os.path.join(self.root, path)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "w", encoding="utf-8") as f:
            f.write(text)

    def commit(self, message):
        self.git("add", "-A")
        self.git("commit", "-q", "-m", message)
        return self.git("rev-parse", "HEAD")

    def build(self):
        self.git("init", "-q", ".")
        self.git("config", "user.name", "fixture")
        self.git("config", "user.email", "fixture@example.invalid")
        self.git("checkout", "-q", "-B", "master")
        # Enough of a tree that `check_derived.check` can answer on it: the corpus it
        # counts, the ledgers it reads, the four generated files it holds to their
        # generators, and the five the writer owns — so a change to any of them is a
        # change this gate has an opinion about.
        self.write("compiler/corpus/src/bin/one.rs", "fn main() {}\n")
        self.write("compiler/corpus/refusals/one.rs", "fn main() {}\n")
        self.write("compiler/corpus/refusals.tsv", "expr/one\tE0001\n")
        self.write("compiler/corpus/retirements.tsv", "")
        self.write("compiler/corpus/promotions.tsv", "")
        self.write("compiler/corpus/floor.tsv",
                   "min_programs\t1\nmin_refusals\t1\nmin_rustc_rows\t1\n")
        for path, (generator, _) in cd.DERIVED_FILES.items():
            self.write(path, "{}\n")
            self.write(generator, "# the thing that writes it\n")
        self.write("conformance/scoreboard.json", '{"totals": {"cases": 1}}\n')
        self.write("conformance/floor.json", '{"min_cases": 1, "min_passed": 1}\n')
        self.write("conformance/corpus/expr/one.rs", "fn main() {}\n")
        self.stale = self.commit("the tree a checkout that has not fetched since would name")
        # The writer's landing: master moves through exactly the files a branch may not.
        self.write("conformance/scoreboard.json", '{"totals": {"cases": 2}}\n')
        self.write("conformance/floor.json", '{"min_cases": 2, "min_passed": 2}\n')
        self.write("conformance/corpus/expr/written.rs", "fn main() {}\n")
        self.base = self.commit("the writer records a case")
        self.write("conformance/corpus/expr/after.rs", "fn main() {}\n")
        self.ahead = self.commit("master moves on again")
        self.git("checkout", "-q", "-b", "head", self.base)
        self.write("conformance/corpus/expr/mine.rs", "fn main() {}\n")
        self.head = self.commit("the pull request's only change")
        self.merge = self.git("commit-tree", "-p", self.base, "-p", self.head, "-m", "merge ref",
                              self.git("rev-parse", "head^{tree}"))
        return self

    def at(self, revision, origin_master):
        self.git("checkout", "-q", revision)
        self.git("update-ref", "refs/remotes/origin/master", origin_master)


class CheckDerivedBase(unittest.TestCase):
    def setUp(self):
        self.repo = Repo().build()
        self.addCleanup(self.repo.cleanup)

    def test_the_gate_is_clean_on_a_stale_fetch(self):
        """The gate's own verdict, on the history that used to red it.

        `check_derived.py --check` with no `--base` — what a person runs in a worktree,
        and what the next thread runs before pushing — resolved `origin/master` and
        narrowed it with `merge-base`. A fetch older than the merge ref made master's
        writer landing part of this branch's change set, and the gate refused two files
        the branch had never seen.
        """
        self.repo.at(self.repo.merge, self.repo.stale)
        self.assertEqual(cd.check(cwd=self.repo.root), [])

    def test_the_gate_is_clean_on_a_master_ahead_of_the_merge_ref(self):
        self.repo.at(self.repo.merge, self.repo.ahead)
        self.assertEqual(cd.check(cwd=self.repo.root), [])

    def changes(self):
        base = cd.judged_base(None, cwd=self.repo.root)
        return base, cd.change_set(base, cwd=self.repo.root)

    def test_a_stale_fetch_does_not_make_masters_landings_the_branchs_change(self):
        """The conviction: a branch that adds one case, judged from a stale origin/master."""
        self.repo.at(self.repo.merge, self.repo.stale)
        base, changes = self.changes()
        self.assertEqual(base, self.repo.base, "the base is the one this merge ref was built on")
        self.assertEqual(sorted(changes), ["conformance/corpus/expr/mine.rs"])
        self.assertEqual(cd.judged(changes), [])

    def test_a_master_ahead_of_the_merge_ref_changes_nothing_either(self):
        self.repo.at(self.repo.merge, self.repo.ahead)
        base, changes = self.changes()
        self.assertEqual(base, self.repo.base)
        self.assertEqual(sorted(changes), ["conformance/corpus/expr/mine.rs"])

    def test_the_stale_change_set_is_what_the_gate_refused(self):
        """Without the pinned base the same history is a red naming files the head never
        touched, so the assertion above is capable of failing."""
        self.repo.at(self.repo.merge, self.repo.stale)
        narrowed = cd.git("merge-base", "origin/master", "HEAD", cwd=self.repo.root).stdout.strip()
        self.assertEqual(narrowed, self.repo.stale)
        changes = cd.change_set(narrowed, cwd=self.repo.root)
        self.assertIn("conformance/scoreboard.json", changes)
        self.assertIn("conformance/floor.json", changes)
        self.assertTrue(any("written on master" in problem for problem in cd.judged(changes)))

    def test_a_push_is_still_judged_against_origin_master(self):
        """A landing is a single-parent checkout, and its change set is what it landed.

        The push job passes `--base HEAD~1` (`busty.yml`), so what this pins is that a
        checkout with one parent keeps resolving through `base_of` rather than being
        handed `HEAD^1` by the merge-ref rule.
        """
        self.repo.at(self.repo.ahead, self.repo.ahead)
        self.assertEqual(cd.judged_base(None, cwd=self.repo.root), "origin/master")
        narrowed = cd.git("merge-base", self.repo.ahead + "~1", "HEAD", cwd=self.repo.root).stdout.strip()
        self.assertEqual(narrowed, self.repo.base)
        self.assertEqual(sorted(cd.change_set(narrowed, cwd=self.repo.root)),
                         ["conformance/corpus/expr/after.rs"])


class ArmFloorBase(unittest.TestCase):
    def setUp(self):
        self.repo = Repo().build()
        self.addCleanup(self.repo.cleanup)

    def test_a_merge_ref_reads_its_own_parent_whatever_the_fetch_saw(self):
        for origin in ("stale", "base", "ahead"):
            self.repo.at(self.repo.merge, getattr(self.repo, origin))
            self.assertEqual(lv.floor_revision(root=self.repo.root), self.repo.base,
                             "origin/master at the %s commit" % origin)

    def test_a_checkout_that_is_not_a_merge_ref_keeps_the_fork_point(self):
        """A branch head with one parent is held to where it forked, not to a master
        that has moved past it — the narrowing this change must not take away."""
        self.repo.at(self.repo.head, self.repo.ahead)
        self.assertEqual(lv.floor_revision(root=self.repo.root), self.repo.base)

    def test_a_named_revision_still_wins(self):
        self.repo.at(self.repo.merge, self.repo.stale)
        self.assertEqual(lv.floor_revision(self.repo.stale, root=self.repo.root), self.repo.stale)


if __name__ == "__main__":
    unittest.main()
