"""The derived-artifact gate and the two-branch simulation, held to their claims.

`scripts/check_derived.py` is the rule that keeps a branch out of the files this
repository generates. A gate is only a gate if it can fail, so each rule is fed the
change it exists to refuse and the change it must allow (`--mutate`), and the
simulation of two concurrent pull requests is run twice — once as the repository was
laid out before this change, where it must conflict, and once as it is now, where it
must not. A gate whose simulation passes in both layouts would be proving nothing.
"""

import importlib.util
import json
import os
import re
import unittest
import shutil
import subprocess
import sys
import tempfile
import textwrap

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SCRIPT = os.path.join(ROOT, "scripts", "check_derived.py")


def load_module():
    spec = importlib.util.spec_from_file_location("check_derived", SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    module.ROOT = ROOT
    return module


check_derived = load_module()


class MutationTest(unittest.TestCase):
    """Every rule refuses the change it guards and allows the one it does not."""

    def test_every_mutation_is_caught_and_every_allowance_survives(self):
        results = check_derived.mutate()
        self.assertTrue(results, "the self-test covers no rule")
        for row in results:
            with self.subTest(rule=row["rule"]):
                self.assertTrue(row["ok"], "%s: expected %s, got %s: %s"
                                % (row["rule"], "a failure" if row["expected"] else "no failure",
                                   "a failure" if row["failed"] else "no failure", row["problems"]))
        self.assertGreaterEqual(sum(1 for row in results if row["expected"]), 5,
                                "too few rules refuse anything to be a gate")

    def test_the_self_test_does_not_pass_everything(self):
        """The allowance rows are what a rule-plus-carve-out looks like when it is vacuous."""
        results = check_derived.mutate()
        self.assertTrue(all(not row["failed"] for row in results if not row["expected"]),
                        "a change that is allowed was refused: %s"
                        % [row["rule"] for row in results if not row["expected"] and row["failed"]])


class RegionTest(unittest.TestCase):
    """The region parser, on the shapes markers are actually written in."""

    def test_a_region_carries_its_body_and_its_renderer(self):
        text = "before\n<!-- sim:block (rendered from a.json by scripts/render.py) -->\nbody\n<!-- /sim:block -->\nafter\n"
        regions = check_derived.regions_of(text)
        self.assertEqual(list(regions), ["sim:block"])
        first, last, body, marker = regions["sim:block"]
        self.assertEqual((first, last), (2, 4))
        self.assertEqual(body, "body")
        self.assertEqual(check_derived.producer_of(marker), ("scripts/render.py", "a.json"))

    def test_an_unclosed_region_is_not_a_region(self):
        self.assertEqual(check_derived.regions_of("<!-- sim:block -->\nbody\n"), {})

    def test_every_region_in_this_repository_names_its_renderer(self):
        """An unnamed region is one this check cannot judge, so it must not exist."""
        import subprocess
        tracked = subprocess.run(["git", "ls-files", "*.md"], cwd=ROOT, capture_output=True,
                                 text=True).stdout.split()
        unnamed = []
        for path in tracked:
            text = check_derived.read(ROOT, path)
            if not text:
                continue
            for name, (_a, _b, _body, marker) in check_derived.regions_of(text).items():
                if check_derived.producer_of(marker)[0] is None:
                    unnamed.append("%s: %s" % (path, name))
        self.assertEqual(unnamed, [], "these rendered regions name no renderer: %s" % unnamed)


class ListTest(unittest.TestCase):
    """The gate's own list, which is the half of it a person maintains."""

    def test_every_listed_artifact_exists(self):
        missing = [path for path in check_derived.DERIVED_FILES
                   if not os.path.exists(os.path.join(ROOT, path))]
        self.assertEqual(missing, [], "listed as generated and not there: %s" % missing)

    def test_every_listed_artifact_names_a_producer_that_exists(self):
        for path, (producer, source) in check_derived.DERIVED_FILES.items():
            with self.subTest(path=path):
                self.assertTrue(os.path.exists(os.path.join(ROOT, producer)),
                                "%s names %s, which is not in the tree" % (path, producer))
                if source:
                    self.assertTrue(os.path.exists(os.path.join(ROOT, source)),
                                    "%s names %s, which is not in the tree" % (path, source))

    def test_the_repository_agrees_with_the_list(self):
        """A generated file this list does not name is a file nothing guards."""
        self.assertEqual(check_derived.check(base="HEAD"), [])

    def test_the_published_set_is_the_publisher_s_own_file_list(self):
        """One list, two readers: the gate and the script that lands the files.

        `--writer` exempts exactly what `scripts/derive_publish.py` commits. If the
        two drift, either the gate refuses a landing the publisher makes or it allows
        a file the publisher never writes — so the test imports that script and holds
        the two names equal.
        """
        import importlib.util
        spec = importlib.util.spec_from_file_location(
            "derive_publish", os.path.join(ROOT, "scripts", "derive_publish.py"))
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        self.assertEqual(sorted(check_derived.PUBLISHED), sorted(module.FILES))


class GateEndToEndTest(unittest.TestCase):
    """The rule end to end: git plumbing, the diff, and the finding.

    `--mutate` feeds `judged()` a change set no repository holds; this one makes the
    same change in a real repository and asks the gate, because the half that reads
    git is the half that can be wrong in a way a pure function cannot.
    """

    # The two rendered blocks among the publisher's five files, in the shape their
    # markers name (`<!-- name:key (rendered from A by B) -->`), so the branch and
    # publisher cases are about the real writers and not about a plain prose edit.
    SCOREBOARD = ("<!-- conformance:scoreboard (rendered from conformance/scoreboard.json by "
                  "scripts/conformance.py) -->\n10 of 10 passed\n<!-- /conformance:scoreboard -->\n")
    CORPUS = ("<!-- corpus:programs (rendered from compiler/corpus/programs.tsv by "
              "scripts/compiler_corpus.py) -->\n51 programs\n<!-- /corpus:programs -->\n")

    def setUp(self):
        import subprocess
        import tempfile
        self.dir = tempfile.mkdtemp(prefix="gate-")
        env = dict(os.environ, **check_derived.IDENTITY)
        subprocess.run(["git", "init", "-q"], cwd=self.dir, check=True)
        os.makedirs(os.path.join(self.dir, "conformance"))
        os.makedirs(os.path.join(self.dir, "scripts"))
        os.makedirs(os.path.join(self.dir, "compiler", "corpus"))
        os.makedirs(os.path.join(self.dir, "compiler", "driver", "src"))
        with open(os.path.join(self.dir, "conformance", "scoreboard.json"), "w") as f:
            f.write('{"host": "here"}\n')
        with open(os.path.join(self.dir, "scripts", "conformance.py"), "w") as f:
            f.write("# the renderer\n")
        # The publisher's five files, each shaped the way its writer makes it: one
        # artifact, the block it renders, two ratchets and the corpus page.
        self.edit("conformance/floor.json", '{"min_cases": 10, "min_passed": 9}\n')
        self.edit("compiler/corpus/floor.tsv", "min_programs\t51\n")
        self.edit("README.md", self.SCOREBOARD)
        self.edit("compiler/corpus/README.md", self.CORPUS)
        # Every artifact the check lists, so the list is not stale in this repository:
        # that rule is asserted on the real tree by ListTest.
        for path in check_derived.DERIVED_FILES:
            target = os.path.join(self.dir, path)
            os.makedirs(os.path.dirname(target), exist_ok=True)
            with open(target, "w") as f:
                f.write("{}\n")
        subprocess.run(["git", "add", "-A"], cwd=self.dir, check=True)
        subprocess.run(["git", "commit", "-qm", "base"], cwd=self.dir, check=True, env=env)
        self.env = env

    def tearDown(self):
        import shutil
        shutil.rmtree(self.dir, ignore_errors=True)

    def commit(self, message):
        import subprocess
        subprocess.run(["git", "add", "-A"], cwd=self.dir, check=True)
        subprocess.run(["git", "commit", "-qm", message], cwd=self.dir, check=True, env=self.env)

    def edit(self, relative, body):
        with open(os.path.join(self.dir, relative), "w", encoding="utf-8") as f:
            f.write(body)

    def test_an_artifact_edited_alone_fails_the_gate(self):
        self.edit("conformance/scoreboard.json", '{"host": "somebody-else"}\n')
        self.commit("hand-edit the scoreboard")
        problems = check_derived.check(base="HEAD~1", cwd=self.dir)
        self.assertTrue(any("conformance/scoreboard.json is written on master" in problem for problem in problems),
                        problems)

    def test_an_artifact_carried_with_its_renderer_fails_too(self):
        """Master-only is master-only: a measurement in a branch is the conflict.

        This used to pass — a renderer change licensed carrying its output — and the
        allowance is what let a branch hold a measurement of a tree that then moved.
        The renderer lands; the push job writes what it renders.
        """
        self.edit("conformance/scoreboard.json", '{"host": "somebody-else"}\n')
        self.edit("scripts/conformance.py", "# the renderer, changed\n")
        self.commit("re-render")
        problems = check_derived.check(base="HEAD~1", cwd=self.dir)
        self.assertTrue(any("conformance/scoreboard.json is written on master" in problem for problem in problems),
                        problems)

    def test_an_untracked_non_utf8_artifact_is_named_and_not_fatal(self):
        """A stray binary in the tree is a finding about the tree, not a traceback.

        `git ls-files --others` lists whatever a measurement left behind as readily as
        an added source file -- on 13 Dec a `.records.tmp` written by a compiler run
        whose cwd was `compiler/` crashed this gate with a `UnicodeDecodeError`, which
        reads as "the gate is broken" when the truth is "something binary is in your
        tree". The finding has to name the path.
        """
        with open(os.path.join(self.dir, "compiler", ".records.tmp"), "wb") as f:
            f.write(b"\xff\xfe\x00\x00peak")
        problems = check_derived.check(base="HEAD", cwd=self.dir)
        self.assertTrue(any("compiler/.records.tmp is in the change set and is not UTF-8 text"
                            in problem for problem in problems), problems)

    def test_a_branch_behind_the_base_does_not_read_as_a_base_change(self):
        """The diff is from where the branch diverged, not from the base's tip.

        The fixture forks on purpose: the branch edits prose outside a rendered
        region while the base edits prose inside it, so a two-dot diff from the base
        reads the base's own edit as this branch deleting the region. Only a diff
        from the merge base is quiet, which is what makes this case discriminating.
        """
        import subprocess
        region = "<!-- sim:block (rendered from a.json by scripts/render.py) -->\nrendered\n<!-- /sim:block -->\n"
        self.edit("page.md", "intro\n" + region + "tail\n")
        self.commit("the page, with a region")
        forked = subprocess.run(["git", "rev-parse", "HEAD"], cwd=self.dir, capture_output=True,
                                text=True).stdout.strip()
        # The base moves on inside the region.
        self.edit("page.md", "intro\n" + region.replace("rendered", "rendered again") + "tail\n")
        self.edit("scripts/render.py", "# renders it\n")
        self.commit("the base re-renders")
        # The branch edits prose well outside it, from the fork point.
        subprocess.run(["git", "checkout", "-q", "-B", "side", forked], cwd=self.dir, check=True)
        self.edit("page.md", "intro, rewritten\n" + region + "tail\n")
        self.commit("the branch edits the prose")
        problems = check_derived.check(base="master", cwd=self.dir)
        self.assertEqual(problems, [], "a branch that never touched the region was blamed for it")

    def test_a_region_edit_in_the_branch_is_still_found(self):
        """The other half: the same fixture, edited inside the region, must fail."""
        import subprocess
        region = "<!-- sim:block (rendered from a.json by scripts/render.py) -->\nrendered\n<!-- /sim:block -->\n"
        self.edit("page.md", "intro\n" + region + "tail\n")
        self.commit("the page, with a region")
        forked = subprocess.run(["git", "rev-parse", "HEAD"], cwd=self.dir, capture_output=True,
                                text=True).stdout.strip()
        self.edit("page.md", "intro\n" + region.replace("rendered", "edited by hand") + "tail\n")
        self.commit("edit the region")
        subprocess.run(["git", "checkout", "-q", "-B", "side", forked], cwd=self.dir, check=True)
        self.edit("page.md", "intro\n" + region.replace("rendered", "edited by hand") + "tail\n")
        self.commit("the same edit, on the branch")
        problems = check_derived.check(base="master", cwd=self.dir)
        self.assertTrue(any("sim:block" in problem for problem in problems), problems)


        problems = check_derived.check(base="master", cwd=self.dir)
        self.assertTrue(any("sim:block" in problem for problem in problems), problems)

    def publish(self):
        """The publisher's landing: its five files, each moved the way its writer moves it."""
        self.edit("conformance/scoreboard.json", '{"host": "here", "min_cases": 11}\n')
        self.edit("conformance/floor.json", '{"min_cases": 11, "min_passed": 10}\n')
        self.edit("README.md", self.SCOREBOARD.replace("10 of 10", "11 of 11"))
        self.edit("compiler/corpus/floor.tsv", "min_programs\t52\n")
        self.edit("compiler/corpus/README.md", self.CORPUS.replace("51 programs", "52 programs"))
        self.commit("chore(derived): re-measure")

    def test_the_publisher_may_land_its_own_five_files(self):
        self.publish()
        self.assertEqual(check_derived.check(base="HEAD~1", cwd=self.dir, writer=True), [])

    def test_the_publisher_may_not_land_a_code_change(self):
        self.publish()
        self.edit("compiler/driver/src/main.rs", "fn main() {}\n")
        self.commit("the publisher's branch, carrying one code file")
        problems = check_derived.check(base="HEAD~1", cwd=self.dir, writer=True)
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("compiler/driver/src/main.rs", problems[0])
        self.assertIn("publish only its own files", problems[0])
        # Every one of them named, so a publisher path that stops being published shows
        # up here as the set shrinking rather than as a silent widening of the exemption.
        for path in check_derived.PUBLISHED:
            self.assertIn(path, problems[0])

    def test_a_branch_carrying_the_same_five_files_still_fails(self):
        self.publish()
        problems = check_derived.check(base="HEAD~1", cwd=self.dir)
        for path in ("conformance/scoreboard.json", "conformance/floor.json", "compiler/corpus/floor.tsv"):
            self.assertTrue(any(path in problem for problem in problems), "%s passed on a branch: %s"
                            % (path, problems))
        self.assertTrue(any("conformance:scoreboard" in problem for problem in problems), problems)


class MarkerTest(unittest.TestCase):
    """A merge marker is the same class of artifact arriving by hand.

    Master carried one at `compiler/corpus/README.md:75` for eleven minutes: a
    hand-resolved rebase left `>>>>>>>` in the middle of the table, where it reads as
    a row like any other and no test looked at. The rule is that a tracked file may
    not hold one, and the two `=======` cases are the reason it is written carefully:
    a setext heading underline is exactly seven `=` characters, so a separator is
    only a finding beside an opener or a closer.
    """

    def setUp(self):
        import subprocess
        import tempfile
        self.dir = tempfile.mkdtemp(prefix="markers-")
        env = dict(os.environ, **check_derived.IDENTITY)
        subprocess.run(["git", "init", "-q"], cwd=self.dir, check=True)
        for name, body in (("block.md", "a\n<<<<<<< HEAD\nb\n=======\nc\n>>>>>>> other\n"),
                           ("underline.md", "A heading\n=======\n\ntext\n"),
                           ("lone.md", "text\n<<<<<<< HEAD\n")):
            with open(os.path.join(self.dir, name), "w", encoding="utf-8") as f:
                f.write(body)
        subprocess.run(["git", "add", "-A"], cwd=self.dir, check=True)
        subprocess.run(["git", "commit", "-qm", "plant"], cwd=self.dir, check=True, env=env)

    def tearDown(self):
        import shutil
        shutil.rmtree(self.dir, ignore_errors=True)

    def findings(self):
        return check_derived.marker_findings(self.dir)

    def test_a_conflict_block_is_found_line_by_line(self):
        rows = [row for row in self.findings() if row["path"] == "block.md"]
        self.assertEqual([row["kind"] for row in rows], ["open", "separator", "close"])
        self.assertEqual([row["line"] for row in rows], [2, 4, 6])

    def test_a_setext_underline_is_not_a_conflict(self):
        self.assertEqual([row for row in self.findings() if row["path"] == "underline.md"], [],
                         "a `=======` underline in markdown is prose, not a marker")

    def test_a_lone_opener_is_a_finding(self):
        self.assertEqual([row["kind"] for row in self.findings() if row["path"] == "lone.md"], ["open"])

    def test_the_gate_fails_on_a_planted_marker(self):
        problems = check_derived.check(base="HEAD", cwd=self.dir)
        self.assertTrue(any("block.md:2 carries a merge marker" in problem for problem in problems), problems)
        self.assertEqual([problem for problem in problems if "underline.md" in problem], [],
                         "the gate fired on a markdown underline")

    def test_this_repository_carries_none(self):
        self.assertEqual(check_derived.marker_findings(ROOT), [],
                         "a tracked file still holds a merge marker")


class SimulationTest(unittest.TestCase):
    """Two concurrent pull requests, each adding a case, merged in both orders."""

    def setUp(self):
        # A shallow clone carries neither the trees this simulation merges nor the
        # commits that name them, so it cannot answer — and four errors that look like
        # a broken gate are worse than one loud skip (TBE-346). It is loud on purpose:
        # a shallow run must never read as a green run.
        if check_derived.is_shallow(ROOT):
            reason = ("shallow checkout: `git rev-parse --is-shallow-repository` is true, so the simulation "
                      "cannot read the trees it merges. This is an environment, not a verdict; run it in a full "
                      "clone (CI is fetch-depth 0).")
            print("\nSKIP (TBE-346): %s" % reason, file=sys.stderr)
            self.skipTest(reason)

    def test_two_branches_that_each_add_a_case_merge_in_either_order(self):
        result = check_derived.simulate()
        self.assertTrue(result["ok"], json.dumps(result["orders"], indent=1))
        self.assertEqual(len(result["orders"]), 2, "both orders have to be tried")
        for order in result["orders"]:
            with self.subTest(into=order["into"]):
                self.assertTrue(order["clean"], "conflicts: %s" % order["conflicts"])
                self.assertEqual(order["conflict_markers"], [])
                self.assertTrue(order["both_cases"], "one branch's case did not survive: %s" % order["cases"])
                self.assertTrue(order["unique_rows"], "a row was duplicated by the merge")
                self.assertTrue(order["bijection"], "the corpus page and src/bin disagree after the merge")

    def test_a_branch_diff_carries_no_measurement(self):
        """The number this arrangement exists for, measured on the simulated pair.

        A branch adds its case, its refusal and its program and appends two rows: five
        files, two of them `merge=union` and none of them an artifact. In the layout
        before this change the same two branches each touched eight, three of them
        files every other branch also rewrites — which is why any two of them
        conflicted and why a landing invalidated the whole open queue.
        """
        result = check_derived.simulate()
        self.assertTrue(result["ok"], json.dumps(result["orders"], indent=1))
        self.assertEqual(result["carried"], [], "a branch still carries a master-only artifact")
        for name, paths in result["touched"].items():
            with self.subTest(branch=name):
                self.assertEqual(len(paths), 5, paths)
                self.assertEqual([path for path in paths if path.endswith(".tsv")],
                                 ["compiler/corpus/programs.tsv", "compiler/corpus/refusals.tsv"], paths)

    def test_the_old_layout_carries_three_shared_files_that_this_one_does_not(self):
        result = check_derived.simulate(legacy=True)
        self.assertIn("conformance/floor.json", result["carried"])
        for name, paths in result["touched"].items():
            with self.subTest(branch=name):
                self.assertEqual(len(paths), 8, paths)
                self.assertIn("compiler/corpus/Cargo.toml", paths)
                self.assertIn("conformance/floor.json", paths)

    def test_the_same_simulation_conflicts_in_the_old_layout(self):
        """Otherwise the passing simulation above proves nothing about this change."""
        result = check_derived.simulate(legacy=True)
        self.assertFalse(result["ok"], "the old layout merged cleanly, so nothing here was ever a conflict")
        for order in result["orders"]:
            with self.subTest(into=order["into"]):
                self.assertEqual([path for path in check_derived.PRE_CHANGE_SHARED
                                  if path not in order["conflicts"]], [],
                                 "the old layout stopped conflicting in a file it shared")
        self.assertEqual(check_derived.control_problems(result), [],
                         "the control's own verdict refuses the layout it is the control for")

    def test_the_control_refuses_a_layout_that_stopped_conflicting(self):
        """The control is a claim, so it has to be able to fail.

        `--simulate --legacy` exits 0 in CI, and a mode that exits 0 on every tree is
        a mode that proves nothing — the phrase it replaced (`grep -q 'conflicted in'`)
        passed on any conflict at all. One of the four files dropping out of one order
        is enough for the control to refuse, and it names the file.
        """
        result = check_derived.simulate(legacy=True)
        result["orders"][0]["conflicts"].remove("conformance/floor.json")
        problems = check_derived.control_problems(result)
        self.assertTrue(any("conformance/floor.json" in problem for problem in problems), problems)
        result["carried"] = []
        self.assertTrue(any("carries conformance/floor.json" in problem
                            for problem in check_derived.control_problems(result)), problems)


class MasterPushRuleTest(unittest.TestCase):
    """A push to master is judged by its content, never by the identity that pushed it.

    TBE-347: the publisher's five files were exempted for `github-actions[bot]`, but a
    squash merge of the publisher's pull request is pushed by whoever performs the
    merge, so the landing carrying those files was judged as a branch that had edited
    a derived file by hand. The rule below asks what the push contains.
    """

    FIVE = sorted(check_derived.PUBLISHED)

    SCOREBOARD_PAGE = ("what the instrument measures\n"
                       "<!-- conformance:scoreboard (rendered from conformance/scoreboard.json by "
                       "scripts/conformance.py) -->\n| row |\n<!-- /conformance:scoreboard -->\n")
    CORPUS_PAGE = ("what the corpus tests explain\n"
                   "<!-- corpus:programs (rendered from compiler/corpus/programs.tsv by "
                   "scripts/compiler_corpus.py) -->\n| p |\n<!-- /corpus:programs -->\n")

    def moved(self, path, before="a\n", after="b\n"):
        return {path: {"base_text": before, "head_text": after}}

    def landing(self, **extra):
        """The publisher's own change: each of the five moved the way its writer moves it.

        The prose is carried unchanged because the publisher never writes a sentence; its
        block is re-rendered, which is what makes the two pages count as moved at all
        (`PAGES`). `extra` is whatever rides beside the five, which the rule refuses.
        """
        changes = {
            "conformance/scoreboard.json": {"base_text": "a\n", "head_text": "b\n"},
            "conformance/floor.json": {"base_text": "a\n", "head_text": "b\n"},
            "compiler/corpus/floor.tsv": {"base_text": "a\n", "head_text": "b\n"},
            "README.md": {"base_text": self.SCOREBOARD_PAGE,
                          "head_text": self.SCOREBOARD_PAGE.replace("| row |", "| row |\n| next |")},
            "compiler/corpus/README.md": {"base_text": self.CORPUS_PAGE,
                                          "head_text": self.CORPUS_PAGE.replace("| p |", "| p |\n| q |")},
        }
        changes.update(extra)
        return changes

    def test_a_push_touching_none_of_the_five_is_an_ordinary_landing(self):
        problems = check_derived.judged(self.moved("compiler/driver/src/main.rs"), master_push=True)
        self.assertEqual(problems, [], problems)

    def test_the_writers_record_may_land_beside_the_five(self):
        """A promotion is the writer's: it flips nothing on master, it appends the row that
        explains a header a branch flipped, and it carries that row beside its five."""
        changes = self.landing(**{check_derived.PROMOTED: {"base_text": "a\n", "head_text": "a\nb\n"}})
        self.assertEqual(check_derived.judged(changes, master_push=True), [])

    def test_a_branch_may_not_edit_the_promotion_record(self):
        """The queue's bottleneck: `promotions.tsv` has no `merge=union`, so a branch that
        appends a row strands every other branch that did. GitHub computes mergeability
        without running custom merge drivers, so the attribute would not save it either --
        #394 appends to `refusals.tsv`, which is attributed, merges cleanly in git and reads
        CONFLICTING. A branch flips the header; the writer records it."""
        problems = check_derived.judged(
            {check_derived.PROMOTED: {"base_text": "a\n", "head_text": "a\nb\n"},
             "conformance/corpus/crate/c.rs": {"base_text": None, "head_text": "x"}})
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("is the writer's record", problems[0])
        self.assertIn("flipping its header", problems[0])

    def test_the_writer_may_carry_its_own_record(self):
        problems = check_derived.judged(
            {check_derived.PROMOTED: {"base_text": "a\n", "head_text": "a\nb\n"},
             "conformance/scoreboard.json": {"base_text": "a\n", "head_text": "b\n"}},
            publisher=True)
        self.assertEqual(problems, [], problems)

    def test_a_push_touching_one_of_the_five_is_refused(self):
        problems = check_derived.judged(self.moved("conformance/floor.json"), master_push=True)
        self.assertTrue(problems, "a landing that edits the floor by hand passed")
        self.assertIn("is not a measurement", problems[0])

    def test_a_push_touching_all_five_is_the_publishers_change(self):
        self.assertEqual(check_derived.judged(self.landing(), master_push=True), [])

    def test_the_measurement_shape_the_real_landing_has_passes(self):
        """The publisher's own pull request #246 lands three of the five: the record,
        the block it renders and the floor. `compiler/corpus/floor.tsv` and its page did
        not move because the corpus counts did not, and a rule that demanded all five
        would refuse the landing it exists for."""
        changes = {path: self.landing()[path]
                   for path in ("conformance/scoreboard.json", "README.md", "conformance/floor.json")}
        self.assertEqual(check_derived.judged(changes, master_push=True), [])

    def test_a_landing_that_documents_a_page_s_prose_beside_its_code_passes(self):
        """#354 was refused on master for this: a paragraph about the corpus surface, well
        outside the region, carried beside the compiler code it documents. The page's prose
        is a branch's — nothing regenerates a sentence — and its region, which is the only
        generated part, did not move."""
        changes = self.moved("compiler/driver/src/main.rs")
        changes["compiler/corpus/README.md"] = {
            "base_text": self.CORPUS_PAGE + "A non-`Copy` range is refused.\n",
            "head_text": self.CORPUS_PAGE + "A non-`Copy` range is refused, and `contains` reads through a deref.\n"}
        self.assertEqual(check_derived.judged(changes, master_push=True), [],
                         "a landing that documented the corpus surface was refused as a hand edit")

    def test_a_hand_edit_inside_a_page_s_region_is_refused_by_region_name(self):
        """The other half: the same page, one line added inside `corpus:programs`."""
        changes = self.moved("compiler/driver/src/main.rs")
        changes["compiler/corpus/README.md"] = {
            "base_text": self.CORPUS_PAGE,
            "head_text": self.CORPUS_PAGE.replace("| p |", "| p |\n| hand |")}
        problems = check_derived.judged(changes, master_push=True)
        self.assertTrue(problems, "a landing that hand-edited a rendered region passed")
        self.assertIn("corpus:programs", problems[0])
        self.assertIn("compiler/corpus/README.md", problems[0])

    def test_a_floor_without_the_record_it_rose_from_is_refused(self):
        problems = check_derived.judged(self.moved("conformance/floor.json"), master_push=True)
        self.assertTrue(problems)
        self.assertIn("is not a measurement", problems[0])

    def test_a_push_touching_the_five_plus_a_code_file_is_refused(self):
        changes = {path: {"base_text": "a\n", "head_text": "b\n"} for path in self.FIVE}
        changes["compiler/driver/src/main.rs"] = {"base_text": "a\n", "head_text": "b\n"}
        problems = check_derived.judged(changes, master_push=True)
        self.assertTrue(problems, "a landing that rode a code change on the five passed")
        self.assertIn("compiler/driver/src/main.rs", problems[0])

    def test_the_five_plus_a_corpus_case_is_refused(self):
        """Nothing rides along — including a case, which is the ordinary thing a landing adds."""
        changes = {path: {"base_text": "a\n", "head_text": "b\n"} for path in self.FIVE}
        changes["conformance/corpus/arrays/added_by_a_landing.rs"] = {"base_text": None,
                                                                      "head_text": "// kind = \"pass\"\n"}
        problems = check_derived.judged(changes, master_push=True)
        self.assertTrue(problems, "a landing rode a corpus case on the publisher's five")
        self.assertIn("added_by_a_landing.rs", problems[0])

    def test_the_measurement_three_plus_a_phase_stamp_is_refused(self):
        """The other accidental combination: a measurement plus another generated artifact."""
        changes = {path: {"base_text": "a\n", "head_text": "b\n"}
                   for path in ("conformance/scoreboard.json", "README.md", "conformance/floor.json")}
        changes["compiler/slice/phase-stamps.json"] = {"base_text": "{}", "head_text": "{\"a\": 1}"}
        problems = check_derived.judged(changes, master_push=True)
        self.assertTrue(problems, "a landing rode a phase-stamp artifact on a measurement")
        self.assertIn("phase-stamps.json", problems[0])

    def test_a_corpus_case_is_still_an_ordinary_rule(self):
        """Point 5: adding a case touches none of the five, so nothing publisher-shaped fires."""
        changes = {"conformance/corpus/arrays/added_by_a_branch.rs":
                   {"base_text": None, "head_text": "// kind = \"pass\"\n"}}
        self.assertEqual(check_derived.judged(changes, master_push=True), [])
        self.assertTrue(check_derived.judged(self.moved("conformance/floor.json")),
                        "the pull-request rule stopped refusing a hand-edited floor")

    def test_the_pull_request_rule_is_untouched(self):
        for path in ("conformance/floor.json", "conformance/scoreboard.json", "compiler/corpus/floor.tsv"):
            with self.subTest(path=path):
                self.assertTrue(check_derived.judged(self.moved(path)),
                                "a branch carried %s past the branch rule" % path)

    def test_the_five_must_be_re_derivable_from_this_tree(self):
        """The whole-tree check, on a tree that has grown nothing: the writer's own question.

        A branch that grows the corpus legitimately lags: it may not carry the corpus
        page or `floor.tsv` (both written on master), so on that branch the page and the
        floor are *supposed* to disagree with the corpus until the publisher reconciles
        them. Running this on such a branch punished the behaviour the gate wants
        (TBE-367), so it skips there — loudly — and runs where the corpus is master's.

        And there it asks the writer's question (`writer_input_problems`), because on a
        tree whose corpus is master's the only way the floor can be under the corpus is
        that a landing grew it and the writer has not run yet: that lag is the writer's
        input, and `--raise-floors` is the step that removes it. Asking for the
        publisher's answer instead was circular — false exactly while the writer had not
        run, and a red `selftest` is what keeps `derive` (`needs: [build, selftest]`)
        from running, so the writer that repairs the floor was gated behind the floor
        (measured: four `chore(derived):` landings by hand in one night, each preceded by
        a red master, and every open pull request inheriting that red). What still fails
        here is what no writer step rewrites: a record that is not the sum of its rows, a
        block behind its record, a rung above its corpus, a corpus page the renderer cannot
        produce at all.

        The condition is the CASE files and only them. Its first version asked whether
        anything under `compiler/corpus` differed, and that directory holds the floor and
        the page this check exists to judge, so the skip swallowed the case it was written
        to catch: a tree carrying `min_programs` 120 against 125 programs went from a
        failure to a skip (TBE-367's review, finding B).
        """
        diverged = subprocess.run(["git", "-C", ROOT, "diff", "--quiet", "origin/master", "--",
                                   "compiler/corpus/src/bin", "compiler/corpus/refusals",
                                   "conformance/corpus"], capture_output=True)
        if diverged.returncode != 0:
            reason = ("this tree's corpus differs from master's, and a branch may not write the page or the "
                      "floor that lag behind it: the whole-tree check belongs to the publisher's landing")
            print("\nSKIP (TBE-367): %s" % reason, file=sys.stderr)
            self.skipTest(reason)
        problems = check_derived.writer_input_problems(check_derived.ROOT)
        self.assertEqual(problems, [], "this tree is not what the writer can derive its five from: %s" % problems)

    def tree_with(self, programs, floor_programs):
        """A tree holding `programs` program files and a floor that states `floor_programs`."""
        root = tempfile.mkdtemp()
        base = os.path.join(root, "compiler", "corpus")
        os.makedirs(os.path.join(base, "src", "bin"))
        os.makedirs(os.path.join(base, "refusals"))
        for index in range(programs):
            open(os.path.join(base, "src", "bin", "p%d.rs" % index), "w").close()
        open(os.path.join(base, "refusals", "only.rs"), "w").close()
        with open(os.path.join(base, "refusals.tsv"), "w", encoding="utf-8") as f:
            f.write("case\tE0277\n")
        with open(os.path.join(base, "floor.tsv"), "w", encoding="utf-8") as f:
            f.write("min_programs\t%d\nmin_refusals\t1\nmin_rustc_rows\t1\n" % floor_programs)
        self.addCleanup(shutil.rmtree, root, True)
        return root

    def test_a_branch_that_adds_corpus_programs_passes(self):
        """The gate exists to stop shrink. A branch that grows the corpus cannot raise the
        floor — `floor.tsv` is master's to write — so asking a branch for `floor >= count`
        failed a correct pull request (TBE-367)."""
        root = self.tree_with(programs=3, floor_programs=1)
        problems = check_derived.published_problems(root)
        self.assertFalse([p for p in problems if "min_programs" in p],
                         "a branch that added programs was refused: %s" % problems)

    def test_a_branch_that_deletes_corpus_programs_is_refused(self):
        """The other direction must still bite, and it is the whole point of the floor."""
        root = self.tree_with(programs=1, floor_programs=3)
        problems = check_derived.published_problems(root)
        self.assertTrue([p for p in problems if "min_programs" in p and "shrank below the floor" in p],
                        "a branch that deleted programs passed: %s" % problems)

    def test_the_publisher_must_raise_the_floor_to_what_it_measured(self):
        root = self.tree_with(programs=3, floor_programs=1)
        problems = check_derived.published_problems(root, publisher=True)
        self.assertTrue([p for p in problems if "min_programs" in p],
                        "a publisher landing left the floor under its corpus: %s" % problems)

    def test_a_floor_below_its_corpus_is_not_re_derivable(self):
        root = tempfile.mkdtemp()
        try:
            base = os.path.join(root, "compiler", "corpus")
            os.makedirs(os.path.join(base, "src", "bin"))
            os.makedirs(os.path.join(base, "refusals"))
            for name in ("one.rs", "two.rs"):
                open(os.path.join(base, "src", "bin", name), "w").close()
            open(os.path.join(base, "refusals", "only.rs"), "w").close()
            with open(os.path.join(base, "refusals.tsv"), "w", encoding="utf-8") as f:
                f.write("case\tE0277\n")
            with open(os.path.join(base, "floor.tsv"), "w", encoding="utf-8") as f:
                f.write("min_programs\t1\nmin_refusals\t1\nmin_rustc_rows\t1\n")
            problems = check_derived.published_problems(root, publisher=True)
            self.assertTrue(any("min_programs" in p for p in problems),
                            "a floor under its corpus passed in the publisher's context: %s" % problems)
            with open(os.path.join(base, "floor.tsv"), "w", encoding="utf-8") as f:
                f.write("min_programs\t2\nmin_refusals\t1\nmin_rustc_rows\t1\n")
            problems = check_derived.published_problems(root, publisher=True)
            self.assertFalse(any("min_programs" in p for p in problems),
                             "a floor that is what --raise-floors derives was refused: %s" % problems)
        finally:
            shutil.rmtree(root, ignore_errors=True)

    def test_a_record_that_is_not_the_sum_of_its_rows_is_not_re_derivable(self):
        root = tempfile.mkdtemp()
        try:
            os.makedirs(os.path.join(root, "conformance"))
            os.makedirs(os.path.join(root, "compiler", "corpus", "src", "bin"))
            os.makedirs(os.path.join(root, "compiler", "corpus", "refusals"))
            with open(os.path.join(root, "compiler", "corpus", "refusals.tsv"), "w", encoding="utf-8") as f:
                f.write("case\tE0277\n")
            with open(os.path.join(root, "compiler", "corpus", "floor.tsv"), "w", encoding="utf-8") as f:
                f.write("min_programs\t0\nmin_refusals\t0\nmin_rustc_rows\t0\n")
            # The real record, so the fixture cannot drift from what its renderer reads;
            # one totals field is then made to disagree with the rows it claims to sum.
            with open(os.path.join(ROOT, "conformance", "scoreboard.json"), encoding="utf-8") as f:
                artifact = json.load(f)
            artifact["totals"] = dict(artifact["totals"], passed=artifact["totals"]["passed"] + 1)
            with open(os.path.join(root, "conformance", "scoreboard.json"), "w", encoding="utf-8") as f:
                json.dump(artifact, f)
            with open(os.path.join(root, "conformance", "floor.json"), "w", encoding="utf-8") as f:
                json.dump({"min_cases": 1, "min_passed": 1}, f)
            problems = check_derived.published_problems(root)
            self.assertTrue(any("not the sum of its rows" in p for p in problems),
                            "a totals field that disagrees with its rows passed: %s" % problems)
        finally:
            shutil.rmtree(root, ignore_errors=True)

    def test_write_still_refuses_without_as_writer(self):
        """Point 7: the scheduled writer's flag is still the only way to `--write`."""
        done = subprocess.run([sys.executable, os.path.join(ROOT, "scripts", "conformance.py"),
                               "--write", "--json"], capture_output=True, text=True, timeout=120)
        self.assertNotEqual(done.returncode, 0, "--write ran without --as-writer")
        self.assertFalse(json.loads(done.stdout or "{}")["ok"] if done.stdout.strip().startswith("{") else False,
                         "--write reported ok without --as-writer")


class WriterInputTest(unittest.TestCase):
    """The tree the writer is handed, and the only thing that may differ about it.

    This is the failure mode, built as the smallest tree that has it: a corpus holding
    one more than its floor and nothing else wrong. A landing that adds a case cannot
    carry the raised floor (it is master-only), so this is what master holds for as long
    as the writer has not run — and the assertion that refused it sat in `selftest`,
    which `derive` needs green, so the writer could never be the thing that made it true.
    """

    def writer_tree(self, programs, floor_programs):
        """A tree the writer could be handed: this repository's other artifacts, its own corpus.

        The record, its floor and the page that renders it are copied from this checkout
        so that the floor is the only thing that can be a finding, and the tree is a git
        repository so the marker rule has something to read. `compiler/corpus/README.md`
        is deliberately absent: the writer renders it, so its absence is that context's
        to tolerate and nobody else's.
        """
        root = tempfile.mkdtemp(prefix="writer-input-")
        self.addCleanup(shutil.rmtree, root, True)
        base = os.path.join(root, "compiler", "corpus")
        os.makedirs(os.path.join(base, "src", "bin"))
        os.makedirs(os.path.join(base, "refusals"))
        for index in range(programs):
            open(os.path.join(base, "src", "bin", "p%d.rs" % index), "w").close()
        open(os.path.join(base, "refusals", "only.rs"), "w").close()
        with open(os.path.join(base, "refusals.tsv"), "w", encoding="utf-8") as f:
            f.write("case\tE0277\n")
        with open(os.path.join(base, "floor.tsv"), "w", encoding="utf-8") as f:
            f.write("min_programs\t%d\nmin_refusals\t1\nmin_rustc_rows\t1\n" % floor_programs)
        for path in ("conformance/scoreboard.json", "conformance/floor.json", "README.md"):
            target = os.path.join(root, path)
            os.makedirs(os.path.dirname(target), exist_ok=True)
            shutil.copy(os.path.join(ROOT, path), target)
        for path in check_derived.DERIVED_FILES:
            target = os.path.join(root, path)
            os.makedirs(os.path.dirname(target), exist_ok=True)
            open(target, "w").close()
        subprocess.run(["git", "init", "-q"], cwd=root, check=True)
        return root

    def test_a_corpus_one_over_its_floor_is_the_writer_s_to_raise(self):
        """The night's failure mode: the writer's input is accepted, the writer repairs it,
        and the strict publisher arm agrees with what it wrote."""
        root = self.writer_tree(programs=3, floor_programs=2)
        strict = check_derived.published_problems(root, publisher=True)
        self.assertTrue([p for p in strict if "that is not what --raise-floors derives" in p],
                        "the strict publisher arm stopped refusing a floor under its corpus: %s" % strict)
        hand = check_derived.writer_input_problems(root)
        self.assertEqual(hand, [], "the tree the writer is handed was refused by what it is about to write")
        _counts, changed = check_derived.raise_corpus_floors(root)
        self.assertTrue(changed, "the writer's raise moved nothing on a corpus one over its floor")
        self.assertEqual(check_derived.published_problems(root, publisher=True, floor_only=True), [],
                         "the floor the writer wrote is still not what --raise-floors derives")

    def test_a_floor_above_its_corpus_is_never_the_writer_s_to_lower(self):
        """The exclusion is one direction. `--raise-floors` derives a rung above its corpus
        for a fall nothing records, so it is still a finding on the writer's tree too."""
        root = self.writer_tree(programs=2, floor_programs=3)
        problems = check_derived.writer_input_problems(root)
        self.assertTrue([p for p in problems if "the record does not account for" in p],
                        "a floor three over a corpus of two passed the writer's own input: %s" % problems)
        _counts, changed = check_derived.raise_corpus_floors(root)
        self.assertFalse(changed, "the writer's raise moved a floor down")

    def test_a_fall_the_retired_record_accounts_for_is_the_writer_s_to_write(self):
        """The one fall `--raise-floors` does make: `min_refusals` drops by exactly the
        landed retirements, so a tree holding a retired row under its floor is the writer's
        input, not a finding — and the record is what makes the lower rung a derivation."""
        root = self.writer_tree(programs=2, floor_programs=2)
        os.remove(os.path.join(root, "compiler", "corpus", "refusals", "only.rs"))
        with open(os.path.join(root, "compiler", "corpus", "retirements.tsv"), "w", encoding="utf-8") as f:
            f.write("# case\treplaced_by\n"
                    "compiler/corpus/refusals/only.rs\tcompiler/corpus/src/bin/p0.rs\n")
        problems = check_derived.writer_input_problems(root)
        self.assertEqual(problems, [],
                         "a retirement-accounted fall was refused on the tree the writer is handed")
        _counts, changed = check_derived.raise_corpus_floors(root)
        self.assertTrue(changed, "the writer did not write the rung the retired record derives")
        self.assertEqual(check_derived.published_problems(root, publisher=True, floor_only=True), [],
                         "the floor the writer wrote is still not what --raise-floors derives")

    def test_a_branch_that_hand_edits_the_floor_is_still_refused_by_name(self):
        """`--writer-input` is the writer's question and no branch's: a branch that
        moves the floor is refused by the branch rule, which is not reached that way."""
        changes = {"compiler/corpus/floor.tsv": {"base_text": "min_programs\t2\n",
                                                 "head_text": "min_programs\t1\n"}}
        problems = check_derived.judged(changes)
        self.assertTrue(problems, "a branch that lowered the floor passed the branch rule")
        self.assertIn("compiler/corpus/floor.tsv", problems[0])
        self.assertIn("written on master", problems[0])


class WorkflowWriterGrantTest(unittest.TestCase):
    """Who the gate's own step exempts, and under which event.

    `--writer` is a branch name and a path set, never an identity, so the workflow grants
    it in exactly the places that branch is the caller: the bot's pull request, and an
    operator dispatching a run on that branch. The dispatch arm exists because a pull
    request pushed by `github-actions[bot]` gets a run GitHub holds `action_required` — the
    writer could measure perfectly and never see a check pass — and it is the same trust
    either way. The failure mode of widening this is a gate that exempts a branch nobody
    reviewed, so the arms are asserted rather than assumed.
    """

    def grant_block(self):
        with open(os.path.join(ROOT, ".github", "workflows", "busty.yml"), encoding="utf-8") as f:
            text = f.read()
        start = text.index("publisher=''")
        return text[start:text.index("esac", start) + 4]

    def test_the_writer_is_granted_on_its_branch_and_nothing_else(self):
        block = self.grant_block()
        grants = [line.strip() for line in block.splitlines() if "--writer" in line]
        self.assertEqual(len(grants), 2, "the gate grants --writer somewhere new:\n" + "\n".join(grants))
        for line in grants:
            self.assertIn("'capy/derive'", line, "a grant is not conditioned on the writer's branch: %s" % line)
            self.assertIn("then publisher='--writer'; fi ;;", line, "a grant is not the whole arm: %s" % line)
        self.assertTrue(any(line.startswith("pull_request)") and "github.head_ref" in line for line in grants),
                        "the pull request arm is not the writer's branch by head_ref: %s" % grants)
        self.assertTrue(any(line.startswith("workflow_dispatch)") and "github.ref_name" in line for line in grants),
                        "a dispatch is not the writer's branch by ref_name: %s" % grants)

    def test_a_push_to_master_is_the_only_other_arm(self):
        block = self.grant_block()
        arms = [line.strip() for line in block.splitlines()
                if line.strip().endswith(";;") or line.strip().endswith(") ;;")]
        self.assertEqual([line for line in arms if "--master-push" in line],
                         ["push) publisher='--master-push' ;;"],
                         "the push arm changed shape: %s" % arms)
        self.assertEqual(len(arms), 3, "an event was added to the gate without a test: %s" % arms)

    def test_the_gate_receives_the_grant(self):
        with open(os.path.join(ROOT, ".github", "workflows", "busty.yml"), encoding="utf-8") as f:
            text = f.read()
        self.assertIn("--check --base \"$base\" --text $publisher", text,
                      "the grant is computed and not passed to --check")


class WriterWorkflowTest(unittest.TestCase):
    """The writer's trigger, its tree, and its concurrency group, walked from the YAML.

    `selftest` cannot run a `workflow_run` workflow — nothing in this repository can raise
    the event that starts one — so the properties that made the writer a job of the push
    run's tail have to be asserted against the file GitHub reads. The two that earn the
    move are both here: the tree it measures is the sha of the run whose `selftest` passed,
    and a landing that arrives while it measures queues behind it instead of cancelling it.
    """

    def read(self, name):
        with open(os.path.join(ROOT, ".github", "workflows", name), encoding="utf-8") as f:
            return f.read()

    def section(self, text, start, end):
        self.assertIn(start, text, "the workflow no longer has %r" % start)
        return text[text.index(start):text.index(end, text.index(start))]

    def test_the_writer_is_started_by_a_completed_busty_run(self):
        trigger = self.section(self.read("derive.yml"), "\non:\n", "\nconcurrency:")
        self.assertIn("workflow_run:", trigger, "the writer is no longer a workflow_run")
        self.assertIn("workflows: [busty]", trigger, "the writer is not watching the main workflow")
        self.assertIn("types: [completed]", trigger, "the writer is not waiting for the run to finish")

    def test_only_a_master_push_reaches_it(self):
        guard = self.section(self.read("derive.yml"), "    if: |", "    runs-on:")
        for condition in ("workflow_run.event == 'push'",
                          "workflow_run.head_branch == 'master'"):
            self.assertIn(condition, guard, "the writer no longer requires %s" % condition)
        self.assertNotIn("workflow_run.conclusion", guard,
                         "the writer is gated on the run's overall verdict, which is not its "
                         "precondition: a sub-bar memory row reddens it and stalls the writer")
        self.assertIn("github.event_name == 'workflow_dispatch'", guard,
                      "the rehearsal door is not the one other way in")

    def test_a_red_selftest_is_admitted_only_on_the_record_this_writer_rewrites(self):
        # `needs: [build, selftest]` was the old coupling, and `memory` was never in it.
        # Asked of the triggering run by name, a red `selftest` used to be an outright
        # refusal — and with `--gate` refusing a record that is not the corpus, that
        # refused every tree there is: the record drifts, `selftest` goes red on the
        # drift, and the one job that can re-record sits behind it. The refusal moved to
        # a question about the run's own conformance record, and every red that is not
        # the record is still refused.
        text = self.read("derive.yml")
        self.assertNotIn('gate="$(asked selftest)"', text,
                         "the writer is back to one verdict for every reason a lane can fail")
        self.assertNotIn('if [ "$gate" = "failure" ]; then', text,
                         "the writer refuses every red `selftest` again, which is the loop")
        self.assertIn("if: steps.source.outputs.verdict == 'failure'", text,
                      "nothing asks a red `selftest` what it failed on")
        self.assertIn("name: conformance-run-${{ steps.source.outputs.sha }}", text,
                      "the run's own conformance record is not the evidence")
        self.assertIn("scripts/derive_admit.py --record", text,
                      "the admission question is not asked")
        self.assertLess(text.index("scripts/derive_admit.py --record"),
                        text.index("name: Measure master, write the scoreboard"),
                        "a tree is measured before the admission question is asked")

    def test_a_rehearsal_measures_the_tree_it_names_with_even_no_run(self):
        # A dispatch names a tree and not a run. `--status success` here refused the tree
        # the operator named whenever master's push run had been cancelled — which on a
        # landing night is almost every master run, since `settle` stands down and the
        # next landing supersedes it. An absent run is the build-it-here path the
        # cancelled door already has, and the landing step says no verdict came with it.
        text = self.read("derive.yml")
        self.assertNotIn("no successful busty run built $sha", text,
                         "a rehearsal still needs a successful run for the tree it names")
        self.assertIn("--json databaseId,conclusion", text,
                      "the rehearsal lookup does not fall back past a run that did not succeed")
        self.assertIn("measuring it here, with a build made here and no verdict", text,
                      "an absent run is not named as the build-it-here path")

    def test_the_build_is_optional_and_the_tree_is_built_when_it_is_absent(self):
        # A landing cancels the push run before it, and on a night of twenty-six landings
        # almost no push run survives to upload its artifact. The writer owns the sha and
        # a group that cannot cancel it, so it compiles the tree rather than waiting for a
        # run that will never finish -- and the pull request body then carries no verdict.
        text = self.read("derive.yml")
        self.assertIn("continue-on-error: true", text,
                      "a missing artifact is still a failed job")
        self.assertIn("if: steps.artifact.outcome != 'success'", text,
                      "nothing builds the tree when the artifact is absent")
        self.assertIn("cargo build -p busty-driver --bin bustc && cargo test --no-run", text,
                      "the fallback does not build the binary the gate runs")
        self.assertIn("--built \"$BUILT\" --verdict \"$VERDICT\"", text,
                      "the landing step is not told where its binary came from")

    def test_the_tree_it_measures_is_the_run_whose_gate_passed(self):
        text = self.read("derive.yml")
        self.assertIn("ref: ${{ github.event.workflow_run.head_sha", text,
                      "the writer no longer checks out the sha of the run that triggered it")

    def test_a_landing_queues_behind_the_measurement_instead_of_cancelling_it(self):
        # The whole point of the move: `busty` is `busty-${{ github.ref }}` with
        # `cancel-in-progress: true`, and the writer sat inside it. One group, never
        # cancelling: a second landing waits rather than discards. One group and not one
        # per sha, because a self-building writer per cancelled push is fifteen minutes
        # each and a landing night queued four of them at once -- GitHub keeps one pending
        # run per group, so the newest trigger replaces the pending one and a measurement
        # already running is never touched.
        text = self.read("derive.yml")
        group = self.section(text, "concurrency:", "\npermissions:")
        self.assertIn("derive-master", group,
                      "the writer is no longer one serialised lane")
        self.assertIn("cancel-in-progress: false", group,
                      "a later landing can cancel a measurement again")
        keys = [line.strip() for line in text.splitlines()
                if line.strip().startswith("cancel-in-progress:")]
        self.assertEqual(keys, ["cancel-in-progress: false"],
                         "the file states a second concurrency key: %s" % keys)

    def test_a_rehearsal_is_not_cancelled_by_the_next_landing(self):
        # A dispatch names the tree it measures and is run when the automatic lane is
        # jammed. In one group it never started: run 49557788970, dispatched on master's
        # tip at 14:02Z, was cancelled two minutes later by a landing's trigger, because
        # GitHub keeps one pending run per group and a newer run takes it. The rehearsal
        # is the one trigger whose tree is a person's decision rather than the newest
        # landing's, so it gets a group of its own.
        group = self.section(self.read("derive.yml"), "concurrency:", "\npermissions:")
        self.assertIn("github.event_name == 'workflow_dispatch'", group,
                      "a rehearsal shares the landing group and is superseded by the next one")
        self.assertIn("format('derive-rehearsal-{0}', github.run_id)", group,
                      "a rehearsal is not keyed to its own run")

    def test_it_measures_with_the_build_that_run_made(self):
        text = self.read("derive.yml")
        self.assertIn("name: busty-build-${{ steps.source.outputs.run }}", text,
                      "the build is not the triggered run's artifact")
        self.assertIn("run-id: ${{ steps.source.outputs.run }}", text,
                      "the build is not fetched from the run that made it")
        self.assertNotIn("busty-build-${{ github.run_id }}", text,
                      "the writer is looking for its own run's artifact, which does not exist")

    def landing_script(self, tree, supports):
        """Run the landing step's shell against a stub, and return the argv it passed on.

        The step is the one place the workflow talks to code from a *different* commit:
        the workflow file is the default branch at trigger time, the script is the sha
        being measured. A stub answers `--help` with or without `--verdict`, which is
        exactly the difference between a tree that knows the flag and one that does not.
        """
        block = self.section(self.read("derive.yml"), "      - name: Land the derived files",
                             "      - name: Summarize")
        body = block.split("run: |", 1)[1]
        body = "\n".join(line[10:] if line.startswith(" " * 10) else line
                         for line in body.splitlines())
        os.makedirs(os.path.join(tree, "scripts"), exist_ok=True)
        stub = os.path.join(tree, "scripts", "derive_publish.py")
        with open(stub, "w", encoding="utf-8") as f:
            # The help is 200 KB with the flag on its first line: a `grep -q` reading that
            # pipeline exits at the match and leaves the producer in a dead pipe, which is
            # the shape that reads as "no flag" under `bash -e -o pipefail`.
            f.write("import os, sys\n"
                    "argv = ' '.join(sys.argv[1:])\n"
                    "if '--help' in sys.argv:\n"
                    "    print('options: --write --verdict' if os.environ['SUPPORTS'] == '1'"
                    " else 'options: --write --summary')\n"
                    "    print('x' * 200000)\n"
                    "    sys.exit(0)\n"
                    "open(os.environ['ARGV_OUT'], 'a').write(argv + '\\n')\n")
        out = os.path.join(tree, "argv.txt")
        env = dict(os.environ, GH_TOKEN="x", BUILT="self", VERDICT="cancelled",
                   GITHUB_STEP_SUMMARY=os.path.join(tree, "summary.md"),
                   ARGV_OUT=out, SUPPORTS=supports)
        # `-o pipefail` is the strict shell: it is what `shell: bash` means on this
        # platform, and the probe must not depend on the producer surviving a closed pipe.
        code = subprocess.run(["bash", "-e", "-o", "pipefail", "-c", body], cwd=tree, env=env,
                              capture_output=True, text=True)
        self.assertEqual(code.returncode, 0, code.stdout + code.stderr)
        with open(out, encoding="utf-8") as f:
            argv = f.read().strip().splitlines()[-1]
        return argv, code.stdout + code.stderr

    def test_a_tree_that_predates_the_provenance_flags_still_lands(self):
        """A cancelled tree can be older than the workflow that measures it. The first
        real writer run died on `unrecognized arguments: --built self --verdict cancelled`
        after it had already measured, which is a lost measurement for a flag name."""
        tree = tempfile.mkdtemp(prefix="derive-probe-")
        try:
            argv, output = self.landing_script(tree, supports="0")
            self.assertNotIn("--built", argv, "an older script was handed a flag it refuses: %s" % argv)
            self.assertIn("--summary", argv)
            # The one thing the probe cannot cure, said out loud: the old script writes the
            # old body, which claims the numbers came from this run's own artifact.
            self.assertIn("::warning::", output,
                          "an old tree landed without provenance but said nothing about it")
            self.assertIn("the build is 'self' and the selftest verdict is 'cancelled'", output,
                          "the warning does not say what was true instead: %s" % output[-400:])

            argv, output = self.landing_script(tree, supports="1")
            self.assertIn("--built self --verdict cancelled", argv,
                          "a script that accepts the provenance was not given it: %s" % argv)
            self.assertNotIn("::warning::", output,
                             "a tree that reported its provenance was warned about anyway")
        finally:
            shutil.rmtree(tree, ignore_errors=True)

    def gate_script(self, tree, waiting="", approve="ok", on_branch=True, running="0", dispatch="ok"):
        """Run the landing-gate step's shell with `git`, `gh` and `sleep` stubbed.

        The step exists because a `pull_request` run caused by a `GITHUB_TOKEN` push is
        created approval-required, and an unapproved run reports no check at all: the
        landing pull request sat BLOCKED on master's two required checks for two days
        while the writer finished run after run. Nothing in this repository can raise
        that event, so the step's own shell is what a test can hold.
        """
        text = self.read("derive.yml")
        block = text[text.index("      - name: Start the gate the landing pull request needs"):]
        # To the next step, not to the end of the file: a harness that read on ran the
        # following step's YAML as shell, and it only stayed green while this was the
        # last step in the workflow.
        following = block.find("\n      - name:", 1)
        if following != -1:
            block = block[:following]
        body = block.split("run: |", 1)[1]
        body = "\n".join(line[10:] if line.startswith(" " * 10) else line
                         for line in body.splitlines())
        bin_dir = os.path.join(tree, "bin")
        os.makedirs(bin_dir, exist_ok=True)
        head, other = "a" * 40, "b" * 40
        stubs = {
            "git": "#!/bin/sh\ncase \"$1\" in\n"
                   "  rev-parse) echo \"$STUB_HEAD\" ;;\n"
                   "  ls-remote) printf '%s\\trefs/heads/capy/derive\\n' \"$STUB_REMOTE\" ;;\n"
                   "esac\n",
            "sleep": "#!/bin/sh\nexit 0\n",
            "gh": "#!/bin/sh\n"
                  "echo \"$*\" >> \"$STUB_CALLS\"\n"
                  "case \"$*\" in\n"
                  "  */approve) [ \"$STUB_APPROVE\" = ok ] && exit 0 || exit 1 ;;\n"
                  "  workflow\\ run*) [ \"$STUB_DISPATCH\" = ok ] && exit 0 || exit 1 ;;\n"
                  "  *'| length'*) echo \"$STUB_RUNNING\" ;;\n"
                  "  *'--jq '*) echo \"$STUB_WAITING\" ;;\n"
                  "esac\n"
                  "exit 0\n",
        }
        for name, script in stubs.items():
            path = os.path.join(bin_dir, name)
            with open(path, "w", encoding="utf-8") as f:
                f.write(script)
            os.chmod(path, 0o755)
        calls = os.path.join(tree, "calls.txt")
        if os.path.exists(calls):
            os.remove(calls)
        env = dict(os.environ, PATH=bin_dir + os.pathsep + os.environ["PATH"],
                   REPO="kridaydave/bustycom", STUB_HEAD=head,
                   STUB_REMOTE=head if on_branch else other,
                   STUB_WAITING=waiting, STUB_APPROVE=approve, STUB_RUNNING=running,
                   STUB_DISPATCH=dispatch,
                   STUB_CALLS=calls, GH_TOKEN="x")
        code = subprocess.run(["bash", "-e", "-o", "pipefail", "-c", body], cwd=tree, env=env,
                              capture_output=True, text=True)
        logged = ""
        if os.path.exists(calls):
            with open(calls, encoding="utf-8") as f:
                logged = f.read()
        return code, logged

    def test_the_landing_pull_request_is_started_so_that_it_can_be_merged(self):
        tree = tempfile.mkdtemp(prefix="derive-gate-")
        try:
            # A run that landed on master left no pull request, and must not start one's gate.
            code, logged = self.gate_script(tree, waiting="111 222", on_branch=False)
            self.assertEqual(code.returncode, 0, code.stdout + code.stderr)
            self.assertNotIn("/approve", logged, "a landing on master started a pull request's gate")

            # The cheap door: the pull request's own run, approved, is the gate it needs.
            code, logged = self.gate_script(tree, waiting="111 222")
            self.assertEqual(code.returncode, 0, code.stdout + code.stderr)
            self.assertIn("/actions/runs/111/approve", logged,
                          "the waiting run is never approved, so the pull request cannot merge: %s" % logged)
            self.assertIn("/actions/runs/222/approve", logged)
            self.assertNotIn("workflow run", logged, "the expensive door was used when approval worked")

            # And the belt: an approval GitHub refuses becomes the documented dispatch.
            code, logged = self.gate_script(tree, waiting="111", approve="no")
            self.assertEqual(code.returncode, 0, code.stdout + code.stderr)
            self.assertIn("workflow run busty.yml --ref capy/derive", logged,
                          "an approval that was refused left the pull request with no gate: %s" % logged)

            # A gate already running is not a gate to start.
            code, logged = self.gate_script(tree, running="1")
            self.assertEqual(code.returncode, 0, code.stdout + code.stderr)
            self.assertNotIn("/approve", logged)

            # A head with no run at all is the *ordinary* state for a token-opened pull
            # request, not a broken one: GitHub starts no run for a `GITHUB_TOKEN` push, so
            # there is nothing to approve and the dispatch below is the door. It used to
            # read red here, and 7 of the 8 failing derive runs in the 24 h to 03:06Z died
            # on that refusal with the record already pushed.
            code, logged = self.gate_script(tree)
            self.assertEqual(code.returncode, 0, code.stdout + code.stderr)
            self.assertIn("workflow run busty.yml --ref capy/derive", logged,
                          "a head with no run was neither approved nor dispatched: %s" % logged)
            self.assertNotIn("/approve", logged, "a run that does not exist was approved")

            # What must still read red is a head no run can be started for: a pull request
            # with no run and a refused dispatch is one that cannot be merged, and saying so
            # is the difference between this step failing and the merge failing later.
            code, _ = self.gate_script(tree, dispatch="no")
            self.assertEqual(code.returncode, 2, "a head with no run and a refused dispatch read green")
            self.assertIn("::error::", code.stdout)
        finally:
            shutil.rmtree(tree, ignore_errors=True)

    def test_the_writer_may_approve_the_run_its_own_pull_request_started(self):
        text = self.read("derive.yml")
        permissions = self.section(text, "    permissions:\n      contents: write", "    steps:")
        self.assertIn("actions: write", permissions,
                      "the approval the landing gate needs is not a permission the job holds")

    def test_the_repository_has_exactly_one_writer(self):
        busty = self.read("busty.yml")
        self.assertNotIn("\n  derive:\n", busty, "the main workflow still defines a writer")
        self.assertNotIn("inputs.derive", busty, "a rehearsal input survived the move")
        self.assertIn("\n  derive:\n", self.read("derive.yml"), "nothing defines the writer")


class BuildFreshnessTest(unittest.TestCase):
    """The one half of a lane's trustworthiness a repository can assert about itself.

    `build` restores `compiler/target` from a cache keyed on the lockfile and not on the
    source, so it can hand every downstream lane a `bustc` cargo restored rather than
    produced. The check is the shape of that: a source newer than the binary means the
    compile did not make it — and now that the binary travels to lanes that did not
    compile it, the same step writes the manifest those lanes verify, so the tree the
    check refuses is the tree the manifest would have described. The other half — a
    lane's conclusion is about the merge ref it started on — is in
    `docs/derived-artifacts.md`, and no check can close it.
    """

    def run_check(self, tree):
        with open(os.path.join(ROOT, ".github", "workflows", "busty.yml"), encoding="utf-8") as f:
            text = f.read()
        start = text.index("      - name: Refuse to package a binary older than the checkout")
        end = text.index("      - name: Package this run's build for the gate")
        body = text[start:end].split("run: |", 1)[1]
        body = "\n".join(line[10:] if line.startswith(" " * 10) else line
                         for line in body.splitlines())
        return subprocess.run(["bash", "-e", "-c", body], cwd=tree, capture_output=True, text=True)

    def tree(self, source_age, binary_age, generated_age=None):
        """A checkout the step can run in: sources, both binaries, and a HEAD.

        `scripts/build_manifest.py` records the commit the build was made from, so the
        tree has to be one — a manifest naming no HEAD is refused rather than written
        with an empty field.
        """
        root = tempfile.mkdtemp(prefix="build-freshness-")
        os.makedirs(os.path.join(root, "compiler", "crates", "busty-driver", "src"))
        os.makedirs(os.path.join(root, "compiler", "target", "debug"))
        os.makedirs(os.path.join(root, "compiler", "target", "release"))
        os.makedirs(os.path.join(root, "scripts"))
        shutil.copy(os.path.join(ROOT, "scripts", "build_manifest.py"),
                    os.path.join(root, "scripts", "build_manifest.py"))
        source = os.path.join(root, "compiler", "crates", "busty-driver", "src", "lib.rs")
        pairs = [(source, source_age),
                 (os.path.join(root, "compiler", "target", "debug", "bustc"), binary_age),
                 (os.path.join(root, "compiler", "target", "release", "bustc"), binary_age)]
        for path, age in pairs:
            with open(path, "w", encoding="utf-8") as f:
                f.write("")
            os.utime(path, (age, age))
        if generated_age is not None:
            out = os.path.join(root, "compiler", "target", "debug", "build", "out")
            os.makedirs(out)
            generated = os.path.join(out, "generated.rs")
            with open(generated, "w", encoding="utf-8") as f:
                f.write("")
            os.utime(generated, (generated_age, generated_age))
        subprocess.run(["git", "init", "-q"], cwd=root, check=True)
        subprocess.run(["git", "add", "-A"], cwd=root, check=True)
        subprocess.run(["git", "-c", "user.name=test", "-c", "user.email=test@example.invalid",
                        "commit", "-qm", "the tree this build was made from"],
                       cwd=root, check=True)
        return root

    def test_a_binary_the_checkout_is_newer_than_fails_the_job_by_name(self):
        tree = self.tree(source_age=2_000, binary_age=1_000)
        try:
            result = self.run_check(tree)
            self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
            self.assertIn("is older than", result.stdout,
                          "the job failed without saying the binary is older than a source")
            self.assertIn("src/lib.rs", result.stdout,
                          "the job failed without naming the source that is newer than the binary")
            self.assertIn("restore and not this checkout", result.stdout,
                          "the refusal does not say what it means: a restored binary, not a build")
        finally:
            shutil.rmtree(tree, ignore_errors=True)

    def test_a_binary_the_compile_produced_passes(self):
        tree = self.tree(source_age=1_000, binary_age=2_000)
        try:
            result = self.run_check(tree)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        finally:
            shutil.rmtree(tree, ignore_errors=True)

    def test_generated_output_the_same_job_writes_is_not_a_stale_source(self):
        # Build-script output lands under `compiler/target` after the link; counting it
        # would fail every job on a tree whose build script emits Rust.
        tree = self.tree(source_age=1_000, binary_age=2_000, generated_age=3_000)
        try:
            result = self.run_check(tree)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        finally:
            shutil.rmtree(tree, ignore_errors=True)


class BuildPrefixTest(unittest.TestCase):
    """`build` is the serial prefix of every required check, so what it compiles is a wall.

    `selftest` starts when `build` ends and not before, so a profile compiled there is
    paid by every pull request's merge path even when only a lane beside it reads the
    result. This repository paid that twice on run 49258325265, in a `build` of 97 s whose
    compile was 80 s: `cargo test --no-run` (13.15 s), whose `debug/deps` the handoff
    excludes, so no lane ever unpacked a test binary from it; and the `release` driver
    (52.06 s), which only `memory` and `distance` read and neither waits for `selftest`.

    Both are compiled where they are measured now, and these three assertions are what
    keeps a profile from drifting back onto the prefix. The one that matters most is the
    second: a lane naming a binary the producer no longer writes fails at download time,
    which is a red required check on every pull request -- but it is the shape that made
    this change safe to land, so it is asserted rather than trusted.
    """

    PRODUCER = "build"
    COMPILE = "      - name: Compile the debug driver the gates run"
    MANIFEST = "      - name: Refuse to package a binary older than the checkout"
    PACKAGE = "      - name: Package this run's build for the gate"

    def read(self, path):
        with open(os.path.join(ROOT, path), encoding="utf-8") as f:
            return f.read()

    def jobs(self):
        text = self.read(".github/workflows/busty.yml")
        body = text[text.index("\njobs:\n"):]
        marks = [(m.start(), m.group(1)) for m in re.finditer(r"(?m)^  ([A-Za-z][\w-]*):$", body)]
        return {name: body[at:(marks[i + 1][0] if i + 1 < len(marks) else len(body))]
                for i, (at, name) in enumerate(marks)}

    def step(self, job, start, end):
        block = self.jobs()[job]
        self.assertIn(start, block, "`%s` no longer has %r" % (job, start))
        self.assertIn(end, block, "`%s` no longer has %r" % (job, end))
        return block[block.index(start):block.index(end, block.index(start))]

    def test_the_prefix_builds_the_debug_driver_and_nothing_else(self):
        body = self.step(self.PRODUCER, self.COMPILE, self.MANIFEST).split("run: |", 1)[1]
        commands = [line.strip() for line in body.splitlines()
                    if "cargo build" in line or "cargo test" in line]
        self.assertEqual(len(commands), 1,
                         "`build` runs %d cargo commands; the run's serial prefix compiles the "
                         "one driver its downstream lanes run and nothing else: %s"
                         % (len(commands), commands))
        self.assertNotIn("--release", body,
                         "the release profile is back on the merge path's serial prefix; only "
                         "`memory` and `distance` read it and neither waits for `selftest`")
        self.assertNotIn("--no-run", body,
                         "`cargo test --no-run` is back in `build`, and its `debug/deps` is "
                         "excluded from the handoff, so its output reaches no lane")

    def test_no_lane_takes_a_provider_the_build_does_not_write(self):
        written = set(re.findall(r"--binary (\S+)",
                                 self.step(self.PRODUCER, self.MANIFEST, self.PACKAGE)))
        self.assertTrue(written, "`build` writes a manifest that names no binary")
        for job, block in self.jobs().items():
            for taken in re.findall(r"(?m)^\s+binaries:\s*(.+)$", block):
                for binary in taken.split():
                    self.assertIn(binary, written,
                                  "`%s` takes %r from the handoff and `build` packages only %s: "
                                  "the lane would fail on the download"
                                  % (job, binary, sorted(written)))

    def test_a_lane_that_runs_the_shipped_driver_builds_it(self):
        # The command each lane builds it with, named per lane: `distance` builds the driver
        # alone, and `memory` builds it beside `busty-macro-host` since 18 Dec, because that
        # host is a separate crate the release driver spawns out of its own directory and a
        # driver without one refuses a proc-macro input (BUST-710, BUST-795).
        commands = {
            "memory": "cargo build --release -p busty-driver -p busty-macro-host",
            "distance": "cargo build --release -p busty-driver --bin bustc",
        }
        for job, command in commands.items():
            block = self.jobs()[job]
            self.assertIn(command, block,
                          "`%s` runs `release/bustc` and does not build it that way; the "
                          "handoff no longer carries that profile" % job)
            self.assertIn("--binary release/bustc", block,
                          "`%s` builds the release driver without holding it to "
                          "`build_manifest.py write`'s stale-binary refusal" % job)


class BaseResolutionTest(unittest.TestCase):
    """Where a change set starts, and the one case where this refuses to guess.

    A `pull_request` checkout brings the merge ref and not every base branch's refs, so
    a clone can hold a full history and no `origin/master`. #474 died on exactly that:
    a merge-commit head, no resolvable base, and `selftest` refused 37 s in — a false
    red that costs a whole re-run in a pool the queue is made of. A merge head's first
    parent is the base it was merged with, so `HEAD^1..HEAD` *is* the pull request's own
    change set and `base_of` must return it. What must not change is the last step: a
    checkout with no base and no parent has no change set, and it refuses rather than
    judging against nothing.
    """

    def repo(self, merge=False):
        root = tempfile.mkdtemp(prefix="base-")
        self.addCleanup(shutil.rmtree, root, ignore_errors=True)
        git = ["git", "-c", "user.name=test", "-c", "user.email=test@example.invalid"]
        # `trunk`, not `master`: a pull request's checkout has no local `master` either,
        # and a fixture that does would resolve through the candidate this test is about
        # rather than through the fallback.
        subprocess.run(["git", "init", "-q", "-b", "trunk"], cwd=root, check=True)
        for message in ("one", "two"):
            with open(os.path.join(root, "file.txt"), "a", encoding="utf-8") as f:
                f.write(message + "\n")
            subprocess.run(git + ["add", "-A"], cwd=root, check=True)
            subprocess.run(git + ["commit", "-qm", message], cwd=root, check=True)
        if merge:
            subprocess.run(["git", "checkout", "-q", "-b", "side", "HEAD~1"], cwd=root, check=True)
            with open(os.path.join(root, "side.txt"), "w", encoding="utf-8") as f:
                f.write("side\n")
            subprocess.run(git + ["add", "-A"], cwd=root, check=True)
            subprocess.run(git + ["commit", "-qm", "side"], cwd=root, check=True)
            subprocess.run(["git", "checkout", "-q", "trunk"], cwd=root, check=True)
            subprocess.run(git + ["merge", "--no-ff", "-m", "the merge ref", "side"], cwd=root,
                           check=True, capture_output=True)
            # Detached, like the merge ref GitHub checks out for a pull request.
            subprocess.run(["git", "checkout", "-q", "--detach", "HEAD"], cwd=root, check=True)
        return root

    def rev(self, root, what):
        result = subprocess.run(["git", "rev-parse", "--verify", "--quiet", what], cwd=root,
                                capture_output=True, text=True)
        return result.stdout.strip()

    def test_a_merge_head_with_no_base_branch_is_judged_against_its_first_parent(self):
        root = self.repo(merge=True)
        self.assertEqual(subprocess.run(["git", "rev-list", "--parents", "-n1", "HEAD"], cwd=root,
                                        capture_output=True, text=True).stdout.count(" "), 2,
                         "this is not a merge commit, so the case under test is not the case built")
        self.assertEqual(self.rev(root, "origin/master"), "", "the fixture has a base branch, so it does not "
                         "reproduce a pull request's checkout")
        base = check_derived.base_of(cwd=root)
        self.assertEqual(self.rev(root, base), self.rev(root, "HEAD^1"),
                         "a merge head with no base branch was not judged against the branch it was merged with")

    def test_a_branch_head_with_no_base_branch_is_judged_against_its_previous_commit(self):
        root = self.repo(merge=False)
        base = check_derived.base_of(cwd=root)
        self.assertEqual(self.rev(root, base), self.rev(root, "HEAD~1"))

    def test_a_base_branch_is_preferred_when_the_clone_has_one(self):
        root = self.repo(merge=False)
        subprocess.run(["git", "update-ref", "refs/remotes/origin/master", "HEAD"], cwd=root, check=True)
        self.assertEqual(check_derived.base_of(cwd=root), "origin/master")

    def test_a_checkout_with_no_base_and_no_parent_refuses(self):
        root = tempfile.mkdtemp(prefix="base-root-")
        self.addCleanup(shutil.rmtree, root, ignore_errors=True)
        subprocess.run(["git", "init", "-q", "-b", "master"], cwd=root, check=True)
        with self.assertRaises(check_derived.NoBase) as refused:
            check_derived.base_of(cwd=root)
        self.assertIn("Name a base with --base", str(refused.exception))

    def test_the_workflow_still_refuses_rather_than_judging_against_nothing(self):
        # Read out of the YAML, because the sentence a red run prints is the evidence a
        # reader has: the two fallbacks must not have replaced it.
        with open(os.path.join(ROOT, ".github", "workflows", "busty.yml"), encoding="utf-8") as f:
            text = f.read()
        self.assertIn("Refusing to judge this branch against nothing.", text)
        self.assertIn('git fetch --no-tags --quiet --depth=50 origin', text,
                      "the base branch is not fetched by name, so a clone without it still cannot resolve a base")
        self.assertIn("git rev-parse HEAD^1", text,
                      "the merge head's first parent is not tried before the refusal")


class CorpusCallerTest(unittest.TestCase):
    """The branch arm of the floor comparison has a caller a repository can reach.

    The reviewer of #268 deleted a corpus program on a full clone and every gate on
    that tree said ok, because the arm existed and nothing called it. This builds the
    same tree and asks `check()`, which is the question the reviewer asked.
    """

    def setUp(self):
        self.dir = tempfile.mkdtemp(prefix="corpus-caller-")
        subprocess.run(["git", "init", "-q"], cwd=self.dir, check=True)
        for relative, body in (("compiler/corpus/src/bin/a.rs", ""),
                               ("compiler/corpus/src/bin/b.rs", ""),
                               ("compiler/corpus/refusals/only.rs", ""),
                               ("compiler/corpus/refusals.tsv", "case\tE0277\n"),
                               ("compiler/corpus/floor.tsv",
                                "min_programs\t2\nmin_refusals\t1\nmin_rustc_rows\t1\n")):
            self.write(relative, body)
        self.commit("base")

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)

    def write(self, relative, body):
        path = os.path.join(self.dir, relative)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as f:
            f.write(body)

    def commit(self, message):
        env = dict(os.environ, **check_derived.IDENTITY)
        subprocess.run(["git", "add", "-A"], cwd=self.dir, check=True)
        subprocess.run(["git", "commit", "-qm", message], cwd=self.dir, check=True, env=env)

    def gate(self):
        return check_derived.check(base="HEAD~1", cwd=self.dir)

    def test_a_branch_that_deletes_a_program_is_refused_by_the_gate(self):
        os.remove(os.path.join(self.dir, "compiler", "corpus", "src", "bin", "b.rs"))
        self.commit("delete a program")
        problems = self.gate()
        self.assertTrue(any("shrank below the floor" in problem for problem in problems),
                        "the corpus held one program under its floor and the gate said ok: %s" % problems)

    def test_a_branch_that_adds_a_program_is_not_refused(self):
        self.write("compiler/corpus/src/bin/c.rs", "")
        self.commit("add a program")
        problems = self.gate()
        self.assertEqual([problem for problem in problems if "min_programs" in problem], [],
                         "a branch that grew the corpus was refused by its floor: %s" % problems)

    def test_a_change_outside_the_corpus_asks_no_arm(self):
        self.write("harness/notes.txt", "a note\n")
        self.commit("a note")
        problems = self.gate()
        self.assertEqual([problem for problem in problems if "floor" in problem], [], problems)

    def test_a_branch_that_drops_a_coded_refusal_row_is_refused_by_the_gate(self):
        """`min_rustc_rows` is counted from this table, so a row leaving it is a shrink.

        The table is not a case and its rows are not files, so before this the change set
        asked no arm at all and the gate read ok on a corpus 39 under its own floor.
        """
        self.write("compiler/corpus/refusals.tsv", "case\tBUSTY002\n")
        self.commit("the refusal keeps its code and loses its rustc code")
        problems = self.gate()
        self.assertTrue(any("min_rustc_rows" in problem and "shrank below the floor" in problem
                            for problem in problems),
                        "a branch dropped the only coded row of the refusal table and the gate said ok: %s"
                        % problems)


