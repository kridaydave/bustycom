#!/usr/bin/env python3
"""The pull-request comment's own tests: one comment, and never a green zero.

`scripts/pr_memory_comment.py` is the writer half of the CI memory job, and it has
one property that costs a reader their trust if it breaks and one that costs them
the pull request's comment list:

- **one comment, not ten.** The body is found by a hidden marker and edited. A
  branch pushed ten times must leave one comment, so the PATCH path is tested
  against a runner that answers with an existing id, and the POST path against a
  runner that answers with none;
- **"could not measure", never a zero.** A rung that refused, a harness that wrote
  no artifact, and a ratio inside the noise floor are each rendered as the reason
  they are, because `0.00x` and a blank cell both read as a measurement.

Nothing here touches GitHub: `upsert` takes its runner as an argument, which is
why it can.

  python3 scripts/test_pr_memory_comment.py -v
"""

import contextlib
import io
import json
import os
import sys
import tempfile
import unittest
import unittest.mock

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)

import pr_memory_comment as pmc  # noqa: E402


def _row(name="tier:10k", kind="tier", label="10k", crate_type="lib", children=False,
         rustc_kb=220_000, bustc_kb=20_000, ratio=11.0, claimable=True, status="measured",
         rustc_own_kb=None, bustc_own_kb=None, own_ratio=None):
    """A row as `head_to_head.py` writes one: a whole-tree median per arm and an own
    `VmHWM` series per arm. The two differ on a rung that links, which is the rung the
    comment has to keep straight."""
    rustc_own_kb = rustc_kb if rustc_own_kb is None else rustc_own_kb
    bustc_own_kb = bustc_kb if bustc_own_kb is None else bustc_own_kb
    row = {
        "input": name, "kind": kind, "label": label, "crate_type": crate_type,
        "children": children, "lines": 10000, "status": status,
        "arms": {
            "rustc": {"median_kb": rustc_kb, "process_peak_kb": [rustc_own_kb],
                      "cpu_ms": [120.0, 121.0], "cpu_median_ms": 120.5,
                      "wall_ms": [130.0, 131.0], "wall_median_ms": 130.5,
                      "load1_before": {"min": 0.4, "max": 0.7, "values": [0.4, 0.7]}},
            "bustc": {"median_kb": bustc_kb, "process_peak_kb": [bustc_own_kb],
                      "cpu_ms": [60.0, 61.0], "cpu_median_ms": 60.5,
                      "wall_ms": [70.0, 71.0], "wall_median_ms": 70.5,
                      "load1_before": {"min": 0.4, "max": 0.4, "values": [0.4]}},
        },
    }
    if status == "measured":
        row["ratio"] = {"value": ratio, "range": [ratio - 0.1, ratio + 0.1],
                        "claimable": claimable, "refused": None if claimable else "inside the floor"}
        row["cpu_ratio"] = {"value": 2.0, "range": [1.98, 2.02], "claimable": claimable,
                            "refused": None if claimable else "inside the floor"}
        row["wall_ratio"] = {"value": 1.85, "range": [1.83, 1.87], "claimable": claimable,
                             "refused": None if claimable else "inside the floor"}
        row["own_ratio"] = {
            "value": ratio if own_ratio is None else own_ratio,
            "range": [(ratio if own_ratio is None else own_ratio) - 0.1,
                      (ratio if own_ratio is None else own_ratio) + 0.1],
            "claimable": claimable, "refused": None if claimable else "inside the floor"}
    else:
        row["ratio"] = None
        row["refused"] = {"first_error": "error[BUSTY002]: the wall", "errors": 1,
                          "peak_before_refusal_mb": 12.1}
    return row


