"""The boundary table's renderer is a published block, so it is rendered here.

`phase_peak.py` writes `summary.md` from the same payload the JSON carries, and a
format string with more values than placeholders raises `TypeError` only once a
row with that shape exists -- so the step went red inside CI after measuring
every boundary, with the numbers already written and the document that publishes
them missing. These tests render a payload of each row kind the instrument
produces: a reached boundary with arenas, a boundary the build did not reach, and
a step delta.

Run with the other self-checks: ./busty selftest
"""

import importlib.util
import os
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def _load():
    path = os.path.join(ROOT, "scripts", "phase_peak.py")
    spec = importlib.util.spec_from_file_location("phase_peak", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


pp = _load()

PAYLOAD = {
    "ok": True,
    "error": None,
    "size": "5k",
    "shapes": [{
        "shape": "statements",
        "description": "24 arithmetic statements per body",
        "rows": [
            {"boundary": "parse", "reached": True, "peak_mb": 41.6,
             "arenas_bytes": {"store": 0, "sources": 311000, "diags": 0, "bodies": 0},
             "arenas_bytes_total": 311000, "arenas_share_of_peak": 0.007},
            {"boundary": "lower", "reached": True, "peak_mb": 48.7,
             "arenas_bytes": {"store": 264000, "sources": 311000, "diags": 0,
                              "bodies": 4640000},
             "arenas_bytes_total": 5215000, "arenas_share_of_peak": 0.107},
            {"boundary": "link", "reached": False, "peak_mb": None,
             "arenas_bytes": {}, "refused": ["the stop boundary `link` was not reached"]},
        ],
        "steps": [
            {"from": "parse", "to": "lower", "store_bytes": 264000,
             "sources_bytes": 0, "peak_kb": 7100},
        ],
    }],
}


class Rendering(unittest.TestCase):
    def test_renders_every_row_kind_without_raising(self):
        text = pp.render(PAYLOAD)
        self.assertIn("| boundary | reached |", text)
        self.assertIn("bodies (lower bound)", text)
        self.assertIn("4.6 MB", text)
        self.assertIn("**no**", text)
        self.assertIn("step parse → lower", text)

    def test_the_columns_line_up_with_the_header(self):
        rows = [l for l in pp.render(PAYLOAD).splitlines() if l.startswith("| ")]
        widths = {line.count("|") for line in rows}
        self.assertEqual(widths, {9}, "header, separator and every row carry 8 columns")

    def test_text_rendering_names_the_boundary_and_its_reading(self):
        text = pp._text(PAYLOAD)
        self.assertIn("lower", text)
        self.assertIn("reached=True", text)


if __name__ == "__main__":
    unittest.main()