class FloorContextTest(unittest.TestCase):
    """Which arm a change set asks for, and the two sets that decide it."""

    def test_a_case_anywhere_in_the_corpus_asks_the_branch_arm(self):
        for path in ("compiler/corpus/src/bin/new.rs",
                     "compiler/corpus/refusals/new.rs",
                     "conformance/corpus/slice/new.rs"):
            with self.subTest(path=path):
                self.assertEqual(check_derived.floor_context([path]), "branch")

    def test_an_unrelated_change_asks_nothing(self):
        self.assertIsNone(check_derived.floor_context(["harness/cli.py", "docs/x.md"]))

    def test_the_refusal_table_asks_the_floor_arm(self):
        """It is not a case, and it is where `min_rustc_rows` is counted from.

        A floored count lives in this one table, so the arm has to read a change set that
        touches it. It is a source of a count and never the thing the count is about: the
        set the arm selects on is `CORPUS_SOURCES`, and `CORPUS_CASES` stays the cases.
        """
        self.assertEqual(check_derived.floor_context(["compiler/corpus/refusals.tsv"]), "branch")
        self.assertFalse("compiler/corpus/refusals.tsv".startswith(check_derived.CORPUS_CASES))

    def test_the_publisher_landing_asks_the_publisher_arm(self):
        self.assertEqual(check_derived.floor_context(sorted(check_derived.PUBLISHED), master_push=True),
                         "publisher")

    def test_the_publisher_arm_needs_a_push_to_master(self):
        self.assertIsNone(check_derived.floor_context(sorted(check_derived.PUBLISHED)),
                          "a branch carrying the five asked for the publisher's arm")

    def test_the_ledgers_are_not_cases(self):
        """The skip that hid a contradicting floor read this set, not the cases (finding B)."""
        for path in ("compiler/corpus/floor.tsv", "compiler/corpus/README.md",
                     "compiler/corpus/refusals.tsv"):
            with self.subTest(path=path):
                self.assertFalse(path.startswith(check_derived.CORPUS_CASES),
                                 "%s is treated as a case, so a floor that contradicts the corpus is skipped"
                                 % path)


