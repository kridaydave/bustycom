"""The corpus page's table is rendered from the file a branch edits.

`compiler/corpus/programs.tsv` is one row per program and `merge=union`; the page's
table is that file rendered, by the scheduled writer. These tests hold the two
together: the bijection between rows and `src/bin`, a row stated twice (the shape a
union merge leaves when both sides edited one line), a region that no longer matches
its table, and the mutation check that every number in the rendered block is gated.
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
        self.assertEqual(corpus.check(), [])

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


if __name__ == "__main__":
    unittest.main()