def _payload(rows):
    return {
        "ok": True, "reps": 3, "warmup": 1,
        "bustc": {"path": "/nonexistent/bustc", "md5": "06c927c578a39408938571d341f72e52",
                  "sha256": "29d877ef35e1ed50993f6cccf5b99758946f9c1327180465a6d5ce6255e0bdfd",
                  "profile": "debug"},
        "rustc": {"vV": "rustc 1.96.1 (31fca3adb 2026-06-26)\nbinary: rustc\n"
                        "host: x86_64-unknown-linux-gnu\nLLVM version: 21.1.2\n"},
        # Both denominators as `head_to_head.py` now writes them.
        "reference": {
            "canonical": {"spec": "1.96.1", "path": "/rustup/1.96.1/bin/rustc",
                          "version": "1.96.1", "md5": "c5b5313714a8083f5a3869563da030e5",
                          "vV": "rustc 1.96.1 (31fca3adb 2026-06-26)\n"},
            "alt": {"spec": "1.100.1", "path": "/rustup/1.100.1/bin/rustc",
                    "version": "1.100.1", "md5": "c16d69195520f8b92c6d3d663f5f6d3c",
                    "vV": "rustc 1.100.1 (20ddd0171 2026-11-25)\n"},
        },
        "host": {"noise": {"level": "quiet", "before": {"level": "quiet",
                                                        "load": {"load1": 0.32, "threads": 2}}}},
        "inputs": [{"name": "tier:10k", "kind": "tier", "label": "10k",
                    "path": "/nonexistent/10k/src/lib.rs", "dir": "/nonexistent/10k",
                    "sha256": "9a465fef09b937bd28c9d7d66e4837628cc5e7026887957b622ee9db052eb8ef",
                    "lines": 10000}],
        "rows": rows,
    }