class RetirementTest(unittest.TestCase):
    """The `retired` record: what a branch may spend, and what it may not.

    A retirement deletes a refusal row and names the program that answers the same
    question. Four things have to be true at once for it to buy a branch the right to sit
    under master's floor, and each of these tests removes exactly one of them.
    """

    RETIRED_ROW = "compiler/corpus/refusals/gone.rs"
    REPLACEMENT = "compiler/corpus/src/bin/p_new.rs"

    def tree(self, record_line=True, replacement=True, stale_row=False):
        root = tempfile.mkdtemp(prefix="retirement-")
        self.addCleanup(shutil.rmtree, root, True)
        for path, body in (("compiler/corpus/src/bin/p_new.rs", "fn main() {}\n"),
                           ("compiler/corpus/refusals/only.rs", "// a refusal\n"),
                           ("compiler/corpus/refusals.tsv", "only\tE0277\n"),
                           ("compiler/corpus/floor.tsv",
                            "min_programs\t1\nmin_refusals\t2\nmin_rustc_rows\t1\n")):
            os.makedirs(os.path.dirname(os.path.join(root, path)), exist_ok=True)
            if path == self.REPLACEMENT and not replacement:
                continue
            with open(os.path.join(root, path), "w", encoding="utf-8") as f:
                f.write(body)
        if stale_row:
            os.makedirs(os.path.join(root, os.path.dirname(self.RETIRED_ROW)), exist_ok=True)
            with open(os.path.join(root, self.RETIRED_ROW), "w", encoding="utf-8") as f:
                f.write("// the row came back\n")
        body = "# case\treplaced_by\n"
        if record_line:
            body += "%s\t%s\n" % (self.RETIRED_ROW, self.REPLACEMENT)
        with open(os.path.join(root, "compiler/corpus/retirements.tsv"), "w", encoding="utf-8") as f:
            f.write(body)
        os.makedirs(os.path.join(root, "conformance"), exist_ok=True)
        with open(os.path.join(root, "conformance", "floor.json"), "w", encoding="utf-8") as f:
            f.write('{"min_cases": 0, "min_passed": 0}\n')
        return root

    def changes(self, record_is_new=True):
        """The change set a retiring branch carries: the row deleted, the record moved.

        `record_is_new=False` is a branch that inherited an entry master already has: the
        line is in both the base and the head, which is exactly the shape a branch would
        try to spend a second time.
        """
        header = "# case\treplaced_by\n"
        line = "%s\t%s\n" % (self.RETIRED_ROW, self.REPLACEMENT)
        base = header if record_is_new else header + line
        return {self.RETIRED_ROW: {"base_text": None, "head_text": None},
                check_derived.RETIRED: {"base_text": base, "head_text": header + line}}

    def floor_problems(self, root, changes):
        problems = check_derived.published_problems(root, floor_only=True, changes=changes)
        return [problem for problem in problems if "min_refusals" in problem]

    def test_a_retirement_that_names_its_replacement_lets_a_branch_sit_under_the_floor(self):
        root = self.tree()
        self.assertEqual(self.floor_problems(root, self.changes()), [],
                         "a recorded retirement did not buy the branch its one row")

    def test_a_retirement_with_no_replacement_is_a_shrink(self):
        root = self.tree(replacement=False)
        problems = check_derived.published_problems(root, floor_only=True, changes=self.changes())[0]
        self.assertIn("no replacement program", problems)
        self.assertIn(self.REPLACEMENT, problems)

    def test_a_retired_row_that_comes_back_fails_the_record(self):
        root = self.tree(stale_row=True)
        problems = check_derived.published_problems(root, floor_only=True, changes=self.changes())
        self.assertTrue(any("still holds it" in problem for problem in problems), problems)
        spendable, _ = check_derived.retirements(root, self.changes())
        self.assertEqual(spendable, 0, "a stale record still bought the branch a row")
        # Master's own context: a record whose replacement never arrived, or whose row
        # came back, must redden the landing too. Otherwise the record rots where nobody
        # is looking and the lowered rung keeps a dead justification.
        landing = check_derived.published_problems(root, publisher=True)
        self.assertTrue(any("still holds it" in problem for problem in landing), landing)

    def test_an_inherited_entry_cannot_be_spent_again(self):
        root = self.tree()
        problems = self.floor_problems(root, self.changes(record_is_new=False))
        self.assertTrue(any("shrank below the floor" in problem for problem in problems),
                        "a branch spent an entry it inherited: %s" % problems)

    def test_a_change_set_that_carries_no_record_spends_nothing(self):
        """The entries master already landed are already in the floor master published.

        Counting them again made every branch that deleted a refusal row — with no record
        of its own, which is the shrink this rule exists to refuse — able to sit under
        master's floor by however many retirements master had ever recorded.
        """
        root = self.tree()
        changes = {self.RETIRED_ROW: {"base_text": None, "head_text": None}}
        self.assertTrue(self.floor_problems(root, changes),
                        "a change set carrying no record spent master's entry anyway")
        spendable, _problems = check_derived.retirements(root, changes)
        self.assertEqual(spendable, 0, "an entry this change set did not introduce was spendable")

    def test_the_writer_lowers_a_rung_only_by_the_landed_retirements(self):
        root = self.tree()
        counts, changed = check_derived.raise_corpus_floors(root)
        self.assertEqual(counts["min_refusals"], 1)
        self.assertTrue(changed)
        with open(os.path.join(root, "compiler/corpus/floor.tsv"), encoding="utf-8") as f:
            written = dict(line.split("\t") for line in f.read().splitlines()
                           if "\t" in line and not line.startswith("#"))
        self.assertEqual(int(written["min_refusals"]), 1,
                         "the writer refused a fall its record accounts for")

    def test_the_writer_lowers_a_floor_one_above_the_corpus_when_the_record_names_the_trade(self):
        """The tree master actually shipped, at the numbers it actually shipped with.

        #345 deleted `refusals/for_over_range_value.rs` and added `p41_range_value_for`
        in the same landing, so master held 221 refusals under a floor of 222 and every
        open pull request read `the refusal table has 221 entries and the floor is 222`.
        The corpus here is the repository's own, so the numbers stay true as it grows: the
        floor is set one above what the tree holds, and the writer may close that gap only
        because the record names the row that went and the program that answered it.
        """
        real = os.path.join(check_derived.ROOT, "compiler", "corpus")
        root = tempfile.mkdtemp(prefix="retirement-master-")
        self.addCleanup(shutil.rmtree, root, True)
        corpus = os.path.join(root, "compiler", "corpus")
        os.makedirs(os.path.join(corpus, "src", "bin"), exist_ok=True)
        shutil.copytree(os.path.join(real, "refusals"), os.path.join(corpus, "refusals"))
        shutil.copy(os.path.join(real, "refusals.tsv"), os.path.join(corpus, "refusals.tsv"))
        shutil.copy(os.path.join(real, "src", "bin", "p41_range_value_for.rs"),
                    os.path.join(corpus, "src", "bin", "p41_range_value_for.rs"))
        held = check_derived.corpus_counts(root)["min_refusals"]
        self.assertGreater(held, 0, "the copied corpus holds no refusal rows")

        def floor():
            with open(os.path.join(corpus, "floor.tsv"), "w", encoding="utf-8") as f:
                f.write("min_programs\t0\nmin_refusals\t%d\nmin_rustc_rows\t0\n" % (held + 1))

        def written():
            with open(os.path.join(corpus, "floor.tsv"), encoding="utf-8") as f:
                return int(dict(line.split("\t") for line in f.read().splitlines()
                                if "\t" in line and not line.startswith("#"))["min_refusals"])

        floor()
        check_derived.raise_corpus_floors(root)
        self.assertEqual(written(), held + 1, "a fall with no record lowered the floor")

        floor()
        with open(os.path.join(corpus, "retirements.tsv"), "w", encoding="utf-8") as f:
            f.write("# case\treplaced_by\n"
                    "compiler/corpus/refusals/for_over_range_value.rs\t"
                    "compiler/corpus/src/bin/p41_range_value_for.rs\n")
        self.assertEqual(check_derived.landed_retirements(root), 1)
        _, changed = check_derived.raise_corpus_floors(root)
        self.assertTrue(changed, "the writer left a rung its record accounts for")
        self.assertEqual(written(), held,
                         "the record named the trade and the writer still refused the fall")

    def test_a_record_line_the_gate_cannot_read_is_refused_not_skipped(self):
        """A tab that arrived as a space must not read as "no entry yet".

        Skipping it would be the quietest failure in the gate: the line looks like a
        record, buys nothing, and the publisher then refuses a floor it could never
        lower. The message names the line and the separator.
        """
        root = self.tree(record_line=False)
        with open(os.path.join(root, check_derived.RETIRED), "a", encoding="utf-8") as f:
            f.write("%s %s\n" % (self.RETIRED_ROW, self.REPLACEMENT))
        problems = check_derived.published_problems(root, floor_only=True, changes=self.changes())
        self.assertTrue(any("separated by a tab" in problem for problem in problems), problems)
        spendable, _ = check_derived.retirements(root, self.changes())
        self.assertEqual(spendable, 0, "a line the gate cannot read bought the branch a row")
        check_derived.raise_corpus_floors(root)
        with open(os.path.join(root, "compiler/corpus/floor.tsv"), encoding="utf-8") as f:
            written = dict(line.split("\t") for line in f.read().splitlines()
                           if "\t" in line and not line.startswith("#"))
        self.assertEqual(int(written["min_refusals"]), 2,
                         "a line the gate cannot read lowered the floor")

    def test_the_writer_does_not_lower_a_rung_its_record_does_not_account_for(self):
        root = self.tree(record_line=False)
        check_derived.raise_corpus_floors(root)
        with open(os.path.join(root, "compiler/corpus/floor.tsv"), encoding="utf-8") as f:
            written = dict(line.split("\t") for line in f.read().splitlines()
                           if "\t" in line and not line.startswith("#"))
        self.assertEqual(int(written["min_refusals"]), 2,
                         "a fall with no record lowered the floor")


