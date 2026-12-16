#!/usr/bin/env python3
"""A pull request is judged against the base its merge ref was built on.

The conformance gate reads the floor and the scoreboard out of master rather than out
of the branch's own tree, and master is a moving target in a repository that lands
every few minutes. `--gate` used to read `origin/master` unconditionally, so a head
whose base was fixed in its checkout was judged against whatever master the lane's
fetch found: a case master landed after the merge ref was built is a case this tree
does not hold, and `record_covers_corpus` reported it as a case *deleted* —

    the corpus at conformance/corpus holds 1931 cases and conformance/scoreboard.json
    on origin/master records 1933 rows ... a case was deleted while the record that
    counts it stayed

— on branches that had deleted nothing (#1033 twice, #890 and #1112 in one hour, 16 Dec).
The mirror case is a record that trails the corpus being read as master's on a head
that is not master. Both are one mistake: the revision the gate reads is not the
revision the run is about. `HEAD^1` of a merge ref is that revision exactly, and this
file holds the gate to it in both directions — and holds it to `origin/master` again
on a push to master, where a record behind the corpus is a writer that has not run and
that check must keep firing.

The fixture is a real git repository with a real history (a base, a branch that adds a
case, master that adds another, the merge ref GitHub would build, and a master commit
whose tree is byte-identical to that merge ref), and the gate is run as a subprocess
over fabricated shard records, so nothing here compiles a corpus and the verdict is
still the whole `--gate` path rather than one function of it.

  ./scripts/test_conformance_base.py       # unittest, exit 1 when a claim breaks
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

import conformance as cf  # noqa: E402

FLOOR = {"min_cases": 2, "min_passed": 2}
# The reference this fixture's record names. The gate compares the record's rustc
# against the run's, so a record written by one and measured by another fails for a
# reason that is not the one under test.
RUSTC = "rustc 1.99.0"


def case_text(stdout):
    return ('// kind = "pass"\n// stdout = %s\n// exit = 0\n//\n// a case\n// ---\nfn main() {}\n'
            % json.dumps(stdout))


class Fixture:
    """One repository with the states a pull request and a push run are judged in.

    `base` is the master the head branched from and the first parent of `merge`;
    `live` is master after it landed one more case, which is what `origin/master`
    points at while the pull request's lane runs; `merge` is the merge ref (base then
    head); `push` is a master commit whose tree is `merge`'s, so the same bytes can be
    judged as a landing.
    """

    def __init__(self):
        self.root = tempfile.mkdtemp(prefix="conformance-base-")
        os.makedirs(os.path.join(self.root, "scripts"))
        # The script under test, and the `harness` package it imports: symlinked so
        # this fixture cannot drift from the tree it is testing, and so `ROOT` inside
        # the script is this repository rather than the workspace.
        os.symlink(os.path.join(ROOT, "scripts", "conformance.py"),
                   os.path.join(self.root, "scripts", "conformance.py"))
        os.symlink(os.path.join(ROOT, "harness"), os.path.join(self.root, "harness"))
        self.git("init", "-q", ".")
        self.git("config", "user.name", "fixture")
        self.git("config", "user.email", "fixture@example.invalid")
        self.git("checkout", "-q", "-B", "master")

        self.write_cases({"one": "1\n", "two": "2\n"})
        self.write_metadata()
        self.commit("base")
        self.base = self.rev("HEAD")

        self.git("checkout", "-q", "-b", "head")
        self.write_cases({"three": "3\n"})
        self.commit("the pull request's case")
        head = self.rev("HEAD")

        self.git("checkout", "-q", "master")
        self.write_cases({"four": "4\n"})
        self.write_metadata()
        self.commit("master lands a case and records it")
        self.live = self.rev("HEAD")

        # The merge ref, built the way GitHub builds one: base first, head second.
        self.merge = self.git("commit-tree", "-p", self.base, "-p", head, "-m", "merge ref",
                              self.rev("head^{tree}")).strip()
        # A master commit holding that same tree, so the pair below is one tree judged
        # two ways rather than two trees.
        self.push = self.git("commit-tree", "-p", self.live, "-m", "the same tree on master",
                             self.rev(self.merge + "^{tree}")).strip()

    def cleanup(self):
        shutil.rmtree(self.root, ignore_errors=True)

    def git(self, *args):
        done = subprocess.run(["git"] + list(args), cwd=self.root, capture_output=True, text=True)
        if done.returncode != 0:
            raise AssertionError("git %s: %s" % (" ".join(args), done.stderr.strip()))
        return done.stdout

    def rev(self, name):
        return self.git("rev-parse", name).strip()

    def write_cases(self, extra):
        directory = os.path.join(self.root, "conformance", "corpus", "expr")
        os.makedirs(directory, exist_ok=True)
        for name, stdout in extra.items():
            with open(os.path.join(directory, name + ".rs"), "w", encoding="utf-8") as f:
                f.write(case_text(stdout))

    def corpus(self):
        """The corpus as the tool reads it: the case paths a row is named after and
        the subject digest the shard record's `subject` must carry."""
        done = subprocess.run(
            [sys.executable, "-c",
             "import json, sys; sys.path.insert(0, 'scripts'); import conformance as cf; "
             "cases, digest = cf.load_corpus('conformance/corpus'); "
             "print(json.dumps({'sha256': digest, 'cases': sorted(c['path'] for c in cases)}))"],
            cwd=self.root, capture_output=True, text=True)
        if done.returncode != 0:
            raise AssertionError("reading the fixture corpus: %s" % done.stderr.strip())
        return json.loads(done.stdout)

    def write_metadata(self):
        """The floor, and a scoreboard recording every case this tree holds."""
        corpus = self.corpus()
        rows = [{"case": path, "category": "expr", "kind": "pass", "verdict": "passed",
                 "rustc": {"status": "ok"}, "busty": {"status": "ok"}}
                for path in corpus["cases"]]
        record = {"tool": "conformance", "interface": "gate",
                  "subject": {"corpus": "conformance/corpus", "cases": len(rows),
                              "sha256": corpus["sha256"]},
                  "compilers": {"rustc": RUSTC, "bustc": "bustc 0.1.0"},
                  "binary": {"md5": "0" * 32, "path": "compiler/target/debug/bustc",
                             "written": "2026-12-16T00:00:00Z"},
                  "host": {}, "measured_at": "2026-12-16T00:00:00Z", "run_s": 1.0,
                  "totals": cf.derive_totals(rows), "categories": cf.derive_categories(rows),
                  "cases": rows, "notes": [],
                  "gate": dict(FLOOR, ok=True, reasons=[], failed_exempt=[])}
        for path, body in (("conformance/floor.json", FLOOR), ("conformance/scoreboard.json", record)):
            with open(os.path.join(self.root, path), "w", encoding="utf-8") as f:
                json.dump(body, f, indent=1)

    def commit(self, message):
        self.git("add", "-A", "conformance")
        self.git("commit", "-q", "-m", message)

    def checkout(self, name, origin_master):
        """This checkout's HEAD, and what `origin/master` points at while it runs."""
        self.git("checkout", "-q", name)
        self.git("update-ref", "refs/remotes/origin/master", origin_master)

    def shard(self):
        """A `--shard 0/1` record of this tree, as the lane's own shard would write.

        The gate is decided on records that carry no rung (`--gate --union`), which is
        what lets this test exercise the whole gate — record, floor, row set, the
        branch-or-master rule — without compiling a corpus.
        """
        corpus = self.corpus()
        rows = [{"case": path, "category": "expr", "kind": "pass", "verdict": "passed",
                 "rustc": {"status": "ok"}, "busty": {"status": "ok"}}
                for path in corpus["cases"]]
        record = {"tool": "conformance", "interface": "gate",
                  "subject": {"corpus": "conformance/corpus", "cases": len(rows),
                              "sha256": corpus["sha256"]},
                  "compilers": {"rustc": RUSTC, "bustc": "bustc 0.1.0"},
                  "binary": {"md5": "0" * 32, "path": "compiler/target/debug/bustc",
                             "written": "2026-12-16T00:00:00Z"},
                  "host": {}, "measured_at": "2026-12-16T00:00:00Z", "run_s": 1.0,
                  "totals": cf.derive_totals(rows), "categories": cf.derive_categories(rows),
                  "cases": rows, "notes": [],
                  "shard": {"index": 0, "count": 1, "cases": len(rows), "categories": ["expr"]}}
        path = os.path.join(self.root, "shard-0.json")
        with open(path, "w", encoding="utf-8") as f:
            json.dump(record, f, indent=1)
        return "shard-0.json"

    def gate(self, *args):
        done = subprocess.run([sys.executable, "scripts/conformance.py", "--gate", "--union",
                               self.shard(), "--text"] + list(args),
                              cwd=self.root, capture_output=True, text=True)
        return done.returncode, done.stdout + done.stderr