class Rendering(unittest.TestCase):
    def render(self, payload, **kw):
        facts = pmc._facts(payload or {}, pmc.COMMAND)
        facts["reason"] = kw.pop("reason", "")
        return pmc.render(payload, facts, **kw)

    def test_the_marker_is_always_first_so_the_next_run_finds_it(self):
        body = self.render(_payload([_row()]))
        self.assertTrue(body.startswith(pmc.MARKER))

    def test_both_arms_and_the_ratio_are_named(self):
        body = self.render(_payload([_row()]))
        self.assertIn("220.0 MB", body)
        self.assertIn("20.0 MB", body)
        self.assertIn("11.00x", body)

    def test_the_row_names_the_tree_it_was_taken_on(self):
        payload = _payload([_row()])
        payload["head_sha"] = "89968ab60c1f4e5b8f2a1d3c9e7b6a5d4c3b2a19"
        payload["head_dirty"] = False
        body = self.render(payload)
        self.assertIn("89968ab60c1f", body, "the published row names no tree")
        self.assertNotIn("moved past it", body)

    def test_a_dirty_tree_is_said_in_the_same_line(self):
        payload = _payload([_row()])
        payload["head_sha"] = "89968ab60c1f4e5b8f2a1d3c9e7b6a5d4c3b2a19"
        payload["head_dirty"] = True
        self.assertIn("moved past it", self.render(payload))

    def test_an_artifact_from_before_the_field_names_no_tree_and_invents_none(self):
        self.assertNotIn("taken on tree", self.render(_payload([_row()])))

    def test_the_row_names_the_binary_rustc_and_both_input_digests(self):
        body = self.render(_payload([_row()]))
        self.assertIn("06c927c578a39408938571d341f72e52", body)
        self.assertIn("rustc 1.96.1 (31fca3adb 2026-06-26)", body)
        self.assertIn("x86_64-unknown-linux-gnu", body)
        self.assertIn("9a465fef09b937bd28c9d7d66e4837628cc5e7026887957b622ee9db052eb8ef", body)
        self.assertIn("1-minute load as each arm started", body)
        self.assertIn("reps 3", body)

    def test_the_reproduce_block_names_the_release_binary(self):
        # A reader reproduces the row on the binary it names. The harness's own
        # default is `target/debug`, so a command without `--bustc` would rebuild a
        # different compiler than the one the row measured.
        body = self.render(_payload([_row()]))
        self.assertIn("cargo build --release -p busty-driver --bin bustc", body)
        self.assertIn("md5sum compiler/target/release/bustc", body)
        self.assertIn("--bustc", body)
        self.assertNotIn("target/debug", body)

    def test_a_ratio_inside_the_floor_is_not_quoted(self):
        body = self.render(_payload([_row(ratio=1.02, claimable=False)]))
        self.assertIn("inside the floor", body)
        self.assertNotIn("1.02x", body)

    def test_two_link_path_rungs_are_spoken_of_in_the_plural(self):
        body = self.render(_payload([
            _row("bin:hello", kind="bin", label="hello", crate_type="bin", children=True),
            _row("bin:workload", kind="bin", label="workload", crate_type="bin",
                 children=True)]))
        self.assertIn("The link-path rungs,", body)
        self.assertNotIn("The link-path rung,", body)
        self.assertIn("| `workload` |", body)

    def test_a_bin_rung_says_it_carries_the_linker(self):
        body = self.render(_payload([
            _row("bin:hello", kind="bin", label="hello", crate_type="bin", children=True,
                 rustc_kb=130_200, bustc_kb=23_800, ratio=5.48),
            _row()]))
        self.assertIn("both arms spawn the system linker `cc`", body)
        self.assertIn("links nothing", body)

    def test_the_lib_rung_is_named_where_it_is_measured(self):
        body = self.render(_payload([_row("bin:hello", kind="bin", label="hello",
                                          crate_type="bin", children=True)]),
                           run_url="https://example.invalid/run")
        self.assertIn("`memory` job", body)
        self.assertIn("does not repeat it", body)
        self.assertIn("https://example.invalid/run", body)

    def test_a_bin_rung_leads_with_its_own_peak_and_reports_the_tree_as_a_floor(self):
        """The policy Kriday set: the bar is a compiler bar, so a linking rung claims it
        on the compiler's own `VmHWM` and states the whole-tree number -- with the child
        that makes it bigger -- beside that number, never instead of it."""
        body = self.render(_payload([_row("bin:hello", kind="bin", label="hello",
                                          crate_type="bin", children=True,
                                          rustc_kb=119_700, bustc_kb=18_300,
                                          rustc_own_kb=84_400, bustc_own_kb=7_900,
                                          ratio=6.59, own_ratio=10.68)]))
        # the headline ratio is the own one, and it is claimed
        self.assertIn("**10.68x**", body)
        self.assertIn("above the bar", body)
        # the tree figure is present, labelled, and smaller
        self.assertIn("6.59x", body)
        self.assertIn("link-path floor", body)
        # and the basis is named in one line
        self.assertIn("Which number is which", body)
        self.assertIn("high-water mark", body)

    def test_a_bin_row_below_10x_on_own_says_so(self):
        """No instrument adjustment: a run that lands under the bar is reported as it is."""
        body = self.render(_payload([_row("bin:hello", kind="bin", label="hello",
                                          crate_type="bin", children=True,
                                          rustc_kb=119_700, bustc_kb=18_300,
                                          rustc_own_kb=84_400, bustc_own_kb=8_900,
                                          ratio=6.54, own_ratio=9.48)]))
        self.assertIn("**9.48x**", body)
        self.assertIn("below the bar on this input", body)

    def test_a_childless_rung_says_why_its_two_numbers_agree(self):
        """A lib rung's own and tree peaks are one number; the comment has to say that
        rather than leave a reader wondering why the two columns match."""
        body = self.render(_payload([_row()]))
        self.assertIn("spawns no child", body)
        self.assertIn("second decimal", body)

    def test_no_time_ratio_is_published_and_the_reason_is_named(self):
        """A figure that can be 3x wrong is not printable.

        `head_to_head.py` reads its peak by stopping the child, so its clock carries the
        sampler: the same `tier:10k` compile reads 740 ms plain and 1,742-2,308 ms through
        it. The comment therefore carries the harness's refusal sentence and no time
        table at all -- and still carries the memory ratio, which is the claim it is for.
        """
        reason = ("this instrument freezes the child to read its page tables, so its clock "
                  "is not the compiler's")
        row = _row()
        row["wall_ratio"] = {"value": None, "claimable": False, "resolved": False,
                             "publishing": "refused", "refused": reason}
        row["cpu_ratio"] = row["wall_ratio"]
        body = self.render(_payload([row]))
        self.assertIn("ratio (own)", body)
        self.assertIn("**Time**: not published from this sweep", body)
        self.assertIn("freezes the child to read its page tables", body)
        self.assertNotIn("1.85x", body)
        self.assertNotIn("2.00x", body)
        self.assertNotIn("| rustc wall |", body)

    def test_an_artifact_without_the_refusal_still_publishes_no_time(self):
        """An older artifact has ratio-shaped time fields and no `publishing` key. The
        writer must not fall back to printing them: the instrument's defect is in the
        harvest, and a comment cannot tell which sweep produced a given artifact."""
        body = self.render(_payload([_row()]))
        self.assertIn("**Time**: not published from this sweep", body)
        self.assertNotIn("1.85x", body)
        self.assertNotIn("2.00x", body)

    def test_a_resolved_difference_against_bustc_is_never_called_noise(self):
        """The repository has already paid for this one once: a difference bigger than
        the floor, going the wrong way, is a measurement -- not an unresolvable one."""
        row = _row()
        row["own_ratio"] = {"value": 0.82, "range": [0.81, 0.84], "claimable": False,
                            "resolved": True, "refused": "the difference is resolved, and "
                                                         "it is the wrong way"}
        body = self.render(_payload([row]))
        self.assertIn("0.82x (rustc lower)", body)
        self.assertNotIn("inside the floor", body)

    def test_a_peak_that_was_not_read_is_an_em_dash_not_none(self):
        row = _row()
        row["arms"]["bustc"]["median_kb"] = None
        row["arms"]["bustc"]["median_mb"] = None
        body = self.render(_payload([row]))
        self.assertNotIn("None", body)
        self.assertIn("| — |", body)

    def test_a_sparse_artifact_prints_no_word_none(self):
        """Every unreadable fact is an em dash or is omitted, never `None`."""
        payload = _payload([_row()])
        payload["host"] = {"noise": {"level": None, "before": {"level": None,
                                                             "load": {"load1": None}}}}
        payload["bustc"] = {"path": "/nonexistent/bustc"}
        payload["rustc"] = {}
        for arm in ("rustc", "bustc"):
            payload["rows"][0]["arms"][arm]["median_kb"] = None
            payload["rows"][0]["arms"][arm]["process_peak_kb"] = [None]
            payload["rows"][0]["arms"][arm]["load1_before"] = None
        body = self.render(payload)
        self.assertNotIn("None", body)

    def test_one_thread_is_a_thread(self):
        payload = _payload([_row()])
        payload["host"]["noise"]["before"]["load"] = {"load1": 0.2, "threads": 1,
                                                      "normalized": 0.2}
        self.assertIn("on 1 thread (", self.render(payload))

    def test_a_refusal_is_could_not_measure_with_the_reason_not_a_zero(self):
        body = self.render(_payload([_row(status="refused")]))
        self.assertIn("could not measure", body)
        self.assertIn("BUSTY002", body)
        self.assertNotIn("0.00x", body)