class PromotionTest(unittest.TestCase):
    """The `promoted` record says a case moved to passing; the gate checks it still is.

    A promotion explains no floor, and the tests say so by asserting on the record rather
    than on a rung: the sentence in the diff is what the record is for, so the gate's job
    is to keep the sentence true.
    """

    def tree(self, header='// kind = "pass"\n', record="conformance/corpus/x/promoted.rs"):
        root = tempfile.mkdtemp(prefix="promotion-")
        self.addCleanup(shutil.rmtree, root, True)
        os.makedirs(os.path.join(root, "conformance/corpus/x"), exist_ok=True)
        os.makedirs(os.path.join(root, "compiler/corpus"), exist_ok=True)
        with open(os.path.join(root, "conformance/corpus/x/promoted.rs"), "w", encoding="utf-8") as f:
            f.write(header + "// ---\n// the case\n")
        with open(os.path.join(root, "compiler/corpus/promotions.tsv"), "w", encoding="utf-8") as f:
            f.write("# case\tnow_passes\n%s\tnow_passes\n" % record)
        return root

    def test_a_promoted_case_that_still_passes_is_quiet(self):
        self.assertEqual(check_derived.promotions(self.tree()), [])

    def test_a_promoted_case_that_still_refuses_is_refused(self):
        problems = check_derived.promotions(self.tree(header='// kind = "refuse"\n'))
        self.assertTrue(any("still says `kind = refuse" in problem for problem in problems), problems)

    def test_a_promoted_case_that_left_is_refused(self):
        problems = check_derived.promotions(self.tree(record="conformance/corpus/x/gone.rs"))
        self.assertTrue(any("does not hold it" in problem for problem in problems), problems)

    def test_a_record_line_with_no_tab_is_refused_not_skipped(self):
        root = self.tree()
        with open(os.path.join(root, "compiler/corpus/promotions.tsv"), "w", encoding="utf-8") as f:
            f.write("conformance/corpus/x/promoted.rs now_passes\n")
        problems = check_derived.promotions(root)
        self.assertTrue(any("cannot read" in problem for problem in problems), problems)

    def test_a_record_that_says_something_else_is_refused(self):
        root = self.tree()
        with open(os.path.join(root, "compiler/corpus/promotions.tsv"), "w", encoding="utf-8") as f:
            f.write("conformance/corpus/x/promoted.rs\tnow_refuses\n")
        problems = check_derived.promotions(root)
        self.assertTrue(any("now_passes" in problem for problem in problems), problems)


class DirectRunTest(unittest.TestCase):
    """The file run directly, the way a reviewer runs it, must execute every rule in it.

    `MasterPushRuleTest` was appended after this file's `unittest.main()`, so
    `python3 harness/tests/test_derived.py` ran 25 tests and reported OK while the class
    under review was never loaded — a green result that executed nothing of the change
    being reviewed. The loader CI uses (`defaultTestLoader.discover`) found it either way,
    which is exactly why the hole could sit there: only one of the two entry points was
    ever exercised.
    """

    def test_the_push_rule_class_is_reachable_from_a_direct_run(self):
        done = subprocess.run([sys.executable, os.path.abspath(__file__), "-v", "MasterPushRuleTest"],
                              capture_output=True, text=True, timeout=600)
        self.assertEqual(done.returncode, 0,
                         "a direct run of this file did not reach MasterPushRuleTest:\n"
                         + (done.stderr or done.stdout)[-1200:])
        self.assertIn("MasterPushRuleTest", (done.stderr or "") + (done.stdout or ""))


