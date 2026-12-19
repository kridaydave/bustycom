"""Both doors the writer's files can go through, and the line that says which.

`derive_publish.py` is the step that used to be `git push origin master` and a red job:
master refuses a `GITHUB_TOKEN` push, so every landing left the page behind and read
red. These tests are the two paths as behaviour — a push that lands, a push that is
refused — with git and `gh` replaced by a scripted shell, so neither needs a repository,
a token or a compiler.
"""

import json
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))),
                                "scripts"))

import derive_publish  # noqa: E402


class Shell:
    """A `run(argv) -> (code, output)` that answers the way git and gh would."""

    def __init__(self, push_master=(0, ""), existing_pr="", status=" M conformance/scoreboard.json\n",
                 ls_remote="0123456789abcdef", pr_create=(0, "https://github.com/o/r/pull/41\n"),
                 rebase=(0, ""), fetch=(0, ""), master_sha="fedcba9876543210",
                 open_pr=None, checks="", pr_parent="0123456789abcdef"):
        self.push_master = push_master
        self.existing_pr = existing_pr
        self.status = status
        self.ls_remote = ls_remote
        self.pr_create = pr_create
        self.rebase = rebase
        self.fetch = fetch
        self.master_sha = master_sha
        # What the open record pull request answers: the state read, its gate, and the
        # parent of its head. `None` is "nothing answers", which is where every test
        # written before the supersede rule sits.
        self.open_pr = open_pr
        self.checks = checks
        self.pr_parent = pr_parent
        self.pushes = 0
        self.calls = []

    def __call__(self, argv):
        self.calls.append(argv)
        if argv[:2] == ["git", "status"]:
            return 0, self.status
        if argv[:2] == ["git", "push"] and argv[-1] in ("master", "HEAD:master"):
            # A list is a sequence of answers, one per attempt: the retry is the subject
            # of some tests and a push that answers twice is what it looks like.
            if isinstance(self.push_master, list):
                answer = self.push_master[min(self.pushes, len(self.push_master) - 1)]
            else:
                answer = self.push_master
            self.pushes += 1
            return answer
        if argv[:2] == ["git", "fetch"]:
            return self.fetch
        if argv[:2] == ["git", "rebase"]:
            return self.rebase
        if argv[:2] == ["git", "ls-remote"]:
            if self.ls_remote is None:
                return 2, "fatal: unable to access 'https://github.com/o/r.git'\n"
            ref = argv[-1] if len(argv) > 2 else "refs/heads/master"
            return 0, "%s\t%s\n" % (self.ls_remote, ref)
        if argv[:2] == ["git", "rev-parse"]:
            if argv[-1] == "origin/master":
                return 0, self.master_sha + "\n"
            if argv[-1].endswith("^"):
                return 0, self.pr_parent + "\n"
            return 0, "0123456789abcdef\n"
        if argv[:2] == ["git", "show"]:
            return 0, "{}"
        if argv[:2] == ["gh", "pr"] and argv[2] == "list":
            if self.open_pr is not None and any("number,headRefOid" in part for part in argv):
                return 0, self.open_pr
            return 0, self.existing_pr
        if argv[:2] == ["gh", "pr"] and argv[2] == "checks":
            return (0, self.checks) if self.checks is not None else (1, "gh: not authenticated\n")
        if argv[:2] == ["gh", "pr"] and argv[2] == "close":
            return 0, ""
        if argv[:2] == ["gh", "pr"] and argv[2] == "create":
            return self.pr_create
        return 0, ""

    def ran(self, *argv):
        return [call for call in self.calls if call[:len(argv)] == list(argv)]

    def pushed(self, branch, force=False):
        """Every push that names `branch`, by bare ref or by `sha:refs/heads/<branch>`."""
        out = []
        for call in self.calls:
            if call[:2] != ["git", "push"] or not call:
                continue
            target = call[-1]
            if target != branch and not target.endswith(":refs/heads/" + branch):
                continue
            if any("--force" in part for part in call) == force:
                out.append(call)
        return out