class BothDenominatorsInTheTable(unittest.TestCase):
    """The published table names both compilers, each on the face of a cell.

    A ratio is a multiple of one compiler's peak, and the record's published 9.19x at
    444k lines is 9.209x against `rustc 1.96.1` and 8.977x against `rustc 1.100.1` --
    one binary, one fixture, one session (BUST-857). A prose sentence above a table is
    how a reader missed which one a row had beaten, so the canonical version is a
    column and the gate toolchain's reading is its own named figure beside the ratio.
    """

    def render(self, payload, **kw):
        facts = pmc._facts(payload or {}, pmc.COMMAND)
        facts["reason"] = kw.pop("reason", "")
        return pmc.render(payload, facts, **kw)

    def _row_with_alt(self, alt_value=8.98, claimable=True, version="1.100.1"):
        row = _row(ratio=9.21)
        row["alt"] = {"reference": {"spec": version, "version": version,
                                    "md5": "c16d69195520f8b92c6d3d663f5f6d3c",
                                    "vV": "rustc %s (20ddd0171 2026-11-25)\n" % version},
                      "arms": {"rustc": {}},
                      "own_ratio": {"value": alt_value, "range": [alt_value - 0.05, alt_value],
                                    "claimable": claimable, "resolved": True,
                                    "refused": None if claimable else "inside the floor"},
                      "ratio": {"value": alt_value - 0.3, "claimable": claimable,
                                "resolved": True}}
        return row

    def test_the_header_and_every_row_name_the_canonical_reference(self):
        body = self.render(_payload([self._row_with_alt()]))
        header = [line for line in body.splitlines() if line.startswith("| rung")][0]
        self.assertIn("reference", header)
        self.assertIn("ratio (own), rustc 1.96.1", header)
        row = [line for line in body.splitlines() if line.startswith("| `tier:10k`")][0]
        self.assertIn("| rustc 1.96.1 |", row, "the row does not name its reference compiler")

    def test_the_gate_toolchains_reading_rides_beside_the_ratio_with_its_version(self):
        body = self.render(_payload([self._row_with_alt()]))
        header = [line for line in body.splitlines() if line.startswith("| rung")][0]
        self.assertIn("ratio (own), rustc 1.100.1", header)
        self.assertIn("gate toolchain", header)
        row = [line for line in body.splitlines() if line.startswith("| `tier:10k`")][0]
        cells = [cell.strip() for cell in row.strip("|").split("|")]
        self.assertEqual(cells[5], "**9.21x**", "the canonical ratio is the headline")
        self.assertEqual(cells[7], "8.98x", "the gate toolchain's reading is beside it")
        self.assertIn("Which compiler the ratio beats", body)
        self.assertIn("**rustc 1.96.1**", body)
        self.assertIn("**rustc 1.100.1**", body)

    def test_one_number_is_never_published_alone_and_both_versions_are_spelled(self):
        body = self.render(_payload([self._row_with_alt()]))
        self.assertIn("9.21x", body)
        self.assertIn("8.98x", body)
        self.assertIn("the graded class's pin", body)
        self.assertIn("the toolchain the `--gate` lane runs", body)

    def test_an_alt_that_did_not_measure_is_an_em_dash_and_says_why(self):
        row = _row(ratio=9.21)
        row["alt"] = {"reference": {"version": "1.100.1", "vV": "rustc 1.100.1\n"},
                      "ratio": None, "own_ratio": None,
                      "refused": "error: unknown option `--edition 2024`"}
        body = self.render(_payload([row]))
        self.assertIn("— (not measured)", body)
        self.assertIn("the gate toolchain's arm did not measure", body)
        self.assertNotIn("0.00x", body)

    def test_an_artifact_from_before_the_field_still_names_the_one_it_has(self):
        """An older artifact has no `reference` block: its `rustc.vV` is the canonical one."""
        payload = _payload([_row()])
        del payload["reference"]
        body = self.render(payload)
        header = [line for line in body.splitlines() if line.startswith("| rung")][0]
        self.assertIn("ratio (own), rustc 1.96.1", header)
        self.assertIn("No second reference compiler was recorded", body)

    def test_both_denominators_are_in_the_dependencies_block_with_their_md5s(self):
        body = self.render(_payload([self._row_with_alt()]))
        self.assertIn("the bar's denominator: `rustc 1.96.1`, md5 `c5b5313714a8083f5a3869563da030e5`", body)
        self.assertIn("the gate toolchain: `rustc 1.100.1`, md5 `c16d69195520f8b92c6d3d663f5f6d3c`", body)

    def test_no_artifact_says_why_and_quotes_no_number(self):
        body = self.render(None, reason="head_to_head exited 4: no bustc")
        self.assertTrue(body.startswith(pmc.MARKER))
        self.assertIn("could not measure", body)
        self.assertIn("head_to_head exited 4: no bustc", body)
        self.assertNotIn("x |", body)