class PinnedBase(unittest.TestCase):
    def setUp(self):
        self.fixture = Fixture()
        self.addCleanup(self.fixture.cleanup)

    def test_a_pull_request_is_judged_against_the_base_its_merge_ref_was_built_on(self):
        f = self.fixture
        f.checkout(f.merge, f.live)
        # The base is fixed in this checkout and master has moved past it: this is
        # exactly the window the lane runs in.
        self.assertNotEqual(f.base, f.live)
        self.assertEqual(cf.judged_master_ref(root=f.root), f.base)
        code, out = f.gate()
        self.assertEqual(code, 0, out)
        self.assertIn("ok", out)
        # The case master landed after the merge ref was built is the writer's row on
        # this head, not a case this tree deleted.
        self.assertIn("three.rs", out)
        self.assertNotIn("four.rs", out)
        # The verdict says which revision it belongs to, so a base that moved under a
        # lane is visible in the record the lane uploads.
        self.assertIn("base: %s — the floor and scoreboard this verdict was judged against" % f.base, out)

    def test_naming_the_live_tip_still_refuses_that_tree(self):
        """The falsifier: the same tree and the same record, read from live master."""
        f = self.fixture
        f.checkout(f.merge, f.live)
        code, out = f.gate("--master-ref", "origin/master")
        self.assertEqual(code, 2, out)
        self.assertIn("four.rs", out)
        self.assertIn("a case was deleted while the record that counts it stayed", out)

    def test_a_push_run_on_master_still_fails_a_record_behind_its_corpus(self):
        f = self.fixture
        f.checkout(f.push, f.push)
        self.assertEqual(f.rev("HEAD"), f.rev("refs/remotes/origin/master"))
        # One tree, two verdicts: the bytes under test are the merge ref's.
        self.assertEqual(f.rev("HEAD^{tree}"), f.rev(f.merge + "^{tree}"))
        self.assertEqual(cf.judged_master_ref(root=f.root), "origin/master")
        code, out = f.gate()
        self.assertEqual(code, 2, out)
        self.assertIn("three.rs", out)
        self.assertIn("a writer that has not run", out)
        self.assertIn("base: origin/master", out)


if __name__ == "__main__":
    unittest.main()