class PublishTest(unittest.TestCase):

    def setUp(self):
        # The fallback path copies files, so every test gets a tree of its own: a
        # test that pointed this at the checkout wrote the fake `git show` answer
        # ("{}") over the committed artifacts and took nine derived-gate tests down
        # behind it.
        self.tree = tempfile.TemporaryDirectory()
        self.addCleanup(self.tree.cleanup)
        for path in derive_publish.FILES:
            target = os.path.join(self.tree.name, path)
            os.makedirs(os.path.dirname(target), exist_ok=True)
            with open(target, "w", encoding="utf-8") as f:
                f.write("committed\n")

    def tree_file(self, path):
        with open(os.path.join(self.tree.name, path), encoding="utf-8") as f:
            return f.read()

    def run_publish(self, shell, moved=None):
        notes = []
        code = derive_publish.publish(shell, notes.append, run_url="https://example/run/1",
                                      root=self.tree.name,
                                      moved=moved if moved is not None else
                                      [(["conformance/scoreboard.json"], True),
                                       (["compiler/corpus/README.md"], True),
                                       (["compiler/corpus/floor.tsv"], False)])
        return code, notes

    def test_a_push_master_takes_lands_and_opens_nothing(self):
        shell = Shell(push_master=(0, ""))
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 0)
        self.assertEqual(notes, ["pushed to master (012345678)"])
        self.assertEqual(shell.ran("gh"), [], "a landed push must not call GitHub")
        self.assertFalse(shell.pushed("capy/derive"), "a landed push must not touch the branch")

    def test_a_refused_push_opens_exactly_one_pull_request(self):
        refusal = ("remote: error: GH006: Protected branch update failed for refs/heads/master.\n"
                   "remote: - 2 of 2 required status checks are expected.\n")
        shell = Shell(push_master=(1, refusal))
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 0, notes)
        creates = shell.ran("gh", "pr", "create")
        self.assertEqual(len(creates), 1, creates)
        pushes = shell.pushed("capy/derive", force=True)
        self.assertEqual(len(pushes), 1, shell.calls)
        # It replaces the branch by design (the base is the tree this run measured), and
        # the only licence it takes for that is a lease on the sha it just read: an
        # unleased force is how one run loses another's commit.
        self.assertTrue(any("--force-with-lease=capy/derive:" in part for part in pushes[0]),
                        "the branch was replaced without a lease on the sha read from origin")
        self.assertTrue(any(note.startswith("opened PR #41") for note in notes), notes)
        self.assertFalse(any(note.startswith("pushed to master") for note in notes),
                         "a refused push must never read as landed")
        self.assertIn("GH006", notes[0], "the summary has to say why master refused it")
        self.assertIn("--body", creates[0])
        self.assertTrue(any("https://example/run/1" in part for part in creates[0]),
                        "the pull request names the run that produced the numbers")

    def test_an_open_derive_pull_request_is_updated_not_duplicated(self):
        shell = Shell(push_master=(1, "GH006"), existing_pr="41\n")
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 0, notes)
        self.assertEqual(shell.ran("gh", "pr", "create"), [], "a second PR is the bug this guards")
        self.assertEqual(len(shell.ran("gh", "pr", "comment")), 1)
        self.assertTrue(any(note.startswith("updated PR #41") for note in notes), notes)

    def test_an_open_cut_master_has_not_overtaken_is_not_superseded(self):
        """The race that turned six merges into six hours: a cut is not published over a gate.

        The pull request's `busty` run is keyed on the ref, so the cut that arrives while
        the previous gate is still queued *cancels* it — measured on #1390 on 18 Dec, whose
        three cuts each evicted the gate before it, so the head a person was asked to merge
        carried no `selftest` row and merged with the required checks pending. While master
        has not moved the record says nothing the open cut does not, so nothing is published.
        """
        shell = Shell(push_master=(1, "GH006"),
                      open_pr='[{"number": 1390, "headRefOid": "aaaabbbbccccddddeeee"}]',
                      checks='[{"name": "selftest", "state": "PENDING"}, {"name": "build", "state": "SUCCESS"}]',
                      pr_parent="fedcba9876543210")
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 0, notes)
        self.assertEqual(shell.pushed("capy/derive"), [], "a gated cut was superseded by this run")
        self.assertEqual(shell.ran("gh", "pr", "create"), [])
        self.assertEqual(shell.ran("gh", "pr", "close"), [])
        self.assertTrue(any(note.startswith("PR #1390 is the record's target") for note in notes), notes)
        self.assertTrue(any("selftest PENDING" in note for note in notes),
                        "the line has to say what the gate on that head has done: %s" % notes)

    def test_an_open_cut_master_has_overtaken_is_closed_before_the_new_one(self):
        """A cut describing a tree nobody is on is not a target: it is closed first."""
        shell = Shell(push_master=(1, "GH006"),
                      open_pr='[{"number": 1390, "headRefOid": "aaaabbbbccccddddeeee"}]',
                      pr_parent="0000000000000000")
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 0, notes)
        closes = shell.ran("gh", "pr", "close")
        self.assertEqual(len(closes), 1, shell.calls)
        self.assertIn("1390", closes[0])
        self.assertTrue(any(note.startswith("closed PR #1390") for note in notes), notes)
        self.assertEqual(len(shell.pushed("capy/derive", force=True)), 1,
                         "the new cut is the target once the old one is closed")
        self.assertEqual(len(shell.ran("gh", "pr", "create")), 1)

    def test_a_state_it_cannot_read_does_not_withhold_the_cut(self):
        """No `gh`, no token, no JSON: publishing is the safer failure, not skipping."""
        shell = Shell(push_master=(1, "GH006"), open_pr="not json at all\n")
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 0, notes)
        self.assertEqual(len(shell.pushed("capy/derive", force=True)), 1)
        self.assertEqual(len(shell.ran("gh", "pr", "create")), 1)

    def test_the_branch_is_based_on_the_tree_that_was_measured(self):
        """The base of the writer's branch is the commit it measured, not its own last tip.

        Basing it on `origin/capy/derive` kept a base master had long moved past, so any
        landing that touched `compiler/corpus/floor.tsv` or the corpus page made the pull
        request read CONFLICTING while its numbers were this run's own. The push replaces
        the branch, so it is leased to the sha read from origin in this run.
        """
        shell = Shell(push_master=(1, "GH006"), ls_remote="feedfacecafe")
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 0, notes)
        self.assertEqual(shell.ran("git", "checkout", "-B", "capy/derive", "0123456789abcdef"),
                         [["git", "checkout", "-B", "capy/derive", "0123456789abcdef"]],
                         "the branch is not checked out at the sha this run committed")
        pushes = shell.pushed("capy/derive", force=True)
        self.assertEqual(len(pushes), 1, shell.calls)
        self.assertIn("0123456789abcdef:refs/heads/capy/derive", pushes[0],
                      "the push does not name the commit it wants on the branch")
        self.assertIn("--force-with-lease=capy/derive:feedfacecafe", pushes[0],
                      "the replacement is not leased to the sha this run read from origin")
        self.assertFalse(shell.pushed("capy/derive", force=False),
                         "an unleased push can lose a commit another run made")

    def test_a_branch_that_cannot_be_pinned_is_refused(self):
        """A lease that cannot be read is not a licence to force: refuse and say why."""
        shell = Shell(push_master=(1, "GH006"), ls_remote=None)
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 2, notes)
        self.assertTrue(any("cannot read capy/derive on origin" in line for line in notes), notes)
        self.assertEqual(shell.pushed("capy/derive", force=True), [],
                         "a branch whose sha could not be read was replaced anyway")

    def test_the_body_says_what_is_the_writer_s_and_what_is_not(self):
        """The merge is the writer's now, and the body says both halves of that.

        It was a person's by design until 19 Dec, when a person's median 98.6 minutes
        between this pull request opening and being merged was measured as the largest
        single term in the record's lag. A reader who expects the writer to force a merge,
        or to lower a rung nobody recorded, reads the design as unfinished — so the pull
        request says what makes the merge safe and what stays a decision. The absence is
        part of it: a body still saying the merge is a person's would send a reviewer to
        wait for a landing that already happened.
        """
        body = derive_publish.body_of("https://example/run/1", "2a14b1eb5aaaaaaaaaaaaaaaaaaa")
        self.assertIn("https://example/run/1", body)
        self.assertIn("`2a14b1eb5`", body)
        self.assertIn("ordinary landing of a measurement", body)
        self.assertIn("**This merge used to be a person's", body)
        self.assertIn("`CLEAN`", body, "the body does not say what makes the merge a landing")
        self.assertIn("`--match-head-commit`", body)
        self.assertNotIn("Two things stay a person's", body)
        self.assertIn("compiler/corpus/retirements.tsv", body,
                      "the body does not say a floor that must fall needs a record")
        self.assertIn("**A floor that must fall**", body)

    def test_a_self_built_tree_claims_no_verdict(self):
        """When the run that would have handed a build over was cancelled, the writer
        compiles the tree and measures it — and says that no gate verdict came with the
        numbers. A refresh is a measurement, not a certificate."""
        body = derive_publish.body_of("https://example/run/1", "2a14b1eb5aaaaaaaaaaaaaaaaaaa",
                                     built="self")
        self.assertIn("built `bustc` for this tree itself", body)
        self.assertIn("**No `selftest` verdict came with this measurement**", body)
        self.assertNotIn("whose `selftest` passed", body,
                         "a self-built tree claims a gate it never ran")

    def test_an_artifact_without_a_concluded_gate_says_so(self):
        body = derive_publish.body_of("https://example/run/1", "2a14b1eb5aaaaaaaaaaaaaaaaaaa",
                                     verdict="cancelled")
        self.assertIn("its `selftest` never concluded", body)
        self.assertIn("**no gate verdict came with these numbers**", body)
        self.assertNotIn("whose `selftest` passed", body)

    def test_a_push_that_is_only_behind_master_is_retried_against_a_fresh_master(self):
        """The race, not the door.

        A measurement takes ten minutes and master takes landings the whole time, so
        `non-fast-forward` is the ordinary answer to this push: the commit is behind, not
        refused. One fetch, one rebase of the run's own commit onto the master as it now
        stands, and the question asked again — which is also what tells the two refusals
        apart for the next reader, because a `GITHUB_TOKEN` on a protected branch answers
        `GH006` whether or not it is behind.
        """
        behind = ("To https://github.com/kridaydave/bustycom\n"
                  " ! [rejected]        HEAD -> master (non-fast-forward)\n"
                  "hint: Updates were rejected because a pushed branch tip is behind its remote\n")
        shell = Shell(push_master=[(1, behind), (0, "")])
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 0, notes)
        self.assertTrue(any("master moved during this measurement" in note for note in notes), notes)
        self.assertTrue(any(note.startswith("pushed to master") and "on one retry" in note
                            for note in notes), notes)
        self.assertEqual(len(shell.ran("git", "fetch")), 1, "the retry did not refresh master")
        rebases = [call for call in shell.ran("git", "rebase") if call[2:4] == ["--onto", "origin/master"]]
        self.assertEqual(len(rebases), 1, "the commit was not re-applied on the master as it stood")
        self.assertEqual(rebases[0][-2:], ["HEAD^", "HEAD"],
                         "the rebase is not the run's own commit and nothing under it")
        self.assertEqual(shell.pushes, 2, "the push was not asked a second time")
        self.assertEqual(shell.ran("gh", "pr", "create"), [],
                         "a retry that landed still opened a pull request")

    def test_a_protected_branch_refusal_is_not_a_race_and_is_not_retried(self):
        shell = Shell(push_master=(1, "remote: error: GH006: Protected branch update failed\n"))
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 0, notes)
        self.assertEqual(shell.ran("git", "rebase"), [],
                         "a protected branch was re-stacked as if master had merely moved")
        self.assertEqual(shell.pushes, 1, "the door that cannot open was knocked on twice")

    def test_a_retry_that_is_refused_too_takes_the_pull_request_door(self):
        behind = " ! [rejected]        HEAD -> master (non-fast-forward)\n"
        shell = Shell(push_master=[(1, behind),
                                   (1, "remote: error: GH006: 2 of 2 required status checks are expected.\n")])
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 0, notes)
        self.assertTrue(any("refused the retry too" in note and "GH006" in note for note in notes), notes)
        self.assertEqual(len(shell.ran("gh", "pr", "create")), 1, "nothing landed and nothing opened")
        self.assertFalse(any(note.startswith("pushed to master") for note in notes), notes)

    def test_a_commit_that_does_not_re_apply_takes_the_pull_request_door(self):
        """A conflict is a landing that carried these same five files, and there is nothing
        honest to resolve there: the push is not retried on a tree nobody wrote."""
        behind = " ! [rejected]        HEAD -> master (non-fast-forward)\n"
        shell = Shell(push_master=[(1, behind), (0, "")],
                      rebase=(1, "CONFLICT (content): Merge conflict in conformance/floor.json\n"))
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 0, notes)
        self.assertTrue(any("does not re-apply" in note for note in notes), notes)
        self.assertEqual(shell.pushes, 1, "a commit that did not re-apply was pushed anyway")
        self.assertEqual(len(shell.ran("git", "rebase", "--abort")), 1,
                         "a half-finished rebase was left in the checkout")
        self.assertEqual(len(shell.ran("gh", "pr", "create")), 1)

    def test_the_body_says_which_master_the_commit_was_re_applied_on(self):
        """The base of the branch is no longer the tree that was measured, and the body is
        where a reader goes to find out which tree the numbers describe."""
        body = derive_publish.body_of("https://example/run/1", "2a14b1eb5aaaaaaaaaaaaaaaaaaa",
                                      measured="2a14b1eb5aaaaaaaaaaaaaaaaaaa",
                                      base="0ddba11c0ffee00000000000000000000000")
        self.assertIn("master moved while they were being taken", body)
        self.assertIn("the base of this branch", body)
        self.assertNotIn("and that commit is the base of this branch", body)

    def test_an_admitted_failure_says_the_tree_did_not_pass(self):
        """The writer measured a tree whose `selftest` failed on the record it rewrites.
        That is not a certificate, and the body has to say which of the two it is."""
        body = derive_publish.body_of("https://example/run/1", "2a14b1eb5aaaaaaaaaaaaaaaaaaa",
                                      verdict="failure")
        self.assertIn("that run's `selftest` failed", body)
        self.assertIn("**no gate verdict came with these numbers**", body)
        self.assertNotIn("whose `selftest` passed", body)
        self.assertNotIn("never concluded", body,
                         "an admitted failure is said to have been cancelled")

    def test_a_tree_admitted_without_its_record_says_which_gate_admitted_it(self):
        """The conformance lane never ran, so the admitting evidence is the writer's own
        gate on the tree it was handed — and the body must not claim a record was read."""
        body = derive_publish.body_of("https://example/run/1", "2a14b1eb5aaaaaaaaaaaaaaaaaaa",
                                      verdict="unrecorded")
        self.assertIn("without writing a conformance record", body)
        self.assertIn("`check_derived.py --writer-input`", body)
        self.assertIn("**no gate verdict came with these numbers**", body)
        self.assertNotIn("by reading the lane's own record", body,
                         "a tree with no record is said to have been admitted on one")
        self.assertNotIn("whose `selftest` passed", body)

    def test_the_row_names_the_path_the_binary_came_by(self):
        """The job summary is where a reader looks first, so the exceptional path is named
        there and not only in the body nobody opens on a green run."""
        shell = Shell(push_master=(0, ""))
        notes = []
        derive_publish.publish(shell, notes.append, run_url="https://example/run/1",
                               root=self.tree.name, built="self",
                               moved=[(["conformance/scoreboard.json"], True)])
        self.assertIn("measured with a build made here", notes[0], notes)
        self.assertIn("pushed to master", notes[-1], notes)

        notes = []
        derive_publish.publish(Shell(push_master=(0, "")), notes.append,
                               run_url="https://example/run/1", root=self.tree.name,
                               verdict="cancelled",
                               moved=[(["conformance/scoreboard.json"], True)])
        self.assertIn("no verdict inherited", notes[0], notes)

    def test_a_promoted_case_is_committed_with_the_five(self):
        """A row the compiler outgrew is a `pass` row now, and the commit that raises
        `min_passed` over it is the same commit that says so in the case's header -- so the
        landing has to carry the case file, not only the five."""
        shell = Shell(status=" M conformance/scoreboard.json\n M conformance/corpus/crate/x.rs\n")
        notes = []
        code = derive_publish.publish(shell, notes.append, run_url="https://example/run/1",
                                      root=self.tree.name,
                                      moved=[(["conformance/scoreboard.json"], True)],
                                      promoted=["conformance/corpus/crate/x.rs"])
        self.assertEqual(code, 0, notes)
        self.assertTrue(any("promoted 1 row(s) the compiler outgrew: conformance/corpus/crate/x.rs" in n
                            for n in notes), notes)
        added = [call for call in shell.calls if call[:2] == ["git", "add"]]
        self.assertTrue(added and "conformance/corpus/crate/x.rs" in added[-1], added)
        pushed = shell.pushed("capy/derive", force=True) or shell.ran("git", "push")
        self.assertTrue(pushed, "a promotion with a moved scoreboard did not land")

    def test_the_promotion_record_travels_with_the_case(self):
        """The row that explains a promoted header is written on master, with the case."""
        shell = Shell(status=" M conformance/scoreboard.json\n"
                             " M compiler/corpus/promotions.tsv\n"
                             " M conformance/corpus/crate/x.rs\n")
        notes = []
        code = derive_publish.publish(shell, notes.append, run_url="https://example/run/1",
                                      root=self.tree.name,
                                      moved=[(["conformance/scoreboard.json"], True)],
                                      promoted=["conformance/corpus/crate/x.rs"])
        self.assertEqual(code, 0, notes)
        added = [call for call in shell.calls if call[:2] == ["git", "add"]]
        self.assertTrue(added, "nothing was staged")
        for path in ("compiler/corpus/promotions.tsv", "conformance/corpus/crate/x.rs"):
            self.assertIn(path, added[-1], "a promotion did not stage %s: %s" % (path, added[-1]))

    def test_no_record_without_a_promotion(self):
        shell = Shell()
        derive_publish.publish(shell, lambda line: None, run_url="https://example/run/1",
                               root=self.tree.name,
                               moved=[(["conformance/scoreboard.json"], True)])
        added = [call for call in shell.calls if call[:2] == ["git", "add"]]
        self.assertTrue(added, "nothing was staged")
        self.assertNotIn("compiler/corpus/promotions.tsv", added[-1],
                         "an ordinary refresh touched the promotion record")

    def test_the_body_names_what_was_promoted(self):
        body = derive_publish.body_of("https://example/run/1", "2a14b1eb5aaaaaaaaaaaaaaaaaaa",
                                      promoted=["conformance/corpus/crate/x.rs"])
        self.assertIn("It also promoted 1 row(s)", body)
        self.assertIn("`conformance/corpus/crate/x.rs`", body)
        self.assertIn("raised `min_passed`", body)
        self.assertNotIn("promoted", derive_publish.body_of("https://example/run/1",
                                                           "2a14b1eb5aaaaaaaaaaaaaaaaaaa"))

    def test_the_updated_pull_request_is_told_what_was_retired(self):
        """Both doors pass the lists, and that is not the same statement as `body_of` does it.

        The comment on an existing pull request is the ordinary door -- a landing night
        opens one `capy/derive` and every later run comments on it -- and it was the one
        call that forgot. Run 49864522176 retired `crate/enum_variant_payload.rs` from
        master's floor and the pull request it updated said nothing about it, while the
        job summary, which reads the same argument, did.
        """
        shell = Shell(push_master=(1, "GH006"), existing_pr="41\n")
        notes = []
        code = derive_publish.publish(shell, notes.append, run_url="https://example/run/1",
                                      root=self.tree.name,
                                      moved=[(["conformance/scoreboard.json"], True)],
                                      retired=["refused_exempt: conformance/corpus/crate/x.rs"])
        self.assertEqual(code, 0, notes)
        comment = shell.ran("gh", "pr", "comment")
        self.assertEqual(len(comment), 1, notes)
        self.assertIn("It also retired 1 stale exemption(s)", comment[0][-1])

    def test_a_newly_opened_pull_request_is_told_what_was_promoted(self):
        """The create door dropped `promoted` while the update door carried it."""
        shell = Shell(push_master=(1, "GH006"), existing_pr="")
        notes = []
        code = derive_publish.publish(shell, notes.append, run_url="https://example/run/1",
                                      root=self.tree.name,
                                      moved=[(["conformance/scoreboard.json"], True)],
                                      promoted=["conformance/corpus/crate/x.rs"])
        self.assertEqual(code, 0, notes)
        opened = shell.ran("gh", "pr", "create")
        self.assertEqual(len(opened), 1, notes)
        self.assertIn("It also promoted 1 row(s)", opened[0][-1])

    def test_the_body_names_what_was_retired(self):
        body = derive_publish.body_of("https://example/run/1", "2a14b1eb5aaaaaaaaaaaaaaaaaaa",
                                      retired=["refused_exempt: conformance/corpus/crate/x.rs"])
        self.assertIn("It also retired 1 stale exemption(s)", body)
        self.assertIn("`refused_exempt: conformance/corpus/crate/x.rs`", body)
        self.assertNotIn("retired", derive_publish.body_of("https://example/run/1",
                                                           "2a14b1eb5aaaaaaaaaaaaaaaaaaa"))

    def test_nothing_moved_commits_nothing_and_opens_nothing(self):
        shell = Shell(status="")
        code, notes = self.run_publish(shell, moved=[(["conformance/scoreboard.json"], False)])
        self.assertEqual(code, 0)
        self.assertEqual(notes, ["nothing moved: master is what this run measured"])
        self.assertEqual(shell.ran("git", "commit"), [])
        self.assertEqual(shell.ran("git", "push"), [])
        self.assertEqual(shell.ran("gh"), [])

    def test_a_group_that_did_not_move_is_reverted(self):
        shell = Shell(status="")
        self.run_publish(shell, moved=[(["conformance/scoreboard.json"], True),
                                       (["compiler/corpus/floor.tsv"], False)])
        self.assertTrue(shell.ran("git", "checkout", "--", "compiler/corpus/floor.tsv"))
        self.assertFalse(shell.ran("git", "checkout", "--", "conformance/scoreboard.json"))

    def test_status_asks_only_about_the_publishers_files(self):
        # Untracked scratch in a shared workspace is not this run's measurement; asking
        # about the whole tree made a clean landing look like a change to commit.
        #
        # The sixth is the crate census's floor, raised from the `census` lane's artifact
        # for this landing and never from a number typed here, so it is the publisher's
        # like the other five and is the only set this commit may reach.
        shell = Shell(push_master=(1, "GH006"))
        self.run_publish(shell)
        asked = shell.ran("git", "status")
        self.assertTrue(asked, "the script must ask git what moved")
        for argv in asked:
            self.assertEqual(argv[3], "--")
            self.assertEqual(sorted(argv[4:]),
                             sorted(["README.md", "compiler/corpus/README.md",
                                     "compiler/corpus/floor.tsv", "conformance/floor.json",
                                     "conformance/scoreboard.json", "distance/floor.json"]), argv)

    def test_an_empty_read_is_a_failure_and_writes_nothing(self):
        # A `git show` that answers with nothing must never become a committed
        # artifact: writing it back over the file is how a branch lands an emptied
        # scoreboard and the nine derived-gate tests behind it fail.
        class Empty(Shell):
            def __call__(self, argv):
                if argv[:2] == ["git", "show"]:
                    self.calls.append(argv)
                    return 0, ""
                return Shell.__call__(self, argv)

        shell = Empty(push_master=(1, "GH006"))
        before = {path: self.tree_file(path) for path in derive_publish.FILES}
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 2, notes)
        self.assertTrue(any("came back empty" in note for note in notes), notes)
        self.assertEqual(shell.ran("gh"), [], "nothing found, so nothing to open")
        after = {path: self.tree_file(path) for path in derive_publish.FILES}
        self.assertEqual(before, after, "a refused read must leave every artifact as it was")

    def test_a_read_that_is_not_json_is_a_failure(self):
        class Truncated(Shell):
            def __call__(self, argv):
                if argv[:2] == ["git", "show"]:
                    self.calls.append(argv)
                    return 0, '{"cases": [1, 2'
                return Shell.__call__(self, argv)

        shell = Truncated(push_master=(1, "GH006"))
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 2, notes)
        self.assertTrue(any("is not JSON" in note for note in notes), notes)

    def test_the_fallback_writes_only_inside_the_tree_it_is_given(self):
        shell = Shell(push_master=(1, "GH006"))
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 0, notes)
        for path in derive_publish.FILES:
            self.assertEqual(self.tree_file(path), "{}", "%s is the fallback's own copy" % path)

    def test_the_fallback_failing_is_not_a_success(self):
        shell = Shell(push_master=(1, "GH006"), pr_create=(1, "gh: not authenticated"))
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 2, "a run that landed nothing must not exit 0")
        self.assertTrue(any(note.startswith("::error::") for note in notes), notes)
        self.assertFalse(any(note.startswith("opened PR") or note.startswith("pushed to master")
                             for note in notes), notes)

    def test_a_push_that_claims_success_but_did_not_land_is_a_failure(self):
        shell = Shell(push_master=(0, ""), ls_remote="somethingelse")
        code, notes = self.run_publish(shell)
        self.assertEqual(code, 2)
        self.assertTrue(any("master is not this commit" in note for note in notes), notes)


if __name__ == "__main__":
    unittest.main()