class SelfHostedLaneTest(unittest.TestCase):
    """The host is split by what a lane measures, and the alarm that names a mute box is derived.

    Round four of the same question. `PR_LANE_RUNNER` is `poopmachine` for a pull request and
    the hosted image for everything else, and the two lanes whose *subject* is the machine
    keep their own anchor.

    Round one put every pull-request lane on the box, and when the box went away the merge
    path went with it. Round two (#965) was "the box carries what it can carry" — `build`,
    `selftest` and `refuse-freshness` on the worker, `memory` and `in-process` on the graded
    image — on the argument that three runners sat idle while the queue paid hosted minutes.
    Round three measured that inverted: over 62 pull-request runs on 15 Dec the box served ten
    jobs an hour against fifty-five of demand while sitting 93% idle, and the required
    `selftest` produced no verdict in three hours because nine of its ten jobs never started.
    So the anchor named the image on every event. On 16 Dec at `b5aa83e` the image stopped
    answering altogether — three pull requests queued at 15:09, 15:14 and 15:15 with no job of
    this workflow in progress anywhere, the last job anywhere finished at 14:53:29Z, and three
    idle runners on the box — which is the state the anchor is written for: the split is by
    subject, and the trunk keeps the image because a landing's or the nightly's verdict must
    not need a laptop awake.

    Round five, on 17 Dec, is the same measurement a third time and it is why `selftest`,
    `in-process` and `preflight` are on the anchor: fifteen pull-request runs queued
    `selftest` on the image between 09:20Z and 10:10Z and not one started, while the box's
    three runners reported `busy=false` and served the same runs' `build` in 34-92 s. The two
    reasons that had kept those lanes on the image were re-measured on the box rather than
    inherited: it carries LLVM 23.1.3's development headers and selects the LLVM backend
    under `BUSTY_BACKEND=llvm`, and its harness image test is green six times out of six at
    load 6.2-7.2.

    Round six is `in-process` leaving again, hours later, on a different measurement. Round
    five asked whether the box can *build* the arm, and it can; nobody asked whether it can
    *finish* it. Job 154650953844 built both binaries in 53 s on `poopmachine-3` and spent
    58m41s in the corpus step before its own 60-minute cap killed it, while the same corpus on
    `ubuntu-24.04` takes 18m09s (run 50186065590) — the box's four cores are shared with two
    other lanes and with crew work, and the arm held a third of the fleet for an hour at a
    time. So the two anchors are: the lanes whose verdict reads the host (`memory`), and the
    lanes that do not fit in the box's share of it (`in-process`). A busier box makes the
    second kind worse, not better, which is what separates them from the lanes that joined in
    round five.

    Round seven, 18 Dec, is the required lane asking the second question properly. Round five
    had asked "can the box run `selftest`" and answered yes on the instrument — the corpus
    lane and the compiler lane green, the harness image test green six times out of six. That
    is the wrong question for a lane that holds a third of a three-runner pool: over six hours
    (11:00-17:10Z, 48 runs, 323 jobs) the box's three runners answered 46 jobs and `selftest`
    took **36.0 min** of each one at the median against **15.3 min** on `ubuntu-24.04` for the
    same three lanes, while `build` took 1.3, `preflight` 4.6 and `refuse-freshness` 0.3 — so
    the required lane was 85% of the box-time a pull request asks for, and 3 runners over 42.2
    minutes is a ceiling of **4.3 pull requests an hour**. Its waits were 11-134 minutes and
    four of its eleven jobs never got a runner; on the image the same job ran six times with a
    0.05-minute wait and every hosted job of the window was picked up inside four seconds. So
    the rule this class holds is now three lanes and two reasons: a lane whose number is the
    host's (`memory`), and a lane that does not fit in the box's share of it (`in-process`,
    `selftest`). The required check is admitted by the second reason on the arithmetic above,
    and `test_the_required_lane_on_the_box_is_the_anchor_that_says_so` is what stops it
    drifting back on an impression.

    **Round eight, 19 Dec, is an outage and not a measurement**: the hosted pool stopped
    dispatching altogether — 9 runs `queued` and **0 `in_progress`** for over an hour, a
    hand-dispatched run that expanded into its seven job objects and then sat every real lane
    `queued` on `ubuntu-24.04` with an empty `runner_name`, while all three `poopmachine`
    runners reported `online, busy=false` through a restart. Both anchors are the box until
    that returns, on every event including a landing and the nightly, and this class now holds
    the two things that survive the outage: that the host is still decided at two anchors
    rather than inline, and that the required lane still follows a routing rather than a
    special case. The costs are written where they are paid — `selftest` at 36.0 minutes of a
    three-runner pool is a fleet ceiling of ~4.3 pull requests an hour, and `memory`'s row on
    the box is a box row that is never compared with the graded class.

    What this class reads out of the workflow, in the currency a reader can check: that no job
    names a host inline, that both anchors resolve to the box while the outage lasts, that the
    lanes with a host reason or a wall of their own keep their own anchor, and that `preflight`
    derives the lanes it watches from
    the labels a run actually asked for instead of a list that can drift, holding the run
    open past `SLOW_S` when the label answers everybody but it.
    """

    # A lane on `GRADED_RUNNER` arrives for one of two reasons, and the two are separate
    # tuples so that a lane has to say which one it is: `memory` grades a number the box cannot
    # produce, and the other two are here on their wall alone.
    GRADED = ("memory",)
    WALL = ("in-process", "selftest")
    ANCHOR = "pr-lane-runner"
    GRADED_ANCHOR = "graded-runner"
    # The lanes whose every instrument is a function of the tree and whose wall fits in the
    # box: minutes, all three of them — `build` 1.3, `preflight` 4.6 and `refuse-freshness` 0.3
    # at the median over the six hours to 17:10Z on 18 Dec, 6.2 minutes of box-time per pull
    # request together. `selftest` left this tuple in round seven on its own 36.0-minute wall
    # and is in `WALL`; `in-process` was here from round five to round six and left the same
    # way.
    LANES = ("build", "refuse-freshness", "preflight")

    def read(self, path):
        with open(os.path.join(ROOT, path), encoding="utf-8") as f:
            return f.read()

    def jobs(self):
        text = self.read(".github/workflows/busty.yml")
        body = text[text.index("\njobs:\n"):]
        marks = [(m.start(), m.group(1)) for m in re.finditer(r"(?m)^  ([A-Za-z][\w-]*):$", body)]
        return {name: body[at:(marks[i + 1][0] if i + 1 < len(marks) else len(body))]
                for i, (at, name) in enumerate(marks)}

    def value(self, job, key):
        found = re.search(r"(?m)^    %s: (.+)$" % key, job)
        return found.group(1).strip() if found else None

    def anchor(self, name):
        """The value an `env:` anchor holds, folded onto one line the way `runs-on` reads it."""
        env = self.read(".github/workflows/busty.yml")
        found = re.search(r"(?ms)^  [A-Z_]+: &%s >-\n((?:    .+\n)+)" % re.escape(name), env)
        if found:
            return " ".join(line.strip() for line in found.group(1).splitlines())
        one = re.search(r"(?m)^  [A-Z_]+: &%s (.+)$" % re.escape(name), env)
        return one.group(1).strip() if one else None

    def selector(self, job):
        """A job's `runs-on` with a `*anchor` resolved, and every `x && a || b` branch kept."""
        found = self.value(job, "runs-on") or ""
        if found.startswith("*"):
            return self.anchor(found[1:]) or found
        return found

    def test_the_lane_anchor_is_the_box_on_every_event(self):
        """The host is decided at two anchors, and on 19 Dec both of them are the box.

        The structural claim is the one that outlives the outage: every job takes one of two
        anchors rather than naming a host inline, so the host moves in two values and a lane
        joins a host by taking one of them. The claim about where they point is a capacity
        reading, and it is written as the reading it is: on 19 Dec the hosted pool had 9 runs
        `queued` and **0 `in_progress`** for over an hour, one hand-dispatch expanded into its
        seven job objects and then sat every real lane `queued` on `ubuntu-24.04` with an empty
        `runner_name`, and all three `poopmachine` runners were `online, busy=false`.

        A lane with no host is not a stricter bar, it is no bar, so every selector here is read
        as a resolution: a job that resolves to a hosted image while that pool dispatches
        nothing is a job that sits `queued` until somebody notices.
        """
        text = self.read(".github/workflows/busty.yml")
        self.assertIn("PR_LANE_RUNNER: &%s" % self.ANCHOR, text,
                      "the workflow no longer defines the lane-runner anchor, so the host is "
                      "decided in more than one place again")
        self.assertIn("GRADED_RUNNER: &%s" % self.GRADED_ANCHOR, text,
                      "the workflow no longer defines the graded anchor, so every lane the "
                      "trunk runs is selected inline again")
        live = self.anchor(self.ANCHOR)
        self.assertIn("poopmachine", live,
                      "the lane anchor no longer names the box (%r): on 19 Dec the hosted pool "
                      "was dispatching nothing, so every lane it names sits queued with an "
                      "empty `runner_name`" % live)
        self.assertNotIn("||", live,
                         "the lane anchor has an event branch again (%r): the outage value is "
                         "one host on every event, and a fallback here is a route back to the "
                         "pool that is not dispatching" % live)
        for name, job in self.jobs().items():
            resolved = self.selector(job)
            self.assertIn("poopmachine", resolved,
                          "`%s` resolves to %r rather than the box: while hosted dispatch is "
                          "dead a hosted job has no runner and no failure to show for it"
                          % (name, resolved))
            self.assertTrue((self.value(job, "runs-on") or "").startswith("*"),
                            "`%s` names its host inline rather than through an anchor: the host "
                            "is decided in two places, so that it moves in two values" % name)

    def test_the_lanes_the_machine_is_the_subject_of_keep_their_own_anchor(self):
        """`memory` grades a number, and `in-process` does not fit in an hour on the box.

        `memory`'s reason is in the workflow, not in a run's history. `memory` ran on the box —
        503-614 s — and the row it produced is the problem: the 10x block is a claim about a
        host class, and the same binary read 9.82x on a busy box and 10.46x on a quiet one.
        Those minutes bought a weaker number, which is worse than no number.

        `in-process`'s reason is its wall. It was put on the box on 17 Dec on the argument that
        the box builds and selects the LLVM backend, which it does; what it does not do is
        finish the arm's corpus. Job 154650953844 built both binaries in 53 s and was killed by
        its own 60-minute cap with the corpus step at 58m41s, at one shard an arm, against
        18m09s for the same corpus on `ubuntu-24.04` at two. Four cores shared with two other
        lanes are not four cores, and an hour of them is a third of the fleet. So the anchor a
        lane leaves for is not only the one whose numbers it cannot claim but the one whose
        share of the box it cannot fit in.

        `selftest` is the lane that joined them in round seven, and on the wall reason too: its
        host reason was re-measured a third time (green six times out of six at load 6.2-7.2,
        which says the box can *run* it) and the arithmetic says the box cannot *carry* it —
        36.0 minutes of a three-runner pool at the median for the required check.
        """
        jobs = self.jobs()
        for name in self.GRADED + self.WALL:
            self.assertIn(name, jobs, "the workflow no longer has a `%s` job" % name)
            self.assertEqual(self.value(jobs[name], "runs-on"), "*%s" % self.GRADED_ANCHOR,
                             "`%s` left the graded anchor: it grades a number another host "
                             "cannot claim, or its wall does not fit in the box's share of it"
                             % name)
        self.assertEqual(self.anchor(self.GRADED_ANCHOR), "poopmachine",
                         "the graded anchor is not the box: since 19 Dec every lane of this "
                         "file runs there (the outage in the workflow's `env:` block), and the "
                         "rows it carries are box rows — `memory`'s is never compared with the "
                         "graded class, and its own comment says so")
        text = self.read(".github/workflows/busty.yml")
        self.assertIn("development headers", text,
                      "the workflow no longer names the headers the LLVM arm links, so the next "
                      "runner without them fails as a codegen bug in the pull request")
        self.assertIn("graded class", text,
                      "the workflow no longer says why `memory` is not a candidate for the box: "
                      "a ratio measured on a laptop is a different claim")
        self.assertIn("valgrind", text,
                      "the workflow no longer says what `selftest` needs on the host it runs on")

    def test_the_required_lane_takes_the_routing_rather_than_a_host_of_its_own(self):
        """The merge bar follows the anchor, and the anchor is one literal on every event.

        Round seven's subject was that the required check must not be paid for out of a
        three-runner pool: 36.0 minutes of that pool against 15.3 on the image, a ceiling of 4.3
        pull requests an hour. On 19 Dec the image answered nothing at all, so the same lane is
        on the box and the same arithmetic is the fleet's ceiling for as long as the outage
        lasts — written where it is paid, in the anchor's block and in this lane's own comment.

        What this holds is the shape of the decision rather than its current value: `selftest`
        takes the graded anchor instead of a host of its own, that anchor is a literal rather
        than an expression, and no lane of this file is left on a hosted image while hosted
        dispatch is dead. A revert is two values and this case reads both of them.
        """
        jobs = self.jobs()
        self.assertIn("selftest", jobs, "the workflow no longer has a `selftest` job")
        self.assertEqual(self.value(jobs["selftest"], "runs-on"), "*%s" % self.GRADED_ANCHOR,
                         "`selftest` grew a host of its own: the required lane follows the "
                         "routing, so that moving it is a change to the anchor every graded "
                         "lane shares")
        anchor = self.anchor(self.GRADED_ANCHOR)
        self.assertNotIn("||", anchor,
                         "the graded anchor is an expression again (%r): a lane on it would "
                         "resolve to the pool that is not dispatching on the events it does not "
                         "name" % anchor)
        self.assertEqual(anchor, "poopmachine",
                         "the graded anchor is not the box (%r), and on 19 Dec the hosted pool "
                         "was dispatching nothing" % anchor)
        # The other half of the placement: nothing left on a host that is not answering.
        hosted = sorted(name for name, job in jobs.items()
                        if "ubuntu-" in (self.selector(job) or ""))
        self.assertEqual(hosted, [],
                         "`%s` still resolve to a hosted image, and a hosted job on 19 Dec is a "
                         "job with no runner and no failure to show for it"
                         % ", ".join(hosted))
        self.assertIn("selftest", MergeQueueTest.REQUIRED,
                      "`selftest` is no longer a required check name: the placement holds only "
                      "while the lane branch protection wants is the lane this host answers")

    def test_a_landing_and_the_nightly_are_on_the_box_while_the_outage_lasts(self):
        """A landing, the nightly and a dispatch take the same host as everything else.

        Round seven kept them on the image because a landing's verdict is what everybody reads
        and a laptop asleep at the nightly's cron must not leave master unverified. That rule
        needs an image that dispatches; on 19 Dec the image dispatched nothing, so a trunk lane
        there was a trunk run without a verdict too, only a later one. So the trunk's own lanes
        take the graded anchor like the rest, and a revert restores the split for them first:
        the box's three runners are the pool a pull-request head queues in.
        """
        jobs = self.jobs()
        for name in ("settle", "verdict", "census", "distance", "compat", "codegen",
                     "benchmark", "coverage", "wall"):
            self.assertIn(name, jobs, "the workflow no longer has a `%s` job" % name)
            self.assertIn("poopmachine", self.selector(jobs[name]) or "",
                          "`%s` does not resolve to the box: while hosted dispatch is dead it "
                          "is a lane that never starts" % name)
        verified = {"settle": {"verify": "yes"}}
        push = [name for name, job in jobs.items()
                if MergeQueueTest.runs(self, MergeQueueTest.condition(self, job, name), "push",
                                       needs=verified)]
        for name in ("build", "selftest"):
            self.assertIn(name, push, "`%s` no longer runs on a landing" % name)
        # A landing still has to reach the box on its own, because `settle` stands in front of
        # it and is the one job whose host cannot be an event expression: it is push-only, so
        # an anchor that named the image on a push would strand every landing in front of the
        # gate.
        self.assertIn("poopmachine", self.selector(jobs["settle"]) or "",
                      "`settle` runs on a landing and does not resolve to the box, so every "
                      "landing's `build` and `selftest` wait behind a job that will never start")

    def test_an_offline_worker_is_named_and_not_a_silent_queue(self):
        jobs = self.jobs()
        self.assertIn("preflight", jobs, "no preflight: an offline worker is a queue that never "
                                         "moves, and nothing says which label is missing")
        preflight = jobs["preflight"]
        self.assertNotIn("self-hosted", self.value(preflight, "runs-on") or "",
                         "`preflight` runs on the worker it is meant to report on, so it is mute "
                         "exactly when it is needed")
        self.assertIn("github.event_name == 'pull_request'", self.value(preflight, "if") or "",
                      "`preflight` runs on events with no worker lanes")
        window = re.search(r"WATCH_S: '(\d+)'", preflight)
        self.assertIsNotNone(window, "`preflight` has no watch window")
        self.assertLessEqual(int(window.group(1)), 300,
                             "the watch window is longer than five minutes, which is not a fast "
                             "failure")
        # The watched set is read from the run rather than written down: every job carries the
        # labels it was dispatched with, so a lane that takes the box is watched the moment it
        # exists, and the "add it to WATCHED" rule that #965 had to write cannot be missed.
        self.assertNotIn("WATCHED:", preflight,
                         "`preflight` keeps a hand-written lane list again: it is a second copy "
                         "of the routing decision, and it drifts in the direction where a lane "
                         "on the box has one fewer witness")
        step = preflight[preflight.index("run: |"):]
        self.assertIn(".labels", step,
                      "`preflight` does not read the resolved labels of this run's jobs, so it "
                      "cannot tell which lanes asked for a self-hosted runner")
        self.assertIn("HOSTED_PREFIX", step,
                      "`preflight` has no notion of a hosted label, so every job of a hosted run "
                      "would look like a lane on the box")
        slow = re.search(r"SLOW_S: '(\d+)'", preflight)
        self.assertIsNotNone(slow, "`preflight` has no starvation deadline: `busy` then means "
                                   "a box that answers other runs is a pass forever")
        self.assertGreater(int(slow.group(1)), int(window.group(1)),
                           "the starvation deadline is inside the watch window, so a box that is "
                           "still legitimately busy is reported as starving it")
        cap = re.search(r"timeout-minutes: (\d+)", preflight)
        self.assertIsNotNone(cap, "`preflight` has no timeout")
        self.assertGreater(int(cap.group(1)) * 60, int(slow.group(1)),
                           "`preflight`'s own timeout is shorter than the deadline it reports: a "
                           "job killed by its timeout names nothing")
        self.assertIn("poopmachine", preflight,
                      "`preflight` does not name the label it is reporting on")
        self.assertIn("$GITHUB_STEP_SUMMARY", preflight,
                      "`preflight` decides in silence: the failure has to be readable beside the run")
        self.assertNotIn("preflight", ("selftest", "memory"),
                         "making `preflight` required would block every merge on a diagnostic")

    def test_the_watchdog_names_a_box_that_answers_every_run_but_this_one(self):
        """Three ways to be mute, and the one that stayed green through 15 Dec.

        The first version asked "is every lane off the queue" and failed while `memory` was
        600 s into a step: an alarm about a working worker. The second asked the queue across
        the repository — a job in progress carrying the label is a runner that exists — and
        treated that as a pass. Existence is not service: on 15 Dec, 75 pull-request jobs
        waited a median of 65 minutes, the oldest 170, with the required `selftest` among
        them, and every one of those runs read green here because some box job was always in
        progress *somewhere*. So `busy` now holds the run open and a lane still unstarted at
        `SLOW_S` is a named failure.

        This runs the step itself against six snapshots with a stubbed clock and a stubbed
        `gh`, and reads both its exit code and what it printed.
        """
        jobs = self.jobs()
        preflight = jobs["preflight"]
        self.assertIn("starv", preflight,
                      "`preflight` cannot name a box that is busy for everybody else and never "
                      "for this run, which is the shape the 15 Dec queue actually had")
        block = preflight[preflight.index("run: |") + len("run: |"):]
        stop = re.search(r"(?m)^  [A-Za-z][\w-]*:$", block)
        if stop:
            block = block[:stop.start()]
        script = textwrap.dedent("\n".join(
            line for line in block.split("\n") if line.strip()))
        box = ["poopmachine"]
        hosted = ["ubuntu-24.04"]

        def run(jobs_):
            return json.dumps({"jobs": jobs_})

        def job(name, status, labels, conclusion=None):
            return {"name": name, "status": status, "conclusion": conclusion, "labels": labels}

        watched_done = run([job("build", "completed", box, "success"),
                            job("in-process", "completed", hosted, "success"),
                            job("memory", "completed", hosted, "success"),
                            job("refuse-freshness", "completed", box, "success"),
                            job("preflight", "queued", hosted)])
        watched_working = run([job("build", "completed", box, "success"),
                               job("in-process", "in_progress", hosted),
                               job("refuse-freshness", "queued", box),
                               job("memory", "in_progress", hosted),
                               job("selftest", "queued", box)])
        watched_waiting = run([job("build", "queued", box),
                               job("in-process", "queued", hosted),
                               job("memory", "queued", hosted),
                               job("refuse-freshness", "queued", box),
                               job("selftest", "queued", box)])
        all_hosted = run([job("build", "completed", hosted, "success"),
                          job("selftest", "completed", hosted, "success"),
                          job("refuse-freshness", "queued", hosted),
                          job("memory", "queued", hosted)])
        no_run = '{"workflow_runs": []}'
        a_sibling = ('{"workflow_runs": [{"id": 2, "head_branch": "sibling", '
                     '"path": ".github/workflows/busty.yml"}]}')
        box_on_it = ('{"jobs": [{"name": "selftest", "status": "in_progress", "conclusion": null, '
                     '"labels": ["poopmachine"], "runner_name": "poopmachine-1"}]}')
        hosted_on_it = ('{"jobs": [{"name": "memory", "status": "in_progress", "conclusion": null, '
                        '"labels": ["ubuntu-24.04"], "runner_name": "GitHub Actions 7"}]}')
        other_label = ('{"jobs": [{"name": "selftest", "status": "in_progress", "conclusion": null, '
                       '"labels": ["graded-runner"], "runner_name": "box-a"}]}')
        snapshots = {
            # The lane this run asked for was answered by a box runner: nothing to report.
            "answered": (watched_working, no_run, no_run),
            # Every lane finished: the cheapest pass there is.
            "idle": (watched_done, no_run, no_run),
            # Queued behind a box that is working for another run, and only for so long.
            "starved": (watched_waiting, a_sibling, box_on_it),
            "offline": (watched_waiting, a_sibling, hosted_on_it),
            "label": (watched_waiting, a_sibling, other_label),
            # Today's shape: nothing in this run asks for a machine at all.
            "all_hosted": (all_hosted, no_run, no_run),
        }
        with tempfile.TemporaryDirectory() as tmp:
            bindir = os.path.join(tmp, "bin")
            os.mkdir(bindir)
            clock = os.path.join(tmp, "clock")
            with open(clock, "w", encoding="utf-8") as f:
                f.write("0\n")
            for name in ("own.json", "runs.json", "sibling.json"):
                open(os.path.join(tmp, name), "w").write("{}")
            # One stub for all three shapes the step asks for: this run's jobs, the
            # in-progress runs, and the jobs of each of those runs. It selects the body by
            # URL and hands every other argument (`--jq`, `--arg`) to the real `jq`, because
            # the step sends its query to `gh` and `gh` applies it.
            gh = os.path.join(bindir, "gh")
            open(gh, "w").write(textwrap.dedent("""\
                #!/usr/bin/env python3
                import os, sys
                # `gh api <path> ...` — the verb is not a `jq` argument.
                argv = sys.argv[2:]
                url = [a for a in argv if a.startswith("repos/")][0]
                rest = [a for a in argv if not a.startswith("repos/")]
                d = os.environ["FAKE_DIR"]
                if "status=in_progress" in url:
                    body = os.path.join(d, "runs.json")
                elif "/actions/runs/1/jobs" in url:
                    body = os.path.join(d, "own.json")
                elif "/actions/runs/" in url:
                    body = os.path.join(d, "sibling.json")
                else:
                    body = os.path.join(d, "own.json")
                if "--jq" in rest:
                    # `--jq` is `gh`'s flag; the reader underneath is `jq -r`, and the step
                    # depends on both, so the stub translates rather than pretending.
                    at = rest.index("--jq")
                    os.execvp("jq", ["jq", "-r"] + rest[:at] + [rest[at + 1]] + [body])
                sys.stdout.write(open(body).read())
                """))
            for name, body in (("sleep", "#!/bin/sh\nexit 0\n"),
                               ("date", "#!/bin/sh\nn=$(cat \"$FAKE_CLOCK\")\n"
                                        "n=$((n + 60))\necho $n > \"$FAKE_CLOCK\"\necho $n\n")):
                path = os.path.join(bindir, name)
                open(path, "w").write(body)
            for name in ("gh", "sleep", "date"):
                os.chmod(os.path.join(bindir, name), 0o755)
            env = {"PATH": bindir + ":/usr/bin:/bin", "HOME": tmp,
                   "FAKE_DIR": tmp, "FAKE_CLOCK": clock, "WATCH_S": "240",
                   "SLOW_S": "1800", "PROBE_AFTER": "45", "MAX_RUNS": "40",
                   "BOX_LABEL": "poopmachine", "HOSTED_PREFIX": "ubuntu-",
                   "GITHUB_REPOSITORY": "o/r", "GITHUB_RUN_ID": "1",
                   "GITHUB_STEP_SUMMARY": os.devnull}
            outcomes = {}

            def write(path, body):
                with open(path, "w", encoding="utf-8") as f:
                    f.write(body)

            for name, (own, runs, sibling) in snapshots.items():
                write(os.path.join(tmp, "own.json"), own)
                write(os.path.join(tmp, "runs.json"), runs)
                write(os.path.join(tmp, "sibling.json"), sibling)
                write(clock, "0\n")
                done = subprocess.run(["bash", "-c", script], env=env,
                                      capture_output=True, text=True, timeout=180)
                outcomes[name] = (done.returncode, done.stdout + done.stderr)
            self.assertEqual(outcomes["idle"][0], 0,
                             "`preflight` fails a run whose lanes all finished: %s" % outcomes["idle"][1])
            self.assertEqual(outcomes["answered"][0], 0,
                             "`preflight` fails while the box is working through this run's "
                             "lanes: %s" % outcomes["answered"][1])
            self.assertIn("answered", outcomes["answered"][1],
                          "`preflight` passed this run without saying the box answered it: %s"
                          % outcomes["answered"][1])
            self.assertEqual(outcomes["starved"][0], 1,
                             "`preflight` passes a run whose lanes a busy box has not started in "
                             "%ds, which is the green read that let 75 jobs wait 65 minutes on 15 "
                             "Dec: %s" % (1800, outcomes["starved"][1]))
            self.assertIn("starving", outcomes["starved"][1],
                          "the starvation failure does not separate a box that answers other "
                          "runs from an absent one: %s" % outcomes["starved"][1])
            self.assertEqual(outcomes["offline"][0], 1,
                             "`preflight` passes a run whose lanes were never picked up: %s"
                             % outcomes["offline"][1])
            self.assertIn("poopmachine", outcomes["offline"][1],
                          "the offline failure does not name the label")
            self.assertIn("offline", outcomes["offline"][1],
                          "the offline failure does not say the box is offline, which is the alarm "
                          "this job exists for: %s" % outcomes["offline"][1])
            self.assertEqual(outcomes["label"][0], 1,
                             "`preflight` passes while a self-hosted runner wants a label set this "
                             "lane does not carry, so the queue never moves and it is silent: %s"
                             % outcomes["label"][1])
            self.assertIn("different label set", outcomes["label"][1],
                          "the label failure does not separate a wrong registration from an "
                          "offline box: %s" % outcomes["label"][1])
            self.assertEqual(outcomes["all_hosted"][0], 0,
                             "`preflight` fails a run that asks for no machine at all, which is "
                             "every pull-request run of this workflow today: %s"
                             % outcomes["all_hosted"][1])
            self.assertNotIn("poopmachine", outcomes["all_hosted"][1].split("###")[0],
                             "`preflight` names a missing label on a run that asked for none: %s"
                             % outcomes["all_hosted"][1])

    def test_a_tool_the_box_may_lack_is_named_rather_than_apt_failing(self):
        """`selftest` installs valgrind for one test, and on a box without sudo that fails.

        The first worker run died with `sudo: a terminal is required to read the password;
        … a password is required`, which names neither the tool nor the cause. A lane that
        needs a package installs it only when it is absent, and when it cannot, says which
        package and why in one sentence.
        """
        # The install is the compiler lane's own first command now, not a step in front of
        # the whole gate (16-37 s of a required check's wall for work one lane needs), so
        # the interview is of the lane — and `GateLaneToolTest` runs the function in a
        # runner that has the tool and in one that has neither it nor sudo.
        with open(os.path.join(ROOT, "scripts", "gate_lanes.sh"), encoding="utf-8") as f:
            lane = f.read()
        step = lane[lane.index("ensure_valgrind() {"):]
        step = step[:step.index("\n}\n")]
        self.assertIn("command -v valgrind", step,
                      "the function runs apt unconditionally, so a box that already has valgrind "
                      "still needs sudo and a network for nothing")
        self.assertIn("sudo -n true", step,
                      "the function does not probe sudo, so a box without it fails with `a terminal "
                      "is required to read the password` instead of naming valgrind")
        self.assertLess(step.index("command -v valgrind"), step.index("apt-get"),
                        "the function installs before it checks")
        self.assertIn("::error::valgrind is not on this runner", step,
                      "the failure does not name the tool the lane needs")

    def test_the_toolchain_step_installs_rustup_when_the_box_has_none(self):
        composite = self.read(".github/actions/rust-env/action.yml")
        step = composite[composite.index("Install rustup itself when the box has none"):]
        step = step[:step.index("- name:", 10)]
        self.assertIn("command -v rustup", step,
                      "the toolchain step assumes rustup exists, which is `rustup: command not found`")
        self.assertIn("sh.rustup.rs", step,
                      "the toolchain step has no way to install rustup on a box that lacks it")
        self.assertIn("$GITHUB_PATH", step,
                      "a bootstrap install that does not reach `GITHUB_PATH` is invisible to the "
                      "steps after it")
        self.assertIn("exit 0", step,
                      "the step does not no-op when the box already answers, so a warm worker pays "
                      "a network round trip every job")
        self.assertLess(step.index("command -v rustup"), step.index("sh.rustup.rs"),
                        "the step installs before it checks whether it needs to")


