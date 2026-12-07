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
ROOT_README = os.path.join(ROOT, "README.md")


def _load(name, filename):
    spec = importlib.util.spec_from_file_location(name, os.path.join(SCRIPTS, filename))
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


measure = _load("pipeline_measure", "measure.py")
check_render = _load("pipeline_check_render", "check_render.py")


# A range separator may be a hyphen, an en dash or an em dash: the number is the
# claim, the punctuation is not, and the page is free to spell it any of the three.
_DEAD_DASHES = str.maketrans({chr(0x2013): "-", chr(0x2014): "-", chr(0x2212): "-"})


def by_value(text):
    """Whitespace collapsed and every dash normalised, for comparing two writings."""
    return " ".join(text.translate(_DEAD_DASHES).split())


def root_budget_problems(text, data):
    """The repo README's two budget bullets are a third publication of these
    figures, and no other check reads them. They are derived here the same way."""
    rung = next(r for r in data["summary"]["per_rung"] if r["lines"] == 1000000)
    join = rung["arms"]["join"]
    fresh = rung["arms"]["join-fresh"]
    join_mb = round(join["composed_mib"] * measure.MB_PER_MIB, 2)
    fresh_mb = round(fresh["composed_mib"] * measure.MB_PER_MIB, 2)
    ingest_mb = round(join["ingest_mib"] * measure.MB_PER_MIB, 2)
    # A row that lands under the target is printed as under, not as a negative over:
    # the sign is the claim, and "-10.40 MB over" reads as the opposite of what it is.
    over = join_mb - measure.TARGET_MB
    under = measure.TARGET_MB - fresh_mb
    want = ["**%.2f MB**" % join_mb, "**%.2f MB**" % fresh_mb,
            "**%.2f MB over and %.2f MB under**" % (over, under),
            "ingest+lower alone is %.2f MB" % ingest_mb]
    seen = by_value(text)
    return [w for w in want if by_value(w) not in seen]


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
        # check_render.mutate edits each published figure inside the block, one at
        # a time, and requires every edit to break the comparison.
        self.assertEqual(check_render.mutate(README, self.data, self.carried), [])
        text = check_render.read_text(README)
        body = measure.block_body(text)
        self.assertTrue(check_render.figures(body), "the block publishes no figures")
        start = text.index(measure.BLOCK_BEGIN)
        start = text.index(chr(10), start) + 1
        edited = text[:start] + body.replace("64.555", "64.556", 1) + text[start + len(body):]
        path = os.path.join("/tmp", "pipeline-hand-mutated-%s.md" % os.getpid())
        with open(path, "w") as f:
            f.write(edited)
        try:
            self.assertTrue(check_render.compare(path, self.data, self.carried),
                            "an edited 64.555 passed the check")
        finally:
            os.unlink(path)

    def test_an_artifact_value_the_renderer_reads_moves_the_block(self):
        self.assertEqual(check_render.mutate_artifact(self.data, self.carried), [])

    def test_the_root_readme_budget_bullets_rederive(self):
        text = check_render.read_text(ROOT_README)
        self.assertEqual(root_budget_problems(text, self.data), [])
        edited = text.replace("**166.97 MB**", "**167.97 MB**", 1)
        self.assertNotEqual(edited, text, "the README no longer prints the composed reading")
        self.assertTrue(root_budget_problems(edited, self.data),
                        "an edited 1m budget figure passed")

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
