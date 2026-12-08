"""The corpus page's table is rendered from the file a branch edits.

`compiler/corpus/programs.tsv` is one row per program and `merge=union`; the page's
table is that file rendered, by the scheduled writer. These tests hold the two
together: the bijection between rows and `src/bin`, a row stated twice (the shape a
union merge leaves when both sides edited one line), a region that no longer matches
its table, the mutation check that every number in the rendered block is gated, and
the corpus manifest, which must carry no `[[bin]]` table at all — the shape a union
merge of two branches' blocks leaves is two `name =` keys under one header, and it
silently loses a binary.
"""

import importlib.util
import os
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SCRIPT = os.path.join(ROOT, "scripts", "compiler_corpus.py")


def load_module():
    spec = importlib.util.spec_from_file_location("compiler_corpus", SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


corpus = load_module()


class TableTest(unittest.TestCase):
    def test_the_table_and_the_directory_agree(self):
        """A branch's mode: the rows are held to `src/bin`, the page is not held to them."""
        self.assertEqual(corpus.check(tight=False), [])

    def test_a_region_behind_its_table_is_the_writers_and_not_a_branchs(self):
        """The writer's mode fails on a stale region; a branch is where the rows come from.

        On master, after the writer has run, `check()` is empty. On a branch between
        two writer runs it holds exactly one problem — the region is one run behind
        its table — and `stale` says the same thing to a person reading the log.
        Holding the *test* to the writer's mode is what closes a branch that adds a
        program: it cannot render the page, and the writer is what renders it.
        """
        problems = corpus.check()
        if not problems:
            return
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("is not what", problems[0])
        with open(corpus.PAGE, encoding="utf-8") as f:
            page = f.read()
        self.assertTrue(corpus.stale(page, corpus.rows()))

    def test_a_program_without_a_row_fails(self):
        table = [row for row in corpus.rows() if row[0] != "p01_arithmetic"]
        problems = corpus.check(table=table)
        self.assertTrue(any("has no row for p01_arithmetic" in problem for problem in problems), problems)

    def test_a_row_without_a_program_fails(self):
        table = corpus.rows() + [("p99_invented", "a program nobody wrote")]
        problems = corpus.check(table=table)
        self.assertTrue(any("p99_invented" in problem for problem in problems), problems)

    def test_a_row_stated_twice_fails(self):
        """The shape `merge=union` leaves when both branches rewrote the same row."""
        rows = corpus.rows()
        table = rows + [rows[0]]
        problems = corpus.check(table=table)
        self.assertTrue(any("twice" in problem for problem in problems), problems)

    def test_a_region_that_is_not_its_table_fails(self):
        with open(corpus.PAGE, encoding="utf-8") as f:
            page = f.read()
        problems = corpus.check(page_text=page.replace("| `p01_arithmetic` |", "| `p01_arithmetic` | extra |", 1))
        self.assertTrue(any("does not render" in problem or "not what" in problem for problem in problems),
                        problems)

    def test_every_published_number_is_gated(self):
        with open(corpus.PAGE, encoding="utf-8") as f:
            page = f.read()
        tried = 0
        for old, moved, mutated in corpus.mutations(page, corpus.rows()):
            tried += 1
            self.assertTrue(corpus.check(mutated), "a mutation of the block passed: %s -> %s" % (old, moved))
        self.assertGreater(tried, 0, "the block publishes no number, so the check proves nothing")

    def test_write_is_the_writers(self):
        """A branch that renders the page is the copy two branches then conflict over."""
        import contextlib
        import io
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = corpus.main(["--write", "--text"])
        self.assertEqual(code, 2)
        self.assertIn("scheduled writer", out.getvalue())

class ManifestTest(unittest.TestCase):
    """`compiler/corpus/Cargo.toml` carries no `[[bin]]` table, and cannot get one back.

    It held a block per program and merged by `union`. Union merges lines, so two
    branches that each add a program wrote the same `[[bin]]` header, the header
    merged once, and both `name =` keys landed under it: one block, two programs, one
    binary never built, and a manifest that still parsed — #107 twice, #109 once.
    """

    def manifest(self, body):
        import tempfile
        directory = tempfile.mkdtemp()
        path = os.path.join(directory, "Cargo.toml")
        with open(path, "w", encoding="utf-8") as f:
            f.write(body)
        return path

    def head(self):
        with open(os.path.join(corpus.CORPUS, "Cargo.toml"), encoding="utf-8") as f:
            return f.read()

    def test_the_real_manifest_carries_no_bin_table(self):
        self.assertEqual(corpus.manifest_problems(), [])

    def test_two_names_under_one_header_fails(self):
        """The exact shape the merge leaves, and the message has to name it."""
        path = self.manifest(self.head() + '[[bin]]\nname = "p41_copy_generic"\n'
                             'path = "src/bin/p41_copy_generic.rs"\nname = "p41_fmt_drop"\n'
                             'path = "src/bin/p41_fmt_drop.rs"\n')
        problems = corpus.manifest_problems(path)
        self.assertTrue(any("one `[[bin]]` header" in problem and "2 `name =` keys" in problem
                            for problem in problems), problems)

    def test_a_union_merge_really_leaves_two_names_under_one_header(self):
        """The fixture is not invented: this is git's own union merge of two bins.

        `merge-file --union` is the driver `.gitattributes` named, and the shape it
        produces from two branches that each append a block is one `[[bin]]` header
        with both `name =` keys under it — a lost binary and no conflict.
        """
        import shutil
        import subprocess
        if shutil.which("git") is None:
            self.skipTest("git is not on PATH")
        import tempfile
        directory = tempfile.mkdtemp()
        base = os.path.join(directory, "base.toml")
        ours = os.path.join(directory, "ours.toml")
        theirs = os.path.join(directory, "theirs.toml")
        merged = os.path.join(directory, "merged.toml")
        with open(base, "w", encoding="utf-8") as f:
            f.write('[package]\nname = "corpus"\n\n')
        for path, name in ((ours, "p41_copy_generic"), (theirs, "p41_fmt_drop")):
            with open(path, "w", encoding="utf-8") as f:
                f.write('[package]\nname = "corpus"\n\n'
                        '[[bin]]\nname = "%s"\npath = "src/bin/%s.rs"\n' % (name, name))
        with open(merged, "w", encoding="utf-8") as f:
            f.write(open(ours, encoding="utf-8").read())
        result = subprocess.run(["git", "merge-file", "--union", merged, base, theirs],
                                capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        with open(merged, encoding="utf-8") as f:
            text = f.read()
        self.assertEqual(text.count("[[bin]]"), 1, text)
        self.assertEqual(text.count('name = "p41_'), 2, text)
        problems = corpus.manifest_problems(merged)
        self.assertTrue(any("one `[[bin]]` header" in problem for problem in problems), problems)

    def test_a_well_formed_bin_table_fails_too(self):
        """One name, one path, and still a finding: the table is the seam, not its shape."""
        path = self.manifest(self.head() + '[[bin]]\nname = "p99_x"\npath = "src/bin/p99_x.rs"\n')
        problems = corpus.manifest_problems(path)
        self.assertTrue(any("needs none" in problem for problem in problems), problems)

    def test_a_manifest_that_does_not_parse_fails(self):
        problems = corpus.manifest_problems(self.manifest(self.head() + "[package\n"))
        self.assertTrue(any("does not parse" in problem for problem in problems), problems)


if __name__ == "__main__":
    unittest.main()