class DiagnosticArtifactTest(unittest.TestCase):
    """A diagnostic artifact must not be able to refuse a verdict the log already contains.

    On #582 the `memory` lane passed every measuring step and `check_bar` printed `hello`
    10.21x, `workload` 11.51x and `tier:10k` 14.51x, then ended `##[error]Upload progress
    stalled.` at 58 MB — so the required check went red and the pull request could not
    merge, on a network fact, for a verdict that had already been decided. `memory` is a
    required check, which means this reds a different pull request every time a big diff
    meets a slow artifact host.

    Two properties are read out of the action rather than trusted: both upload attempts are
    non-fatal, and the pair is followed by a step that says in the run's summary whether
    anything was kept. A third is read out of the workflow: the lane's gating step comes
    before the upload, because a non-fatal upload after the gate is a warning and a
    non-fatal upload before it is a hole.
    """

    def read(self, path):
        with open(os.path.join(ROOT, path), encoding="utf-8") as f:
            return f.read()

    def jobs(self):
        text = self.read(".github/workflows/busty.yml")
        body = text[text.index("\njobs:\n"):]
        marks = [(m.start(), m.group(1)) for m in re.finditer(r"(?m)^  ([A-Za-z][\w-]*):$", body)]
        return {name: body[at:(marks[i + 1][0] if i + 1 < len(marks) else len(body))]
                for i, (at, name) in enumerate(marks)}

    def action(self):
        return self.read(".github/actions/keep-artifact/action.yml")

    def test_a_stalled_upload_cannot_fail_the_job(self):
        action = self.action()
        uploads = [m.start() for m in re.finditer(r"(?m)^\s+uses: actions/upload-artifact@v4$", action)]
        self.assertEqual(len(uploads), 2,
                         "`keep-artifact` needs exactly two upload attempts: one on the happy path "
                         "and one retry, or a stall is either fatal or final")
        for at in uploads:
            block = action[at:at + action[at:].index("\n\n") if "\n\n" in action[at:] else len(action)]
            self.assertIn("continue-on-error: true", block,
                          "an upload attempt is fatal, so a stalled upload reds a required check")
        self.assertIn("if: steps.first.outcome != 'success'", action,
                      "the retry is not gated on the first attempt, so it runs on every job and "
                      "pays an upload twice")
        summary = action.rindex("GITHUB_STEP_SUMMARY")
        self.assertGreater(summary, uploads[-1],
                           "the action decides in silence: a missing artifact has to be readable "
                           "beside the run")
        self.assertIn("::warning::", action[uploads[-1]:],
                      "a lost artifact is reported as an error or not at all")
        self.assertIn("The verdict is not affected", action[uploads[-1]:],
                      "the summary does not say what the missing artifact costs, so a reader "
                      "cannot tell a lost copy from a lost measurement")

    def test_the_memory_lane_gates_before_it_uploads(self):
        memory = self.jobs()["memory"]
        self.assertNotIn("uses: actions/upload-artifact@v4", memory,
                         "a `memory` upload bypasses `keep-artifact`, so a stall there can still "
                         "refuse the lane's verdict")
        kept = [m.start() for m in re.finditer(r"uses: \./\.github/actions/keep-artifact", memory)]
        self.assertEqual(len(kept), 2,
                         "`memory` keeps two artifact sets (the pull request's head-to-head record "
                         "and the peaks); a third or a missing one is a change in what it keeps")
        gate = memory.index("Assert the 10x bar on the compiler's own peak")
        self.assertLess(gate, kept[0],
                        "the upload runs before the bar is asserted, so a non-fatal upload is a "
                        "hole in the gate rather than a courtesy after it")


class LlvmCacheTest(unittest.TestCase):
    """The LLVM 23 install is a cache hit on a pull request because master warms it.

    `actions/cache` scopes an entry to the branch that created it, so the cache a pull request
    saves is invisible to the next pull request — which is why every lane paid the install
    again: 48 s of `apt-get update` and `.deb` download per lane on run `49208071696`, against
    a key that had not changed. A cache written on the default branch is readable everywhere,
    so the install moved into a composite action and a `llvm-cache` job runs it on master.

    Read out of the files rather than trusted: one place installs LLVM, the warmer is the only
    job that runs it on a push, and the key is a function of the pin alone — a cache keyed on
    the workflow file would miss on every edit and look green while doing it.
    """

    def read(self, path):
        with open(os.path.join(ROOT, path), encoding="utf-8") as f:
            return f.read()

    def jobs(self):
        text = self.read(".github/workflows/busty.yml")
        body = text[text.index("\njobs:\n"):]
        marks = [(m.start(), m.group(1)) for m in re.finditer(r"(?m)^  ([A-Za-z][\w-]*):$", body)]
        return {name: body[at:(marks[i + 1][0] if i + 1 < len(marks) else len(body))]
                for i, (at, name) in enumerate(marks)}

    def test_the_install_lives_in_one_action(self):
        action = self.read(".github/actions/llvm-23/action.yml")
        workflow = self.read(".github/workflows/busty.yml")
        self.assertIn("apt.llvm.org.gpg", action,
                      "the composite does not install LLVM, so something else still does")
        self.assertNotIn("apt.llvm.org.gpg", workflow,
                         "the install is inlined in the workflow as well as in the action: two "
                         "copies drift, and the cached one stops being the one that runs")
        lanes = [name for name, job in self.jobs().items()
                 if "uses: ./.github/actions/llvm-23" in job]
        self.assertIn("in-process", lanes, "the LLVM lane does not use the shared action")
        self.assertIn("llvm-cache", lanes, "no job warms the cache on the default branch")

    def test_the_key_is_the_pin_and_nothing_else(self):
        action = self.read(".github/actions/llvm-23/action.yml")
        self.assertIn("key=llvm-23-apt-", action, "the cache key is not derived from the pin")
        line = [l for l in action.split("\n") if "key=llvm-23-apt-" in l][0]
        self.assertIn("sha256sum", line,
                      "the key is not a hash of the pin, so a package change would not move it")
        self.assertIn('"$pin"', line, "the key is not derived from the pin string itself")
        self.assertIn("llvm-23-dev", action, "the pin does not name the packages it caches")

    def test_the_warmer_runs_where_its_cache_is_readable(self):
        warmer = self.jobs()["llvm-cache"]
        condition = re.search(r"(?m)^    if: (.+)$", warmer).group(1)
        self.assertIn("'push'", condition,
                      "the warmer does not run on a push to master, so a moved pin never warms")
        self.assertIn("'schedule'", condition,
                      "the warmer never refreshes an entry the store evicted")
        self.assertNotIn("'pull_request'", condition,
                      "the warmer runs on pull requests: its cache is unreadable from any other "
                      "branch, so that is 48 s of apt for nothing")


class TrunkConcurrencyTest(unittest.TestCase):
    """A landing's run must reach a verdict, which `cancel-in-progress` had made impossible.

    `cancel-in-progress` reads "the newest run owns the group", and every landing shared
    master's group with the next landing's run. At this wave's rate no push run ever
    finished: on 14 Dec the push runs for `d4d977f`, `5f484fe` and `c832bd1` all came back
    `cancelled` before `build` started, so the trunk's own `build` and `selftest` were
    never seen together while eleven pull requests landed in the hour. A green pull
    request is not a green master, and a run that is always cancelled is a trunk with no
    verdict at all.

    The fix is one group for landings with cancellation off, so the running landing
    finishes (its `settle` stands it down when a newer tip owns the group) and the newest
    queued landing verifies the trunk to completion. This walks the two expressions the
    way GitHub would, for every trigger the workflow takes, because the property that
    matters is the one GitHub evaluates and not the text of the block — and because the
    nightly's own exception has to survive the edit.
    """

    BLOCK = "concurrency:"

    def read(self, name):
        with open(os.path.join(ROOT, ".github", "workflows", name), encoding="utf-8") as f:
            return f.read()

    def key(self, name):
        text = self.read("busty.yml")
        block = text[text.index("\n" + self.BLOCK) + 1:]
        block = block[:block.index("\npermissions:")]
        found = re.search(r"(?m)^  %s: (.+)$" % name, block)
        self.assertIsNotNone(found, "the workflow has no `%s` under `concurrency:`" % name)
        return found.group(1).strip()

    def value(self, expression, event, ref, run_id):
        """`github.<field>` inside a `format(...)` call, which is all this block reads."""
        expression = expression.strip()
        if expression == "github.run_id":
            return run_id
        if expression == "github.ref":
            return ref
        self.fail("the concurrency block reads %r, which this test does not evaluate" % expression)

    def evaluate(self, key, event, ref, run_id="49266403419"):
        body = self.key(key)
        self.assertTrue(body.startswith("${{") and body.endswith("}}"),
                        "`%s` is not an expression: %r" % (key, body))
        body = body[3:-2].strip()
        body = re.sub(r"format\('([^']*)\{0\}',\s*([^)]+)\)",
                      lambda m: repr(m.group(1) + str(self.value(m.group(2), event, ref, run_id))),
                      body)
        body = body.replace("github.event_name", repr(event)).replace("github.ref", repr(ref))
        body = body.replace("&&", " and ").replace("||", " or ")
        body = re.sub(r"!\s*\(", "not (", body)
        try:
            return eval(body, {"__builtins__": {}}, {})
        except Exception as error:
            self.fail("cannot evaluate `%s` for a %s on %s: %r (%s)" % (key, event, ref, body, error))

    def shape(self, event, ref):
        return (self.evaluate("group", event, ref), self.evaluate("cancel-in-progress", event, ref))

    def test_a_landing_is_never_cancelled_by_the_next_landing(self):
        group, cancel = self.shape("push", "refs/heads/master")
        self.assertEqual(group, "busty-trunk-verify",
                         "a landing still shares %r with the next landing's run" % group)
        self.assertIs(cancel, False,
                      "a landing can still be cancelled by the next one, so a burst of "
                      "landings leaves the trunk unverified")

    def test_a_pull_request_still_cancels_its_own_superseded_run(self):
        # The saving `cancel-in-progress` exists for: a new head on the same pull request
        # replaces the run that head made, and a branch's own group is untouched by this.
        group, cancel = self.shape("pull_request", "refs/pull/692/merge")
        self.assertEqual(group, "busty-refs/pull/692/merge",
                         "a pull request no longer has a group of its own")
        self.assertIs(cancel, True, "a superseded pull request run is no longer cancelled")
        group, cancel = self.shape("push", "refs/heads/ci/some-branch")
        self.assertEqual(group, "busty-refs/heads/ci/some-branch")
        self.assertIs(cancel, True, "a branch push is no longer cancellable")

    def test_a_merge_queue_entry_is_judged_like_a_pull_request(self):
        group, cancel = self.shape("merge_group", "refs/heads/gh-readonly-queue/master/pr-1-abc")
        self.assertEqual(group, "busty-refs/heads/gh-readonly-queue/master/pr-1-abc")
        self.assertIs(cancel, True)

    def test_the_nightly_keeps_a_group_of_its_own(self):
        # The older exception, and the one this edit could quietly have swallowed: the
        # ladder is the only run that needs 11-30 minutes, and 14 of 14 were cancelled by
        # landings while they shared master's group.
        group, cancel = self.shape("schedule", "refs/heads/master")
        self.assertEqual(group, "busty-nightly-49266403419",
                         "the nightly shares a group again, so a landing can cancel the ladder")
        self.assertIs(cancel, True)

    def test_an_operator_dispatch_on_master_is_not_the_trunk_group(self):
        # A dispatch is a rehearsal: it must not queue behind, or hold up, the trunk's
        # verification, and it must not stand a landing's run down.
        group, cancel = self.shape("workflow_dispatch", "refs/heads/master")
        self.assertEqual(group, "busty-refs/heads/master")
        self.assertIs(cancel, True)


class GateLaneToolTest(unittest.TestCase):
    """A tool one lane needs is installed by that lane, not in front of the gate.

    `vec_string_release` reads valgrind's own accounting and requires the tool rather
    than skipping without it, so something has to install it. That was a step in front
    of the whole gate — 16 s to 37 s of a required check's wall on the runs it was
    measured on (49264564742, 49258325265) — for work only the compiler lane needs.
    Here it is the compiler lane's own first command, and this class runs the function
    in both of the environments a runner can be in.
    """

    def function(self):
        with open(os.path.join(ROOT, "scripts", "gate_lanes.sh"), encoding="utf-8") as f:
            text = f.read()
        start = text.index("ensure_valgrind() {")
        end = text.index("\n}\n", start) + 3
        return text[start:end]

    def run_in(self, path_entries):
        """Call the function with a PATH this test built: no valgrind, or a stub one."""
        shim = tempfile.mkdtemp(prefix="lane-path-")
        self.addCleanup(shutil.rmtree, shim, ignore_errors=True)
        for name, body in path_entries.items():
            with open(os.path.join(shim, name), "w", encoding="utf-8") as f:
                f.write(body)
            os.chmod(os.path.join(shim, name), 0o755)
        script = self.function() + "\nensure_valgrind\n"
        # bash by absolute path: the PATH under test is the shim's alone, so that
        # `command -v valgrind` answers what this case is about and not what the host has.
        return subprocess.run([shutil.which("bash"), "-c", script], capture_output=True,
                              text=True, env=dict(os.environ, PATH=shim), timeout=60)

    def test_the_lane_that_needs_it_installs_it(self):
        with open(os.path.join(ROOT, "scripts", "gate_lanes.sh"), encoding="utf-8") as f:
            text = f.read()
        lane = text[text.index("compiler() {"):]
        lane = lane[:lane.index("\n}")]
        self.assertIn("ensure_valgrind", lane,
                      "the compiler lane runs `cargo test` without installing the tool its tests "
                      "require")
        self.assertLess(lane.index("ensure_valgrind"), lane.index("cargo test"),
                        "the tool is installed after the tests that need it")
        with open(os.path.join(ROOT, ".github", "workflows", "busty.yml"), encoding="utf-8") as f:
            workflow = f.read()
        self.assertNotIn("name: Install valgrind", workflow,
                         "the install is a step in front of the gate again, so its 16-37 s is on "
                         "the required check's wall for work one lane needs")

    def test_a_runner_that_has_it_pays_nothing(self):
        result = self.run_in({"valgrind": "#!/bin/sh\necho 'valgrind-3.22.0'\n"})
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("already on this runner", result.stdout)

    def test_a_runner_without_sudo_fails_naming_the_tool_and_the_cause(self):
        result = self.run_in({"sudo": "#!/bin/sh\nexit 1\n"})
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("::error::", result.stdout)
        self.assertIn("valgrind", result.stdout)
        self.assertIn("passwordless sudo", result.stdout,
                      "the failure does not say what to fix on the box")
        self.assertIn("not a gate", result.stdout,
                      "the failure does not say why the lane cannot skip the test instead")

    def install_on(self, install_tries, sources=None):
        """Run the function where `sudo` works and `apt-get install` fails first N times.

        `sources` records every `apt-get` invocation, so a case can assert what the function
        refreshed as well as whether it succeeded: on 15 Dec a *global* update ahead of the
        install failed on the Microsoft repository's 403 and took the whole compiler lane
        with it, before a single crate was compiled.
        """
        shim = tempfile.mkdtemp(prefix="lane-apt-")
        self.addCleanup(shutil.rmtree, shim, ignore_errors=True)
        state = os.path.join(shim, "tries")
        log = os.path.join(shim, "apt.log")
        with open(state, "w", encoding="utf-8") as f:
            f.write(str(install_tries))
        for name, body in (
                ("sudo", "#!/bin/sh\n[ \"$1\" = -n ] && exit 0\nexec \"$@\"\n"),
                ("apt-get", textwrap.dedent("""\
                    #!/bin/sh
                    echo "$@" >> "%s"
                    case " $* " in
                      *" install "*)
                        n=$(cat "%s")
                        if [ "$n" -gt 0 ]; then echo $((n - 1)) > "%s"; exit 100; fi
                        # The install "succeeds": put a valgrind on PATH for `command -v`.
                        printf '#!/bin/sh\\necho valgrind-3.22.0\\n' > "%s/valgrind"
                        chmod +x "%s/valgrind"
                        exit 0 ;;
                    esac
                    exit 0
                    """ % (log, state, state, shim, shim))),
        ):
            path = os.path.join(shim, name)
            with open(path, "w", encoding="utf-8") as f:
                f.write(body)
            os.chmod(path, 0o755)
        # A curated PATH, because this *host* has valgrind and `/usr/bin` on PATH would
        # short-circuit the function before it installed anything. The stubs need only
        # `cat` and `chmod` from the system.
        tools = os.path.join(shim, "tools")
        os.mkdir(tools)
        for needed in ("cat", "chmod"):
            os.symlink(shutil.which(needed), os.path.join(tools, needed))
        script = self.function() + "\nensure_valgrind\n"
        done = subprocess.run([shutil.which("bash"), "-c", script], capture_output=True,
                              text=True, env=dict(os.environ, PATH=shim + ":" + tools),
                              timeout=60)
        invocations = open(log, encoding="utf-8").read() if os.path.exists(log) else ""
        return done, invocations

    def test_a_healthy_image_installs_without_refreshing_anything(self):
        """The lists an image ships are enough for a Ubuntu package, so nothing is refreshed.

        This is the regression: a global `apt-get update` fails whenever any configured
        source is unhealthy, and the hosted image carries third-party repositories this lane
        never uses. One of them answering 403 reddened `selftest` on every pull request.
        """
        done, invocations = self.install_on(0)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertNotIn("update", invocations,
                         "the lane refreshes package lists before trying the install, so a "
                         "third-party repository's failure reddens it: %r" % invocations)
        self.assertIn("install", invocations)

    def test_an_image_that_lacks_it_refreshes_ubuntu_only(self):
        """When the install does need a refresh, the refresh excludes other repositories."""
        done, invocations = self.install_on(1)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("update", invocations)
        update = [line for line in invocations.splitlines() if "update" in line]
        self.assertEqual(len(update), 1, "more than one refresh: %r" % invocations)
        self.assertIn("Dir::Etc::sourceparts=-", update[0],
                      "the fallback refresh still reads every configured repository, so one "
                      "third-party 403 can still kill the lane: %r" % update[0])
        self.assertIn("ubuntu.sources", update[0],
                      "the fallback refresh does not name the list it reads, so it is not "
                      "restricted to Ubuntu's own archive: %r" % update[0])

    def test_a_package_that_cannot_be_had_fails_naming_the_rows(self):
        """It still fails rather than passing quietly, and it says the rows went unchecked."""
        done, _ = self.install_on(2)
        self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
        self.assertIn("::error::", done.stdout)
        self.assertIn("valgrind", done.stdout)
        self.assertIn("did not produce it", done.stdout)
        self.assertIn("not a gate", done.stdout)


class PeakLaneTest(unittest.TestCase):
    """`memory` is scoped to changes that can move the compiler's own peak, and it is
    executed here rather than read.

    The lane is a merge block because it grades the peak, and it costs four to fourteen
    minutes of a runner every pull request. Half of this wave's requests cannot move that
    peak — a corpus row, a doc page, a harness test — so `build` decides once, from the
    change set, and `memory` reads the answer. The two ways that goes wrong are the two
    this class is about: a change set that *can* move the peak being called inert (the bar
    quietly stops applying), and a decider that produces nothing reading as "no measurement
    needed" (`settle`'s empty-answer bug in a new place). So the step body is run against
    real merges, and the cases include the ones that must fail open.
    """

    STEP = "      - name: Decide whether this change can move the compiler's own peak"

    def read(self, path):
        with open(os.path.join(ROOT, path), encoding="utf-8") as f:
            return f.read()

    def body(self):
        text = self.read(".github/workflows/busty.yml")
        start = text.index(self.STEP)
        # The step is the last one in its job since 18 Dec, so the block ends at whichever
        # comes first: the next step, or the next job's key at two-space indent.
        following = [m.start() for m in re.finditer(r"(?m)^      - |^  [A-Za-z][\w-]*:$",
                                                    text[start + len(self.STEP):])]
        end = start + len(self.STEP) + following[0]
        block = text[start:end]
        self.assertIn("id: peak", block, "the decider has no `id`, so nothing can read its answer")
        return textwrap.dedent("\n".join(line[10:] if line.startswith(" " * 10) else line
                                        for line in block.split("run: |", 1)[1].split("\n")))

    def repo(self, changed, base_files=("README.md",)):
        """A merge commit whose `HEAD^1..HEAD` is `changed`, the shape checkout hands us."""
        import shutil as _shutil
        root = tempfile.mkdtemp(prefix="peak-lane-")
        self.addCleanup(_shutil.rmtree, root, ignore_errors=True)
        git = ["git", "-c", "user.name=test", "-c", "user.email=test@example.invalid"]
        subprocess.run(["git", "init", "-q", "-b", "trunk"], cwd=root, check=True)

        def write(paths, body="x"):
            for path in paths:
                full = os.path.join(root, path)
                os.makedirs(os.path.dirname(full), exist_ok=True) if os.path.dirname(full) else None
                with open(full, "w", encoding="utf-8") as f:
                    f.write(body)

        write(base_files)
        subprocess.run(git + ["add", "-A"], cwd=root, check=True)
        subprocess.run(git + ["commit", "-qm", "base"], cwd=root, check=True)
        subprocess.run(["git", "checkout", "-q", "-b", "head"], cwd=root, check=True)
        write(changed)
        subprocess.run(git + ["add", "-A"], cwd=root, check=True)
        subprocess.run(git + ["commit", "-qm", "the pull request", "--allow-empty"], cwd=root, check=True)
        subprocess.run(["git", "checkout", "-q", "trunk"], cwd=root, check=True)
        subprocess.run(git + ["merge", "-q", "--no-ff", "-m", "the merge ref", "head"], cwd=root,
                       check=True, capture_output=True)
        return root

    def decide(self, tree, event="pull_request"):
        out = tempfile.NamedTemporaryFile(prefix="peak-out-", delete=False)
        out.close()
        self.addCleanup(os.unlink, out.name)
        done = subprocess.run(["bash", "-c", self.body()], cwd=tree,
                              env=dict(os.environ, GITHUB_EVENT_NAME=event, GITHUB_OUTPUT=out.name),
                              capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        fields = {}
        with open(out.name, encoding="utf-8") as f:
            for line in f:
                if "=" in line:
                    key, value = line.rstrip("\n").split("=", 1)
                    fields[key] = value
        self.assertIn(fields.get("peak"), ("run", "skip"),
                      "the decider answered %r, which `memory`'s `if` cannot read" % fields.get("peak"))
        self.assertTrue(fields.get("peak_reason"),
                        "a decision with no reason is a skip nobody can audit")
        return fields

    def test_a_change_set_that_cannot_move_the_peak_skips_and_says_so(self):
        for paths in (("conformance/corpus/arrays/x.rs",),
                      ("docs/derived-artifacts.md", "README.md"),
                      ("harness/tests/test_derived.py", "scripts/check_bar.py"),
                      (".github/workflows/busty.yml", ".github/actions/rust-env/action.yml"),
                      ("conformance/floor.json", "results/report.md", "handoffs/x.md")):
            fields = self.decide(self.repo(paths))
            self.assertEqual(fields["peak"], "skip",
                             "%s cannot move the peak and the lane runs anyway: %s"
                             % (list(paths), fields["peak_reason"]))
            self.assertIn(paths[0], fields["peak_reason"],
                          "the reason does not name the change set: %s" % fields["peak_reason"])

    def test_a_change_set_that_can_move_the_peak_runs_the_lane(self):
        for path in ("compiler/crates/busty-driver/src/lib.rs",
                     "compiler/Cargo.toml",
                     "compiler/crates/busty-mono/src/prelude.rs",
                     "bench/workload.rs"):
            fields = self.decide(self.repo((path,)))
            self.assertEqual(fields["peak"], "run",
                             "%s can move the peak and the lane was skipped: %s"
                             % (path, fields["peak_reason"]))
            self.assertIn(path, fields["peak_reason"],
                          "the reason does not name the decisive path: %s" % fields["peak_reason"])

    def test_one_path_that_can_move_the_peak_runs_the_lane(self):
        fields = self.decide(self.repo(("conformance/corpus/arrays/x.rs",
                                        "compiler/crates/busty-typeck/src/lib.rs")))
        self.assertEqual(fields["peak"], "run",
                         "a corpus row beside a compiler change made the lane skip: %s"
                         % fields["peak_reason"])

    def test_a_decision_that_cannot_be_made_runs_the_lane(self):
        # Fail open: no base commit (a depth-1 checkout), an empty change set, and a
        # non-pull-request run all measure rather than skip. A decider that produced
        # nothing must never read as "no measurement needed".
        shallow = self.repo(("compiler/x.rs",))
        subprocess.run(["git", "checkout", "-q", "--orphan", "only"], cwd=shallow, check=True)
        subprocess.run(["git", "add", "-A"], cwd=shallow, check=True)
        subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@e.invalid",
                        "commit", "-qm", "root"], cwd=shallow, check=True)
        fields = self.decide(shallow)
        self.assertEqual(fields["peak"], "run", "a checkout with no base commit skipped the lane")
        fields = self.decide(self.repo(()), event="push")
        self.assertEqual(fields["peak"], "run", "a push skipped the memory lane")
        fields = self.decide(self.repo(()))
        self.assertEqual(fields["peak"], "run", "an empty change set skipped the lane")