class PullRequestNumber(unittest.TestCase):
    """Where the number comes from, because a run that lost it posted nothing."""

    def env(self, **values):
        keys = {"GITHUB_EVENT_PATH": "", "GITHUB_REF": ""}
        keys.update(values)
        patcher = unittest.mock.patch.dict(os.environ, keys, clear=False)
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_the_event_payload_names_it(self):
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump({"pull_request": {"number": 296}}, f)
            path = f.name
        self.addCleanup(os.unlink, path)
        self.env(GITHUB_EVENT_PATH=path, GITHUB_REF="")
        self.assertEqual(pmc._event_pr(), "296")

    def test_a_ref_names_it_when_the_payload_does_not(self):
        self.env(GITHUB_EVENT_PATH="/nonexistent/event.json", GITHUB_REF="refs/pull/291/merge")
        self.assertEqual(pmc._event_pr(), "291")

    def test_a_push_finds_no_pull_request(self):
        self.env(GITHUB_EVENT_PATH="", GITHUB_REF="refs/heads/master")
        self.assertIsNone(pmc._event_pr())

    def test_the_run_refuses_to_post_anonymously(self):
        self.env(GITHUB_EVENT_PATH="", GITHUB_REF="refs/heads/master")
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(pmc.main(["--dry-run"]), 0)
            self.assertEqual(pmc.main([]), 2)


