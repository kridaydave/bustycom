"""`experiments/pipeline/README.md` publishes a rendered block, so it is checked
like one.

The page's numbers are not typed: `experiments/pipeline/scripts/measure.py`
renders the block from `results/pipeline.json` and from the two experiments whose
rows it carries, and this test requires the README to be that render character
for character. It also requires three things the render alone cannot give:

- an edited published figure fails, one figure at a time (a block a check cannot
  see is a block it does not cover);
- perturbing an artifact value the renderer reads moves the block (a figure the
  renderer never reads cannot be re-derived from the artifact);
- every figure outside the block also appears inside it, so prose cannot carry a
  number the block does not publish.

The check lives here, in `./busty selftest`, because a check that no merge waits
on is decoration however green its logic.
"""

import importlib.util
import os
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SCRIPTS = os.path.join(ROOT, "experiments", "pipeline", "scripts")
README = os.path.join(ROOT, "experiments", "pipeline", "README.md")
ARTIFACT = os.path.join(ROOT, "experiments", "pipeline", "results", "pipeline.json")


def _load(name, filename):
    spec = importlib.util.spec_from_file_location(name, os.path.join(SCRIPTS, filename))
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


measure = _load("pipeline_measure", "measure.py")
check_render = _load("pipeline_check_render", "check_render.py")


class PipelineClaims(unittest.TestCase):
    def setUp(self):
        self.assertTrue(os.path.exists(ARTIFACT), "no committed pipeline artifact at %s" % ARTIFACT)
        self.data = check_render.read_artifact(ARTIFACT)
        self.carried = check_render.carried()
        self.assertTrue(self.data.get("rows"), "the artifact carries no measured rows")
        self.assertTrue(self.data.get("checks"), "the artifact carries no equivalence rows")

    def test_the_block_is_what_the_artifact_renders(self):
        self.assertEqual(check_render.compare(README, self.data, self.carried), [])

    def test_every_figure_outside_the_block_is_inside_it(self):
        self.assertEqual(check_render.outside_figures(README, self.data, self.carried), [])

    def test_one_edited_figure_fails_the_check(self):
        text = open(README).read()
        body = measure.block_body(text)
        self.assertIsNotNone(body, "the README carries no pipeline:claims block")
        figures = check_render.figures(body)
        self.assertTrue(figures, "the block publishes no figures, so nothing is checked")
        for figure in figures:
            moved = ("0" if figure != "0" else "1").rjust(len(figure), "9")
            edited = text.replace(figure, moved, 1)
            self.assertNotEqual(edited, text, figure)
            path = os.path.join("/tmp", "pipeline-mutated-%s.md" % os.getpid())
            with open(path, "w") as f:
                f.write(edited)
            try:
                self.assertTrue(check_render.compare(path, self.data, self.carried),
                                "an edited %r passed the check" % figure)
            finally:
                os.unlink(path)

    def test_an_artifact_value_the_renderer_reads_moves_the_block(self):
        self.assertEqual(check_render.mutate_artifact(self.data, self.carried), [])

    def test_the_gates_are_green_in_the_committed_artifact(self):
        for row in self.data["checks"]:
            for field in ("store_digest_equal", "store_audited_equal",
                          "bundle_digest_equal", "verify_ok", "same_functions",
                          "same_rows", "same_objects"):
                self.assertIs(row.get(field), True, "%s: %s" % (row.get("tier"), field))
            self.assertTrue(row.get("items"), "%s: the equivalence bundle has no items"
                            % row.get("tier"))
        verdict = self.data.get("verdict") or {}
        self.assertTrue(verdict.get("ok"), verdict.get("problems"))


if __name__ == "__main__":
    unittest.main()