class MergeQueueTest(unittest.TestCase):
    """The `merge_group` half of the merge bar, walked from the YAML.

    The merge queue checks a queued entry on a synthesized commit, so the two things it
    lives or dies by are properties of the workflow file and of nothing else: a required
    check that starts no run on this event stalls the queue forever, and a lane that is
    not required but runs anyway can eject a whole batch for a reason no merge waited on.
    Neither can be raised by a test here, so both are read out of `busty.yml` — and read
    by *running* each job's `if` against the event, not by matching strings, because the
    condition that matters is the one GitHub evaluates.

    Branch protection requires `selftest` and `memory` by name (`scripts/derive_publish.py`
    records the remote refusing a push with "2 of 2 required status checks are expected").
    """

    REQUIRED = ("selftest", "memory")

    def read(self, name):
        with open(os.path.join(ROOT, ".github", "workflows", name), encoding="utf-8") as f:
            return f.read()

    def trigger(self, text):
        end = text.index("\nconcurrency:")
        return text[text.index("\non:\n"):end]

    def jobs(self, text):
        body = text[text.index("\njobs:\n"):]
        marks = [(m.start(), m.group(1)) for m in re.finditer(r"(?m)^  ([A-Za-z][\w-]*):$", body)]
        return {name: body[at:(marks[i + 1][0] if i + 1 < len(marks) else len(body))]
                for i, (at, name) in enumerate(marks)}

    def condition(self, job, name):
        found = re.search(r"(?m)^    if: (.+)$", job)
        return found.group(1).strip() if found else None

    def runs(self, condition, event, action="", labels=(), needs=None):
        """Evaluate a job's `if`, the way GitHub would for the fields this workflow reads.

        `github.event_name`, `github.event.action`, and the pull request's label names —
        the last of them because a lane that no merge depends on is kept off a default
        pull request by a label (`distance` asks for `heavy`), and a queue entry carries
        no labels at all. GitHub's `contains()` is supplied rather than the label list
        being inlined, so the condition under test is the one the workflow writes.

        `always()` is GitHub's "do not skip me because a job I need was skipped", and
        `needs.<job>.outputs.<name>` is the answer a gate job gave — both real because a
        landing asks `settle` whether it is still the tip before it spends a build on
        itself. A `needs` value the caller does not supply is left in the expression on
        purpose, so the failure below names it instead of guessing.
        """
        if condition is None:
            return True
        expression = condition
        for job, outputs in (needs or {}).items():
            for key, value in outputs.items():
                if key == "result":
                    expression = expression.replace("needs.%s.result" % job, repr(value))
                else:
                    expression = expression.replace("needs.%s.outputs.%s" % (job, key), repr(value))
        # A lane that reads `needs.<job>.result` is asking GitHub whether the job it needs
        # succeeded. Supplying `success` unless the caller says otherwise keeps every
        # evaluation the case it is about — the lane's own condition — and lets a caller
        # that *is* about a red build pass `{"build": {"result": "failure"}}`.
        for job in set(re.findall(r"needs\.(\w+)\.result", expression)):
            if job not in (needs or {}):
                expression = expression.replace("needs.%s.result" % job, repr("success"))
        # The peak declaration, read from whichever job publishes it — `build` until 18 Dec,
        # the `peak` job after — and its default is the fail-open one the decider itself has:
        # a caller not asking about the declaration gets a lane that runs, so every other case
        # here stays about the condition it is testing. A case that *is* about the declaration
        # supplies `{"peak": {"peak": "skip"}}`.
        for job in set(re.findall(r"needs\.(\w+)\.outputs\.peak\b", expression)):
            answer = (needs or {}).get(job, {})
            if "peak" in answer:
                continue
            expression = re.sub(r"needs\.%s\.outputs\.peak(_reason)?" % job,
                                lambda m: repr("run") if not m.group(1) else repr(""),
                                expression)
        expression = (expression.replace("github.event.pull_request.labels.*.name", "labels")
                               .replace("github.event_name", "event")
                               .replace("github.event.action", "action")
                               .replace("always()", "True")
                               .replace("&&", " and ").replace("||", " or "))
        try:
            return bool(eval(expression, {"__builtins__": {}},
                             {"event": event, "action": action, "labels": list(labels),
                              "contains": lambda items, value: value in items}))
        except Exception as error:
            self.fail("cannot decide whether this job runs on %r: %r reads %r, and this test "
                      "evaluates only `github.event_name`, `github.event.action`, the pull "
                      "request's label names and `contains()` (%s). Teach this test the new form "
                      "or write the condition with those fields."
                      % (event, condition, expression, error))

    def test_the_workflow_can_serve_a_merge_queue_entry(self):
        self.assertRegex(self.trigger(self.read("busty.yml")), r"(?m)^  merge_group:$",
                         "a required check that runs on `pull_request` and not on `merge_group` reports "
                         "nothing for a queued entry, and the queue waits on it until it times out")

    def test_a_required_lane_cannot_be_skipped_by_a_gate_above_it(self):
        """A skipped *ancestor* skips a job whose own `if` is true, and that reads as green.

        `settle` is push-only. `build` survives its skip with `always()`, and on every pull
        request after that landed, `selftest` and `memory` came back `completed/skipped`
        with `steps: []` — their conditions were true and GitHub skipped them anyway,
        because the rule is over the whole `needs` chain, not the immediate parent. A
        skipped required check is not a failed one: the rollup went green and a merge was
        nearly taken on a tree whose corpus gate never ran.

        Proven on #608 rather than argued: a leaf needing an `always()`-rescued middle job
        skipped with `if: github.event_name != 'push'` and ran with
        `if: always() && github.event_name != 'push'`. So the invariant is mechanical —
        every job here with a `needs` carries `always()` — and this test holds it.
        """
        jobs = self.jobs(self.read("busty.yml"))
        lanes = self.REQUIRED + ("build", "in-process", "refuse-freshness")
        for name in lanes:
            self.assertIn(name, jobs, "the workflow no longer has a `%s` job" % name)
            job = jobs[name]
            condition = self.condition(job, name)
            if not self.needs(job):
                continue
            self.assertIn(
                "always()", condition or "",
                "`%s` needs another job and its `if` has no `always()`, so a skipped ancestor "
                "(a push-only gate two levels up) skips it while its own condition is true — "
                "silently, and a skipped required check reads as passing" % name)
            answer = {"build": {"result": "success"}, "settle": {"verify": ""}}
            self.assertTrue(self.runs(condition, "pull_request", action="synchronize", needs=answer),
                             "`%s` does not start on a pull request even with a green build" % name)
            if "build" not in self.needs(job):
                continue
            failed = {"build": {"result": "failure"}, "settle": {"verify": ""}}
            self.assertFalse(self.runs(condition, "pull_request", action="synchronize", needs=failed),
                             "`%s` starts on a pull request whose build failed, so it reads an "
                             "artifact that was never made" % name)

    def test_the_llvm_arm_runs_on_every_pull_request(self):
        """`in-process` runs unlabelled, because it is the second encoder's only reader.

        It was off the default path from 14 Dec for a wall argument — 449-793 s of a pull
        request's 1,485 runner-seconds — and back on it on 15 Dec for a correctness one: it
        is the only lane where a **new corpus case** is compiled by the LLVM backend, and
        `heavy` was narrowed to changes that can move the graded row, which a corpus case
        cannot. Gated on the label, every unlabelled case would have landed read by one
        encoder and never by the other; #879's zero-byte layer was invisible to the native
        arm and found only here. So the condition must not mention labels at all, and the
        bars that made the lane worth its wall stay with it.
        """
        job = self.jobs(self.read("busty.yml"))["in-process"]
        condition = self.condition(job, "in-process")
        self.assertTrue(
            self.runs(condition, "pull_request", action="synchronize"),
            "`in-process` does not run on an unlabelled pull request: the LLVM arm is the only "
            "lane that compiles a new corpus case with the second encoder, and a case-carrying "
            "pull request does not carry `heavy`")
        self.assertNotIn(
            "labels", condition or "",
            "`in-process` is gated on a pull request label again, so a case (or a diagnostic "
            "fix) can land compiled by one encoder and unread by the other")
        self.assertFalse(
            self.runs(condition, "push"),
            "`in-process` runs on every landing: that is 8-12 minutes added to the run the "
            "trunk's verdict is read from")
        self.assertTrue(
            self.runs(condition, "schedule"),
            "nothing measures the LLVM backend on a scheduled run, so a codegen regression "
            "that reaches master is caught by no bar at all")
        self.assertTrue(
            self.runs(condition, "workflow_dispatch"),
            "`in-process` cannot be asked for on demand, so a landing that suspects the LLVM "
            "backend has no run it can start")
        # The bar, not only the schedule: the arms, the helper-spawn check and the case-by-case
        # verdicts are what made this lane worth 573 s, and a move that dropped them would be
        # a coverage change wearing a scheduling change's clothes.
        self.assertIn("ARMS: direct helper", job,
                      "the lane no longer runs both arms, so `helper` (one long-lived process) "
                      "is unmeasured")
        self.assertIn("scripts/llvm_arm_verdicts.py --mutate", job,
                      "the lane no longer proves its two clauses can fire before asking them "
                      "about this record")
        self.assertIn("name: busty-llvm-", job,
                      "the lane no longer keeps its rows as an artifact, so its verdicts are a "
                      "line in a log that is gone in an hour")

    def test_a_label_toggle_does_not_red_the_pull_request_it_widens(self):
        """A skipped required lane is a red run, so `heavy` must not skip one.

        `verdict` fails when `selftest` reports `skipped`, which is what a required check
        that vanished is indistinguishable from. `selftest` used to skip on `labeled` and
        `unlabeled`, so adding the `heavy` label — the one way a reviewer asks for the deeper
        gate — started a run in which `selftest` skipped and the whole pull request went red
        for asking. The bar is the same bar on the same event; there is no second copy to
        pay for because `cancel-in-progress` replaces the superseded run.
        """
        jobs = self.jobs(self.read("busty.yml"))
        for name in self.REQUIRED:
            condition = self.condition(jobs[name], name)
            for action in ("labeled", "unlabeled"):
                self.assertTrue(
                    self.runs(condition, "pull_request", action=action,
                              needs={"build": {"result": "success"}}),
                    "`%s` skips on `%s`, and `verdict` fails a skipped required lane: labelling "
                    "a pull request would redden it" % (name, action))

    def test_a_landing_cannot_skip_its_own_build_on_a_settle_that_said_nothing(self):
        """`settle` must say `no` in so many words before a push stops building.

        On `108e8406` the run read `success` with eleven skipped jobs: `settle` reached its
        stand-down path, `build` asked for `verify == 'yes'`, and an empty answer skipped
        everything including the compile. The break that landing pushed was therefore never
        compiled by that landing, and the run that should have been red was green. So the
        test is the direction of the default: an unreadable or absent answer builds, and
        only the explicit `no` stands down.
        """
        build = self.jobs(self.read("busty.yml"))["build"]
        condition = self.condition(build, "build")
        self.assertTrue(self.runs(condition, "push", needs={"settle": {"verify": ""}}),
                        "a push skips its build when `settle` produced no answer, so a broken "
                        "gate turns a landing into an empty green run")
        self.assertTrue(self.runs(condition, "push", needs={"settle": {"verify": "yes"}}))
        self.assertFalse(self.runs(condition, "push", needs={"settle": {"verify": "no"}}),
                         "a landing that `settle` stood down still builds")
        self.assertTrue(self.runs(condition, "pull_request"),
                        "a pull request stopped building, which is not this gate's business")

    def test_a_skipped_required_lane_fails_the_run(self):
        """The second half of the skip guard: run the verdict job over the results it reads.

        An `if` that cannot be false is the first half; this is the half that survives the
        next `if` someone writes. The script is executed here with the five results GitHub
        would pass it, so the cases are the ones that bit us: a pull request whose `selftest`
        skipped, a pull request whose `memory` skipped, a landing that stood down, a landing
        that skipped its build without standing down, a red build whose dependents are skipped
        by design rather than by a gate, and a `cancelled` lane — which is neither a pass nor
        a red, and which `build` used to exit 0 over and every accepted set used to admit.

        The step also reads three things the runner supplies — `GITHUB_REPOSITORY`,
        `GITHUB_RUN_ID`, and `settle`'s `SUPERSEDED_BY` output — and one it must not trust,
        the `gh` on `PATH`. This test runs off a runner, so it supplies the first three and
        answers `gh` from the case: an abort under `set -u` on a variable a runner would have
        set is a red run for a reason that is not the lanes, and a verdict whose second
        witness is whatever `gh` this machine happens to have is a verdict about this machine.
        """
        jobs = self.jobs(self.read("busty.yml"))
        self.assertIn("verdict", jobs, "no verdict job: a skipped required lane is still a pass")
        verdict = jobs["verdict"]
        self.assertIn("always()", self.condition(verdict, "verdict") or "",
                      "the verdict job does not run when a lane it judges was skipped")
        for need in ("build", "selftest", "memory", "settle", "in-process"):
            self.assertIn(need, self.needs(verdict),
                          "the verdict job cannot see what `%s` reported" % need)
        script = self.verdict_script()
        cases = {
            "a pull request where every lane reported": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "success", "LANE_SELFTEST": "success", "LANE_MEMORY": "success"}, 0),
            "a pull request whose selftest skipped": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "success", "LANE_SELFTEST": "skipped", "LANE_MEMORY": "success"}, 1),
            "a pull request whose memory skipped": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "success", "LANE_SELFTEST": "success", "LANE_MEMORY": "skipped",
                 "PEAK": "", "PEAK_REASON": ""}, 1),
            "a pull request the peak decider scoped out": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "success", "LANE_SELFTEST": "success", "LANE_MEMORY": "skipped",
                 "PEAK": "skip", "PEAK_REASON": "conformance/corpus/arrays/x.rs — every changed path is inert"}, 0),
            "a pull request the peak decider scoped out with no reason": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "success", "LANE_SELFTEST": "success", "LANE_MEMORY": "skipped",
                 "PEAK": "skip", "PEAK_REASON": ""}, 1),
            "a pull request whose build skipped": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "skipped", "LANE_SELFTEST": "skipped", "LANE_MEMORY": "skipped"}, 1),
            "a pull request whose build failed": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "failure", "LANE_SELFTEST": "skipped", "LANE_MEMORY": "skipped"}, 0),
            # `cancelled` is the third conclusion and it used to be exempt from both halves of
            # this gate: `build` exited 0 over it as though the run were already red, and every
            # accepted set below admitted it as though it had reported a verdict. Nothing
            # failed, so the run is not red; the lanes behind a cancelled build are `skipped`,
            # so the aggregate said `success` over a gate that never ran — measured twice on
            # 17 Dec. Each lane is a case because each is named by a different set.
            "a pull request whose build was cancelled": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "cancelled", "LANE_SELFTEST": "skipped", "LANE_MEMORY": "skipped"}, 1),
            "a pull request whose selftest was cancelled": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "success", "LANE_SELFTEST": "cancelled", "LANE_MEMORY": "success"}, 1),
            "a pull request whose memory was cancelled": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "success", "LANE_SELFTEST": "success", "LANE_MEMORY": "cancelled",
                 "PEAK": "", "PEAK_REASON": ""}, 1),
            # `memory` may skip on a landing by design, so the push branch reads none of its
            # other conclusions — but a cancelled lane is not that exemption and not a skip by
            # declaration, and it measured nothing here either.
            "a landing whose memory was cancelled": (
                {"EVENT_NAME": "push", "SETTLE_VERIFY": "yes",
                 "LANE_BUILD": "success", "LANE_SELFTEST": "success",
                 "LANE_MEMORY": "cancelled"}, 1),
            # `#991` made this one red rather than exempt: a landing that stood down measured
            # nothing, and a run that measured nothing is not a passing run — twenty of them
            # read `success` between `48edc6f` and `43ba9df`. The line it prints is "this
            # landing verified nothing", and the sha it names is `settle`'s own output.
            "a landing that stood down": (
                {"EVENT_NAME": "push", "SETTLE_VERIFY": "no", "SUPERSEDED_BY": "43ba9df1c2e3",
                 "LANE_BUILD": "skipped", "LANE_SELFTEST": "skipped", "LANE_MEMORY": "skipped"}, 1),
            "a landing that skipped its build without standing down": (
                {"EVENT_NAME": "push", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "skipped", "LANE_SELFTEST": "skipped", "LANE_MEMORY": "skipped"}, 1),
            "a landing whose memory was skipped by design": (
                {"EVENT_NAME": "push", "SETTLE_VERIFY": "yes",
                 "LANE_BUILD": "success", "LANE_SELFTEST": "success", "LANE_MEMORY": "skipped"}, 0),
            # `in-process` is the LLVM arm and not a required check: it runs on every pull
            # request, and on a merge-queue entry and a landing it is legitimately absent.
            # Its own conclusion reddens the run; this job's job is only to name it, so
            # neither a skip nor a failure of it may turn a green required pair red here,
            # and the next case must still stay green.
            "a pull request the LLVM arm measured": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "success", "LANE_SELFTEST": "success", "LANE_MEMORY": "success",
                 "LANE_INPROCESS": "success"}, 0),
            "a pull request whose LLVM arm failed, which is not a required lane": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "success", "LANE_SELFTEST": "success", "LANE_MEMORY": "success",
                 "LANE_INPROCESS": "failure"}, 0),
            # The second witness, which `#991` added so that a lane absent from the run rather
            # than skipped in it is caught too — the case `needs` alone cannot see.
            "a run whose own job list is readable and agrees": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "success", "LANE_SELFTEST": "success", "LANE_MEMORY": "success",
                 "JOB_LIST": "build=success\nselftest=success\nmemory=success"}, 0),
            "a run whose own job list does not contain a required lane": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "success", "LANE_SELFTEST": "success", "LANE_MEMORY": "success",
                 "JOB_LIST": "build=success\nmemory=success"}, 1),
            # The witness earning its keep on the third conclusion: a lane the run's own job
            # list says stopped is a lane that did not report, whatever `needs` was told.
            "a run whose own job list says a required lane was cancelled": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "success", "LANE_SELFTEST": "success", "LANE_MEMORY": "success",
                 "JOB_LIST": "build=success\nselftest=cancelled\nmemory=success"}, 1),
            # The step reads three variables off the runner and none of them is this step's
            # to require: absent is a verdict on `needs` alone, never an abort. This case is a
            # stand-down so that the branch which *names* the superseding sha is walked too,
            # and it carries all three missing at once — a bare `$GITHUB_REPOSITORY`, or a
            # `SUPERSEDED_BY` trimmed without a default, cannot come back unnoticed here.
            "a landing that stood down with none of the runner's variables set": (
                {"EVENT_NAME": "push", "SETTLE_VERIFY": "no",
                 "GITHUB_REPOSITORY": None, "GITHUB_RUN_ID": None, "SUPERSEDED_BY": None,
                 "LANE_BUILD": "skipped", "LANE_SELFTEST": "skipped", "LANE_MEMORY": "skipped"}, 1),
            # `gh` printed its answer *and* failed, which is what an error body on stdout looks
            # like: a 404 from an API that answers unauthenticated. A failed read is no
            # evidence, so the run must fall back to `needs` rather than report every lane
            # absent — a red run for a reason that is not the tree.
            "a run whose gh answered an error body on stdout": (
                {"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                 "LANE_BUILD": "success", "LANE_SELFTEST": "success", "LANE_MEMORY": "success",
                 "JOB_LIST": '{"message":"Not Found","status":"404"}',
                 "JOB_LIST_EXIT": "1"}, 0),
        }
        with tempfile.TemporaryDirectory() as tmp:
            bin_ = self.stub_gh(tmp)
            for label, (env, expected) in cases.items():
                # The LLVM arm's answer, defaulted to the skip a landing and a merge-queue
                # entry get (it runs on every pull request) and overridden by the two cases
                # about it.
                given = dict({"LANE_INPROCESS": "skipped", "JOB_LIST": ""}, **env)
                job_list = given.pop("JOB_LIST")
                job_list_exit = given.pop("JOB_LIST_EXIT", "0")
                # What the runner supplies, with the case overriding any of it.
                runner = {"GITHUB_STEP_SUMMARY": os.devnull,
                          "GITHUB_REPOSITORY": "kridaydave/bustycom",
                          "GITHUB_RUN_ID": "49570726551", "SUPERSEDED_BY": "",
                          "BUSTY_JOB_LIST": job_list,
                          "BUSTY_JOB_LIST_EXIT": job_list_exit,
                          # The abort below is refused by the words `bash` puts on stderr, so
                          # the language it puts them in is pinned rather than inherited.
                          "LC_ALL": "C"}
                # A `None` removes a runner-supplied variable instead of setting it, which is
                # the only way to ask the step what it does when one is missing.
                for key, value in given.items():
                    if value is None:
                        runner.pop(key, None)
                    else:
                        runner[key] = value
                done = self.run_verdict(script, bin_, runner)
                # A step that dies on an unset variable exits 1 in some shells and 127 in
                # others, and half these cases expect 1: the exit code alone cannot tell a
                # verdict on a lane from an abort, so the abort is refused by name.
                self.assertNotIn("unbound variable", done.stderr,
                                 "%s: the verdict job aborted on a variable the runner supplies, "
                                 "so it failed for a reason that is not the lanes\n%s"
                                 % (label, done.stderr[-800:]))
                self.assertEqual(done.returncode, expected,
                                 "%s: the verdict job exited %d, expected %d\n%s"
                                 % (label, done.returncode, expected, (done.stdout + done.stderr)[-800:]))

    def verdict_script(self):
        """The `verdict` step's shell, dedented and out of the YAML."""
        verdict = self.jobs(self.read("busty.yml"))["verdict"]
        block = verdict[verdict.index("run: |") + len("run: |"):]
        stop = re.search(r"(?m)^  [A-Za-z][\w-]*:$", block)
        if stop:
            block = block[:stop.start()]
        return textwrap.dedent("\n".join(line for line in block.split("\n") if line.strip()))

    def stub_gh(self, directory):
        """A `gh` on `PATH` that answers from `BUSTY_JOB_LIST` and nothing else.

        Empty is the runner with no `GH_TOKEN`, where `gh` exits non-zero with nothing on
        stdout and the step falls back to `needs` with a warning. A developer's own
        authenticated `gh` answers for github.com and would make this test's evidence another
        repository's.
        """
        bin_ = os.path.join(directory, "bin")
        os.mkdir(bin_)
        gh = os.path.join(bin_, "gh")
        with open(gh, "w", encoding="utf-8") as f:
            f.write('#!/bin/sh\n'
                    'if [ -z "${BUSTY_JOB_LIST:-}" ]; then\n'
                    '  echo "gh: set the GH_TOKEN environment variable" >&2\n'
                    '  exit 1\n'
                    'fi\n'
                    'printf "%s\\n" "$BUSTY_JOB_LIST"\n'
                    'exit "${BUSTY_JOB_LIST_EXIT:-0}"\n')
        os.chmod(gh, 0o755)
        return bin_

    def run_verdict(self, script, bin_, env):
        """Run the step as a runner would, with `bin_`'s stub `gh` ahead of any real one."""
        return subprocess.run(["bash", "-c", script],
                              env=dict(os.environ,
                                       PATH=bin_ + os.pathsep + os.environ.get("PATH", ""),
                                       **env),
                              capture_output=True, text=True, timeout=60)

    def test_a_cancelled_lane_is_named_by_the_verdict_it_fails(self):
        """A reader must not have to fetch the job objects to learn which lane stopped.

        `cancelled` used to be the one conclusion this job read as both a red it could not
        improve on and a verdict it accepted: a cancelled `build` exited 0 with the message
        for a failed one, and every accepted set admitted `cancelled` beside `success`. The
        aggregate was therefore green over a gate that never ran, and named nothing. Now the
        run is red and the lane is in the error — one line a reader can act on, because the
        repair is chosen by which lane it was.
        """
        script = self.verdict_script()
        lanes = (
            ("build", {"LANE_BUILD": "cancelled", "LANE_SELFTEST": "skipped",
                       "LANE_MEMORY": "skipped"}),
            ("selftest", {"LANE_BUILD": "success", "LANE_SELFTEST": "cancelled",
                          "LANE_MEMORY": "success"}),
            ("memory", {"LANE_BUILD": "success", "LANE_SELFTEST": "success",
                        "LANE_MEMORY": "cancelled"}),
        )
        with tempfile.TemporaryDirectory() as tmp:
            bin_ = self.stub_gh(tmp)
            for lane, env in lanes:
                runner = dict({"EVENT_NAME": "pull_request", "SETTLE_VERIFY": "",
                               "GITHUB_STEP_SUMMARY": os.devnull,
                               "GITHUB_REPOSITORY": "kridaydave/bustycom",
                               "GITHUB_RUN_ID": "49570726551", "SUPERSEDED_BY": "",
                               "BUSTY_JOB_LIST": "", "LC_ALL": "C"}, **env)
                done = self.run_verdict(script, bin_, runner)
                self.assertEqual(done.returncode, 1,
                                 "a cancelled `%s` passed the verdict job\n%s"
                                 % (lane, (done.stdout + done.stderr)[-800:]))
                self.assertIn("a required lane was cancelled: %s" % lane, done.stdout,
                              "the verdict job fails over a cancelled `%s` without naming it, so "
                              "the reader has to fetch the job objects to learn which lane stopped"
                              % lane)

    def test_the_peak_declaration_is_what_skips_the_memory_lane(self):
        """`memory` skips on one value and runs on everything else, including nothing.

        The lane's `if` reads the `peak` job's decision — `build`'s until 18 Dec, when the
        two required checks stopped needing `build` — and the direction of the default is the
        whole safety argument: a decider that produced no decision (`''`, a re-run of an older
        attempt) must run the lane, not skip it.
        """
        jobs = self.jobs(self.read("busty.yml"))
        condition = self.condition(jobs["memory"], "memory")
        self.assertIn("needs.peak.outputs.peak", condition,
                      "`memory` no longer reads the peak decision, so the lane either always "
                      "runs (the wall this change is about) or skips for another reason")
        self.assertEqual(self.needs(jobs["memory"]), ["peak"],
                         "`memory` is a required check: the only thing it may need is the job "
                         "that decides whether it runs, and a lane it is queued behind is the "
                         "starvation this edge exists to remove")
        for peak, runs in (("run", True), ("skip", False), ("", True), ("garbage", True)):
            self.assertEqual(self.runs(condition, "pull_request", needs={"peak": {"peak": peak}}),
                             runs, "`memory` with peak=%r runs=%s" % (peak, not runs))

    def test_every_required_check_starts_on_a_merge_queue_entry(self):
        jobs = self.jobs(self.read("busty.yml"))
        for name in self.REQUIRED:
            self.assertIn(name, jobs, "%s is a required check and no job supplies it" % name)
            self.assertTrue(self.runs(self.condition(jobs[name], name), "merge_group"),
                            "%s is required, and its `if` keeps it from running on a merge-queue "
                            "entry, so a queued pull request would wait on a check that never reports"
                            % name)

    def needs(self, job):
        found = re.search(r"(?m)^    needs: (.+)$", job)
        if not found:
            return []
        return [n.strip().strip("'\"") for n in found.group(1).strip("[]").split(",") if n.strip()]

    def test_only_the_required_checks_and_what_they_need_run_on_a_merge_queue_entry(self):
        # `build` is not a required check and still has to run: `selftest` gates the binary it
        # packages. So the set is the required checks plus each `needs` they reach, and nothing
        # beyond it — a lane that only reports can eject a batch for a reason no merge waited on,
        # and the push run after the landing measures it anyway. A job a required check needs but
        # that does not itself start on this event is not part of the set: it cannot stall what
        # it never gates.
        jobs = self.jobs(self.read("busty.yml"))
        wanted, pending = set(self.REQUIRED), list(self.REQUIRED)
        while pending:
            for need in self.needs(jobs[pending.pop()]):
                # A need that does not run on a queue entry cannot hold one up: `settle` is
                # a landing's gate (it waits for master's tip to stop moving), and `build`
                # carries `always()` precisely so a skipped `settle` is not a skipped build.
                if need in wanted or not self.runs(self.condition(jobs[need], need), "merge_group"):
                    continue
                wanted.add(need)
                pending.append(need)
        # `verdict` runs on every event, including this one, and it is the job that turns a
        # required check reporting `skipped` into a red entry — the one extra job a queue
        # entry should pay for, because it is the one that notices a lane did not start. Its
        # own `needs` join the roots for the same reason the required pair's do: since 18 Dec
        # the required checks no longer reach `build`, and the only thing that still puts
        # `build` on a queue entry is that `verdict` reads its result by name — an entry whose
        # `build` did not run is an entry `verdict` cannot tell from a broken one.
        wanted.add("verdict")
        pending.append("verdict")
        while pending:
            for need in self.needs(jobs[pending.pop()]):
                if need in wanted or not self.runs(self.condition(jobs[need], need), "merge_group"):
                    continue
                wanted.add(need)
                pending.append(need)
        ran = sorted(name for name, job in jobs.items()
                     if self.runs(self.condition(job, name), "merge_group"))
        self.assertEqual(ran, sorted(wanted),
                         "a merge-queue entry pays for the lanes the merge is gated on, the jobs "
                         "those need, and `verdict`, and nothing else")

    def test_a_landing_waits_for_the_tip_to_settle_before_it_builds(self):
        """A landing verifies the tip, not the push it happens to be.

        Every merge queues a full run and the landing behind it cancels that run; over 30
        landings the cancelled ones spent 58% of the window's runner-seconds on runs
        nothing would read. So `settle` stands in front of `build`: it waits until master
        stops moving, stands down when a newer landing owns the tip, and says in its
        summary which tip it checked and when the burst settled. What this test can hold
        is the shape — the gate exists, it is a landing's job only, its cap is short, and
        `build` cannot start when the gate said the tip moved. What it cannot hold is the
        wall it saves, which only a run of a busy hour can show.
        """
        jobs = self.jobs(self.read("busty.yml"))
        self.assertIn("settle", jobs,
                      "no `settle` job: a landing builds whichever push it is, and the next landing "
                      "cancels it mid-`selftest`")
        settle = jobs["settle"]
        self.assertTrue(self.runs(self.condition(settle, "settle"), "push"))
        self.assertFalse(self.runs(self.condition(settle, "settle"), "pull_request"),
                         "`settle` runs on a pull request: there is no burst behind one, and the job "
                         "would spend a runner waiting for nothing")
        cap = re.search(r"CAP_S: '(\d+)'", settle)
        self.assertIsNotNone(cap, "`settle` has no cap on how long it waits")
        self.assertLessEqual(int(cap.group(1)), 300,
                             "the cap is the longest a landing may hold a runner while it waits")
        self.assertIn("$GITHUB_OUTPUT", settle, "`settle` decides nothing `build` can read")
        self.assertIn("$GITHUB_STEP_SUMMARY", settle,
                      "`settle` decides in silence: a late verdict is acceptable and an ambiguous one "
                      "is not, so the summary has to name the tip it checked")
        self.assertIn("verified tip", settle)
        build = jobs["build"]
        self.assertIn("settle", self.needs(build), "`build` does not wait behind the settle gate")
        self.assertFalse(self.runs(self.condition(build, "build"), "push",
                                   needs={"settle": {"verify": "no"}}),
                         "a superseded landing still builds: the gate said the tip moved and the build "
                         "went ahead anyway")
        self.assertTrue(self.runs(self.condition(build, "build"), "push",
                                  needs={"settle": {"verify": "yes"}}))
        self.assertTrue(self.runs(self.condition(build, "build"), "pull_request"),
                        "a pull request stopped building, which is not this gate's business")
    def test_a_landing_pays_for_the_build_and_the_corpus_gate_and_nothing_else(self):
        """A push to master is where the queue's depth comes from, so its cost is a rule.

        Every merge starts a full-lane `master` run, and on a busy hour the landing that
        arrives behind it cancels it mid-`selftest`: 30 landings spent 141 runner-minutes
        and 17 of them were cancelled after holding one to three runners for 20-480 s.
        What a landing actually has to prove is that the tree the squash made builds and
        passes the corpus gate — the lanes that keep a series (`distance`) and the lanes
        that only report (`memory`'s row) buy nothing there, and the nightly measures
        them. So the set is pinned: a new job that runs on `push` has to be argued for
        here, in runner slots, and not added in passing.

        `census` is the first job admitted since this rule was written, and the argument
        is the one a number needs rather than the one a lane would like: how many of
        `fixtures/distance-tree`'s 22 crates compile was quoted as 11, 10 and 11 again
        inside one night, and no artifact in hand could say which of the three was a
        regression, because each was a hand-run over a different trunk. A committed floor
        needs a measurer, and a measurer on the nightly alone reports a crate that left
        the set up to a day after the landing that removed it -- which is precisely the
        failure being fixed. So it runs on a landing: one hosted runner, `build`'s ~2
        minutes for the release binary plus 42-67 s for the census itself, and no pull
        request pays any of it (the branch half of the floor is `--check` in `selftest`,
        which reads two files and no compiler). `distance`, whose subject is the same
        tree, stays off `push` because its row is a series no merge waits on; this one is
        a gate over a committed minimum, which is the difference.
        """
        jobs = self.jobs(self.read("busty.yml"))
        # The landing that owns the tip: `settle` verified and let `build` through.
        ran = sorted(name for name, job in jobs.items()
                     if self.runs(self.condition(job, name), "push",
                                  needs={"settle": {"verify": "yes"}}))
        self.assertEqual(ran, ["build", "census", "llvm-cache", "selftest", "settle", "verdict"],
                         "a landing runs %s: a push is the gate (`settle`), the two lanes it lets "
                         "through (`build` and the corpus gate `selftest`), the census that holds a "
                         "committed floor and so must read the landing that moved it, and `verdict`, "
                         "which is what turns a silent skip into a red run; everything else waits "
                         "for the nightly" % ", ".join(ran))
        # The landing a newer push superseded: the gate stands it down, and `selftest` cannot
        # outlive the build it reads (a job whose `needs` was skipped is skipped), so the
        # whole landing costs one short job.
        superseded = sorted(name for name, job in jobs.items()
                            if self.runs(self.condition(job, name), "push",
                                         needs={"settle": {"verify": "no"},
                                                "build": {"result": "skipped"}}))
        # `llvm-cache` is here on a superseded landing too, by design: the warmer is cheap on a
        # hit and it is the only thing that keeps every pull request's install a cache hit.
        self.assertEqual(superseded, ["llvm-cache", "settle", "verdict"],
                         "a superseded landing starts %s: `settle` runs, `verdict` records that "
                         "nothing was measured, and nothing else may start on a tip that moved"
                         % ", ".join(superseded))
        self.assertFalse(self.runs(self.condition(jobs["build"], "build"), "push",
                                   needs={"settle": {"verify": "no"}}),
                         "a superseded landing still builds")
        # `selftest` used to inherit this from `needs: build`; since 18 Dec it compiles what it
        # measures, so the clause has to be its own. The property is unchanged: a landing the
        # gate stood down measures nothing.
        self.assertNotIn("build", self.needs(jobs["selftest"]),
                         "`selftest` reads a box lane again: that edge is the queue this change "
                         "removed, and 153.6 minutes of a pull request's merge bar with it")
        self.assertFalse(self.runs(self.condition(jobs["selftest"], "selftest"), "push",
                                   needs={"settle": {"verify": "no"}}),
                         "a superseded landing's `selftest` runs, so a landing the gate stood down "
                         "still spends its longest lane on a tree a newer landing owns")

    def test_a_merge_queue_entry_measures_the_pull_request_ladder(self):
        memory = self.jobs(self.read("busty.yml"))["memory"]
        tiers = re.search(r"(?m)^      TIERS: (.+)$", memory)
        self.assertIsNotNone(tiers, "the memory job no longer sets TIERS")
        self.assertIn("merge_group", tiers.group(1),
                      "an empty TIERS on this event is the whole nightly ladder: the required check "
                      "would hold every batch for 11-30 minutes instead of the two rungs a merge is "
                      "judged on")
        self.assertIn("'10k'", tiers.group(1), "a merge-queue entry must measure the pull request's rung")

    def test_the_writer_is_never_started_by_a_merge_queue_entry(self):
        self.assertNotIn("merge_group", self.trigger(self.read("derive.yml")),
                         "the writer measures a tree somebody landed; a merge group is not on master")