class Upsert(unittest.TestCase):
    """`gh api` is the client; the runner is injected so this needs no network."""

    def calls(self, list_answer, post_code=0):
        seen = []

        def run(argv, stdin=None):
            seen.append((argv, stdin))
            if "comments?per_page=100" in " ".join(argv):
                return 0, list_answer
            return post_code, "https://api.github.com/repos/x/y/issues/comments/7"
        return seen, run

    def test_an_existing_comment_is_edited_rather_than_joined_by_a_second(self):
        seen, run = self.calls("4242\n")
        what, _ = pmc.upsert(run, "kridaydave/bustycom", 291, "body", sleep=lambda s: None)
        self.assertEqual(what, "updated")
        method = " ".join(seen[-1][0])
        self.assertIn("PATCH", method)
        self.assertIn("/issues/comments/4242", method)
        self.assertEqual(json.loads(seen[-1][1])["body"], "body")

    def test_the_first_run_posts_one_comment(self):
        seen, run = self.calls("")
        what, _ = pmc.upsert(run, "kridaydave/bustycom", 291, "body", sleep=lambda s: None)
        self.assertEqual(what, "posted")
        method = " ".join(seen[-1][0])
        self.assertIn("POST", method)
        self.assertIn("/issues/291/comments", method)

    def test_a_refused_post_exits_three_and_says_so(self):
        seen, run = self.calls("", post_code=1)
        what, detail = pmc.upsert(run, "kridaydave/bustycom", 291, "body", sleep=lambda s: None)
        self.assertIsNone(what)
        self.assertIn("could not post", detail)

    def test_the_marker_is_the_query_and_not_a_match_on_the_title(self):
        seen, run = self.calls("")
        pmc.upsert(run, "kridaydave/bustycom", 291, "body", sleep=lambda s: None)
        self.assertIn(pmc.MARKER, " ".join(seen[0][0]))


class Workflow(unittest.TestCase):
    """The promises the link-path row makes to the pipeline, asserted in the YAML.

    Everything else about it is a measurement and could change; these are what
    Kriday asked for. It must not slow the pipeline, it must never hold a merge, and
    it must not need a runner of its own — so it is two steps of `memory`, which
    already holds the binaries and the slot, and neither can redden that check.
    """

    WORKFLOW = os.path.join(ROOT, ".github", "workflows", "busty.yml")

    def read(self):
        with open(self.WORKFLOW) as f:
            return f.read()

    def memory(self, text):
        start = text.index("\n  memory:\n")
        end = len(text)
        for line in text[start + 1:].splitlines(True)[1:]:
            if line.startswith("  ") and not line.startswith("    ") and line.strip():
                end = start + 1 + text[start + 1:].index(line)
                break
        return text[start:end]

    def steps(self, text):
        """The two poster steps, everything from the measurement to the upload."""
        body = self.memory(text)
        start = body.index("      - name: Measure the link path, bustc against rustc")
        end = body.index("      - name: Read the arenas at each boundary the pipeline has")
        return body[start:end]

    def test_the_row_needs_no_runner_of_its_own(self):
        text = self.read()
        self.assertNotIn("\n  memory-comment:\n", text,
                         "the link-path row is a job again: a poster that needs its own runner is a runner "
                         "the queue is made of, and `memory` already holds the binaries it measures")
        for name in ("Measure the link path, bustc against rustc",
                     "Post the row on this pull request, updating the one already there"):
            self.assertIn(name, self.memory(text), "%s is not a step of `memory`" % name)

    def test_a_measurement_that_fails_cannot_fail_the_job(self):
        steps = self.steps(self.read())
        self.assertGreaterEqual(steps.count("continue-on-error: true"), 2,
                                "the measuring and posting steps both carry it, because `memory` is a "
                                "required check and a busy host is not a memory regression")
        self.assertEqual(steps.count("if: github.event_name == 'pull_request'"), 3,
                         "the measure, the post and the upload are pull-request steps: a landing has no "
                         "pull request to comment on")

    def test_the_row_names_the_head_and_not_the_merge_commit(self):
        # `GITHUB_SHA` on a `pull_request` is the merge commit, so a comment built
        # from it sent a reader to a checkout they cannot fetch.
        self.assertIn("github.event.pull_request.head.sha || github.sha", self.steps(self.read()))


if __name__ == "__main__":
    unittest.main()