class LaneOrderTest(unittest.TestCase):
    """A lane no merge waits on is not *eligible* before the run's own `build`.

    GitHub hands a free runner to whichever job is next eligible across every run in the
    account, not to the run that asked first — so eligibility, not intent, decides who gets
    the slot. `selftest` and `memory` `needs:` `settle` and `peak` since 18 Dec and `build`
    before that; a lane with no `needs` is eligible from second zero and can hold the runner
    the required pair is waiting for.
    Measured on 15 Dec over 80 pull-request runs (18:35Z-23:23Z): `in-process` queued a p90
    of 5.6 minutes and a worst of 52.9 against `build`'s 0.1, and in the 22:37Z/22:47Z
    burst it held a slot 12.7 and 14.7 minutes while `build`'s 0.5-minute job waited 35.5
    and 24.5 minutes (runs 49665185310, 49666984504), so neither required check could
    report until +42 and +29 minutes. Ordering, not capping: the arm is cheap to delay and
    the pair is not, and nothing is cancelled.

    The rule is one-directional and both directions are asserted here, because only one of
    them is safe: a lane nothing waits on may be ordered behind `build`, and a required
    lane may never be ordered behind one. `preflight` is the exception with a reason — its
    whole subject is a lane that is not starting, so a `preflight` that waits for the build
    it is watching is blind exactly when it is needed.
    """

    REQUIRED = ("selftest", "memory")

    def read(self, name):
        with open(os.path.join(ROOT, ".github", "workflows", name), encoding="utf-8") as f:
            return f.read()

    def jobs(self, text):
        body = text[text.index("\njobs:\n"):]
        marks = [(m.start(), m.group(1)) for m in re.finditer(r"(?m)^  ([A-Za-z][\w-]*):$", body)]
        return {name: body[at:(marks[i + 1][0] if i + 1 < len(marks) else len(body))]
                for i, (at, name) in enumerate(marks)}

    def needs(self, job):
        found = re.search(r"(?m)^    needs: (.+)$", job)
        if not found:
            return []
        return [n.strip().strip("'\"") for n in found.group(1).strip("[]").split(",") if n.strip()]

    def condition(self, job):
        found = re.search(r"(?m)^    if: (.+)$", job)
        return found.group(1).strip() if found else None

    def test_the_arm_is_not_eligible_before_the_run_build(self):
        job = self.jobs(self.read("busty.yml"))["in-process"]
        self.assertIn("build", self.needs(job),
                      "`in-process` is eligible before the run's own `build`, so it can take a runner "
                      "`selftest` and `memory` are queued for, and the required pair reports nothing "
                      "until the arm finishes")
        condition = self.condition(job) or ""
        self.assertIn("always()", condition,
                      "`in-process` needs `build` and its `if` has no `always()`, so a skipped "
                      "`settle` two levels up skips the arm while its own condition is true")
        self.assertIn("needs.build.result == 'success'", condition,
                      "`in-process` runs on a tree whose build failed")

    def test_the_arm_waits_for_the_required_lane_that_measures_beside_it(self):
        """On one machine the arm's compile is the fourth load on four cores.

        `selftest` was measured four times a day on a hosted runner with three lanes at once
        and its sampler tests passed; run 50478359976 ran the same three lanes plus this arm's
        `--features llvm` compile and failed `test_core.PeaksTest` with a reading that named
        the `sh` window before its `exec` — a host reading that is wrong rather than empty, so
        no refusal catches it. The required lane is the one that must not move, so the arm
        waits for it: same corpus, same shard count, later.
        """
        job = self.jobs(self.read("busty.yml"))["in-process"]
        self.assertIn("selftest", self.needs(job),
                      "`in-process` runs beside the required lane again, and on the box its "
                      "compile is the load that makes `selftest`'s host readings wrong")

    def test_the_wall_is_ordered_behind_the_lanes_that_load_the_box(self):
        """A wall lane cannot share a machine with the lanes whose load it refuses.

        Since 19 Dec every lane of `busty.yml` is on `poopmachine`, so `wall`'s siblings are
        on its own machine by construction rather than by luck. Measured on run 50476256557:
        it probed while `selftest` and `in-process` were both in progress and answered
        `1-minute load 4.83 is over the 2.0 this lane refuses a millisecond above`, exit 6 —
        the instrument declining to claim a wall, which is right and which a re-run does not
        fix, because the collision is in the routing and not in the run.

        So the ordering is the instrument's precondition: `wall` waits for the lanes that put
        load on the box, and its `if` keeps `always()` so that a skipped transitive need
        (`settle` is push-only, `memory` skips on an inert change set) cannot turn a lane that
        must run into a lane that silently did not.
        """
        job = self.jobs(self.read("busty.yml"))["wall"]
        waiting_on = self.needs(job)
        for lane in ("build", "selftest", "in-process"):
            self.assertIn(lane, waiting_on,
                          "`wall` no longer waits for `%s`, so it measures beside the lanes whose "
                          "load makes it exit 6 — a wall lane on a shared box has to be a lane "
                          "that runs alone" % lane)
        self.assertIn("always()", self.condition(job) or "",
                      "`wall` waits on lanes that skip by event, and without `always()` a skipped "
                      "one skips the wall rather than delaying it")

    def test_the_stall_watch_is_not_ordered_behind_what_it_watches(self):
        job = self.jobs(self.read("busty.yml"))["preflight"]
        self.assertEqual(self.needs(job), [],
                         "`preflight` waits for another lane, so a `build` still queued is a lane it "
                         "cannot observe — the one answer it exists to give is 'this lane never started'")
        self.assertNotIn("needs.", self.condition(job) or "",
                         "`preflight` is the only witness a queued lane has, and a condition that reads "
                         "another lane's result is skipped while that lane is still queued")

    def test_no_required_lane_waits_on_a_lane_no_merge_waits_on(self):
        jobs = self.jobs(self.read("busty.yml"))
        for name in self.REQUIRED:
            for need in self.needs(jobs[name]):
                self.assertIn(need, ("settle", "build", "peak"),
                              "`%s` is required and needs `%s`, which no merge waits on: an ordering "
                              "that makes a required lane wait on an unrequired one is the starvation "
                              "this rule removes, in the other direction" % (name, need))
        # `peak` is the one unrequired lane a required check may still need, and only because
        # of what it is: the declaration that decides whether `memory` runs at all, which cannot
        # be a step of `memory` (a job's `if` cannot read its own steps) and cannot be skipped
        # by reading another lane's output (`needs` is the only way). The guard that survives
        # the outage is that the edge carries no wait: `peak` declares no `needs`, so it is
        # eligible the moment the run is, and it takes the anchor rather than a host of its own
        # so that it cannot be left on a pool the rest of the file has moved off.
        peak = self.jobs(self.read("busty.yml"))["peak"]
        self.assertIn("runs-on: *graded-runner", peak,
                      "`peak` names its host inline instead of taking the anchor, so the decider "
                      "a required check is gated on keeps a host of its own")
        self.assertEqual(self.needs(peak), [],
                         "`peak` waits for another lane, so the decision a required check is "
                         "gated on can itself be queued")

    def test_the_arm_is_written_after_the_lanes_that_decide_landings(self):
        """Definition order is the tie-break when several jobs become eligible at once.

        `needs` decides *eligibility*; it does not decide who wins a runner when a run's
        `build` succeeds and this lane, `selftest` and `memory` all become runnable in the
        same second. GitHub dispatches those in the order the jobs are written, and measured
        on 15 Dec over the 38 runs where both the arm and `selftest` started, the arm was
        dispatched first in 37 of them (one tie), a median of 0.7 minutes ahead and 14.4 at
        the worst. So the arm's block belongs below both required lanes, and that is the
        whole of the change here: no group, no `needs` in that direction, no wait added.
        """
        text = self.read("busty.yml")
        body = text[text.index("\njobs:\n"):]
        at = {name: body.index("\n  %s:\n" % name) for name in ("selftest", "memory", "in-process")}
        for lane in self.REQUIRED:
            self.assertLess(at[lane], at["in-process"],
                            "`in-process` is written above `%s`, so it is dispatched first when "
                            "both become eligible in the same second — the arm takes the runner "
                            "the required check was about to get" % lane)

    def test_no_job_carries_a_concurrency_group(self):
        body = self.read("busty.yml")
        body = body[body.index("\njobs:\n"):]
        found = re.findall(r"(?m)^    concurrency:", body)
        self.assertEqual(found, [],
                         "a job-level concurrency group cancels *running* jobs even with "
                         "`cancel-in-progress: false` (#1052, reverted in #1068), and a cancelled "
                         "lane is not a red, so the coverage loss is silent")


class CorpusRungAboveTheTreeTest(unittest.TestCase):
    """A rung above the count is a trunk that fails its own corpus, and a landing may not write one.

    On 17 Dec 2026 the publisher measured `min_refusals` on `capy/derive`, a branch forked
    while the corpus held 268 refusals, and landed the rung after another landing had
    retired one (#1228's `float_method_sqrt`, recorded in `retirements.tsv`). The trunk
    then held 267 rows against a rung of 268, `every_refusal_carries_its_code_and_names_
    what_it_met` asserts `rows >= min_refusals`, and every compiler lane in the fleet was
    red — for arithmetic, not for behaviour.

    `raised_floor` heals such a rung from the retirement record (#1322). This class is the
    other half: a landing that carries one is refused where it lands, so the writer heals a
    rung already on master and nothing introduces a new one.
    """

    def stage(self, refusals, floor, retired=True):
        self.dir = tempfile.mkdtemp(prefix="rung-")
        self.addCleanup(shutil.rmtree, self.dir, True)
        ours = os.path.join(self.dir, "compiler/corpus/refusals/kept.rs")
        theirs = os.path.join(self.dir, "compiler/corpus/src/bin/kept.rs")
        os.makedirs(os.path.dirname(ours))
        os.makedirs(os.path.dirname(theirs))
        for path in (ours, theirs):
            with open(path, "w") as f:
                f.write("fn main() {}\n")
        body = {
            "refusals.tsv": "kept\tBUSTY002\t`kept`\n",
            "retirements.tsv": ("compiler/corpus/refusals/gone.rs\tcompiler/corpus/src/bin/kept.rs\n"
                                if retired else ""),
            "promotions.tsv": "",
            "floor.tsv": "min_programs\t1\nmin_refusals\t%d\nmin_rustc_rows\t0\n" % floor,
        }
        for name, text in body.items():
            with open(os.path.join(self.dir, "compiler/corpus", name), "w") as f:
                f.write(text)
        return self.dir

    def test_a_publisher_landing_may_not_carry_a_rung_above_the_tree(self):
        root = self.stage(refusals=1, floor=2)
        problems = check_derived.published_problems(root, publisher=True, floor_only=True, changes=[])
        self.assertTrue(any("a rung above the count is a trunk that cannot pass its own corpus" in problem
                            for problem in problems), problems)

    def test_a_tree_whose_rung_is_its_count_is_quiet(self):
        root = self.stage(refusals=1, floor=1)
        self.assertEqual(check_derived.published_problems(root, publisher=True, floor_only=True, changes=[]), [])

    def test_the_writer_heals_an_overshoot_the_record_covers(self):
        root = self.stage(refusals=1, floor=2)
        _, changed = check_derived.raise_corpus_floors(root)
        self.assertTrue(changed, "the writer saw a rung it could not pass and wrote nothing")
        with open(os.path.join(root, "compiler/corpus/floor.tsv")) as f:
            self.assertIn("min_refusals\t1", f.read())

    def test_the_writer_leaves_a_fall_the_record_does_not_cover(self):
        root = self.stage(refusals=1, floor=2, retired=False)
        _, changed = check_derived.raise_corpus_floors(root)
        self.assertFalse(changed, "a fall the record does not cover was taken silently")
        with open(os.path.join(root, "compiler/corpus/floor.tsv")) as f:
            self.assertIn("min_refusals\t2", f.read())

    def test_a_rung_above_the_count_heals_from_the_record(self):
        """#1223's shape: a one-row overshoot against a record holding thirty retirements."""
        self.assertEqual(check_derived.raised_floor(268, 267, 30), 267)

    def test_a_rung_above_the_count_with_no_recorded_retirements_stays(self):
        self.assertEqual(check_derived.raised_floor(268, 267, 0), 268)

    def test_a_rung_rises_to_the_count(self):
        self.assertEqual(check_derived.raised_floor(266, 267, 0), 267)


class CarriedFloorTest(unittest.TestCase):
    """The one change set in which a branch may move `compiler/corpus/floor.tsv`.

    Master's floor said `min_refusals 268` over a corpus of 267, and the only writer of
    that line is `scripts/check_derived.py --raise-floors` on master — while the cut that
    runs it refused, because master's own compiler lane was red on the rung and produced no
    record. That is a closed cycle, and the break is a branch that changes the floor's
    *writer* and carries the rung it derives, which is the documented "a generated file
    moves with its generator" case. The licence is for the file and never for a number, so
    the rung has to be what `--raise-floors` derives for the tree it lands on.
    """

    def stage(self, floor, programmes=1, refusals=1):
        self.dir = tempfile.mkdtemp(prefix="carried-")
        self.addCleanup(shutil.rmtree, self.dir, True)
        for relative in ("compiler/corpus/src/bin/kept.rs", "compiler/corpus/refusals/kept.rs"):
            path = os.path.join(self.dir, relative)
            os.makedirs(os.path.dirname(path))
            with open(path, "w") as f:
                f.write("fn main() {}\n")
        body = {
            "refusals.tsv": "kept\tBUSTY002\t`kept`\n",
            "retirements.tsv": "",
            "promotions.tsv": "",
            "floor.tsv": "min_programs\t%d\nmin_refusals\t%d\nmin_rustc_rows\t0\n" % (programmes, floor),
        }
        for name, text in body.items():
            with open(os.path.join(self.dir, "compiler/corpus", name), "w") as f:
                f.write(text)
        return self.dir

    def test_the_floor_may_move_beside_the_script_that_derives_it(self):
        changes = {"compiler/corpus/floor.tsv": {"base_text": "a\n", "head_text": "b\n"},
                   "scripts/check_derived.py": {"base_text": "x", "head_text": "y"}}
        self.assertEqual(check_derived.judged(changes), [])

    def test_the_floor_alone_is_still_refused(self):
        changes = {"compiler/corpus/floor.tsv": {"base_text": "a\n", "head_text": "b\n"}}
        problems = check_derived.judged(changes)
        self.assertTrue(any("is written on master" in problem for problem in problems), problems)

    def test_a_carried_rung_that_is_not_the_derived_one_is_refused(self):
        """The licence buys the file, not the number: 2 where the tree derives 1 is refused."""
        root = self.stage(floor=2)
        problems = check_derived.published_problems(
            root, publisher=False, floor_only=True,
            changes={"compiler/corpus/floor.tsv": {"base_text": "a\n", "head_text": "b\n"},
                     "scripts/check_derived.py": {"base_text": "x", "head_text": "y"}})
        self.assertTrue(any("has to be the one --raise-floors derives" in problem for problem in problems),
                        problems)

    def test_a_carried_rung_that_is_the_derived_one_is_quiet(self):
        root = self.stage(floor=1)
        problems = check_derived.published_problems(
            root, publisher=False, floor_only=True,
            changes={"compiler/corpus/floor.tsv": {"base_text": "a\n", "head_text": "b\n"},
                     "scripts/check_derived.py": {"base_text": "x", "head_text": "y"}})
        self.assertEqual(problems, [])


if __name__ == "__main__":
    unittest.main()
